//! Which stories turned out to matter, and did the ranking see it coming?
//!
//! Every day the app saves the first score of each story. A week later it looks back: a story lasted if at least two outlets still
//! published on it 3 to 7 days after that day. The definition was fixed on 1 January 2027, before there was anything to judge.
//!
//! Two uses. The track record is shown to readers whether it flatters the ranking or not. And the judged stories teach the ranking,
//! in the same shape as the newsroom examples: the day takes the place of the hidden region.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use crate::embed::Failure;
use crate::learn::{Example, Side};
use crate::maths::sum;
use crate::score::Levels;
use crate::store::Store;
use crate::text::{day_of, round, start_of};

pub const DAY: f64 = 86400.0;
const FIRST_DAY: i64 = 3;
const LAST_DAY: i64 = 7;
const LASTING_OUTLETS: i64 = 2;
const DAYS_RUNNING: usize = 4; // of the 5 days looked back on. A computer that was off sees every story end.
const TOP: usize = 10;

pub struct Scored {
    pub day: String,
    pub title: String,
    pub score: f64,
    pub outlets: i64,
    /// Outlets that came back to it
    pub later: i64,
}

pub struct Judged {
    pub day: String,
    pub story: String,
    pub topic: String,
    pub parts: Levels,
    pub vector: Vec<f32>,
    pub later: i64,
}

/// The days on which a story saved on `day` has to come back.
pub fn window(day: &str) -> Option<(f64, f64)> {
    let start = start_of(day)?;
    Some((start + FIRST_DAY as f64 * DAY, start + (LAST_DAY + 1) as f64 * DAY))
}

/// Settles every day that is old enough. Returns how many days were judged.
pub fn judge_days(store: &mut Store, now: f64) -> Result<usize, Failure> {
    let running: HashSet<String> = store.days_saved()?.into_iter().collect();
    let mut judged = 0;
    for day in store.unjudged_days()? {
        let Some((begin, end)) = window(&day) else { continue };
        if now < end {
            continue;
        }
        let seen = (0..=LAST_DAY - FIRST_DAY).filter(|n| running.contains(&day_of(begin + *n as f64 * DAY))).count();
        let fair = seen >= DAYS_RUNNING;
        store.judge_day(&day, fair.then_some((begin, end)))?;
        judged += usize::from(fair);
    }
    Ok(judged)
}

/// How many of each day's top ten lasted, next to the ten with the most outlets and to all stories.
pub fn track_record(rows: &[Scored]) -> Value {
    let mut by_day: BTreeMap<&str, Vec<&Scored>> = BTreeMap::new();
    rows.iter().for_each(|r| by_day.entry(&r.day).or_default().push(r));
    let lasted = |s: &&&Scored| s.later >= LASTING_OUTLETS;
    let (mut days, mut counts) = (vec![], [vec![], vec![], vec![]]);
    for (day, stories) in by_day.iter().rev().filter(|(_, s)| s.len() >= 2 * TOP) {
        let (mut ours, mut rival) = (stories.clone(), stories.clone());
        ours.sort_by(|a, b| b.score.total_cmp(&a.score));
        rival.sort_by(|a, b| b.outlets.cmp(&a.outlets).then_with(|| a.title.cmp(&b.title)));
        let (top, rest) = ours.split_at(TOP);
        let missed = rest.iter().filter(lasted).fold(None, |best: Option<&&Scored>, s| if best.is_none_or(|b| s.later > b.later) { Some(s) } else { best });
        let (top_lasted, rival_lasted) = (top.iter().filter(lasted).count(), rival[..TOP].iter().filter(lasted).count());
        let all = round((TOP * stories.iter().filter(lasted).count()) as f64 / stories.len() as f64, 1);
        for (list, n) in counts.iter_mut().zip([top_lasted as f64, rival_lasted as f64, all]) {
            list.push(n);
        }
        days.push(json!({"day": day, "top": top_lasted, "most_outlets": rival_lasted, "all": all, "stories": stories.len(),
                         "top_stories": top.iter().map(|s| json!({"title": s.title, "lasted": lasted(&s)})).collect::<Vec<_>>(),
                         "missed": missed.map(|s| &s.title)}));
    }
    let mean = |list: &[f64]| (!list.is_empty()).then(|| round(sum(list.iter().copied()) / list.len() as f64, 1));
    json!({"judged": days.len(), "days": days, "top": mean(&counts[0]), "most_outlets": mean(&counts[1]), "all": mean(&counts[2])})
}

/// Judged stories as learning examples. Each story teaches once, on the first day it was seen.
pub fn examples(mut rows: Vec<Judged>) -> Vec<Example> {
    rows.sort_by(|a, b| a.day.cmp(&b.day));
    let mut seen = HashSet::new();
    rows.into_iter().filter(|r| seen.insert(r.story.clone())).map(|r| Example {
        newest: start_of(&r.day).unwrap_or(0.0), event: r.story, region: r.day, topic: r.topic, picked_up: r.later >= LASTING_OUTLETS,
        side: Side { parts: r.parts, vector: r.vector },
    }).collect()
}
