"""The website: one page, the digest, and the few things readers can send back.

Readers are anonymous. A vote carries a random id made in the browser. Opens arrive as "this story was opened, that one
above it was not", with no id at all. Addresses are used in memory to limit abuse and are never stored.
"""

import gzip
import json
import logging
import os
import threading
import time
from collections import defaultdict
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Annotated, Literal

from fastapi import FastAPI, HTTPException, Request, Response
from fastapi.middleware.cors import CORSMiddleware
from fastapi.middleware.gzip import GZipMiddleware
from fastapi.responses import FileResponse, JSONResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, Field

from .exam import results as exam_results
from .hindsight import DAY, start_of, track_record, window
from .pipeline import refresh
from .store import Store

log = logging.getLogger(__name__)
MAX_BODY = 4096
STATIC = Path(__file__).with_name("static")
SECURITY_HEADERS = {
    "Content-Security-Policy": "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; "
                               "connect-src 'self'; img-src 'self' data:; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'; "
                               "frame-ancestors 'none'",
    "X-Content-Type-Options": "nosniff",
    "Referrer-Policy": "no-referrer",
}
# The phone app carries its own copy of the page, so its requests come from these addresses instead of from the site.
PHONE_APP = ["capacitor://localhost", "https://localhost", "http://localhost"]


class Vote(BaseModel):
    story_id: str = Field(min_length=1, max_length=32)
    voter: str = Field(pattern=r"^[A-Za-z0-9-]{16,64}$")
    direction: Literal[-1, 0, 1]


StoryId = Annotated[str, Field(min_length=1, max_length=32)]


class Opens(BaseModel):
    pairs: list[tuple[StoryId, StoryId]] = Field(min_length=1, max_length=5)  # (opened, skipped above it)


