//! The ranking improves itself, and has to prove it each time.
//!
//! Main teacher: newsrooms. Hide every outlet of one world region, score each event from the rest, and ask whether the score predicts
//! what the hidden editors chose to cover. New examples arrive every day without any readers.
//! Second teacher: hindsight. Did a story still get reported 3 to 7 days later? It starts once enough days have been judged, and then
//! counts most. Readers teach too. Votes are about importance. Opens are compared only with stories of the same topic that were skipped
//! higher up, and never touch the world weights.
//!
//! A new version replaces the current one only if it passes every gate in `judge`. See docs/PLAN.md.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rayon::prelude::*;
use serde_json::{Map, Value, json};

use crate::article::{Article, Report};
use crate::digest::Model;
use crate::embed::{Failure, Meaning};
use crate::evaluate::{EVENTS, FIELDS, Labelled, centres, pair_accuracy, with_reports};
use crate::hindsight;
use crate::log;
use crate::maths::{DIM, Rng, dot, lbfgs, mean, percentile, sum, unit};
use crate::rules::RULES;
use crate::score::{Coverage, Levels, Weights, damped, field_parts, field_total, levels, score_event};
use crate::store::Store;
use crate::text::round;
use crate::topics::Topics;

const MIN_EVENTS: usize = 300; // examples needed before a first attempt
const MIN_PICKED_UP: usize = 60;
const MIN_TOPIC_PAIRS: usize = 400; // needed before a topic's weights may move
pub const MAX_STEP: f64 = 0.05;
const MIN_WEIGHT: f64 = 0.02;
const REFERENCE_SLACK: f64 = 0.01;
const MIN_READER_PAIRS: i64 = 200;
const READER_SHARE: f64 = 0.3; // most that reader opens can count when weights are fitted
const HINDSIGHT_SHARE: f64 = 0.6; // what lasting stories count for when weights are fitted, once there are enough
const MIN_JUDGED: usize = 400;
const MIN_LASTED: usize = 80;
const MIN_JUDGED_DAYS: usize = 7;
const MIN_TEST: usize = 15;
const LOCAL_SAMPLE: usize = 3; // regions checked for an event only one region covered
const NEWEST_SHARE: f64 = 0.3; // newest events, kept aside for the test
const RESAMPLES: usize = 300;
/// What newsrooms cannot teach away: they run plenty of guides and quizzes, and may tire of human harm.
pub const PROTECTED: [&str; 2] = ["substance", "severity"];

/// The scored parts of a story, and its meaning.
#[derive(Clone)]
pub struct Side {
    pub parts: Levels,
    pub vector: Vec<f32>,
}

#[derive(Clone)]
pub struct Example {
    pub event: String,
    /// The hidden region, or the judged day
    pub region: String,
    pub topic: String,
    pub newest: f64,
    pub picked_up: bool,
    pub side: Side,
}

#[derive(Clone)]
pub struct OpenPair {
    pub topic: String,
    pub count: i64,
    pub opened: Side,
    pub skipped: Side,
}

#[derive(Clone)]
pub struct VoteExample {
    pub voter: String,
    pub higher: bool,
    pub side: Side,
}

/// Evidence for and against a candidate, with one line for each gate.
pub struct Verdict {
    pub gates: Map<String, Value>,
    pub evidence: Value,
}

impl Verdict {
    pub fn accepted(&self) -> bool {
        self.gates.values().all(|passed| passed == true)
    }
}

fn is_field(topic: &str) -> bool {
    RULES.field_topics.iter().any(|t| t == topic)
}

// --- examples ---

