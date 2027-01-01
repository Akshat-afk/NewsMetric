"""The ranking improves itself, and has to prove it each time.

Main teacher: newsrooms. Hide every outlet of one world region, score each event from the rest, and ask whether
the score predicts what the hidden editors chose to cover. New examples arrive every day without any readers.
Second teacher: hindsight. Did a story still get reported 3 to 7 days later? It starts once enough days have been judged,
and then counts most. Readers teach too. Votes are about importance. Opens are compared only with stories of the same topic that were
skipped higher up, and never touch the world weights.

A new version replaces the current one only if it passes every gate in `judge`. See docs/PLAN.md.
"""

import json
import logging
import time
from collections import Counter, defaultdict
from functools import lru_cache
from pathlib import Path
from types import SimpleNamespace

import numpy as np

from .embed import embed
from .evaluate import pair_accuracy
from .fields import FIELD_TOPICS, field_parts, field_total
from .hindsight import examples as judged_examples
from .model import Model, starting_weights
from .scoring import damped, score_event
from .topics import classify

log = logging.getLogger(__name__)

MIN_EVENTS, MIN_PICKED_UP = 300, 60   # examples needed before a first attempt
MIN_TOPIC_PAIRS = 400                 # needed before a topic's weights may move
MAX_STEP, MIN_WEIGHT = 0.05, 0.02
REFERENCE_SLACK = 0.01
MIN_READER_PAIRS = 200
READER_SHARE = 0.3                    # most that reader opens can count when weights are fitted
HINDSIGHT_SHARE = 0.6                 # what lasting stories count for when weights are fitted, once there are enough
MIN_JUDGED, MIN_LASTED, MIN_JUDGED_DAYS = 400, 80, 7
LOCAL_SAMPLE = 3                      # regions checked for an event only one region covered
NEWEST_SHARE = 0.3                    # newest events, kept aside for the test
RESAMPLES = 300
# What newsrooms cannot teach away: they run plenty of guides and quizzes, and may tire of human harm.
PROTECTED = {"substance", "severity"}


# --- examples -----------------------------------------------------------------------------------------------

def build_examples(articles: list, vectors: np.ndarray, events: list[list[int]], topics: list[str]) -> list[dict]:
    """One row per event and hidden region: the parts seen without that region, and whether it covered the event."""
    regions_for = defaultdict(set)
    for a in articles:
        regions_for[a.topic].add(a.region)
    rows = []
    for members, topic in zip(events, topics):
        covered = {articles[i].region for i in members}
        possible = regions_for[""] | regions_for[topic]
        hidden = sorted(possible) if len(covered) > 1 else sorted(possible - covered)[:LOCAL_SAMPLE]
        event = min((articles[i] for i in members), key=lambda a: (a.published, a.id)).id
        newest = max(articles[i].published for i in members)
        for region in hidden:
            rest = [i for i in members if articles[i].region != region]
            if not rest:
                continue
            seen = [articles[i] for i in rest]
            parts = field_parts(seen, topic)[0] if topic in FIELD_TOPICS else score_event(seen, topic).parts
            centre = vectors[rest].mean(axis=0)
            rows.append({"event": event, "region": region, "topic": topic, "newest": newest, "picked_up": int(region in covered),
                         "parts": parts, "vector": centre / max(float(np.linalg.norm(centre)), 1e-9)})
    return rows


# --- scoring and comparing ----------------------------------------------------------------------------------

def _total(parts: dict, topic: str, model: Model) -> float:
    if topic in FIELD_TOPICS:
        return field_total(parts, model.weights[topic])
    weights = model.weights["world"]
    return 100 * sum(weights[k] * parts[k] for k in parts) / (3 * sum(weights[k] for k in parts))


def _with_pickup(parts: dict, vector, model: Model) -> dict:
    level = model.pickup(vector)
    if level is not None and "severity" in parts:  # the world rubric. Topics have their own parts
        level = damped(level, parts["severity"])
    return parts if level is None else {**parts, "pickup": level}


def _scores(rows: list[dict], model: Model) -> np.ndarray:
    return np.array([_total(_with_pickup(r["parts"], r["vector"], model), r["topic"], model) for r in rows])


def _strata(rows: list[dict]) -> list[tuple[np.ndarray, np.ndarray]]:
    """Positions of covered and not covered rows that can be compared: same hidden region, same topic."""
    groups = defaultdict(lambda: ([], []))
    for position, row in enumerate(rows):
        groups[row["region"], row["topic"]][1 - row["picked_up"]].append(position)
    return [(np.array(a), np.array(b)) for a, b in groups.values() if a and b]


