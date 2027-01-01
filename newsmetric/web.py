"""The website: one page, a JSON digest and a vote endpoint."""

import logging
import os
import threading
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Literal

from fastapi import FastAPI, HTTPException
from fastapi.responses import FileResponse, JSONResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, Field

from .pipeline import refresh
from .store import Store

log = logging.getLogger(__name__)
STATIC = Path(__file__).with_name("static")
SECURITY_HEADERS = {
    "Content-Security-Policy": "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; "
                               "connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; "
                               "frame-ancestors 'none'",
    "X-Content-Type-Options": "nosniff",
    "Referrer-Policy": "no-referrer",
}


class Vote(BaseModel):
    story_id: str = Field(min_length=1, max_length=32)
    voter: str = Field(pattern=r"^[A-Za-z0-9-]{16,64}$")
    direction: Literal[-1, 0, 1]


def default_db() -> str:
    return os.environ.get("NEWSMETRIC_DB", "var/newsmetric.db")


def create_app(db_path: str | None = None, refresh_minutes: float | None = None) -> FastAPI:
    """refresh_minutes=0 turns the background refresh off (run `newsmetric refresh` from cron instead)."""
    if refresh_minutes is None:
        refresh_minutes = float(os.environ.get("NEWSMETRIC_REFRESH_MINUTES", "30"))
    store = Store(db_path or default_db())
    stop = threading.Event()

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

    @app.middleware("http")
    async def add_headers(request, call_next):
        response = await call_next(request)
        response.headers.update(SECURITY_HEADERS)
        if request.url.path.startswith("/api/") or request.url.path == "/":
            response.headers["Cache-Control"] = "no-cache"
        return response

    @app.get("/")
    def page():
        return FileResponse(STATIC / "index.html")

    @app.get("/api/digest")
    def digest():
        found = store.digest()
        if found is None:
            return JSONResponse({"status": "collecting"}, status_code=202)
        return found

    @app.post("/api/votes", status_code=204)
    def vote(body: Vote):
        story = next((s for s in (store.digest() or {"stories": []})["stories"] if s["id"] == body.story_id), None)
        if story is None:
            raise HTTPException(404, "That story is no longer in the digest.")
        store.vote(story, body.voter, body.direction)

    @app.get("/healthz")
    def health():
        found = store.digest()
        return {"ok": found is not None, "generated_at": found and found["generated_at"]}

    app.mount("/static", StaticFiles(directory=STATIC), name="static")
    return app
