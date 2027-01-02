//! What the scorer must do with single headlines and small events.

mod common;

use common::{NOW, article, with_reports};
use newsmetric_engine::article::Article;
use newsmetric_engine::digest::Model;
use newsmetric_engine::score::{Coverage, Score, contributions, score_event, score_field};
use newsmetric_engine::toll::{agreed_toll, death_toll};
use newsmetric_engine::topics::interests_in;

fn scored(articles: &[Article], topic: &str, pickup: Option<f64>) -> Score {
    with_reports(articles, |r| score_event(r, topic, Some(Coverage::of(r)), pickup, &Model::default().weights["world"]))
}
fn one(title: &str, topic: &str) -> Score {
    scored(&[article(title, "", "A", "Europe")], topic, None)
}
fn many(title: &str, summary: &str, n: usize) -> Vec<Article> {
    (0..n).map(|i| article(title, summary, &format!("O{i}"), "Europe")).collect()
}
fn reason(score: &Score, key: &str) -> String {
    score.parts.iter().find(|p| p.key == key).unwrap().reason.clone()
}
fn field(articles: &[Article], topic: &str) -> f64 {
    let model = Model::default();
    with_reports(articles, |r| {
        let (coverage, weights) = (Coverage::of(r), &model.weights["world"]);
        let found = score_field(r, topic, &score_event(r, topic, Some(coverage), None, weights), coverage, None, None, weights);
        let points: f64 = found["parts"].as_array().unwrap().iter().map(|p| p["points"].as_f64().unwrap()).sum();
        let score = found["score"].as_f64().unwrap();
        assert!((points - score).abs() < 0.5, "the points must add up");
        score
    })
}

#[test]
fn death_tolls_are_read() {
    for (text, expected) in [
        ("Tour bus crashes in Turkey, killing 23 and injuring 25", 23), ("At least 65 people have been killed by a massive avalanche", 65),
        ("Death toll rises to 1,204 after quake", 1204), ("Floods claim 12 lives in Kerala", 12),
        ("More than two dozen children have died due to infections", 24), ("Nine civilians were killed", 9), ("Militants behead 34 Catholics", 34),
        ("Fakhar Zaman slams 115 as KP win by 151 runs", 0), ("Houthis claimed four attacks against the kingdom", 0), ("25 injured after bus crash", 0),
        ("Actor dies aged 90", 0), ("The 2026 budget strikes a balance", 0), ("41 people were killed in the fire on this day one year ago", 0),
        ("Thousands of annual alcohol-related deaths", 0), ("tweet 8245902622336077088 about startups", 0), ("Drone kills 33-year-old activist", 0),
        ("El Niño arrives with strength and leaves more than 189,000", 0), ("Trial begins over attack in which 25 people were killed", 0),
        ("Man sentenced for attack that killed 12 people", 0), ("Trial opens over fire that killed 41", 0),
    ] {
        assert_eq!(death_toll(text).0, expected, "{text}");
    }
    assert_eq!(death_toll("Floods leave 4 people dead, dozens of homes are dead to the grid"), (4, "4 deaths reported".into()));
}

#[test]
fn the_toll_is_the_highest_figure_two_outlets_agree_on() {
    let says = |rows: &[(&str, &str)]| {
        let articles: Vec<Article> = rows.iter().enumerate().map(|(i, (outlet, title))| Article { published: NOW + i as f64, ..article(title, "", outlet, "Europe") }).collect();
        with_reports(&articles, |r| agreed_toll(r).0)
    };
    assert_eq!(says(&[("A", "42 killed in avalanche"), ("B", "More than 40 killed in avalanche"), ("C", "65 killed in avalanche"),
                      ("D", "At least 65 killed as avalanche hits village"), ("E", "900 killed in avalanche")]), 65);
    assert_eq!(says(&[("A", "90 killed in blast"), ("A", "9 killed in blast")]), 9, "an outlet that corrects itself is heard once");
    let mut crash = many("Bus crash kills 23", "", 5);
    crash.push(article("Crash kills 9000", "", "Z", "Europe"));
    assert_eq!(reason(&scored(&crash, "disaster", None), "severity"), "23 deaths reported");
}

