//! One report by one outlet, and what the scorer reads in it. Each text is read once, however often its event is looked at.

use ahash::AHashSet;
use serde::{Deserialize, Serialize};

use crate::rules::{Places, RULES, english};
use crate::text::{first_chars, sentences, words, year};
use crate::toll::{Toll, death_toll};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Article {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    pub title: String,
    pub summary: String,
    pub outlet: String,
    pub region: String,
    #[serde(default)]
    pub topic: String,
    pub published: f64,
    #[serde(default = "english")]
    pub lang: String,
}

impl Article {
    /// What the language model reads.
    pub fn text(&self) -> String {
        format!("{}. {}", self.title, first_chars(&self.summary, 200))
    }
}

/// Independent reports of one event shared up to 9 words in a row, mostly names and quotes.
pub const SAME_RUN: usize = 10;

pub struct Read {
    pub places: Places,       // in the text the language model reads
    pub places_now: Places,   // in the text without its background sentences
    pub looks_back: bool,
    pub title_toll: Toll,
    pub toll: Toll,           // from the headline, else from the summary
    pub court: bool,
    pub death_word: bool,
    pub conflict: (bool, bool),  // (in the headline, in the text)
    pub emergency: (bool, bool),
    pub disruptive: bool,
    pub one_person: bool,
    pub high_office: bool,
    pub decision: bool,
    pub national: bool,
    pub global: bool,
    pub rare: bool,
    pub routine: bool,
    pub long: bool,
    pub medium: bool,
    pub sectors: u32,
    pub title_words: Vec<String>,
    pub runs: AHashSet<u64>,
}

/// Every run of `size` words, as a number.
pub fn runs(words: &[String], size: usize) -> AHashSet<u64> {
    static KEY: std::sync::LazyLock<ahash::RandomState> = std::sync::LazyLock::new(|| ahash::RandomState::with_seeds(1, 2, 3, 4));
    words.windows(size.max(1)).map(|w| KEY.hash_one(w)).collect()
}

/// Whether the headline is about the past. "In 2026" is, in 2027. "In 2027" is not.
fn looks_back(article: &Article) -> bool {
    static IN_YEAR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\bin (20\d\d)\b").unwrap());
    let now = year(article.published);
    let title = IN_YEAR.replace_all(&article.title, |c: &regex::Captures| {
        if c[1].parse::<i64>().unwrap_or(0) < now { c[0].to_string() } else { String::new() }
    });
    RULES.get("past").hits(&title)
}

/// The headline, and the sentences of the summary that are not background.
fn about_now(article: &Article) -> String {
    let now = year(article.published);
    let kept: Vec<&str> = sentences(&article.summary).into_iter().filter(|s| {
        !RULES.get("background").groups(s, &["year", "since"]).iter()
            .any(|y| y.and_then(|y| y.parse::<i64>().ok()).unwrap_or(0) < now - 1)
    }).collect();
    format!("{}. {}", article.title, kept.join(" "))
}

impl Read {
    pub fn new(article: &Article) -> Read {
        let (r, title) = (&*RULES, article.title.as_str());
        let text = about_now(article);
        let places = r.countries_in(&article.text());
        let title_toll = death_toll(title);
        let toll = if title_toll.0 > 0 { title_toll.clone() } else { death_toll(&article.summary) };
        let title_words = words(title);
        let mut all = runs(&title_words, SAME_RUN);
        all.extend(runs(&words(&article.summary), SAME_RUN));
        let both = |name: &str| (r.get(name).hits(title), r.get(name).hits(&text));
        Read {
            places,
            places_now: r.countries_in(&text),
            looks_back: looks_back(article),
            title_toll, toll,
            court: r.get("court").hits(title),
            death_word: r.get("death_word").hits(&text),
            conflict: both("conflict"),
            emergency: both("emergency"),
            disruptive: r.get("disruptive").hits(&text),
            one_person: r.get("one_person").hits(title),
            high_office: r.get("high_office").hits(title),
            decision: r.get("decision").hits(title),
            national: r.get("national").hits(&text),
            global: r.get("global").hits(&text),
            rare: r.get("rare").hits(&text),
            routine: r.get("routine").hits(title),
            long: r.get("long").hits(&text),
            medium: r.get("medium").hits(&text),
            sectors: r.sectors.iter().enumerate().filter(|(_, (_, p))| p.hits(&text)).fold(0, |all, (n, _)| all | 1 << n),
            title_words, runs: all,
        }
    }
}

/// An article with what was read in it.
#[derive(Clone, Copy)]
pub struct Report<'a> {
    pub article: &'a Article,
    pub read: &'a Read,
}

/// True when at least `share` of the reports, and at least one, pass.
pub fn common(reports: &[Report], share: f64, test: impl Fn(&Report) -> bool) -> bool {
    reports.iter().filter(|r| test(r)).count() as f64 >= (share * reports.len() as f64).max(1.0)
}

pub const THIRD: f64 = 0.34;
