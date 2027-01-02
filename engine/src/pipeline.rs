//! One refresh: fetch, translate, rank, learn, save. Keeps the last digest when every feed fails.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::article::{Article, Read, Report};
use crate::claims::{Candidate, FEW, find_claims, hand_check};
use crate::digest::{KEEP_PER_STORY, Ranked, Status, build, changes};
use crate::embed::{Failure, Meaning};
use crate::events::WINDOW_HOURS;
use crate::exam::{self, hold_exams};
use crate::feeds::{Memory, fetch_all, is_news};
use crate::hindsight::judge_days;
use crate::learn::{Reference, build_examples, evolve};
use crate::log;
use crate::outside::{Get, keep_up};
use crate::rules::{RULES, Source};
use crate::settings::{Public, Settings};
use crate::store::{Saved, Store, StoryDay};
use crate::text::day_of;
use crate::topics::Topics;
use crate::translate::translate_articles;

const MAX_UNDER_REPORTED: usize = 12;
const LEARN_EVERY: f64 = 24.0 * 3600.0;
const SETTLED: f64 = 6.0 * 3600.0; // an event this old has been picked up by most outlets that will

/// How long each step of a refresh took, in seconds.
pub type Steps = Vec<(String, f64)>;
type Fetch = dyn Fn(&[Source], &mut HashMap<String, Memory>, f64) -> (Vec<Article>, Vec<Status>) + Send + Sync;
type Translate = dyn Fn(&[Article], &str) -> Result<Vec<(String, String)>, Failure> + Send + Sync;

/// What a refresh works with. Tests put their own feeds, model and clock here.
pub struct Pipeline {
    pub settings: Settings,
    pub meaning: Meaning,
    pub fetch: Box<Fetch>,
    pub translate: Box<Translate>,
    pub get: Box<Get>,
    pub clock: Box<dyn Fn() -> f64 + Send + Sync>,
    topics: Option<Topics>,
}

/// Reads a page. `contact` tells Wikipedia who is asking; others get the name of the program.
fn get(url: &str, contact: &str) -> Result<(u16, Vec<u8>), Failure> {
    let wikipedia = url.starts_with("https://en.wikipedia.org/");
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false)
        .user_agent(if wikipedia { format!("NewsMetric-bot/{} ({contact})", env!("CARGO_PKG_VERSION")) } else { crate::feeds::USER_AGENT.into() }).build().into();
    let mut answer = agent.get(url).call()?;
    Ok((answer.status().as_u16(), answer.body_mut().with_config().limit(40_000_000).read_to_vec()?))
}

impl Pipeline {
    pub fn new(settings: Settings) -> Pipeline {
        let contact = settings.contact.clone();
        Pipeline {
            settings, meaning: Meaning::usual(), fetch: Box::new(fetch_all), translate: Box::new(translate_articles),
            get: Box::new(move |url| get(url, &contact)), clock: Box::new(crate::unix), topics: None,
        }
    }

    pub fn refresh(&mut self, store: &mut Store) -> Result<Steps, Failure> {
        let result = self.run(store);
        self.meaning.close(); // it takes the most memory, and is not needed until the next refresh
        result
    }

