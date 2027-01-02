//! SQLite storage: recent articles, the current digest, what readers taught us and every version of the ranking.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use serde_json::{Map, Value, json};

use crate::article::Article;
use crate::digest::Model;
use crate::embed::Failure;
use crate::rules::RULES;
use crate::feeds::Memory;
use crate::hindsight::{Judged, Scored};
use crate::learn::{Example, OpenPair, Side, Verdict, VoteExample};
use crate::outside::Headline;
use crate::score::Levels;
use crate::text::{day_of, stamp};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS articles (
  id TEXT PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, outlet TEXT NOT NULL,
  region TEXT NOT NULL, topic TEXT NOT NULL, published REAL NOT NULL, vector BLOB, story_id TEXT, lang TEXT NOT NULL DEFAULT 'en');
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
";
const DAY: f64 = 86400.0;
const KEEP_HISTORY: f64 = 400.0 * DAY; // headlines and scores only, to learn later which stories turned out to matter
const LEARN_DAYS: f64 = 60.0; // how far back hindsight learns
const KEEP: f64 = 30.0 * DAY; // for examples, opens and the parts behind them
/// Each holds 384 numbers, and a phone has less memory.
const MAX_EXAMPLES: usize = if cfg!(any(target_os = "android", target_os = "ios")) { 12_000 } else { 60_000 };

fn pack(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|x| half::f16::from_f32(*x).to_le_bytes()).collect()
}

fn unpack(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(2).map(|b| half::f16::from_le_bytes([b[0], b[1]]).to_f32()).collect()
}

/// A column that holds JSON.
fn parsed<T: serde::de::DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(column)?).map_err(|e| rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, e.into()))
}

fn text(value: &impl serde::Serialize) -> Result<String, Failure> {
    Ok(serde_json::to_string(value)?)
}

/// A story as it was first scored on a day.
pub struct StoryDay<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub topic: &'a str,
    pub score: f64,
    pub field: f64,
    pub outlets: i64,
    pub reports: i64,
    pub regions: i64,
    pub parts: &'a Levels,
    pub vector: &'a [f32],
}

