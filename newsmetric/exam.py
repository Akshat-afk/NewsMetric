"""An exam the app does not write itself: did our top 20 hold the events that Wikipedia's editors listed that day?

Volunteers write Wikipedia's page of current events by hand. They are a second opinion, not the truth. The app saves the
top 20 it showed last on each day, and compares it with that day's page until two days later, when the page has settled.
Days on which the app did not rank are never filled in.

Wikimedia asks every automated reader to say how its operator can be reached, and not to pose as a browser. So nothing is
read until NEWSMETRIC_CONTACT holds an email address or a web page that the operator chose to share with them. Wikipedia's text is under CC BY-SA 4.0, and the page links to it.
"""

import calendar
import logging
import os
import re
import time

import httpx
import numpy as np

from .embed import embed
from .text import clean_text

log = logging.getLogger(__name__)

DAY = 86400
TOP = 20
SAME = 0.65          # closeness of meaning that counts as the same event
SETTLED_AFTER = 2 * DAY
EVERY = 3 * 3600
GIVE_UP = 7 * DAY
PAGE = "https://en.wikipedia.org/wiki/Portal:Current_events/{}"
SOURCE = "https://en.wikipedia.org/w/rest.php/v1/page/Portal%3ACurrent_events%2F{}"

_LINK = re.compile(r"\[\[(?:[^\]|]*\|)?([^\]]*)\]\]")
_SOURCE = re.compile(r"\(?\[https?://[^\s\]]+(?:\s[^\]]*)?\]\)?")
_HIDDEN = re.compile(r"<!--.*?-->|<ref.*?(?:/>|</ref>)|\{\{[^{}]*\}\}", re.S)


def page_name(day: str) -> str:
    at = time.strptime(day, "%Y-%m-%d")
    return f"{at.tm_year}_{calendar.month_name[at.tm_mon]}_{at.tm_mday}"


def events_in(text: str) -> list[dict]:
    """The events on a page: the lines that cite a source. Lines without one are headings."""
    found, heading = [], ""
    for line in _HIDDEN.sub("", text).splitlines():
        line = line.strip()
        if title := re.match(r"^;?\s*'''(.+?)'''", line):
            heading = clean_text(_LINK.sub(r"\1", title[1]))
        elif line.startswith("*") and _SOURCE.search(line):
            words = clean_text(_LINK.sub(r"\1", _SOURCE.sub("", line.lstrip("* "))).replace("''", ""))
            if len(words) > 30:
                found.append({"text": words, "category": heading})
    return found


def match(events: list[dict], titles: list[str]) -> list[int | None]:
    """For each event the position of the headline about it, or None."""
    if not events or not titles:
        return [None] * len(events)
    normal = lambda m: m / np.linalg.norm(m, axis=1, keepdims=True)  # noqa: E731
    close = normal(embed([e["text"] for e in events])) @ normal(embed(titles)).T
    return [int(row.argmax()) if row.max() >= SAME else None for row in close]


def mark(day: str, events: list[dict], store) -> dict:
    """Our result for a day, and that of any front page someone copied in by hand."""
    page = [s["title"] for s in store.front_page(day)]
    everything = store.titles_of_day(day)
    top, anywhere = match(events, page), match(events, everything)
    rows = [{**e, "rank": None if t is None else t + 1, "headline": page[t] if t is not None else everything[a] if a is not None else None,
             "in_app": t is not None or a is not None} for e, t, a in zip(events, top, anywhere)]
    others = {name: {"hits": sum(m is not None for m in match(events, titles[:TOP])), "of": len(titles[:TOP])} for name, titles in store.rivals(day).items()}
    return {"total": len(events), "hits": sum(r["rank"] is not None for r in rows), "in_app": sum(r["in_app"] for r in rows),
            "events": rows, "rivals": others, "page": PAGE.format(page_name(day))}


def contact() -> str:
    return os.environ.get("NEWSMETRIC_CONTACT", "").strip()


def _fetch(day: str) -> str | None:
    answer = httpx.get(SOURCE.format(page_name(day)), headers={"User-Agent": f"NewsMetric-bot/0.1 ({contact()})"}, timeout=20, follow_redirects=True)
    if answer.status_code == 404:
        return None
    answer.raise_for_status()
    return answer.json()["source"]


def hold_exams(store, now: float, fetch=None, every: float = EVERY) -> int:
    """Mark the days that are not settled yet. Returns how many were marked. Never stops a refresh."""
    if fetch is None:
        if not contact():
            return 0
        fetch = _fetch
    marked, past = 0, {e["day"]: e for e in store.exams()}
    for day in store.front_page_days():
        begin = calendar.timegm(time.strptime(day, "%Y-%m-%d"))
        known = past.get(day)
        final = now >= begin + DAY + SETTLED_AFTER
        if (known and (known["final"] or (now - known["at"] < every and not final))) or now > begin + DAY + GIVE_UP:
            continue
        try:
            text = fetch(day)
            events = events_in(text or "")
            if events:
                store.save_exam(day, mark(day, events, store), final, now)
                marked += 1
        except Exception:  # noqa: BLE001 - try again at the next refresh
            log.exception("The exam for %s could not be held", day)
    return marked


def results(exams: list[dict]) -> dict:
    """Totals over the settled days, and every day with its events, newest first."""
    settled = [e for e in exams if e["final"]]
    total = sum(e["total"] for e in settled)
    return {"days": exams, "settled": len(settled), "events": total, "hits": sum(e["hits"] for e in settled), "in_app": sum(e["in_app"] for e in settled)}
