"""Each topic is judged on its own scale, and stories are filed under the right topic and interests."""

import time
from types import SimpleNamespace

import numpy as np

from newsmetric import feeds
from newsmetric.evaluate import evaluate_fields
from newsmetric.fields import score_field
from newsmetric.interests import CATALOGUE, interests_in
from newsmetric.scoring import TOPIC_FACTOR, score_event
from newsmetric.topics import learn_sections


def article(title, outlet="BBC", region="Europe", topic="sport", summary=""):
    return SimpleNamespace(title=title, summary=summary, outlet=outlet, region=region, topic=topic, published=time.time(), url="https://example.com/a")


def field(articles, topic):
    world = score_event(articles, topic)
    return score_field(articles, topic, world, TOPIC_FACTOR.get(topic, 1))


def test_a_final_beats_a_quiz_in_its_own_topic():
    final = [article("Spain win World Cup final on penalties", o, r) for o, r in (("BBC", "Europe"), ("ESPN", "North America"))]
    quiz = [article("Quiz: name every World Cup top scorer", o, r) for o, r in (("BBC", "Europe"), ("ESPN", "North America"))]
    assert field(final, "sport")["score"] > 1.5 * field(quiz, "sport")["score"]


def test_a_list_of_coming_events_is_not_news():
    lists = [article("Biggest sporting events of 2027: AFCON, Cricket World Cup and more"), article("Ranked: all 35 teams that can win the cup")]
    assert all(field([a], "sport")["score"] < 30 for a in lists)


def test_big_sport_scores_well_in_sport_and_low_in_the_world():
    final = [article("Spain win World Cup final on penalties", f"Outlet {i}", r) for i, r in enumerate(("Europe", "Asia", "Africa", "Oceania"))]
    assert field(final, "sport")["score"] > 50 > score_event(final, "sport").total


def test_points_add_up_to_the_score():
    for topic in ("sport", "world", "crime"):
        found = field([article("Hundreds flee floods as cup final is abandoned", topic=topic)], topic)
        assert abs(sum(p["points"] for p in found["parts"]) - found["score"]) < 0.5


def test_field_score_beats_the_alternatives_on_rated_events():
    for split in evaluate_fields().values():
        assert split["pair_accuracy"] > max(split["pair_accuracy_world_score"], split["pair_accuracy_outlet_count_only"])


def test_interests_are_found_within_their_topic_only():
    assert "cricket" in interests_in("sport", [article("India beat Australia by six wickets in second Test")])
    assert "cricket" not in interests_in("business", [article("India beat Australia by six wickets in second Test", topic="business")])
    for topic in CATALOGUE:
        assert set(interests_in(topic, [article("Nothing in particular happened")])) <= set(CATALOGUE[topic])


def test_sections_are_learned_only_from_enough_articles():
    few = [article("A", topic="sport"), article("B", topic="business")]
    assert learn_sections(few, np.zeros((2, 384))) is None


def test_a_feed_that_says_slow_down_is_left_alone(monkeypatch):
    import httpx

    calls = []

    def answer(request):
        calls.append(request)
        return httpx.Response(429, headers={"Retry-After": "3600"})

    real = httpx.Client
    monkeypatch.setattr(feeds.httpx, "Client", lambda **kw: real(transport=httpx.MockTransport(answer)))
    source, memory = {"outlet": "T", "region": "Europe", "url": "https://example.com/rss"}, {}
    _, [first] = feeds.fetch_all([source], memory)
    _, [second] = feeds.fetch_all([source], memory)
    assert (len(calls), first["ok"], second["ok"]) == (1, False, False)
