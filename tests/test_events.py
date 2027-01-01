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


def test_related_events_fold_under_the_higher_ranked_one():
    centres = np.array([[1, 0, 0], [0.9, 0.3, 0], [0, 0, 1]], dtype=float)
    assert group_stories(centres, [{"Cuba"}, {"Cuba"}, {"India"}], [1, 0, 2]) == [[1, 0], [2]]
    assert group_stories(centres, [{"Cuba"}, {"Peru"}, {"India"}], [0, 1, 2]) == [[0], [1], [2]]
    assert group_stories(centres, [set()] * 3, []) == []


def test_a_story_stays_whole_whichever_event_ranks_first():
    centres = np.array([[1, 0], [0.8, 0.6], [0.3, 0.95]], dtype=float)  # 0-1 and 1-2 are close, 0-2 are not
    for order in ([0, 1, 2], [0, 2, 1], [2, 0, 1]):
        assert len(group_stories(centres, [{"Cuba"}] * 3, order)) == 1
