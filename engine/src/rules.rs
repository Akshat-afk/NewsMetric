//! The word patterns, weights and lists of the ranking. They come from rules.json and sources.json.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

pub static RULES: LazyLock<Rules> = LazyLock::new(|| Rules::read(include_str!("../rules.json")));

/// A pattern. `loose` lacks the look-around parts, so a fast engine can say "certainly not" for nearly every text.
/// Only when it finds something does the slow, exact pattern decide.
pub struct Rule {
    loose: Regex,
    exact: Option<fancy_regex::Regex>,
}

/// The pattern minus its look-ahead and look-behind groups. It matches at least everything the full pattern matches.
fn without_lookaround(pattern: &str) -> String {
    let (mut out, mut rest) = (String::new(), pattern);
    while let Some(c) = rest.chars().next() {
        if ["(?=", "(?!", "(?<=", "(?<!"].iter().any(|start| rest.starts_with(start)) {
            let (mut depth, mut in_class, mut chars) = (0, false, rest.char_indices());
            while let Some((at, c)) = chars.next() {
                match c {
                    '\\' => { chars.next(); }
                    _ if in_class => in_class = c != ']',
                    '[' => in_class = true,
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                if depth == 0 && c == ')' {
                    rest = &rest[at + 1..];
                    break;
                }
            }
            continue;
        }
        let size = c.len_utf8() + if c == '\\' { rest[1..].chars().next().map_or(0, char::len_utf8) } else { 0 };
        out.push_str(&rest[..size]);
        rest = &rest[size..];
    }
    out
}

impl Rule {
    fn new(pattern: &str) -> Rule {
        let loose = without_lookaround(pattern);
        let exact = (loose != pattern).then(|| fancy_regex::Regex::new(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}")));
        Rule { loose: regex::RegexBuilder::new(&loose).size_limit(1 << 26).build().unwrap_or_else(|e| panic!("{loose}: {e}")), exact }
    }

    /// Where every match begins and ends.
    pub fn spans(&self, text: &str) -> Vec<(usize, usize)> {
        match &self.exact {
            _ if !self.loose.is_match(text) => vec![],
            Some(exact) => exact.find_iter(text).flatten().map(|m| (m.start(), m.end())).collect(),
            None => self.loose.find_iter(text).map(|m| (m.start(), m.end())).collect(),
        }
    }

    pub fn hits(&self, text: &str) -> bool {
        self.loose.is_match(text) && self.exact.as_ref().is_none_or(|e| e.is_match(text).unwrap_or(false))
    }

    /// The first match, as written.
    pub fn first<'t>(&self, text: &'t str) -> Option<&'t str> {
        if !self.loose.is_match(text) {
            return None;
        }
        match &self.exact {
            Some(exact) => exact.find(text).ok().flatten().map(|m| m.as_str()),
            None => self.loose.find(text).map(|m| m.as_str()),
        }
    }

    pub fn count(&self, text: &str) -> usize {
        match &self.exact {
            _ if !self.loose.is_match(text) => 0,
            Some(exact) => exact.find_iter(text).filter(|m| m.is_ok()).count(),
            None => self.loose.find_iter(text).count(),
        }
    }

    /// What the named group holds in every match; None for a match without that group.
    pub fn groups<'t>(&self, text: &'t str, names: &[&str]) -> Vec<Option<&'t str>> {
        if !self.loose.is_match(text) {
            return vec![];
        }
        match &self.exact {
            Some(exact) => exact.captures_iter(text).filter_map(|c| c.ok())
                .map(|c| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str())).collect(),
            None => self.loose.captures_iter(text).map(|c| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str())).collect(),
        }
    }

    pub fn replace(&self, text: &str, with: &str) -> String {
        match &self.exact {
            _ if !self.loose.is_match(text) => text.to_string(),
            Some(exact) => exact.replace_all(text, with).into_owned(),
            None => self.loose.replace_all(text, with).into_owned(),
        }
    }
}

/// A set of up to 256 countries.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Places([u128; 2]);

