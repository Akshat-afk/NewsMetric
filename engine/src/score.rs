//! The scores: how much an event matters to the world, and how big it is within its own topic. Each part runs from 0 to 3 and says why.

use std::collections::{BTreeMap, HashMap};

use ahash::AHashSet;
use serde_json::{Value, json};

use crate::article::{Report, THIRD, common, runs};
use crate::maths::sum;
use crate::rules::{Places, RULES};
use crate::text::round;
use crate::toll::agreed_toll;

pub type Weights = HashMap<String, f64>;
/// The level of each part, 0 to 3.
pub type Levels = BTreeMap<String, f64>;
const FILLER_FACTOR: f64 = 0.35;

pub struct Part {
    pub key: &'static str,
    pub level: f64,
    pub reason: String,
}

fn part(key: &'static str, level: f64, reason: impl Into<String>) -> Part {
    Part { key, level, reason: reason.into() }
}

pub fn levels(parts: &[Part]) -> Levels {
    parts.iter().map(|p| (p.key.to_string(), p.level)).collect()
}

/// Newsroom interest, held back when nothing serious happened: many newsrooms ran it, but it changes little.
pub fn damped(pickup: f64, severity: f64) -> f64 {
    pickup * (0.4 + 0.6 * (severity / 1.2).min(1.0))
}

pub struct Score {
    pub total: f64,
    pub parts: Vec<Part>,
    pub countries: Vec<usize>,
    pub touches: Vec<usize>,
}

impl Score {
    pub fn level(&self, key: &str) -> f64 {
        self.parts.iter().find(|p| p.key == key).map_or(0.0, |p| p.level)
    }
}

/// How many outlets and how many separate reports stand behind a story. Outlets that print the same text count as one report.
#[derive(Clone, Copy)]
pub struct Coverage {
    pub outlets: usize,
    pub reports: usize,
}

/// What is needed to see whether two outlets print the same text.
pub struct Print<'a> {
    pub outlet: &'a str,
    pub title_words: &'a [String],
    pub runs: &'a AHashSet<u64>,
}

impl Coverage {
    pub fn of(all: &[Report]) -> Coverage {
        Coverage::count(&all.iter().map(|r| Print { outlet: &r.article.outlet, title_words: &r.read.title_words, runs: &r.read.runs }).collect::<Vec<_>>())
    }

    pub fn count(all: &[Print]) -> Coverage {
        let mut outlets: Vec<(&str, Vec<&Print>)> = vec![];
        for r in all {
            match outlets.iter_mut().find(|(name, _)| *name == r.outlet) {
                Some((_, mine)) => mine.push(r),
                None => outlets.push((r.outlet, vec![r])),
            }
        }
        let n = outlets.len();
        let mut group: Vec<usize> = (0..n).collect();
        fn root(group: &mut [usize], mut i: usize) -> usize {
            while group[i] != i {
                group[i] = group[group[i]];
                i = group[i];
            }
            i
        }
        for i in 0..n {
            for j in 0..i {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                if a != b && outlets[i].1.iter().any(|x| outlets[j].1.iter().any(|y| same_text(x, y))) {
                    group[a] = b;
                }
            }
        }
        Coverage { outlets: n, reports: (0..n).filter(|i| group[*i] == *i).count() }
    }

    fn reason(&self) -> String {
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let found = format!("{} outlet{}", self.outlets, plural(self.outlets));
        if self.reports >= self.outlets { found } else { format!("{found}, {} separate report{}", self.reports, plural(self.reports)) }
    }
}

/// A long run of identical words, or nearly the whole headline.
fn same_text(a: &Print, b: &Print) -> bool {
    let (small, large) = if a.runs.len() < b.runs.len() { (a, b) } else { (b, a) };
    if small.runs.iter().any(|r| large.runs.contains(r)) {
        return true;
    }
    let (x, y) = (a.title_words, b.title_words);
    let size = 6.max((0.75 * x.len().min(y.len()) as f64).ceil() as usize);
    if x.len() < size || y.len() < size {
        return false;
    }
    let shared = runs(x, size);
    runs(y, size).iter().any(|r| shared.contains(r))
}

fn pickup_reason(level: f64) -> &'static str {
    match level {
        l if l >= 2.25 => "The kind of story newsrooms in other regions usually pick up",
        l if l >= 1.2 => "Sometimes picked up in other regions",
        _ => "Rarely picked up outside its own region",
    }
}