#[test]
fn disaster_outranks_sport_even_with_violent_sport_words() {
    let sport = scored(&many("Australia attack England as Broad strikes", "Collapse and crisis at Lord's", 10), "sport", None);
    let quake = scored(&many("Earthquake in Turkey kills 200", "Rescuers search for survivors", 3), "disaster", None);
    assert!(quake.total > 2.0 * sport.total);
}

#[test]
fn only_separate_reports_raise_the_score() {
    let storm = |outlets: &[&str]| scored(&outlets.iter().enumerate().map(|(i, o)| article(&format!("Storm {i}"), "", o, "Europe")).collect::<Vec<_>>(), "disaster", None).total;
    assert_eq!(storm(&["A"]), storm(&["A"; 8]));
    assert!(storm(&["A", "B", "C", "D"]) > storm(&["A"]));
    let flood = "Flash floods hit Indonesia's Sulawesi island, leaving at least 4 people dead and 13 missing";
    let copied = scored(&many(flood, "", 3), "disaster", None);
    assert_eq!((copied.level("coverage"), reason(&copied, "coverage").as_str()), (0.0, "3 outlets, 1 separate report"));
}

#[test]
fn copies_are_found_and_shared_names_are_not_copies() {
    let reports = |rows: &[(&str, &str, &str)]| with_reports(&rows.iter().map(|(o, t, s)| article(t, s, o, "Europe")).collect::<Vec<_>>(), |r| Coverage::of(r).reports);
    let text = "An avalanche buried a remote village in the mountains on Thursday after days of heavy snow, officials said.";
    assert_eq!(reports(&[("A", "Village buried by snow", text), ("B", "Dozens feared dead in avalanche", text)]), 1);
    assert_eq!(reports(&[("A", "Moyes warns Everton fans: 'Be careful what you wish for'", "The manager came under pressure after a home defeat."),
        ("B", "Football's David Moyes warns Everton fans to be 'careful what you wish for'", "There were boos after the loss to Sunderland."),
        ("C", "Everton manager hits back at critics", "Moyes said supporters should remember where the club was.")]), 3);
    let (x, y) = ("one two three four five six seven eight nine ten", "ten nine eight seven six five four three two one");
    assert_eq!(reports(&[("A", "Alpha story today", x), ("B", "Beta story today", y), ("C", "Gamma story today", x), ("C", "Delta story today", y)]), 1);
}

#[test]
fn parts_stay_in_range_and_points_add_up() {
    let group: Vec<Article> = (0..18).map(|i| article("Russia invades Ukraine, war kills 90,000", "UN emergency meeting, sanctions, oil, refugees",
        &format!("O{i}"), ["Europe", "India", "Asia-Pacific"][i % 3])).collect();
    let score = scored(&group, "world", None);
    assert!(score.parts.iter().all(|p| (0.0..=3.0).contains(&p.level)) && score.total > 0.0 && score.total <= 100.0);
    assert!((contributions(&score.parts, "world", &Model::default().weights["world"]).iter().sum::<f64>() - score.total).abs() < 0.5);
    let bare = with_reports(&group, |r| score_event(r, "world", None, None, &Model::default().weights["world"]));
    assert!(bare.parts.iter().all(|p| p.key != "coverage"));
}

#[test]
fn old_events_and_background_do_not_count() {
    let summary = |title: &str, summary: &str| scored(&[article(title, summary, "A", "Europe")], "world", None);
    assert_eq!(summary("Survivors mark bar fire a year on", "The blaze killed 41 people.").level("severity"), 0.0);
    assert_eq!(summary("Former minister's comments labelled absurd", "The former minister questioned whether a plane hit the Pentagon during the September 11, 2001 attacks on the United States.").level("severity"), 0.0);
    assert!(summary("Man drowns at beach", "He had lived there for the past 20 years.").level("persistence") < 1.0);
    assert!(one("South Africa loses trade benefits as Trump ends trade deal in 2027", "world").level("severity") >= 1.6);
    assert!(one("How the president was ousted in 2019", "world").level("severity") < 1.6);
}

