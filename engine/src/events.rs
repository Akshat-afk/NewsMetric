//! Groups articles that report the same event, and events that belong to the same story.

use ahash::AHashMap;
use kodama::{Method, linkage};
use rayon::prelude::*;

use crate::maths::{dot, unit};
use crate::rules::{Places, RULES};
use crate::text::words;

const MEANING_WEIGHT: f32 = 0.7;
const DISTANCE_THRESHOLD: f32 = 0.62; // lower = smaller, stricter events
pub const WINDOW_HOURS: f64 = 72.0;
const DIFFERENT_PLACE_PENALTY: f32 = 0.12;
const STORY_LEAD: f64 = 0.40;
const STORY_REST: f64 = 0.30;

/// The words of each text and how telling they are: rare words weigh more, and every text has length 1.
pub struct Words {
    rows: Vec<Vec<(u32, f32)>>,
    terms: usize,
}

impl Words {
    pub fn new(texts: &[String], skip_years: bool) -> Words {
        let split: Vec<Vec<String>> = texts.par_iter().map(|t| {
            words(t).into_iter().filter(|w| w.chars().nth(1).is_some() && !RULES.stop_words.contains(w) && !(skip_years && is_year(w))).collect()
        }).collect();
        let mut numbers: AHashMap<&str, u32> = AHashMap::new();
        let mut rows: Vec<Vec<(u32, f32)>> = vec![];
        let mut seen_in: Vec<u32> = vec![];
        for text in &split {
            let mut row: Vec<u32> = text.iter().map(|w| {
                let next = numbers.len() as u32;
                *numbers.entry(w).or_insert(next)
            }).collect();
            seen_in.resize(numbers.len(), 0);
            row.sort_unstable();
            let counted: Vec<(u32, f32)> = row.chunk_by(|a, b| a == b).map(|c| (c[0], 1.0 + (c.len() as f32).ln())).collect();
            counted.iter().for_each(|(w, _)| seen_in[*w as usize] += 1);
            rows.push(counted);
        }
        let n = texts.len() as f32;
        for row in &mut rows {
            row.iter_mut().for_each(|(w, x)| *x *= ((1.0 + n) / (1.0 + seen_in[*w as usize] as f32)).ln() + 1.0);
            let length = row.iter().map(|(_, x)| x * x).sum::<f32>().sqrt().max(1e-9);
            row.iter_mut().for_each(|(_, x)| *x /= length);
        }
        Words { rows, terms: seen_in.len() }
    }

    /// How much two texts share, 0 to 1.
    fn shared(&self, i: usize, j: usize) -> f32 {
        let (mut a, mut b, mut sum) = (self.rows[i].iter().peekable(), self.rows[j].iter().peekable(), 0.0);
        while let (Some((x, p)), Some((y, q))) = (a.peek(), b.peek()) {
            match x.cmp(y) {
                std::cmp::Ordering::Less => { a.next(); }
                std::cmp::Ordering::Greater => { b.next(); }
                std::cmp::Ordering::Equal => { sum += p * q; a.next(); b.next(); }
            }
        }
        sum
    }

    /// For each word, the texts that hold it.
    fn by_word(&self) -> Vec<Vec<(u32, f32)>> {
        let mut out = vec![vec![]; self.terms];
        for (i, row) in self.rows.iter().enumerate() {
            row.iter().for_each(|(w, x)| out[*w as usize].push((i as u32, *x)));
        }
        out
    }
}

fn is_year(word: &str) -> bool {
    word.len() == 4 && word.starts_with("20") && word.bytes().all(|b| b.is_ascii_digit())
}

