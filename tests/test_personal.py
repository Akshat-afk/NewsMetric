"""The digest holds enough for "For you", and the browser-side ranking passes its own tests."""

import json
import shutil
import subprocess
from pathlib import Path

import pytest

from newsmetric import web
from newsmetric.pipeline import EXTRA_PER_COUNTRY, EXTRA_PER_TOPIC, MAX_STORIES, trim
from newsmetric.places import COUNTRY_NAMES


def story(name, topic, country, score, field=None, interests=()):
    return {"id": name, "topic": topic, "countries": [country], "score": score, "interests": list(interests),
            "field": {"score": score if field is None else field}}


def test_trim_keeps_the_world_ranking_and_the_best_of_quiet_topics():
    world = [story(f"w{i}", "world", "Iran", 90) for i in range(MAX_STORIES)]
    sport = [story(f"s{i}", "sport", "Iran", 20 - i / 10, field=i) for i in range(EXTRA_PER_TOPIC + 50)]
    chess = story("chess", "sport", "Iran", 1, field=0, interests=["chess"])
    small = [story(f"f{i}", "sport", "Fiji", 1, field=-i - 1) for i in range(EXTRA_PER_COUNTRY + 5)]
    kept = [s["id"] for s in trim([*world, *sport, chess, *small])]
    assert kept[:MAX_STORIES] == [s["id"] for s in world]
    assert "s89" in kept and "s0" not in kept        # the best by field score, not by world score
    assert "chess" in kept                           # the only story of an interest is kept
    assert sum(k.startswith("f") for k in kept) == EXTRA_PER_COUNTRY


@pytest.mark.skipif(not shutil.which("node"), reason="needs Node.js")
@pytest.mark.parametrize("name", ["personal", "changes", "taste", "explore"])
def test_browser_side(name):
    run = subprocess.run(["node", "--test", str(Path(__file__).with_name(f"{name}.test.mjs"))],
                         capture_output=True, text=True, timeout=60)
    assert run.returncode == 0, run.stdout + run.stderr


def test_every_country_the_ranking_knows_is_on_the_globe():
    world = json.loads((web.STATIC / "world.json").read_text())
    assert set(COUNTRY_NAMES) <= {name for name, _, _ in world}
