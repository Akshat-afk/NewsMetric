//! What the rest of the world reported: grave headlines from GDELT, to check a claim before it is shown.
//!
//! GDELT lists the articles it finds on news sites worldwide, in files of about half a megabyte that appear eight times an hour, and
//! allows any use of them. Reading them all is about 120 MB a day, so this is off until NEWSMETRIC_GDELT=1. Only headlines about grave
//! events are kept, each wording once. See docs/PLAN.md, third plan, step 2.

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::time::Duration;

use flate2::read::MultiGzDecoder;
use serde_json::Value;

use crate::digest::short_hash;
use crate::embed::Failure;
use crate::feeds::{canonical_url, parse_date};
use crate::log;
use crate::rules::{Places, RULES};
use crate::store::Store;
use crate::text::{clean, first_chars, stamp, words};

const MINUTES: [i64; 8] = [1, 2, 16, 17, 31, 32, 46, 47]; // of every hour, when measured on two days
pub const AVERAGE_BYTES: usize = 620_000;
const MAX_BYTES: usize = 12_000_000;
const MAX_UNPACKED: u64 = 300_000_000;
const DAY: f64 = 86400.0;
pub const LOOK_BACK_DAYS: i64 = 14;
const SETTLE: f64 = 2.0 * 3600.0; // a file that is missing this long after its time will not come
const CATCH_UP: f64 = DAY; // how far back a normal refresh reads. Older gaps need `newsmetric backfill`

/// A page from the web: (status, content).
pub type Get = dyn Fn(&str) -> Result<(u16, Vec<u8>), Failure> + Send + Sync;

pub struct Headline {
    pub key: String,
    pub title: String,
    pub url: String,
    pub site: String,
    pub lang: String,
    pub published: f64,
    pub kinds: u32,
    pub places: Places,
    /// How many sites carried it
    pub sites: i64,
}

/// The kinds of event in a headline, one bit each. The first `RULES.specific` bits name one event together with a place. The others
/// are common, and need more in common to be the same event.
pub fn kinds_in(title: &str) -> u32 {
    RULES.kinds.iter().enumerate().filter(|(_, (_, pattern))| pattern.hits(title)).fold(0, |all, (n, _)| all | 1 << n)
}

pub fn specific(kinds: u32) -> u32 {
    kinds & ((1 << RULES.specific) - 1)
}

pub fn kind_names(kinds: u32) -> Vec<&'static str> {
    let mut names: Vec<&str> = RULES.kinds.iter().enumerate().filter(|(n, _)| kinds >> n & 1 == 1).map(|(_, (name, _))| name.as_str()).collect();
    names.sort();
    names
}

pub fn kinds_named(names: &[String]) -> u32 {
    RULES.kinds.iter().enumerate().filter(|(_, (name, _))| names.contains(name)).fold(0, |all, (n, _)| all | 1 << n)
}

pub fn places_in(text: &str, language: &str) -> Places {
    let mut found = RULES.countries_in(text);
    if language != "en" {
        RULES.foreign_places.iter().filter(|(_, pattern)| pattern.hits(text)).for_each(|(n, _)| found.add(*n));
    }
    found
}

