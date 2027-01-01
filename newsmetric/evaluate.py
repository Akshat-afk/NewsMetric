"""Check the ranking against labelled events, so a change can be shown to help or hurt."""

import json
from pathlib import Path
from types import SimpleNamespace

import numpy as np

from .embed import embed
from .fields import FIELD_WEIGHTS, field_parts, field_total
from .scoring import score_event
from .topics import classify

REFERENCE = Path(__file__).with_name("data") / "reference_events.json"
FIELDS = REFERENCE.with_name("reference_fields.json")


def pair_accuracy(scores, labels) -> float:
    """Of all pairs where one event is labelled more important, how often the score agrees.
    0.5 is chance, 1.0 is perfect. Ties count half."""
    scores, labels = np.asarray(scores, float), np.asarray(labels, float)
    more = labels[:, None] > labels[None, :]
    gap = scores[:, None] - scores[None, :]
    return float((np.where(gap > 0, 1.0, np.where(gap == 0, 0.5, 0.0)))[more].mean())


def top_precision(scores, labels, k: int) -> float:
    """Share of the top k that are labelled significant (2) or major (3)."""
    order = np.argsort(-np.asarray(scores, float), kind="stable")[:k]
    return float((np.asarray(labels)[order] >= 2).mean())


def evaluate(path=None) -> dict:
    events = json.loads(Path(path or REFERENCE).read_text("utf-8"))["events"]
    results = []
    for event in events:
        articles = [SimpleNamespace(**a) for a in event["articles"]]
        vector = embed([f"{a.title}. {a.summary}" for a in articles]).mean(axis=0)
        topic = classify(vector, articles)
        results.append({"label": event["label"], "split": event["split"], "title": articles[0].title, "topic": topic,
                        "score": score_event(articles, topic), "outlets": len({a.outlet for a in articles})})
    report = {"rows": results}
    for split in ("tune", "held_out"):
        rows = [r for r in results if r["split"] == split]
        labels = [r["label"] for r in rows]
        totals = [r["score"].total for r in rows]
        report[split] = {
            "events": len(rows),
            "pair_accuracy": round(pair_accuracy(totals, labels), 3),
            "pair_accuracy_outlet_count_only": round(pair_accuracy([r["outlets"] for r in rows], labels), 3),
            "top_10_significant": top_precision(totals, labels, 10),
            "top_10_significant_outlet_count_only": top_precision([r["outlets"] for r in rows], labels, 10),
        }
    return report


def evaluate_fields() -> dict:
    """The same check within sport, culture, technology, science and business, against the world score and outlet counts."""
    rows = []
    for event in json.loads(FIELDS.read_text("utf-8"))["events"]:
        articles = [SimpleNamespace(**a) for a in event["articles"]]
        rows.append((event["split"], event["label"], field_total(field_parts(articles, event["topic"])[0], FIELD_WEIGHTS),
                     score_event(articles, event["topic"]).total, len({a.outlet for a in articles})))
    report = {}
    for split in ("tune", "held_out"):
        _, labels, field, world, outlets = zip(*(r for r in rows if r[0] == split))
        report[split] = {"events": len(labels), "pair_accuracy": round(pair_accuracy(field, labels), 3),
                         "pair_accuracy_world_score": round(pair_accuracy(world, labels), 3),
                         "pair_accuracy_outlet_count_only": round(pair_accuracy(outlets, labels), 3)}
    return report
