//! Turns articles into the ranked digest that the pages show.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

use crate::article::{Article, Read, Report, common};
use crate::claims::{Candidate, event_of};
use crate::events::{Closeness, group_events, group_stories};
use crate::maths::{argmax, dot, mean, unit};
use crate::rules::{Places, RULES};
use crate::score::{Coverage, Levels, Score, Weights, contributions, levels, score_event, score_field, span};
use crate::text::round;
use crate::toll::{agreed_toll, headline_strength};
use crate::topics::{Topics, interests_in};

const FRESH: f64 = 24.0 * 3600.0;
const HEADLINE_BONUS: f64 = 0.04;
const MAX_STORIES: usize = 80;
const EXTRA_PER_TOPIC: usize = 40;
const EXTRA_PER_INTEREST: usize = 8;
const EXTRA_PER_COUNTRY: usize = 6;
const MAX_SOURCES: usize = 15;
pub const MANY_DEATHS: i64 = 10;
const FEW_REPORTS: usize = 3;
const TIME_TO_NOTICE: f64 = 6.0 * 3600.0;
const WIDELY_COVERED: u64 = 6;
const SAME_MATTER: f64 = 0.24;
const SETTLING: f64 = 3.0 * 3600.0;
pub const KEEP_PER_STORY: usize = 12;

/// A version of the ranking: its weights, and what it has learned about which stories newsrooms pick up.
#[derive(Clone, Serialize, Deserialize)]
pub struct Model {
    pub version: i64,
    #[serde(default)]
    pub created_at: f64,
    pub weights: HashMap<String, Weights>,
    pub instinct: Option<Vec<f32>>,
    pub scale: Option<Vec<f64>>,
}

impl Default for Model {
    fn default() -> Model {
        let own = RULES.field_topics.iter().map(|t| (t.clone(), RULES.field_weights.clone()));
        Model { version: 1, created_at: 0.0, weights: own.chain([("world".into(), RULES.weights.clone())]).collect(), instinct: None, scale: None }
    }
}

