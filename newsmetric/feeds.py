"""Fetch RSS/Atom feeds. Only headline, short summary and link are kept."""

import calendar
import hashlib
import json
import logging
import os
import re
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit

import feedparser
import httpx

from .text import clean_text, shorten

log = logging.getLogger(__name__)

USER_AGENT = "Mozilla/5.0 (compatible; NewsMetric/1.1; RSS reader)"
MAX_TRANSLATED = 40  # newest items taken from each feed in another language
MAX_BYTES = 8_000_000
MAX_AGE_HOURS = 72

# Items that are not reports of an event: clips, quizzes, columns, listings.
_NOT_NEWS = re.compile(
    r"^(watch|video|listen|podcast|quiz|opinion|editorial|letters?|in pictures|photos?|review|"
    r"cartoon|horoscope|from the archives?|on this day|crossword)\b\s*[:|\-–—]"
    r"|\b(horoscope|quiz of the|crossword|wordle|podcast|newsletter|photo gallery|in pictures|"
    r"gold (and silver )?prices? today|petrol.*prices? today|lottery results?|how to watch|live stream|year in review|in review|looking ahead|"
    r"promo codes?|coupons?|coupon codes?|bonus bets|betting preview|odds, (?:picks?|predictions?|line)|"
    r"(?:price of (?:gasoline|petrol|the dollar|diesel)|(?:dollar|euro|gasoline|petrol) (?:price|exchange rate)?) ?today|(?:gasoline|petrol|dollar) price in .*(?:today|this \w+ \d+\w*)|weather forecast (?:in|for)|"
    r"top headlines in|today in \w+ history)\b"
    r"|^preview\b"
    # pages that are made anew every day: a listing, "today" and the date, such as "Earthquake in Colombia today, Friday, January 1"
    r"|^(?=.*\b(?:earthquakes?|tremors?|temblor|sismos?|seism\w*|dollar|d[oó]lar|euro|bitcoin|ethereum|quot\w+|prices?|precio|cotizaci[oó]n|games|partidos|weather|clima|dividend)\b)"
    r"(?=.*\b(?:today|hoy)\b)(?=.*(?:\b(?:january|february|march|april|may|june|july|august|september|october|november|december) \d|"
    r"\d(?:st|nd|rd|th)? (?:january|february|march|april|may|june|july|august|september|october|november|december)|"
    r"\d de (?:enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre)))",
    re.I,
)
_NOT_NEWS_PATH = re.compile(
    r"/(opini[oó]n(?:es)?|columnistas|tribunes?|hor[oó]scopo|opinions?|editorials?|comment|commentisfree|videos?|podcasts?|horoscopes?|astrology|"
    r"crosswords?|quiz(zes)?|in-pictures|gallery|photos?|lifestyle/shopping|deals)(/|$)", re.I
)


@dataclass
class Article:
    id: str
    url: str
    title: str
    summary: str
    outlet: str
    region: str
    topic: str  # the feed's own section, or "" when the feed is general
    published: float  # unix seconds, UTC
    lang: str = "en"  # what the outlet wrote in; title and summary are English once stored


def load_sources(path=None) -> list[dict]:
    return json.loads(Path(path or Path(__file__).with_name("sources.json")).read_text("utf-8"))


def public_mode() -> str:
    """"" for one person's own computer, "1" for a public site, "strict" for a public site that only uses what is clearly allowed."""
    value = os.environ.get("NEWSMETRIC_PUBLIC", "").strip().lower()
    return "strict" if value == "strict" else "1" if value in ("1", "true", "yes", "on") else ""


def permitted(sources: list[dict]) -> list[dict]:
    """The feeds whose terms, as listed in docs/TERMS.md, let this kind of site use them. All of them on your own computer."""
    barred = {"": set(), "1": {"personal only", "forbidden"}, "strict": {"personal only", "forbidden", "unclear"}}[public_mode()]
    return [s for s in sources if s.get("terms", "unclear") not in barred]


def canonical_url(url: str) -> str | None:
    """Drop tracking parameters. None for anything that is not a web link."""
    try:
        parts = urlsplit((url or "").strip())
    except ValueError:
        return None
    if parts.scheme not in ("http", "https") or not parts.netloc:
        return None
    query = "&".join(
        p for p in parts.query.split("&")
        if p and not re.match(r"(utm_|at_|ns_|traffic_source|cmp|ref=|rss|ftag|maca)", p, re.I)
    )
    return urlunsplit((parts.scheme, parts.netloc.lower(), parts.path, query, ""))


