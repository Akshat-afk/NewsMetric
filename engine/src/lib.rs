//! NewsMetric: reads the feeds, understands the headlines, ranks the day's events, and learns from what happened next.
//!
//! The website, the command line and the phone apps all run this code. See engine/README.md.

pub mod api;
pub mod article;
pub mod claims;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod csv_file;
pub mod digest;
pub mod embed;
pub mod evaluate;
pub mod events;
pub mod exam;
pub mod feeds;
pub mod hindsight;
pub mod learn;
pub mod maths;
pub mod models;
pub mod outside;
#[cfg(any(test, target_os = "android", target_os = "ios"))]
#[cfg_attr(test, allow(dead_code))] // the tests do not fetch any feeds
mod phone;
pub mod pipeline;
pub mod rules;
pub mod score;
pub mod settings;
pub mod store;
pub mod text;
pub mod toll;
pub mod topics;
pub mod translate;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod web;

/// Seconds since 1970.
pub fn unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// One line for whoever runs the server, with the time in UTC.
pub fn log(line: impl AsRef<str>) {
    let (now, line) = (unix(), line.as_ref());
    let clock = text::stamp(now);
    eprintln!("{} {}:{}:{} UTC {line}", text::day_of(now), &clock[8..10], &clock[10..12], &clock[12..14]);
}
