import numpy as np

from newsmetric.embed import embed
from newsmetric.events import group_events, group_stories

HOUR = 3600


def grouped(texts, times=None):
    groups = group_events(texts, embed(texts), np.array(times or [0] * len(texts)))
    return sorted(sorted(g) for g in groups)


def test_same_event_in_different_words_is_grouped():
    assert grouped([
        "Tour bus crash in eastern Turkey kills 23 people",
        "23 dead as tour bus plunges off road in north-east Turkey",
        "Trump raises tariffs on cars from Canada to 35%",
        "US raises tariff on Canadian autos to 35%, trade war grows",
    ]) == [[0, 1], [2, 3]]


def test_same_subject_is_not_the_same_event():
    """The old ranker put 582 cricket articles over 218 days into one 'event'."""
    assert len(grouped([
        "Mumbai Indians beat Bangalore in the IPL",
        "England rescue Test against Sri Lanka with unbeaten stand",
        "Zimbabwe stun India by two runs in T20 thriller",
    ])) == 3


def test_outbreaks_in_different_countries_stay_apart():
    assert len(grouped([
        "Cholera outbreak kills at least 9, infects over 700 in northern Mozambique",
        "Ebola outbreak surpasses 14,000 cases and 7,000 deaths in DR Congo",
    ])) == 2


def test_same_headline_weeks_apart_is_two_events():
    assert len(grouped(["Oil prices fall on supply fears"] * 2, [0, 500 * HOUR])) == 2


def test_empty_and_single():
    assert group_events([], embed([]), np.array([])) == []
    assert grouped(["Only one story here"]) == [[0]]


def stories(headlines, places, order=None):
    return group_stories(embed(headlines), headlines, places, list(order or range(len(headlines))))


CUBA = ["World leaders condemn U.S. strike on Cuba", "US strike on Cuba kills 12, Cuban president says", "Cuba mourns after US strike on Havana"]


def test_related_events_fold_under_the_higher_ranked_one():
    headlines = [*CUBA, "Parliament in Spain passes housing law"]
    where = [{"Cuba"}] * 3 + [{"Spain"}]
    assert stories(headlines, where) == [[0, 1, 2], [3]]
    assert stories(headlines, where, [1, 3, 0, 2]) == [[1, 0, 2], [3]]


def test_events_in_different_countries_are_never_one_story():
    assert stories(CUBA[:2], [{"Cuba"}, {"Peru"}]) == [[0], [1]]
    assert stories([], []) == []


def test_the_same_country_and_year_do_not_make_a_story():
    """One live "story" held 68 articles like these, and counted 16 outlets for a cricket schedule."""
    headlines = ["India cricket team full schedule 2027", "2027: A new road ahead for India's car market",
                 "India's space start-ups struggle to lift off in 2027", "Real king of 2026: minister hails India's exports",
                 "From missiles to engines: What India's defence sector achieved in 2026"]
    assert len(stories(headlines, [{"India"}] * 5)) == 5