def _pair_table(rows, strata, scores) -> tuple[np.ndarray, np.ndarray]:
    """For every covered row: how many comparable rows it beat, and how many there were."""
    wins, total = np.zeros(len(rows)), np.zeros(len(rows))
    for yes, no in strata:
        gap = scores[yes][:, None] - scores[no][None, :]
        wins[yes], total[yes] = (gap > 0).sum(axis=1) + 0.5 * (gap == 0).sum(axis=1), len(no)
    return wins, total


def newsroom_accuracy(rows: list[dict], model: Model) -> float:
    """How often an event the hidden region covered scores above one it did not. 0.5 is chance."""
    wins, total = _pair_table(rows, _strata(rows), _scores(rows, model))
    return float(wins.sum() / max(total.sum(), 1))


def compare(rows: list[dict], old: Model, new: Model, seed: int = 0) -> tuple[float, float, float]:
    """Gain in newsroom accuracy and its 95% interval. Resamples whole events, whose rows are not independent."""
    strata = _strata(rows)
    old_wins, total = _pair_table(rows, strata, _scores(rows, old))
    new_wins, _ = _pair_table(rows, strata, _scores(rows, new))
    names, event = np.unique([r["event"] for r in rows], return_inverse=True)
    gain, size = np.bincount(event, new_wins - old_wins, len(names)), np.bincount(event, total, len(names))
    drawn = np.random.default_rng(seed).multinomial(len(names), np.full(len(names), 1 / len(names)), RESAMPLES)
    spread = drawn @ gain / np.maximum(drawn @ size, 1)
    low, high = np.percentile(spread, [2.5, 97.5])
    return float(gain.sum() / max(size.sum(), 1)), float(low), float(high)


@lru_cache(maxsize=1)
def _reference() -> dict:
    """Rated events with everything that does not depend on the model worked out once."""
    data = Path(__file__).with_name("data")
    found = {}
    for name in ("events", "fields"):
        events = json.loads((data / f"reference_{name}.json").read_text("utf-8"))["events"]
        articles = [[SimpleNamespace(**a) for a in e["articles"]] for e in events]
        flat = embed([f"{a.title}. {a.summary[:200]}" for group in articles for a in group])
        rows, start = [], 0
        for event, group in zip(events, articles):
            centre = flat[start:start + len(group)].mean(axis=0)
            start += len(group)
            topic = classify(centre, group) if name == "events" else event["topic"]
            parts = score_event(group, topic).parts if name == "events" else field_parts(group, topic)[0]
            rows.append({"label": event["label"], "topic": topic, "parts": parts, "vector": centre})
        found[name] = rows
    return found


def reference_accuracy(model: Model) -> dict:
    """Agreement with the fixed ratings of world events and of events within topics."""
    from .scoring import TOPIC_FACTOR

    result = {}
    for name, rows in _reference().items():
        scores = []
        for r in rows:
            parts = _with_pickup(r["parts"], r["vector"], model)
            if name == "events":  # the world rubric for every topic, with its discount
                weights = model.weights["world"]
                total = 100 * sum(weights[k] * parts[k] for k in parts) / (3 * sum(weights[k] for k in parts))
                scores.append(total * TOPIC_FACTOR.get(r["topic"], 1))
            else:
                scores.append(_total(parts, r["topic"], model))
        result["world" if name == "events" else "topics"] = round(pair_accuracy(scores, [r["label"] for r in rows]), 4)
    return result


# --- readers ------------------------------------------------------------------------------------------------

def vote_agreement(votes: list[dict], model: Model) -> tuple[float | None, int]:
    """How often a story a reader wanted higher scores above one they wanted lower. One reader, one voice."""
    by_voter = defaultdict(lambda: ([], []))
    for vote in votes:
        parts = _with_pickup(vote["parts"], vote["vector"], model)
        weights = model.weights["world"]
        score = sum(weights[k] * parts[k] for k in parts) / sum(weights[k] for k in parts)
        by_voter[vote["voter"]][0 if vote["direction"] > 0 else 1].append(score)
    voices = [np.mean([(u > d) + 0.5 * (u == d) for u in up for d in down]) for up, down in by_voter.values() if up and down]
    return (float(np.mean(voices)) if voices else None), len(voices)


def open_agreement(pairs: list[dict], model: Model) -> tuple[float | None, int]:
    """How often the opened story scores above the skipped one, within a topic."""
    agreed = count = 0
    for pair in pairs:
        a, b = (_total(_with_pickup(pair[side]["parts"], pair[side]["vector"], model), pair["topic"], model)
                for side in ("opened", "skipped"))
        agreed += pair["count"] * ((a > b) + 0.5 * (a == b))
        count += pair["count"]
    return (agreed / count if count else None), count


# --- making a new version -----------------------------------------------------------------------------------

