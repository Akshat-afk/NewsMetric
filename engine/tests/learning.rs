//! The ranking may only change when the evidence holds, and every change can be undone. Looking back a week later must be fair: fixed
//! rules, no guesses for days the app was off, bad results shown too.

mod common;

use std::sync::LazyLock;

use common::{DAY, File, article};
use newsmetric_engine::article::Article;
use newsmetric_engine::digest::Model;
use newsmetric_engine::embed::Meaning;
use newsmetric_engine::hindsight::{self, Scored, judge_days, track_record};
use newsmetric_engine::learn::*;
use newsmetric_engine::maths::{Rng, dot, unit};
use newsmetric_engine::score::{Levels, Weights};
use newsmetric_engine::store::{Store, StoryDay};
use newsmetric_engine::text::start_of;
use newsmetric_engine::topics::Topics;
use rayon::prelude::*;
use serde_json::{Map, json};

fn normal(rng: &mut Rng, n: usize) -> Vec<f32> {
    (0..n).map(|_| ((-2.0 * (1.0 - rng.next()).ln()).sqrt() * (std::f64::consts::TAU * rng.next()).cos()) as f32).collect()
}

fn random_parts(rng: &mut Rng, group: &str, model: &Model) -> Levels {
    let mut keys: Vec<&String> = model.weights[group].keys().filter(|k| *k != "pickup").collect();
    keys.sort();
    keys.into_iter().map(|k| (k.clone(), 3.0 * rng.next())).collect()
}

/// Made-up examples. With `planted`, one direction of meaning decides what newsrooms pick up; without, nothing does.
fn examples(seed: u64, planted: bool, events: usize) -> Vec<Example> {
    let (mut rng, taste, model) = (Rng::new(seed + 1000), normal(&mut Rng::new(0), 384), Model::default());
    (0..events).flat_map(|n| {
        let topic = ["sport", "world", "science"][n % 3];
        let vector = unit(&normal(&mut rng, 384));
        let side = Side { parts: random_parts(&mut rng, topic, &model), vector };
        let pull = if planted { 2.5 * dot(&side.vector, &taste) as f64 } else { 0.0 };
        ["Europe", "Asia", "Africa"].map(|region| Example { event: format!("e{n}"), region: region.into(), topic: topic.into(), newest: n as f64,
            picked_up: rng.next() < 1.0 / (1.0 + (1.8 - pull).exp()), side: side.clone() })
    }).collect()
}

fn refs(rows: &[Example]) -> Vec<&Example> { rows.iter().collect() }
fn calm(_: &Model) -> [f64; 2] { [0.9, 0.8] }

fn attempt(rows: &[Example], seed: u64, reference: impl Fn(&Model) -> [f64; 2]) -> (Model, Verdict) {
    let (train, test) = split_by_time(rows);
    let candidate = propose(&train, &Model::default(), &[], seed, &[]);
    let verdict = judge(&test, &Model::default(), &candidate, &[], &[], &[], reference);
    (candidate, verdict)
}

static REFERENCE: LazyLock<Reference> = LazyLock::new(|| {
    let mut meaning = Meaning::usual();
    let topics = Topics::new(meaning.embed(&Topics::lines()).unwrap());
    Reference::new(&mut meaning, &topics).unwrap()
});

#[test]
fn noise_is_almost_never_promoted() {
    let accepted = (0..40u64).into_par_iter().filter(|seed| attempt(&examples(*seed, false, 700), *seed, |m| REFERENCE.accuracy(m)).1.accepted()).count();
    assert!(accepted <= 2, "{accepted} of 40"); // 5%
}

#[test]
fn a_real_pattern_is_found_but_losing_touch_with_the_rated_events_blocks_it() {
    let rows = examples(1, true, 700);
    let verdict = attempt(&rows, 0, calm).1; // the made-up taste means nothing for real events
    assert!(verdict.accepted() && verdict.evidence["gain_low"].as_f64().unwrap() > 0.0);
    let verdict = attempt(&rows, 0, |m| [if m.instinct.is_none() { 0.9 } else { 0.8 }, 0.8]).1;
    assert!(verdict.gates["Predicts hidden newsrooms better"] == true && !verdict.accepted());
}

#[test]
fn weights_move_in_small_steps_and_keep_what_editors_cannot_unlearn() {
    let candidate = attempt(&examples(2, true, 700), 0, calm).0;
    let share = |w: &Weights, key: &str| w[key] / w.values().sum::<f64>();
    for (group, before) in Model::default().weights {
        for key in before.keys() {
            let (old, new) = (share(&before, key), share(&candidate.weights[&group], key));
            assert!((new - old).abs() <= MAX_STEP + 1e-3, "{group} {key}: {old} to {new}");
            assert!(!PROTECTED.contains(&key.as_str()) || new >= old - 1e-3, "{group} {key}: {old} to {new}");
        }
    }
}

