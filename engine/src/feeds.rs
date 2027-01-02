//! Fetches news feeds. Only headline, short summary and link are kept.

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::Mutex;
use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};

use crate::article::Article;
use crate::digest::{Status, short_hash};
use crate::rules::{RULES, Source};
use crate::text::{clean, days, shorten};

pub const USER_AGENT: &str = concat!("Mozilla/5.0 (compatible; NewsMetric/", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"), "; RSS reader)");
const MAX_BYTES: u64 = 8_000_000;
const MAX_AGE: f64 = 72.0 * 3600.0;
const AT_ONCE: usize = 24;
/// Newest items taken from each feed in another language: translating takes time, and some feeds hold 300.
const MAX_TRANSLATED: usize = 40;

/// What a feed told us last time, so that an unchanged one is not downloaded again and a busy one is left alone for a while.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub etag: Option<String>,
    pub modified: Option<String>,
    #[serde(default)]
    pub wait_until: f64,
}

fn split(url: &str) -> Option<(&str, &str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let rest = rest.split('#').next()?;
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
    Some((scheme, host, path, query))
}

pub fn path_of(url: &str) -> &str {
    split(url).map_or("", |(_, _, path, _)| path)
}

/// Drops tracking parameters. None for anything that is not a web link.
pub fn canonical_url(url: &str) -> Option<String> {
    const TRACKING: [&str; 9] = ["utm_", "at_", "ns_", "traffic_source", "cmp", "ref=", "rss", "ftag", "maca"];
    let url: String = url.trim().chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let (scheme, host, path, query) = split(&url)?;
    let scheme = scheme.to_lowercase();
    if !(scheme == "http" || scheme == "https") || host.is_empty() {
        return None;
    }
    let kept: Vec<&str> = query.split('&').filter(|p| !p.is_empty() && !TRACKING.iter().any(|t| p.to_lowercase().starts_with(t))).collect();
    let mark = if kept.is_empty() { "" } else { "?" };
    Some(format!("{scheme}://{}{path}{mark}{}", host.to_lowercase(), kept.join("&")))
}

/// Unix seconds from the date formats that feeds use. Times without a zone are taken as UTC.
pub fn parse_date(text: &str) -> Option<f64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let text = text.trim();
    let bytes = text.as_bytes();
    let (day, rest) = if bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-' {
        (days(text.get(..4)?.parse().ok()?, text.get(5..7)?.parse().ok()?, text.get(8..10)?.parse().ok()?), text.get(10..)?.trim_start_matches(['T', 't', ' ']))
    } else {
        let after = text.split_once(',').map_or(text, |(name, rest)| if name.len() <= 9 && name.chars().all(char::is_alphabetic) { rest } else { text }).trim_start();
        let mut fields = after.splitn(4, [' ', '-']).map(str::trim);
        let (a, b, year, rest) = (fields.next()?, fields.next()?, fields.next()?, fields.next().unwrap_or(""));
        let (day, month) = if a.starts_with(|c: char| c.is_ascii_digit()) { (a, b) } else { (b, a) };
        let month = MONTHS.iter().position(|m| month.to_lowercase().starts_with(m))? as i64 + 1;
        let year: i64 = year.trim_matches(',').parse().ok()?;
        (days(if year < 100 { year + 2000 } else { year }, month, day.trim_matches(',').parse().ok()?), rest)
    };
    let rest = rest.trim();
    let clock_end = rest.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '.')).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(clock_end);
    let mut seconds = 0.0;
    for (part, size) in clock.split(':').zip([3600.0, 60.0, 1.0]) {
        seconds += if part.is_empty() { 0.0 } else { part.parse::<f64>().ok()?.floor() * size };
    }
    let mut zone = zone.trim();
    if let Some(afternoon) = zone.get(..2).filter(|z| z.eq_ignore_ascii_case("pm") || z.eq_ignore_ascii_case("am")) {
        let hour = (seconds / 3600.0).floor();
        seconds += if afternoon.eq_ignore_ascii_case("pm") && hour < 12.0 { 43200.0 } else if afternoon.eq_ignore_ascii_case("am") && hour == 12.0 { -43200.0 } else { 0.0 };
        zone = zone[2..].trim();
    }
    let named = |hours: f64| hours * 3600.0;
    let offset = match zone.to_uppercase().as_str() {
        "EST" | "CDT" => named(-5.0),
        "EDT" | "AST" => named(-4.0),
        "CST" | "MDT" => named(-6.0),
        "MST" | "PDT" => named(-7.0),
        "PST" => named(-8.0),
        z if z.starts_with(['+', '-']) => {
            let digits: String = z[1..].chars().take_while(|c| c.is_ascii_digit() || *c == ':').filter(|c| *c != ':').collect();
            let value: f64 = digits.parse().ok()?;
            let seconds = if digits.len() <= 2 { value * 3600.0 } else { (value / 100.0).floor() * 3600.0 + value % 100.0 * 60.0 };
            if z.starts_with('-') { -seconds } else { seconds }
        }
        _ => 0.0,
    };
    Some(day as f64 * 86400.0 + seconds - offset)
}