def _learn_instinct(rows: list[dict]) -> tuple[list, list]:
    """Which kinds of story hidden regions pick up, from meaning alone. Regions differ in how much they run."""
    from sklearn.linear_model import LogisticRegression

    regions = sorted({r["region"] for r in rows})
    vectors = np.array([r["vector"] for r in rows])
    where = np.array([[r["region"] == name for name in regions] for r in rows], dtype=float)
    fit = LogisticRegression(C=0.1, max_iter=2000).fit(np.hstack([vectors, where]), [r["picked_up"] for r in rows])
    instinct = fit.coef_[0][:vectors.shape[1]]
    _, first = np.unique([r["event"] for r in rows], return_index=True)
    scale = np.percentile(vectors[first] @ instinct, np.arange(101))
    return [round(float(x), 5) for x in instinct], [float(x) for x in np.maximum.accumulate(scale + np.arange(101) * 1e-9)]


def _fit_weights(keys: list[str], gaps: np.ndarray, importance: np.ndarray, start: dict, floor: dict) -> dict:
    """Move weights a little towards what the pairs say. `gaps` holds winner minus loser for each part."""
    from scipy.optimize import minimize

    first = np.array([start[k] for k in keys])
    first = first / first.sum()
    importance = importance / importance.sum()

    def loss(w):
        margin = 6 * gaps @ w / 3
        slope = -6 / 3 / (1 + np.exp(margin))
        value = importance @ np.logaddexp(0, -margin) + 2 * ((w - first) ** 2).sum()
        return value, (importance * slope) @ gaps + 4 * (w - first)

    limits = []
    for k, w in zip(keys, first):
        low = max(MIN_WEIGHT, w - MAX_STEP, min(w, floor[k]) if k in PROTECTED else 0)
        limits.append((min(low, w), w + MAX_STEP))
    fit = minimize(loss, first, jac=True, bounds=limits, method="SLSQP",
                   constraints={"type": "eq", "fun": lambda w: w.sum() - 1, "jac": lambda w: np.ones_like(w)})
    return {k: round(float(w), 4) for k, w in zip(keys, fit.x)} if fit.success else dict(start)


