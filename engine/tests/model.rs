//! Tests with the language model. It is downloaded the first time.

mod common;

use std::sync::{LazyLock, Mutex};

use common::{NOW, article, with_reports};
use newsmetric_engine::article::{Article, Read};
use newsmetric_engine::digest::{Model, Status, build};
use newsmetric_engine::embed::Meaning;
use newsmetric_engine::events::{Closeness, group_events, group_stories};
use newsmetric_engine::maths::dot;
use newsmetric_engine::rules::{Places, RULES};
use newsmetric_engine::topics::Topics;

static MODEL: LazyLock<Mutex<Meaning>> = LazyLock::new(|| Mutex::new(Meaning::usual()));

fn embed(texts: &[String]) -> Vec<Vec<f32>> {
    MODEL.lock().unwrap_or_else(|e| e.into_inner()).embed(texts).unwrap()
}
fn strings(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|t| t.to_string()).collect()
}
fn rows(vectors: &[Vec<f32>]) -> Vec<&[f32]> {
    vectors.iter().map(|v| &v[..]).collect()
}
fn events(texts: &[&str], times: &[f64]) -> Vec<Vec<usize>> {
    let texts = strings(texts);
    let places: Vec<Places> = texts.iter().map(|t| RULES.countries_in(t)).collect();
    let mut found = group_events(&texts, &rows(&embed(&texts)), times, &places);
    found.iter_mut().for_each(|g| g.sort());
    found.sort();
    found
}
fn stories(texts: &[&str], places: &[&str], order: &[usize]) -> Vec<Vec<usize>> {
    let texts = strings(texts);
    let places: Vec<Places> = places.iter().map(|p| RULES.countries_in(p)).collect();
    group_stories(&Closeness::new(&embed(&texts), &texts), &places, order)
}

/// An app opens the model at every refresh and closes it again.
#[test]
fn the_model_can_be_opened_again_after_closing() {
    let text = strings(&["Floods hit the coast"]);
    let mut model = Meaning::usual();
    let first = model.embed(&text).unwrap();
    model.close();
    assert_eq!(first, model.embed(&text).unwrap());
}

#[test]
fn vectors_do_not_depend_on_the_batch() {
    let texts = strings(&["Short one", "A much longer headline about a storm that hit the coast of Japan on Friday evening", "", "Naïve café — 東京"]);
    let together = embed(&texts);
    for (text, v) in texts.iter().zip(&together) {
        assert!((dot(v, v) - 1.0).abs() < 1e-5);
        assert!(dot(v, &embed(std::slice::from_ref(text))[0]) > 0.99999, "{text}");
    }
    assert!(embed(&[]).is_empty());
}

#[test]
fn reports_of_one_event_are_grouped_and_others_stay_apart() {
    assert_eq!(events(&["Tour bus crash in eastern Turkey kills 23 people", "23 dead as tour bus plunges off road in north-east Turkey",
        "Trump raises tariffs on cars from Canada to 35%", "US raises tariff on Canadian autos to 35%, trade war grows"], &[0.0; 4]), [[0, 1], [2, 3]]);
    assert_eq!(events(&["Mumbai Indians beat Bangalore in the IPL", "England rescue Test against Sri Lanka with unbeaten stand", "Zimbabwe stun India by two runs in T20 thriller"], &[0.0; 3]).len(), 3);
    assert_eq!(events(&["Cholera outbreak kills at least 9, infects over 700 in northern Mozambique", "Ebola outbreak surpasses 14,000 cases and 7,000 deaths in DR Congo"], &[0.0; 2]).len(), 2);
    assert_eq!(events(&["Oil prices fall on supply fears"; 2], &[0.0, 500.0 * 3600.0]).len(), 2, "weeks apart");
    assert_eq!(events(&["Only one story here"], &[0.0]), [[0]]);
    assert!(events(&[], &[]).is_empty());
}

#[test]
fn related_events_fold_under_the_higher_ranked_one() {
    let cuba = ["World leaders condemn U.S. strike on Cuba", "US strike on Cuba kills 12, Cuban president says", "Cuba mourns after US strike on Havana", "Parliament in Spain passes housing law"];
    let places = ["Cuba", "Cuba", "Cuba", "Spain"];
    assert_eq!(stories(&cuba, &places, &[0, 1, 2, 3]), [vec![0, 1, 2], vec![3]]);
    assert_eq!(stories(&cuba, &places, &[1, 3, 0, 2]), [vec![1, 0, 2], vec![3]]);
    assert_eq!(stories(&cuba[..2], &["Cuba", "Peru"], &[0, 1]), [[0], [1]]);
    let india = ["India cricket team full schedule 2027", "2027: A new road ahead for India's car market", "India's space start-ups struggle to lift off in 2027",
                 "Real king of 2026: minister hails India's exports", "From missiles to engines: What India's defence sector achieved in 2026"];
    assert_eq!(stories(&india, &["India"; 5], &[0, 1, 2, 3, 4]).len(), 5, "the same country and year do not make a story");
}

#[test]
fn topics_follow_what_a_headline_says() {
    let topics = Topics::new(embed(&Topics::lines()));
    for (title, topic) in [("Groundbreaking law to create smoke-free generation in the UK comes into force", "politics"),
                           ("Panama's ex-president sentenced to 10 years in prison in bribery scandal", "politics"), ("World welcomes 2027 with fireworks and celebration", "culture")] {
        let one = [article(title, "", "A", "Europe")];
        assert_eq!(with_reports(&one, |r| topics.classify(&embed(&strings(&[title]))[0], r, None)), topic, "{title}");
    }
}

#[test]
fn a_day_becomes_a_digest_that_keeps_its_story_ids() {
    let topics = Topics::new(embed(&Topics::lines()));
    let day: Vec<Article> = [("BBC", "Europe", "Earthquake in Turkey kills 200"), ("CNN", "North America", "Turkey earthquake: at least 200 dead"), ("NHK", "Asia-Pacific", "Over 200 killed as earthquake hits Turkey"),
        ("ESPN", "North America", "Local club wins friendly match 2-1")].iter().enumerate()
        .map(|(i, (o, r, t))| Article { id: format!("id{i}"), published: NOW - 3600.0, ..article(t, "", o, r) }).collect();
    let vectors = embed(&day.iter().map(Article::text).collect::<Vec<_>>());
    let statuses = [Status { outlet: "BBC".into(), ok: true }];
    let first = build(&day, &rows(&vectors), &vec![None; 4], &statuses, NOW, &Model::default(), &topics);
    let top = &first.digest["stories"][0];
    assert_eq!((top["report_count"].as_i64(), top["topic"].as_str(), &top["countries"]), (Some(3), Some("disaster"), &serde_json::json!(["Turkey"])));
    assert!(top["score"].as_f64() > first.digest["stories"][1]["score"].as_f64());
    let kept: Vec<Option<String>> = (0..4).map(|_| Some("kept".to_string())).take(3).chain([None]).collect();
    let second = build(&day, &rows(&vectors), &kept, &statuses, NOW, &Model::default(), &topics);
    assert_eq!(second.digest["stories"][0]["id"], "kept");
    let none = build(&[], &[], &[], &[], NOW, &Model::default(), &topics);
    assert_eq!(none.digest["stories"].as_array().map(Vec::len), Some(0));
    assert!(Read::new(&day[0]).toll.0 == 200);
}
