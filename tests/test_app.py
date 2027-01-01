import time
from pathlib import Path

import numpy as np
import pytest
from fastapi.testclient import TestClient

from newsmetric import pipeline
from newsmetric.feeds import Article
from newsmetric.store import Store
from newsmetric.web import create_app

VOTER = "a" * 32


def make(n, title, outlet, age_hours=1, summary="", topic=""):
    return Article(f"id{n:02}", f"https://example.com/{n}", title, summary, outlet, "Europe", topic, time.time() - age_hours * 3600)


def news():
    return [
        make(1, "Earthquake in Turkey kills 200 people", "BBC"),
        make(2, "At least 200 people killed in Turkey earthquake", "DW"),
        make(3, "Striker signs new deal with Leeds United football club", "ESPN", topic="sport"),
        make(4, "Parliament in Spain passes housing law", "DW", age_hours=40),
    ]


@pytest.fixture
def site(tmp_path, monkeypatch):
    path = str(tmp_path / "test.db")
    feeds = {"articles": news(), "ok": True}
    monkeypatch.setattr(pipeline, "fetch_all", lambda sources, memory=None: (
        feeds["articles"], [{"outlet": "BBC", "url": "x", "ok": feeds["ok"]}]))
    return TestClient(create_app(path, refresh_minutes=0)), Store(path), feeds


def test_page_says_collecting_before_the_first_refresh(site):
    client, _, _ = site
    assert client.get("/").status_code == 200
    assert client.get("/api/digest").status_code == 202


def test_digest_ranks_groups_and_drops_stale(site):
    client, store, _ = site
    pipeline.refresh(store, [{}])
    stories = client.get("/api/digest").json()["stories"]
    assert len(stories) == 2  # two quake reports are one story, the 40-hour-old law is gone
    assert "Turkey" in stories[0]["title"]
    assert stories[0]["outlet_count"] == 2
    assert stories[1]["topic"] == "sport"
    details = client.get(f"/api/stories/{stories[0]['id']}").json()
    assert sum(p["points"] for p in details["parts"]) == pytest.approx(stories[0]["score"], abs=0.5)
    assert sum(p["points"] for p in details["field"]["parts"]) == pytest.approx(stories[0]["field"], abs=0.5)
    assert len(details["sources"]) == 2


def test_digest_is_sent_once_per_refresh(site):
    client, store, _ = site
    pipeline.refresh(store, [{}])
    first = client.get("/api/digest")
    assert client.get("/api/digest", headers={"If-None-Match": first.headers["etag"]}).status_code == 304
    pipeline.refresh(store, [{}])
    assert client.get("/api/digest", headers={"If-None-Match": first.headers["etag"]}).status_code == 200


def test_opens_are_counted_without_saying_who(site):
    client, store, feeds = site
    feeds["articles"] = [*news(), make(5, "Goalkeeper breaks leg in cup final defeat", "ESPN", topic="sport")]
    stories = pipeline.refresh(store, [{}])["stories"]
    a, b = [s["id"] for s in stories if s["topic"] == "sport"]
    other = next(s["id"] for s in stories if s["topic"] != "sport")
    send = lambda *pairs: client.post("/api/opens", json={"pairs": pairs}).status_code  # noqa: E731
    assert send([a, b]) == send([a, b]) == 204
    assert send([a, other], [a, a], [a, "unknown"]) == 204  # only stories of the same topic can be compared
    assert [(p["topic"], p["count"]) for p in store.open_pairs()] == [("sport", 2)]
    with store._db() as db:
        assert [c[1] for c in db.execute("PRAGMA table_info(opens)")] == ["day", "opened", "skipped", "count"]


def test_floods_and_huge_bodies_are_refused(site):
    client, store, _ = site
    story = pipeline.refresh(store, [{}])["stories"][0]["id"]
    codes = [client.post("/api/votes", json={"story_id": story, "voter": VOTER, "direction": 1}).status_code for _ in range(201)]
    assert codes[:200] == [204] * 200 and codes[200] == 429
    assert client.post("/api/opens", content=b"x" * 5000).status_code == 413


def test_a_digest_from_an_older_version_is_not_served(site):
    client, store, _ = site
    store.save_digest({"generated_at": 1.0, "stories": [{"id": "old", "title": "Old", "parts": []}]}, {}, drop_before=0)
    assert client.get("/api/digest").status_code == 202