class Limit:
    """At most `most` per `seconds` for each address, counted in memory."""

    def __init__(self, most: int, seconds: int):
        self.most, self.seconds = most, seconds
        self.window, self.counts, self.lock = 0, defaultdict(int), threading.Lock()

    def allow(self, request: Request, amount: int = 1) -> None:
        window = int(time.time() // self.seconds)
        address = request.client.host if request.client else ""
        with self.lock:
            if window != self.window:
                self.window = window
                self.counts.clear()
            self.counts[address] += amount
            if self.counts[address] > self.most:
                raise HTTPException(429, "Too many requests. Try again later.")


def card(story: dict) -> dict:
    """What the list needs. The rest is fetched when a reader opens the story's details."""
    bar = lambda parts: [[p["name"], p["points"]] for p in parts if p["points"] > 0]  # noqa: E731
    part = {p["key"]: p for p in story["parts"]}
    reasons = [part["severity"]["reason"]] if part["severity"]["level"] > 0 else []
    reasons += [part["scope"]["reason"]] + [part[k]["reason"] for k in ("novelty", "persistence") if part[k]["level"] >= 2]
    return {
        **{k: story[k] for k in ("id", "title", "summary", "topic", "interests", "score", "countries", "touches",
                                 "outlet_count", "report_count", "regions", "first", "updated")},
        "field": story["field"]["score"], "severity": part["severity"]["level"], "url": story["sources"][0]["url"], "outlet": story["sources"][0]["outlet"],
        "language": story["sources"][0].get("language"),
        "changes": [{k: d[k] for k in ("at", "kind", "value", "text") if k in d} for d in story["developments"]],
        "bar": bar(story["parts"]), "field_bar": bar(story["field"]["parts"]), "why": reasons[:3],
    }


class Digests:
    """The current digest, ready to send. Read from the database again only when a refresh has replaced it."""

    def __init__(self, store: Store):
        self.store, self.lock = store, threading.Lock()
        self.stamp, self.stories, self.body, self.packed = None, {}, b"", b""

    def load(self) -> bool:
        stamp = self.store.digest_stamp()
        if stamp is None:
            return False
        with self.lock:
            if stamp != self.stamp:
                digest = self.store.digest()
                self.stories = {s["id"]: s for s in digest["stories"]}
                try:
                    cards = [card(s) for s in digest["stories"]]
                except (KeyError, IndexError):  # written by an older version; the next refresh replaces it
                    return False
                ready = digest.get("under_reported_ready", False)  # a digest saved by an older version has no proof for its claims
                self.body = json.dumps({**digest, "stories": cards, "under_reported_ready": ready,
                                        "under_reported": digest["under_reported"] if ready else []}, ensure_ascii=False, separators=(",", ":")).encode()
                self.packed = gzip.compress(self.body, 6)
                self.stamp = stamp
        return True


def default_db() -> str:
    return os.environ.get("NEWSMETRIC_DB", "var/newsmetric.db")


def create_app(db_path: str | None = None, refresh_minutes: float | None = None) -> FastAPI:
    """refresh_minutes=0 turns the background refresh off (run `newsmetric refresh` from cron instead)."""
    if refresh_minutes is None:
        refresh_minutes = float(os.environ.get("NEWSMETRIC_REFRESH_MINUTES", "30"))
    store = Store(db_path or default_db())
    digests = Digests(store)
    votes, opens = Limit(200, 3600), Limit(600, 3600)
    stop = threading.Event()
    track = {"stamp": None, "body": None}

    def keep_fresh():
        while not stop.is_set():
            try:
                refresh(store)
            except Exception:  # noqa: BLE001 - the site keeps serving the last digest
                log.exception("Refresh failed")
            stop.wait(refresh_minutes * 60)

    @asynccontextmanager
    async def lifespan(_app):
        if refresh_minutes > 0:
            threading.Thread(target=keep_fresh, daemon=True, name="refresh").start()
        yield
        stop.set()

    app = FastAPI(title="NewsMetric", lifespan=lifespan, docs_url=None, redoc_url=None, openapi_url=None)

    app.add_middleware(GZipMiddleware, minimum_size=1000)
    app.add_middleware(CORSMiddleware, allow_origins=PHONE_APP, allow_methods=["GET", "POST"], allow_headers=["Content-Type"])

    @app.middleware("http")
    async def add_headers(request, call_next):
        size = request.headers.get("content-length", "")
        if request.method == "POST" and (not size.isdigit() or int(size) > MAX_BODY):
            return JSONResponse({"detail": "Body missing or too large."}, status_code=413)
        response = await call_next(request)
        response.headers.update(SECURITY_HEADERS)
        # The scripts import each other, so an old one next to a new one would break the page: always ask if it changed.
        fixed = request.url.path.startswith("/static/fonts/")
        response.headers["Cache-Control"] = "public, max-age=31536000, immutable" if fixed else "no-cache"
        return response

    @app.get("/")
    def page():
        return FileResponse(STATIC / "index.html")

    @app.get("/sw.js")
    def offline_worker():  # at the top, because a worker only looks after addresses below its own
        return FileResponse(STATIC / "sw.js", media_type="text/javascript")

    @app.get("/api/digest")
    def digest(request: Request):
        if not digests.load():
            return JSONResponse({"status": "collecting"}, status_code=202)
        tag = f'"{digests.stamp}"'
        if request.headers.get("if-none-match") == tag:
            return Response(status_code=304, headers={"ETag": tag})
        headers = {"ETag": tag, "Vary": "Accept-Encoding"}
        if "gzip" in request.headers.get("accept-encoding", ""):
            return Response(digests.packed, media_type="application/json", headers={**headers, "Content-Encoding": "gzip"})
        return Response(digests.body, media_type="application/json", headers=headers)

    def story_or_404(story_id: str) -> dict:
        digests.load()
        if story_id not in digests.stories:
            raise HTTPException(404, "That story is no longer in the digest.")
        return digests.stories[story_id]

    @app.get("/api/stories/{story_id}")
    def details(story_id: str):
        story = story_or_404(story_id)
        return {k: story[k] for k in ("id", "parts", "field", "sources", "related", "developments")}

    @app.post("/api/votes", status_code=204)
    def vote(body: Vote, request: Request):
        votes.allow(request)
        store.vote(story_or_404(body.story_id), body.voter, body.direction)

    @app.post("/api/opens", status_code=204)
    def opened(body: Opens, request: Request):
        opens.allow(request, len(body.pairs))
        store.add_opens(body.pairs, time.time())

    @app.get("/api/evolution")
    def evolution():
        digests.load()
        if track["stamp"] != digests.stamp or not track["body"]:  # changes only with a refresh
            days = store.unjudged_days()
            track.update(stamp=digests.stamp, exam=exam_results(store.exams()), body={**track_record(store.judged_scores()),
                                                    "since": start_of(days[0]) if days else None,
                                                    "next": window(days[0])[1] if days else time.time() + 8 * DAY})
        return {**store.history(), "track": track["body"], "exam": track["exam"]}

    @app.get("/healthz")
    def health():
        stamp = store.digest_stamp()
        return {"ok": stamp is not None, "generated_at": stamp}

    app.mount("/static", StaticFiles(directory=STATIC), name="static")
    return app