fn regions(reports: &[Report]) -> usize {
    let mut seen: Vec<&str> = reports.iter().map(|r| r.article.region.as_str()).filter(|r| !r.is_empty()).collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

/// Points each part adds to the total.
pub fn contributions(parts: &[Part], topic: &str, weights: &Weights) -> Vec<f64> {
    let all = sum(parts.iter().map(|p| weights[p.key]));
    let factor = RULES.factor(topic) * 100.0 / (3.0 * all);
    parts.iter().map(|p| round(weights[p.key] * p.level * factor, 1)).collect()
}

/// `coverage` counts the other events of the same story too. None leaves that part out, for data without outlets.
pub fn score_event(reports: &[Report], topic: &str, coverage: Option<Coverage>, pickup: Option<f64>, weights: &Weights) -> Score {
    let n = reports.len() as f64;
    let share = |share: f64, test: fn(&Report) -> bool| common(reports, share, test);
    let past = reports.iter().filter(|r| r.read.looks_back).count() as f64 >= (0.5 * n).max(1.0);
    let old_deaths = past || share(0.5, |r| r.read.court);
    let soft = topic == "sport" || topic == "culture";
    let mut parts = vec![];

    let toll = if old_deaths { (0, String::new(), 0) } else { agreed_toll(reports) };
    let (conflict, emergency) = (share(THIRD, |r| r.read.conflict.0), share(THIRD, |r| r.read.emergency.0));
    let decision = share(0.3, |r| r.read.decision);
    let (mut value, mut why) = if toll.0 > 0 && !soft {
        ((1.3 + 0.85 * (toll.0 as f64).log10()).min(3.0), toll.1.as_str())
    } else if !soft && !old_deaths && share(THIRD, |r| r.read.death_word) {
        (1.3, "Loss of life reported")
    } else {
        (0.0, if past { "Looks back at an earlier event" } else { "No deaths or major disruption reported" })
    };
    if !soft {
        let (floor, label) = if past {
            (0.0, "")
        } else if conflict {
            (2.0, "Involves armed conflict or a serious threat of it")
        } else if emergency {
            (2.0, "A major emergency")
        } else if share(THIRD, |r| r.read.disruptive) || share(THIRD, |r| r.read.conflict.1) || share(THIRD, |r| r.read.emergency.1) {
            (1.2, "Causes disruption beyond those directly involved")
        } else {
            (0.0, "")
        };
        if floor > value {
            (value, why) = (floor, label);
        } else if floor == 2.0 {
            value = (value + 0.4).min(3.0);
        }
        if value < 1.6 && !past && decision {
            (value, why) = (1.6, "A decision that changes how countries or their people are governed");
        }
    }
    let alone = toll.0 <= 1 && share(0.5, |r| r.read.one_person) && !share(THIRD, |r| r.read.high_office) && !decision && !conflict && !emergency;
    if alone && value > 0.8 {
        (value, why) = (0.8, "Concerns one person");
    }
    parts.push(part("severity", value, why));

    let need = (0.25 * n).max(1.0);
    let named = reports.iter().fold(Places::default(), |mut all, r| { all.join(&r.read.places_now); all });
    let mut places: Vec<(usize, usize)> = named.iter().map(|c| (c, reports.iter().filter(|r| r.read.places_now.has(c)).count()))
        .filter(|(_, count)| *count as f64 >= need).collect();
    places.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let countries: Vec<usize> = places.into_iter().map(|(c, _)| c).collect();
    let name = |i: usize| &RULES.countries[countries[i]].0;
    let regions = regions(reports);
    let mut value: f64 = match countries.len() { 0 => 0.4, 1 => 0.9, 2 => 1.8, _ => 2.2 };
    if countries.len() <= 1 && share(0.5, |r| r.read.national) {
        value = value.max(1.5);
    }
    if share(0.3, |r| r.read.global) {
        value += 0.5;
    }
    if coverage.is_some() && regions >= 3 {
        value += 0.4;
    }
    let scope = value.min(if alone { 1.0 } else { 3.0 });
    let why = match countries.len() {
        _ if alone => "Concerns one person".into(),
        0 => if scope >= 1.5 { "National or international reach" } else { "No wider reach found" }.into(),
        1 if scope >= 1.5 => format!("National reach in {}", name(0)),
        1 => format!("Within {}", name(0)),
        2 => format!("Involves {} and {}", name(0), name(1)),
        m => format!("Involves {}, {} and {} other {}", name(0), name(1), m - 2, if m == 3 { "country" } else { "countries" }),
    };
    parts.push(part("scope", scope, why));

    if let Some(c) = coverage {
        let wide = if regions > 1 && c.reports >= c.outlets { format!(" in {regions} regions") } else { String::new() };
        parts.push(part("coverage", (3.0 * (c.reports.max(1) as f64).ln() / 12f64.ln()).min(3.0), c.reason() + &wide));
    }

    parts.push(if share(0.2, |r| r.read.rare) {
        part("novelty", 2.4, "Described as a first, a record or highly unusual")
    } else if past || share(0.5, |r| r.read.routine) {
        part("novelty", 0.0, "Scheduled, recurring or looking back")
    } else {
        part("novelty", 1.0, "Nothing marks it as unusual")
    });

    let (first, last) = span(reports);
    let hours = (last - first) / 3600.0;
    let (mut value, mut why): (f64, String) = if share(0.25, |r| r.read.long) {
        (2.4, "Likely to matter for years".into())
    } else if share(0.25, |r| r.read.medium) {
        (1.6, "Likely to run for weeks or months".into())
    } else {
        (0.5, "Looks like a one-day story".into())
    };
    if hours >= 30.0 && reports.len() >= 4 {
        value = (value + 0.5).min(3.0);
        if why.starts_with("Looks") {
            why = format!("Already in the news for {} hours", round(hours, 0));
        }
    }
    parts.push(if past || soft { part("persistence", 0.3, "Looks like a one-day story") } else { part("persistence", value, why) });

    let touches: Vec<usize> = (0..RULES.sectors.len()).filter(|s| common(reports, 0.25, |r| r.read.sectors >> s & 1 == 1)).collect();
    let level = if soft { 0.0 } else { touches.len().saturating_sub(1).min(3) as f64 };
    let listed: Vec<&str> = touches.iter().take(3).map(|s| RULES.sectors[*s].0.as_str()).collect();
    parts.push(part("cascading", level, if level > 0.0 { format!("Touches {}", listed.join(", ")) } else { "No knock-on effects found".into() }));

    if let Some(p) = pickup {
        parts.push(part("pickup", damped(p, parts[0].level), pickup_reason(p)));
    }
    let all = sum(parts.iter().map(|p| weights[p.key]));
    let total = 100.0 * sum(parts.iter().map(|p| weights[p.key] * p.level)) / (3.0 * all) * RULES.factor(topic);
    parts.iter_mut().for_each(|p| p.level = round(p.level, 2));
    Score { total: round(total, 1), parts, countries, touches }
}

/// First and last publication time.
pub fn span(reports: &[Report]) -> (f64, f64) {
    reports.iter().fold((f64::MAX, f64::MIN), |(a, b), r| (a.min(r.article.published), b.max(r.article.published)))
}

/// The questions for sport, culture, technology, science and business.
pub fn field_parts(reports: &[Report], topic: &str, coverage: Coverage, pickup: Option<f64>) -> Vec<Part> {
    let title = |share: f64, rule: &crate::rules::Rule| common(reports, share, |r| rule.hits(&r.article.title));
    let texts: Vec<String> = reports.iter().map(|r| format!("{}. {}", r.article.title, r.article.summary)).collect();
    let text = |share: f64, rule: &crate::rules::Rule| {
        texts.iter().filter(|t| rule.hits(t)).count() as f64 >= (share * texts.len() as f64).max(1.0)
    };
    let regions = regions(reports);
    let (high, some) = &RULES.stakes[topic];
    let mut parts = vec![
        part("coverage", (3.0 * (coverage.reports.max(1) as f64).ln() / 8f64.ln()).min(3.0), coverage.reason()),
        part("reach", match regions { 0 | 1 => 0.0, 2 => 1.2, 3 => 2.2, _ => 3.0 },
             if regions > 1 { format!("Reported in {regions} regions of the world") } else { "Reported in one region".into() }),
        if title(0.4, high) {
            part("stakes", if title(0.75, high) { 3.0 } else { 2.4 }, "A major kind of event in this topic")
        } else if title(0.4, some) || text(0.5, high) {
            part("stakes", 1.4, "Matters to people who follow this topic")
        } else {
            part("stakes", 0.3, "No clear consequence found")
        },
        if title(0.5, RULES.get("filler")) {
            part("substance", 0.0, "A guide, list, question or promotion, not a report")
        } else if title(0.5, RULES.get("talk")) {
            part("substance", 1.3, "Mostly what someone said or plans")
        } else {
            part("substance", 3.0, "Reports something that happened")
        },
        if text(0.25, RULES.get("rare")) { part("rarity", 2.5, "Described as a first or a record") } else { part("rarity", 0.5, "Nothing marks it as unusual") },
    ];
    if let Some(p) = pickup {
        parts.push(part("pickup", p, pickup_reason(p)));
    }
    parts
}

pub fn field_total(parts: &Levels, weights: &Weights) -> f64 {
    let total = 100.0 * sum(parts.iter().map(|(k, v)| weights[k] * v)) / (3.0 * sum(parts.keys().map(|k| weights[k])));
    total * if parts["substance"] == 0.0 { FILLER_FACTOR } else { 1.0 }
}

/// {"score", "parts"} for the page. Topics without questions of their own keep the world rubric, without that topic's discount.
pub fn score_field(reports: &[Report], topic: &str, world: &Score, coverage: Coverage, pickup: Option<f64>,
                   weights: Option<&Weights>, world_weights: &Weights) -> Value {
    let own = RULES.field_topics.iter().any(|t| t == topic);
    let parts = if own { field_parts(reports, topic, coverage, pickup) } else { vec![] };
    let (parts, names, total, raw): (&[Part], _, f64, Vec<f64>) = if own {
        let weights = weights.unwrap_or(&RULES.field_weights);
        (&parts, &RULES.field_names, field_total(&levels(&parts), weights), parts.iter().map(|p| weights[p.key] * p.level).collect())
    } else {
        (&world.parts, &RULES.names, world.total / RULES.factor(topic), contributions(&world.parts, "world", world_weights))
    };
    let share = total / sum(raw.iter().copied()).max(1e-9);
    let rows: Vec<Value> = names.iter().filter_map(|(key, name)| parts.iter().position(|p| p.key == key).map(|i| {
        json!({"key": key, "name": name, "level": round(parts[i].level, 2), "points": round(raw[i] * share, 1), "reason": parts[i].reason})
    })).collect();
    json!({"score": round(total, 1), "parts": rows})
}
