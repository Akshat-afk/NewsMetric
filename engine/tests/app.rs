//! The whole app: feeds go in, and the pages get their answers over a real connection.

mod common;

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use common::{DAY, File, NOW};
use newsmetric_engine::api::Api;
use newsmetric_engine::article::Article;
use newsmetric_engine::digest::Status;
use newsmetric_engine::outside::expected;
use newsmetric_engine::pipeline::Pipeline;
use newsmetric_engine::settings::{Public, Settings};
use newsmetric_engine::store::{Store, StoryDay};
use newsmetric_engine::text::{day_of, stamp};
use newsmetric_engine::web::{Site, router};
use serde_json::{Value, json};

const VOTER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const EBOLA: &str = "Ebola outbreak passes 7,000 deaths in DR Congo";

fn make(n: usize, title: &str, outlet: &str, age: f64, topic: &str) -> Article {
    Article { id: format!("id{n:02}"), url: format!("https://example.com/{n}"), title: title.into(), outlet: outlet.into(), region: "Europe".into(), topic: topic.into(),
              published: NOW - age * 3600.0, lang: "en".into(), ..Article::default() }
}

fn news() -> Vec<Article> {
    vec![make(1, "Earthquake in Turkey kills 200 people", "BBC", 1.0, ""), make(2, "At least 200 people killed in Turkey earthquake", "DW", 1.0, ""),
         make(3, "Striker signs new deal with Leeds United football club", "ESPN", 1.0, "sport"), make(4, "Parliament in Spain passes housing law", "DW", 40.0, "")]
}

struct World {
    file: File,
    feeds: Arc<Mutex<(Vec<Article>, bool)>>,
    now: Arc<Mutex<f64>>,
    pipeline: Pipeline,
    address: String,
}

/// The app with made-up feeds and its own clock, and the website on a free port.
fn world() -> World {
    let (file, feeds, now) = (File::new(), Arc::new(Mutex::new((news(), true))), Arc::new(Mutex::new(NOW)));
    let mut pipeline = Pipeline::new(Settings::phone());
    let given = feeds.clone();
    pipeline.fetch = Box::new(move |_, _, _| { let f = given.lock().unwrap(); (f.0.clone(), vec![Status { outlet: "BBC".into(), ok: f.1 }]) });
    pipeline.get = Box::new(|_| Ok((404, vec![])));
    let clock = now.clone();
    pipeline.clock = Box::new(move || { let mut now = clock.lock().unwrap(); *now += 0.01; *now });
    let mut api = Api::open(&file.0).unwrap();
    let clock = now.clone();
    api.clock = Box::new(move || *clock.lock().unwrap());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || tokio::runtime::Runtime::new().unwrap().block_on(async move {
        let app = router(Site { api, trusted: vec!["127.0.0.1".into()] }).into_make_service_with_connect_info::<SocketAddr>();
        axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), app).await.unwrap();
    }));
    World { file, feeds, now, pipeline, address }
}

struct Reply {
    status: u16,
    headers: ureq::http::HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value { serde_json::from_slice(&self.body).unwrap() }
    fn header(&self, name: &str) -> &str { self.headers.get(name).map_or("", |v| v.to_str().unwrap()) }
}

impl World {
    fn refresh(&mut self) -> Vec<Value> {
        self.pipeline.refresh(&mut self.file.store()).unwrap();
        self.stories()
    }
    fn stories(&self) -> Vec<Value> { self.file.store().digest().unwrap().unwrap()["stories"].as_array().unwrap().clone() }
    fn set(&self, articles: Vec<Article>) { self.feeds.lock().unwrap().0 = articles; }
    fn add(&self, article: Article) { self.feeds.lock().unwrap().0.push(article); }
    fn ask(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Reply {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).allow_non_standard_methods(true).build().into();
        let request = headers.iter().fold(ureq::http::Request::builder().method(method).uri(format!("{}{path}", self.address)), |r, (k, v)| r.header(*k, *v));
        let mut answer = match body { Some(b) => agent.run(request.body(b).unwrap()), None => agent.run(request.body(()).unwrap()) }.unwrap();
        Reply { status: answer.status().as_u16(), headers: answer.headers().clone(), body: answer.body_mut().read_to_vec().unwrap() }
    }
    fn get(&self, path: &str) -> Reply { self.ask("GET", path, &[], None) }
    fn post(&self, path: &str, body: Value) -> u16 { self.ask("POST", path, &[], Some(body.to_string().as_bytes())).status }
    fn vote(&self, story: &str, voter: &str, direction: i64) -> u16 { self.post("/api/votes", json!({"story_id": story, "voter": voter, "direction": direction})) }
    fn sql(&self) -> rusqlite::Connection { rusqlite::Connection::open(&self.file.0).unwrap() }
}