    fn run(&mut self, store: &mut Store) -> Result<Steps, Failure> {
        let (started, mut steps) = (Instant::now(), Steps::new());
        let (mut memory, sources) = (store.feed_memory()?, self.settings.sources());
        let (found, statuses) = (self.fetch)(&sources, &mut memory, (self.clock)());
        if !statuses.iter().any(|s| s.ok) {
            return Err("No feed could be reached. The previous digest was kept.".into());
        }
        let (english, foreign): (Vec<Article>, Vec<Article>) = found.into_iter().partition(|a| a.lang == "en");
        store.add_articles(&english)?;
        steps.push(("fetch feeds".into(), started.elapsed().as_secs_f64()));
        if !foreign.is_empty() {
            if store.digest_stamp()?.is_none() { // a first visitor should not wait for the translations
                self.rank(store, &statuses, &mut steps)?;
            }
            let clock = Instant::now();
            let (ready, failed) = self.in_english(store, foreign)?;
            store.add_articles(&ready)?;
            // Or the feed would say "nothing new" next time
            sources.iter().filter(|s| failed.contains(&s.lang)).for_each(|s| { memory.remove(&s.url); });
            steps.push(("translate".into(), clock.elapsed().as_secs_f64()));
        }
        store.save_feed_memory(&memory)?;
        if self.settings.gdelt {
            keep_up(store, (self.clock)(), &*self.get).unwrap_or_else(|e| log(format!("GDELT could not be read: {e}")));
        }
        self.rank(store, &statuses, &mut steps)?;
        self.exams(store, exam::EVERY).unwrap_or_else(|e| { log(format!("The exams could not be held: {e}")); 0 });
        log(format!("Refreshed in {:.1} s", started.elapsed().as_secs_f64()));
        Ok(steps)
    }

    /// Foreign articles with English titles, and the languages that failed. Only new articles are translated.
    fn in_english(&self, store: &mut Store, found: Vec<Article>) -> Result<(Vec<Article>, HashSet<String>), Failure> {
        let known = store.translations()?;
        let (mut ready, mut waiting, mut failed): (Vec<Article>, Vec<(String, Vec<Article>)>, HashSet<String>) = Default::default();
        for a in found {
            match known.get(&a.id) {
                Some((source, title, summary)) if *source == a.title => if !title.is_empty() {
                    ready.push(Article { title: title.clone(), summary: summary.clone(), ..a });
                },
                _ => match waiting.iter_mut().find(|(lang, _)| *lang == a.lang) {
                    Some((_, list)) => list.push(a),
                    None => waiting.push((a.lang.clone(), vec![a])),
                },
            }
        }
        // All languages at once: each one waits for its own model
        let translate = &self.translate;
        let done: Vec<_> = std::thread::scope(|scope| {
            let work: Vec<_> = waiting.iter().map(|(language, articles)| scope.spawn(move || translate(articles, language))).collect();
            work.into_iter().map(|w| w.join().unwrap_or_else(|_| Err("the translation stopped".into()))).collect()
        });
        for ((language, articles), done) in waiting.into_iter().zip(done) {
            let name = RULES.languages.get(&language).map_or(language.as_str(), |n| n);
            let done = match done {
                Ok(done) => done,
                Err(error) => { // no connection for the download, or a broken file
                    log(format!("{name} could not be translated. Its outlets are left out this time. {error}"));
                    failed.insert(language);
                    continue;
                }
            };
            let done: Vec<(String, String)> = done.into_iter().map(|(title, summary)| if is_news(&title) { (title, summary) } else { (String::new(), summary) }).collect();
            let rows: Vec<_> = articles.iter().zip(&done).map(|(a, (title, summary))| (a.id.as_str(), a.title.as_str(), title.as_str(), summary.as_str())).collect();
            store.save_translations(&rows, (self.clock)())?;
            log(format!("{name}: kept {} of {} new headlines", done.iter().filter(|d| !d.0.is_empty()).count(), done.len()));
            ready.extend(articles.into_iter().zip(done).filter(|(_, d)| !d.0.is_empty()).map(|(a, (title, summary))| Article { title, summary, ..a }));
        }
        Ok((ready, failed))
    }

