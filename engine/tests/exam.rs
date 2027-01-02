//! Our front page against the events that Wikipedia's editors listed.

mod common;

use std::cell::Cell;

use common::{DAY, File};
use newsmetric_engine::embed::Meaning;
use newsmetric_engine::exam::{EVERY, events_in, hold_exams, page_name, results};
use newsmetric_engine::pipeline::Pipeline;
use newsmetric_engine::settings::Settings;
use newsmetric_engine::text::start_of;
use serde_json::json;

const PAGE: &str = "{{Current events|year=2027|month=1|day=1}}
<!-- All news items below this line -->
'''Disasters and accidents'''
*[[2027 Peru floods]]
**At least 20 people are killed by [[flood]]s in [[Lima]], [[Peru|Peru]]. [https://example.org/a (''Reuters'')]
;'''Law and crime'''
*A [[Panama]]nian court sentences former president [[Ricardo Martinelli]] to ten years in prison. [https://example.org/b (AP)] [https://example.org/c (BBC)]
*A line without any source that is only a remark about something
";

#[test]
fn events_are_the_lines_with_a_source() {
    let found = events_in(PAGE);
    assert_eq!(found.iter().map(|e| e["category"].as_str().unwrap()).collect::<Vec<_>>(), ["Disasters and accidents", "Law and crime"]);
    assert_eq!(found[0]["text"], "At least 20 people are killed by floods in Lima, Peru.");
    assert_eq!(page_name("2027-01-02"), "2027_January_2");
}

#[test]
fn a_day_is_marked_and_then_settles() {
    let (file, start, asked) = (File::new(), start_of("2027-01-01").unwrap(), Cell::new(0));
    let (mut store, mut meaning) = (file.store(), Meaning::usual());
    let fetch = |_: &str| { asked.set(asked.get() + 1); Ok(Some(PAGE.to_string())) };
    let mut hold = |store: &mut _, at: f64| hold_exams(store, start + at, EVERY, &mut meaning, &fetch).unwrap();
    assert_eq!((hold(&mut store, 3600.0), asked.get()), (0, 0), "a day the app did not rank is never filled in");
    store.save_front_page("2027-01-01", &[json!({"id": "s", "title": "Floods kill 20 people in Lima, Peru", "score": 50})], start + 3600.0).unwrap();
    store.save_rival("2027-01-01", "Some page", &["Ten recipes for spring".into(), "Ex-president Martinelli of Panama sentenced to 10 years".into()]).unwrap();
    assert_eq!((hold(&mut store, 7200.0), hold(&mut store, 7300.0)), (1, 0), "not at every refresh");
    let day = store.exams().unwrap().remove(0);
    assert_eq!((&day["hits"], &day["total"], &day["final"], &day["events"][0]["rank"]), (&json!(1), &json!(2), &json!(false), &json!(1)));
    assert_eq!(day["rivals"]["Some page"], json!({"hits": 1, "of": 2}));
    assert_eq!(results(store.exams().unwrap())["settled"], 0);
    assert_eq!((hold(&mut store, 3.5 * DAY), hold(&mut store, 4.0 * DAY)), (1, 0));
    assert_eq!(results(store.exams().unwrap())["hits"], 1);
}

#[test]
fn a_failed_page_never_stops_a_refresh_and_nothing_is_read_without_a_contact() {
    let (file, start) = (File::new(), start_of("2027-01-01").unwrap());
    let mut store = file.store();
    store.save_front_page("2027-01-01", &[], start).unwrap();
    assert_eq!(hold_exams(&mut store, start + 100.0, EVERY, &mut Meaning::usual(), &|_| Err("down".into())).unwrap(), 0);
    let mut pipeline = Pipeline::new(Settings::phone());
    (pipeline.get, pipeline.clock) = (Box::new(|_: &str| panic!("Wikipedia was read")), Box::new(move || start + 100.0));
    assert_eq!((pipeline.exams(&mut store, 0.0).unwrap(), store.exams().unwrap().len()), (0, 0));
}