fn id(story: &Value) -> String { story["id"].as_str().unwrap().into() }
fn title(story: &Value) -> &str { story["title"].as_str().unwrap() }

#[test]
fn the_digest_ranks_groups_and_drops_stale_news() {
    let mut w = world();
    assert_eq!((w.get("/").status, w.get("/api/digest").status, w.get("/healthz").json()["ok"].as_bool()), (200, 202, Some(false)), "collecting before the first refresh");
    w.refresh();
    let stories = w.get("/api/digest").json()["stories"].as_array().unwrap().clone();
    assert_eq!(stories.len(), 2, "two quake reports are one story, the 40-hour-old law is gone");
    assert!(title(&stories[0]).contains("Turkey") && stories[0]["outlet_count"] == 2 && stories[1]["topic"] == "sport");
    let details = w.get(&format!("/api/stories/{}", id(&stories[0]))).json();
    let points = |parts: &Value| parts.as_array().unwrap().iter().map(|p| p["points"].as_f64().unwrap()).sum::<f64>();
    assert!((points(&details["parts"]) - stories[0]["score"].as_f64().unwrap()).abs() < 0.5);
    assert!((points(&details["field"]["parts"]) - stories[0]["field"].as_f64().unwrap()).abs() < 0.5);
    assert_eq!(details["sources"].as_array().unwrap().len(), 2);
    assert_eq!((w.get("/api/stories/nope").status, w.get("/nope").status, w.get("/static/../Cargo.toml").status), (404, 404, 404));
}

#[test]
fn the_digest_is_sent_once_per_refresh_and_packed() {
    let mut w = world();
    w.refresh();
    let first = w.ask("GET", "/api/digest", &[("Accept-Encoding", "identity")], None);
    let tag = first.header("etag").to_string();
    let again = |w: &World, tag: &str| w.ask("GET", "/api/digest", &[("If-None-Match", tag)], None).status;
    assert_eq!((again(&w, &tag), again(&w, &format!("W/{tag}")), again(&w, "\"x\"")), (304, 304, 200));
    assert_eq!(w.get("/api/digest").json(), first.json(), "the packed one holds the same");
    w.refresh();
    assert_eq!(again(&w, &tag), 200);
}

#[test]
fn opens_are_counted_without_saying_who() {
    let mut w = world();
    w.add(make(5, "Goalkeeper breaks leg in cup final defeat", "ESPN", 1.0, "sport"));
    let stories = w.refresh();
    let sport: Vec<String> = stories.iter().filter(|s| s["topic"] == "sport").map(id).collect();
    let other = id(stories.iter().find(|s| s["topic"] != "sport").unwrap());
    let (a, b) = (&sport[0], &sport[1]);
    assert_eq!([json!([[a, b]]), json!([[a, b]]), json!([[a, other], [a, a], [a, "unknown"]])].map(|pairs| w.post("/api/opens", json!({"pairs": pairs}))), [204; 3]);
    let pairs = w.file.store().open_pairs().unwrap();
    assert_eq!(pairs.iter().map(|p| (p.topic.as_str(), p.count)).collect::<Vec<_>>(), [("sport", 2)], "only stories of the same topic can be compared");
    let columns: Vec<String> = w.sql().prepare("SELECT name FROM pragma_table_info('opens')").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
    assert_eq!(columns, ["day", "opened", "skipped", "count"]);
}

