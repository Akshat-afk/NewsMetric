"""The ranking may only change when the evidence holds, and every change can be undone."""

import sqlite3

import numpy as np
import pytest

from newsmetric import learn
from newsmetric.fields import FIELD_WEIGHTS
from newsmetric.model import Model
from newsmetric.store import Store

TOPICS = ["sport", "world", "science"]
REGIONS = ["Europe", "Asia", "Africa"]


def examples(seed, planted, events=700):
    """Made-up examples. With `planted`, one direction of meaning decides what newsrooms pick up; without, nothing does."""
    rng = np.random.default_rng(seed)
    taste = np.random.default_rng(0).normal(size=384)
    rows = []
    for n in range(events):
        topic = TOPICS[n % 3]
        vector = rng.normal(size=384)
        vector /= np.linalg.norm(vector)
        keys = [k for k in Model().weights["world" if topic == "world" else topic] if k != "pickup"]
        parts = {k: float(rng.uniform(0, 3)) for k in keys}
        pull = 2.5 * float(vector @ taste) if planted else 0
        for region in REGIONS:
            rows.append({"event": f"e{n}", "region": region, "topic": topic, "newest": float(n),
                         "picked_up": int(rng.random() < 1 / (1 + np.exp(1.8 - pull))), "parts": parts, "vector": vector})
    return rows


def attempt(rows, seed=0):
    train, test = learn.split_by_time(rows)
    candidate = learn.propose(train, Model(), [], seed=seed)
    return candidate, learn.judge(test, Model(), candidate, [], [])


def test_noise_is_almost_never_promoted():
    accepted = sum(attempt(examples(seed, planted=False), seed)[1]["accepted"] for seed in range(40))
    assert accepted <= 2  # 5%


def test_a_real_pattern_is_found(monkeypatch):
    # The made-up taste means nothing for real events, so only the newsroom gate is checked here.
    monkeypatch.setattr(learn, "reference_accuracy", lambda model: {"world": 0.9, "topics": 0.8})
    verdict = attempt(examples(1, planted=True))[1]
    assert verdict["accepted"] and verdict["evidence"]["gain_low"] > 0


def test_losing_touch_with_the_rated_events_blocks_a_version(monkeypatch):
    monkeypatch.setattr(learn, "reference_accuracy", lambda model: {"world": 0.9 if model.instinct is None else 0.8, "topics": 0.8})
    verdict = attempt(examples(1, planted=True))[1]
    assert verdict["gates"]["Predicts hidden newsrooms better"] and not verdict["accepted"]


def test_weights_move_in_small_steps_and_keep_what_editors_cannot_unlearn():
    candidate, _ = attempt(examples(2, planted=True))
    for group, before in Model().weights.items():
        total = sum(before.values())
        after = candidate.weights[group]
        for key in before:
            assert abs(after[key] / sum(after.values()) - before[key] / total) <= learn.MAX_STEP + 1e-3
            if key in learn.PROTECTED:
                assert after[key] / sum(after.values()) >= before[key] / total - 1e-3


def test_opens_never_touch_the_world_weights():
    rows = examples(3, planted=False)
    low, high = {k: 0.0 for k in FIELD_WEIGHTS if k != "pickup"}, {k: 3.0 for k in FIELD_WEIGHTS if k != "pickup"}
    zero = np.zeros(384)
    opens = [{"topic": topic, "count": 5000, "opened": {"parts": {**low, "rarity": 3.0}, "vector": zero},
              "skipped": {"parts": {**high, "rarity": 0.0}, "vector": zero}} for topic in ("sport", "world")]
    without, flooded = (learn.propose(rows, Model(), pairs).weights for pairs in ([], opens))
    assert flooded["world"] == without["world"]
    assert flooded["sport"]["rarity"] > without["sport"]["rarity"]  # but they do count within a topic


def test_one_voter_has_one_voice():
    up, down = ({"parts": {"scope": level}, "vector": np.zeros(384)} for level in (3.0, 0.0))
    agrees = [{"voter": "a", "direction": 1, **up}, {"voter": "a", "direction": -1, **down}]
    flood = [{"voter": "b", "direction": d, **v} for d, v in ((-1, up), (1, down)) for _ in range(50)]
    assert learn.vote_agreement(agrees + flood, Model()) == (0.5, 2)


def test_versions_are_recorded_and_can_be_undone(tmp_path):
    store = Store(str(tmp_path / "x.db"))
    evidence = {"evidence": {"test_events": 1}}
    good = Model(version=store.next_version(), instinct=[0.0] * 384, scale=list(range(101)))
    store.record_attempt(1.0, store.model(), good, {"accepted": True, "gates": {"a": True}, **evidence})
    bad = Model(version=store.next_version())
    store.record_attempt(2.0, store.model(), bad, {"accepted": False, "gates": {"a": False}, **evidence})
    assert (good.version, bad.version, store.model().version) == (2, 3, 2)
    assert [a["accepted"] for a in store.history()["attempts"]] == [False, True]
    with pytest.raises(ValueError):
        store.restore(3)
    store.restore(1)
    assert store.model().instinct is None and store.model().version == 1
    store.restore(2)
    assert store.model().version == 2
    assert store.next_version() == 4


def test_examples_come_back_as_they_were(tmp_path):
    store = Store(str(tmp_path / "x.db"))
    rows = [{**r, "newest": 1e9} for r in examples(0, False, events=3)]
    store.add_examples(rows, now=1e9)
    store.add_examples(rows, now=1e9)  # the same event again replaces, it does not double
    back = store.examples()
    assert len(back) == len(rows)
    assert np.allclose(sorted(r["vector"][0] for r in back), sorted(r["vector"][0] for r in rows), atol=1e-3)
    store.add_examples([], now=1e9 + 40 * 86400)
    assert store.examples() == []


def test_too_little_evidence_changes_nothing(tmp_path):
    store = Store(str(tmp_path / "x.db"))
    store.add_examples([{**r, "newest": 1e9} for r in examples(0, False, events=50)], now=1e9)
    assert learn.evolve(store, now=1e9) is None and store.history()["attempts"] == []


def test_a_database_from_the_first_release_still_opens(tmp_path):
    path = str(tmp_path / "old.db")
    Store(path)
    with sqlite3.connect(path) as db:
        for table in ("feeds", "story_parts", "opens", "examples", "versions", "active"):
            db.execute(f"DROP TABLE {table}")
    assert Store(path).model().version == 1
