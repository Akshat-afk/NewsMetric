"""Give each event one topic, from the article link, the feed's section, or its meaning."""

import re
from collections import Counter
from functools import lru_cache
from urllib.parse import urlsplit

import numpy as np

from .embed import embed
from .scoring import _LEADER, _common, death_toll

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


SECTIONS = ("sport", "culture", "technology", "science", "business", "politics")
# How much a publisher's own section counts. Business pages carry a lot of general news.
_SECTION_TRUST = {"sport": 0.6, "culture": 0.6, "technology": 0.35, "science": 0.35, "politics": 0.35, "business": 0.2}
_MIN_PER_SECTION = 30
# What a headline says outright. A law about smoking is politics, not health, and so is a president in court.
_LAW = re.compile(r"\b(?:laws?|legislation|bill|act|ban)\b.{0,60}\b(?:(?:comes?|enters?|goes) into (?:force|effect)|enters force|takes effect|passed|signed|enacted)\b"
                  r"|\b(?:pass(?:es|ed)?|signs?|signed|enact(?:s|ed)?|approves?|adopts?|repeals?)\b.{0,60}\b(?:laws?|legislation|bill|act)\b"
                  rf"|(?<!vice[- ])\b{_LEADER}\b.{{0,40}}\b(?:sentenced|convicted|jailed|impeached|acquitted|on trial)\b", re.I)
_HOLIDAY = r"(?:new year(?:[’']s)?(?: eve| day)?|christmas|diwali|eid|carnival|hogmanay)"
_PARTY = re.compile(rf"\b{_HOLIDAY}\b.{{0,40}}\b(?:fireworks|celebrations?|festivit\w+|parades?|revell?ers)\b|\b(?:fireworks|celebrations?|festivit\w+|parades?|revell?ers)\b.{{0,40}}\b{_HOLIDAY}\b"
                    r"|\b(?:welcomes?|ushers? in|rings? in|greets?)\b.{0,20}\b20\d\d\b", re.I)
_TROUBLE = re.compile(r"\b(?:injur\w+|wound\w+|kill\w*|dead|die[sd]?|attack\w*|blast|explo\w+|fire|arrest\w*|stamped\w+|crush|storms?|tornado|floods?|chaos|ban(?:s|ned)?|cancel\w*)\b", re.I)
_PLAIN = 1.0  # enough to decide


def _hand_written(vectors: np.ndarray) -> np.ndarray:
    """Best match with the example lines above, one column per topic."""
    keys, prototypes = _prototypes()
    keys = np.array(keys)
    scores = vectors @ prototypes.T
    return np.stack([scores[:, keys == topic].max(axis=1) for topic in TOPICS], axis=1)


def learn_sections(articles: list, vectors: np.ndarray):
    """Learn topics from the sections newsrooms put their own articles in. None when there are too few.

    On outlets the model had not seen, this was right 76% of the time and the example lines 69%.
    No feed has a section for war, disasters or crime, so those are learned from clear matches with the lines.
    """
    counts = Counter(a.topic for a in articles)
    if any(counts[s] < _MIN_PER_SECTION for s in SECTIONS):
        return None
    from sklearn.linear_model import LogisticRegression

    rows, labels = [], []
    general = [i for i, a in enumerate(articles) if not a.topic]
    for i, article in enumerate(articles):
        if article.topic in SECTIONS:
            rows.append(vectors[i])
            labels.append(article.topic)
    if general:
        scores, names = _hand_written(vectors[general]), list(TOPICS)
        ordered = np.sort(scores, axis=1)
        for row, i in enumerate(general):
            best = names[int(scores[row].argmax())]
            if best not in SECTIONS and ordered[row, -1] - ordered[row, -2] > 0.04:
                rows.append(vectors[i])
                labels.append(best)
    keys, prototypes = _prototypes()
    return LogisticRegression(C=10, max_iter=2000, class_weight="balanced").fit(
        np.vstack([np.array(rows), prototypes]), labels + list(keys))


def classify(vector: np.ndarray, articles: list, model=None) -> str:
    """Topic for an event. Meaning decides; the sections publishers chose are votes that nudge it."""
    vector = vector / max(float(np.linalg.norm(vector)), 1e-9)
    if model is not None:
        scores = dict(zip(model.classes_, model.predict_proba(vector[None])[0]))
    else:
        scores = dict(zip(TOPICS, _hand_written(vector[None])[0].astype(float)))
    votes = Counter(filter(None, (a.topic or _from_path(a.url) for a in articles)))
    for key, count in votes.items():
        if key in scores:
            scores[key] += _SECTION_TRUST[key] * count / len(articles)
    titles = [a.title for a in articles]
    if not votes["sport"]:
        if _common(_LAW, titles, 0.3) and max(scores, key=scores.get) != "business":  # newsrooms file trade laws under business
            scores["politics"] += _PLAIN
        elif _common(_PARTY, titles, 0.5) and not _common(_TROUBLE, titles) and not any(death_toll(t)[0] for t in titles):
            scores["culture"] += _PLAIN
    if model is None:
        for key in ("sport", "culture"):
            if not votes[key]:  # these count for less, so do not guess them lightly
                scores[key] -= 0.08
    return str(max(scores, key=scores.get))
