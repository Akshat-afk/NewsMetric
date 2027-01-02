//! Ranks a CSV of articles with the same scoring as the live site.
//!
//! Needs a Heading column. Article, NewsType, Date and Outlet are used when present.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rayon::prelude::*;

use crate::article::{Article, Read, Report};
use crate::digest::Model;
use crate::embed::{Failure, Meaning};
use crate::events::group_events;
use crate::feeds::parse_date;
use crate::maths::mean;
use crate::rules::{Places, RULES};
use crate::score::{Coverage, score_event};
use crate::text::{clean, days, first_chars};
use crate::topics::Topics;

pub struct Table {
    pub columns: Vec<String>,
    /// Most important event first
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == name)
    }

    pub fn save(&self, path: &Path) -> Result<(), Failure> {
        let mut out = csv::Writer::from_path(path)?;
        out.write_record(&self.columns)?;
        self.rows.iter().try_for_each(|r| out.write_record(r))?;
        Ok(out.flush()?)
    }
}

fn topic_of(value: &str) -> String {
    let name = clean(value).to_lowercase();
    let name = match name.as_str() {
        "sports" => "sport",
        "tech" => "technology",
        "entertainment" | "lifestyle" | "enter" | "life" => "culture",
        "economy" => "business",
        "poli" => "politics",
        other => other,
    };
    if RULES.topics.iter().any(|(key, ..)| key == name) { name.into() } else { String::new() }
}

/// "1/15/2027 13:30" as well as the dates feeds use. The month comes first unless it cannot be one.
fn date_of(text: &str) -> Option<f64> {
    let text = text.trim();
    let (day, rest) = text.split_once([' ', 'T']).unwrap_or((text, ""));
    let parts: Vec<i64> = day.split('/').filter_map(|p| p.parse().ok()).collect();
    let [a, b, year] = parts[..] else { return parse_date(text) };
    let (month, day) = if a > 12 { (b, a) } else { (a, b) };
    let year = if year < 100 { year + 2000 } else { year };
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| parse_date(&format!("1970-01-01 {rest}")).unwrap_or(0.0) + days(year, month, day) as f64 * 86400.0)
}

pub fn read_table(content: &[u8]) -> Result<Table, Failure> {
    let text = match std::str::from_utf8(content) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(content).0.into_owned(),
    };
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes());
    let columns: Vec<String> = reader.headers()?.iter().map(String::from).collect();
    let rows = reader.records().map(|r| { let mut r: Vec<String> = r?.iter().map(String::from).collect(); r.resize(columns.len(), String::new()); Ok(r) }).collect::<Result<_, csv::Error>>()?;
    Ok(Table { columns, rows })
}

/// The same rows with Event, Topic, Score, Why and ArticlesInEvent, without empty and repeated ones.
pub fn rank_table(mut table: Table, meaning: &mut Meaning) -> Result<Table, Failure> {
    if table.column("Heading").is_none() {
        return Err("The CSV needs a Heading column.".into());
    }
    for name in ["Article", "NewsType", "Date", "Outlet"] {
        if table.column(name).is_none() {
            table.columns.push(name.into());
            table.rows.iter_mut().for_each(|r| r.push(String::new()));
        }
    }
    let [heading, article, kind, date, outlet] = ["Heading", "Article", "NewsType", "Date", "Outlet"].map(|n| table.column(n).unwrap_or(0));
    for column in [heading, article] {
        table.rows.iter_mut().for_each(|r| r[column] = clean(&r[column]));
    }
    table.rows.retain(|r| !r[heading].is_empty());
    let all_have_text = table.rows.iter().all(|r| !r[article].is_empty());
    let mut seen = HashSet::new();
    table.rows.retain(|r| seen.insert((if all_have_text { String::new() } else { r[heading].clone() }, r[article].clone())));

    let articles: Vec<Article> = table.rows.iter().map(|r| Article {
        title: r[heading].clone(), summary: first_chars(&r[article], 600).to_string(), outlet: clean(&r[outlet]), topic: topic_of(&r[kind]),
        published: date_of(&r[date]).unwrap_or(0.0), lang: "en".into(), ..Article::default()
    }).collect();
    let has_outlets = articles.iter().any(|a| !a.outlet.is_empty());
    let texts: Vec<String> = articles.iter().map(Article::text).collect();
    let (vectors, topics) = (meaning.embed(&texts)?, Topics::new(meaning.embed(&Topics::lines())?));
    let rows: Vec<&[f32]> = vectors.iter().map(|v| &v[..]).collect();
    let read: Vec<Read> = articles.par_iter().map(Read::new).collect();
    let all: Vec<Report> = articles.iter().zip(&read).map(|(article, read)| Report { article, read }).collect();
    let places: Vec<Places> = read.iter().map(|r| r.places).collect();
    let (times, weights) = (articles.iter().map(|a| a.published).collect::<Vec<_>>(), Model::default().weights);
    let events = group_events(&texts, &rows, &times, &places);
    let labels: HashMap<&str, &str> = RULES.topics.iter().map(|(key, label, _)| (key.as_str(), label.as_str())).collect();
    let mut ranked: Vec<(f64, usize, usize, [String; 5])> = events.par_iter().enumerate().flat_map_iter(|(number, members)| {
        let group: Vec<Report> = members.iter().map(|m| all[*m]).collect();
        let topic = topics.classify(&mean(members.iter().map(|m| rows[*m])), &group, None);
        let score = score_event(&group, topic, has_outlets.then(|| Coverage::of(&group)), None, &weights["world"]);
        let why = ["severity", "scope", "cascading"].iter().filter_map(|k| score.parts.iter().find(|p| p.key == *k)).map(|p| p.reason.as_str()).collect::<Vec<_>>().join("; ");
        let new = [number.to_string(), labels[topic].to_string(), format!("{:?}", score.total), why, members.len().to_string()];
        members.iter().map(|m| (score.total, number, *m, new.clone())).collect::<Vec<_>>()
    }).collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    table.columns.extend(["Event", "Topic", "Score", "Why", "ArticlesInEvent"].map(String::from));
    table.rows = ranked.into_iter().map(|(_, _, row, new)| table.rows[row].iter().cloned().chain(new).collect()).collect();
    Ok(table)
}
