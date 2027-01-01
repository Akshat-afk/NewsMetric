"""Fetch RSS/Atom feeds. Only headline, short summary and link are kept."""

import calendar
import hashlib
import json
import logging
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

USER_AGENT = "Mozilla/5.0 (compatible; NewsMetric/0.1; RSS reader)"
MAX_BYTES = 8_000_000
MAX_AGE_HOURS = 72

# Items that are not reports of an event: clips, quizzes, columns, listings.
_NOT_NEWS = re.compile(
    r"^(watch|video|listen|podcast|quiz|opinion|editorial|letters?|in pictures|photos?|review|"
    r"cartoon|horoscope|from the archives?|on this day|crossword)\b\s*[:|\-–—]"
    r"|\b(horoscope|quiz of the|crossword|wordle|podcast|newsletter|photo gallery|in pictures|"
    r"gold (and silver )?prices? today|petrol.*prices? today|lottery results?|how to watch|live stream|year in review|in review|looking ahead)\b"
    r"|^preview\b",
    re.I,
)
_NOT_NEWS_PATH = re.compile(
    r"/(opinions?|editorials?|comment|commentisfree|videos?|podcasts?|horoscopes?|astrology|"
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


def load_sources(path=None) -> list[dict]:
    return json.loads(Path(path or Path(__file__).with_name("sources.json")).read_text("utf-8"))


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
        if _NOT_NEWS.search(title) or _NOT_NEWS_PATH.search(urlsplit(url).path):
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
        ))
    return articles


def _fetch(client: httpx.Client, source: dict) -> list[Article]:
    with client.stream("GET", source["url"]) as response:
        response.raise_for_status()
        body = bytearray()
        for chunk in response.iter_bytes():
            body += chunk
            if len(body) > MAX_BYTES:
                raise ValueError("feed is larger than the size limit")
    return parse_feed(bytes(body), source)


def fetch_all(sources: list[dict]) -> tuple[list[Article], list[dict]]:
    """Fetch every feed. One broken feed never stops the rest; its status says why."""
    with httpx.Client(timeout=20, follow_redirects=True, headers={"User-Agent": USER_AGENT}) as client:
        def one(source):
            try:
                found = _fetch(client, source)
                return found, {"outlet": source["outlet"], "url": source["url"], "ok": True, "count": len(found)}
            except Exception as error:  # noqa: BLE001 - any feed can fail in any way
                log.warning("Feed failed: %s: %s", source["url"], error)
                return [], {"outlet": source["outlet"], "url": source["url"], "ok": False,
                            "error": type(error).__name__}

        with ThreadPoolExecutor(max_workers=12) as pool:
            results = list(pool.map(one, sources))
    articles = {a.id: a for found, _ in results for a in found}
    return list(articles.values()), [status for _, status in results]
