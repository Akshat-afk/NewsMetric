"""Turn fetched articles into the ranked digest the web page shows."""

import logging
import re
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from functools import partial
from hashlib import sha256
from itertools import count

import numpy as np

from .blindspots import FEW_REPORTS, blind_spot, drop_side_stories, grave
from .claims import FEW, find_claims, hand_check
from .copies import count_reports
from .embed import embed
from .events import WINDOW_HOURS, group_events, group_stories, story_closeness
from .exam import TOP as EXAM_TOP
from .exam import hold_exams
from .feeds import fetch_all, is_news, load_sources, permitted, public_mode
from .fields import FIELD_TOPICS, score_field
from .hindsight import judge_days
from .interests import CATALOGUE, interests_in
from .learn import build_examples, evolve
from .memory import KEEP_PER_STORY, observe, update
from .model import Model
from .outside import enabled as gdelt_enabled
from .outside import keep_up
from .places import COUNTRY_NAMES, countries_in
from .scoring import NAMES, TOPIC_FACTOR, agreed_toll, contributions, death_toll, headline_strength, score_event
from .store import Store
from .topics import TOPICS, classify, learn_sections
from .translate import LANGUAGES, enabled, translate_articles

log = logging.getLogger(__name__)
FRESH_HOURS = 24
HEADLINE_BONUS = 0.04  # larger values let one side's claim lead a story
MAX_STORIES = 80
MAX_UNDER_REPORTED = 12
EXTRA_PER_TOPIC, EXTRA_PER_INTEREST, EXTRA_PER_COUNTRY = 40, 8, 6
LEARN_EVERY = 24 * 3600
SETTLED = 6 * 3600   # an event this old has been picked up by most outlets that will
MAX_SOURCES = 15
_WEAK_LEAD = re.compile(r"\?|\blive\b|\blatest\b|updates|what to know|what we know|explained|highlights|^why |^how |^here|^['\"‘“]", re.I)


def _derived_id(article_id: str, n: int) -> str:
    return sha256(f"{article_id}/{n}".encode()).hexdigest()[:16]


def article_text(article) -> str:
    return f"{article.title}. {article.summary[:200]}"


