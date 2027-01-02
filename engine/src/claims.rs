//! Is a grave story really under-reported? Three answers: widely reported, few reports found, or cannot tell.
//!
//! The first version looked at the last 72 hours of our own outlets and called a late follow-up "reported by 1 of 78 outlets", when 74
//! had reported the event five days earlier. Now a claim needs 14 days of our own headlines and of GDELT's, compares events instead of
//! articles, and carries its proof. When in doubt an older report counts as the same event, because hiding a true claim does less harm
//! than showing a false one.
//!
//! Nothing is shown to readers until enough claims have been checked by hand in a search engine the app does not use.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::article::{SAME_RUN, runs};
use crate::digest::MANY_DEATHS;
use crate::embed::Failure;
use crate::outside::{LOOK_BACK_DAYS, completeness, kinds_in, places_in, specific};
use crate::rules::{Places, RULES};
use crate::score::{Coverage, Print};
use crate::store::Store;
use crate::text::{day_of, words};
use crate::toll::death_toll;

const DAY: f64 = 86400.0;
const WIDE: usize = 6; // separate reports, anywhere
const WIDE_COPIES: i64 = 25; // sites that carried it, copies included. One agency text in 25 papers was not overlooked
const COMPLETE: f64 = 0.95; // share of GDELT's files that must have been read
const MOST_COMPARED: usize = 60; // different headlines looked at before the answer is plainly "widely"
const SHOWN: usize = 10;
// The pass mark from docs/PLAN.md.
pub const NEEDED: usize = 30;
pub const NEEDED_DAYS: usize = 5;
pub const NEEDED_RIGHT: f64 = 0.9;

pub const WIDELY: &str = "widely reported";
pub const FEW: &str = "few reports found";
pub const UNKNOWN: &str = "cannot tell";

/// A story that may be under-reported.
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub url: String,
    pub reason: String,
    pub event: Happening,
}

/// What a report has to have in common with a story: a kind of event, and a country or a name.
#[derive(Clone)]
pub struct Happening {
    kinds: u32,
    countries: Places,
    names: HashSet<String>,
    toll: i64,
    first: f64,
}

/// Words that look like the name of a place or person, such as Ebonyi. Countries are compared separately.
///
/// Where a headline Writes Most Words Like This, capitals say nothing, so it gives no names.
pub fn names_in(title: &str) -> HashSet<String> {
    static LONG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\W\d_]{4,}").unwrap());
    static COUNTRY_WORDS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
        RULES.countries.iter().flat_map(|(name, _)| name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())).collect()
    });
    let (long, capital) = LONG.find_iter(title).fold((0, 0), |(n, c), w| (n + 1, c + usize::from(w.as_str().starts_with(char::is_uppercase))));
    if capital * 2 > long {
        return HashSet::new();
    }
    RULES.get("name").spans(title).into_iter().map(|(a, b)| &title[a..b])
        .filter(|n| !RULES.not_a_name.contains(*n) && !COUNTRY_WORDS.contains(n) && kinds_in(n) == 0).map(String::from).collect()
}

/// `reports` holds (title, time).
pub fn event_of(reports: &[(&str, f64)], countries: Places) -> Happening {
    let counted: Vec<u32> = reports.iter().map(|(title, _)| kinds_in(title)).collect();
    let enough = (reports.len() as f64 / 3.0).max(1.0);
    let kinds = (0..RULES.kinds.len()).filter(|k| counted.iter().filter(|c| *c >> k & 1 == 1).count() as f64 >= enough).fold(0, |all, k| all | 1 << k);
    let deaths = RULES.kinds.iter().position(|(name, _)| name == "deaths").map_or(0, |n| 1 << n);
    let mut all = countries;
    reports.iter().for_each(|(title, _)| all.join(&places_in(title, "en")));
    Happening {
        kinds: [specific(kinds), kinds & !deaths, kinds].into_iter().find(|k| *k != 0).unwrap_or(0), countries: all,
        names: reports.iter().flat_map(|(title, _)| names_in(title)).collect(),
        toll: reports.iter().map(|(title, _)| death_toll(title).0).max().unwrap_or(0),
        first: reports.iter().map(|r| r.1).fold(f64::MAX, f64::min),
    }
}

