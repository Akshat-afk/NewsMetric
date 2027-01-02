//! Every question the pages ask, answered from the database. The web server and the phone apps both use this.
//!
//! Readers are anonymous. A vote carries a random id made in the browser. Opens arrive as "this story was opened, that one above it was
//! not", with no id at all. Addresses are used in memory to limit abuse and are never stored.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use flate2::{Compression, write::GzEncoder};
use serde_json::{Map, Value, json};

use crate::embed::Failure;
use crate::exam;
use crate::hindsight::{DAY, track_record, window};
use crate::log;
use crate::store::Store;
use crate::text::start_of;

pub const MAX_BODY: usize = 4096;
const HOUR: f64 = 3600.0;
const VOTES: usize = 200; // in an hour, from one address
const OPENS: usize = 600;

/// JSON, and for the digest also its compressed form and a tag that changes with it.
#[derive(Clone, Default)]
pub struct Answer {
    pub status: u16,
    pub body: Arc<Vec<u8>>,
    pub packed: Option<Arc<Vec<u8>>>,
    pub tag: Option<String>,
}

fn answer(status: u16, body: Value) -> Answer {
    Answer { status, body: Arc::new(body.to_string().into_bytes()), ..Answer::default() }
}

pub fn refuse(status: u16, why: &str) -> Answer {
    answer(status, json!({"detail": why}))
}

/// At most so many in an hour from each address, counted in memory.
#[derive(Default)]
struct Limit {
    hour: i64,
    counts: HashMap<String, usize>,
}

impl Limit {
    fn allows(&mut self, address: &str, amount: usize, most: usize, now: f64) -> bool {
        let hour = (now / HOUR) as i64;
        if hour != self.hour {
            (self.hour, self.counts) = (hour, HashMap::new());
        }
        let count = self.counts.entry(address.into()).or_default();
        *count += amount;
        *count <= most
    }
}

/// The current digest, ready to send. Read from the database again only when a refresh has replaced it.
#[derive(Default)]
struct Ready {
    stamp: Option<f64>,
    stories: HashMap<String, Value>,
    digest: Answer,
    /// The track record and the exams: they change only with a refresh
    past: Option<(Value, Value)>,
}

pub struct Api {
    store: Mutex<Store>,
    ready: Mutex<Ready>,
    votes: Mutex<Limit>,
    opens: Mutex<Limit>,
    pub clock: Box<dyn Fn() -> f64 + Send + Sync>,
}

fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the list needs. The rest is fetched when a reader opens the story's details. None for a story saved by a much older version.
pub fn card(story: &Value) -> Option<Value> {
    let bar = |parts: &Value| -> Option<Vec<Value>> {
        Some(parts.as_array()?.iter().filter(|p| p["points"].as_f64() > Some(0.0)).map(|p| json!([p["name"], p["points"]])).collect())
    };
    let parts = story["parts"].as_array()?;
    let part = |key: &str| parts.iter().find(|p| p["key"] == key);
    let level = |key: &str| part(key).and_then(|p| p["level"].as_f64()).unwrap_or(0.0);
    let reasons = [("severity", level("severity") > 0.0), ("scope", true), ("novelty", level("novelty") >= 2.0), ("persistence", level("persistence") >= 2.0)];
    let why: Vec<&Value> = reasons.into_iter().filter(|(_, said)| *said).filter_map(|(key, _)| Some(&part(key)?["reason"])).take(3).collect();
    let (first, field) = (story["sources"].get(0)?, story.get("field")?);
    let mut card = Map::new();
    for key in ["id", "title", "summary", "topic", "interests", "score", "countries", "touches", "outlet_count", "report_count", "regions", "first", "updated"] {
        card.insert(key.into(), story.get(key)?.clone());
    }
    let changes: Vec<Value> = story.get("developments")?.as_array()?.iter().map(|d| {
        ["at", "kind", "value", "text"].iter().filter_map(|k| Some((k.to_string(), d.get(*k)?.clone()))).collect::<Map<_, _>>().into()
    }).collect();
    for (key, value) in [
        ("field", field["score"].clone()), ("severity", part("severity")?["level"].clone()), ("url", first["url"].clone()), ("outlet", first["outlet"].clone()),
        ("language", first["language"].clone()), ("changes", changes.into()), ("bar", json!(bar(&story["parts"])?)), ("field_bar", json!(bar(&field["parts"])?)), ("why", json!(why)),
    ] {
        card.insert(key.into(), value);
    }
    Some(card.into())
}

impl Api {
    pub fn open(db: &Path) -> Result<Api, Failure> {
        Ok(Api { store: Mutex::new(Store::open(db)?), ready: Mutex::default(), votes: Mutex::default(), opens: Mutex::default(), clock: Box::new(crate::unix) })
    }