/// One row per event and hidden region: the parts seen without that region, and whether it covered the event.
pub fn build_examples(articles: &[Article], all: &[Report], vectors: &[&[f32]], events: &[(&[usize], &str)], weights: &Weights) -> Vec<Example> {
    let mut regions_for: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    articles.iter().for_each(|a| { regions_for.entry(&a.topic).or_default().insert(&a.region); });
    events.par_iter().flat_map_iter(|(members, topic)| {
        let covered: BTreeSet<&str> = members.iter().map(|i| articles[*i].region.as_str()).collect();
        let possible: BTreeSet<&str> = ["", topic].iter().filter_map(|t| regions_for.get(t)).flatten().copied().collect();
        let hidden: Vec<&str> = if covered.len() > 1 { possible.into_iter().collect() } else { possible.difference(&covered).copied().take(LOCAL_SAMPLE).collect() };
        let first = members.iter().map(|i| &articles[*i]).min_by(|a, b| a.published.total_cmp(&b.published).then_with(|| a.id.cmp(&b.id))).map_or("", |a| &a.id);
        let newest = members.iter().map(|i| articles[*i].published).fold(f64::MIN, f64::max);
        hidden.into_iter().filter_map(|region| {
            let rest: Vec<usize> = members.iter().copied().filter(|i| articles[*i].region != region).collect();
            if rest.is_empty() {
                return None;
            }
            let seen: Vec<Report> = rest.iter().map(|i| all[*i]).collect();
            let coverage = Coverage::of(&seen);
            let parts = if is_field(topic) { field_parts(&seen, topic, coverage, None) } else { score_event(&seen, topic, Some(coverage), None, weights).parts };
            Some(Example { event: first.to_string(), region: region.to_string(), topic: topic.to_string(), newest, picked_up: covered.contains(region),
                           side: Side { parts: levels(&parts), vector: unit(&mean(rest.iter().map(|i| vectors[*i]))) } })
        }).collect::<Vec<_>>()
    }).collect()
}

// --- scoring and comparing ---

fn world_total(parts: &Levels, weights: &Weights) -> f64 {
    100.0 * sum(parts.iter().map(|(k, v)| weights[k] * v)) / (3.0 * sum(parts.keys().map(|k| weights[k])))
}

fn total(parts: &Levels, topic: &str, model: &Model) -> f64 {
    if is_field(topic) { field_total(parts, &model.weights[topic]) } else { world_total(parts, &model.weights["world"]) }
}

/// The parts with newsroom interest added, once the model knows about it.
fn with_pickup(side: &Side, model: &Model) -> Levels {
    let mut parts = side.parts.clone();
    if let Some(level) = model.pickup(&side.vector) {
        // "severity" belongs to the world rubric. Topics have their own parts
        let level = parts.get("severity").map_or(level, |severity| damped(level, *severity));
        parts.insert("pickup".into(), level);
    }
    parts
}

fn scores(rows: &[&Example], model: &Model) -> Vec<f64> {
    rows.par_iter().map(|r| total(&with_pickup(&r.side, model), &r.topic, model)).collect()
}

/// Positions of covered and not covered rows that can be compared: same hidden region, same topic.
fn strata(rows: &[&Example]) -> Vec<(Vec<usize>, Vec<usize>)> {
    let mut groups: BTreeMap<(&str, &str), (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let group = groups.entry((&r.region, &r.topic)).or_default();
        if r.picked_up { group.0.push(i) } else { group.1.push(i) }
    }
    groups.into_values().filter(|(a, b)| !a.is_empty() && !b.is_empty()).collect()
}

/// For every covered row: how many comparable rows it beat, and how many there were.
fn pair_table(rows: usize, strata: &[(Vec<usize>, Vec<usize>)], scores: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let (mut wins, mut count) = (vec![0.0; rows], vec![0.0; rows]);
    for (yes, no) in strata {
        let mut beaten: Vec<f64> = no.iter().map(|i| scores[*i]).collect();
        beaten.sort_by(f64::total_cmp);
        for i in yes {
            let (below, not_above) = (beaten.partition_point(|s| *s < scores[*i]), beaten.partition_point(|s| *s <= scores[*i]));
            wins[*i] = (below + not_above) as f64 / 2.0;
            count[*i] = no.len() as f64;
        }
    }
    (wins, count)
}

/// How often an event the hidden region covered scores above one it did not. 0.5 is chance.
pub fn newsroom_accuracy(rows: &[&Example], model: &Model) -> f64 {
    let (wins, count) = pair_table(rows.len(), &strata(rows), &scores(rows, model));
    wins.iter().sum::<f64>() / count.iter().sum::<f64>().max(1.0)
}