#[test]
fn opens_never_touch_the_world_weights() {
    let (rows, model) = (examples(3, false, 700), Model::default());
    let side = |level: f64, rarity: f64| Side { parts: model.weights["sport"].keys().filter(|k| *k != "pickup").map(|k| (k.clone(), if k == "rarity" { rarity } else { level })).collect(), vector: vec![0.0; 384] };
    let opens = ["sport", "world"].map(|topic| OpenPair { topic: topic.into(), count: 5000, opened: side(0.0, 3.0), skipped: side(3.0, 0.0) });
    let weights = |opens: &[OpenPair]| propose(&refs(&rows), &model, &opens.iter().collect::<Vec<_>>(), 0, &[]).weights;
    let (without, flooded) = (weights(&[]), weights(&opens));
    assert_eq!(flooded["world"], without["world"]);
    assert!(flooded["sport"]["rarity"] > without["sport"]["rarity"], "but they do count within a topic");
}

#[test]
fn one_voter_has_one_voice() {
    let vote = |voter: &str, higher: bool, level: f64| VoteExample { voter: voter.into(), higher, side: Side { parts: [("scope".to_string(), level)].into(), vector: vec![0.0; 384] } };
    let mut votes = vec![vote("a", true, 3.0), vote("a", false, 0.0)];
    (0..50).for_each(|_| votes.extend([vote("b", false, 3.0), vote("b", true, 0.0)]));
    assert_eq!(vote_agreement(&votes, &Model::default()), (Some(0.5), 2));
}

#[test]
fn versions_are_recorded_and_can_be_undone() {
    let file = File::new();
    let mut store = file.store();
    let verdict = |passed: bool| Verdict { gates: Map::from_iter([("a".to_string(), json!(passed))]), evidence: json!({"test_events": 1}) };
    let good = Model { version: store.next_version().unwrap(), instinct: Some(vec![0.0; 384]), scale: Some((0..=100).map(f64::from).collect()), ..Model::default() };
    store.record_attempt(1.0, 1, &good, &verdict(true)).unwrap();
    let bad = Model { version: store.next_version().unwrap(), ..Model::default() };
    store.record_attempt(2.0, 2, &bad, &verdict(false)).unwrap();
    assert_eq!((good.version, bad.version, store.model().unwrap().version), (2, 3, 2));
    let history = store.history().unwrap();
    assert!(history["attempts"][0]["accepted"] == false && history["attempts"][1]["accepted"] == true && history["active"]["version"] == 2);
    assert!(store.restore(3, 3.0).is_err());
    store.restore(1, 3.0).unwrap();
    assert!(store.model().unwrap().instinct.is_none() && store.model().unwrap().version == 1);
    store.restore(2, 4.0).unwrap();
    assert_eq!((store.model().unwrap().version, store.next_version().unwrap()), (2, 4));
}

#[test]
fn examples_come_back_as_they_were() {
    let file = File::new();
    let mut store = file.store();
    let rows: Vec<Example> = examples(0, false, 3).into_iter().map(|r| Example { newest: 1e9, ..r }).collect();
    store.add_examples(&rows, 1e9).unwrap();
    store.add_examples(&rows, 1e9).unwrap(); // the same event again replaces, it does not double
    let back = store.examples().unwrap();
    assert_eq!(back.len(), rows.len());
    for r in &rows {
        let same = back.iter().find(|b| b.event == r.event && b.region == r.region).unwrap();
        assert!(same.picked_up == r.picked_up && same.side.parts == r.side.parts && (same.side.vector[0] - r.side.vector[0]).abs() < 1e-3);
    }
    store.add_examples(&[], 1e9 + 40.0 * DAY).unwrap();
    assert!(store.examples().unwrap().is_empty());
}

#[test]
fn too_little_evidence_changes_nothing() {
    let file = File::new();
    let mut store = file.store();
    store.add_examples(&examples(0, false, 50).into_iter().map(|r| Example { newest: 1e9, ..r }).collect::<Vec<_>>(), 1e9).unwrap();
    assert_eq!(evolve(&mut store, 1e9, || panic!("not needed")).unwrap(), None);
    assert_eq!(store.history().unwrap()["attempts"], json!([]));
}

// --- a week later ---

fn start() -> f64 { start_of("2027-01-01").unwrap() }

/// Stories s0, s1 ... with these scores, saved on a day counted from 1 January.
fn save(store: &mut Store, day: usize, scores: &[f64]) {
    let (parts, names) = ([("severity".to_string(), 1.0)].into(), scores.iter().enumerate().map(|(n, _)| (format!("s{n}"), format!("Story {n}"))).collect::<Vec<_>>());
    let stories: Vec<StoryDay> = names.iter().zip(scores).map(|((id, title), score)| StoryDay { id, title, topic: "world", score: *score, field: *score, outlets: 1, reports: 1, regions: 1, parts: &parts, vector: &[1.0; 384] }).collect();
    store.save_story_day(&stories, 1, start() + day as f64 * DAY + 60.0).unwrap();
}