def parse_feed(content: bytes, source: dict, now: float | None = None) -> list[Article]:
    now = now or time.time()
    articles = []
    for entry in feedparser.parse(content).entries:
        url = canonical_url(entry.get("link", ""))
        title = clean_text(entry.get("title"))
        if not url or len(title) < 12:
            continue
        if not is_news(title) or _NOT_NEWS_PATH.search(urlsplit(url).path):
            continue
        stamp = entry.get("published_parsed") or entry.get("updated_parsed")
        published = min(calendar.timegm(stamp), now) if stamp else now
        if now - published > MAX_AGE_HOURS * 3600:
            continue
        articles.append(Article(
            id=hashlib.sha256(url.encode()).hexdigest()[:16],
            url=url,
            title=title,
            summary=shorten(clean_text(entry.get("summary"))),
            outlet=source["outlet"],
            region=source["region"],
            topic=source.get("topic", ""),
            published=float(published),
            lang=source.get("lang", "en"),
        ))
    if source.get("lang", "en") != "en":  # translating takes time, and some feeds hold 300 items
        articles = sorted(articles, key=lambda a: -a.published)[:MAX_TRANSLATED]
    return articles


def is_news(title: str) -> bool:
    """Promotions, schedules and betting tips are not. Reads English, so translated titles are checked again."""
    return not _NOT_NEWS.search(title)


def _retry_after(value: str | None, now: float) -> float:
    """When a busy site may be asked again. Between 15 minutes and 6 hours, 1 hour if it did not say."""
    try:
        wait = float(value)
    except (TypeError, ValueError):
        wait = 3600
    return now + min(max(wait, 900), 6 * 3600)


def _fetch(client: httpx.Client, source: dict, known: dict) -> tuple[list[Article], dict]:
    """Articles and what to remember for next time. `known` holds the validators from the last visit."""
    headers = {name: known[key] for name, key in (("If-None-Match", "etag"), ("If-Modified-Since", "modified"))
               if known.get(key)}
    with client.stream("GET", source["url"], headers=headers) as response:
        if response.status_code == 304:
            return [], known
        response.raise_for_status()
        body = bytearray()
        for chunk in response.iter_bytes():
            body += chunk
            if len(body) > MAX_BYTES:
                raise ValueError("feed is larger than the size limit")
        found = parse_feed(bytes(body), source)
        return found, {"etag": response.headers.get("etag"), "modified": response.headers.get("last-modified")}


def fetch_all(sources: list[dict], memory: dict | None = None) -> tuple[list[Article], list[dict]]:
    """Fetch every feed. One broken feed never stops the rest; its status says why.

    `memory` maps a feed's address to what was learned last time. It is updated in place, so unchanged
    feeds are not downloaded again and a site that answered "too many requests" is left alone for a while.
    """
    memory = {} if memory is None else memory
    now = time.time()
    with httpx.Client(timeout=15, follow_redirects=True, headers={"User-Agent": USER_AGENT}) as client:
        def one(source):
            url = source["url"]
            known = memory.get(url, {})
            status = {"outlet": source["outlet"], "url": url, "ok": True, "count": 0}
            if known.get("wait_until", 0) > now:
                return [], {**status, "ok": False, "error": "waiting"}
            try:
                found, memory[url] = _fetch(client, source, known)
                return found, {**status, "count": len(found)}
            except Exception as error:  # noqa: BLE001 - any feed can fail in any way
                code = getattr(getattr(error, "response", None), "status_code", None)
                if code in (429, 503):
                    memory[url] = {**known, "wait_until": _retry_after(error.response.headers.get("retry-after"), now)}
                log.warning("Feed failed: %s: %s", url, f"status {code}" if code else type(error).__name__)
                return [], {**status, "ok": False, "error": f"status {code}" if code else type(error).__name__}

        with ThreadPoolExecutor(max_workers=24) as pool:
            results = list(pool.map(one, sources))
    # A story can sit in a general feed and a section feed. Keep the copy that knows its section.
    articles: dict[str, Article] = {}
    for found, _ in results:
        for article in found:
            if article.id not in articles or (article.topic and not articles[article.id].topic):
                articles[article.id] = article
    return list(articles.values()), [status for _, status in results]