/// Gain in newsroom accuracy and its 95% interval. Resamples whole events, whose rows are not independent.
fn compare(rows: &[&Example], old: &Model, new: &Model) -> (f64, f64, f64) {
    let strata = strata(rows);
    let (old_wins, count) = pair_table(rows.len(), &strata, &scores(rows, old));
    let (new_wins, _) = pair_table(rows.len(), &strata, &scores(rows, new));
    let mut events: HashMap<&str, usize> = HashMap::new();
    let mut table: Vec<(f64, f64)> = vec![];
    for (i, r) in rows.iter().enumerate() {
        let n = *events.entry(&r.event).or_insert(table.len());
        table.resize(events.len(), (0.0, 0.0));
        table[n].0 += new_wins[i] - old_wins[i];
        table[n].1 += count[i];
    }
    let share = |rows: &mut dyn Iterator<Item = (f64, f64)>| { let (gain, size) = rows.fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1)); gain / size.max(1.0) };
    let mut rng = Rng::new(0);
    let mut drawn: Vec<f64> = (0..RESAMPLES).map(|_| share(&mut (0..table.len()).map(|_| table[rng.below(table.len())]))).collect();
    drawn.sort_by(f64::total_cmp);
    (share(&mut table.iter().copied()), percentile(&drawn, 2.5), percentile(&drawn, 97.5))
}

/// Rated events with everything that does not depend on the model worked out once.
pub struct Reference {
    world: Vec<(f64, String, Side)>,
    topics: Vec<(f64, String, Side)>,
}

impl Reference {
    pub fn new(meaning: &mut Meaning, topics: &Topics) -> Result<Reference, Failure> {
        let weights = Model::default().weights;
        let mut read = |text: &str, own_topic: bool| -> Result<Vec<_>, Failure> {
            let events = serde_json::from_str::<Labelled>(text)?.events;
            let centres = centres(&events, meaning, 200)?;
            Ok(events.into_par_iter().zip(centres).map(|(e, vector)| with_reports(&e.articles, |r| {
                let topic = if own_topic { e.topic.clone() } else { topics.classify(&vector, r, None).to_string() };
                let coverage = Coverage::of(r);
                let parts = if own_topic { field_parts(r, &topic, coverage, None) } else { score_event(r, &topic, Some(coverage), None, &weights["world"]).parts };
                (e.label, topic, Side { parts: levels(&parts), vector })
            })).collect())
        };
        Ok(Reference { world: read(EVENTS, false)?, topics: read(FIELDS, true)? })
    }

    /// Agreement with the fixed ratings of world events and of events within topics.
    pub fn accuracy(&self, model: &Model) -> [f64; 2] {
        // The world rubric for every topic, with its discount
        let world = |(label, topic, side): &(f64, String, Side)| (world_total(&with_pickup(side, model), &model.weights["world"]) * RULES.factor(topic), *label);
        let within = |(label, topic, side): &(f64, String, Side)| (total(&with_pickup(side, model), topic, model), *label);
        [self.world.iter().map(world).collect::<Vec<_>>(), self.topics.iter().map(within).collect()].map(|rows| round(pair_accuracy(&rows), 4))
    }
}

// --- readers ---

/// How often a story a reader wanted higher scores above one they wanted lower, and how many readers say so. One reader, one voice.
pub fn vote_agreement(votes: &[VoteExample], model: &Model) -> (Option<f64>, usize) {
    let mut by_voter: BTreeMap<&str, (Vec<f64>, Vec<f64>)> = BTreeMap::new();
    for v in votes {
        let score = world_total(&with_pickup(&v.side, model), &model.weights["world"]);
        let (up, down) = by_voter.entry(&v.voter).or_default();
        if v.higher { up.push(score) } else { down.push(score) }
    }
    let voices: Vec<f64> = by_voter.values().filter(|(up, down)| !up.is_empty() && !down.is_empty()).map(|(up, down)| {
        up.iter().flat_map(|u| down.iter().map(move |d| won(*u, *d))).sum::<f64>() / (up.len() * down.len()) as f64
    }).collect();
    ((!voices.is_empty()).then(|| voices.iter().sum::<f64>() / voices.len() as f64), voices.len())
}

fn won(a: f64, b: f64) -> f64 {
    if a > b { 1.0 } else if a == b { 0.5 } else { 0.0 }
}

