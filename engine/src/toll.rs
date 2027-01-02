//! Death tolls: what a text says, and what outlets agree on.

use crate::article::Report;
use crate::rules::RULES;
use crate::text::{plural, sentences};

/// (deaths, words for it). (0, "") when the text gives none.
pub type Toll = (i64, String);

fn number(text: &str) -> i64 {
    let word = text.to_lowercase();
    if let Some(many) = word.strip_suffix(" dozen") {
        return 12 * RULES.units[many];
    }
    RULES.units.get(&word).or_else(|| RULES.vague.get(&word)).copied().unwrap_or_else(|| word.replace(',', "").parse().unwrap_or(0))
}

fn is_year(raw: &str) -> bool {
    raw.len() == 4 && (raw.starts_with("19") || raw.starts_with("20")) && raw.bytes().all(|b| b.is_ascii_digit())
}

/// The largest number of deaths the text ties to this event. An exact number beats "dozens", which in a summary is often dozens of something else.
pub fn death_toll(text: &str) -> Toll {
    let (mut exact, mut vague): (Toll, Toll) = Default::default();
    for sentence in sentences(text) {
        let mut found = RULES.toll.iter().flat_map(|p| p.groups(sentence, &["n"])).flatten().peekable();
        if found.peek().is_none() || RULES.get("past").hits(sentence) || RULES.get("court").hits(sentence) {
            continue;
        }
        for raw in found {
            let value = number(raw);
            if is_year(raw) {
                continue;
            }
            let lower = raw.to_lowercase();
            if RULES.vague.contains_key(&lower) {
                let name = lower[..1].to_uppercase() + &lower[1..];
                vague = vague.max((value, format!("{name} of deaths reported")));
            } else {
                exact = exact.max((value, format!("{} reported", plural(value, "death"))));
            }
        }
    }
    if exact.0 > 0 { exact } else { vague }
}

/// The death toll of an event, and how many outlets support it. Each outlet speaks once, with its newest figure. The answer is the
/// highest figure that two outlets agree on within a tenth, or else the newest exact one.
pub fn agreed_toll(reports: &[Report]) -> (i64, String, usize) {
    let mut by_time: Vec<&Report> = reports.iter().filter(|r| r.read.toll.0 > 0).collect();
    by_time.sort_by(|a, b| a.article.published.total_cmp(&b.article.published));
    let mut says: Vec<(&str, &Toll, f64)> = vec![];
    for r in by_time {
        let claim = (r.article.outlet.as_str(), &r.read.toll, r.article.published);
        match says.iter_mut().find(|s| s.0 == claim.0) {
            Some(old) => *old = claim,
            None => says.push(claim),
        }
    }
    if says.is_empty() {
        return (0, String::new(), 0);
    }
    let exact: Vec<_> = says.iter().copied().filter(|s| !RULES.vague.contains_key(&s.1.1.split(' ').next().unwrap_or("").to_lowercase())).collect();
    let claims = if exact.is_empty() { says } else { exact };
    let support = |n: i64| claims.iter().filter(|o| (o.1.0 - n).abs() as f64 <= (0.1 * n as f64).max(1.0)).count();
    let pick = |more_than: i64| claims.iter().filter(|c| c.1.0 > more_than && support(c.1.0) >= 2)
        .fold(None, |best: Option<&(&str, &Toll, f64)>, c| if best.is_none_or(|b| c.1.0 > b.1.0) { Some(c) } else { best });
    let newest = || claims.iter().fold(&claims[0], |best, c| if c.2 > best.2 { c } else { best });
    let best = pick(3).or_else(|| pick(0)).unwrap_or_else(newest);
    (best.1.0, best.1.1.clone(), support(best.1.0))
}

/// Words that name the conflict or emergency are worth 1, a death toll in the headline 2.
pub fn headline_strength(report: &Report) -> i64 {
    if report.read.title_toll.0 > 0 { 2 } else { i64::from(report.read.conflict.0 || report.read.emergency.0) }
}
