"""What changed in a story, and when the app learned it.

A reader who comes back wants "deaths reported rose from 42 to 65", not the same headline again. Every change is saved
with a time, so the page can pick out the ones this reader has not seen. The page does that itself: the site never
learns when anyone visited.
"""

import re

from .scoring import _CONFLICT, _common, agreed_toll

KEEP_PER_STORY = 12
_TALK = re.compile(r"\?|^(?:why|how|what|opinion|analysis)\b", re.I)  # comment on a story is not a change in it
RISE, MIN_RISE = 1.1, 2   # a smaller step is outlets disagreeing, not news
GROWTH = 1.5          # coverage is worth a line when it grows by half
MIN_OUTLETS = 4
SETTLING = 3 * 3600   # events this close to a story's start are part of how it began


def _rose(old: int, new: int) -> bool:
    return new >= old + MIN_RISE and new > RISE * old


def toll_timeline(articles: list) -> list[tuple[float, int]]:
    """(time, deaths) each time the agreed toll went up, judged from what had been published by then.

    Empty for a war: the next figure there is usually another attack, not the same one getting worse.
    """
    steps: list[tuple[float, int]] = []
    reports = sorted((a for a in articles if agreed_toll([a])[0]), key=lambda a: a.published)
    for n, article in enumerate(reports, 1):
        toll, _, support = agreed_toll(reports[:n])
        if not steps or (_rose(steps[-1][1], toll) and support >= 2):
            steps.append((article.published, toll))
    return [] if _common(_CONFLICT, [f"{a.title}. {a.summary}" for a in articles], 0.25) else steps


def observe(main: list, others: list[tuple[list, object]], outlets: int, story_id: str, old_ids: dict, title: str) -> dict:
    """What this refresh saw of one story. `others` holds (articles, lead article) for each related event."""
    start = min(a.published for a in main)
    events = []
    for articles, lead in others:
        first = min(articles, key=lambda a: (a.published, a.id))
        if len({a.outlet for a in articles}) < 2 or lead.title == title or _TALK.search(lead.title):
            continue  # one outlet's side story is not a development
        if first.published > start + SETTLING and not any(old_ids.get(a.id) == story_id for a in articles):
            events.append({"at": first.published, "text": lead.title, "outlet": lead.outlet, "url": lead.url})
    return {"tolls": toll_timeline(main), "outlets": outlets, "events": events}


def update(history: list[dict], seen: dict, now: float) -> list[dict]:
    """New lines for a story's history. The first time a story is met, its past is filled in from the articles' own times."""
    fresh = not history
    new = []
    worst = max((h["value"] for h in history if h["kind"] == "deaths"), default=0)
    for at, toll in seen["tolls"] if fresh else seen["tolls"][-1:]:
        if not worst or _rose(worst, toll):
            new.append({"at": at if fresh else now, "kind": "deaths", "value": toll})
            worst = toll
    known = {h.get("url") for h in history}
    new += [{"at": e["at"] if fresh else now, "kind": "event", **{k: e[k] for k in ("text", "outlet", "url")}}
            for e in seen["events"] if e["url"] not in known]
    widest = max((h["value"] for h in history if h["kind"] == "outlets"), default=0)
    if not widest or (seen["outlets"] >= MIN_OUTLETS and seen["outlets"] >= GROWTH * widest):
        new.append({"at": now, "kind": "outlets", "value": seen["outlets"]})
    return sorted(new, key=lambda h: h["at"])
