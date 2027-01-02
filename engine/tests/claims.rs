//! What may be claimed about a story, and how the headlines from elsewhere are read.

mod common;

use std::io::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use common::File;
use flate2::{Compression, write::GzEncoder};
use newsmetric_engine::claims::{Evidence, FEW, Happening, Row, UNKNOWN, WIDELY, check, event_of, hand_check, names_in};
use newsmetric_engine::outside::{Reading, completeness, expected, kind_names, kinds_in, places_in, read_outside};
use newsmetric_engine::rules::RULES;
use newsmetric_engine::text::stamp;
use serde_json::{Value, json};

const NOW: f64 = 1_798_800_000.0;

fn event(title: &str, country: &str) -> Happening {
    event_of(&[(title, NOW - 10.0 * 3600.0)], RULES.places([country]))
}

fn found(event: &Happening, titles: &[&str], complete: bool, hours: f64, sites: i64) -> Value {
    let rows = titles.iter().enumerate().map(|(i, t)| Row {
        outlet: format!("site{i}"), site: format!("site{i}.test"), title: t.to_string(), url: format!("https://site{i}.test/a"), published: NOW - hours * 3600.0,
        kinds: kinds_in(t), places: places_in(t, "es"), sites, ours: false, lang: "en".into() }).collect();
    check(event, &Evidence { rows, own_days: if complete { 14 } else { 2 }, outside_share: 1.0, sites: 5000 })
}

#[test]
fn an_old_event_in_new_words_is_widely_reported() {
    let titles = ["Congo says Ebola outbreak death toll tops 7,000", "Ebola kills more than 7,000 people in eastern DR Congo", "WHO: Ebola deaths in DR Congo pass 7,000 as clinics close",
                  "República Democrática del Congo supera las 7.000 muertes por ébola", "DR Congo mourns as Ebola toll climbs", "Aid groups warn on DR Congo Ebola vaccine shortage"];
    let ebola = event("Ebola outbreak surpasses 14,000 cases and 7,000 deaths in DR Congo", "DR Congo");
    assert_eq!(found(&ebola, &titles, true, 100.0, 1)["answer"], WIDELY);
    assert_eq!(found(&ebola, &titles, false, 100.0, 1)["answer"], WIDELY, "part of the data is enough to prove this");
}

#[test]
fn a_follow_up_is_the_same_event_as_the_disaster() {
    let stampede = event("Nigeria: Ebonyi Stampede - PDP Governorship Candidate Suspends Campaign", "Nigeria");
    assert_eq!(found(&stampede, &["20 killed in Christmas crowd crush in Nigeria", "Stampede at Nigeria food handout kills 20 women"], true, 100.0, 1)["separate"], 2);
}

#[test]
fn few_needs_all_the_data() {
    let (coup, titles) = (event("Attempted coup in Benin: arrests in Bamako and Lomé", "Benin"), ["Benin prosecutor announces 16 new arrests over 2025 failed coup", "Flooding in Peru kills 12"]);
    let sure = found(&coup, &titles, true, 100.0, 1);
    assert_eq!((&sure["answer"], &sure["reports"][0]["outlet"], sure["reports"].as_array().unwrap().len()), (&json!(FEW), &json!("site0"), 1), "with its proof");
    assert_eq!(found(&coup, &titles, false, 100.0, 1)["answer"], UNKNOWN);
}

#[test]
fn copies_count_once_but_many_copies_are_not_overlooked() {
    let (cholera, same) = (event("Cholera outbreak kills at least 9 in northern Mozambique", "Mozambique"), ["Cholera outbreak kills 9, infects over 700 in northern Mozambique"]);
    let few = found(&cholera, &same, true, 100.0, 8);
    assert_eq!((&few["answer"], &few["separate"]), (&json!(FEW), &json!(1)));
    assert_eq!(found(&cholera, &same, true, 100.0, 40)["answer"], WIDELY);
}

#[test]
fn other_attacks_in_the_same_country_are_not_the_same_event() {
    let attack = event("Gunmen attack village in Nigeria, killing 40", "Nigeria");
    let separate = |title: &str, hours: f64| found(&attack, &[title], true, hours, 1)["separate"].clone();
    assert_eq!([separate("Attack on Nigeria church kills 4", 100.0), separate("Attack in Nigeria kills 42", 200.0), separate("Attack in Nigeria kills 42", 20.0)], [0, 0, 1]);
}

