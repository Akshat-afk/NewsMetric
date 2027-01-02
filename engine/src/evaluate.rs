//! Checks the ranking against labelled events, so that a change can be shown to help or hurt.

use rayon::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::article::{Article, Read, Report};
use crate::digest::Model;
use crate::embed::{Failure, Meaning};
use crate::maths::mean;
use crate::score::{Coverage, field_parts, field_total, levels, score_event};
use crate::text::{first_chars, round};
use crate::topics::Topics;

pub const EVENTS: &str = include_str!("../data/reference_events.json");
pub const FIELDS: &str = include_str!("../data/reference_fields.json");

#[derive(Deserialize)]
pub struct Labelled {
    pub events: Vec<Event>,
}

#[derive(Deserialize)]
pub struct Event {
    pub articles: Vec<Article>,
    /// 0 to 3, given by hand
    pub label: f64,
    pub split: String,
    #[serde(default)]
    pub topic: String,
}

pub fn with_reports<T>(articles: &[Article], work: impl FnOnce(&[Report]) -> T) -> T {
    let read: Vec<Read> = articles.iter().map(Read::new).collect();
    work(&articles.iter().zip(&read).map(|(article, read)| Report { article, read }).collect::<Vec<_>>())
}

/// Of all pairs where one event is labelled more important, how often the score agrees. 0.5 is chance, 1.0 is perfect. Ties count half.
pub fn pair_accuracy(rows: &[(f64, f64)]) -> f64 {
    let (mut agreed, mut pairs) = (0.0, 0.0);
    for (score, label) in rows {
        for (other, _) in rows.iter().filter(|(_, l)| label > l) {
            agreed += if score > other { 1.0 } else if score == other { 0.5 } else { 0.0 };
            pairs += 1.0;
        }
    }
    agreed / pairs
}

/// Share of the top 10 that are labelled significant (2) or major (3).
fn top_precision(rows: &[(f64, f64)]) -> f64 {
    let mut order = rows.to_vec();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let top = &order[..order.len().min(10)];
    top.iter().filter(|r| r.1 >= 2.0).count() as f64 / top.len().max(1) as f64
}

/// The middle of each event's articles, as a vector.
pub fn centres(events: &[Event], meaning: &mut Meaning, summary: usize) -> Result<Vec<Vec<f32>>, Failure> {
    let texts: Vec<String> = events.iter().flat_map(|e| &e.articles).map(|a| format!("{}. {}", a.title, first_chars(&a.summary, summary))).collect();
    let vectors = meaning.embed(&texts)?;
    let mut rest = &vectors[..];
    Ok(events.iter().map(|e| {
        let (own, others) = rest.split_at(e.articles.len());
        rest = others;
        mean(own.iter().map(|v| &v[..]))
    }).collect())
}

/// (title, {"tune", "held_out"}) for the world ranking and, with the built-in labels, for the order within topics.
pub fn evaluate(labels: Option<&str>, meaning: &mut Meaning) -> Result<Vec<(&'static str, Value)>, Failure> {
    let model = Model::default();
    let events = serde_json::from_str::<Labelled>(labels.unwrap_or(EVENTS))?.events;
    if events.iter().any(|e| e.articles.is_empty()) {
        return Err("Every labelled event needs at least one article.".into());
    }
    let topics = Topics::new(meaning.embed(&Topics::lines())?);
    let world: Vec<[(f64, f64); 2]> = events.par_iter().zip(centres(&events, meaning, usize::MAX)?).map(|(e, centre)| with_reports(&e.articles, |r| {
        let coverage = Coverage::of(r);
        [(score_event(r, topics.classify(&centre, r, None), Some(coverage), None, &model.weights["world"]).total, e.label), (coverage.outlets as f64, e.label)]
    })).collect();
    let report = |events: &[Event], rows: &[Vec<(f64, f64)>], describe: &dyn Fn(&[Vec<(f64, f64)>]) -> Value| -> Value {
        let mut out = json!({});
        for name in ["tune", "held_out"] {
            let mine: Vec<Vec<(f64, f64)>> = events.iter().zip(rows).filter(|(e, _)| e.split == name).map(|(_, r)| r.clone()).collect();
            if !mine.is_empty() {
                out[name] = describe(&mine);
            }
        }
        out
    };
    let column = |rows: &[Vec<(f64, f64)>], n: usize| rows.iter().map(|r| r[n]).collect::<Vec<_>>();
    let pairs = |rows: &[Vec<(f64, f64)>], n: usize| round(pair_accuracy(&column(rows, n)), 3);
    let mut all = vec![("world ranking", report(&events, &world.iter().map(|r| r.to_vec()).collect::<Vec<_>>(), &|rows| json!({
        "events": rows.len(), "pair accuracy": pairs(rows, 0), "pair accuracy outlet count only": pairs(rows, 1),
        "top 10 significant": top_precision(&column(rows, 0)), "top 10 significant outlet count only": top_precision(&column(rows, 1))})))];
    if labels.is_none() {
        let events = serde_json::from_str::<Labelled>(FIELDS)?.events;
        let rows: Vec<Vec<(f64, f64)>> = events.par_iter().map(|e| with_reports(&e.articles, |r| {
            let coverage = Coverage::of(r);
            let field = field_total(&levels(&field_parts(r, &e.topic, coverage, None)), &model.weights[&e.topic]);
            let world = score_event(r, &e.topic, Some(coverage), None, &model.weights["world"]).total;
            [field, world, coverage.outlets as f64].map(|n| (n, e.label)).to_vec()
        })).collect();
        all.push(("within topics", report(&events, &rows, &|rows| json!({
            "events": rows.len(), "pair accuracy": pairs(rows, 0), "pair accuracy world score": pairs(rows, 1), "pair accuracy outlet count only": pairs(rows, 2)}))));
    }
    Ok(all)
}
