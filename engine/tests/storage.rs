//! What is saved must come back, also from files of older versions.

mod common;

use common::{NOW, article};
use newsmetric_engine::article::Article;
use newsmetric_engine::digest::Model;
use newsmetric_engine::feeds::Memory;
use newsmetric_engine::store::Store;
use serde_json::json;

fn store(name: &str) -> (Store, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!("newsmetric-test-{}-{name}.db", std::process::id()));
    (Store::open(&path).unwrap(), path)
}

#[test]
fn articles_and_vectors_come_back() {
    let (mut db, path) = store("articles");
    let a = Article { id: "a".into(), ..article("First headline here", "Text", "A", "Europe") };
    db.add_articles(&[a.clone(), Article { id: "b".into(), published: NOW - 500_000.0, ..a.clone() }]).unwrap();
    db.save_vectors([("a", &[0.5f32, -1.0][..])].into_iter()).unwrap();
    assert_eq!(db.recent(NOW - 10.0).unwrap().vectors, [Some(vec![0.5, -1.0])]);
    // Seen again: the first time is kept, and a section is not lost. The vector goes only when the words change.
    db.add_articles(&[Article { published: NOW + 50.0, topic: "world".into(), ..a.clone() }]).unwrap();
    db.add_articles(&[a.clone()]).unwrap();
    let same = db.recent(NOW - 10.0).unwrap();
    assert_eq!((same.articles[0].published, same.articles[0].topic.as_str(), same.vectors[0].is_some()), (NOW, "world", true));
    db.add_articles(&[Article { title: "A corrected headline".into(), ..a }]).unwrap();
    assert!(db.recent(NOW - 10.0).unwrap().vectors[0].is_none());

    db.save_digest(&json!({"stories": []}), &[("a".into(), "s".into())], NOW, NOW - 400_000.0).unwrap();
    assert_eq!(db.digest().unwrap(), Some(json!({"stories": []})));
    let left = db.recent(0.0).unwrap();
    assert_eq!((left.articles.len(), left.story_ids[0].as_deref()), (1, Some("s")), "old articles move to the archive");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn feed_memory_and_histories_come_back() {
    let (mut db, path) = store("memory");
    let memory = [("u".to_string(), Memory { etag: Some("x".into()), modified: None, wait_until: 7.0 })].into();
    db.save_feed_memory(&memory).unwrap();
    assert_eq!((db.feed_memory().unwrap()["u"].etag.as_deref(), db.feed_memory().unwrap()["u"].wait_until), (Some("x"), 7.0));
    let line = json!({"at": 5.0, "kind": "deaths", "value": 42});
    db.add_developments(&[("old".into(), line.clone())], NOW - 31.0 * 86400.0).unwrap();
    db.add_developments(&[("s".into(), line.clone())], NOW).unwrap();
    assert_eq!(db.developments().unwrap(), [("s".to_string(), vec![line])].into(), "a story is forgotten after 30 days");
    assert_eq!((db.model().unwrap().version, db.digest().unwrap()), (Model::default().version, None));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_file_from_an_older_version_still_opens() {
    let path = std::env::temp_dir().join(format!("newsmetric-test-{}-older.db", std::process::id()));
    let old = "CREATE TABLE articles (id TEXT PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, outlet TEXT NOT NULL,
        region TEXT NOT NULL, topic TEXT NOT NULL, published REAL NOT NULL, vector BLOB, story_id TEXT);
        INSERT INTO articles VALUES ('a', 'u', 'A headline', '', 'A', 'Europe', '', 5, NULL, NULL);";
    rusqlite::Connection::open(&path).unwrap().execute_batch(old).unwrap();
    for _ in 0..2 {
        let db = Store::open(&path).unwrap();
        assert_eq!((db.recent(0.0).unwrap().articles[0].lang.as_str(), db.model().unwrap().version, db.examples().unwrap().len()), ("en", 1, 0));
    }
    std::fs::remove_file(path).unwrap();
}