def test_story_keeps_its_id_when_new_reports_arrive(site):
    _, store, feeds = site
    before = pipeline.refresh(store, [{}])["stories"][0]["id"]
    feeds["articles"] = [*news(), make(9, "Turkey earthquake kills 200, rescuers search rubble", "NPR", age_hours=3)]
    after = pipeline.refresh(store, [{}])["stories"][0]
    assert (after["id"], after["outlet_count"]) == (before, 3)


def test_lead_headline_is_a_recent_one(site):
    _, store, feeds = site
    feeds["articles"] = [make(1, "Earthquake in Turkey kills 200 people", "BBC", age_hours=40),
                         make(2, "At least 200 people killed in Turkey earthquake", "DW", age_hours=2)]
    assert pipeline.refresh(store, [{}])["stories"][0]["sources"][0]["outlet"] == "DW"


def test_last_digest_survives_when_every_feed_fails(site):
    client, store, feeds = site
    pipeline.refresh(store, [{}])
    feeds.update(ok=False, articles=[])
    with pytest.raises(RuntimeError):
        pipeline.refresh(store, [{}])
    assert len(client.get("/api/digest").json()["stories"]) == 2


def test_votes_are_one_per_reader_and_can_be_undone(site):
    client, store, _ = site
    story = pipeline.refresh(store, [{}])["stories"][0]["id"]
    send = lambda direction, voter=VOTER: client.post(  # noqa: E731
        "/api/votes", json={"story_id": story, "voter": voter, "direction": direction}).status_code
    assert [send(1), send(-1), send(-1, "b" * 32)] == [204] * 3
    assert store.votes()[0][2:] == (0, 2)
    assert send(0) == 204
    assert store.votes()[0][2:] == (0, 1)


@pytest.mark.parametrize("change, status", [
    ({"story_id": "nope"}, 404), ({"direction": 5}, 422), ({"voter": "<script>"}, 422)])
def test_bad_votes_are_refused(site, change, status):
    client, store, _ = site
    story = pipeline.refresh(store, [{}])["stories"][0]["id"]
    assert client.post("/api/votes", json={"story_id": story, "voter": VOTER, "direction": 1, **change}).status_code == status


def test_vectors_are_reused_until_the_headline_changes(site):
    _, store, _ = site
    first = news()[0]
    store.add_articles([first])
    store.save_vectors([(first.id, np.ones(384))])
    store.add_articles([first])
    assert store.recent(0)[1][0] is not None
    first.title = "Earthquake in Turkey kills 300 people"
    store.add_articles([first])
    assert store.recent(0)[1][0] is None


def test_security_headers(site):
    headers = site[0].get("/").headers
    assert "script-src 'self'" in headers["content-security-policy"]
    assert headers["x-content-type-options"] == "nosniff"


def test_history_keeps_what_is_needed_to_judge_a_ranking_later(site, monkeypatch):
    _, store, feeds = site
    first = pipeline.refresh(store, [{}])["stories"][0]
    feeds["articles"] = [*news(), make(9, "Turkey earthquake kills 200, rescuers search rubble", "NPR", age_hours=3)]
    pipeline.refresh(store, [{}])
    with store._db() as db:
        rows = db.execute("SELECT score, outlets FROM story_days WHERE story_id = ?", (first["id"],)).fetchall()
        assert rows == [(first["score"], 2)]  # the first score of the day, not the better informed later one
    later = time.time() + 10 * 86400
    monkeypatch.setattr(pipeline.time, "time", lambda: later)
    feeds["articles"] = []
    pipeline.refresh(store, [{}])
    with store._db() as db:
        assert db.execute("SELECT count(*) FROM articles").fetchone()[0] == 0
        assert db.execute("SELECT count(*) FROM archive WHERE story_id = ?", (first["id"],)).fetchone()[0] == 3
        assert "summary" not in [c[1] for c in db.execute("PRAGMA table_info(archive)")]


