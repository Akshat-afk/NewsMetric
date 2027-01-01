import time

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
    monkeypatch.setattr(pipeline, "fetch_all", lambda sources: (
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
    assert sum(p["points"] for p in stories[0]["parts"]) == pytest.approx(stories[0]["score"], abs=0.5)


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