def pick_lead(members: list[int], articles: list, vectors: np.ndarray, now: float, toll: int = 0) -> int:
    """The most typical headline that works alone: not a question, live blog or quote, and not a translation if it can be helped.

    A headline with another death toll than `toll` steps back: it is out of date or about something else. Age is only a tie-breaker. On day two of a big story the fresh headlines are mostly reactions to it.
    """
    block = vectors[members]
    closeness = block @ block.mean(axis=0)
    penalty = np.array([0.5 * (articles[i].lang != "en") + 0.15 * bool(_WEAK_LEAD.search(articles[i].title)) + 0.05 * (not articles[i].summary)
                        + 0.06 * (articles[i].published < now - FRESH_HOURS * 3600)
                        for i in members])
    if toll:
        tolls = [death_toll(articles[i].title)[0] for i in members]
        penalty = penalty + np.array([0.12 * (n > 0 and abs(n - toll) > max(1, 0.1 * toll)) for n in tolls])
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
        "places": COUNTRY_NAMES, "interests": CATALOGUE, "world_count": 0, "under_reported": [], "under_reported_ready": False, "version": model.version,
    }
    if not articles:
        return digest, {}, {"events": [], "topics": [], "parts": [], "stories": [], "learnt_from": {}, "observed": {}, "candidates": []}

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
    # Grave news that few noticed stays available for the whole window, because nobody will repeat it.
    order += [i for i in range(len(events)) if not fresh[i] and len({a.outlet for a in groups[i]}) <= FEW_REPORTS
              and grave(groups[i][0].title, groups[i])]

    story_ids, used = {}, set()
    stories, story_parts, observed = [], [], {}
    known = {a.id: old for a, old in zip(articles, old_story_ids)}
    event_texts = [" ".join(texts[i] for i in members[:12]) for members in events]
    mains = []
    for story in group_stories(centres, event_texts, places, order):
        main = story[0]
        others = [a for i in story[1:] for a in groups[i]]
        topic = topics[main]
        score = score_event(groups[main], topic, related=others, pickup=pickups[main], weights=weights)
        field = score_field(groups[main], topic, score, TOPIC_FACTOR.get(topic, 1), model.weights.get(topic), others, pickups[main], weights)
        # The headline comes from the whole story, so a side event cannot stand in for it.
        lead = articles[pick_lead([m for i in story for m in events[i]], articles, vectors, now, agreed_toll(groups[main])[0])]

        # Keep the id a story already had, so votes and open panels survive a refresh.
        previous = Counter(old_story_ids[m] for i in story for m in events[i] if old_story_ids[m])
        story_id = next((s for s, _ in previous.most_common() if s not in used), None)
        if story_id is None:
            own = [a.id for a in sorted(groups[main], key=lambda a: (a.published, a.id))]
            # A report that left its story may find that the story still goes by the report's own id.
            story_id = next((i for i in own if i not in used), None) or next(i for i in map(partial(_derived_id, own[0]), count(1)) if i not in used)
        used.add(story_id)
        story_ids.update({a.id: story_id for i in story for a in groups[i]})

        def source(a):
            return {"outlet": a.outlet, "title": a.title, "url": a.url, "published": a.published,
                    **({"language": LANGUAGES[a.lang]} if a.lang != "en" else {})}

        sources, seen = [], set()
        for a in [lead, *sorted(groups[main], key=lambda a: -a.published)]:
            if a.outlet not in seen:
                seen.add(a.outlet)
                sources.append(source(a))
        related, joined = [], []
        for i in story[1:6]:
            a = articles[pick_lead(events[i], articles, vectors, now)]
            joined.append((groups[i], a))
            if a.id == lead.id:
                continue
            related.append(source(a))
        reports = count_reports([*groups[main], *others])
        mains.append(main)
        outlet_count = len(seen | {a.outlet for a in others})
        observed[story_id] = observe(groups[main], joined, outlet_count, story_id, known, lead.title)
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
            "countries": score.countries, "touches": score.touches, "outlet_count": outlet_count,
            "report_count": reports, "blind_spot": blind_spot(lead.title, groups[main], reports, now),
            "sources": sources[:MAX_SOURCES], "related": related,
            "regions": len({a.region for a in groups[main]}),
            "first": min(a.published for a in groups[main]), "updated": max(a.published for a in groups[main]),
        })
    drop_side_stories(stories, story_closeness(centres, event_texts)[np.ix_(mains, mains)])
    candidates = [(s, groups[main]) for s, main in zip(stories, mains) if s["blind_spot"]]
    old = {s["id"] for s, main in zip(stories, mains) if not fresh[main]}
    stories = sorted((s for s in stories if s["id"] not in old), key=lambda s: -s["score"])
    digest["stories"] = trim(stories)
    digest["world_count"] = min(len(stories), MAX_STORIES)
    severity = lambda s: next(p["level"] for p in s["parts"] if p["key"] == "severity")  # noqa: E731
    candidates.sort(key=lambda c: (-severity(c[0]), c[0]["report_count"], c[0]["id"]))
    kept = {s["id"] for s in digest["stories"]}
    return digest, story_ids, {"events": events, "topics": topics, "parts": [p for p in story_parts if p[0] in kept],
                               "learnt_from": {i: (inside if topic in FIELD_TOPICS else plain, v) for i, topic, plain, inside, v in story_parts},
                               "stories": stories, "observed": observed, "candidates": candidates}


def remember(store: Store, digest: dict, observed: dict, now: float) -> None:
    """Add what changed to each story's history, and put the newest lines in the digest."""
    past, rows = store.developments(), []
    for story, seen in observed.items():
        new = update(past.get(story, []), seen, now)
        rows += [(story, line) for line in new]
        past.setdefault(story, []).extend(new)
    store.add_developments(rows, now)
    for story in digest["stories"]:
        story["developments"] = past[story["id"]][-KEEP_PER_STORY:]


def under_reported(store: Store, digest: dict, candidates: list, now: float) -> None:
    """Save the claims that hold, and put them in the digest only once enough earlier ones were confirmed by hand."""
    if not gdelt_enabled():
        return  # without the rest of the world the answer is always "cannot tell"
    try:
        claims, how = find_claims(store, candidates, now)
        store.save_claims(claims, now)
        log.info("Under-reported: %d of %d candidates hold. %s", how["answers"][FEW], sum(how["answers"].values()), how["why_not"])
        if hand_check(store.claims())["passed"]:
            digest["under_reported_ready"], digest["under_reported"] = True, claims[:MAX_UNDER_REPORTED]
    except Exception:  # noqa: BLE001 - the ranking does not depend on it
        log.exception("The check for under-reported news failed")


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


