//! What the person who runs NewsMetric chose, as environment variables. A phone has none, so there the usual values count.

use crate::rules::{RULES, Source};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Public {
    /// One person's own computer
    #[default]
    No,
    Yes,
    /// Only feeds whose terms clearly allow it
    Strict,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub languages: Vec<String>,
    /// How Wikipedia can reach the operator. Empty: Wikipedia is not read.
    pub contact: String,
    pub gdelt: bool,
    pub public: Public,
}

impl Settings {
    /// Translating takes 350 MB of models, which is too much for a phone.
    pub fn phone() -> Settings {
        Settings { languages: vec![], contact: String::new(), gdelt: false, public: Public::No }
    }

    pub fn from_env() -> Settings {
        Settings::read(|name| std::env::var(name).ok())
    }

    pub fn read(get: impl Fn(&str) -> Option<String>) -> Settings {
        let get = |name: &str| get(name).map(|v| v.trim().to_string());
        let on = |value: &str| ["1", "true", "yes", "on"].contains(&value.to_lowercase().as_str());
        let public = get("NEWSMETRIC_PUBLIC").unwrap_or_default();
        Settings {
            languages: match get("NEWSMETRIC_LANGUAGES") {
                None => RULES.languages.keys().cloned().collect(),
                Some(list) => list.split(',').map(|l| l.trim().to_string()).filter(|l| RULES.languages.contains_key(l)).collect(),
            },
            contact: get("NEWSMETRIC_CONTACT").unwrap_or_default(),
            gdelt: on(&get("NEWSMETRIC_GDELT").unwrap_or_default()),
            public: if public.eq_ignore_ascii_case("strict") { Public::Strict } else if on(&public) { Public::Yes } else { Public::No },
        }
    }

    /// Whether the outlet's terms, as listed in docs/TERMS.md, let this kind of site use the feed.
    pub fn permits(&self, source: &Source) -> bool {
        match (self.public, source.terms.as_str()) {
            (Public::No, _) | (_, "allowed") => true,
            (Public::Strict, _) => false,
            (Public::Yes, terms) => terms != "personal only" && terms != "forbidden",
        }
    }

    /// The feeds to read: permitted, and in English or a language that is switched on.
    pub fn sources(&self) -> Vec<Source> {
        RULES.sources.iter().filter(|s| self.permits(s) && (s.lang == "en" || self.languages.contains(&s.lang))).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(name: &str, value: &str) -> Settings {
        Settings::read(|n| (n == name).then(|| value.to_string()))
    }

    #[test]
    fn languages_can_be_chosen() {
        let all = Settings::read(|_| None);
        assert_eq!(all.sources().len(), RULES.sources.len());
        assert_eq!(with("NEWSMETRIC_LANGUAGES", "es, xx").languages, ["es"]);
        assert!(with("NEWSMETRIC_LANGUAGES", "").languages.is_empty());
        assert!(with("NEWSMETRIC_LANGUAGES", "").sources().iter().all(|s| s.lang == "en"));
    }

    #[test]
    fn a_public_site_reads_only_what_it_may() {
        let terms = |value: &str| { let mut t: Vec<String> = with("NEWSMETRIC_PUBLIC", value).sources().into_iter().map(|s| s.terms).collect(); t.sort(); t.dedup(); t };
        assert_eq!(terms("strict"), ["allowed"]);
        assert_eq!(terms("1"), ["allowed", "unclear"]);
        assert_eq!(terms("").len(), 4);
    }

    #[test]
    fn what_costs_traffic_or_names_someone_is_off_unless_switched_on() {
        let usual = Settings::read(|_| None);
        assert!(!usual.gdelt && usual.contact.is_empty());
        assert!(with("NEWSMETRIC_GDELT", "1").gdelt);
    }
}