    fn rank(&mut self, store: &mut Store, statuses: &[Status], steps: &mut Steps) -> Result<(), Failure> {
        let mut clock = Instant::now();
        let mut lap = |name: &str| { steps.push((name.into(), clock.elapsed().as_secs_f64())); clock = Instant::now(); };
        let now = (self.clock)();
        let mut saved = store.recent(now - WINDOW_HOURS * 3600.0)?;
        if self.settings.public != Public::No { // articles saved before the switch was set
            let shown: HashSet<&str> = RULES.sources.iter().filter(|s| self.settings.permits(s)).map(|s| s.outlet.as_str()).collect();
            let keep: Vec<bool> = saved.articles.iter().map(|a| shown.contains(a.outlet.as_str())).collect();
            fn only<T>(list: Vec<T>, keep: &[bool]) -> Vec<T> { list.into_iter().zip(keep).filter(|(_, k)| **k).map(|(x, _)| x).collect() }
            saved = Saved { articles: only(saved.articles, &keep), vectors: only(saved.vectors, &keep), story_ids: only(saved.story_ids, &keep) };
        }
        if self.topics.is_none() {
            self.topics = Some(Topics::new(self.meaning.embed(&Topics::lines())?));
        }
        let missing: Vec<usize> = (0..saved.articles.len()).filter(|i| saved.vectors[*i].is_none()).collect();
        let new = self.meaning.embed(&missing.iter().map(|i| saved.articles[*i].text()).collect::<Vec<_>>())?;
        if cfg!(any(target_os = "android", target_os = "ios")) {
            self.meaning.close(); // a phone has less memory, and seldom needs it again in this refresh
        }
        store.save_vectors(missing.iter().zip(&new).map(|(i, v)| (saved.articles[*i].id.as_str(), &v[..])))?;
        missing.into_iter().zip(new).for_each(|(i, v)| saved.vectors[i] = Some(v));
        lap("language model");

        let vectors: Vec<&[f32]> = saved.vectors.iter().map(|v| v.as_deref().unwrap_or(&[])).collect();
        let ranked = |store: &Store, topics: &Topics| -> Result<Ranked, Failure> { Ok(build(&saved.articles, &vectors, &saved.story_ids, statuses, now, &store.model()?, topics)) };
        let mut notes = ranked(store, self.topics.as_ref().unwrap())?;
        lap("rank");
        if store.digest_stamp()?.is_some() && now - store.last_attempt_at()? >= LEARN_EVERY { // the first ranking should not wait for it
            match self.learn(store, &saved.articles, &vectors, &notes, now) {
                Ok(true) => notes = ranked(store, self.topics.as_ref().unwrap())?,
                Ok(false) => {}
                Err(error) => log(format!("Learning failed. The current version stays. {error}")), // yesterday's ranking is better than no news
            }
            lap("learn");
        }
        remember(store, &mut notes, now)?;
        if self.settings.gdelt { // without the rest of the world the answer is always "cannot tell"
            under_reported(store, &mut notes.digest, &notes.candidates, now).unwrap_or_else(|e| log(format!("The check for under-reported news failed: {e}")));
        }
        store.save_digest(&notes.digest, &notes.story_ids, now, now - 2.0 * WINDOW_HOURS * 3600.0)?;
        save_lessons(store, &notes, now)?;
        let judged = judge_days(store, now)?;
        if judged > 0 {
            log(format!("Looked back at {judged} day(s) to see which stories lasted"));
        }
        lap("save");
        log(format!("Ranked {} stories from {} articles", notes.digest["stories"].as_array().map_or(0, Vec::len), saved.articles.len()));
        Ok(())
    }

    /// Saves today's examples and tries for a better version. True when a new version went live.
    fn learn(&mut self, store: &mut Store, articles: &[Article], vectors: &[&[f32]], notes: &Ranked, now: f64) -> Result<bool, Failure> {
        let settled: Vec<(&[usize], &str)> = notes.events.iter().zip(&notes.topics).map(|(e, t)| (&e[..], *t))
            .filter(|(e, _)| e.iter().map(|i| articles[*i].published).fold(f64::MIN, f64::max) < now - SETTLED).collect();
        if !settled.is_empty() {
            let read: Vec<Read> = articles.iter().map(Read::new).collect();
            let all: Vec<Report> = articles.iter().zip(&read).map(|(article, read)| Report { article, read }).collect();
            store.add_examples(&build_examples(articles, &all, vectors, &settled, &store.model()?.weights["world"]), now)?;
        }
        let (meaning, topics) = (&mut self.meaning, self.topics.as_ref().ok_or("no topics")?);
        Ok(evolve(store, now, || Reference::new(meaning, topics))?.unwrap_or(false))
    }

