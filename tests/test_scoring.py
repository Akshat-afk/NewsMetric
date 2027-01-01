import time
from types import SimpleNamespace

import pytest

from newsmetric.scoring import contributions, death_toll, score_event


def article(title, summary="", outlet="A", region="Europe", published=None):
    return SimpleNamespace(title=title, summary=summary, outlet=outlet, region=region, published=published or time.time())


@pytest.mark.parametrize("text, expected", [
    ("Tour bus crashes in Turkey, killing 23 and injuring 25", 23),
    ("At least 65 people have been killed by a massive avalanche", 65),
    ("Death toll rises to 1,204 after quake", 1204),
    ("Floods claim 12 lives in Kerala", 12),
    ("More than two dozen children have died due to infections", 24),
    ("Nine civilians were killed", 9),
    # numbers that are not deaths in this event
    ("Fakhar Zaman slams 115 as KP win by 151 runs", 0),
    ("Houthis claimed four attacks against the kingdom", 0),
    ("25 injured after bus crash", 0),
    ("Actor dies aged 90", 0),
    ("The 2026 budget strikes a balance", 0),
    ("41 people were killed in the fire on this day one year ago", 0),
    ("Thousands of annual alcohol-related deaths", 0),
    ("tweet 8245902622336077088 about startups", 0),
])
def test_death_toll(text, expected):
    assert death_toll(text)[0] == expected


def test_disaster_outranks_sport_even_with_violent_sport_words():
    sport = [article(f"Australia attack England as Broad strikes, {i}", "Collapse and crisis at Lord's", f"O{i}") for i in range(10)]
    quake = [article("Earthquake in Turkey kills 200", "Rescuers search for survivors", f"O{i}") for i in range(3)]
    assert score_event(quake, "disaster").total > 2 * score_event(sport, "sport").total


def test_more_outlets_raise_the_score_but_one_outlet_repeating_does_not():
    one = [article("Storm hits coast")]
    repeated = [article("Storm hits coast") for _ in range(8)]
    many = [article("Storm hits coast", outlet=f"O{i}") for i in range(8)]
    assert score_event(repeated, "disaster").total == score_event(one, "disaster").total
    assert score_event(many, "disaster").total > score_event(one, "disaster").total


def test_anniversary_is_not_scored_as_new_deaths():
    score = score_event([article("Survivors mark bar fire a year on", "The blaze killed 41 people.")], "disaster")
    assert score.parts["severity"] == 0


def test_one_wild_figure_cannot_set_the_toll_of_a_widely_covered_event():
    group = [article("Bus crash kills 23", outlet=f"O{i}") for i in range(5)] + [article("Crash kills 9000", outlet="Z")]
    assert score_event(group, "disaster").reasons["severity"] == "23 deaths reported"


def test_parts_stay_in_range_and_points_add_up():
    group = [article("Russia invades Ukraine, war kills 90,000", "UN emergency meeting, sanctions, oil, refugees", f"O{i}", r)
             for i, r in enumerate(["Europe", "India", "Asia-Pacific"] * 6)]
    score = score_event(group, "world")
    assert all(0 <= value <= 3 for value in score.parts.values())
    assert 0 < score.total <= 100
    assert sum(contributions(score.parts, "world").values()) == pytest.approx(score.total, abs=0.5)


def test_coverage_is_left_out_when_there_is_no_outlet_data():
    assert "coverage" not in score_event([article("Earthquake kills 200")], "disaster", has_outlets=False).parts


def test_trade_war_and_cold_war_are_not_armed_conflict():
    armed = "Involves armed conflict or a serious threat of it"
    for title in ("Tariffs rise as trade war grows", "Probe uses Cold War-era law"):
        assert score_event([article(title)], "politics").reasons["severity"] != armed
    assert score_event([article("War spreads in Sudan")], "world").reasons["severity"] == armed