impl Places {
    pub fn add(&mut self, n: usize) {
        self.0[n / 128] |= 1 << (n % 128);
    }
    pub fn has(&self, n: usize) -> bool {
        self.0[n / 128] >> (n % 128) & 1 == 1
    }
    pub fn meets(&self, other: &Places) -> bool {
        self.0[0] & other.0[0] | self.0[1] & other.0[1] != 0
    }
    pub fn is_empty(&self) -> bool {
        self.0 == [0, 0]
    }
    pub fn join(&mut self, other: &Places) {
        self.0[0] |= other.0[0];
        self.0[1] |= other.0[1];
    }
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        (0..256).filter(|n| self.has(*n))
    }
}

pub struct Interest {
    pub key: String,
    pub label: String,
    pub words: Rule,
    pub link: Rule,
}

#[derive(Deserialize, Clone)]
pub struct Source {
    pub outlet: String,
    pub region: String,
    pub url: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default = "english")]
    pub lang: String,
    /// What the outlet's terms allow, see docs/TERMS.md
    #[serde(default = "unclear")]
    pub terms: String,
}

fn unclear() -> String {
    "unclear".into()
}

pub fn english() -> String {
    "en".into()
}

type Named = Vec<(String, String)>;

#[derive(Deserialize)]
struct File {
    patterns: HashMap<String, String>,
    toll: Vec<String>,
    countries: Named,
    sectors: Named,
    stakes: HashMap<String, (String, String)>,
    paths: Named,
    interests: serde_json::Map<String, serde_json::Value>,
    topics: Vec<(String, String, Vec<String>)>,
    sections: Vec<String>,
    section_trust: HashMap<String, f64>,
    units: HashMap<String, i64>,
    vague: HashMap<String, i64>,
    weights: HashMap<String, f64>,
    names: Vec<(String, String)>,
    topic_factor: HashMap<String, f64>,
    field_topics: Vec<String>,
    field_weights: HashMap<String, f64>,
    field_names: Vec<(String, String)>,
    stop_words: Vec<String>,
    languages: BTreeMap<String, String>,
    arabic_names: Named,
    foreign_places: Named,
    specific_kinds: Named,
    common_kinds: Named,
    not_a_name: Vec<String>,
}

pub struct Rules {
    patterns: HashMap<String, Rule>,
    pub toll: Vec<Rule>,
    pub countries: Vec<(String, Rule)>,
    any_country: regex::RegexSet,
    pub sectors: Vec<(String, Rule)>,
    pub stakes: HashMap<String, (Rule, Rule)>,
    pub paths: Vec<(String, Rule)>,
    pub interests: Vec<(String, Vec<Interest>)>,
    /// key, label, example lines
    pub topics: Vec<(String, String, Vec<String>)>,
    pub sections: Vec<String>,
    pub section_trust: HashMap<String, f64>,
    pub units: HashMap<String, i64>,
    pub vague: HashMap<String, i64>,
    pub weights: HashMap<String, f64>,
    pub names: Vec<(String, String)>,
    pub topic_factor: HashMap<String, f64>,
    pub field_topics: Vec<String>,
    pub field_weights: HashMap<String, f64>,
    pub field_names: Vec<(String, String)>,
    pub stop_words: ahash::AHashSet<String>,
    pub languages: BTreeMap<String, String>,
    /// pattern, name
    pub arabic_names: Vec<(Rule, String)>,
    /// number of the country, its name in Spanish, French and Arabic
    pub foreign_places: Vec<(usize, Rule)>,
    /// Kinds of events; the first `specific` of them name one event together with a place
    pub kinds: Vec<(String, Rule)>,
    pub specific: usize,
    pub not_a_name: ahash::AHashSet<String>,
    pub sources: Vec<Source>,
}

