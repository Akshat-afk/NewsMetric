//! An exam the app does not write itself: did our top 20 hold the events that Wikipedia's editors listed that day?
//!
//! Volunteers write Wikipedia's page of current events by hand. They are a second opinion, not the truth. The app saves the top 20 it
//! showed last on each day, and compares it with that day's page until two days later, when the page has settled. Days on which the app
//! did not rank are never filled in.
//!
//! Wikimedia asks every automated reader to say how its operator can be reached, and not to pose as a browser. So nothing is read until
//! NEWSMETRIC_CONTACT holds an email address or a web page that the operator chose to share with them. Wikipedia's text is under
//! CC BY-SA 4.0, and the page links to it.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::embed::{Failure, Meaning};
use crate::log;
use crate::maths::{argmax, dot};
use crate::store::Store;
use crate::text::{civil, clean, start_of};

const DAY: f64 = 86400.0;
pub const TOP: usize = 20;
const SAME: f64 = 0.65; // closeness of meaning that counts as the same event
const SETTLED_AFTER: f64 = 2.0 * DAY;
pub const EVERY: f64 = 3.0 * 3600.0;
const GIVE_UP: f64 = 7.0 * DAY;
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// "2027_January_2"
pub fn page_name(day: &str) -> String {
    let (year, month, day) = civil((start_of(day).unwrap_or(0.0) / DAY) as i64);
    format!("{year}_{}_{day}", MONTHS[month as usize - 1])
}

pub fn source_address(day: &str) -> String {
    format!("https://en.wikipedia.org/w/rest.php/v1/page/Portal%3ACurrent_events%2F{}", page_name(day))
}

/// The events on a page: the lines that cite a source. Lines without one are headings.
pub fn events_in(text: &str) -> Vec<Value> {
    static RULES: LazyLock<[Regex; 4]> = LazyLock::new(|| [
        r"(?s)<!--.*?-->|<ref.*?(?:/>|</ref>)|\{\{[^{}]*\}\}", r"^;?\s*'''(.+?)'''", r"\[\[(?:[^\]|]*\|)?([^\]]*)\]\]", r"\(?\[https?://[^\s\]]+(?:\s[^\]]*)?\]\)?",
    ].map(|r| Regex::new(r).unwrap()));
    let [hidden, title, link, source] = &*RULES;
    let (mut found, mut heading) = (vec![], String::new());
    for line in hidden.replace_all(text, "").lines().map(str::trim) {
        if let Some(name) = title.captures(line) {
            heading = clean(&link.replace_all(&name[1], "$1"));
        } else if line.starts_with('*') && source.is_match(line) {
            let words = clean(&link.replace_all(&source.replace_all(line.trim_start_matches(['*', ' ']), ""), "$1")).replace("''", "");
            if words.chars().count() > 30 {
                found.push(json!({"text": words, "category": heading}));
            }
        }
    }
    found
}

/// Our result for a day, and that of any front page someone copied in by hand.
fn mark(day: &str, events: Vec<Value>, store: &Store, meaning: &mut Meaning) -> Result<Value, Failure> {
    let texts: Vec<String> = events.iter().map(|e| e["text"].as_str().unwrap_or("").to_string()).collect();
    let vectors = meaning.embed(&texts)?;
    // For each event the position of the headline about it
    let mut find = |titles: &[String]| -> Result<Vec<Option<usize>>, Failure> {
        let found = meaning.embed(titles)?;
        let close = |v: &[f32]| found.iter().map(|t| dot(v, t) as f64).collect::<Vec<_>>();
        Ok(vectors.iter().map(|v| { let c = close(v); (!c.is_empty()).then(|| argmax(c.iter().copied())).filter(|i| c[*i] >= SAME) }).collect())
    };
    let page: Vec<String> = store.front_page(day)?.iter().map(|s| s["title"].as_str().unwrap_or("").to_string()).collect();
    let everything = store.titles_of_day(day)?;
    let (top, anywhere) = (find(&page)?, find(&everything)?);
    let rows: Vec<Value> = events.into_iter().zip(top.iter().zip(&anywhere)).map(|(mut e, (t, a))| {
        e["rank"] = json!(t.map(|t| t + 1));
        e["headline"] = json!(t.map(|t| &page[t]).or(a.map(|a| &everything[a])));
        e["in_app"] = json!(t.is_some() || a.is_some());
        e
    }).collect();
    let mut rivals = Map::new();
    for (name, mut titles) in store.rivals(day)? {
        titles.truncate(TOP);
        rivals.insert(name, json!({"hits": find(&titles)?.iter().flatten().count(), "of": titles.len()}));
    }
    Ok(json!({"total": rows.len(), "hits": top.iter().flatten().count(), "in_app": rows.iter().filter(|r| r["in_app"] == true).count(),
              "events": rows, "rivals": rivals, "page": format!("https://en.wikipedia.org/wiki/Portal:Current_events/{}", page_name(day))}))
}

/// Marks the days that are not settled yet. `fetch` gives the text of a day's page, or None when there is none. Returns how many were marked.
pub fn hold_exams(store: &mut Store, now: f64, every: f64, meaning: &mut Meaning, fetch: &dyn Fn(&str) -> Result<Option<String>, Failure>) -> Result<usize, Failure> {
    let past: HashMap<String, Value> = store.exams()?.into_iter().map(|e| (e["day"].as_str().unwrap_or("").to_string(), e)).collect();
    let mut marked = 0;
    for day in store.front_page_days()? {
        let end = start_of(&day).unwrap_or(0.0) + DAY;
        let settled = now >= end + SETTLED_AFTER;
        let known = past.get(&day).is_some_and(|k| k["final"] == true || (now - k["at"].as_f64().unwrap_or(0.0) < every && !settled));
        if known || now > end + GIVE_UP {
            continue;
        }
        let mut hold = || -> Result<bool, Failure> {
            let events = events_in(&fetch(&day)?.unwrap_or_default());
            if events.is_empty() {
                return Ok(false);
            }
            let result = mark(&day, events, store, meaning)?;
            store.save_exam(&day, &result, settled, now)?;
            Ok(true)
        };
        match hold() {
            Ok(held) => marked += usize::from(held),
            Err(error) => log(format!("The exam for {day} could not be held: {error}")), // tried again at the next refresh
        }
    }
    Ok(marked)
}

/// Totals over the settled days, and every day with its events, newest first.
pub fn results(exams: Vec<Value>) -> Value {
    let settled: Vec<&Value> = exams.iter().filter(|e| e["final"] == true).collect();
    let sum = |key: &str| settled.iter().filter_map(|e| e[key].as_i64()).sum::<i64>();
    json!({"settled": settled.len(), "events": sum("total"), "hits": sum("hits"), "in_app": sum("in_app"), "days": exams})
}