pub struct Saved {
    pub articles: Vec<Article>,
    pub vectors: Vec<Option<Vec<f32>>>,
    pub story_ids: Vec<Option<String>>,
}

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Store, Failure> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(15))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.execute_batch(SCHEMA)?;
        // A file from before feeds in other languages
        if !db.prepare("SELECT 1 FROM pragma_table_info('articles') WHERE name = 'lang'")?.exists([])? {
            db.execute("ALTER TABLE articles ADD COLUMN lang TEXT NOT NULL DEFAULT 'en'", [])?;
        }
        Ok(Store(db))
    }

    /// Insert or update. The first publication time seen is kept, so that undated items do not look new forever.
    pub fn add_articles(&mut self, articles: &[Article]) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        {
            let mut add = all.prepare("INSERT INTO articles (id, url, title, summary, outlet, region, topic, published, lang) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT (id) DO UPDATE SET vector = CASE WHEN title = excluded.title AND summary = excluded.summary THEN vector END,
                title = excluded.title, summary = excluded.summary, topic = CASE WHEN excluded.topic <> '' THEN excluded.topic ELSE topic END")?;
            for a in articles {
                add.execute(params![a.id, a.url, a.title, a.summary, a.outlet, a.region, a.topic, a.published, a.lang])?;
            }
        }
        Ok(all.commit()?)
    }

    pub fn recent(&self, since: f64) -> Result<Saved, Failure> {
        let mut saved = Saved { articles: vec![], vectors: vec![], story_ids: vec![] };
        let mut query = self.0.prepare("SELECT id, url, title, summary, outlet, region, topic, published, lang, vector, story_id FROM articles WHERE published >= ? ORDER BY id")?;
        let mut rows = query.query([since])?;
        while let Some(r) = rows.next()? {
            saved.articles.push(Article {
                id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, summary: r.get(3)?, outlet: r.get(4)?, region: r.get(5)?,
                topic: r.get(6)?, published: r.get(7)?, lang: r.get(8)?,
            });
            let blob: Option<Vec<u8>> = r.get(9)?;
            saved.vectors.push(blob.map(|b| b.chunks_exact(4).map(|n| f32::from_le_bytes(n.try_into().unwrap())).collect()));
            saved.story_ids.push(r.get(10)?);
        }
        Ok(saved)
    }

    pub fn save_vectors<'a>(&mut self, rows: impl Iterator<Item = (&'a str, &'a [f32])>) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for (id, v) in rows {
            all.prepare_cached("UPDATE articles SET vector = ? WHERE id = ?")?
                .execute(params![v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>(), id])?;
        }
        Ok(all.commit()?)
    }

    pub fn feed_memory(&self) -> Result<HashMap<String, Memory>, Failure> {
        let mut query = self.0.prepare("SELECT url, memory FROM feeds")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.flatten().map(|(url, text)| (url, serde_json::from_str(&text).unwrap_or_default())).collect())
    }

    pub fn save_feed_memory(&mut self, memory: &HashMap<String, Memory>) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for (url, m) in memory {
            all.prepare_cached("INSERT INTO feeds VALUES (?, ?) ON CONFLICT (url) DO UPDATE SET memory = excluded.memory")?
                .execute(params![url, serde_json::to_string(m)?])?;
        }
        Ok(all.commit()?)
    }

    /// {story id: [change, ...]}, oldest first.
    pub fn developments(&self) -> Result<HashMap<String, Vec<Value>>, Failure> {
        let mut found: HashMap<String, Vec<Value>> = HashMap::new();
        let mut query = self.0.prepare("SELECT story_id, at, kind, body FROM developments ORDER BY at, rowid")?;
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            let mut line = Map::from_iter([("at".to_string(), json!(r.get::<_, f64>(1)?)), ("kind".to_string(), json!(r.get::<_, String>(2)?))]);
            line.extend(serde_json::from_str::<Map<String, Value>>(&r.get::<_, String>(3)?)?);
            found.entry(r.get(0)?).or_default().push(line.into());
        }
        Ok(found)
    }

    pub fn add_developments(&mut self, rows: &[(String, Value)], now: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for (story, line) in rows {
            let body: Map<String, Value> = line.as_object().into_iter().flatten().filter(|(k, _)| *k != "at" && *k != "kind").map(|(k, v)| (k.clone(), v.clone())).collect();
            all.prepare_cached("INSERT INTO developments VALUES (?, ?, ?, ?, ?)")?
                .execute(params![story, line["at"].as_f64(), line["kind"].as_str(), serde_json::to_string(&body)?, now])?;
        }
        // A story is forgotten 30 days after its last change.
        all.execute("DELETE FROM developments WHERE story_id IN (SELECT story_id FROM developments GROUP BY story_id HAVING max(noted) < ?)", [now - KEEP])?;
        Ok(all.commit()?)
    }

    pub fn save_digest(&mut self, digest: &Value, story_ids: &[(String, String)], now: f64, drop_before: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for (article, story) in story_ids {
            all.prepare_cached("UPDATE articles SET story_id = ? WHERE id = ?")?.execute(params![story, article])?;
        }
        // No summaries: the archive needs to know what was covered, not what was said.
        all.execute("INSERT OR REPLACE INTO archive SELECT id, title, url, outlet, region, topic, published, story_id FROM articles WHERE published < ?", [drop_before])?;
        all.execute("DELETE FROM articles WHERE published < ?", [drop_before])?;
        all.execute("DELETE FROM archive WHERE published < ?", [now - KEEP_HISTORY])?;
        all.execute("INSERT INTO digest VALUES (1, ?, ?) ON CONFLICT (id) DO UPDATE SET generated_at = excluded.generated_at, body = excluded.body",
                    params![now, serde_json::to_string(digest)?])?;
        Ok(all.commit()?)
    }

    pub fn digest(&self) -> Result<Option<Value>, Failure> {
        Ok(self.0.query_row("SELECT body FROM digest WHERE id = 1", [], |r| parsed(r, 0)).optional()?)
    }

    pub fn digest_stamp(&self) -> Result<Option<f64>, Failure> {
        Ok(self.0.query_row("SELECT generated_at FROM digest WHERE id = 1", [], |r| r.get(0)).optional()?)
    }

    fn list<T>(&self, sql: &str, values: impl Params, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>, Failure> {
        Ok(self.0.prepare_cached(sql)?.query_map(values, read)?.collect::<Result<_, _>>()?)
    }

    /// {article id: (source title, title, summary)}. An empty title means it could not be translated well enough.
    pub fn translations(&self) -> Result<HashMap<String, (String, String, String)>, Failure> {
        Ok(self.list("SELECT id, source, title, summary FROM translations", [], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.into_iter().collect())
    }

    /// (article id, source title, title, summary)
    pub fn save_translations(&mut self, rows: &[(&str, &str, &str, &str)], now: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for (id, source, title, summary) in rows {
            all.prepare_cached("INSERT OR REPLACE INTO translations VALUES (?, ?, ?, ?, ?)")?.execute(params![id, source, title, summary, now])?;
        }
        all.execute("DELETE FROM translations WHERE made < ?", [now - 14.0 * DAY])?;
        Ok(all.commit()?)
    }

    // --- what readers send ---

    /// direction: 1 should rank higher, -1 lower, 0 removes the vote.
    pub fn vote(&mut self, story: &str, title: &str, score: f64, voter: &str, direction: i64, now: f64) -> Result<(), Failure> {
        if direction == 0 {
            self.0.execute("DELETE FROM votes WHERE story_id = ? AND voter = ?", [story, voter])?;
        } else {
            self.0.execute("INSERT INTO votes VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (story_id, voter) DO UPDATE SET
                direction = excluded.direction, created_at = excluded.created_at", params![story, voter, direction, title, score, now])?;
        }
        Ok(())
    }

    /// (title, score, votes for higher, votes for lower), most voted first.
    pub fn votes(&self) -> Result<Vec<(String, f64, i64, i64)>, Failure> {
        self.list("SELECT max(title), avg(score), sum(direction = 1), sum(direction = -1) FROM votes GROUP BY story_id ORDER BY count(*) DESC", [],
                  |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
    }

    /// Counts that one story was opened and another, higher up in the same topic, was not. Nothing about the reader is kept.
    pub fn add_opens(&mut self, pairs: &[(String, String)], now: f64) -> Result<usize, Failure> {
        let (all, mut good) = (self.0.transaction()?, 0);
        for (opened, skipped) in pairs.iter().filter(|(a, b)| a != b) {
            let topic = |story: &str| all.query_row("SELECT topic FROM story_parts WHERE story_id = ?", [story], |r| r.get::<_, String>(0)).optional();
            let (a, b) = (topic(opened)?, topic(skipped)?);
            if a.is_some() && a == b {
                all.execute("INSERT INTO opens VALUES (?, ?, ?, 1) ON CONFLICT (day, opened, skipped) DO UPDATE SET count = count + 1", params![day_of(now), opened, skipped])?;
                good += 1;
            }
        }
        all.execute("DELETE FROM opens WHERE day < ?", [day_of(now - KEEP)])?;
        all.commit()?;
        Ok(good)
    }

    // --- the past ---

    /// The first score a story gets each day. Later scores know more, so they would be no test of foresight.
    pub fn save_story_day(&mut self, stories: &[StoryDay], version: i64, now: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for s in stories {
            all.prepare_cached("INSERT OR IGNORE INTO story_days VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, NULL)")?.execute(params![
                day_of(now), s.id, s.title, s.topic, s.score, s.field, text(s.parts)?, s.outlets, s.reports, s.regions, version, pack(s.vector)])?;
        }
        all.execute("UPDATE story_days SET vector = NULL WHERE vector IS NOT NULL AND day < ?", [day_of(now - (LEARN_DAYS + 10.0) * DAY)])?;
        all.execute("DELETE FROM story_days WHERE day < ?", [day_of(now - KEEP_HISTORY)])?;
        Ok(all.commit()?)
    }

    /// Days on which the app was running, oldest first.
    pub fn days_saved(&self) -> Result<Vec<String>, Failure> {
        self.list("SELECT DISTINCT day FROM story_days ORDER BY day", [], |r| r.get(0))
    }

    pub fn unjudged_days(&self) -> Result<Vec<String>, Failure> {
        self.list("SELECT DISTINCT day FROM story_days WHERE judged = 0 ORDER BY day", [], |r| r.get(0))
    }

    /// Counts the outlets that still published on each story of `day` between two times. None: the day cannot be judged.
    pub fn judge_day(&mut self, day: &str, between: Option<(f64, f64)>) -> Result<(), Failure> {
        let mut later: HashMap<String, i64> = HashMap::new();
        if let Some((begin, end)) = between {
            later = self.list("SELECT story_id, count(DISTINCT outlet) FROM (SELECT story_id, outlet FROM articles WHERE published >= ?1 AND published < ?2
                UNION SELECT story_id, outlet FROM archive WHERE published >= ?1 AND published < ?2) WHERE story_id IS NOT NULL GROUP BY story_id", [begin, end],
                |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        }
        let stories: Vec<String> = self.list("SELECT story_id FROM story_days WHERE day = ?", [day], |r| r.get(0))?;
        let all = self.0.transaction()?;
        for story in stories {
            let count = between.map(|_| later.get(&story).copied().unwrap_or(0));
            all.prepare_cached("UPDATE story_days SET judged = 1, later = ? WHERE day = ? AND story_id = ?")?.execute(params![count, day, story])?;
        }
        Ok(all.commit()?)
    }

    /// Every story of the 60 newest judged days.
    pub fn judged_scores(&self) -> Result<Vec<Scored>, Failure> {
        self.list("SELECT day, title, score, outlets, later FROM story_days WHERE later IS NOT NULL AND day IN
            (SELECT DISTINCT day FROM story_days WHERE later IS NOT NULL ORDER BY day DESC LIMIT 60) ORDER BY rowid", [],
            |r| Ok(Scored { day: r.get(0)?, title: r.get(1)?, score: r.get(2)?, outlets: r.get(3)?, later: r.get(4)? }))
    }

    pub fn judged_stories(&self, now: f64) -> Result<Vec<Judged>, Failure> {
        self.list("SELECT day, story_id, topic, parts, vector, later FROM story_days WHERE later IS NOT NULL AND vector IS NOT NULL AND day >= ? ORDER BY day, story_id",
                  [day_of(now - (LEARN_DAYS + 8.0) * DAY)], |r| Ok(Judged { day: r.get(0)?, story: r.get(1)?, topic: r.get(2)?, parts: parsed(r, 3)?,
                                                                           vector: unpack(&r.get::<_, Vec<u8>>(4)?), later: r.get(5)? }))
    }

    // --- proof for claims that a story is under-reported ---

    /// (outlet, title, url, published) of everything our own outlets published after `since`, archive included.
    pub fn headlines(&self, since: f64) -> Result<Vec<(String, String, String, f64)>, Failure> {
        self.list("SELECT outlet, title, url, published FROM articles WHERE published >= ?1 UNION SELECT outlet, title, url, published FROM archive WHERE published >= ?1",
                  [since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
    }

    /// One file of headlines from elsewhere. Headlines are kept as long as a claim looks back, plus a week.
    pub fn save_outside(&mut self, name: &str, rows: &[Headline], sites: &HashSet<String>, size: usize, now: f64) -> Result<(), Failure> {
        let (all, old) = (self.0.transaction()?, now - 21.0 * DAY);
        for h in rows {
            all.prepare_cached("INSERT INTO outside VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (key) DO UPDATE SET
                sites = sites + excluded.sites, published = min(published, excluded.published)")?
                .execute(params![h.key, h.title, h.url, h.site, h.lang, h.published, text(&crate::outside::kind_names(h.kinds))?, text(&RULES.names(&h.places))?, h.sites])?;
        }
        for site in sites {
            all.prepare_cached("INSERT INTO outside_sites VALUES (?, ?) ON CONFLICT (site) DO UPDATE SET seen = excluded.seen")?.execute(params![site, now])?;
        }
        all.execute("INSERT OR REPLACE INTO outside_files VALUES (?, ?, ?)", params![name, size as i64, now])?;
        all.execute("DELETE FROM outside WHERE published < ?", [old])?;
        all.execute("DELETE FROM outside_files WHERE name < ?", [stamp(old)])?;
        all.execute("DELETE FROM outside_sites WHERE seen < ?", [old])?;
        Ok(all.commit()?)
    }

    pub fn outside_files(&self) -> Result<HashSet<String>, Failure> {
        Ok(self.list("SELECT name FROM outside_files", [], |r| r.get(0))?.into_iter().collect())
    }

    pub fn outside_sites(&self) -> Result<i64, Failure> {
        Ok(self.0.query_row("SELECT count(*) FROM outside_sites", [], |r| r.get(0))?)
    }

    pub fn outside_headlines(&self, since: f64) -> Result<Vec<Headline>, Failure> {
        self.list("SELECT key, title, url, site, lang, published, kinds, places, sites FROM outside WHERE published >= ? ORDER BY published", [since], |r| {
            let (kinds, places): (Vec<String>, Vec<String>) = (parsed(r, 6)?, parsed(r, 7)?);
            Ok(Headline { key: r.get(0)?, title: r.get(1)?, url: r.get(2)?, site: r.get(3)?, lang: r.get(4)?, published: r.get(5)?,
                          kinds: crate::outside::kinds_named(&kinds), places: RULES.places(places.iter().map(String::as_str)), sites: r.get(8)? })
        })
    }

    /// Every claim as it was first made. A later refresh may not improve it after the fact.
    pub fn save_claims(&mut self, claims: &[Value], now: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for c in claims {
            all.execute("INSERT OR IGNORE INTO claims VALUES (?, ?, ?, ?, NULL)", params![c["id"].as_str(), day_of(now), text(c)?, now])?;
        }
        all.execute("DELETE FROM claims WHERE made < ?", [now - KEEP_HISTORY])?;
        Ok(all.commit()?)
    }

    /// Newest first, with "day" and "correct", which is null until someone has checked the claim by hand.
    pub fn claims(&self) -> Result<Vec<Value>, Failure> {
        self.list("SELECT body, day, correct FROM claims ORDER BY made DESC, story_id", [], |r| {
            let mut claim: Value = parsed(r, 0)?;
            (claim["day"], claim["correct"]) = (json!(r.get::<_, String>(1)?), json!(r.get::<_, Option<bool>>(2)?));
            Ok(claim)
        })
    }

    pub fn judge_claim(&mut self, story: &str, correct: bool) -> Result<bool, Failure> {
        Ok(self.0.execute("UPDATE claims SET correct = ? WHERE story_id = ?", params![correct, story])? > 0)
    }

    // --- the daily exam ---

    /// What the app showed last on a day. Only ever written for today. `stories` holds {"id", "title", "score"}.
    pub fn save_front_page(&mut self, day: &str, stories: &[Value], now: f64) -> Result<(), Failure> {
        self.0.execute("INSERT OR REPLACE INTO front_pages VALUES (?, ?, ?)", params![day, now, text(&stories)?])?;
        self.0.execute("DELETE FROM front_pages WHERE at < ?", [now - KEEP_HISTORY])?;
        Ok(())
    }

    pub fn front_page(&self, day: &str) -> Result<Vec<Value>, Failure> {
        Ok(self.0.query_row("SELECT stories FROM front_pages WHERE day = ?", [day], |r| parsed(r, 0)).optional()?.unwrap_or_default())
    }

    pub fn front_page_days(&self) -> Result<Vec<String>, Failure> {
        self.list("SELECT day FROM front_pages ORDER BY day", [], |r| r.get(0))
    }

    /// Every headline the app ranked that day.
    pub fn titles_of_day(&self, day: &str) -> Result<Vec<String>, Failure> {
        self.list("SELECT title FROM story_days WHERE day = ? ORDER BY score DESC", [day], |r| r.get(0))
    }

    pub fn save_exam(&mut self, day: &str, body: &Value, settled: bool, now: f64) -> Result<(), Failure> {
        self.0.execute("INSERT OR REPLACE INTO exams VALUES (?, ?, ?, ?)", params![day, now, settled, text(body)?])?;
        Ok(())
    }

    /// Newest day first, with "day", "at" and "final".
    pub fn exams(&self) -> Result<Vec<Value>, Failure> {
        self.list("SELECT day, at, final, body FROM exams ORDER BY day DESC", [], |r| {
            let mut exam = Map::from_iter([("day".into(), json!(r.get::<_, String>(0)?)), ("at".into(), json!(r.get::<_, f64>(1)?)), ("final".into(), json!(r.get::<_, bool>(2)?))]);
            exam.extend(parsed::<Map<String, Value>>(r, 3)?);
            Ok(exam.into())
        })
    }

    pub fn save_rival(&mut self, day: &str, name: &str, titles: &[String]) -> Result<(), Failure> {
        self.0.execute("INSERT OR REPLACE INTO exam_rivals VALUES (?, ?, ?)", params![day, name, text(&titles)?])?;
        Ok(())
    }

    pub fn rivals(&self, day: &str) -> Result<Vec<(String, Vec<String>)>, Failure> {
        self.list("SELECT name, titles FROM exam_rivals WHERE day = ? ORDER BY rowid", [day], |r| Ok((r.get(0)?, parsed(r, 1)?)))
    }

    // --- what the ranking learns from ---

    /// The parts of each story, so that later votes and opens can be learned from: (id, topic, world parts, field parts, vector).
    pub fn save_story_parts<'a>(&mut self, rows: impl Iterator<Item = (&'a str, &'a str, &'a Levels, &'a Levels, &'a [f32])>, now: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for (id, topic, world, field, vector) in rows {
            all.prepare_cached("INSERT OR REPLACE INTO story_parts VALUES (?, ?, ?, ?, ?, ?)")?.execute(params![id, topic, text(world)?, text(field)?, pack(vector), now])?;
        }
        all.execute("DELETE FROM story_parts WHERE updated < ?", [now - KEEP])?;
        Ok(all.commit()?)
    }

    pub fn open_pairs(&self) -> Result<Vec<OpenPair>, Failure> {
        self.list("SELECT a.topic, sum(o.count), a.field, a.vector, b.field, b.vector FROM opens o JOIN story_parts a ON a.story_id = o.opened
            JOIN story_parts b ON b.story_id = o.skipped GROUP BY o.opened, o.skipped", [], |r| {
            let side = |at| Ok::<_, rusqlite::Error>(Side { parts: parsed(r, at)?, vector: unpack(&r.get::<_, Vec<u8>>(at + 1)?) });
            Ok(OpenPair { topic: r.get(0)?, count: r.get(1)?, opened: side(2)?, skipped: side(4)? })
        })
    }

    pub fn vote_examples(&self) -> Result<Vec<VoteExample>, Failure> {
        self.list("SELECT v.voter, v.direction, s.world, s.vector FROM votes v JOIN story_parts s USING (story_id)", [],
                  |r| Ok(VoteExample { voter: r.get(0)?, higher: r.get::<_, i64>(1)? > 0, side: Side { parts: parsed(r, 2)?, vector: unpack(&r.get::<_, Vec<u8>>(3)?) } }))
    }

    pub fn add_examples(&mut self, rows: &[Example], now: f64) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        for r in rows {
            all.prepare_cached("INSERT OR REPLACE INTO examples VALUES (?, ?, ?, ?, ?, ?, ?)")?
                .execute(params![r.event, r.region, r.topic, r.newest, r.picked_up, text(&r.side.parts)?, pack(&r.side.vector)])?;
        }
        all.execute("DELETE FROM examples WHERE newest < ?", [now - KEEP])?;
        Ok(all.commit()?)
    }

    pub fn examples(&self) -> Result<Vec<Example>, Failure> {
        self.list("SELECT event, region, topic, newest, picked_up, parts, vector FROM examples ORDER BY newest DESC, event, region LIMIT ?", [MAX_EXAMPLES as i64],
                  |r| Ok(Example { event: r.get(0)?, region: r.get(1)?, topic: r.get(2)?, newest: r.get(3)?, picked_up: r.get(4)?,
                                   side: Side { parts: parsed(r, 5)?, vector: unpack(&r.get::<_, Vec<u8>>(6)?) } }))
    }

    // --- versions of the ranking ---

    pub fn model(&self) -> Result<Model, Failure> {
        Ok(self.0.query_row("SELECT model FROM versions JOIN active USING (version)", [], |r| parsed(r, 0)).optional()?.unwrap_or_default())
    }

    pub fn next_version(&self) -> Result<i64, Failure> {
        Ok(self.0.query_row("SELECT max(1, coalesce(max(version), 1)) + 1 FROM versions", [], |r| r.get(0))?)
    }

    pub fn record_attempt(&mut self, now: f64, parent: i64, candidate: &Model, verdict: &Verdict) -> Result<(), Failure> {
        let all = self.0.transaction()?;
        all.execute("INSERT INTO versions VALUES (?, ?, ?, ?, ?, ?, ?)", params![candidate.version, now, parent, verdict.accepted(), text(candidate)?, text(&verdict.gates)?, text(&verdict.evidence)?])?;
        if verdict.accepted() {
            activate(&all, candidate.version, now, "Passed every test")?;
        }
        Ok(all.commit()?)
    }

    /// Goes back to any version that was live before. Version 1 is the ranking before it learned anything.
    pub fn restore(&mut self, version: i64, now: f64) -> Result<(), Failure> {
        if version == 1 {
            self.0.execute("DELETE FROM active", [])?;
            return Ok(());
        }
        if !self.0.prepare("SELECT 1 FROM versions WHERE version = ? AND accepted = 1")?.exists([version])? {
            return Err(format!("Version {version} was never live.").into());
        }
        activate(&self.0, version, now, "Restored by hand")
    }

    pub fn last_attempt_at(&self) -> Result<f64, Failure> {
        Ok(self.0.query_row("SELECT coalesce(max(tried_at), 0) FROM versions", [], |r| r.get(0))?)
    }

    /// The 60 newest attempts with their evidence. Learned story meanings are left out: they are not readable.
    pub fn history(&self) -> Result<Value, Failure> {
        let attempts = self.list("SELECT version, tried_at, parent, accepted, model, gates, evidence FROM versions ORDER BY version DESC LIMIT 60", [], |r| {
            let model: Value = parsed(r, 4)?;
            Ok(json!({"version": r.get::<_, i64>(0)?, "tried_at": r.get::<_, f64>(1)?, "parent": r.get::<_, i64>(2)?, "accepted": r.get::<_, bool>(3)?,
                      "weights": model["weights"], "gates": parsed::<Value>(r, 5)?, "evidence": parsed::<Value>(r, 6)?}))
        })?;
        let active = self.0.query_row("SELECT version, since, why FROM active", [], |r| Ok(json!({"version": r.get::<_, i64>(0)?, "since": r.get::<_, f64>(1)?, "why": r.get::<_, String>(2)?}))).optional()?;
        let (events, checks): (i64, i64) = self.0.query_row("SELECT count(DISTINCT event), count(*) FROM examples", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(json!({"active": active.unwrap_or_else(|| json!({"version": 1, "since": null, "why": "Starting point"})),
                  "examples": {"events": events, "checks": checks}, "starting_weights": Model::default().weights, "attempts": attempts}))
    }
}

fn activate(db: &Connection, version: i64, now: f64, why: &str) -> Result<(), Failure> {
    db.execute("INSERT INTO active VALUES (1, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET version = excluded.version, since = excluded.since, why = excluded.why", params![version, now, why])?;
    Ok(())
}