/// (grave headlines, every site in the file). Lines that cannot be read are skipped.
pub fn read_file(content: &[u8]) -> Result<(Vec<Headline>, HashSet<String>), Failure> {
    let mut text = vec![];
    MultiGzDecoder::new(content).take(MAX_UNPACKED).read_to_end(&mut text)?;
    let (mut rows, mut place, mut sites): (Vec<(Headline, HashSet<String>)>, HashMap<String, usize>, HashSet<String>) = Default::default();
    for line in text.split(|b| *b == b'\n') {
        let Ok(item) = serde_json::from_str::<Value>(&String::from_utf8_lossy(line)) else { continue };
        let word = |name: &str| item[name].as_str().unwrap_or("");
        let Some(published) = word("date").get(..19).and_then(parse_date) else { continue };
        let site = word("domain").to_lowercase();
        let site = site.strip_prefix("www.").unwrap_or(&site).to_string();
        if site.is_empty() {
            continue;
        }
        sites.insert(site.clone());
        let lang = word("lang");
        let title = first_chars(&RULES.get("site_tail").replace(&clean(word("title")), ""), 200).to_string();
        let kinds = if ["en", "es", "fr", "ar"].contains(&lang) { kinds_in(&title) } else { 0 };
        if kinds == 0 {
            continue;
        }
        let Some(url) = canonical_url(word("url")) else { continue };
        let places = places_in(&format!("{title}. {}", first_chars(&clean(word("desc")), 200)), lang);
        if places.is_empty() {
            continue;
        }
        let key = short_hash(&words(&title).join(" ")); // one for each wording, whatever the capitals and punctuation
        match place.get(&key) {
            Some(n) => { rows[*n].1.insert(site); }
            None => {
                place.insert(key.clone(), rows.len());
                rows.push((Headline { key, title, url, site: site.clone(), lang: lang.into(), published, kinds, places, sites: 1 }, HashSet::from([site])));
            }
        }
    }
    Ok((rows.into_iter().map(|(h, sites)| Headline { sites: sites.len() as i64, ..h }).collect(), sites))
}

/// When every file due between two times appears, oldest first. A file's name is that time.
pub fn expected(begin: f64, end: f64) -> Vec<f64> {
    let first = (begin / 3600.0).floor() as i64;
    (first..=(end / 3600.0).floor() as i64).flat_map(|hour| MINUTES.map(|m| (hour * 3600 + m * 60) as f64)).filter(|at| (begin..=end).contains(at)).collect()
}

#[derive(Default, Debug, PartialEq)]
pub struct Reading {
    pub read: usize,
    pub missing: usize,
    pub bytes: usize,
    pub kept: usize,
}

/// Reads the files that were not read before. Stops after three failures in a row, and continues next time.
pub fn read_outside(store: &mut Store, now: f64, files: &[f64], pause: Duration, get: &Get) -> Result<Reading, Failure> {
    let (done, mut result, mut failures) = (store.outside_files()?, Reading::default(), 0);
    for at in files {
        let name = stamp(*at);
        if done.contains(&name) {
            continue;
        }
        let answer = get(&format!("https://data.gdeltproject.org/gdeltv3/gal/{name}.gal.json.gz")).and_then(|(status, content)| match status {
            404 => Ok(None),
            200..=299 if content.len() > MAX_BYTES => Err("file is larger than the size limit".into()),
            200..=299 => Ok(Some((read_file(&content)?, content.len()))),
            _ => Err(format!("status {status}").into()),
        });
        match answer {
            Ok(None) => if now - at > SETTLE {
                store.save_outside(&name, &[], &HashSet::new(), 0, now)?;
                result.missing += 1;
            },
            Ok(Some(((rows, sites), size))) => {
                failures = 0;
                store.save_outside(&name, &rows, &sites, size, now)?;
                result = Reading { read: result.read + 1, bytes: result.bytes + size, kept: result.kept + rows.len(), ..result };
                std::thread::sleep(pause);
            }
            Err(error) => { // the claim check then says "cannot tell"
                failures += 1;
                log(format!("GDELT file {name} failed: {error}"));
                if failures >= 3 {
                    break;
                }
            }
        }
    }
    Ok(result)
}

/// Called at each refresh.
pub fn keep_up(store: &mut Store, now: f64, get: &Get) -> Result<(), Failure> {
    let result = read_outside(store, now, &expected(now - CATCH_UP, now), Duration::ZERO, get)?;
    if result.read > 0 {
        log(format!("GDELT: read {} files, {:.1} MB, kept {} headlines", result.read, result.bytes as f64 / 1e6, result.kept));
    }
    Ok(())
}

/// Share of the files of the last 14 days that were read.
pub fn completeness(store: &Store, now: f64) -> Result<f64, Failure> {
    let (files, done) = (expected(now - LOOK_BACK_DAYS as f64 * DAY, now - SETTLE), store.outside_files()?);
    Ok(files.iter().filter(|at| done.contains(&stamp(**at))).count() as f64 / files.len().max(1) as f64)
}
