"""SQLite storage: recent articles, the current digest and readers' votes."""

import json
import sqlite3
import time
from contextlib import contextmanager
from dataclasses import astuple, fields
from pathlib import Path

import numpy as np

from .feeds import Article

_COLUMNS = [f.name for f in fields(Article)]
_SCHEMA = """
CREATE TABLE IF NOT EXISTS articles (
  id TEXT PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, outlet TEXT NOT NULL,
  region TEXT NOT NULL, topic TEXT NOT NULL, published REAL NOT NULL, vector BLOB, story_id TEXT);
CREATE INDEX IF NOT EXISTS articles_published ON articles (published);
CREATE TABLE IF NOT EXISTS digest (id INTEGER PRIMARY KEY CHECK (id = 1), generated_at REAL NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS votes (
  story_id TEXT NOT NULL, voter TEXT NOT NULL, direction INTEGER NOT NULL CHECK (direction IN (-1, 1)),
  title TEXT NOT NULL, score REAL NOT NULL, created_at REAL NOT NULL, PRIMARY KEY (story_id, voter));
"""


class Store:
    def __init__(self, path):
        self.path = str(path)
        Path(self.path).parent.mkdir(parents=True, exist_ok=True)
        with self._db() as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.executescript(_SCHEMA)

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
                "title = excluded.title, summary = excluded.summary",
                [astuple(a) for a in articles])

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
            db.execute("DELETE FROM articles WHERE published < ?", (drop_before,))
            db.execute("INSERT INTO digest VALUES (1, ?, ?) ON CONFLICT (id) DO UPDATE SET "
                       "generated_at = excluded.generated_at, body = excluded.body",
                       (digest["generated_at"], json.dumps(digest, ensure_ascii=False)))

    def digest(self) -> dict | None:
        with self._db() as db:
            row = db.execute("SELECT body FROM digest WHERE id = 1").fetchone()
        return json.loads(row[0]) if row else None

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