#[test]
fn floods_and_bad_requests_are_refused() {
    let mut w = world();
    let story = id(&w.refresh()[0]);
    assert_eq!([w.vote("nope", VOTER, 1), w.vote(&story, VOTER, 5), w.vote(&story, "<script>", 1), w.post("/api/opens", json!({"pairs": []}))], [404, 422, 422, 422]);
    assert_eq!(w.ask("POST", "/api/votes", &[], Some(b"not json")).status, 422);
    assert_eq!(w.ask("POST", "/api/opens", &[], Some(&[b'x'; 5000])).status, 413);
    assert_eq!((w.get("/api/votes").status, w.ask("POST", "/api/digest", &[], Some(b"{}")).status, w.ask("DELETE", "/", &[], None).status), (405, 405, 405));
    let codes: Vec<u16> = (0..200).map(|_| w.vote(&story, VOTER, 1)).collect();
    assert!(codes[..199].iter().all(|c| *c == 204) && codes[199] == 429, "200 votes an hour, the one for a missing story included");
    // Behind a proxy each reader has an address of their own. A reader cannot invent one: the last address is the proxy's word
    let from = |names: &str| w.ask("POST", "/api/votes", &[("X-Forwarded-For", names)], Some(json!({"story_id": story, "voter": VOTER, "direction": 1}).to_string().as_bytes())).status;
    assert_eq!((from("203.0.113.5"), from("127.0.0.1")), (204, 429));
    (0..199).for_each(|n| { from(&format!("10.0.0.{n}, 203.0.113.5")); });
    assert_eq!(from("10.9.9.9, 203.0.113.5"), 429);
}

#[test]
fn a_digest_from_an_older_version_is_not_served() {
    let w = world();
    w.file.store().save_digest(&json!({"generated_at": 1.0, "stories": [{"id": "old", "title": "Old", "parts": []}]}), &[], 1.0, 0.0).unwrap();
    assert_eq!(w.get("/api/digest").status, 202);
}