fn publish(store: &mut Store, story: &str, day: usize, outlets: &[&str]) {
    let found: Vec<Article> = outlets.iter().map(|o| { let id = format!("{story}{day}{o}"); Article { url: format!("https://example.com/{id}"), id, published: start() + day as f64 * DAY + 99.0, ..article("A later report", "", o, "Europe") } }).collect();
    store.add_articles(&found).unwrap();
    store.save_digest(&json!({}), &found.iter().map(|a| (a.id.clone(), story.to_string())).collect::<Vec<_>>(), 0.0, 0.0).unwrap();
}

#[test]
fn a_story_lasts_only_if_two_outlets_return_in_the_right_days() {
    let file = File::new();
    let mut store = file.store();
    (0..8).for_each(|day| save(&mut store, day, &[90.0, 80.0, 70.0, 60.0]));
    publish(&mut store, "s0", 4, &["BBC", "DW"]);
    publish(&mut store, "s1", 4, &["BBC"]); // one outlet
    publish(&mut store, "s2", 1, &["BBC", "DW"]); // too soon to count
    publish(&mut store, "s3", 8, &["BBC", "DW"]); // too late
    store.save_digest(&json!({}), &[], 0.0, start() + 6.0 * DAY).unwrap(); // articles moved to the archive still count
    assert_eq!([start() + 8.0 * DAY - 1.0, start() + 8.0 * DAY, start() + 8.0 * DAY].map(|now| judge_days(&mut store, now).unwrap()), [0, 1, 0], "settled once");
    assert_eq!(store.judged_scores().unwrap().iter().map(|s| s.later).collect::<Vec<_>>(), [2, 1, 0, 0]);
}

#[test]
fn days_the_app_was_off_are_not_judged() {
    let file = File::new();
    let mut store = file.store();
    save(&mut store, 0, &[90.0]);
    save(&mut store, 8, &[90.0]);
    assert_eq!(judge_days(&mut store, start() + 9.0 * DAY).unwrap(), 0);
    assert!(store.judged_scores().unwrap().is_empty());
    assert_eq!(store.unjudged_days().unwrap(), ["2027-01-09"]);
    assert!(!enough_lessons(&hindsight::examples(store.judged_stories(start()).unwrap())));
}

#[test]
fn the_record_compares_with_a_simple_rival_and_names_what_was_missed() {
    let rows: Vec<Scored> = (0..30).map(|n| Scored { day: "2027-01-01".into(), title: format!("Story {n:02}"), score: 100.0 - n as f64, outlets: n, later: if [0, 1, 25].contains(&n) { 5 } else { 0 } }).collect();
    let record = track_record(&rows);
    assert_eq!([&record["top"], &record["most_outlets"], &record["all"], &record["judged"]], [&json!(2.0), &json!(1.0), &json!(1.0), &json!(1)]);
    assert_eq!(record["days"][0]["missed"], "Story 25");
    assert_eq!(track_record(&[])["days"], json!([]));
}

fn judged(seed: u64, planted: bool) -> Vec<Example> {
    let (mut rng, model) = (Rng::new(seed + 5000), Model::default());
    (0..14).flat_map(|day| (0..60).map(move |n| (day, n))).map(|(day, n)| {
        let parts = random_parts(&mut rng, "world", &model);
        let pull = if planted { 1.6 * (parts["persistence"] - 1.5) } else { 0.0 };
        Example { event: format!("{day}-{n}"), region: format!("day {day}"), topic: "world".into(), newest: day as f64 * DAY, picked_up: rng.next() < 1.0 / (1.0 + (1.2 - pull).exp()),
                  side: Side { parts, vector: normal(&mut rng, 384) } }
    }).collect()
}

fn attempt_with_hindsight(seed: u64, planted: bool, reference: impl Fn(&Model) -> [f64; 2]) -> (Model, Verdict) {
    let (rows, past) = (examples(seed, false, 700), judged(seed, planted));
    assert!(enough_lessons(&past));
    let ((train, test), (lessons, later)) = (split_by_time(&rows), split_by_time(&past));
    let candidate = propose(&train, &Model::default(), &[], seed, &lessons);
    let verdict = judge(&test, &Model::default(), &candidate, &[], &[], &later, reference);
    (candidate, verdict)
}

#[test]
fn it_learns_what_makes_stories_last() {
    let (candidate, verdict) = attempt_with_hindsight(0, true, calm);
    assert!(candidate.weights["world"]["persistence"] > Model::default().weights["world"]["persistence"]);
    assert!(verdict.evidence["lasting"]["after"].as_f64() > verdict.evidence["lasting"]["before"].as_f64());
}

#[test]
fn chance_is_not_mistaken_for_foresight() {
    let accepted = (0..12u64).into_par_iter().filter(|seed| attempt_with_hindsight(*seed, false, |m| REFERENCE.accuracy(m)).1.accepted()).count();
    assert!(accepted <= 1, "{accepted} of 12");
}
