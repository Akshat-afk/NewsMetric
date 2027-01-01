import calendar

from newsmetric import exam
from newsmetric.store import Store

PAGE = """{{Current events|year=2027|month=1|day=1}}
<!-- All news items below this line -->
'''Disasters and accidents'''
*[[2027 Peru floods]]
**At least 20 people are killed by [[flood]]s in [[Lima]], [[Peru|Peru]]. [https://example.org/a (''Reuters'')]
;'''Law and crime'''
*A [[Panama]]nian court sentences former president [[Ricardo Martinelli]] to ten years in prison. [https://example.org/b (AP)] [https://example.org/c (BBC)]
*A line without any source that is only a remark about something
"""
DAY0 = calendar.timegm((2027, 1, 1, 0, 0, 0))


def test_events_are_the_lines_with_a_source():
    found = exam.events_in(PAGE)
    assert [e["category"] for e in found] == ["Disasters and accidents", "Law and crime"]
    assert found[0]["text"] == "At least 20 people are killed by floods in Lima, Peru."


def test_a_day_is_marked_and_then_settles(tmp_path):
    store, asked = Store(tmp_path / "a.db"), []

    def fetch(day):
        asked.append(day)
        return PAGE
    hold = lambda at: exam.hold_exams(store, at, fetch=fetch)  # noqa: E731
    assert hold(DAY0 + 3600) == 0 and not asked  # a day the app did not rank is never filled in
    store.save_front_page("2027-01-01", [{"id": "s", "title": "Floods kill 20 people in Lima, Peru", "score": 50}], DAY0 + 3600)
    store.save_rival("2027-01-01", "Some page", ["Ten recipes for spring", "Ex-president Martinelli of Panama sentenced to 10 years"])
    assert hold(DAY0 + 7200) == 1 and hold(DAY0 + 7300) == 0  # not at every refresh
    [day] = store.exams()
    assert (day["hits"], day["total"], day["final"]) == (1, 2, False) and day["events"][0]["rank"] == 1
    assert day["rivals"]["Some page"] == {"hits": 1, "of": 2}
    assert exam.results(store.exams())["settled"] == 0
    assert hold(DAY0 + 3.5 * 86400) == 1 and hold(DAY0 + 4 * 86400) == 0
    assert exam.results(store.exams())["hits"] == 1


def test_a_failed_page_never_stops_a_refresh(tmp_path):
    store = Store(tmp_path / "a.db")
    store.save_front_page("2027-01-01", [], DAY0)

    def fetch(day):
        raise OSError("down")
    assert exam.hold_exams(store, DAY0 + 100, fetch=fetch) == 0 and store.exams() == []


def test_wikipedia_is_not_read_without_a_contact(tmp_path, monkeypatch):
    monkeypatch.delenv("NEWSMETRIC_CONTACT", raising=False)
    monkeypatch.setattr(exam, "_fetch", lambda day: 1 / 0)
    store = Store(tmp_path / "a.db")
    store.save_front_page("2027-01-01", [], DAY0)
    assert exam.hold_exams(store, DAY0 + 100) == 0
