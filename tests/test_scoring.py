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


def test_a_court_ruling_is_news_but_its_deaths_are_old():
    assert death_toll("Man sentenced for attack that killed 12 people")[0] == 0
    assert death_toll("Trial opens over fire that killed 41")[0] == 0
    ruling = [article("Ex-president sentenced to 10 years in prison over attack on protesters", outlet=o) for o in "AB"]
    assert not any("already reported" in why.lower() for why in score_event(ruling, "politics").reasons.values())


def parts(*titles, topic="world", summary="", **more):
    return score_event([article(t, summary, outlet=f"O{i}", published=1_798_800_000) for i, t in enumerate(titles)], topic, **more).parts


def test_old_dates_in_the_background_do_not_count():
    remark = "The former minister questioned whether a plane hit the Pentagon during the September 11, 2001 attacks on the United States."
    assert parts("Former minister's comments labelled absurd", summary=remark)["severity"] == 0
    assert parts("Man drowns at beach", summary="He had lived there for the past 20 years.")["persistence"] < 1


def test_one_private_person_has_little_reach_but_a_leader_has():
    tourist = parts("Indian national drowns at Australian beach, family seeks emergency visas", topic="disaster")
    assert tourist["severity"] <= 0.8 and tourist["scope"] <= 1
    assert parts("Ex-president sentenced to 10 years in prison", topic="politics")["severity"] == 1.6
    assert parts("Man kills 12 people in market attack", topic="crime")["severity"] > 1.6


def test_decisions_matter_without_deaths():
    for title in ("Trump removes South Africa, Rwanda from Africa trade deal", "Russia withdraws from nuclear-free treaty", "Government collapses after budget vote",
                  "Prime minister ousted in late-night vote"):
        assert parts(title)["severity"] >= 1.6, title
    assert parts("Club president resigns after defeat", topic="sport")["severity"] == 0
    assert parts("Bank opens new branch")["severity"] == 0


def test_newsroom_interest_cannot_lift_a_small_story():
    small, big = parts("Town opens new library", pickup=3.0), parts("Earthquake in Turkey kills 200", pickup=3.0)
    assert small["pickup"] < 1.5 and big["pickup"] == 3.0


def test_this_year_is_not_the_past():
    assert parts("South Africa loses trade benefits as Trump ends trade deal in 2027")["severity"] >= 1.6
    assert parts("How the president was ousted in 2019")["severity"] < 1.6


def _now(title):
    return [SimpleNamespace(title=title, summary="", outlet="X", region="Europe", published=time.time())]


@pytest.mark.parametrize("title", [
    "National power grid collapses in Nigeria", "Government declares national emergency over fuel shortages", "Student protests spread to 40 cities in Serbia",
    "Bus driver shortage cripples London transport", "National guard killed dozens of protesters, rights group says", "Tourist ban takes effect as floods hit Venice"])
def test_shared_words_do_not_shrink_a_story_to_one_person(title):
    assert "Concerns one person" not in score_event(_now(title), "world").reasons.values()


@pytest.mark.parametrize("title", [
    "Indian national drowns at Australian beach, family seeks help for emergency visas", "British national arrested in Dubai over storm video",
    "Chief minister orders inquiry into student's death at university after storm", "Woman rescued from flooded car"])
def test_a_story_about_one_person_stays_small(title):
    found = score_event(_now(title), "world")
    assert found.parts["scope"] <= 1.0 and found.parts["severity"] <= 0.8