/// How often the opened story scores above the skipped one, within a topic.
fn open_agreement(pairs: &[OpenPair], model: &Model) -> (Option<f64>, i64) {
    let score = |p: &OpenPair, side: &Side| total(&with_pickup(side, model), &p.topic, model);
    let count: i64 = pairs.iter().map(|p| p.count).sum();
    let agreed: f64 = pairs.iter().map(|p| p.count as f64 * won(score(p, &p.opened), score(p, &p.skipped))).sum();
    ((count > 0).then(|| agreed / count as f64), count)
}

// --- making a new version ---

/// Which kinds of story hidden regions pick up, from meaning alone. Regions differ in how much they run, so each gets a number of its own.
/// Also the values at the 0th, 1st ... 100th percentile of the events.
pub fn learn_instinct(rows: &[&Example]) -> (Vec<f32>, Vec<f64>) {
    const STRENGTH: f64 = 0.1;
    let regions: BTreeSet<&str> = rows.iter().map(|r| r.region.as_str()).collect();
    let regions: HashMap<&str, usize> = regions.into_iter().enumerate().map(|(n, r)| (r, n)).collect();
    let n = rows.len() as f64;
    let bias = DIM + regions.len();
    let value = |at: &[f64]| {
        let meaning: Vec<f32> = at[..DIM].iter().map(|x| *x as f32).collect();
        let (mut loss, mut slope) = rows.par_iter().with_min_len(256).fold(|| (0.0, vec![0f32; DIM], vec![0.0; bias + 1 - DIM]), |(mut loss, mut slope, mut own), r| {
            let region = regions[r.region.as_str()];
            let z = dot(&meaning, &r.side.vector) as f64 + at[DIM + region] + at[bias];
            let sign = if r.picked_up { 1.0 } else { -1.0 };
            loss += softplus(-sign * z) / n;
            let g = -sign / (1.0 + (sign * z).exp()) / n;
            slope.iter_mut().zip(&r.side.vector).for_each(|(s, x)| *s += g as f32 * x);
            own[region] += g;
            own[bias - DIM] += g;
            (loss, slope, own)
        }).map(|(loss, slope, own)| (loss, slope.into_iter().map(f64::from).chain(own).collect::<Vec<f64>>()))
            .reduce(|| (0.0, vec![0.0; bias + 1]), |(a, mut x), (b, y)| { x.iter_mut().zip(y).for_each(|(p, q)| *p += q); (a + b, x) });
        for i in 0..bias {
            loss += at[i] * at[i] / (2.0 * STRENGTH * n);
            slope[i] += at[i] / (STRENGTH * n);
        }
        (loss, slope)
    };
    let found: Vec<f64> = lbfgs(vec![0.0; bias + 1], value);
    let raw: Vec<f32> = found[..DIM].iter().map(|x| *x as f32).collect();
    let mut seen = HashSet::new();
    let mut places: Vec<f64> = rows.iter().filter(|r| seen.insert(r.event.as_str())).map(|r| dot(&r.side.vector, &raw) as f64).collect();
    places.sort_by(f64::total_cmp);
    let mut scale: Vec<f64> = (0..=100).map(|p| percentile(&places, p as f64) + p as f64 * 1e-9).collect();
    for i in 1..scale.len() {
        scale[i] = scale[i].max(scale[i - 1]);
    }
    (found[..DIM].iter().map(|x| round(*x, 5) as f32).collect(), scale)
}

fn softplus(x: f64) -> f64 {
    if x > 0.0 { x + (-x).exp().ln_1p() } else { x.exp().ln_1p() }
}