pub fn same_event(event: &Happening, title: &str, kinds: u32, places: &Places, published: f64) -> bool {
    let shared = event.kinds & kinds;
    if shared == 0 {
        return false;
    }
    let named = event.names.iter().any(|n| title.contains(n.as_str()));
    if !named && !event.countries.meets(places) {
        return false;
    }
    if specific(shared) != 0 || named {
        return true;
    }
    // "Attack" and "Nigeria" fit many events. Two that clearly differ are kept apart: far apart in time, or in the number of dead.
    let (far, toll) = ((published - event.first).abs() > 3.0 * DAY, death_toll(title).0);
    !far && !(toll > 0 && event.toll > 0 && toll.max(event.toll) > 2 * toll.min(event.toll))
}

/// A headline that may be about the same event.
pub struct Row {
    pub outlet: String,
    pub site: String,
    pub title: String,
    pub url: String,
    pub published: f64,
    pub lang: String,
    pub kinds: u32,
    pub places: Places,
    /// How many sites carried it
    pub sites: i64,
    pub ours: bool,
}

/// Fourteen days of headlines, ours and GDELT's. Loaded once for all the claims of a refresh.
pub struct Evidence {
    pub rows: Vec<Row>,
    pub own_days: i64,
    pub outside_share: f64,
    pub sites: i64,
}

impl Evidence {
    pub fn load(store: &Store, now: f64) -> Result<Evidence, Failure> {
        let (since, ran) = (now - LOOK_BACK_DAYS as f64 * DAY, store.days_saved()?);
        let own_days = (1..=LOOK_BACK_DAYS).filter(|n| ran.contains(&day_of(now - *n as f64 * DAY))).count() as i64;
        let (mut rows, mut own_sites) = (vec![], HashSet::new());
        for (outlet, title, url, published) in store.headlines(since)? {
            let kinds = kinds_in(&title);
            if kinds != 0 {
                let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
                let site = host.strip_prefix("www.").unwrap_or(&host).to_string();
                rows.push(Row { outlet: outlet.clone(), site, places: places_in(&title, "en"), title, url, published, lang: "en".into(), kinds, sites: 1, ours: true });
            }
            own_sites.insert(outlet);
        }
        rows.extend(store.outside_headlines(since)?.into_iter().map(|h| Row {
            outlet: h.site.clone(), site: h.site, title: h.title, url: h.url, published: h.published, lang: h.lang, kinds: h.kinds, places: h.places, sites: h.sites, ours: false,
        }));
        Ok(Evidence { rows, own_days, outside_share: completeness(store, now)?, sites: own_sites.len() as i64 + store.outside_sites()? })
    }

    pub fn complete(&self) -> bool {
        self.own_days >= LOOK_BACK_DAYS - 1 && self.outside_share >= COMPLETE
    }

    fn why_not(&self) -> String {
        format!("Our own history covers {} of the last {LOOK_BACK_DAYS} days, and {:.0}% of GDELT's files for them were read.", self.own_days, 100.0 * self.outside_share)
    }
}

/// {"answer", "reports", "separate", "carried", "sites", "days"}. `reports` links one article for each separate wording.
pub fn check(event: &Happening, evidence: &Evidence) -> Value {
    let (mut found, mut by_site, mut wordings): (Vec<&Row>, HashSet<&str>, HashSet<String>) = Default::default();
    for r in evidence.rows.iter().filter(|r| same_event(event, &r.title, r.kinds, &r.places, r.published)) {
        // One article from each of our outlets, and each wording once from elsewhere
        let new = wordings.insert(words(&r.title).join(" "));
        if (r.ours || new) && by_site.insert(&r.site) {
            found.push(r);
        }
    }
    found.sort_by(|a, b| a.published.total_cmp(&b.published));
    let compared: Vec<_> = found.iter().take(MOST_COMPARED).map(|r| { let w = words(&r.title); let all = runs(&w, SAME_RUN); (&r.site, w, all) }).collect();
    let separate = Coverage::count(&compared.iter().map(|(site, w, all)| Print { outlet: site, title_words: w, runs: all }).collect::<Vec<_>>()).reports;
    let carried: i64 = found.iter().map(|r| r.sites).sum();
    let answer = if separate >= WIDE || carried >= WIDE_COPIES { WIDELY } else if evidence.complete() { FEW } else { UNKNOWN };
    json!({"answer": answer, "separate": separate, "carried": carried, "sites": evidence.sites, "days": LOOK_BACK_DAYS,
           "reports": found.iter().take(SHOWN).map(|r| json!({"outlet": r.outlet, "title": r.title, "url": r.url, "published": r.published})).collect::<Vec<_>>()})
}