def test_under_reported_is_hidden_until_its_claims_were_checked(site, monkeypatch):
    client, store, feeds = site
    feeds["articles"] = [*news(), make(8, "Ebola outbreak passes 7,000 deaths in DR Congo", "UN News", age_hours=40)]
    monkeypatch.setenv("NEWSMETRIC_GDELT", "1")
    monkeypatch.setattr(pipeline, "keep_up", lambda store, now: None)
    pipeline.refresh(store, [{}])
    digest = client.get("/api/digest").json()
    assert digest["under_reported"] == [] and not digest["under_reported_ready"]
    assert all("blind_spot" not in s and "Ebola" not in s["title"] for s in digest["stories"])
    assert store.claims() == []  # no history of 14 days, so nothing may be claimed

    claim = {"id": "c", "title": "A claim", "url": "https://a.test", "reason": "x", "separate": 1, "carried": 1, "sites": 9, "days": 14, "reports": []}
    monkeypatch.setattr(pipeline, "find_claims", lambda *_: ([claim], {"answers": {pipeline.FEW: 1}, "why_not": ""}))
    pipeline.refresh(store, [{}])
    assert client.get("/api/digest").json()["under_reported"] == [] and len(store.claims()) == 1
    monkeypatch.setattr(pipeline, "hand_check", lambda claims: {"passed": True})
    pipeline.refresh(store, [{}])
    assert [c["title"] for c in client.get("/api/digest").json()["under_reported"]] == ["A claim"]


def test_a_returning_reader_gets_the_new_toll(site):
    client, store, feeds = site
    flood = [make(20, "Floods in Peru kill 12 people", "BBC", age_hours=5), make(21, "12 people killed as floods hit Peru", "DW", age_hours=5)]
    feeds["articles"] = flood
    pipeline.refresh(store, [{}])
    feeds["articles"] = [*flood, make(22, "Floods in Peru kill 30 people", "NPR", age_hours=1), make(23, "30 people killed as floods hit Peru", "CNA", age_hours=1)]
    pipeline.refresh(store, [{}])
    [story] = client.get("/api/digest").json()["stories"]
    assert [c["value"] for c in story["changes"] if c["kind"] == "deaths"] == [12, 30]
    assert "30" in story["title"]  # the headline keeps up with the toll


def test_the_public_record_is_there_before_the_first_result(site):
    client, store, _ = site
    pipeline.refresh(store, [{}])
    track = client.get("/api/evolution").json()["track"]
    assert track["judged"] == 0 and track["next"] > time.time()


def test_public_mode_hides_what_was_saved_from_outlets_that_do_not_allow_it(site, monkeypatch):
    client, store, _ = site
    pipeline.refresh(store, [{}])
    monkeypatch.setenv("NEWSMETRIC_PUBLIC", "strict")
    pipeline.refresh(store, [{}])
    outlets = {source["outlet"] for s in client.get("/api/digest").json()["stories"] for source in client.get(f"/api/stories/{s['id']}").json()["sources"]}
    assert outlets <= {"BBC", "TechCrunch", "Variety", "Rolling Stone", "The Verge", "ScienceDaily", "NASA"}


def test_a_report_that_leaves_its_story_gets_an_id_of_its_own(site):
    _, store, feeds = site
    first = make(1, "Earthquake in Turkey kills 200 people", "BBC", age_hours=2)
    second = make(2, "At least 200 people killed in Turkey earthquake", "DW")
    feeds["articles"] = [first, second]
    assert [s["id"] for s in pipeline.refresh(store, [{}])["stories"]] == [first.id]
    first.title = "Striker signs new deal with Leeds United football club"  # the outlet reused the page for something else
    ids = [s["id"] for s in pipeline.refresh(store, [{}])["stories"]]
    assert len(ids) == 2 and len(set(ids)) == 2


def test_the_phone_app_may_ask_but_other_sites_may_not(site):
    client, _, _ = site
    allowed = lambda origin: client.get("/healthz", headers={"Origin": origin}).headers.get("access-control-allow-origin")  # noqa: E731
    assert allowed("capacitor://localhost") == "capacitor://localhost"
    assert allowed("https://evil.example") is None


def test_the_app_can_be_installed_and_opened_offline(site):
    client, _, _ = site
    manifest = client.get("/static/manifest.webmanifest").json()
    assert all(client.get(icon["src"]).status_code == 200 for icon in manifest["icons"])
    worker = client.get("/sw.js")
    assert worker.headers["content-type"].startswith("text/javascript")
    names = {p.name for p in (Path(pipeline.__file__).with_name("static")).glob("*.js")} - {"sw.js"}
    assert all(f'"{name[:-3]}"' in worker.text or f"/static/{name}" in worker.text for name in names)  # a missing file would break the app offline