/// Moves weights a little towards what the pairs say. Each row of `gaps` holds winner minus loser for every key, and how much the pair counts.
pub fn fit_weights(keys: &[&str], gaps: &[(Vec<f64>, f64)], start: &Weights, floor: &Weights) -> Weights {
    let all = sum(keys.iter().map(|k| start[*k]));
    let first: Vec<f64> = keys.iter().map(|k| start[*k] / all).collect();
    let counted: f64 = gaps.iter().map(|g| g.1).sum();
    let limits: Vec<(f64, f64)> = keys.iter().zip(&first).map(|(k, w)| {
        let kept = if PROTECTED.contains(k) { w.min(floor[*k]) } else { 0.0 };
        (MIN_WEIGHT.max(w - MAX_STEP).max(kept).min(*w), w + MAX_STEP)
    }).collect();
    let slope = |w: &[f64]| -> Vec<f64> {
        let mut slope = gaps.par_iter().with_min_len(1024).fold(|| vec![0.0; w.len()], |mut s, (gap, count)| {
            let margin = 2.0 * gap.iter().zip(w).map(|(g, w)| g * w).sum::<f64>();
            let pull = -2.0 / (1.0 + margin.exp()) * count / counted;
            s.iter_mut().zip(gap).for_each(|(s, g)| *s += pull * g);
            s
        }).reduce(|| vec![0.0; w.len()], |mut a, b| { a.iter_mut().zip(b).for_each(|(a, b)| *a += b); a });
        slope.iter_mut().zip(w.iter().zip(&first)).for_each(|(s, (w, f))| *s += 4.0 * (w - f));
        slope
    };
    // The bowl has one lowest point within the limits. Steps no longer than 1 / (steepest curve) always lead down to it.
    let steepest = 4.0 + gaps.iter().map(|(g, c)| c / counted * g.iter().map(|x| x * x).sum::<f64>()).sum::<f64>();
    let (mut at, mut ahead, mut speed) = (first.clone(), first.clone(), 1.0f64);
    for _ in 0..500 {
        let down: Vec<f64> = ahead.iter().zip(slope(&ahead)).map(|(w, s)| w - s / steepest).collect();
        let next = onto_limits(&down, &limits);
        let faster = (1.0 + (1.0 + 4.0 * speed * speed).sqrt()) / 2.0;
        let moved = next.iter().zip(&at).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        ahead = next.iter().zip(&at).map(|(n, a)| n + (speed - 1.0) / faster * (n - a)).collect();
        (at, speed) = (next, faster);
        if moved < 1e-9 {
            break;
        }
    }
    keys.iter().zip(at).map(|(k, w)| (k.to_string(), round(w, 4))).collect()
}

/// The nearest point that keeps every limit and adds up to 1.
fn onto_limits(point: &[f64], limits: &[(f64, f64)]) -> Vec<f64> {
    let moved = |by: f64| point.iter().zip(limits).map(|(x, (low, high))| (x + by).clamp(*low, *high)).collect::<Vec<f64>>();
    let (mut low, mut high) = (-10.0, 10.0);
    for _ in 0..60 {
        let middle = (low + high) / 2.0;
        if moved(middle).iter().sum::<f64>() < 1.0 { low = middle } else { high = middle }
    }
    moved((low + high) / 2.0)
}

