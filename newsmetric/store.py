"""SQLite storage: recent articles, the current digest, what readers taught us and every version of the ranking."""

import json
import sqlite3
import time
from contextlib import contextmanager
from dataclasses import astuple, fields
from pathlib import Path

import numpy as np

from .feeds import Article
from .model import Model

_COLUMNS = [f.name for f in fields(Article)]
_SCHEMA = """
CREATE TABLE IF NOT EXISTS articles (
  id TEXT PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, outlet TEXT NOT NULL,
  region TEXT NOT NULL, topic TEXT NOT NULL, published REAL NOT NULL, vector BLOB, story_id TEXT);
CREATE INDEX IF NOT EXISTS articles_published ON articles (published);
CREATE TABLE IF NOT EXISTS translations (
  id TEXT PRIMARY KEY, source TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, made REAL NOT NULL);
CREATE TABLE IF NOT EXISTS feeds (url TEXT PRIMARY KEY, memory TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS digest (id INTEGER PRIMARY KEY CHECK (id = 1), generated_at REAL NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS votes (
  story_id TEXT NOT NULL, voter TEXT NOT NULL, direction INTEGER NOT NULL CHECK (direction IN (-1, 1)),
  title TEXT NOT NULL, score REAL NOT NULL, created_at REAL NOT NULL, PRIMARY KEY (story_id, voter));
CREATE TABLE IF NOT EXISTS story_parts (
  story_id TEXT PRIMARY KEY, topic TEXT NOT NULL, world TEXT NOT NULL, field TEXT NOT NULL, vector BLOB NOT NULL, updated REAL NOT NULL);
CREATE TABLE IF NOT EXISTS opens (
  day TEXT NOT NULL, opened TEXT NOT NULL, skipped TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY (day, opened, skipped));
CREATE TABLE IF NOT EXISTS examples (
  event TEXT NOT NULL, region TEXT NOT NULL, topic TEXT NOT NULL, newest REAL NOT NULL, picked_up INTEGER NOT NULL,
  parts TEXT NOT NULL, vector BLOB NOT NULL, PRIMARY KEY (event, region));
CREATE TABLE IF NOT EXISTS versions (
  version INTEGER PRIMARY KEY, tried_at REAL NOT NULL, parent INTEGER NOT NULL, accepted INTEGER NOT NULL,
  model TEXT NOT NULL, gates TEXT NOT NULL, evidence TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS archive (
  id TEXT PRIMARY KEY, title TEXT NOT NULL, url TEXT NOT NULL, outlet TEXT NOT NULL, region TEXT NOT NULL,
  topic TEXT NOT NULL, published REAL NOT NULL, story_id TEXT);
CREATE INDEX IF NOT EXISTS archive_published ON archive (published);
CREATE INDEX IF NOT EXISTS archive_story ON archive (story_id);
CREATE TABLE IF NOT EXISTS developments (
  story_id TEXT NOT NULL, at REAL NOT NULL, kind TEXT NOT NULL, body TEXT NOT NULL, noted REAL NOT NULL);
CREATE INDEX IF NOT EXISTS developments_story ON developments (story_id);
CREATE TABLE IF NOT EXISTS story_days (
  day TEXT NOT NULL, story_id TEXT NOT NULL, title TEXT NOT NULL, topic TEXT NOT NULL, score REAL NOT NULL, field REAL NOT NULL,
  parts TEXT NOT NULL, outlets INTEGER NOT NULL, reports INTEGER NOT NULL, regions INTEGER NOT NULL, version INTEGER NOT NULL,
  vector BLOB, judged INTEGER NOT NULL DEFAULT 0, later INTEGER,
  PRIMARY KEY (day, story_id));
CREATE TABLE IF NOT EXISTS outside (
  key TEXT PRIMARY KEY, title TEXT NOT NULL, url TEXT NOT NULL, site TEXT NOT NULL, lang TEXT NOT NULL, published REAL NOT NULL,
  kinds TEXT NOT NULL, places TEXT NOT NULL, sites INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS outside_published ON outside (published);
CREATE TABLE IF NOT EXISTS outside_files (name TEXT PRIMARY KEY, bytes INTEGER NOT NULL, read_at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS outside_sites (site TEXT PRIMARY KEY, seen REAL NOT NULL);
CREATE TABLE IF NOT EXISTS claims (
  story_id TEXT PRIMARY KEY, day TEXT NOT NULL, body TEXT NOT NULL, made REAL NOT NULL, correct INTEGER);
CREATE TABLE IF NOT EXISTS front_pages (day TEXT PRIMARY KEY, at REAL NOT NULL, stories TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS exams (day TEXT PRIMARY KEY, at REAL NOT NULL, final INTEGER NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS exam_rivals (day TEXT NOT NULL, name TEXT NOT NULL, titles TEXT NOT NULL, PRIMARY KEY (day, name));
CREATE TABLE IF NOT EXISTS active (id INTEGER PRIMARY KEY CHECK (id = 1), version INTEGER NOT NULL, since REAL NOT NULL, why TEXT NOT NULL);
"""
_ADDED = [("articles", "lang", "TEXT NOT NULL DEFAULT 'en'")]
KEEP_HISTORY_DAYS = 400  # headlines and scores only, to learn later which stories turned out to matter
LEARN_DAYS = 60  # how far back hindsight learns
KEEP_DAYS = 30  # for examples, opens and the parts behind them
MAX_EXAMPLES = 60_000