impl Model {
    /// 0 to 3: where this event falls among all events for newsroom interest. None before anything was learned.
    pub fn pickup(&self, centre: &[f32]) -> Option<f64> {
        let (instinct, scale) = (self.instinct.as_ref()?, self.scale.as_ref()?);
        let value = dot(&unit(centre), instinct) as f64;
        let last = scale.len() - 1;
        let place = if value <= scale[0] { 0.0 } else if value >= scale[last] { 1.0 } else {
            let above = scale.partition_point(|s| *s <= value);
            let (low, high) = (scale[above - 1], scale[above]);
            ((above - 1) as f64 + (value - low) / (high - low)) / last as f64
        };
        Some(round(3.0 * place, 3))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    pub outlet: String,
    pub ok: bool,
}

/// What one refresh saw of a story, to tell later what changed.
#[derive(Serialize)]
pub struct Seen {
    pub tolls: Vec<(f64, i64)>,
    pub outlets: usize,
    pub events: Vec<Value>,
}

/// What the ranking can learn from a story later: its parts, without the learned one, and its meaning.
pub struct Lesson {
    pub id: String,
    pub topic: &'static str,
    pub world: Levels,
    pub field: Levels,
    pub centre: Vec<f32>,
    /// Reported in the last 24 hours. Older grave stories are only candidates for the under-reported list.
    pub fresh: bool,
}

pub struct Ranked {
    pub digest: Value,
    /// article id, story id
    pub story_ids: Vec<(String, String)>,
    pub observed: Vec<(String, Seen)>,
    pub events: Vec<Vec<usize>>,
    pub topics: Vec<&'static str>,
    pub lessons: Vec<Lesson>,
    /// Every fresh story, also those the digest has no room for: (id, title, score, field score, outlets, reports, regions)
    pub scored: Vec<(String, String, f64, f64, i64, i64, i64)>,
    /// Grave stories that few of our outlets reported, worst first
    pub candidates: Vec<Candidate>,
    pub steps: Vec<(&'static str, f64)>,
}

fn same_or<T: Ord + Clone>(mut list: Vec<T>) -> Vec<T> {
    list.sort();
    list.dedup();
    list
}

/// The most typical headline that works alone. One with another death toll steps back: it is out of date or about something else.
fn pick_lead(members: &[usize], all: &[Report], vectors: &[&[f32]], now: f64, toll: i64) -> usize {
    let middle = mean(members.iter().map(|m| vectors[*m]));
    members[argmax(members.iter().map(|m| {
        let (a, r) = (all[*m].article, all[*m].read);
        let gap = (r.title_toll.0 - toll).abs() as f64;
        let wrong_toll = toll > 0 && r.title_toll.0 > 0 && gap > (0.1 * toll as f64).max(1.0);
        let part = |is: bool, n: f64| if is { n } else { 0.0 };
        dot(vectors[*m], &middle) as f64 + HEADLINE_BONUS * headline_strength(&all[*m]) as f64
            - part(a.lang != "en", 0.5) - part(RULES.get("weak_lead").hits(&a.title), 0.15) - part(a.summary.is_empty(), 0.05)
            - part(a.published < now - FRESH, 0.06) - part(wrong_toll, 0.12)
    }))]
}

/// Why this is grave, in words. None when it is not.
fn grave(title: &str, main: &[Report]) -> Option<String> {
    let skip = RULES.get("not_a_report");
    let old = main.iter().filter(|r| r.read.court || RULES.get("past").hits(&r.article.title)).count();
    if skip.hits(title) || old * 2 >= main.len() {
        return None;
    }
    let reports: Vec<Report> = main.iter().copied().filter(|r| !skip.hits(&r.article.title)).collect();
    let (toll, words, _) = agreed_toll(&reports);
    if toll >= MANY_DEATHS {
        return Some(words);
    }
    reports.iter().find_map(|r| RULES.get("grave").first(&r.article.title)).map(|m| format!("Headline reports: {}", m.to_lowercase()))
}

fn rose(old: i64, new: i64) -> bool {
    new >= old + 2 && new as f64 > 1.1 * old as f64
}

/// Each time the agreed toll went up. Empty for a war: the next figure there is usually another attack.
fn toll_timeline(main: &[Report]) -> Vec<(f64, i64)> {
    let mut reports: Vec<Report> = main.iter().copied().filter(|r| r.read.toll.0 > 0).collect();
    reports.sort_by(|a, b| a.article.published.total_cmp(&b.article.published));
    let mut steps: Vec<(f64, i64)> = vec![];
    for n in 1..=reports.len() {
        let (toll, _, support) = agreed_toll(&reports[..n]);
        if steps.last().is_none_or(|last| rose(last.1, toll) && support >= 2) {
            steps.push((reports[n - 1].article.published, toll));
        }
    }
    let war = !steps.is_empty() && common(main, 0.25, |r| RULES.get("conflict").hits(&format!("{}. {}", r.article.title, r.article.summary)));
    if war { vec![] } else { steps }
}

/// New lines for a story's history. The first time a story is met, its past is filled in from the articles' own times.
pub fn changes(history: &[Value], seen: &Seen, now: f64) -> Vec<Value> {
    let fresh = history.is_empty();
    let largest = |kind: &str| history.iter().filter(|h| h["kind"] == kind).filter_map(|h| h["value"].as_i64()).max().unwrap_or(0);
    let mut new = vec![];
    let mut worst = largest("deaths");
    let from = if fresh { 0 } else { seen.tolls.len().saturating_sub(1) };
    for (at, toll) in &seen.tolls[from..] {
        if worst == 0 || rose(worst, *toll) {
            new.push(json!({"at": if fresh { *at } else { now }, "kind": "deaths", "value": toll}));
            worst = *toll;
        }
    }
    for e in seen.events.iter().filter(|e| !history.iter().any(|h| h["url"] == e["url"])) {
        new.push(json!({"at": if fresh { e["at"].clone() } else { json!(now) }, "kind": "event", "text": e["text"], "outlet": e["outlet"], "url": e["url"]}));
    }
    let widest = largest("outlets");
    if widest == 0 || (seen.outlets >= 4 && seen.outlets as f64 >= 1.5 * widest as f64) {
        new.push(json!({"at": now, "kind": "outlets", "value": seen.outlets}));
    }
    new.sort_by(|a, b| a["at"].as_f64().unwrap_or(0.0).total_cmp(&b["at"].as_f64().unwrap_or(0.0)));
    new
}

/// The world ranking, then the biggest stories of each topic, interest and country that did not make it.
fn trim(stories: Vec<Value>) -> Vec<Value> {
    let mut wanted: HashSet<usize> = (0..stories.len().min(MAX_STORIES)).collect();
    let mut by_field: Vec<usize> = (0..stories.len()).collect();
    let field = |i: &usize| stories[*i]["field"]["score"].as_f64().unwrap_or(0.0);
    by_field.sort_by(|a, b| field(b).total_cmp(&field(a)));
    let mut seen: HashMap<(u8, &str), usize> = HashMap::new();
    for i in by_field {
        let s = &stories[i];
        let list = |key: &str| s[key].as_array().into_iter().flatten().filter_map(Value::as_str);
        let room: Vec<((u8, &str), usize)> = [((0, s["topic"].as_str().unwrap_or("")), EXTRA_PER_TOPIC)].into_iter()
            .chain(list("interests").map(|k| ((1, k), EXTRA_PER_INTEREST))).chain(list("countries").map(|k| ((2, k), EXTRA_PER_COUNTRY))).collect();
        if room.iter().any(|(label, most)| seen.get(label).copied().unwrap_or(0) < *most) {
            wanted.insert(i);
            room.iter().for_each(|(label, _)| *seen.entry(*label).or_default() += 1);
        }
    }
    stories.into_iter().enumerate().filter(|(i, _)| wanted.contains(i)).map(|(_, s)| s).collect()
}

/// Stories that belong to one everyone covers: a report about one family in a big disaster is not a blind spot.
/// `stories` holds (separate reports, countries).
fn side_stories(stories: &[(u64, &[usize])], close: impl Fn(usize, usize) -> f64) -> Vec<usize> {
    let wide: Vec<usize> = (0..stories.len()).filter(|i| stories[*i].0 >= WIDELY_COVERED).collect();
    (0..stories.len()).filter(|i| wide.iter().any(|j| stories[*i].1.iter().any(|c| stories[*j].1.contains(c)) && close(*i, *j) >= SAME_MATTER)).collect()
}

static LABELS: LazyLock<[Value; 3]> = LazyLock::new(|| {
    let topics: Map<String, Value> = RULES.topics.iter().map(|(k, label, _)| (k.clone(), json!(label))).collect();
    let interests: Map<String, Value> = RULES.interests.iter()
        .map(|(t, group)| (t.clone(), group.iter().map(|i| (i.key.clone(), json!(i.label))).collect::<Map<_, _>>().into())).collect();
    [topics.into(), same_or(RULES.countries.iter().map(|(n, _)| n.clone()).collect()).into(), interests.into()]
});

/// Groups, scores and orders the articles. `old_story_ids` keeps the id a story already had.
pub fn build(articles: &[Article], vectors: &[&[f32]], old_story_ids: &[Option<String>], statuses: &[Status], now: f64,
             model: &Model, topics: &Topics) -> Ranked {
    let (mut steps, mut clock) = (vec![], Instant::now());
    let mut lap = |name: &'static str| { steps.push((name, clock.elapsed().as_secs_f64())); clock = Instant::now(); };
    let ok = same_or(statuses.iter().filter(|s| s.ok).map(|s| s.outlet.clone()).collect());
    let mut failed = same_or(statuses.iter().filter(|s| !s.ok).map(|s| s.outlet.clone()).collect());
    failed.retain(|o| !ok.contains(o));
    let [topic_labels, country_names, interest_labels] = &*LABELS;
    let mut digest = json!({
        "generated_at": now, "article_count": articles.len(), "stories": [], "outlets": ok, "outlets_failed": failed,
        "topics": topic_labels, "places": country_names, "interests": interest_labels, "world_count": 0,
        "under_reported": [], "under_reported_ready": false, "version": model.version,
    });

    let read: Vec<Read> = articles.par_iter().map(Read::new).collect();
    let all: Vec<Report> = articles.iter().zip(&read).map(|(article, read)| Report { article, read }).collect();
    lap("read");
    let texts: Vec<String> = articles.iter().map(Article::text).collect();
    let times: Vec<f64> = articles.iter().map(|a| a.published).collect();
    let events = group_events(&texts, vectors, &times, &read.iter().map(|r| r.places).collect::<Vec<_>>());
    lap("group events");

    let weights = &model.weights["world"];
    let groups: Vec<Vec<Report>> = events.iter().map(|e| e.iter().map(|m| all[*m]).collect()).collect();
    let centres: Vec<Vec<f32>> = events.iter().map(|e| mean(e.iter().map(|m| vectors[*m]))).collect();
    let learned = topics.learn(articles, vectors);
    lap("learn sections");
    let found: Vec<(&'static str, Option<f64>)> = groups.par_iter().zip(&centres)
        .map(|(g, c)| (topics.classify(c, g, learned.as_ref()), model.pickup(c))).collect();
    lap("find topics");
    let fresh: Vec<bool> = groups.iter().map(|g| span(g).1 >= now - FRESH).collect();
    let totals: Vec<f64> = (0..events.len()).into_par_iter().map(|i| {
        if fresh[i] { score_event(&groups[i], found[i].0, Some(Coverage::of(&groups[i])), found[i].1, weights).total } else { 0.0 }
    }).collect();
    let places: Vec<Places> = events.iter().map(|e| e.iter().fold(Places::default(), |mut all, m| { all.join(&read[*m].places); all })).collect();
    let mut order: Vec<usize> = (0..events.len()).filter(|i| fresh[*i]).collect();
    order.sort_by(|a, b| totals[*b].total_cmp(&totals[*a]));
    // Grave news that few noticed stays available for the whole window, because nobody will repeat it.
    order.extend((0..events.len()).filter(|i| {
        !fresh[*i] && same_or(groups[*i].iter().map(|r| &r.article.outlet).collect()).len() <= FEW_REPORTS
            && grave(&groups[*i][0].article.title, &groups[*i]).is_some()
    }));
    lap("score events");

    let event_texts: Vec<String> = events.iter().map(|e| e.iter().take(12).map(|m| texts[*m].as_str()).collect::<Vec<_>>().join(" ")).collect();
    let close = Closeness::new(&centres, &event_texts);
    let linked = group_stories(&close, &places, &order);
    lap("group stories");

    // Everything about a story that does not depend on the other stories, side by side
    struct Draft { lead: usize, score: Score, field: Value, coverage: Coverage, side: Vec<usize>, blind: Option<String> }
    let drafts: Vec<Draft> = linked.par_iter().map(|story| {
        let (main, (topic, pickup)) = (&groups[story[0]], found[story[0]]);
        let related: Vec<Report> = story[1..].iter().flat_map(|e| groups[*e].iter().copied()).collect();
        let coverage = Coverage::of(&main.iter().copied().chain(related).collect::<Vec<_>>());
        let score = score_event(main, topic, Some(coverage), pickup, weights);
        let field = score_field(main, topic, &score, coverage, pickup, model.weights.get(topic), weights);
        let members: Vec<usize> = story.iter().flat_map(|e| events[*e].iter().copied()).collect();
        let lead = pick_lead(&members, &all, vectors, now, agreed_toll(main).0);
        let side = story[1..].iter().take(5).map(|e| pick_lead(&events[*e], &all, vectors, now, 0)).collect();
        let noticed = coverage.reports > FEW_REPORTS || now - span(main).0 < TIME_TO_NOTICE;
        let blind = if noticed { None } else { grave(&articles[lead].title, main) };
        Draft { lead, score, field, coverage, side, blind }
    }).collect();

    let source = |a: &Article| {
        let mut s = json!({"outlet": a.outlet, "title": a.title, "url": a.url, "published": a.published});
        if let Some(language) = RULES.languages.get(&a.lang) {
            s["language"] = json!(language);
        }
        s
    };
    let (mut used, mut story_ids, mut observed, mut stories) = (HashSet::<String>::new(), vec![], vec![], vec![]);
    for (story, draft) in linked.iter().zip(&drafts) {
        let (main, topic) = (&groups[story[0]], found[story[0]].0);
        let lead = &articles[draft.lead];
        // Keep the id a story already had, so that saved stories survive a refresh.
        let mut before: Vec<(&String, usize)> = vec![];
        for id in story.iter().flat_map(|e| &events[*e]).filter_map(|m| old_story_ids[*m].as_ref()) {
            match before.iter_mut().find(|(known, _)| *known == id) {
                Some((_, n)) => *n += 1,
                None => before.push((id, 1)),
            }
        }
        before.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let id = before.into_iter().map(|(id, _)| id.clone()).find(|id| !used.contains(id)).unwrap_or_else(|| {
            let mut own: Vec<&Article> = main.iter().map(|r| r.article).collect();
            own.sort_by(|a, b| a.published.total_cmp(&b.published).then(a.id.cmp(&b.id)));
            // A report that left its story may find that the story still goes by the report's own id.
            own.iter().map(|a| a.id.clone()).chain((1..).map(|n| short_hash(&format!("{}/{n}", own[0].id)))).find(|id| !used.contains(id)).unwrap()
        });
        used.insert(id.clone());
        story_ids.extend(story.iter().flat_map(|e| &events[*e]).map(|m| (articles[*m].id.clone(), id.clone())));

        let mut newest: Vec<&Article> = main.iter().map(|r| r.article).collect();
        newest.sort_by(|a, b| b.published.total_cmp(&a.published));
        let (mut sources, mut seen): (Vec<Value>, Vec<&str>) = (vec![], vec![]);
        for a in [lead].into_iter().chain(newest) {
            if !seen.contains(&a.outlet.as_str()) {
                seen.push(&a.outlet);
                sources.push(source(a));
            }
        }
        sources.truncate(MAX_SOURCES);
        let (first, updated) = span(main);
        let (mut related, mut steps) = (vec![], vec![]);
        for (event, side) in story[1..].iter().zip(&draft.side) {
            let (group, side) = (&groups[*event], &articles[*side]);
            if side.id != lead.id {
                related.push(source(side));
            }
            // One outlet's side story, or comment, is not a development.
            let begun = group.iter().map(|r| r.article.published).fold(f64::MAX, f64::min);
            let outlets = same_or(group.iter().map(|r| &r.article.outlet).collect()).len();
            let known = events[*event].iter().any(|m| old_story_ids[*m].as_ref() == Some(&id));
            if outlets >= 2 && side.title != lead.title && !RULES.get("comment").hits(&side.title) && begun > first + SETTLING && !known {
                steps.push(json!({"at": begun, "text": side.title, "outlet": side.outlet, "url": side.url}));
            }
        }
        let outlet_count = draft.coverage.outlets;
        observed.push((id.clone(), Seen { tolls: toll_timeline(main), outlets: outlet_count, events: steps }));
        let points = contributions(&draft.score.parts, topic, weights);
        let parts: Vec<Value> = RULES.names.iter().filter_map(|(key, name)| draft.score.parts.iter().position(|p| p.key == key).map(|i| {
            let p = &draft.score.parts[i];
            json!({"key": key, "name": name, "level": p.level, "points": points[i], "reason": p.reason})
        })).collect();
        let longest = || main.iter().map(|r| &r.article.summary).fold(&main[0].article.summary, |best, s| if s.chars().count() > best.chars().count() { s } else { best });
        stories.push(json!({
            "id": id, "title": lead.title, "summary": if lead.summary.is_empty() { longest() } else { &lead.summary },
            "topic": topic, "interests": interests_in(topic, main), "score": draft.score.total, "field": draft.field, "parts": parts,
            "countries": draft.score.countries.iter().map(|c| &RULES.countries[*c].0).collect::<Vec<_>>(),
            "touches": draft.score.touches.iter().map(|s| &RULES.sectors[*s].0).collect::<Vec<_>>(),
            "outlet_count": outlet_count, "report_count": draft.coverage.reports,
            "blind_spot": draft.blind.as_ref().map(|reason| json!({"reason": reason})), "sources": sources, "related": related,
            "regions": same_or(main.iter().map(|r| &r.article.region).collect()).len(), "first": first, "updated": updated,
        }));
    }
    let about: Vec<(u64, &[usize])> = drafts.iter().map(|d| (d.coverage.reports as u64, &d.score.countries[..])).collect();
    for i in side_stories(&about, |i, j| close.between(linked[i][0], linked[j][0])) {
        stories[i]["blind_spot"] = Value::Null;
    }
    let mut lessons: Vec<Lesson> = vec![];
    let mut candidates: Vec<(f64, u64, Candidate)> = vec![];
    for ((s, d), story) in stories.iter().zip(&drafts).zip(&linked) {
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        let mut world = levels(&d.score.parts);
        world.remove("pickup");
        let field = d.field["parts"].as_array().into_iter().flatten().filter(|p| p["key"] != "pickup").map(|p| (text(&p["key"]), p["level"].as_f64().unwrap_or(0.0))).collect();
        lessons.push(Lesson { id: text(&s["id"]), topic: found[story[0]].0, world, field, centre: centres[story[0]].clone(), fresh: fresh[story[0]] });
        if let Some(reason) = s["blind_spot"]["reason"].as_str() {
            let mut named = Places::default();
            d.score.countries.iter().for_each(|c| named.add(*c));
            let reports: Vec<(&str, f64)> = groups[story[0]].iter().map(|r| (r.article.title.as_str(), r.article.published)).collect();
            candidates.push((d.score.level("severity"), d.coverage.reports as u64, Candidate {
                id: text(&s["id"]), title: text(&s["title"]), url: text(&s["sources"][0]["url"]), reason: reason.into(), event: event_of(&reports, named) }));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then_with(|| a.2.id.cmp(&b.2.id)));
    let mut stories: Vec<Value> = stories.into_iter().zip(&linked).filter(|(_, s)| fresh[s[0]]).map(|(s, _)| s).collect();
    let score = |s: &Value| s["score"].as_f64().unwrap_or(0.0);
    stories.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let scored = stories.iter().map(|s| {
        let (text, whole) = (|key: &str| s[key].as_str().unwrap_or("").to_string(), |key: &str| s[key].as_i64().unwrap_or(0));
        (text("id"), text("title"), score(s), s["field"]["score"].as_f64().unwrap_or(0.0), whole("outlet_count"), whole("report_count"), whole("regions"))
    }).collect();
    digest["world_count"] = json!(stories.len().min(MAX_STORIES));
    digest["stories"] = trim(stories).into();
    lap("write stories");
    Ranked { digest, story_ids, observed, events, topics: found.into_iter().map(|f| f.0).collect(), lessons, scored,
             candidates: candidates.into_iter().map(|c| c.2).collect(), steps }
}

pub fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::article::Read;

    fn with(rows: &[(&str, &str, f64)], work: impl Fn(&[Report])) {
        let articles: Vec<Article> = rows.iter().map(|(outlet, title, hours)| Article {
            outlet: outlet.to_string(), title: title.to_string(), published: hours * 3600.0, region: "Europe".into(), lang: "en".into(), ..Article::default()
        }).collect();
        let read: Vec<Read> = articles.iter().map(Read::new).collect();
        work(&articles.iter().zip(&read).map(|(article, read)| Report { article, read }).collect::<Vec<_>>());
    }

    #[test]
    fn a_rising_toll_is_remembered_but_a_war_has_none() {
        with(&[("A", "42 dead in avalanche", 1.0), ("B", "42 dead after avalanche", 2.0), ("C", "43 dead in avalanche", 3.0), ("D", "65 dead in avalanche", 4.0),
               ("E", "Avalanche leaves 65 dead", 5.0)], |r| assert_eq!(toll_timeline(r).iter().map(|t| t.1).collect::<Vec<_>>(), [42, 65]));
        with(&[("A", "Missile strikes kill 5 in Kyiv", 1.0), ("B", "Missile strikes kill 5", 2.0), ("C", "Missiles kill 20", 9.0), ("D", "Missile attack kills 20", 9.0)],
             |r| assert!(toll_timeline(r).is_empty()));
    }

    #[test]
    fn the_past_keeps_its_times_and_later_changes_get_the_time_they_were_learned() {
        let brief = |lines: &[Value]| lines.iter().map(|l| (l["at"].as_f64().unwrap(), l["kind"].as_str().unwrap().to_string())).collect::<Vec<_>>();
        let first = changes(&[], &Seen { tolls: vec![(10.0, 42), (20.0, 65)], outlets: 4, events: vec![] }, 100.0);
        assert_eq!(brief(&first), [(10.0, "deaths".into()), (20.0, "deaths".into()), (100.0, "outlets".into())]);
        let event = json!({"at": 150, "text": "Child found alive", "outlet": "A", "url": "u"});
        let second = changes(&first, &Seen { tolls: vec![(10.0, 42), (160.0, 90)], outlets: 5, events: vec![event.clone()] }, 200.0);
        assert_eq!(brief(&second), [(200.0, "deaths".into()), (200.0, "event".into())]); // 4 to 5 outlets is not news
        let all: Vec<Value> = first.into_iter().chain(second).collect();
        assert!(changes(&all, &Seen { tolls: vec![(160.0, 90)], outlets: 5, events: vec![event] }, 300.0).is_empty());
    }

    #[test]
    fn grave_news_is_told_from_talk_and_history() {
        let found = |title: &str| { let mut out = None; let slot = std::cell::RefCell::new(&mut out); with(&[("A", title, 1.0)], |r| **slot.borrow_mut() = grave(title, r)); out };
        assert_eq!(found("Ebola outbreak passes 7,000 deaths in DR Congo").unwrap(), "7,000 deaths reported");
        assert!(found("Cholera outbreak spreads in northern Mozambique").is_some());
        for title in ["In a Washington suburb, an end to a war over décor", "1921 Tulsa race massacre site is named a monument", "Why did the coup attempt fail?"] {
            assert_eq!(found(title), None, "{title}");
        }
    }

    #[test]
    fn a_side_story_of_big_news_is_not_a_blind_spot() {
        let close = [[1.0, 0.5, 0.5], [0.5, 1.0, 0.0], [0.5, 0.0, 1.0]];
        assert_eq!(side_stories(&[(20, &[7]), (1, &[7]), (1, &[9])], |i, j| close[i][j]), [0, 1]);
    }

    #[test]
    fn trim_keeps_the_world_ranking_and_the_best_of_quiet_topics() {
        let story = |id: String, topic: &str, country: &str, score: f64, field: f64, interests: &[&str]| json!({"id": id, "topic": topic, "countries": [country], "score": score, "interests": interests, "field": {"score": field}});
        let mut all: Vec<Value> = (0..MAX_STORIES).map(|i| story(format!("w{i}"), "world", "Iran", 90.0, 90.0, &[])).collect();
        all.extend((0..EXTRA_PER_TOPIC + 50).map(|i| story(format!("s{i}"), "sport", "Iran", 20.0 - i as f64 / 10.0, i as f64, &[])));
        all.push(story("chess".into(), "sport", "Iran", 1.0, 0.0, &["chess"]));
        all.extend((0..EXTRA_PER_COUNTRY + 5).map(|i| story(format!("f{i}"), "sport", "Fiji", 1.0, -(i as f64) - 1.0, &[])));
        let kept: Vec<String> = trim(all).iter().map(|s| s["id"].as_str().unwrap().into()).collect();
        assert!((0..MAX_STORIES).all(|i| kept[i] == format!("w{i}")));
        let has = |id: &str| kept.iter().any(|k| k == id);
        assert!(has("s89") && !has("s0"), "the best by field score, not by world score");
        assert!(has("chess"), "the only story of an interest is kept");
        assert_eq!(kept.iter().filter(|k| k.starts_with('f')).count(), EXTRA_PER_COUNTRY);
    }
}