impl Rules {
    fn read(text: &str) -> Rules {
        let file: File = serde_json::from_str(text).expect("rules.json is not valid");
        let any_country = regex::RegexSetBuilder::new(file.countries.iter().map(|(_, r)| without_lookaround(r))).size_limit(1 << 27).build().unwrap();
        let number = |name: &str| file.countries.iter().position(|(n, _)| n == name).unwrap_or_else(|| panic!("no country {name}"));
        let foreign_places = file.foreign_places.iter().map(|(n, r)| (number(n), Rule::new(r))).collect();
        let named = |list: Named| -> Vec<(String, Rule)> { list.into_iter().map(|(n, r)| (n, Rule::new(&r))).collect() };
        Rules {
            patterns: file.patterns.into_iter().map(|(n, r)| (n, Rule::new(&r))).collect(),
            toll: file.toll.iter().map(|r| Rule::new(r)).collect(),
            countries: named(file.countries),
            any_country,
            sectors: named(file.sectors),
            stakes: file.stakes.into_iter().map(|(n, (a, b))| (n, (Rule::new(&a), Rule::new(&b)))).collect(),
            paths: named(file.paths),
            interests: file.interests.into_iter().map(|(topic, group)| {
                let group: Vec<(String, String, String, String)> = serde_json::from_value(group).expect("interests");
                (topic, group.into_iter().map(|(key, label, w, l)| Interest { key, label, words: Rule::new(&w), link: Rule::new(&l) }).collect())
            }).collect(),
            topics: file.topics,
            sections: file.sections,
            section_trust: file.section_trust,
            units: file.units,
            vague: file.vague,
            weights: file.weights,
            names: file.names,
            topic_factor: file.topic_factor,
            field_topics: file.field_topics,
            field_weights: file.field_weights,
            field_names: file.field_names,
            stop_words: file.stop_words.into_iter().collect(),
            languages: file.languages,
            arabic_names: file.arabic_names.into_iter().map(|(r, n)| (Rule::new(&r), n)).collect(),
            foreign_places,
            specific: file.specific_kinds.len(),
            kinds: named(file.specific_kinds.into_iter().chain(file.common_kinds).collect()),
            not_a_name: file.not_a_name.into_iter().collect(),
            sources: serde_json::from_str(include_str!("../sources.json")).expect("sources.json is not valid"),
        }
    }

    pub fn get(&self, name: &str) -> &Rule {
        &self.patterns[name]
    }

    pub fn countries_in(&self, text: &str) -> Places {
        let mut found = Places::default();
        for n in self.any_country.matches(text).iter() {
            if self.countries[n].1.exact.as_ref().is_none_or(|e| e.is_match(text).unwrap_or(false)) {
                found.add(n);
            }
        }
        found
    }

    pub fn names(&self, places: &Places) -> Vec<&str> {
        places.iter().map(|n| self.countries[n].0.as_str()).collect()
    }

    /// Country names, back to their numbers. Unknown ones are left out.
    pub fn places<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Places {
        let mut found = Places::default();
        names.into_iter().filter_map(|name| self.countries.iter().position(|(n, _)| n == name)).for_each(|n| found.add(n));
        found
    }

    pub fn factor(&self, topic: &str) -> f64 {
        self.topic_factor.get(topic).copied().unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_without_look_arounds_matches_at_least_as_much() {
        assert_eq!(without_lookaround(r"(?<!civil )\bwar\b(?! of words)"), r"\bwar\b");
        assert_eq!(without_lookaround(r"a(?=[)]b)c\(é"), r"ac\(é");
        assert!(Rule::new(r"(?i)\bwar\b(?! of words)").hits("War") && !Rule::new(r"(?i)\bwar\b(?! of words)").hits("war of words"));
    }

    #[test]
    fn small_places_are_recognised() {
        for (headline, place) in [
            ("Greenlanders vote in early election", "Greenland"), ("Nuuk rejects offer", "Greenland"), ("Cypriot leaders meet", "Cyprus"),
            ("Puerto Ricans lose power", "Puerto Rico"), ("Polisario says talks failed", "Western Sahara"), ("Antarctic ice at record low", "Antarctica"),
            ("Falklands oil field approved", "Falkland Islands"), ("Danish minister resigns", "Denmark"), ("Maltese voters decide", "Malta"),
            ("St Lucia braces for storm", "Saint Lucia"), ("Dominica rebuilds", "Dominica"), ("Dominican Republic closes border", "Dominican Republic"),
            ("Mauritians vote", "Mauritius"), ("Grenadines hit by hurricane", "Saint Vincent and the Grenadines"),
        ] {
            assert_eq!(RULES.names(&RULES.countries_in(headline)), [place], "{headline}");
        }
    }
}