/// Grave events of the last three days that GDELT lists and none of our outlets has.
pub fn unseen_by_us(evidence: &Evidence, now: f64) -> Vec<Candidate> {
    let mut rows: Vec<&Row> = evidence.rows.iter().filter(|r| !r.ours && r.lang == "en" && (6.0 * 3600.0..=3.0 * DAY).contains(&(now - r.published))).collect();
    rows.sort_by(|a, b| b.published.total_cmp(&a.published));
    let mut found: Vec<Candidate> = vec![];
    for r in rows {
        let (toll, reason) = death_toll(&r.title);
        let reason = if toll >= MANY_DEATHS { reason } else if let Some(m) = RULES.get("grave").first(&r.title) { format!("Headline reports: {}", m.to_lowercase()) } else { continue };
        if RULES.get("past").hits(&r.title) || RULES.get("court").hits(&r.title) {
            continue;
        }
        let event = event_of(&[(&r.title, r.published)], r.places);
        if evidence.rows.iter().any(|o| o.ours && same_event(&event, &o.title, o.kinds, &o.places, o.published))
            || found.iter().any(|f| same_event(&f.event, &r.title, r.kinds, &r.places, r.published)) {
            continue;
        }
        let plain: Vec<char> = r.url.chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
        let id = format!("out-{}", plain[plain.len().saturating_sub(20)..].iter().collect::<String>());
        found.push(Candidate { id, title: r.title.clone(), url: r.url.clone(), reason, event });
    }
    found
}

/// (claims that hold, how many got each answer, why nothing can be claimed yet).
pub fn find_claims(store: &Store, candidates: &[Candidate], now: f64) -> Result<(Vec<Value>, HashMap<String, usize>, String), Failure> {
    let evidence = Evidence::load(store, now)?;
    let (mut claims, mut answers) = (vec![], HashMap::new());
    let elsewhere = if evidence.complete() { unseen_by_us(&evidence, now) } else { vec![] };
    for (c, origin) in candidates.iter().map(|c| (c, "ours")).chain(elsewhere.iter().map(|c| (c, "elsewhere"))) {
        let result = check(&c.event, &evidence);
        let answer = result["answer"].as_str().unwrap_or("").to_string();
        if answer == FEW {
            let mut claim = json!({"id": c.id, "title": c.title, "url": c.url, "reason": c.reason, "origin": origin});
            claim.as_object_mut().unwrap().extend(result.as_object().cloned().unwrap_or_default());
            claims.push(claim);
        }
        *answers.entry(answer).or_default() += 1;
    }
    Ok((claims, answers, if evidence.complete() { String::new() } else { evidence.why_not() }))
}

#[derive(Debug, PartialEq)]
pub struct HandCheck {
    pub checked: usize,
    pub right: usize,
    pub days: usize,
    pub passed: bool,
}

/// Whether the claims checked by hand so far pass the mark that lets readers see the list.
pub fn hand_check(claims: &[Value]) -> HandCheck {
    let judged: Vec<&Value> = claims.iter().filter(|c| c["correct"].is_boolean()).collect();
    let right = judged.iter().filter(|c| c["correct"] == true).count();
    let days = judged.iter().filter_map(|c| c["day"].as_str()).collect::<HashSet<_>>().len();
    HandCheck { checked: judged.len(), right, days, passed: judged.len() >= NEEDED && days >= NEEDED_DAYS && right as f64 >= NEEDED_RIGHT * judged.len() as f64 }
}
