"""Turn fetched articles into the ranked digest the web page shows."""

import logging
import re
import time
from collections import Counter

import numpy as np

from .embed import embed
from .events import WINDOW_HOURS, group_events, group_stories
from .feeds import fetch_all, load_sources
from .places import countries_in
from .scoring import NAMES, contributions, headline_strength, score_event
from .store import Store
from .topics import TOPICS, classify

log = logging.getLogger(__name__)
FRESH_HOURS = 24
HEADLINE_BONUS = 0.04  # larger values let one side's claim lead a story
MAX_STORIES = 80
MAX_SOURCES = 15
_WEAK_LEAD = re.compile(r"\?|\blive\b|\blatest\b|updates|what to know|what we know|explained|highlights|^why |^how |^here|^['\"‘“]", re.I)


def article_text(article) -> str:
    return f"{article.title}. {article.summary[:200]}"


def pick_lead(members: list[int], articles: list, vectors: np.ndarray, now: float) -> int:
    """The most typical headline that works alone: not a question, live blog or quote.

    Age is only a tie-breaker. On day two of a big story the fresh headlines are mostly reactions to it.
    """
    block = vectors[members]
    closeness = block @ block.mean(axis=0)
    penalty = np.array([0.15 * bool(_WEAK_LEAD.search(articles[i].title)) + 0.05 * (not articles[i].summary)
                        + 0.06 * (articles[i].published < now - FRESH_HOURS * 3600)
                        for i in members])
    plain = np.array([HEADLINE_BONUS * headline_strength(articles[i].title) for i in members])
    return members[int(np.argmax(closeness - penalty + plain))]


def build_digest(articles: list, vectors: np.ndarray, old_story_ids: list, statuses: list[dict],
                 now: float) -> tuple[dict, dict]:
    """Return the digest and {article id: story id}."""
    outlets_ok = sorted({s["outlet"] for s in statuses if s["ok"]})
    digest = {
        "generated_at": now, "article_count": len(articles), "stories": [],
        "outlets": outlets_ok,
        "outlets_failed": sorted({s["outlet"] for s in statuses if not s["ok"]} - set(outlets_ok)),
        "topics": {key: label for key, (label, _) in TOPICS.items()},
    }
    if not articles:
        return digest, {}

    texts = [article_text(a) for a in articles]
    events = group_events(texts, vectors, np.array([a.published for a in articles]))
    groups = [[articles[i] for i in members] for members in events]
    centres = np.array([vectors[members].mean(axis=0) for members in events])
    topics = [classify(centre, group) for centre, group in zip(centres, groups)]
    scores = [score_event(group, topic) for group, topic in zip(groups, topics)]
    places = [set().union(*(countries_in(texts[i]) for i in members)) for members in events]
    fresh = [max(a.published for a in group) >= now - FRESH_HOURS * 3600 for group in groups]
    order = sorted((i for i in range(len(events)) if fresh[i]), key=lambda i: -scores[i].total)

    story_ids, used = {}, set()
    stories = []
    for story in group_stories(centres, places, order):
        main = story[0]
        others = {a.outlet for i in story[1:] for a in groups[i]}
        score = score_event(groups[main], topics[main], story_outlets=others)
        # The headline comes from the whole story, so a side event cannot stand in for it.
        lead = articles[pick_lead([m for i in story for m in events[i]], articles, vectors, now)]

        # Keep the id a story already had, so votes and open panels survive a refresh.
        previous = Counter(old_story_ids[m] for i in story for m in events[i] if old_story_ids[m])
        story_id = next((s for s, _ in previous.most_common() if s not in used), None)
        if story_id is None:
            story_id = min(groups[main], key=lambda a: (a.published, a.id)).id
            if story_id in used:
                story_id = max(groups[main], key=lambda a: a.published).id
        used.add(story_id)
        story_ids.update({a.id: story_id for i in story for a in groups[i]})

        sources, seen = [], set()
        for a in [lead, *sorted(groups[main], key=lambda a: -a.published)]:
            if a.outlet not in seen:
                seen.add(a.outlet)
                sources.append({"outlet": a.outlet, "title": a.title, "url": a.url, "published": a.published})
        related = []
        for i in story[1:6]:
            a = articles[pick_lead(events[i], articles, vectors, now)]
            if a.id == lead.id:
                continue
            related.append({"outlet": a.outlet, "title": a.title, "url": a.url})
        points = contributions(score.parts, topics[main])
        stories.append({
            "id": story_id, "title": lead.title,
            "summary": lead.summary or max((a.summary for a in groups[main]), key=len),
            "topic": topics[main], "score": score.total,
            "parts": [{"key": k, "name": NAMES[k], "level": score.parts[k], "points": points[k],
                       "reason": score.reasons[k]} for k in NAMES],
            "countries": score.countries, "outlet_count": len(seen | others),
            "sources": sources[:MAX_SOURCES], "related": related,
            "updated": max(a.published for a in groups[main]),
        })
    stories.sort(key=lambda s: -s["score"])
    digest["stories"] = stories[:MAX_STORIES]
    return digest, story_ids


def refresh(store: Store, sources: list[dict] | None = None) -> dict:
    """Fetch, group, score and save. Keeps the last digest if every feed fails."""
    started = time.time()
    found, statuses = fetch_all(sources or load_sources())
    if not any(s["ok"] for s in statuses):
        raise RuntimeError("No feed could be reached. The previous digest was kept.")
    store.add_articles(found)
    now = time.time()
    articles, vectors, old_ids = store.recent(now - WINDOW_HOURS * 3600)
    missing = [i for i, v in enumerate(vectors) if v is None]
    if missing:
        new = embed([article_text(articles[i]) for i in missing])
        for i, vector in zip(missing, new):
            vectors[i] = vector
        store.save_vectors((articles[i].id, vectors[i]) for i in missing)
    matrix = np.array(vectors) if vectors else np.zeros((0, 384), dtype=np.float32)
    digest, story_ids = build_digest(articles, matrix, old_ids, statuses, now)
    store.save_digest(digest, story_ids, drop_before=now - 2 * WINDOW_HOURS * 3600)
    log.info("Ranked %d stories from %d articles in %.1fs", len(digest["stories"]), len(articles), time.time() - started)
    return digest