def propose(rows: list[dict], current: Model, opens: list[dict], seed: int = 0, judged: list[dict] = ()) -> Model:
    """A candidate fitted on `rows`. Weights are fitted on events the instinct was not learned from."""
    rng = np.random.default_rng(seed)
    names = np.unique([r["event"] for r in rows])
    half = set(rng.permutation(names)[:len(names) // 2].tolist())
    instinct, scale = _learn_instinct([r for r in rows if r["event"] in half])
    draft = Model(weights=current.weights, instinct=instinct, scale=scale)
    rest = [r for r in rows if r["event"] not in half]
    lessons = [*rest, *judged]  # a region never shares its name with a day, so the two are never compared with each other
    table = [_with_pickup(r["parts"], r["vector"], draft) for r in lessons]
    beginning, weights = starting_weights(), {k: dict(v) for k, v in current.weights.items()}
    for group in weights:
        mine = [i for i, r in enumerate(lessons) if (r["topic"] == group if group != "world" else r["topic"] not in FIELD_TOPICS)]
        keys = list(weights[group])
        levels = np.array([[table[i][k] for k in keys] for i in mine]) if mine else np.zeros((0, len(keys)))
        gaps, looked_back = [], []
        for yes, no in _strata([lessons[i] for i in mine]):
            pick = rng.integers(len(no), size=(len(yes), min(len(no), 40)))
            gaps.append((levels[yes][:, None, :] - levels[no[pick]]).reshape(-1, len(keys)))
            looked_back += [mine[yes[0]] >= len(rest)] * len(gaps[-1])
        gaps, looked_back = np.vstack(gaps) if gaps else np.zeros((0, len(keys))), np.array(looked_back, dtype=bool)
        if len(gaps) < MIN_TOPIC_PAIRS:
            continue
        share = 0 if looked_back.sum() < MIN_TOPIC_PAIRS else HINDSIGHT_SHARE if (~looked_back).any() else 1
        importance = np.where(looked_back, share / max(looked_back.sum(), 1), (1 - share) / max((~looked_back).sum(), 1))
        mine = [p for p in opens if p["topic"] == group]  # never true for "world"
        count = sum(p["count"] for p in mine)
        if group != "world" and count >= MIN_READER_PAIRS:
            sides = [[_with_pickup(p[s]["parts"], p[s]["vector"], draft) for s in ("opened", "skipped")] for p in mine]
            gaps = np.vstack([gaps, [[a[k] - b[k] for k in keys] for a, b in sides]])
            importance = np.concatenate([importance * (1 - READER_SHARE),
                                         [READER_SHARE * p["count"] / count for p in mine]])
        weights[group] = _fit_weights(keys, gaps, importance, weights[group], beginning[group])
    instinct, scale = _learn_instinct(rows)
    return Model(version=current.version + 1, weights=weights, instinct=instinct, scale=scale)


def judge(test: list[dict], current: Model, candidate: Model, votes: list[dict], opens: list[dict], judged: list[dict] = ()) -> dict:
    """Evidence for and against the candidate, with one line for each gate."""
    gain, low, high = compare(test, current, candidate)
    first, before, after = (reference_accuracy(m) for m in (Model(), current, candidate))
    gates = {"Predicts hidden newsrooms better": low > 0,
             "Agrees with the rated events": all(after[k] >= first[k] - REFERENCE_SLACK for k in first)}
    evidence = {"newsroom_before": round(newsroom_accuracy(test, current), 4),
                "newsroom_after": round(newsroom_accuracy(test, candidate), 4),
                "gain": round(gain, 4), "gain_low": round(low, 4), "gain_high": round(high, 4),
                "test_events": len({r["event"] for r in test}), "reference_before": before, "reference_after": after}
    if judged:
        gain, lasting_low, high = compare(judged, current, candidate)
        before, after = newsroom_accuracy(judged, current), newsroom_accuracy(judged, candidate)
        del gates["Predicts hidden newsrooms better"]
        gates["Clearly better at hidden newsrooms or at stories that last"] = low > 0 or lasting_low > 0
        gates["No worse at either"] = after >= before - REFERENCE_SLACK and evidence["newsroom_after"] >= evidence["newsroom_before"] - REFERENCE_SLACK
        evidence["lasting"] = {"stories": len(judged), "before": round(before, 4), "after": round(after, 4),
                               "gain_low": round(lasting_low, 4), "gain_high": round(high, 4)}
    old, voices = vote_agreement(votes, current)
    if voices >= 30:
        new, _ = vote_agreement(votes, candidate)
        gates["Agrees with readers' votes"] = new >= old - REFERENCE_SLACK
        evidence["votes"] = {"readers": voices, "before": round(old, 4), "after": round(new, 4)}
    old, count = open_agreement(opens, current)
    if count >= MIN_READER_PAIRS:
        new, _ = open_agreement(opens, candidate)
        gates["Agrees with what readers open"] = new >= old - REFERENCE_SLACK
        evidence["opens"] = {"comparisons": count, "before": round(old, 4), "after": round(new, 4)}
    return {"accepted": all(gates.values()), "gates": gates, "evidence": evidence}


def split_by_time(rows: list[dict]) -> tuple[list[dict], list[dict]]:
    """Older events to learn from, the newest to test on."""
    newest = {r["event"]: r["newest"] for r in rows}
    cut = np.quantile(list(newest.values()), 1 - NEWEST_SHARE)
    return [r for r in rows if r["newest"] <= cut], [r for r in rows if r["newest"] > cut]


def lasting_lessons(store, now: float) -> tuple[list[dict], list[dict]]:
    """Judged stories to learn from and, from later days, to test on. Both empty until there are enough."""
    rows = judged_examples(store.judged_stories(now))
    if (len(rows) < MIN_JUDGED or sum(r["picked_up"] for r in rows) < MIN_LASTED
            or len({r["region"] for r in rows}) < MIN_JUDGED_DAYS):
        return [], []
    train, test = split_by_time(rows)
    return (train, test) if sum(r["picked_up"] for r in test) >= 15 else ([], [])


def evolve(store, now: float | None = None) -> dict | None:
    """Try for a better version. Returns the record of the attempt, or None when there is too little to learn from."""
    now = now or time.time()
    rows = store.examples()
    picked_up = Counter(r["picked_up"] for r in rows)[1]
    if len({r["event"] for r in rows}) < MIN_EVENTS or picked_up < MIN_PICKED_UP:
        return None
    current, opens = store.model(), store.open_pairs()
    train, test = split_by_time(rows)
    if min(Counter(r["picked_up"] for r in train)[1], Counter(r["picked_up"] for r in test)[1]) < 15:
        return None
    shuffled = [opens[i] for i in np.random.default_rng(int(now)).permutation(len(opens))]
    half = len(opens) // 2  # what readers opened is split too: nothing that shaped the candidate may judge it
    judged_train, judged_test = lasting_lessons(store, now)
    candidate = propose(train, current, shuffled[:half], int(now), judged_train)
    verdict = judge(test, current, candidate, store.vote_examples(), shuffled[half:], judged_test)
    candidate.version, candidate.created_at = store.next_version(), now
    store.record_attempt(now, current, candidate, verdict)
    log.info("Version %d %s: newsroom accuracy %.3f, was %.3f", candidate.version,
             "accepted" if verdict["accepted"] else "rejected", verdict["evidence"]["newsroom_after"], verdict["evidence"]["newsroom_before"])
    return {"version": candidate.version, **verdict}