/// Article positions, one list per event. Meaning and shared words count; articles far apart in time cannot be grouped.
///
/// Two groups only join when they are, on average, closer than the threshold, so at least one pair must be closer. Articles that are
/// not linked by any such chain of pairs can never share an event. Each chain is therefore grouped by itself, with the same result
/// as grouping everything at once, and much less work.
pub fn group_events(texts: &[String], vectors: &[&[f32]], times: &[f64], places: &[Places]) -> Vec<Vec<usize>> {
    let n = texts.len();
    let words = Words::new(texts, false);
    let by_word = words.by_word();
    // distances[i] holds the distances from article i to all later ones
    let distances: Vec<Vec<f32>> = (0..n).into_par_iter().with_min_len(8).map_init(|| vec![0f32; n], |shared, i| {
        shared[i + 1..].fill(0.0);
        for (w, x) in &words.rows[i] {
            let holders = &by_word[*w as usize];
            for (j, y) in &holders[holders.partition_point(|(j, _)| *j as usize <= i)..] {
                shared[*j as usize] += x * y;
            }
        }
        (i + 1..n).map(|j| {
            if (times[i] - times[j]).abs() > WINDOW_HOURS * 3600.0 {
                return 2.0;
            }
            let d = 1.0 - (MEANING_WEIGHT * dot(vectors[i], vectors[j]) + (1.0 - MEANING_WEIGHT) * shared[j]);
            let apart = !places[i].is_empty() && !places[j].is_empty() && !places[i].meets(&places[j]);
            d.clamp(0.0, 2.0) + if apart { DIFFERENT_PLACE_PENALTY } else { 0.0 }
        }).collect()
    }).collect();

    let mut chains = Groups::new(n);
    for (i, row) in distances.iter().enumerate() {
        row.iter().enumerate().filter(|(_, d)| **d < DISTANCE_THRESHOLD).for_each(|(k, _)| chains.join(i, i + 1 + k));
    }
    let mut events: Vec<Vec<usize>> = chains.lists().into_par_iter().flat_map_iter(|chain| {
        if chain.len() < 2 {
            return vec![chain];
        }
        let mut pairs: Vec<f64> = vec![];
        for (k, i) in chain.iter().enumerate() {
            pairs.extend(chain[k + 1..].iter().map(|j| distances[*i][j - i - 1] as f64));
        }
        let steps = linkage(&mut pairs, chain.len(), Method::Average);
        let mut groups = Groups::new(2 * chain.len());
        for (k, step) in steps.steps().iter().enumerate() {
            if step.dissimilarity < DISTANCE_THRESHOLD as f64 {
                groups.join(step.cluster1, chain.len() + k);
                groups.join(step.cluster2, chain.len() + k);
            }
        }
        groups.lists().into_iter().map(|g| g.into_iter().filter(|m| *m < chain.len()).map(|m| chain[m]).collect::<Vec<_>>())
            .filter(|g| !g.is_empty()).collect()
    }).collect();
    events.sort_by_key(|e| e[0]);
    events
}

struct Groups(Vec<usize>);

impl Groups {
    fn new(n: usize) -> Groups {
        Groups((0..n).collect())
    }
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
    fn lists(mut self) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = vec![vec![]; self.0.len()];
        for i in 0..self.0.len() {
            let root = self.root(i);
            out[root].push(i);
        }
        out.retain(|g| !g.is_empty());
        out
    }
}

/// How much two events have in common beyond what any two news stories do: the average story is taken out of every event first.
pub struct Closeness {
    own: Vec<Vec<f32>>,
    words: Words,
}

impl Closeness {
    pub fn new(centres: &[Vec<f32>], texts: &[String]) -> Closeness {
        let units: Vec<Vec<f32>> = centres.iter().map(|c| unit(c)).collect();
        let n = units.len() as f32;
        let middle = crate::maths::mean(units.iter().map(|u| &u[..]));
        let share = n / (n + 50.0); // a handful of events says little about the average
        let own = units.iter().map(|u| unit(&u.iter().zip(&middle).map(|(x, m)| x - m * share).collect::<Vec<_>>())).collect();
        Closeness { own, words: Words::new(texts, true) }
    }

    pub fn between(&self, i: usize, j: usize) -> f64 {
        0.5 * dot(&self.own[i], &self.own[j]) as f64 + 0.5 * self.words.shared(i, j) as f64
    }
}

/// Links related events into stories. An event joins a story when both name the same country and it fits the story's main event
/// and, on average, all of its events. `order` lists events, most important first.
pub fn group_stories(close: &Closeness, places: &[Places], order: &[usize]) -> Vec<Vec<usize>> {
    let mut stories: Vec<Vec<usize>> = vec![];
    for &event in order {
        let (mut best, mut best_fit) = (None, 0.0);
        for (n, story) in stories.iter().enumerate() {
            if !places[event].meets(&places[story[0]]) {
                continue;
            }
            let lead = close.between(event, story[0]);
            if lead < STORY_LEAD {
                continue;
            }
            let rest = story.iter().map(|o| close.between(event, *o)).sum::<f64>() / story.len() as f64;
            if rest >= STORY_REST && lead + rest > best_fit {
                (best, best_fit) = (Some(n), lead + rest);
            }
        }
        match best {
            Some(n) => stories[n].push(event),
            None => stories.push(vec![event]),
        }
    }
    stories
}
