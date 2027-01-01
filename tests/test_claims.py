"""The seven stories of 1 January 2027, and the rules that decide what may be claimed about them."""

import gzip
import json
import time
from types import SimpleNamespace


from newsmetric import claims, outside
from newsmetric.claims import FEW, UNKNOWN, WIDELY, check, event_of, hand_check
from newsmetric.store import Store

NOW = 1_798_800_000.0


def article(title, outlet="Ours", hours=10):
    return SimpleNamespace(title=title, outlet=outlet, published=NOW - hours * 3600, url=f"https://{outlet.lower()}.test/1")


def evidence(*titles, complete=True, hours=100, sites=1):
    rows = [{"outlet": f"site{i}", "site": f"site{i}.test", "title": t, "url": f"https://site{i}.test/a", "published": NOW - hours * 3600,
             "kinds": outside.kinds_in(t), "places": outside.places_in(t, "es"), "sites": sites, "ours": False, "lang": "en"} for i, t in enumerate(titles)]
    return SimpleNamespace(rows=rows, complete=complete, sites=5000)


EBOLA = ["Congo says Ebola outbreak death toll tops 7,000", "Ebola kills more than 7,000 people in eastern DR Congo", "WHO: Ebola deaths in DR Congo pass 7,000 as clinics close",
         "República Democrática del Congo supera las 7.000 muertes por ébola", "DR Congo mourns as Ebola toll climbs", "Aid groups warn on DR Congo Ebola vaccine shortage"]


def test_an_old_event_in_new_words_is_widely_reported():
    event = event_of([article("Ebola outbreak surpasses 14,000 cases and 7,000 deaths in DR Congo")], ["DR Congo"])
    assert check(event, evidence(*EBOLA))["answer"] == WIDELY
    assert check(event, evidence(*EBOLA, complete=False))["answer"] == WIDELY  # part of the data is enough to prove this


def test_a_follow_up_is_the_same_event_as_the_disaster():
    event = event_of([article("Nigeria: Ebonyi Stampede - PDP Governorship Candidate Suspends Campaign")], ["Nigeria"])
    found = check(event, evidence("20 killed in Christmas crowd crush in Nigeria", "Stampede at Nigeria food handout kills 20 women"))
    assert found["separate"] == 2


def test_few_needs_all_the_data():
    event = event_of([article("Attempted coup in Benin: arrests in Bamako and Lomé")], ["Benin"])
    titles = ["Benin prosecutor announces 16 new arrests over 2025 failed coup", "Flooding in Peru kills 12"]
    assert check(event, evidence(*titles))["answer"] == FEW
    assert check(event, evidence(*titles, complete=False))["answer"] == UNKNOWN
    assert [r["outlet"] for r in check(event, evidence(*titles))["reports"]] == ["site0"]  # its proof


def test_copies_count_once_but_many_copies_are_not_overlooked():
    event = event_of([article("Cholera outbreak kills at least 9 in northern Mozambique")], ["Mozambique"])
    same = ["Cholera outbreak kills 9, infects over 700 in northern Mozambique"]
    assert check(event, evidence(*same, sites=8))["answer"] == FEW
    assert check(event, evidence(*same, sites=8))["separate"] == 1
    assert check(event, evidence(*same, sites=40))["answer"] == WIDELY


def test_other_attacks_in_the_same_country_are_not_the_same_event():
    event = event_of([article("Gunmen attack village in Nigeria, killing 40")], ["Nigeria"])
    assert check(event, evidence("Attack on Nigeria church kills 4"))["separate"] == 0
    assert check(event, evidence("Attack in Nigeria kills 42", hours=200))["separate"] == 0
    assert check(event, evidence("Attack in Nigeria kills 42", hours=20))["separate"] == 1


def test_capitals_in_a_headline_are_not_names():
    assert claims.names_in("Saudi Strikes on Red Sea Port City in Yemen") == set()
    assert claims.names_in("Crowd crush in Ebonyi leaves many dead") == {"Ebonyi"}


def test_readers_see_nothing_before_the_pass_mark():
    judged = lambda n, days, wrong=0: [{"day": f"d{i % days}", "correct": i >= wrong} for i in range(n)]  # noqa: E731
    assert not hand_check([])["passed"]
    assert not hand_check(judged(29, 5))["passed"]
    assert not hand_check(judged(30, 4))["passed"]
    assert not hand_check(judged(30, 5, wrong=4))["passed"]
    assert hand_check(judged(30, 5, wrong=3))["passed"]
    assert not hand_check([{"day": f"d{i}", "correct": None} for i in range(40)])["passed"]


def gdelt(*items):
    lines = [json.dumps({"date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(at)), "url": url, "domain": url.split("/")[2], "title": title, "lang": lang, "desc": ""})
             for at, url, title, lang in items]
    return gzip.compress(("\n".join([*lines, "not json"])).encode())


def test_gdelt_files_are_read_once_and_gaps_are_remembered(tmp_path):
    store, asked = Store(tmp_path / "a.db"), []
    body = gdelt((NOW - 9000, "https://a.test/1", "Flood in Peru kills 20", "en"), (NOW - 9000, "https://b.test/1", "Flood in Peru kills 20", "en"),
                 (NOW - 9000, "https://c.test/1", "Ten recipes for spring", "en"), (NOW - 9000, "https://d.test/1", "Überschwemmung in Peru", "de"))

    def get(url):
        asked.append(url)
        code = 404 if len(asked) == 2 else 200
        return SimpleNamespace(status_code=code, content=body, raise_for_status=lambda: None)
    names = outside.expected(NOW - 5 * 3600, NOW - 4 * 3600)
    assert len(names) == 8
    first = outside.read_outside(store, NOW, names, get=get)
    assert (first["read"], first["missing"]) == (7, 1)
    assert outside.read_outside(store, NOW, names, get=get)["read"] == 0 and len(asked) == 8
    [row] = store.outside_headlines(0)
    assert row["kinds"] == {"flood", "deaths"} and row["places"] == {"Peru"} and store.outside_sites() == 4
    assert outside.completeness(store, NOW) < 0.1


def test_reading_gdelt_stops_when_it_fails(tmp_path):
    asked = []

    def get(url):
        asked.append(url)
        raise OSError("down")
    assert outside.read_outside(Store(tmp_path / "a.db"), NOW, outside.expected(NOW - 9e4, NOW), get=get)["read"] == 0
    assert len(asked) == 3


def test_a_claim_is_kept_as_it_was_first_made(tmp_path):
    store = Store(tmp_path / "a.db")
    store.save_claims([{"id": "s1", "title": "first"}], NOW)
    store.save_claims([{"id": "s1", "title": "better"}], NOW + 9e4)
    assert store.judge_claim("s1", True) and not store.judge_claim("s2", True)
    assert [(c["title"], c["correct"]) for c in store.claims()] == [("first", True)]


def test_gdelt_is_off_unless_switched_on(monkeypatch):
    monkeypatch.delenv("NEWSMETRIC_GDELT", raising=False)
    assert not outside.enabled()
    monkeypatch.setenv("NEWSMETRIC_GDELT", "1")
    assert outside.enabled()
