"""The toll that is shown, what counts as a change, and grave news that few report."""

from types import SimpleNamespace

from newsmetric import blindspots, memory
from newsmetric.scoring import agreed_toll, death_toll

HOUR = 3600


def article(outlet, title, hours=0, summary="", region="Europe"):
    return SimpleNamespace(id=f"{outlet}{hours}{title[:9]}", outlet=outlet, title=title, summary=summary, region=region, published=hours * HOUR,
                           url=f"https://example.com/{outlet}/{hours}")


def test_the_toll_is_the_highest_figure_two_outlets_agree_on():
    reports = [article("A", "42 killed in avalanche", 1), article("B", "More than 40 killed in avalanche", 2),
               article("C", "65 killed in avalanche", 5), article("D", "At least 65 killed as avalanche hits village", 6), article("E", "900 killed in avalanche", 7)]
    assert agreed_toll(reports)[0] == 65
    assert agreed_toll(reports[:2])[0] == 42


def test_an_outlet_that_corrects_itself_is_heard_once():
    assert agreed_toll([article("A", "90 killed in blast", 1), article("A", "9 killed in blast", 3)])[0] == 9


def test_figures_that_are_not_deaths():
    assert death_toll("Drone kills 33-year-old activist")[0] == 0
    assert death_toll("El Niño arrives with strength and leaves more than 189,000")[0] == 0
    assert death_toll("Trial begins over attack in which 25 people were killed")[0] == 0
    assert death_toll("Floods leave 4 people dead, dozens of homes are dead to the grid") == (4, "4 deaths reported")
    assert death_toll("Militants behead 34 Catholics")[0] == 34


def test_a_rising_toll_is_remembered_and_small_differences_are_not():
    quake = [article("A", "42 dead in avalanche", 1), article("B", "42 dead after avalanche", 2), article("C", "43 dead in avalanche", 3),
             article("D", "65 dead in avalanche", 4), article("E", "Avalanche leaves 65 dead", 5)]
    assert [n for _, n in memory.toll_timeline(quake)] == [42, 65]


def test_a_war_has_no_rising_toll():
    """Six dead today and five yesterday were two attacks, not one that got worse."""
    war = [article("A", "Missile strikes kill 5 in Kyiv", 1), article("B", "Missile strikes kill 5", 2), article("C", "Missiles kill 20", 9), article("D", "Missile attack kills 20", 9)]
    assert memory.toll_timeline(war) == []


def seen(tolls=(), outlets=1, events=()):
    return {"tolls": list(tolls), "outlets": outlets, "events": list(events)}


def test_the_past_keeps_its_own_times_and_later_changes_get_the_time_they_were_learned():
    first = memory.update([], seen([(10, 42), (20, 65)], 4), now=100)
    assert [(h["at"], h["kind"], h["value"]) for h in first] == [(10, "deaths", 42), (20, "deaths", 65), (100, "outlets", 4)]
    event = {"at": 150, "text": "Child found alive", "outlet": "A", "url": "u"}
    second = memory.update(first, seen([(10, 42), (160, 90)], 5, [event]), now=200)
    assert [(h["at"], h["kind"]) for h in second] == [(200, "deaths"), (200, "event")]  # 4 to 5 outlets is not news
    assert memory.update([*first, *second], seen([(160, 90)], 5, [event]), now=300) == []


def test_only_new_events_reported_by_two_outlets_are_developments():
    main = [article("A", "Avalanche buries village", 0)]
    rescue = [article("A", "Child found alive", 10), article("B", "Child rescued from snow", 11)]
    watch = lambda events, old: memory.observe(main, [(e, e[0]) for e in events], 2, "s", old, "Avalanche buries village")["events"]  # noqa: E731
    assert [e["text"] for e in watch([rescue, rescue[:1]], {})] == ["Child found alive"]
    assert watch([rescue], {rescue[0].id: "s"}) == []  # was already part of the story


NOW = 100 * HOUR


def spot(*articles, reports=1, others=()):
    return blindspots.blind_spot(articles[0].title, list(articles), list(others), reports, NOW)


def test_grave_and_unnoticed_is_flagged_with_the_places_that_missed_it():
    found = spot(article("A", "Ebola outbreak passes 7,000 deaths in DR Congo", 80, region="Middle East & Africa"))
    assert found["reason"] == "7,000 deaths reported"
    assert "Europe" in found["missing"] and "Middle East & Africa" not in found["missing"]
    assert spot(article("A", "Cholera outbreak spreads in northern Mozambique", 80))


def test_what_is_not_a_blind_spot():
    assert not spot(article("A", "30 killed in ferry disaster", 80), reports=4)           # enough reports
    assert not spot(article("A", "30 killed in ferry disaster", 97))                      # too fresh to have been missed
    assert not spot(article("A", "In a Washington suburb, an end to a war over décor", 80))
    assert not spot(article("A", "1921 Tulsa race massacre site is named a monument", 80))
    assert not spot(article("A", "Why did the coup attempt fail?", 80))
    storm = article("A", "Winter storm to hit Japan", 80)
    assert not spot(storm, article("B", "Why ‘storm’ is the word of the year", 80, "Typhoons left more than 340 dead."))


def test_a_side_story_of_big_news_is_not_a_blind_spot():
    import numpy as np
    stories = [{"report_count": 20, "countries": ["India"], "blind_spot": None}, {"report_count": 1, "countries": ["India"], "blind_spot": {"reason": "x"}},
               {"report_count": 1, "countries": ["Chad"], "blind_spot": {"reason": "y"}}]
    blindspots.drop_side_stories(stories, np.array([[1, .5, .5], [.5, 1, 0], [.5, 0, 1]]))
    assert [bool(s["blind_spot"]) for s in stories] == [False, False, True]