#[derive(Default)]
struct Item {
    title: String,
    link: String,
    guid: String,
    summary: String,
    content: String,
    published: String,
    updated: String,
}

fn decode(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_lowercase();
    let named = head.split_once("encoding=").and_then(|(_, r)| r.get(1..)).and_then(|r| r.split(['"', '\'']).next()).unwrap_or("utf-8");
    encoding_rs::Encoding::for_label(named.as_bytes()).unwrap_or(encoding_rs::UTF_8).decode(bytes).0.into_owned()
}

fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    tag.attributes().with_checks(false).flatten().find(|a| a.key.as_ref() == name)
        .map(|a| html_escape::decode_html_entities(&a.value).into_owned())
}

/// Reads RSS and Atom. Broken markup ends the reading early; what was read until then counts.
fn items(text: &str) -> Vec<Item> {
    let mut reader = Reader::from_str(text.trim_start_matches('\u{feff}').trim_start());
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;
    let (mut found, mut item): (Vec<Item>, Option<Item>) = (vec![], None);
    let (mut field, mut depth, mut value) = (String::new(), 0usize, String::new());
    loop {
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(_) => break,
        };
        match event {
            Event::Start(tag) => {
                let name = tag.name().as_ref().to_lowercase();
                if name == "item" || name == "entry" {
                    item = Some(Item::default());
                    (field, depth) = (String::new(), 0);
                } else if item.is_some() {
                    if field.is_empty() {
                        if name == "link" {
                            link(&tag, item.as_mut().unwrap());
                        }
                        if name == "guid" && attribute(&tag, "isPermaLink").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
                            (field, depth) = ("skip".into(), 1);
                        } else {
                            (field, depth) = (name, 1);
                        }
                        value.clear();
                    } else {
                        depth += 1;
                        value.push(' ');
                    }
                }
            }
            Event::Empty(tag) => {
                if let Some(item) = item.as_mut() {
                    if field.is_empty() && tag.name().as_ref().eq_ignore_ascii_case("link") {
                        link(&tag, item);
                    }
                }
            }
            Event::Text(t) if !field.is_empty() => value.push_str(&t),
            Event::GeneralRef(r) if !field.is_empty() => {
                let entity = format!("&{};", &*r);
                value.push_str(&html_escape::decode_html_entities(&entity));
            }
            Event::CData(t) if !field.is_empty() => value.push_str(&t),
            Event::End(tag) => {
                let name = tag.name().as_ref().to_lowercase();
                if name == "item" || name == "entry" {
                    found.extend(item.take());
                } else if let (Some(item), false) = (item.as_mut(), field.is_empty()) {
                    depth -= 1;
                    if depth == 0 {
                        let slot = match field.as_str() {
                            "title" => &mut item.title,
                            "link" => &mut item.link,
                            "guid" | "id" => &mut item.guid,
                            "description" | "summary" => &mut item.summary,
                            "content:encoded" | "content" => &mut item.content,
                            "pubdate" | "published" | "dcterms:issued" => &mut item.published,
                            "updated" | "dc:date" | "lastbuilddate" | "modified" => &mut item.updated,
                            _ => &mut String::new(),
                        };
                        if slot.trim().is_empty() {
                            *slot = std::mem::take(&mut value);
                        }
                        field.clear();
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    found
}

fn link(tag: &BytesStart, item: &mut Item) {
    if let Some(href) = attribute(tag, "href") {
        if item.link.is_empty() && attribute(tag, "rel").is_none_or(|r| r == "alternate") {
            item.link = href;
        }
    }
}

/// Promotions, schedules and betting tips are not news.
pub fn is_news(title: &str) -> bool {
    !RULES.get("not_news").hits(title)
}

pub fn parse_feed(bytes: &[u8], source: &Source, now: f64) -> Vec<Article> {
    let mut found: Vec<Article> = items(&decode(bytes)).into_iter().filter_map(|item| {
        let url = canonical_url(if item.link.trim().is_empty() { &item.guid } else { &item.link })?;
        let title = clean(&item.title);
        if title.chars().count() < 12 || !is_news(&title) || RULES.get("not_news_path").hits(path_of(&url)) {
            return None;
        }
        let published = parse_date(&item.published).or_else(|| parse_date(&item.updated)).unwrap_or(now).min(now);
        if now - published > MAX_AGE {
            return None;
        }
        let summary = if item.summary.trim().is_empty() { &item.content } else { &item.summary };
        Some(Article {
            id: short_hash(&url), url, title, summary: shorten(&clean(summary), 280), outlet: source.outlet.clone(),
            region: source.region.clone(), topic: source.topic.clone(), published, lang: source.lang.clone(),
        })
    }).collect();
    if source.lang != "en" {
        found.sort_by(|a, b| b.published.total_cmp(&a.published));
        found.truncate(MAX_TRANSLATED);
    }
    found
}

/// A feed that could not be read, and when it may be asked again.
struct Failed(f64);

fn fetch(agent: &ureq::Agent, source: &Source, known: &Memory, now: f64) -> Result<(Vec<Article>, Memory), Failed> {
    let mut request = agent.get(&source.url).header("Accept", "*/*");
    if let Some(tag) = &known.etag {
        request = request.header("If-None-Match", tag);
    }
    if let Some(date) = &known.modified {
        request = request.header("If-Modified-Since", date);
    }
    let mut answer = request.call().map_err(|_| Failed(0.0))?;
    let header = |name: &str| answer.headers().get(name).and_then(|v| v.to_str().ok()).map(String::from);
    match answer.status().as_u16() {
        304 => return Ok((vec![], known.clone())),
        429 | 503 => {
            let wait = header("retry-after").and_then(|w| w.parse::<f64>().ok()).unwrap_or(3600.0);
            return Err(Failed(now + wait.clamp(900.0, 6.0 * 3600.0)));
        }
        200..=299 => {}
        _ => return Err(Failed(0.0)),
    }
    let memory = Memory { etag: header("etag"), modified: header("last-modified"), wait_until: 0.0 };
    let mut body = vec![];
    answer.body_mut().as_reader().take(MAX_BYTES + 1).read_to_end(&mut body).map_err(|_| Failed(0.0))?;
    if body.len() as u64 > MAX_BYTES {
        return Err(Failed(0.0));
    }
    Ok((parse_feed(&body, source, now), memory))
}

/// Fetches every feed. One broken feed never stops the rest.
pub fn fetch_all(sources: &[Source], memory: &mut HashMap<String, Memory>, now: f64) -> (Vec<Article>, Vec<Status>) {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).user_agent(USER_AGENT)
        .http_status_as_error(false).build().into();
    let next = Mutex::new(sources.iter().enumerate());
    let results = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(sources.len()) {
            scope.spawn(|| loop {
                let Some((n, source)) = next.lock().unwrap().next() else { return };
                let known = memory.get(&source.url).cloned().unwrap_or_default();
                let result = if known.wait_until > now { Err(Failed(known.wait_until)) } else { fetch(&agent, source, &known, now) };
                results.lock().unwrap().push((n, known, result));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(n, ..)| *n);
    // A story can sit in a general feed and a section feed. Keep the copy that knows its section.
    let (mut articles, mut place, mut statuses) = (Vec::<Article>::new(), HashMap::<String, usize>::new(), vec![]);
    for (n, known, result) in results {
        let source = &sources[n];
        if let Err(Failed(wait)) = &result {
            crate::log(format!("Feed {} failed{}", source.url, if *wait > now { ", asked to wait" } else { "" }));
        }
        statuses.push(Status { outlet: source.outlet.clone(), ok: result.is_ok() });
        match result {
            Ok((found, learned)) => {
                memory.insert(source.url.clone(), learned);
                for a in found {
                    match place.get(&a.id) {
                        Some(i) => if articles[*i].topic.is_empty() && !a.topic.is_empty() { articles[*i] = a },
                        None => { place.insert(a.id.clone(), articles.len()); articles.push(a); }
                    }
                }
            }
            Err(Failed(wait_until)) if wait_until > 0.0 => { memory.insert(source.url.clone(), Memory { wait_until, ..known }); }
            Err(_) => {}
        }
    }
    (articles, statuses)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> Source {
        Source { outlet: "Paper".into(), region: "Europe".into(), url: "https://a.example/feed".into(), topic: String::new(), lang: "en".into(), terms: String::new() }
    }
    const NOW: f64 = 1_798_848_000.0; // 2 January 2027

    #[test]
    fn links_lose_their_tracking() {
        assert_eq!(canonical_url(" HTTPS://News.Example/a?utm_source=x&id=3#top ").unwrap(), "https://news.example/a?id=3");
        assert_eq!(canonical_url("https://news.example/a?rss=1").unwrap(), "https://news.example/a");
        assert_eq!(canonical_url("javascript:alert(1)"), None);
    }

    #[test]
    fn dates_of_all_kinds_are_read() {
        for text in ["Sat, 02 Jan 2027 00:00:00 GMT", "Sat, 02 Jan 2027 05:30:00 +0530", "2027-01-02T00:00:00Z", "2027-01-02T05:30:00.000+05:30",
                     "2 Jan 2027 00:00:00", "Fri, 01 Jan 2027 19:00:00 EST", "2027-01-02", "Jan 2, 2027 12:00 AM"] {
            assert_eq!(parse_date(text), Some(NOW), "{text}");
        }
        assert_eq!(parse_date("soon"), None);
        assert_eq!(parse_date(""), None);
    }

    #[test]
    fn rss_and_atom_are_read() {
        let rss = r#"<?xml version="1.0"?><rss><channel><title>Paper</title><item><title><![CDATA[Floods kill 12 in <b>Kerala</b>]]></title>
            <link>https://a.example/x?utm_medium=rss</link><description>Rain &amp;amp; wind&nbsp;hit &lt;p&gt;the coast&lt;/p&gt;</description>
            <pubDate>Fri, 01 Jan 2027 20:00:00 GMT</pubDate><media:content><media:title>Not this</media:title></media:content></item></channel></rss>"#;
        let found = parse_feed(rss.as_bytes(), &source(), NOW);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].title.as_str(), found[0].summary.as_str()), ("Floods kill 12 in Kerala", "Rain & wind hit the coast"));
        assert_eq!((found[0].url.as_str(), found[0].published), ("https://a.example/x", NOW - 4.0 * 3600.0));

        let atom = r#"<feed><entry><title type="html">Parliament passes new law</title><link rel="self" href="https://a.example/self"/>
            <link rel="alternate" href="https://a.example/law"/><updated>2027-01-01T20:00:00Z</updated><content type="html">Text</content></entry></feed>"#;
        let found = parse_feed(atom.as_bytes(), &source(), NOW);
        assert_eq!((found[0].url.as_str(), found[0].summary.as_str()), ("https://a.example/law", "Text"));
    }

    #[test]
    fn old_items_promotions_and_broken_feeds_are_harmless() {
        let item = |title: &str, date: &str| format!("<rss><channel><item><title>{title}</title><link>https://a.example/1</link><pubDate>{date}</pubDate></item>");
        assert!(parse_feed(item("A perfectly good headline", "Mon, 07 Dec 2026 20:00:00 GMT").as_bytes(), &source(), NOW).is_empty());
        assert!(parse_feed(item("Horoscope for today, 2 January", "Fri, 01 Jan 2027 20:00:00 GMT").as_bytes(), &source(), NOW).is_empty());
        assert_eq!(parse_feed(item("A perfectly good headline", "Fri, 01 Jan 2027 20:00:00 GMT").as_bytes(), &source(), NOW).len(), 1);
        assert!(parse_feed(b"<html>404 <broken", &source(), NOW).is_empty());
        assert!(parse_feed(b"\xff\xfe\x00", &source(), NOW).is_empty());
    }

    #[test]
    fn listings_and_pages_made_anew_every_day_are_not_news() {
        for title in ["Dollar Price in Mexico Today, Friday January 1, 2027", "Gasoline price in Nuevo León this January 1st", "What is the price of gasoline today Friday January 1st in Puebla?",
                      "Weather forecast in Iquitos before leaving home", "Earthquake in Colombia TODAY, Friday, January 1: epicenter of the last earthquake",
                      "Temblor en Chile hoy, viernes 1 de enero: epicentro y magnitud", "Bitcoin today: quotation and price of the BTC on Friday 1 January 2027"] {
            assert!(!is_news(title), "{title}");
        }
        for title in ["Petrol price in India hiked by 3 rupees", "The government raises the price of gasoline by 10.8%", "Dollar falls as oil prices jump", "Earthquake in Colombia kills 12",
                      "The legal retirement age goes up to 67 years from today, 1 January", "Earthquake hits Japan today, 40 feared dead"] {
            assert!(is_news(title), "{title}");
        }
    }

    #[test]
    fn every_source_is_complete() {
        for s in &RULES.sources {
            assert!(!s.outlet.is_empty() && !s.region.is_empty() && s.url.starts_with("https://"), "{}", s.url);
            assert!(["allowed", "personal only", "forbidden", "unclear"].contains(&s.terms.as_str()), "{}", s.url);
        }
    }

    #[test]
    fn a_feed_that_says_slow_down_is_left_alone() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let source = Source { url: format!("http://{}/rss", listener.local_addr().unwrap()), ..source() };
        let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = asked.clone();
        std::thread::spawn(move || for mut stream in listener.incoming().flatten() {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            stream.read(&mut [0; 2048]).ok();
            stream.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 3600\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok();
        });
        let (mut memory, now) = (HashMap::new(), 1e9);
        let ok = [now, now + 60.0].map(|now| fetch_all(std::slice::from_ref(&source), &mut memory, now).1[0].ok);
        assert_eq!((ok, asked.load(std::sync::atomic::Ordering::SeqCst)), ([false, false], 1));
    }
}