def in_english(store: Store, found: list, now: float) -> tuple[list, set]:
    """Foreign articles with English titles, and the languages that failed. Only new articles are translated."""
    known, ready, waiting, failed = store.translations(), [], {}, set()
    for a in found:
        if a.id in known and known[a.id][0] == a.title:
            if known[a.id][1]:
                ready.append(replace(a, title=known[a.id][1], summary=known[a.id][2]))
        else:
            waiting.setdefault(a.lang, []).append(a)

    def work(item):
        language, articles = item
        try:
            return translate_articles(articles, language)
        except Exception:  # noqa: BLE001 - no connection for the download, or a broken file
            log.exception("%s could not be translated. Its outlets are left out this time.", LANGUAGES[language])
            failed.add(language)
            return []

    with ThreadPoolExecutor(max_workers=3) as pool:
        for (language, articles), done in zip(waiting.items(), pool.map(work, waiting.items())):
            rows = [(a, title if title and is_news(title) else "", summary) for a, (title, summary) in zip(articles, done)]
            store.save_translations([(a.id, a.title, title, summary) for a, title, summary in rows], now)
            ready += [replace(a, title=title, summary=summary) for a, title, summary in rows if title]
            if rows:
                log.info("%s: kept %d of %d new headlines", LANGUAGES[language], sum(bool(t) for _, t, _ in rows), len(rows))
    return ready, failed


def refresh(store: Store, sources: list[dict] | None = None) -> dict:
    """Fetch, translate, group, score and save. Keeps the last digest if every feed fails."""
    started = time.time()
    memory, on = store.feed_memory(), enabled()
    sources = [s for s in permitted(sources or load_sources()) if s.get("lang", "en") in {"en", *on}]
    found, statuses = fetch_all(sources, memory)
    if not any(s["ok"] for s in statuses):
        raise RuntimeError("No feed could be reached. The previous digest was kept.")
    store.add_articles([a for a in found if a.lang == "en"])
    foreign = [a for a in found if a.lang != "en"]
    if foreign:
        if store.digest_stamp() is None:  # a first visitor should not wait for the translations
            _rank(store, statuses, started)
        ready, failed = in_english(store, foreign, time.time())
        store.add_articles(ready)
        for source in sources:
            if source.get("lang") in failed:
                memory.pop(source["url"], None)  # or the feed would say "nothing new" next time
    store.save_feed_memory(memory)
    if gdelt_enabled():
        keep_up(store, time.time())
    digest = _rank(store, statuses, started)
    hold_exams(store, time.time())
    return digest


def _rank(store: Store, statuses: list[dict], started: float) -> dict:
    now = time.time()
    articles, vectors, old_ids = store.recent(now - WINDOW_HOURS * 3600)
    if public_mode():  # articles saved before the switch was set
        shown = {s["outlet"] for s in permitted(load_sources())}
        kept = [i for i, a in enumerate(articles) if a.outlet in shown]
        articles, vectors, old_ids = ([rows[i] for i in kept] for rows in (articles, vectors, old_ids))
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
    remember(store, digest, notes["observed"], now)
    under_reported(store, digest, notes["candidates"], now)
    store.save_digest(digest, story_ids, drop_before=now - 2 * WINDOW_HOURS * 3600)
    store.save_story_parts(notes["parts"], now)
    store.save_story_day(notes["stories"], notes["learnt_from"], digest["version"], now)
    store.save_front_page(time.strftime("%Y-%m-%d", time.gmtime(now)),
                          [{"id": s["id"], "title": s["title"], "score": s["score"]} for s in digest["stories"][:EXAM_TOP]], now)
    if judged := judge_days(store, now):
        log.info("Looked back at %d day(s) to see which stories lasted", judged)
    log.info("Ranked %d stories from %d articles in %.1fs", len(digest["stories"]), len(articles), time.time() - started)
    return digest