/// A candidate fitted on `rows`. Weights are fitted on events the instinct was not learned from.
pub fn propose(rows: &[&Example], current: &Model, opens: &[&OpenPair], seed: u64, judged: &[&Example]) -> Model {
    let mut rng = Rng::new(seed);
    let mut names: Vec<&str> = rows.iter().map(|r| r.event.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
    rng.shuffle(&mut names);
    let half: HashSet<&str> = names[..names.len() / 2].iter().copied().collect();
    let (known, rest): (Vec<&Example>, Vec<&Example>) = rows.iter().partition(|r| half.contains(r.event.as_str()));
    let fitted = |weights: HashMap<String, Weights>, rows: &[&Example]| { let (instinct, scale) = learn_instinct(rows); Model { weights, instinct: Some(instinct), scale: Some(scale), ..current.clone() } };
    let draft = fitted(current.weights.clone(), &known);
    // A region never shares its name with a day, so the two are never compared with each other
    let (newsrooms, lessons) = (rest.len(), rest.into_iter().chain(judged.iter().copied()).collect::<Vec<_>>());
    let table: Vec<Levels> = lessons.par_iter().map(|r| with_pickup(&r.side, &draft)).collect();
    let (beginning, mut weights) = (Model::default().weights, current.weights.clone());
    let mut groups: Vec<String> = weights.keys().cloned().collect();
    groups.sort();
    for group in groups {
        let mine: Vec<usize> = (0..lessons.len()).filter(|i| if group == "world" { !is_field(&lessons[*i].topic) } else { lessons[*i].topic == group }).collect();
        let mut keys: Vec<&str> = beginning[&group].keys().map(String::as_str).collect();
        keys.sort();
        let gap = |a: &Levels, b: &Levels| keys.iter().map(|k| a[*k] - b[*k]).collect::<Vec<f64>>();
        let (mut from_newsrooms, mut looked_back): (Vec<Vec<f64>>, Vec<Vec<f64>>) = (vec![], vec![]);
        for (yes, no) in strata(&mine.iter().map(|i| lessons[*i]).collect::<Vec<_>>()) {
            let gaps = if mine[yes[0]] >= newsrooms { &mut looked_back } else { &mut from_newsrooms };
            for y in yes {
                gaps.extend((0..no.len().min(40)).map(|_| gap(&table[mine[y]], &table[mine[no[rng.below(no.len())]]])));
            }
        }
        if from_newsrooms.len() + looked_back.len() < MIN_TOPIC_PAIRS {
            continue;
        }
        let share = if looked_back.len() < MIN_TOPIC_PAIRS { 0.0 } else if from_newsrooms.is_empty() { 1.0 } else { HINDSIGHT_SHARE };
        let each = |gaps: Vec<Vec<f64>>, share: f64| { let count = share / gaps.len().max(1) as f64; gaps.into_iter().map(move |g| (g, count)) };
        let mut gaps: Vec<(Vec<f64>, f64)> = each(from_newsrooms, 1.0 - share).chain(each(looked_back, share)).collect();
        let opened: Vec<&&OpenPair> = opens.iter().filter(|p| group != "world" && p.topic == group).collect();
        let count: i64 = opened.iter().map(|p| p.count).sum();
        if count >= MIN_READER_PAIRS {
            gaps.iter_mut().for_each(|g| g.1 *= 1.0 - READER_SHARE);
            gaps.extend(opened.iter().map(|p| (gap(&with_pickup(&p.opened, &draft), &with_pickup(&p.skipped, &draft)), READER_SHARE * p.count as f64 / count as f64)));
        }
        let fitted = fit_weights(&keys, &gaps, &weights[&group], &beginning[&group]);
        weights.insert(group, fitted);
    }
    Model { version: current.version + 1, ..fitted(weights, rows) }
}

/// `reference` gives the agreement with the rated events, in the world and within topics.
pub fn judge(test: &[&Example], current: &Model, candidate: &Model, votes: &[VoteExample], opens: &[&OpenPair], judged: &[&Example],
             reference: impl Fn(&Model) -> [f64; 2]) -> Verdict {
    let (gain, low, high) = compare(test, current, candidate);
    let [first, before, after] = [&Model::default(), current, candidate].map(&reference);
    let (newsroom_before, newsroom_after) = (round(newsroom_accuracy(test, current), 4), round(newsroom_accuracy(test, candidate), 4));
    let pair = |r: [f64; 2]| json!({"world": r[0], "topics": r[1]});
    let mut evidence = json!({
        "newsroom_before": newsroom_before, "newsroom_after": newsroom_after, "gain": round(gain, 4), "gain_low": round(low, 4), "gain_high": round(high, 4),
        "test_events": test.iter().map(|r| &r.event).collect::<HashSet<_>>().len(), "reference_before": pair(before), "reference_after": pair(after)});
    let mut gates = Map::new();
    if judged.is_empty() {
        gates.insert("Predicts hidden newsrooms better".into(), json!(low > 0.0));
    }
    gates.insert("Agrees with the rated events".into(), json!((0..2).all(|k| after[k] >= first[k] - REFERENCE_SLACK)));
    if !judged.is_empty() {
        let (_, lasting_low, high) = compare(judged, current, candidate);
        let (before, after) = (newsroom_accuracy(judged, current), newsroom_accuracy(judged, candidate));
        gates.insert("Clearly better at hidden newsrooms or at stories that last".into(), json!(low > 0.0 || lasting_low > 0.0));
        gates.insert("No worse at either".into(), json!(after >= before - REFERENCE_SLACK && newsroom_after >= newsroom_before - REFERENCE_SLACK));
        evidence["lasting"] = json!({"stories": judged.len(), "before": round(before, 4), "after": round(after, 4), "gain_low": round(lasting_low, 4), "gain_high": round(high, 4)});
    }
    if let ((Some(old), voices), (Some(new), _)) = (vote_agreement(votes, current), vote_agreement(votes, candidate)) && voices >= 30 {
        gates.insert("Agrees with readers' votes".into(), json!(new >= old - REFERENCE_SLACK));
        evidence["votes"] = json!({"readers": voices, "before": round(old, 4), "after": round(new, 4)});
    }
    let opens: Vec<OpenPair> = opens.iter().map(|p| (*p).clone()).collect();
    if let ((Some(old), count), (Some(new), _)) = (open_agreement(&opens, current), open_agreement(&opens, candidate)) && count >= MIN_READER_PAIRS {
        gates.insert("Agrees with what readers open".into(), json!(new >= old - REFERENCE_SLACK));
        evidence["opens"] = json!({"comparisons": count, "before": round(old, 4), "after": round(new, 4)});
    }
    Verdict { gates, evidence }
}

/// Older events to learn from, the newest to test on.
pub fn split_by_time(rows: &[Example]) -> (Vec<&Example>, Vec<&Example>) {
    let newest: HashMap<&str, f64> = rows.iter().map(|r| (r.event.as_str(), r.newest)).collect();
    let mut times: Vec<f64> = newest.into_values().collect();
    times.sort_by(f64::total_cmp);
    let cut = percentile(&times, 100.0 * (1.0 - NEWEST_SHARE));
    rows.iter().partition(|r| r.newest <= cut)
}

fn picked_up(rows: &[&Example]) -> usize {
    rows.iter().filter(|r| r.picked_up).count()
}

/// Whether there are enough judged stories to learn from and, from later days, to test on.
pub fn enough_lessons(rows: &[Example]) -> bool {
    let all: Vec<&Example> = rows.iter().collect();
    let enough = rows.len() >= MIN_JUDGED && picked_up(&all) >= MIN_LASTED && rows.iter().map(|r| &r.region).collect::<HashSet<_>>().len() >= MIN_JUDGED_DAYS;
    enough && picked_up(&split_by_time(rows).1) >= MIN_TEST
}

/// Tries for a better version. Returns whether it went live, or None when there is too little to learn from.
pub fn evolve(store: &mut Store, now: f64, reference: impl FnOnce() -> Result<Reference, Failure>) -> Result<Option<bool>, Failure> {
    let rows = store.examples()?;
    if rows.iter().map(|r| &r.event).collect::<HashSet<_>>().len() < MIN_EVENTS || picked_up(&rows.iter().collect::<Vec<_>>()) < MIN_PICKED_UP {
        return Ok(None);
    }
    let (train, test) = split_by_time(&rows);
    if picked_up(&train).min(picked_up(&test)) < MIN_TEST {
        return Ok(None);
    }
    let (current, opens) = (store.model()?, store.open_pairs()?);
    let (seed, mut shuffled) = (now as u64, opens.iter().collect::<Vec<_>>());
    Rng::new(seed).shuffle(&mut shuffled);
    // What readers opened is split too: nothing that shaped the candidate may judge it
    let (to_learn, to_test) = shuffled.split_at(opens.len() / 2);
    let judged = hindsight::examples(store.judged_stories(now)?);
    let (judged_train, judged_test) = if enough_lessons(&judged) { split_by_time(&judged) } else { (vec![], vec![]) };
    let mut candidate = propose(&train, &current, to_learn, seed, &judged_train);
    let reference = reference()?;
    let verdict = judge(&test, &current, &candidate, &store.vote_examples()?, to_test, &judged_test, |m| reference.accuracy(m));
    (candidate.version, candidate.created_at) = (store.next_version()?, now);
    store.record_attempt(now, current.version, &candidate, &verdict)?;
    log(format!("Version {} {}: newsroom accuracy {:.3}, was {:.3}", candidate.version, if verdict.accepted() { "accepted" } else { "rejected" },
                verdict.evidence["newsroom_after"].as_f64().unwrap_or(0.0), verdict.evidence["newsroom_before"].as_f64().unwrap_or(0.0)));
    Ok(Some(verdict.accepted()))
}
