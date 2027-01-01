"""Give each event one topic, from the article link, the feed's section, or its meaning."""

import re
from collections import Counter
from functools import lru_cache
from urllib.parse import urlsplit

import numpy as np

from .embed import embed

TOPICS = {
    "world": ("World and conflict", [
        "military strikes, war and armed conflict between countries", "ceasefire and peace talks, diplomacy and sanctions",
        "president and foreign ministers talk with other countries, ambassador at the United Nations", "militants attack soldiers, rebels and airstrikes"]),
    "politics": ("Politics and public affairs", [
        "parliament passes a law, government and opposition parties", "election campaign and candidates, vote counting",
        "supreme court ruling on government policy", "minister appointed or resigns, political party dispute",
        "government scheme, local administration, hospitals, schools and railway services"]),
    "business": ("Business and economy", [
        "stock markets, shares and investors", "inflation, interest rates, jobs and economic growth",
        "company profits, merger, chief executive", "trade tariffs, imports, exports and oil prices"]),
    "technology": ("Technology", [
        "artificial intelligence company launches a new model", "smartphones, software, apps and social media platforms",
        "cyberattack and data breach of computer systems", "semiconductor chips and tech companies"]),
    "science": ("Science, health and climate", [
        "scientists discover in a new study", "disease outbreak, vaccines and public health", "space telescope and NASA mission",
        "climate change, record temperatures and the environment"]),
    "disaster": ("Disasters and accidents", [
        "earthquake, flood, avalanche or storm kills people, rescuers search", "plane, train or bus crash kills passengers",
        "building collapse or fire leaves many dead and injured", "severe weather warning and evacuation"]),
    "crime": ("Crime and courts", [
        "police arrest a suspect over a murder", "man sentenced to prison for fraud", "shooting, stabbing, police investigate death",
        "court trial of an accused killer"]),
    "sport": ("Sport", [
        "football club signs player, match result and manager", "cricket test match, batter scores century",
        "NFL, NBA and college basketball game", "tennis, Olympics, Formula 1 championship"]),
    "culture": ("Culture and lifestyle", [
        "actor, film, music and celebrity news", "travel, food, fashion and lifestyle advice",
        "new year celebrations and fireworks", "quirky human interest story about a hobby or pet"]),
}

_PATHS = [
    ("sport", r"sports?|football|cricket|tennis|nfl|nba|soccer|college-football|f1|golf|rugby"),
    ("culture", r"entertainment|culture|arts?|lifestyle|life-style|trending|celebrity|movies|music|travel|food|fashion|viral"),
    ("business", r"business|economy|markets?|money|companies|industry"),
    ("technology", r"technology|tech|gadgets|ai"),
    ("science", r"science|health|environment|climate|wellness"),
]
_PATHS = [(topic, re.compile(rf"(?:^|/)(?:{words})(?:/|$)", re.I)) for topic, words in _PATHS]


def _from_path(url: str) -> str:
    path = urlsplit(url).path
    return next((topic for topic, pattern in _PATHS if pattern.search(path)), "")


@lru_cache(maxsize=1)
def _prototypes():
    keys = [key for key, (_, lines) in TOPICS.items() for _ in lines]
    return keys, embed([line for _, lines in TOPICS.values() for line in lines])


def classify(vector: np.ndarray, articles: list) -> str:
    """Topic for an event. Meaning decides; sections given by publishers are votes that nudge it."""
    keys, prototypes = _prototypes()
    vector = vector / max(float(np.linalg.norm(vector)), 1e-9)
    scores = {key: -1.0 for key in TOPICS}
    for key, value in zip(keys, prototypes @ vector):
        scores[key] = max(scores[key], float(value))
    votes = Counter(filter(None, (a.topic or _from_path(a.url) for a in articles)))
    for key, count in votes.items():
        if key in scores:
            # sport and culture sections are reliable; "business" and "health" pages carry general news
            scores[key] += (0.6 if key in ("sport", "culture") else 0.15) * count / len(articles)
    for key in ("sport", "culture"):
        if not votes[key]:  # these count for less, so do not guess them lightly
            scores[key] -= 0.08
    return max(scores, key=scores.get)
