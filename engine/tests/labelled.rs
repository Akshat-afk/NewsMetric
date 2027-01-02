//! The 270 labelled events must keep their scores. expected.json holds the answers of the first version, which was written in Python.
//! Change a rule on purpose and these numbers change with it: write the file anew with `UPDATE=1 cargo test --release --test labelled`.

mod common;

use std::collections::BTreeMap;

use common::with_reports;
use newsmetric_engine::article::Article;
use newsmetric_engine::digest::Model;
use newsmetric_engine::rules::RULES;
use newsmetric_engine::score::{Coverage, score_event, score_field};
use newsmetric_engine::toll::{agreed_toll, death_toll};
use newsmetric_engine::topics::interests_in;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Labelled { events: Vec<Event> }
#[derive(Deserialize)]
struct Event { articles: Vec<Article>, label: f64, split: String }
#[derive(Deserialize, Serialize)]
struct Expected { events: Vec<Row>, fields: Vec<Row> }
#[derive(Debug, Deserialize, Serialize)]
struct Row {
    topic: String, total: f64, levels: BTreeMap<String, f64>, countries: Vec<String>, reasons: BTreeMap<String, String>, field: f64,
    toll: (i64, String, usize), tolls: Vec<i64>, interests: Vec<String>,
}

fn data() -> [(Vec<Event>, Vec<Row>); 2] {
    let read = |text: &str| serde_json::from_str::<Labelled>(text).unwrap().events;
    let expected: Expected = serde_json::from_str(include_str!("expected.json")).unwrap();
    [(read(include_str!("../data/reference_events.json")), expected.events),
     (read(include_str!("../data/reference_fields.json")), expected.fields)]
}

/// Everything the scorer says about an event. Its topic is given, because finding it needs the language model.
fn judged(event: &Event, topic: &str) -> Row {
    with_reports(&event.articles, |reports| {
        let (coverage, weights) = (Coverage::of(reports), &Model::default().weights["world"]);
        let score = score_event(reports, topic, Some(coverage), None, weights);
        let field = score_field(reports, topic, &score, coverage, None, None, weights);
        let sorted = |mut names: Vec<String>| { names.sort(); names };
        Row {
            topic: topic.into(), total: score.total, field: field["score"].as_f64().unwrap(), toll: agreed_toll(reports),
            levels: score.parts.iter().map(|p| (p.key.to_string(), p.level)).collect(),
            reasons: score.parts.iter().map(|p| (p.key.to_string(), p.reason.clone())).collect(),
            countries: sorted(score.countries.iter().map(|c| RULES.countries[*c].0.clone()).collect()),
            tolls: event.articles.iter().map(|a| death_toll(&format!("{}. {}", a.title, a.summary)).0).collect(),
            interests: sorted(interests_in(topic, reports).iter().map(|i| i.to_string()).collect()),
        }
    })
}

#[test]
fn every_score_toll_country_and_reason_stays_the_same() {
    let sets = data().map(|(events, rows)| { assert_eq!(events.len(), rows.len()); events.iter().zip(rows).map(|(e, old)| (e.articles[0].title.clone(), judged(e, &old.topic), old)).collect::<Vec<_>>() });
    if std::env::var_os("UPDATE").is_some() {
        let [events, fields] = sets.map(|set| set.into_iter().map(|(_, new, _)| new).collect());
        std::fs::write("tests/expected.json", serde_json::to_string(&Expected { events, fields }).unwrap() + "\n").unwrap();
        return;
    }
    assert_eq!(sets.iter().map(Vec::len).sum::<usize>(), 270);
    for (name, new, old) in sets.into_iter().flatten() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(new.total, old.total) && close(new.field, old.field), "{name}: {} and {} instead of {} and {}", new.total, new.field, old.total, old.field);
        assert!(new.levels.len() == old.levels.len() && new.levels.iter().all(|(k, v)| close(*v, old.levels[k])), "{name}: {:?} instead of {:?}", new.levels, old.levels);
        assert_eq!((new.reasons, new.countries, new.toll, new.tolls, new.interests), (old.reasons, old.countries, old.toll, old.tolls, old.interests), "{name}");
    }
}

/// Of all pairs where people rated one event higher, how often the score agrees.
#[test]
fn the_ranking_agrees_with_people() {
    for (n, (events, rows)) in data().into_iter().enumerate() {
        let held: Vec<(f64, f64)> = events.iter().zip(&rows).filter(|(e, _)| e.split == "held_out").map(|(e, row)| {
            with_reports(&e.articles, |reports| {
                let model = Model::default();
                let score = score_event(reports, &row.topic, Some(Coverage::of(reports)), None, &model.weights["world"]);
                let field = score_field(reports, &row.topic, &score, Coverage::of(reports), None, None, &model.weights["world"]);
                (e.label, if n == 0 { score.total } else { field["score"].as_f64().unwrap() })
            })
        }).collect();
        let pairs: Vec<f64> = held.iter().flat_map(|a| held.iter().filter(move |b| a.0 > b.0)
            .map(move |b| if a.1 > b.1 { 1.0 } else if a.1 == b.1 { 0.5 } else { 0.0 })).collect();
        let accuracy = pairs.iter().sum::<f64>() / pairs.len() as f64;
        println!("agreement with people: {accuracy:.3}");
        assert!(accuracy >= if n == 0 { 0.85 } else { 0.7 }, "{accuracy}");
    }
}