    /// The digest, read again when a refresh has replaced it. `stamp` is None while there is nothing to show.
    fn ready(&self) -> Result<MutexGuard<'_, Ready>, Failure> {
        let (mut ready, store) = (hold(&self.ready), hold(&self.store));
        let stamp = store.digest_stamp()?;
        if stamp.is_none() || stamp == ready.stamp {
            return Ok(ready);
        }
        let mut digest = store.digest()?.unwrap_or_default();
        let stories = match digest["stories"].take() { Value::Array(list) => list, _ => vec![] };
        // None: written by an older version. The next refresh replaces it
        if let Some(cards) = stories.iter().map(card).collect::<Option<Vec<_>>>() {
            digest["stories"] = cards.into();
            if digest["under_reported_ready"] != true { // a digest saved by an older version has no proof for its claims
                (digest["under_reported_ready"], digest["under_reported"]) = (json!(false), json!([]));
            }
            let body = digest.to_string().into_bytes();
            let mut packed = GzEncoder::new(vec![], Compression::new(6));
            packed.write_all(&body)?;
            *ready = Ready {
                stamp, stories: stories.into_iter().map(|s| (s["id"].as_str().unwrap_or("").to_string(), s)).collect(), past: None,
                digest: Answer { status: 200, body: Arc::new(body), packed: Some(Arc::new(packed.finish()?)), tag: stamp.map(|s| format!("\"{s}\"")) },
            };
        }
        Ok(ready)
    }

    /// Answers a request. `body` is there for a POST; `address` is only used to limit how much one sender can do.
    pub fn answer(&self, path: &str, body: Option<&[u8]>, address: &str) -> Answer {
        self.route(path, body, address).unwrap_or_else(|error| {
            log(format!("{path} failed: {error}"));
            refuse(500, "Something went wrong.")
        })
    }

    fn route(&self, path: &str, body: Option<&[u8]>, address: &str) -> Result<Answer, Failure> {
        Ok(match (path, body) {
            ("/api/digest", None) => {
                let ready = self.ready()?;
                if ready.stamp.is_some() { ready.digest.clone() } else { answer(202, json!({"status": "collecting"})) }
            }
            ("/api/evolution", None) => self.evolution()?,
            ("/healthz", None) => {
                let stamp = hold(&self.store).digest_stamp()?;
                answer(200, json!({"ok": stamp.is_some(), "generated_at": stamp}))
            }
            ("/api/votes", Some(body)) => self.vote(body, address)?,
            ("/api/opens", Some(body)) => self.opened(body, address)?,
            ("/api/votes" | "/api/opens", None) | ("/api/digest" | "/api/evolution" | "/healthz", Some(_)) => refuse(405, "Method Not Allowed"),
            _ => match (path.strip_prefix("/api/stories/"), body) {
                (Some(id), None) => match self.ready()?.stories.get(id) {
                    Some(story) => answer(200, ["id", "parts", "field", "sources", "related", "developments"].iter().map(|k| (k.to_string(), story[*k].clone())).collect::<Map<_, _>>().into()),
                    None => gone(),
                },
                (Some(_), Some(_)) => refuse(405, "Method Not Allowed"),
                _ => refuse(404, "Not Found"),
            },
        })
    }

    fn vote(&self, body: &[u8], address: &str) -> Result<Answer, Failure> {
        let vote: Value = serde_json::from_slice(body).unwrap_or_default();
        let voter = vote["voter"].as_str().filter(|v| (16..=64).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let (Some(id), Some(voter), Some(direction @ -1..=1)) = (story_id(&vote["story_id"]), voter, vote["direction"].as_i64()) else {
            return Ok(refuse(422, "That is not a vote."));
        };
        let now = (self.clock)();
        if !hold(&self.votes).allows(address, 1, VOTES, now) {
            return Ok(refuse(429, "Too many requests. Try again later."));
        }
        let story = self.ready()?.stories.get(id).map(|s| (s["title"].as_str().unwrap_or("").to_string(), s["score"].as_f64().unwrap_or(0.0)));
        let Some((title, score)) = story else { return Ok(gone()) };
        hold(&self.store).vote(id, &title, score, voter, direction, now)?;
        Ok(Answer { status: 204, ..Answer::default() })
    }

    fn opened(&self, body: &[u8], address: &str) -> Result<Answer, Failure> {
        let opens: Value = serde_json::from_slice(body).unwrap_or_default();
        let pair = |p: &Value| match p.as_array().map(Vec::as_slice) { // (opened, skipped above it)
            Some([a, b]) => Some((story_id(a)?.to_string(), story_id(b)?.to_string())),
            _ => None,
        };
        let pairs = opens["pairs"].as_array().filter(|p| (1..=5).contains(&p.len())).and_then(|p| p.iter().map(pair).collect::<Option<Vec<_>>>());
        let Some(pairs) = pairs else { return Ok(refuse(422, "These are not opened stories.")) };
        let now = (self.clock)();
        if !hold(&self.opens).allows(address, pairs.len(), OPENS, now) {
            return Ok(refuse(429, "Too many requests. Try again later."));
        }
        hold(&self.store).add_opens(&pairs, now)?;
        Ok(Answer { status: 204, ..Answer::default() })
    }

    fn evolution(&self) -> Result<Answer, Failure> {
        let mut ready = self.ready()?;
        let store = hold(&self.store);
        let past = match ready.past.take() {
            Some(past) => past,
            None => {
                let (first, mut track) = (store.unjudged_days()?.into_iter().next(), track_record(&store.judged_scores()?));
                track["since"] = json!(first.as_deref().and_then(start_of));
                track["next"] = json!(first.as_deref().and_then(window).map_or((self.clock)() + 8.0 * DAY, |w| w.1));
                (track, exam::results(store.exams()?))
            }
        };
        let mut history = store.history()?;
        (history["track"], history["exam"]) = past.clone();
        ready.past = Some(past);
        Ok(answer(200, history))
    }
}

fn gone() -> Answer {
    refuse(404, "That story is no longer in the digest.")
}

fn story_id(value: &Value) -> Option<&str> {
    value.as_str().filter(|id| (1..=32).contains(&id.chars().count()))
}
