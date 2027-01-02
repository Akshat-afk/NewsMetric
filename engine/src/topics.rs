//! Gives every event one topic, from its meaning, the publishers' own sections and what its headlines say outright.

use std::collections::BTreeMap;

use crate::article::{Article, Report, THIRD, common};
use crate::feeds::path_of;
use crate::maths::{Logistic, argmax, dot, unit};
use crate::rules::RULES;

const MIN_PER_SECTION: usize = 30;
const PLAIN: f64 = 1.0; // enough to decide

/// The example lines of every topic, as vectors.
pub struct Topics {
    lines: Vec<(usize, Vec<f32>)>,
}

/// Learned from the sections newsrooms put today's articles in.
pub struct Sections(Logistic);

impl Topics {
    pub fn lines() -> Vec<String> {
        RULES.topics.iter().flat_map(|(_, _, lines)| lines.clone()).collect()
    }

    /// `vectors` belong to lines(), in that order.
    pub fn new(vectors: Vec<Vec<f32>>) -> Topics {
        let owners = RULES.topics.iter().enumerate().flat_map(|(n, (_, _, lines))| lines.iter().map(move |_| n));
        Topics { lines: owners.zip(vectors).collect() }
    }

    /// Best match with the example lines, per topic.
    fn by_lines(&self, v: &[f32]) -> Vec<f64> {
        let mut best = vec![f64::MIN; RULES.topics.len()];
        for (topic, line) in &self.lines {
            best[*topic] = best[*topic].max(dot(line, v) as f64);
        }
        best
    }

    /// None when there are too few articles to learn from.
    pub fn learn(&self, articles: &[Article], vectors: &[&[f32]]) -> Option<Sections> {
        let r = &*RULES;
        let number = |key: &str| r.topics.iter().position(|(k, ..)| k == key);
        if r.sections.iter().any(|s| articles.iter().filter(|a| a.topic == *s).count() < MIN_PER_SECTION) {
            return None;
        }
        let (mut rows, mut labels): (Vec<&[f32]>, Vec<usize>) = (vec![], vec![]);
        for (a, v) in articles.iter().zip(vectors) {
            if r.sections.contains(&a.topic) {
                rows.push(v);
                labels.push(number(&a.topic).unwrap());
            } else if a.topic.is_empty() {
                // No feed has a section for war, disasters or crime: those come from clear matches with the lines
                let scores = self.by_lines(v);
                let best = argmax(scores.iter().copied());
                let second = scores.iter().enumerate().filter(|(i, _)| *i != best).map(|(_, s)| *s).fold(f64::MIN, f64::max);
                if !r.sections.contains(&r.topics[best].0) && scores[best] - second > 0.04 {
                    rows.push(v);
                    labels.push(best);
                }
            }
        }
        for (topic, line) in &self.lines {
            rows.push(line);
            labels.push(*topic);
        }
        Some(Sections(Logistic::fit(&rows, &labels, r.topics.len())))
    }

    pub fn classify(&self, vector: &[f32], reports: &[Report], learned: Option<&Sections>) -> &'static str {
        let r = &*RULES;
        let v = unit(vector);
        let by_number = match learned { Some(Sections(m)) => m.chances(&v), None => self.by_lines(&v) };
        let mut scores: Vec<(&'static str, f64)> = RULES.topics.iter().map(|(k, ..)| k.as_str()).zip(by_number).collect();
        if learned.is_some() {
            scores.sort_by_key(|(k, _)| *k);
        }
        let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
        for report in reports {
            let a = report.article;
            let path = || r.paths.iter().find(|(_, p)| p.hits(path_of(&a.url))).map_or("", |(t, _)| t);
            let topic = if a.topic.is_empty() { path() } else { &a.topic };
            if !topic.is_empty() {
                *votes.entry(topic).or_default() += 1;
            }
        }
        for (key, count) in &votes {
            if let Some(s) = scores.iter_mut().find(|(k, _)| k == key) {
                s.1 += r.section_trust[*key] * *count as f64 / reports.len() as f64;
            }
        }
        let top = |scores: &[(&'static str, f64)]| scores[argmax(scores.iter().map(|s| s.1))].0;
        let add = |scores: &mut Vec<(&'static str, f64)>, key: &str, n: f64| scores.iter_mut().filter(|(k, _)| *k == key).for_each(|s| s.1 += n);
        let title = |share: f64, rule: &str| common(reports, share, |x| r.get(rule).hits(&x.article.title));
        if !votes.contains_key("sport") {
            if title(0.3, "law") && top(&scores) != "business" { // newsrooms file trade laws under business
                add(&mut scores, "politics", PLAIN);
            } else if title(0.5, "party") && !title(THIRD, "trouble") && reports.iter().all(|x| x.read.title_toll.0 == 0) {
                add(&mut scores, "culture", PLAIN);
            }
        }
        if learned.is_none() {
            for key in ["sport", "culture"] {
                if !votes.contains_key(key) { // these count for less, so do not guess them lightly
                    add(&mut scores, key, -0.08);
                }
            }
        }
        top(&scores)
    }
}

/// Interests that at least a third of the event's articles are about.
pub fn interests_in(topic: &str, reports: &[Report]) -> Vec<&'static str> {
    let Some((_, group)) = RULES.interests.iter().find(|(t, _)| t == topic) else { return vec![] };
    group.iter().filter(|i| {
        let hits = reports.iter().map(|r| r.article).filter(|a| i.link.hits(&a.url) || i.words.hits(&a.title) || i.words.count(&a.summary) > 1).count();
        hits as f64 >= (reports.len() as f64 / 3.0).max(1.0)
    }).map(|i| i.key.as_str()).collect()
}
