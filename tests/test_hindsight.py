"""Looking back a week later must be fair: fixed rules, no guesses for days the app was off, bad results shown too."""

import time

import numpy as np
import pytest

from newsmetric import hindsight, learn
from newsmetric.feeds import Article
from newsmetric.model import Model
from newsmetric.store import Store
from test_learn import examples

DAY = 86400
START = hindsight.start_of("2027-01-01")


def save(store, day, scores):
    """Stories s0, s1 ... with these scores, saved on a day counted from 1 January."""
    stories = [{"id": f"s{n}", "title": f"Story {n}", "topic": "world", "score": score, "field": {"score": score},
                "outlet_count": 1, "report_count": 1, "regions": 1} for n, score in enumerate(scores)]
    store.save_story_day(stories, {s["id"]: ({"severity": 1.0}, np.ones(384)) for s in stories}, 1, START + day * DAY + 60)


def publish(store, story, day, *outlets):
    found = [Article(f"{story}{day}{o}", f"https://example.com/{story}{day}{o}", "A later report", "", o, "Europe", "", START + day * DAY + 99) for o in outlets]
    store.add_articles(found)
    with store._db() as db:
        db.executemany("UPDATE articles SET story_id = ? WHERE id = ?", [(story, a.id) for a in found])


@pytest.fixture
def store(tmp_path):
    return Store(str(tmp_path / "x.db"))


def test_a_story_lasts_only_if_two_outlets_return_in_the_right_days(store):
    for day in range(8):
        save(store, day, [90, 80, 70, 60])
    publish(store, "s0", 4, "BBC", "DW")
    publish(store, "s1", 4, "BBC")         # one outlet
    publish(store, "s2", 1, "BBC", "DW")   # too soon to count
    publish(store, "s3", 8, "BBC", "DW")   # too late
    assert hindsight.judge_days(store, START + 8 * DAY - 1) == 0
    assert hindsight.judge_days(store, START + 8 * DAY) == 1
    assert {title: later for _, title, _, _, later in store.judged_scores()} == {"Story 0": 2, "Story 1": 1, "Story 2": 0, "Story 3": 0}
    assert hindsight.judge_days(store, START + 8 * DAY) == 0  # settled once


def test_days_the_app_was_off_are_not_judged(store):
    save(store, 0, [90])
    save(store, 8, [90])
    assert hindsight.judge_days(store, START + 9 * DAY) == 0
    assert store.judged_scores() == [] and store.unjudged_days() == ["2027-01-09"]


def test_articles_moved_to_the_archive_still_count(store):
    for day in range(8):
        save(store, day, [90])
    publish(store, "s0", 4, "BBC", "DW")
    store.save_digest({"generated_at": START + 8 * DAY}, {}, drop_before=START + 6 * DAY)
    hindsight.judge_days(store, START + 8 * DAY)
    assert store.judged_scores()[0][-1] == 2


def test_the_record_compares_with_a_simple_rival_and_names_what_was_missed():
    rows = [("2027-01-01", f"Story {n:02}", 100 - n, n, 5 if n in (0, 1, 25) else 0) for n in range(30)]
    record = hindsight.track_record(rows)
    assert (record["top"], record["most_outlets"], record["all"], record["judged"]) == (2, 1, 1.0, 1)
    assert record["days"][0]["missed"] == "Story 25"
    assert hindsight.track_record([])["days"] == []


def judged(seed, planted):
    rng, rows = np.random.default_rng(seed), []
    for day in range(14):
        for n in range(60):
            keys = [k for k in Model().weights["world"] if k != "pickup"]
            parts = {k: float(rng.uniform(0, 3)) for k in keys}
            pull = 1.6 * (parts["persistence"] - 1.5) if planted else 0
            rows.append({"event": f"{day}-{n}", "region": f"day {day}", "topic": "world", "newest": day * DAY, "parts": parts,
                         "picked_up": int(rng.random() < 1 / (1 + np.exp(1.2 - pull))), "vector": rng.normal(size=384)})
    return rows


def attempt(seed, planted):
    train, test = learn.split_by_time(examples(seed, False))
    past, later = learn.split_by_time(judged(seed, planted))
    candidate = learn.propose(train, Model(), [], seed, past)
    return candidate, learn.judge(test, Model(), candidate, [], [], later)


def test_it_learns_what_makes_stories_last(monkeypatch):
    monkeypatch.setattr(learn, "reference_accuracy", lambda model: {"world": 0.9, "topics": 0.8})
    candidate, verdict = attempt(0, True)
    assert candidate.weights["world"]["persistence"] > Model().weights["world"]["persistence"]
    assert verdict["evidence"]["lasting"]["after"] > verdict["evidence"]["lasting"]["before"]


def test_chance_is_not_mistaken_for_foresight():
    assert sum(attempt(seed, False)[1]["accepted"] for seed in range(12)) <= 1


def test_hindsight_waits_for_enough_days(store):
    assert learn.lasting_lessons(store, time.time()) == ([], [])