#[test]
fn a_story_keeps_its_id_when_new_reports_arrive() {
    let mut w = world();
    let before = id(&w.refresh()[0]);
    w.add(make(9, "Turkey earthquake kills 200, rescuers search rubble", "NPR", 3.0, ""));
    let after = &w.refresh()[0];
    assert_eq!((id(after), after["outlet_count"].as_i64()), (before.clone(), Some(3)));
    // Only the first score of a day is kept, not the better informed later one
    let first: (f64, i64) = w.sql().query_row("SELECT score, outlets FROM story_days WHERE story_id = ?", [&before], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(first.1, 2);
    *w.now.lock().unwrap() += 10.0 * DAY;
    w.set(vec![]);
    w.refresh();
    let count = |sql: &str| w.sql().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((count("SELECT count(*) FROM articles"), count(&format!("SELECT count(*) FROM archive WHERE story_id = '{before}'")),
                count("SELECT count(*) FROM pragma_table_info('archive') WHERE name = 'summary'")), (0, 3, 0));
}

#[test]
fn a_report_that_leaves_its_story_gets_an_id_of_its_own() {
    let mut w = world();
    let (first, second) = (make(1, "Earthquake in Turkey kills 200 people", "BBC", 2.0, ""), make(2, "At least 200 people killed in Turkey earthquake", "DW", 1.0, ""));
    w.set(vec![first.clone(), second.clone()]);
    assert_eq!(w.refresh().iter().map(id).collect::<Vec<_>>(), [first.id.clone()]);
    w.set(vec![Article { title: "Striker signs new deal with Leeds United football club".into(), ..first }, second]); // the outlet reused the page
    assert_eq!(w.refresh().iter().map(id).collect::<HashSet<_>>().len(), 2);
}

#[test]
fn the_headline_is_recent_and_keeps_up_with_the_toll() {
    let mut w = world();
    w.set(vec![make(1, "Earthquake in Turkey kills 200 people", "BBC", 40.0, ""), make(2, "At least 200 people killed in Turkey earthquake", "DW", 2.0, "")]);
    assert_eq!(w.refresh()[0]["sources"][0]["outlet"], "DW");
    let mut w = world();
    let flood = [make(20, "Floods in Peru kill 12 people", "BBC", 5.0, ""), make(21, "12 people killed as floods hit Peru", "DW", 5.0, "")];
    w.set(flood.to_vec());
    w.refresh();
    w.set([&flood[..], &[make(22, "Floods in Peru kill 30 people", "NPR", 1.0, ""), make(23, "30 people killed as floods hit Peru", "CNA", 1.0, "")]].concat());
    w.refresh();
    let stories = w.get("/api/digest").json()["stories"].clone();
    let tolls: Vec<&Value> = stories[0]["changes"].as_array().unwrap().iter().filter(|c| c["kind"] == "deaths").map(|c| &c["value"]).collect();
    assert_eq!((tolls, stories.as_array().unwrap().len()), (vec![&json!(12), &json!(30)], 1));
    assert!(title(&stories[0]).contains("30"));
}

#[test]
fn the_last_digest_survives_when_every_feed_fails() {
    let mut w = world();
    w.refresh();
    *w.feeds.lock().unwrap() = (vec![], false);
    assert!(w.pipeline.refresh(&mut w.file.store()).is_err());
    assert_eq!(w.get("/api/digest").json()["stories"].as_array().unwrap().len(), 2);
}

#[test]
fn votes_are_one_per_reader_and_can_be_undone() {
    let mut w = world();
    let story = id(&w.refresh()[0]);
    let counted = || { let v = &w.file.store().votes().unwrap()[0]; (v.2, v.3) };
    assert_eq!([w.vote(&story, VOTER, 1), w.vote(&story, VOTER, -1), w.vote(&story, &"b".repeat(32), -1)], [204; 3]);
    assert_eq!(counted(), (0, 2));
    assert_eq!(w.vote(&story, VOTER, 0), 204);
    assert_eq!(counted(), (0, 1));
}

#[test]
fn under_reported_news_is_shown_only_with_proof_and_after_enough_hand_checks() {
    let mut w = world();
    w.pipeline.settings.gdelt = true;
    w.add(make(8, EBOLA, "UN News", 40.0, ""));
    w.refresh();
    let digest = w.get("/api/digest").json();
    assert!(digest["under_reported"] == json!([]) && digest["under_reported_ready"] == false);
    assert!(digest["stories"].as_array().unwrap().iter().all(|s| s.get("blind_spot").is_none() && !title(s).contains("Ebola")));
    assert!(w.file.store().claims().unwrap().is_empty(), "no history of 14 days, so nothing may be claimed");

    // Two weeks in which the app ran and read everything
    let mut store: Store = w.file.store();
    for n in 1..=14 {
        store.save_story_day(&[StoryDay { id: "x", title: "X", topic: "world", score: 1.0, field: 1.0, outlets: 1, reports: 1, regions: 1, parts: &Default::default(), vector: &[] }], 1, NOW - n as f64 * DAY).unwrap();
    }
    let all = w.sql();
    all.execute_batch("BEGIN").unwrap();
    expected(NOW - 15.0 * DAY, NOW).into_iter().for_each(|at| { all.execute("INSERT OR IGNORE INTO outside_files VALUES (?, 1, 1)", [stamp(at)]).unwrap(); });
    all.execute_batch("COMMIT").unwrap();
    w.refresh();
    assert_eq!(w.file.store().claims().unwrap().iter().map(title).collect::<Vec<_>>(), [EBOLA]);
    assert_eq!(w.get("/api/digest").json()["under_reported"], json!([]), "nobody has checked the claims yet");
    for n in 0..30 {
        store.save_claims(&[json!({"id": format!("c{n}"), "title": "An earlier claim"})], NOW - (n % 5) as f64 * DAY).unwrap();
        store.judge_claim(&format!("c{n}"), true).unwrap();
    }
    w.refresh();
    let digest = w.get("/api/digest").json();
    assert!(digest["under_reported_ready"] == true && title(&digest["under_reported"][0]) == EBOLA);
}

#[test]
fn the_public_record_is_there_before_the_first_result() {
    let mut w = world();
    w.refresh();
    let evolution = w.get("/api/evolution").json();
    assert!(evolution["track"]["judged"] == 0 && evolution["track"]["next"].as_f64().unwrap() > NOW);
    assert!(evolution["active"]["version"] == 1 && evolution["exam"]["settled"] == 0 && evolution["attempts"] == json!([]));
    assert_eq!(w.file.store().front_page(&day_of(NOW)).unwrap().len(), 2);
}

#[test]
fn public_mode_hides_what_was_saved_from_outlets_that_do_not_allow_it() {
    let mut w = world();
    w.refresh();
    w.pipeline.settings.public = Public::Strict;
    let outlets: HashSet<String> = w.refresh().iter().flat_map(|s| s["sources"].as_array().unwrap().clone()).map(|s| s["outlet"].as_str().unwrap().to_string()).collect();
    let allowed: HashSet<String> = w.pipeline.settings.sources().into_iter().map(|s| s.outlet).collect();
    assert!(!outlets.contains("ESPN") && outlets.is_subset(&allowed), "{outlets:?}");
}

#[test]
fn foreign_headlines_are_translated_once_and_a_broken_language_stops_nothing() {
    let mut w = world();
    let foreign = |n: usize, title: &str, lang: &str| Article { lang: lang.into(), ..make(n, title, "La Prueba", 1.0, "") };
    w.set(vec![foreign(31, "Titular bueno", "es"), foreign(32, "Titular malo", "es"), foreign(33, "مرحبا", "ar"), news().remove(0)]);
    let calls = Arc::new(Mutex::new(vec![]));
    let count = calls.clone();
    w.pipeline.translate = Box::new(move |articles, language| {
        count.lock().unwrap().push((language.to_string(), articles.len()));
        if language == "ar" { return Err("no connection".into()) }
        Ok(articles.iter().map(|a| (if a.title.contains("malo") { String::new() } else { "Storm floods the coast of Chile".into() }, String::new())).collect())
    });
    let stories = w.refresh();
    let mut titles: Vec<&str> = stories.iter().map(title).collect();
    titles.sort();
    assert_eq!(titles, ["Earthquake in Turkey kills 200 people", "Storm floods the coast of Chile"]);
    assert_eq!(stories.iter().find(|s| title(s).contains("Chile")).unwrap()["sources"][0]["language"], "Spanish");
    w.refresh();
    let mut calls = calls.lock().unwrap().clone();
    calls.sort();
    assert_eq!(calls, [("ar".to_string(), 1), ("ar".to_string(), 1), ("es".to_string(), 2)], "rejected headlines are remembered, a failed language is tried again");
}

#[test]
fn the_pages_are_safe_and_only_the_phone_app_may_ask_from_outside() {
    let w = world();
    let page = w.get("/");
    assert!(page.header("content-security-policy").contains("script-src 'self'") && page.header("x-content-type-options") == "nosniff" && page.header("cache-control") == "no-cache");
    let origin = |o: &str| w.ask("GET", "/healthz", &[("Origin", o)], None).header("access-control-allow-origin").to_string();
    assert_eq!((origin("capacitor://localhost").as_str(), origin("https://evil.example").as_str()), ("capacitor://localhost", ""));
    let before = w.ask("OPTIONS", "/api/votes", &[("Origin", "https://localhost"), ("Access-Control-Request-Method", "POST")], None);
    assert_eq!((before.status, before.header("access-control-allow-headers")), (204, "Content-Type"));
    assert_eq!(w.ask("OPTIONS", "/api/votes", &[("Origin", "https://evil.example")], None).status, 400);
    let tag = page.header("etag").to_string();
    assert_eq!(w.ask("GET", "/", &[("If-None-Match", &tag)], None).status, 304);
}

#[test]
fn the_app_can_be_installed_and_opened_offline() {
    let w = world();
    let manifest = w.get("/static/manifest.webmanifest").json();
    assert!(manifest["icons"].as_array().unwrap().iter().all(|i| w.get(i["src"].as_str().unwrap()).status == 200));
    let worker = w.get("/sw.js");
    assert!(worker.header("content-type").starts_with("text/javascript"));
    let text = String::from_utf8(worker.body).unwrap();
    for file in std::fs::read_dir("../newsmetric/static").unwrap().flatten() {
        let name = file.file_name().into_string().unwrap();
        if let Some(short) = name.strip_suffix(".js").filter(|n| *n != "sw") {
            assert!(text.contains(&format!("\"{short}\"")) || text.contains(&format!("/static/{name}")), "{name} is missing offline");
            assert_eq!(w.get(&format!("/static/{name}")).status, 200);
        }
    }
    let fonts = std::fs::read_dir("../newsmetric/static/fonts").unwrap().flatten().next().unwrap().file_name().into_string().unwrap();
    assert!(w.get(&format!("/static/fonts/{fonts}")).header("cache-control").contains("immutable"));
}
