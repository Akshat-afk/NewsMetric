"""Turn fetched articles into the ranked digest the web page shows."""

import logging
import re
import time
from collections import Counter

import numpy as np

from .embed import embed
from .events import WINDOW_HOURS, group_events, group_stories
from .feeds import fetch_all, load_sources
from .fields import score_field
from .interests import CATALOGUE, interests_in
from .learn import build_examples, evolve
from .model import Model
from .places import COUNTRY_NAMES, countries_in
from .scoring import NAMES, TOPIC_FACTOR, contributions, headline_strength, score_event
from .store import Store
from .topics import TOPICS, classify, learn_sections

log = logging.getLogger(__name__)
FRESH_HOURS = 24
HEADLINE_BONUS = 0.04  # larger values let one side's claim lead a story
MAX_STORIES = 80
EXTRA_PER_TOPIC, EXTRA_PER_INTEREST, EXTRA_PER_COUNTRY = 40, 8, 6
LEARN_EVERY = 24 * 3600
SETTLED = 6 * 3600   # an event this old has been picked up by most outlets that will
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


def trim(stories: list[dict]) -> list[dict]:
    """The world ranking, then the biggest stories of each topic, interest and country that did not make it.

    Few sport or science stories matter to the whole world on a given day, so a reader who follows
    a topic needs its own best stories, chosen by field score.
    """
    wanted, seen = {s["id"] for s in stories[:MAX_STORIES]}, Counter()
    for story in sorted(stories, key=lambda s: -s["field"]["score"]):
        room = [(("topic", story["topic"]), EXTRA_PER_TOPIC), *((("interest", i), EXTRA_PER_INTEREST) for i in story["interests"]),
                *((("country", c), EXTRA_PER_COUNTRY) for c in story["countries"])]
        if any(seen[label] < most for label, most in room):
            wanted.add(story["id"])
            seen.update(label for label, _ in room)
    return [s for s in stories if s["id"] in wanted]


def build_digest(articles: list, vectors: np.ndarray, old_story_ids: list, statuses: list[dict],
                 now: float, model: Model | None = None) -> tuple[dict, dict, dict]:
    """Return the digest, {article id: story id}, and what the learning loop needs to know."""
    model = model or Model()
    outlets_ok = sorted({s["outlet"] for s in statuses if s["ok"]})
    digest = {
        "generated_at": now, "article_count": len(articles), "stories": [],
        "outlets": outlets_ok,
        "outlets_failed": sorted({s["outlet"] for s in statuses if not s["ok"]} - set(outlets_ok)),
        "topics": {key: label for key, (label, _) in TOPICS.items()},
        "places": COUNTRY_NAMES, "interests": CATALOGUE, "world_count": 0, "version": model.version,
    }
    if not articles:
        return digest, {}, {"events": [], "topics": [], "parts": []}

    texts = [article_text(a) for a in articles]
    events = group_events(texts, vectors, np.array([a.published for a in articles]))
    groups = [[articles[i] for i in members] for members in events]
    centres = np.array([vectors[members].mean(axis=0) for members in events])
    sections = learn_sections(articles, vectors)
    topics = [classify(centre, group, sections) for centre, group in zip(centres, groups)]
    pickups = [model.pickup(centre) for centre in centres]
    weights = model.weights["world"]
    scores = [score_event(g, topic, pickup=p, weights=weights) for g, topic, p in zip(groups, topics, pickups)]
    places = [set().union(*(countries_in(texts[i]) for i in members)) for members in events]
    fresh = [max(a.published for a in group) >= now - FRESH_HOURS * 3600 for group in groups]
    order = sorted((i for i in range(len(events)) if fresh[i]), key=lambda i: -scores[i].total)

    story_ids, used = {}, set()
    stories, story_parts = [], []
    for story in group_stories(centres, places, order):
        main = story[0]
        others = {a.outlet for i in story[1:] for a in groups[i]}
        topic = topics[main]
        score = score_event(groups[main], topic, story_outlets=others, pickup=pickups[main], weights=weights)
        field = score_field(groups[main], topic, score, TOPIC_FACTOR.get(topic, 1), model.weights.get(topic), others, pickups[main], weights)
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
        points = contributions(score.parts, topic, weights)
        plain = {k: v for k, v in score.parts.items() if k != "pickup"}
        in_topic = {p["key"]: p["level"] for p in field["parts"] if p["key"] != "pickup"}
        story_parts.append((story_id, topic, plain, in_topic, centres[main]))
        stories.append({
            "id": story_id, "title": lead.title,
            "summary": lead.summary or max((a.summary for a in groups[main]), key=len),
            "topic": topic, "interests": interests_in(topic, groups[main]), "score": score.total, "field": field,
            "parts": [{"key": k, "name": NAMES[k], "level": score.parts[k], "points": points[k],
                       "reason": score.reasons[k]} for k in NAMES if k in score.parts],
            "countries": score.countries, "touches": score.touches, "outlet_count": len(seen | others),
            "sources": sources[:MAX_SOURCES], "related": related,
            "regions": len({a.region for a in groups[main]}),
            "first": min(a.published for a in groups[main]), "updated": max(a.published for a in groups[main]),
        })
    stories.sort(key=lambda s: -s["score"])
    digest["stories"] = trim(stories)
    digest["world_count"] = min(len(stories), MAX_STORIES)
    kept = {s["id"] for s in digest["stories"]}
    return digest, story_ids, {"events": events, "topics": topics, "parts": [p for p in story_parts if p[0] in kept]}


def learn(store: Store, articles: list, vectors: np.ndarray, notes: dict, now: float) -> bool:
    """Save today's examples and try for a better version. True when a new version went live. Never stops a refresh."""
    try:
        settled = [(e, t) for e, t in zip(notes["events"], notes["topics"]) if max(articles[i].published for i in e) < now - SETTLED]
        if settled:
            store.add_examples(build_examples(articles, vectors, *map(list, zip(*settled))), now)
        attempt = evolve(store, now)
        return bool(attempt and attempt["accepted"])
    except Exception:  # noqa: BLE001 - yesterday's ranking is better than no news
        log.exception("Learning failed. The current version stays.")
        return False


def refresh(store: Store, sources: list[dict] | None = None) -> dict:
    """Fetch, group, score and save. Keeps the last digest if every feed fails."""
    started = time.time()
    memory = store.feed_memory()
    found, statuses = fetch_all(sources or load_sources(), memory)
    if not any(s["ok"] for s in statuses):
        raise RuntimeError("No feed could be reached. The previous digest was kept.")
    store.save_feed_memory(memory)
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
    digest, story_ids, notes = build_digest(articles, matrix, old_ids, statuses, now, store.model())
    if now - store.last_attempt_at() >= LEARN_EVERY and learn(store, articles, matrix, notes, now):
        digest, story_ids, notes = build_digest(articles, matrix, old_ids, statuses, now, store.model())
    store.save_digest(digest, story_ids, drop_before=now - 2 * WINDOW_HOURS * 3600)
    store.save_story_parts(notes["parts"], now)
    log.info("Ranked %d stories from %d articles in %.1fs", len(digest["stories"]), len(articles), time.time() - started)
    return digest