def _pack(vector) -> bytes:
    return np.asarray(vector, dtype=np.float16).tobytes()


def _unpack(blob: bytes) -> np.ndarray:
    return np.frombuffer(blob, dtype=np.float16).astype(np.float32)


class Store:
    def __init__(self, path):
        self.path = str(path)
        Path(self.path).parent.mkdir(parents=True, exist_ok=True)
        with self._db() as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.executescript(_SCHEMA)
            for table, column, kind in _ADDED:  # databases made by an earlier version
                if column not in [row[1] for row in db.execute(f"PRAGMA table_info({table})")]:
                    db.execute(f"ALTER TABLE {table} ADD COLUMN {column} {kind}")

    @contextmanager
    def _db(self):
        db = sqlite3.connect(self.path, timeout=15)
        try:
            with db:
                yield db
        finally:
            db.close()

    def add_articles(self, articles: list[Article]) -> None:
        """Insert or update. The first publication time seen is kept, so undated items do not look new forever."""
        marks = ", ".join("?" * len(_COLUMNS))
        with self._db() as db:
            db.executemany(
                f"INSERT INTO articles ({', '.join(_COLUMNS)}) VALUES ({marks}) ON CONFLICT (id) DO UPDATE SET "
                "vector = CASE WHEN title = excluded.title AND summary = excluded.summary THEN vector END, "
                "title = excluded.title, summary = excluded.summary, "
                "topic = CASE WHEN excluded.topic <> '' THEN excluded.topic ELSE topic END",
                [astuple(a) for a in articles])

    def translations(self) -> dict:
        """{article id: (source title, title, summary)}. An empty title means it could not be translated well enough."""
        with self._db() as db:
            return {i: rest for i, *rest in db.execute("SELECT id, source, title, summary FROM translations")}

    def save_translations(self, rows: list[tuple], now: float) -> None:
        with self._db() as db:
            db.executemany("INSERT OR REPLACE INTO translations VALUES (?, ?, ?, ?, ?)", [(*r, now) for r in rows])
            db.execute("DELETE FROM translations WHERE made < ?", (now - 14 * 86400,))

    def feed_memory(self) -> dict:
        with self._db() as db:
            return {url: json.loads(memory) for url, memory in db.execute("SELECT url, memory FROM feeds")}

    def save_feed_memory(self, memory: dict) -> None:
        with self._db() as db:
            db.executemany("INSERT INTO feeds VALUES (?, ?) ON CONFLICT (url) DO UPDATE SET memory = excluded.memory",
                           [(url, json.dumps(value)) for url, value in memory.items()])

    def recent(self, since: float) -> tuple[list[Article], list, list]:
        """Articles published after `since`, with their saved vectors and story ids (None when missing)."""
        with self._db() as db:
            rows = db.execute(f"SELECT {', '.join(_COLUMNS)}, vector, story_id FROM articles "
                              "WHERE published >= ? ORDER BY id", (since,)).fetchall()
        size = len(_COLUMNS)
        return ([Article(*r[:size]) for r in rows],
                [np.frombuffer(r[size], dtype=np.float32) if r[size] else None for r in rows],
                [r[size + 1] for r in rows])

    def save_vectors(self, pairs) -> None:
        with self._db() as db:
            db.executemany("UPDATE articles SET vector = ? WHERE id = ?",
                           [(np.asarray(v, dtype=np.float32).tobytes(), i) for i, v in pairs])

    def save_digest(self, digest: dict, story_ids: dict, drop_before: float) -> None:
        with self._db() as db:
            db.executemany("UPDATE articles SET story_id = ? WHERE id = ?", [(s, a) for a, s in story_ids.items()])
            # No summaries: the archive needs to know what was covered, not what was said.
            db.execute("INSERT OR REPLACE INTO archive SELECT id, title, url, outlet, region, topic, published, story_id "
                       "FROM articles WHERE published < ?", (drop_before,))
            db.execute("DELETE FROM articles WHERE published < ?", (drop_before,))
            db.execute("DELETE FROM archive WHERE published < ?", (digest["generated_at"] - KEEP_HISTORY_DAYS * 86400,))
            db.execute("INSERT INTO digest VALUES (1, ?, ?) ON CONFLICT (id) DO UPDATE SET "
                       "generated_at = excluded.generated_at, body = excluded.body",
                       (digest["generated_at"], json.dumps(digest, ensure_ascii=False)))

    def digest(self) -> dict | None:
        with self._db() as db:
            row = db.execute("SELECT body FROM digest WHERE id = 1").fetchone()
        return json.loads(row[0]) if row else None

    def digest_stamp(self) -> float | None:
        with self._db() as db:
            row = db.execute("SELECT generated_at FROM digest WHERE id = 1").fetchone()
        return row[0] if row else None

    def vote(self, story: dict, voter: str, direction: int) -> None:
        """direction: 1 should rank higher, -1 lower, 0 removes the vote."""
        with self._db() as db:
            if direction == 0:
                db.execute("DELETE FROM votes WHERE story_id = ? AND voter = ?", (story["id"], voter))
            else:
                db.execute("INSERT INTO votes VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (story_id, voter) DO UPDATE SET "
                           "direction = excluded.direction, created_at = excluded.created_at",
                           (story["id"], voter, direction, story["title"], story["score"], time.time()))

    def votes(self) -> list[tuple]:
        """(title, score, votes for higher, votes for lower), most voted first."""
        with self._db() as db:
            return db.execute("SELECT max(title), avg(score), sum(direction = 1), sum(direction = -1) FROM votes "
                              "GROUP BY story_id ORDER BY count(*) DESC").fetchall()

    def save_story_day(self, stories: list[dict], learnt_from: dict, version: int, now: float) -> None:
        """The first score a story gets each day. Later scores know more, so they would be no test of foresight.

        `learnt_from` maps a story to (parts, vector), in the form the learning loop reads.
        """
        day = time.strftime("%Y-%m-%d", time.gmtime(now))
        with self._db() as db:
            db.executemany("INSERT OR IGNORE INTO story_days VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, NULL)", [
                (day, s["id"], s["title"], s["topic"], s["score"], s["field"]["score"], json.dumps(learnt_from[s["id"]][0]),
                 s["outlet_count"], s["report_count"], s["regions"], version, _pack(learnt_from[s["id"]][1])) for s in stories])
            db.execute("UPDATE story_days SET vector = NULL WHERE vector IS NOT NULL AND day < ?",
                       (time.strftime("%Y-%m-%d", time.gmtime(now - (LEARN_DAYS + 10) * 86400)),))
            db.execute("DELETE FROM story_days WHERE day < ?", (time.strftime("%Y-%m-%d", time.gmtime(now - KEEP_HISTORY_DAYS * 86400)),))

    def days_saved(self) -> list[str]:
        """Days on which the app was running, oldest first."""
        with self._db() as db:
            return [d for d, in db.execute("SELECT DISTINCT day FROM story_days ORDER BY day")]

    def unjudged_days(self) -> list[str]:
        with self._db() as db:
            return [d for d, in db.execute("SELECT DISTINCT day FROM story_days WHERE judged = 0 ORDER BY day")]

    def judge_day(self, day: str, begin: float, end: float | None) -> None:
        """Count the outlets that still published on each story of `day` between `begin` and `end`. None: it cannot be judged."""
        with self._db() as db:
            later: dict[str, set] = {}
            if end is not None:
                for story, outlet in db.execute(
                        "SELECT story_id, outlet FROM articles WHERE published >= ? AND published < ? UNION "
                        "SELECT story_id, outlet FROM archive WHERE published >= ? AND published < ?", (begin, end, begin, end)):
                    later.setdefault(story, set()).add(outlet)
            stories = [s for s, in db.execute("SELECT story_id FROM story_days WHERE day = ?", (day,))]
            db.executemany("UPDATE story_days SET judged = 1, later = ? WHERE day = ? AND story_id = ?",
                           [(None if end is None else len(later.get(s, ())), day, s) for s in stories])

    def judged_scores(self, limit: int = 60) -> list[tuple]:
        """(day, title, score, outlets, later outlets) for every story of the newest judged days."""
        with self._db() as db:
            return db.execute("SELECT day, title, score, outlets, later FROM story_days WHERE later IS NOT NULL AND day IN "
                              "(SELECT DISTINCT day FROM story_days WHERE later IS NOT NULL ORDER BY day DESC LIMIT ?)", (limit,)).fetchall()

    def judged_stories(self, now: float) -> list[dict]:
        since = time.strftime("%Y-%m-%d", time.gmtime(now - (LEARN_DAYS + 8) * 86400))
        with self._db() as db:
            rows = db.execute("SELECT day, story_id, topic, parts, vector, later FROM story_days "
                              "WHERE later IS NOT NULL AND vector IS NOT NULL AND day >= ? ORDER BY day, story_id", (since,)).fetchall()
        return [{"day": d, "story": s, "topic": t, "parts": json.loads(p), "vector": _unpack(v), "later": n} for d, s, t, p, v, n in rows]

    def developments(self) -> dict:
        """{story id: [change, ...]}, oldest first."""
        found: dict[str, list] = {}
        with self._db() as db:
            for story, at, kind, body in db.execute("SELECT story_id, at, kind, body FROM developments ORDER BY at, rowid"):
                found.setdefault(story, []).append({"at": at, "kind": kind, **json.loads(body)})
        return found

    def add_developments(self, rows: list[tuple[str, dict]], now: float) -> None:
        with self._db() as db:
            db.executemany("INSERT INTO developments VALUES (?, ?, ?, ?, ?)", [
                (story, h["at"], h["kind"], json.dumps({k: v for k, v in h.items() if k not in ("at", "kind")}, ensure_ascii=False), now)
                for story, h in rows])
            # A story is forgotten 30 days after its last change.
            db.execute("DELETE FROM developments WHERE story_id IN (SELECT story_id FROM developments GROUP BY story_id "
                       "HAVING max(noted) < ?)", (now - KEEP_DAYS * 86400,))

    # --- proof for claims that a story is under-reported ---

    def headlines(self, since: float) -> list[tuple]:
        """(outlet, title, url, published) of everything our own outlets published after `since`, archive included."""
        with self._db() as db:
            return db.execute("SELECT outlet, title, url, published FROM articles WHERE published >= ? UNION "
                              "SELECT outlet, title, url, published FROM archive WHERE published >= ?", (since, since)).fetchall()

    def save_outside(self, name: str, rows: list[dict], sites: set, size: int, now: float) -> None:
        """One file of headlines from elsewhere. Headlines are kept as long as a claim looks back, plus a week."""
        with self._db() as db:
            db.executemany("INSERT INTO outside VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (key) DO UPDATE SET "
                           "sites = sites + excluded.sites, published = min(published, excluded.published)",
                           [(r["key"], r["title"], r["url"], r["site"], r["lang"], r["published"], json.dumps(r["kinds"]),
                             json.dumps(r["places"]), len(r["sites"])) for r in rows])
            db.executemany("INSERT INTO outside_sites VALUES (?, ?) ON CONFLICT (site) DO UPDATE SET seen = excluded.seen", [(s, now) for s in sites])
            db.execute("INSERT OR REPLACE INTO outside_files VALUES (?, ?, ?)", (name, size, now))
            old = now - 21 * 86400
            db.execute("DELETE FROM outside WHERE published < ?", (old,))
            db.execute("DELETE FROM outside_files WHERE name < ?", (time.strftime("%Y%m%d%H%M%S", time.gmtime(old)),))
            db.execute("DELETE FROM outside_sites WHERE seen < ?", (old,))

    def outside_files(self) -> set[str]:
        with self._db() as db:
            return {n for n, in db.execute("SELECT name FROM outside_files")}

    def outside_sites(self) -> int:
        with self._db() as db:
            return db.execute("SELECT count(*) FROM outside_sites").fetchone()[0]

    def outside_headlines(self, since: float) -> list[dict]:
        with self._db() as db:
            rows = db.execute("SELECT title, url, site, lang, published, kinds, places, sites FROM outside WHERE published >= ? "
                              "ORDER BY published", (since,)).fetchall()
        return [{"title": t, "url": u, "site": s, "lang": g, "published": p, "kinds": set(json.loads(k)), "places": set(json.loads(c)), "sites": n}
                for t, u, s, g, p, k, c, n in rows]

    def save_claims(self, claims: list[dict], now: float) -> None:
        """Every claim as it was first made. A later refresh may not improve it after the fact."""
        day = time.strftime("%Y-%m-%d", time.gmtime(now))
        with self._db() as db:
            db.executemany("INSERT OR IGNORE INTO claims VALUES (?, ?, ?, ?, NULL)",
                           [(c["id"], day, json.dumps(c, ensure_ascii=False), now) for c in claims])
            db.execute("DELETE FROM claims WHERE made < ?", (now - KEEP_HISTORY_DAYS * 86400,))

    def claims(self) -> list[dict]:
        """Newest first. `correct` is None until someone has checked the claim by hand."""
        with self._db() as db:
            return [{**json.loads(b), "day": d, "correct": None if c is None else bool(c)}
                    for d, b, c in db.execute("SELECT day, body, correct FROM claims ORDER BY made DESC, story_id")]

    def judge_claim(self, story_id: str, correct: bool) -> bool:
        with self._db() as db:
            return db.execute("UPDATE claims SET correct = ? WHERE story_id = ?", (int(correct), story_id)).rowcount > 0

    # --- the daily exam ---

    def save_front_page(self, day: str, stories: list[dict], now: float) -> None:
        """What the app showed last on a day. Only ever written for today."""
        with self._db() as db:
            db.execute("INSERT OR REPLACE INTO front_pages VALUES (?, ?, ?)", (day, now, json.dumps(stories, ensure_ascii=False)))
            db.execute("DELETE FROM front_pages WHERE at < ?", (now - KEEP_HISTORY_DAYS * 86400,))

    def front_page(self, day: str) -> list[dict] | None:
        with self._db() as db:
            row = db.execute("SELECT stories FROM front_pages WHERE day = ?", (day,)).fetchone()
        return json.loads(row[0]) if row else None

    def front_page_days(self) -> list[str]:
        with self._db() as db:
            return [d for d, in db.execute("SELECT day FROM front_pages ORDER BY day")]

    def titles_of_day(self, day: str) -> list[str]:
        """Every headline the app ranked that day."""
        with self._db() as db:
            return [t for t, in db.execute("SELECT title FROM story_days WHERE day = ? ORDER BY score DESC", (day,))]

    def save_exam(self, day: str, body: dict, final: bool, now: float) -> None:
        with self._db() as db:
            db.execute("INSERT OR REPLACE INTO exams VALUES (?, ?, ?, ?)", (day, now, int(final), json.dumps(body, ensure_ascii=False)))

    def exams(self) -> list[dict]:
        """Newest day first."""
        with self._db() as db:
            return [{"day": d, "at": at, "final": bool(f), **json.loads(b)} for d, at, f, b in db.execute("SELECT day, at, final, body FROM exams ORDER BY day DESC")]

    def save_rival(self, day: str, name: str, titles: list[str]) -> None:
        with self._db() as db:
            db.execute("INSERT OR REPLACE INTO exam_rivals VALUES (?, ?, ?)", (day, name, json.dumps(titles, ensure_ascii=False)))

    def rivals(self, day: str) -> dict:
        with self._db() as db:
            return {n: json.loads(t) for n, t in db.execute("SELECT name, titles FROM exam_rivals WHERE day = ?", (day,))}

    # --- what the ranking learns from ---

    def save_story_parts(self, rows: list[tuple], now: float) -> None:
        """(story id, topic, world parts, field parts, vector) for each story, so later votes and opens can be learned from."""
        with self._db() as db:
            db.executemany("INSERT OR REPLACE INTO story_parts VALUES (?, ?, ?, ?, ?, ?)",
                           [(i, topic, json.dumps(world), json.dumps(field), _pack(v), now) for i, topic, world, field, v in rows])
            db.execute("DELETE FROM story_parts WHERE updated < ?", (now - KEEP_DAYS * 86400,))

    def add_opens(self, pairs: list[tuple[str, str]], now: float) -> int:
        """Count that one story was opened and another, higher up in the same topic, was not. Nothing about the reader is kept."""
        day = time.strftime("%Y-%m-%d", time.gmtime(now))
        with self._db() as db:
            known = {}
            for story in {s for pair in pairs for s in pair}:
                row = db.execute("SELECT topic FROM story_parts WHERE story_id = ?", (story,)).fetchone()
                known[story] = row and row[0]
            good = [(a, b) for a, b in pairs if a != b and known[a] and known[a] == known[b]]
            db.executemany("INSERT INTO opens VALUES (?, ?, ?, 1) ON CONFLICT (day, opened, skipped) DO UPDATE SET count = count + 1",
                           [(day, a, b) for a, b in good])
            db.execute("DELETE FROM opens WHERE day < ?", (time.strftime("%Y-%m-%d", time.gmtime(now - KEEP_DAYS * 86400)),))
        return len(good)

    def open_pairs(self) -> list[dict]:
        with self._db() as db:
            rows = db.execute("SELECT a.topic, sum(o.count), a.field, a.vector, b.field, b.vector FROM opens o "
                              "JOIN story_parts a ON a.story_id = o.opened JOIN story_parts b ON b.story_id = o.skipped "
                              "GROUP BY o.opened, o.skipped").fetchall()
        return [{"topic": topic, "count": count, "opened": {"parts": json.loads(p), "vector": _unpack(v)},
                 "skipped": {"parts": json.loads(q), "vector": _unpack(w)}} for topic, count, p, v, q, w in rows]

    def vote_examples(self) -> list[dict]:
        with self._db() as db:
            rows = db.execute("SELECT v.voter, v.direction, s.world, s.vector FROM votes v JOIN story_parts s USING (story_id)").fetchall()
        return [{"voter": who, "direction": d, "parts": json.loads(p), "vector": _unpack(v)} for who, d, p, v in rows]

    def add_examples(self, rows: list[dict], now: float) -> None:
        with self._db() as db:
            db.executemany("INSERT OR REPLACE INTO examples VALUES (?, ?, ?, ?, ?, ?, ?)",
                           [(r["event"], r["region"], r["topic"], r["newest"], r["picked_up"], json.dumps(r["parts"]), _pack(r["vector"]))
                            for r in rows])
            db.execute("DELETE FROM examples WHERE newest < ?", (now - KEEP_DAYS * 86400,))

    def examples(self) -> list[dict]:
        with self._db() as db:
            rows = db.execute("SELECT event, region, topic, newest, picked_up, parts, vector FROM examples "
                              "ORDER BY newest DESC, event, region LIMIT ?", (MAX_EXAMPLES,)).fetchall()
        return [{"event": e, "region": r, "topic": t, "newest": n, "picked_up": y, "parts": json.loads(p), "vector": _unpack(v)}
                for e, r, t, n, y, p, v in rows]


    # --- versions of the ranking ---

    def model(self) -> Model:
        with self._db() as db:
            row = db.execute("SELECT model FROM versions JOIN active USING (version)").fetchone()
        return Model.from_dict(json.loads(row[0])) if row else Model(created_at=0)

    def next_version(self) -> int:
        with self._db() as db:
            return max(1, db.execute("SELECT coalesce(max(version), 1) FROM versions").fetchone()[0]) + 1

    def record_attempt(self, now: float, current: Model, candidate: Model, verdict: dict) -> None:
        with self._db() as db:
            db.execute("INSERT INTO versions VALUES (?, ?, ?, ?, ?, ?, ?)",
                       (candidate.version, now, current.version, int(verdict["accepted"]), json.dumps(candidate.to_dict()),
                        json.dumps(verdict["gates"]), json.dumps(verdict["evidence"])))
            if verdict["accepted"]:
                self._activate(db, candidate.version, now, "Passed every test")

    @staticmethod
    def _activate(db, version: int, now: float, why: str) -> None:
        db.execute("INSERT INTO active VALUES (1, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET version = excluded.version, "
                   "since = excluded.since, why = excluded.why", (version, now, why))

    def restore(self, version: int) -> None:
        """Go back to any version that was live before. Version 1 is the ranking before it learned anything."""
        with self._db() as db:
            if version == 1:
                db.execute("DELETE FROM active")
                return
            if not db.execute("SELECT 1 FROM versions WHERE version = ? AND accepted = 1", (version,)).fetchone():
                raise ValueError(f"Version {version} was never live.")
            self._activate(db, version, time.time(), "Restored by hand")

    def last_attempt_at(self) -> float:
        with self._db() as db:
            return db.execute("SELECT coalesce(max(tried_at), 0) FROM versions").fetchone()[0]

    def history(self, limit: int = 60) -> dict:
        """Every attempt, newest first, with its evidence. Learned story meanings are left out: they are not readable."""
        with self._db() as db:
            rows = db.execute("SELECT version, tried_at, parent, accepted, model, gates, evidence FROM versions "
                              "ORDER BY version DESC LIMIT ?", (limit,)).fetchall()
            active = db.execute("SELECT version, since, why FROM active").fetchone()
            examples = db.execute("SELECT count(DISTINCT event), count(*) FROM examples").fetchone()
        return {"active": {"version": active[0], "since": active[1], "why": active[2]} if active else {"version": 1, "since": None, "why": "Starting point"},
                "examples": {"events": examples[0], "checks": examples[1]},
                "starting_weights": Model().weights,
                "attempts": [{"version": v, "tried_at": t, "parent": p, "accepted": bool(a), "weights": json.loads(m)["weights"],
                              "gates": json.loads(g), "evidence": json.loads(e)} for v, t, p, a, m, g, e in rows]}
