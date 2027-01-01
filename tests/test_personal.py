"""The digest holds enough for "For you", and the browser-side ranking passes its own tests."""

import json
import shutil
import subprocess
from pathlib import Path

import pytest

from newsmetric import web
from newsmetric.pipeline import EXTRA_PER_COUNTRY, EXTRA_PER_TOPIC, MAX_STORIES, trim
from newsmetric.places import COUNTRY_NAMES, countries_in
from newsmetric.translate import _invented_place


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


def test_the_globe_and_the_ranking_know_the_same_places():
    """A place on the globe that the ranking does not know cannot be tapped, as happened with Greenland."""
    world = json.loads((web.STATIC / "world.json").read_text())
    assert {name for name, _, _ in world if name} == set(COUNTRY_NAMES)
    assert sum(not name for name, _, _ in world) == 2  # two groups of islands without inhabitants


def _inside(x, y, ring):
    points = list(zip(ring[::2], ring[1::2]))
    return sum((b > y) != (d > y) and x < (c - a) * (y - b) / (d - b) + a for (a, b), (c, d) in zip(points, points[1:] + points[:1])) % 2 == 1


def test_the_middle_of_a_country_lies_in_that_country():
    """The globe turns to that point and rings it. Vietnam's used to lie in Laos."""
    world = json.loads((web.STATIC / "world.json").read_text())
    wrong = [name for name, (x, y), rings in world if name not in ("", "Antarctica", "Fiji") and rings and not any(_inside(x * 10, y * 10, r) for r in rings)]
    assert wrong == []


@pytest.mark.parametrize("headline, place", [
    ("Greenlanders vote in early election", "Greenland"), ("Nuuk rejects offer", "Greenland"), ("Cypriot leaders meet", "Cyprus"),
    ("Puerto Ricans lose power", "Puerto Rico"), ("Polisario says talks failed", "Western Sahara"), ("Antarctic ice at record low", "Antarctica"),
    ("Falklands oil field approved", "Falkland Islands"), ("Danish minister resigns", "Denmark"),
    ("Maltese voters decide", "Malta"), ("St Lucia braces for storm", "Saint Lucia"), ("Dominica rebuilds", "Dominica"), ("Dominican Republic closes border", "Dominican Republic"),
    ("Mauritians vote", "Mauritius"), ("Grenadines hit by hurricane", "Saint Vincent and the Grenadines")])
def test_small_places_are_recognised(headline, place):
    assert countries_in(headline) == {place}


def test_a_translated_story_about_greenland_is_kept():
    assert not _invented_place("Le Groenland vote", "Greenland votes")
    assert _invented_place("La Norvège vote", "Greenland votes")


def test_the_globe_has_a_south_pole():
    world = json.loads((web.STATIC / "world.json").read_text())
    coasts = [ring for _, _, rings in world for ring in rings if max(ring[1::2]) < -600]
    # The mainland goes all the way round. Its islands alone would leave an empty sea at the pole.
    assert any(max(ring[::2]) - min(ring[::2]) > 3400 for ring in coasts)


def test_the_detailed_coasts_belong_to_countries_on_the_globe():
    names = {name for name, _, _ in json.loads((web.STATIC / "world.json").read_text())}
    coasts = json.loads((web.STATIC / "coasts.json").read_text())
    assert {name for name, _ in coasts} == names - {"", "Antarctica", "Tuvalu"}  # these three keep their simple shape
    assert all(len(ring) >= 6 for _, rings in coasts for ring in rings)  # the tiniest have none and are drawn as a dot