#[test]
fn capitals_in_a_headline_are_not_names() {
    assert!(names_in("Saudi Strikes on Red Sea Port City in Yemen").is_empty());
    assert_eq!(names_in("Crowd crush in Ebonyi leaves many dead").into_iter().collect::<Vec<_>>(), ["Ebonyi"]);
}

#[test]
fn readers_see_nothing_before_the_pass_mark() {
    let judged = |n: usize, days: usize, wrong: usize| hand_check(&(0..n).map(|i| json!({"day": format!("d{}", i % days), "correct": i >= wrong})).collect::<Vec<_>>()).passed;
    assert_eq!([judged(0, 1, 0), judged(29, 5, 0), judged(30, 4, 0), judged(30, 5, 4), judged(30, 5, 3)], [false, false, false, false, true]);
    assert!(!hand_check(&(0..40).map(|i| json!({"day": format!("d{i}"), "correct": null})).collect::<Vec<_>>()).passed);
}

fn packed(items: &[(&str, &str, &str)]) -> Vec<u8> {
    let at = stamp(NOW - 9000.0);
    let date = format!("{}-{}-{}T{}:{}:{}Z", &at[..4], &at[4..6], &at[6..8], &at[8..10], &at[10..12], &at[12..]);
    let mut out = GzEncoder::new(vec![], Compression::fast());
    for (site, title, lang) in items {
        writeln!(out, "{}", json!({"date": date, "url": format!("https://{site}/1"), "domain": site, "title": title, "lang": lang, "desc": ""})).unwrap();
    }
    out.write_all(b"not json").unwrap();
    out.finish().unwrap()
}

#[test]
fn gdelt_files_are_read_once_and_gaps_are_remembered() {
    let (file, asked) = (File::new(), AtomicUsize::new(0));
    let mut store = file.store();
    let body = packed(&[("a.test", "Flood in Peru kills 20", "en"), ("www.b.test", "Flood in Peru kills 20 | The B Times", "en"), ("c.test", "Ten recipes for spring", "en"), ("d.test", "Überschwemmung in Peru", "de")]);
    let asked: &'static AtomicUsize = Box::leak(Box::new(asked));
    let get = move |_: &str| Ok(if asked.fetch_add(1, SeqCst) == 1 { (404, vec![]) } else { (200, body.clone()) });
    let files = expected(NOW - 5.0 * 3600.0, NOW - 4.0 * 3600.0);
    assert_eq!(files.len(), 8);
    let first = read_outside(&mut store, NOW, &files, Duration::ZERO, &get).unwrap();
    assert_eq!((first.read, first.missing), (7, 1));
    assert_eq!(read_outside(&mut store, NOW, &files, Duration::ZERO, &get).unwrap(), Reading::default());
    assert_eq!(asked.load(SeqCst), 8);
    let rows = store.outside_headlines(0.0).unwrap();
    assert_eq!((rows.len(), kind_names(rows[0].kinds), RULES.names(&rows[0].places), rows[0].sites, store.outside_sites().unwrap()), (1, vec!["deaths", "flood"], vec!["Peru"], 14, 4));
    assert!(completeness(&store, NOW).unwrap() < 0.1);
}

#[test]
fn reading_gdelt_stops_when_it_fails() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    let file = File::new();
    let down = |_: &str| { ASKED.fetch_add(1, SeqCst); Err("down".into()) };
    assert_eq!(read_outside(&mut file.store(), NOW, &expected(NOW - 9e4, NOW), Duration::ZERO, &down).unwrap().read, 0);
    assert_eq!(ASKED.load(SeqCst), 3);
}

#[test]
fn a_claim_is_kept_as_it_was_first_made() {
    let file = File::new();
    let mut store = file.store();
    store.save_claims(&[json!({"id": "s1", "title": "first"})], NOW).unwrap();
    store.save_claims(&[json!({"id": "s1", "title": "better"})], NOW + 9e4).unwrap();
    assert!(store.judge_claim("s1", true).unwrap() && !store.judge_claim("s2", true).unwrap());
    let claims = store.claims().unwrap();
    assert_eq!((claims.len(), &claims[0]["title"], &claims[0]["correct"]), (1, &json!("first"), &json!(true)));
}