#[test]
fn a_court_ruling_is_news_but_its_deaths_are_old() {
    let ruling = scored(&["A", "B"].map(|o| article("Ex-president sentenced to 10 years in prison over attack on protesters", "", o, "Europe")), "politics", None);
    assert!(ruling.parts.iter().all(|p| !p.reason.to_lowercase().contains("already reported")));
}

#[test]
fn trade_war_and_cold_war_are_not_armed_conflict() {
    let armed = "Involves armed conflict or a serious threat of it";
    for title in ["Tariffs rise as trade war grows", "Probe uses Cold War-era law"] {
        assert_ne!(reason(&one(title, "politics"), "severity"), armed, "{title}");
    }
    assert_eq!(reason(&one("War spreads in Sudan", "world"), "severity"), armed);
}

#[test]
fn one_private_person_has_little_reach_but_a_leader_has() {
    for title in ["Indian national drowns at Australian beach, family seeks help for emergency visas", "British national arrested in Dubai over storm video",
                  "Chief minister orders inquiry into student's death at university after storm", "Woman rescued from flooded car"] {
        let found = one(title, "world");
        assert!(found.level("scope") <= 1.0 && found.level("severity") <= 0.8, "{title}");
    }
    for title in ["National power grid collapses in Nigeria", "Government declares national emergency over fuel shortages", "Student protests spread to 40 cities in Serbia",
                  "Bus driver shortage cripples London transport", "National guard killed dozens of protesters, rights group says", "Tourist ban takes effect as floods hit Venice"] {
        assert!(one(title, "world").parts.iter().all(|p| p.reason != "Concerns one person"), "{title}");
    }
    assert_eq!(one("Ex-president sentenced to 10 years in prison", "politics").level("severity"), 1.6);
    assert!(one("Man kills 12 people in market attack", "crime").level("severity") > 1.6);
}

#[test]
fn decisions_matter_without_deaths() {
    for title in ["Trump removes South Africa, Rwanda from Africa trade deal", "Russia withdraws from nuclear-free treaty", "Government collapses after budget vote",
                  "Prime minister ousted in late-night vote"] {
        assert!(one(title, "world").level("severity") >= 1.6, "{title}");
    }
    assert_eq!(one("Club president resigns after defeat", "sport").level("severity"), 0.0);
    assert_eq!(one("Bank opens new branch", "world").level("severity"), 0.0);
}

#[test]
fn newsroom_interest_cannot_lift_a_small_story() {
    let with = |title: &str| scored(&[article(title, "", "A", "Europe")], "world", Some(3.0)).level("pickup");
    assert!(with("Town opens new library") < 1.5);
    assert_eq!(with("Earthquake in Turkey kills 200"), 3.0);
}

#[test]
fn topics_have_their_own_scale() {
    let two = |title: &str| [article(title, "", "BBC", "Europe"), article(title, "", "ESPN", "North America")];
    let (cup, quiz) = (two("Spain win World Cup final on penalties"), two("Quiz: name every World Cup top scorer"));
    assert!(field(&cup, "sport") > 1.5 * field(&quiz, "sport"));
    let wide: Vec<Article> = ["Europe", "Asia", "Africa", "Oceania"].iter().enumerate()
        .map(|(i, r)| article("Spain win World Cup final on penalties", "", &format!("Outlet {i}"), r)).collect();
    assert!(field(&wide, "sport") > 50.0 && scored(&wide, "sport", None).total < 50.0);
    for list in ["Biggest sporting events of 2027: AFCON, Cricket World Cup and more", "Ranked: all 35 teams that can win the cup"] {
        assert!(field(&[article(list, "", "A", "Europe")], "sport") < 30.0, "{list}");
    }
    field(&[article("Hundreds flee floods as cup final is abandoned", "", "A", "Europe")], "crime");
}

#[test]
fn interests_are_found_within_their_topic_only() {
    let test = [article("India beat Australia by six wickets in second Test", "", "A", "Europe")];
    with_reports(&test, |r| {
        assert!(interests_in("sport", r).contains(&"cricket"));
        assert!(!interests_in("business", r).contains(&"cricket"));
    });
}