    /// Compares our last front pages with Wikipedia's events. Returns how many days were marked.
    pub fn exams(&mut self, store: &mut Store, every: f64) -> Result<usize, Failure> {
        if self.settings.contact.is_empty() {
            return Ok(0);
        }
        let get = &self.get;
        hold_exams(store, (self.clock)(), every, &mut self.meaning, &|day| match get(&exam::source_address(day))? {
            (404, _) => Ok(None),
            (200..=299, page) => Ok(serde_json::from_slice::<Value>(&page)?["source"].as_str().map(String::from)),
            (status, _) => Err(format!("status {status}").into()),
        })
    }
}

/// Adds what changed to each story's history, and puts the newest lines in the digest.
fn remember(store: &mut Store, notes: &mut Ranked, now: f64) -> Result<(), Failure> {
    let (mut past, mut rows) = (store.developments()?, vec![]);
    for (story, seen) in &notes.observed {
        let history = past.entry(story.clone()).or_default();
        let new = changes(history, seen, now);
        rows.extend(new.iter().map(|line| (story.clone(), line.clone())));
        history.extend(new);
    }
    store.add_developments(&rows, now)?;
    for story in notes.digest["stories"].as_array_mut().into_iter().flatten() {
        let history = story["id"].as_str().and_then(|id| past.get(id)).map_or(&[][..], |h| &h[..]);
        story["developments"] = json!(history[history.len().saturating_sub(KEEP_PER_STORY)..]);
    }
    Ok(())
}

/// Saves the claims that hold, and puts them in the digest only once enough earlier ones were confirmed by hand.
fn under_reported(store: &mut Store, digest: &mut Value, candidates: &[Candidate], now: f64) -> Result<(), Failure> {
    let (mut claims, answers, why_not) = find_claims(store, candidates, now)?;
    store.save_claims(&claims, now)?;
    log(format!("Under-reported: {} of {} candidates hold. {why_not}", answers.get(FEW).unwrap_or(&0), answers.values().sum::<usize>()));
    if hand_check(&store.claims()?).passed {
        claims.truncate(MAX_UNDER_REPORTED);
        (digest["under_reported_ready"], digest["under_reported"]) = (json!(true), claims.into());
    }
    Ok(())
}

/// What later votes, opens, exams and the look back a week from now need.
fn save_lessons(store: &mut Store, notes: &Ranked, now: f64) -> Result<(), Failure> {
    let none = vec![];
    let stories = notes.digest["stories"].as_array().unwrap_or(&none);
    let kept: HashSet<&str> = stories.iter().filter_map(|s| s["id"].as_str()).collect();
    let rows = notes.lessons.iter().filter(|l| kept.contains(l.id.as_str())).map(|l| (l.id.as_str(), l.topic, &l.world, &l.field, &l.centre[..]));
    store.save_story_parts(rows, now)?;
    let lessons: HashMap<&str, _> = notes.lessons.iter().filter(|l| l.fresh).map(|l| (l.id.as_str(), l)).collect();
    let days: Vec<StoryDay> = notes.scored.iter().filter_map(|(id, title, score, field, outlets, reports, regions)| {
        let l = lessons.get(id.as_str())?;
        let parts = if RULES.field_topics.iter().any(|t| t == l.topic) { &l.field } else { &l.world };
        Some(StoryDay { id, title, topic: l.topic, score: *score, field: *field, outlets: *outlets, reports: *reports, regions: *regions, parts, vector: &l.centre })
    }).collect();
    store.save_story_day(&days, notes.digest["version"].as_i64().unwrap_or(1), now)?;
    let page: Vec<Value> = stories.iter().take(exam::TOP).map(|s| json!({"id": s["id"], "title": s["title"], "score": s["score"]})).collect();
    store.save_front_page(&day_of(now), &page, now)
}
