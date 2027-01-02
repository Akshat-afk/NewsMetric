#![allow(dead_code, unused_imports)] // each test file uses a part of this
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use newsmetric_engine::article::Article;
pub use newsmetric_engine::evaluate::with_reports;
use newsmetric_engine::store::Store;

pub const NOW: f64 = 1_798_848_000.0; // 2 January 2027
pub const DAY: f64 = 86400.0;

pub fn article(title: &str, summary: &str, outlet: &str, region: &str) -> Article {
    Article { title: title.into(), summary: summary.into(), outlet: outlet.into(), region: region.into(), published: NOW,
              url: format!("https://example.com/{outlet}"), lang: "en".into(), ..Article::default() }
}

/// A database that is deleted after the test.
pub struct File(pub PathBuf);

impl File {
    pub fn new() -> File {
        static NUMBER: AtomicUsize = AtomicUsize::new(0);
        File(std::env::temp_dir().join(format!("newsmetric-test-{}-{}.db", std::process::id(), NUMBER.fetch_add(1, Ordering::SeqCst))))
    }
    pub fn store(&self) -> Store {
        Store::open(&self.0).unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        for end in ["", "-wal", "-shm"] {
            std::fs::remove_file(format!("{}{end}", self.0.display())).ok();
        }
    }
}
