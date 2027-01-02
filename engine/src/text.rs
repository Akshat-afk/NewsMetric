//! Helpers for text, numbers and dates. They round and cut exactly as the first version, in Python, did: the scores in tests/expected.json depend on it.

use std::sync::LazyLock;

use regex::Regex;

use crate::rules::RULES;

static OLD_ENTITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&#(1[2-5]\d);").unwrap());

/// Plain text from a feed: no markup, entities or odd spacing.
pub fn clean(value: &str) -> String {
    let mut text = value.to_string();
    for _ in 0..2 {
        if text.contains('&') {
            // Codes 128 to 159 mean Windows characters, such as a curly quote
            let fixed = OLD_ENTITY.replace_all(&text, |c: &regex::Captures| {
                encoding_rs::WINDOWS_1252.decode(&[c[1].parse::<u16>().unwrap_or(32) as u8]).0.into_owned()
            });
            text = html_escape::decode_html_entities(&fixed).into_owned();
        }
    }
    let text = RULES.get("broken_tag").replace(&without_tags(&text), " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn without_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let inside = &rest[open + 1..];
        match inside.find(['<', '>']) {
            Some(end) if inside[end..].starts_with('>') && inside[..end].chars().count() <= 2000 => {
                out.push(' ');
                rest = &inside[end + 1..];
            }
            _ => {
                out.push('<');
                rest = inside;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Cut at a word boundary.
pub fn shorten(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        None => text.to_string(),
        Some((end, _)) => {
            let cut = text[..end].rsplit_once(' ').map_or(&text[..end], |(head, _)| head);
            format!("{}…", cut.trim_end_matches([' ', ',', ';', ':', '-']))
        }
    }
}

pub fn first_chars(text: &str, limit: usize) -> &str {
    text.char_indices().nth(limit).map_or(text, |(end, _)| &text[..end])
}

/// Sentences, split after . ! ? or ;
pub fn sentences(text: &str) -> Vec<&str> {
    let (mut out, mut start, mut before, mut chars) = (vec![], 0, ' ', text.char_indices().peekable());
    while let Some((at, c)) = chars.next() {
        if c.is_whitespace() && matches!(before, '.' | '!' | '?' | ';') {
            out.push(&text[start..at]);
            while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {}
            start = chars.peek().map_or(text.len(), |(i, _)| *i);
        }
        before = c;
    }
    out.push(&text[start..]);
    out
}

/// Runs of letters, digits and underscores, in lower case.
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// The year in UTC.
pub fn year(unix: f64) -> i64 {
    civil((unix / 86400.0).floor() as i64).0
}

/// (year, month, day) of a day counted from 1 January 1970.
pub fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

/// Days from 1 January 1970.
pub fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// "2027-01-02", in UTC
pub fn day_of(unix: f64) -> String {
    let (y, m, d) = civil((unix / 86400.0).floor() as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// When a day such as "2027-01-02" begins. None when it is not a day.
pub fn start_of(day: &str) -> Option<f64> {
    let mut parts = day.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    (civil(days(y, m, d)) == (y, m, d)).then(|| days(y, m, d) as f64 * 86400.0)
}

/// "20270102133000", in UTC
pub fn stamp(unix: f64) -> String {
    let seconds = unix.rem_euclid(86400.0) as i64;
    format!("{}{:02}{:02}{:02}", day_of(unix).replace('-', ""), seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// Rounds the way Python does: to the nearest, from the number's exact value.
pub fn round(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap()
}

/// 1204, "death" -> "1,204 deaths"
pub fn plural(count: i64, word: &str) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{grouped} {word}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_and_entities_are_removed() {
        assert_eq!(clean("<p>Tom &amp;amp; Jerry&#146;s  <b>day</b></p>"), "Tom & Jerry’s day");
        assert_eq!(clean("2 < 3 and 5 > 4"), "2 4");
        assert_eq!(clean("strong>KARACHI police"), "KARACHI police");
    }

    #[test]
    fn long_text_is_cut_at_a_word() {
        assert_eq!(shorten("one two, three", 10), "one two…");
        assert_eq!(shorten("short", 10), "short");
    }

    #[test]
    fn sentences_keep_their_marks() {
        assert_eq!(sentences("One. Two!  Three"), ["One.", "Two!", "Three"]);
        assert_eq!(sentences("U.S. strike"), ["U.S.", "strike"]);
        assert_eq!(sentences(""), [""]);
    }

    #[test]
    fn days_are_written_and_read() {
        assert_eq!((day_of(1_798_848_000.0), stamp(1_798_851_661.0)), ("2027-01-02".into(), "20270102010101".into()));
        assert_eq!(start_of("2027-01-02"), Some(1_798_848_000.0));
        for wrong in ["2027-02-30", "2027-1", "soon", ""] {
            assert_eq!(start_of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn dates_and_numbers_are_exact() {
        assert_eq!(civil(20820), (2027, 1, 2));
        assert_eq!(days(2027, 1, 2), 20820);
        assert_eq!(year(1_798_761_599.0), 2026);
        assert_eq!(year(1_798_761_600.0), 2027);
        assert_eq!(round(0.25, 1), 0.2);
        assert_eq!(round(2.675, 2), 2.67);
        assert_eq!(plural(1204, "death"), "1,204 deaths");
        assert_eq!(plural(1, "death"), "1 death");
    }
}
