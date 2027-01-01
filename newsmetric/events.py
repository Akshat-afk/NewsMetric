"""Group articles that report the same event, and events that belong to the same story.

The first version clustered on meaning alone with no time limit, which produced topics
("cricket", 582 articles over 218 days) instead of events. Two changes fix that:
shared words count as well as meaning, and articles far apart in time cannot be grouped.
Places count too: a cholera outbreak in Mozambique is not the Ebola outbreak in DR Congo.
"""

import numpy as np
from sklearn.cluster import AgglomerativeClustering
from sklearn.feature_extraction.text import TfidfVectorizer

from .places import countries_in

MEANING_WEIGHT = 0.7
DISTANCE_THRESHOLD = 0.62  # lower = smaller, stricter events
WINDOW_HOURS = 72
DIFFERENT_PLACE_PENALTY = 0.12
STORY_LEAD, STORY_REST = 0.40, 0.30  # how close an event must be to a story's main event, and to the rest on average
_YEARLESS = r"(?u)\b(?!20\d\d\b)\w\w+\b"  # "in 2027" links everything in January


def group_events(texts: list[str], vectors: np.ndarray, times: np.ndarray,
                 threshold: float = DISTANCE_THRESHOLD, window_hours: float = WINDOW_HOURS) -> list[list[int]]:
    """Return lists of article positions, one list per event. `times` is unix seconds."""
    count = len(texts)
    if count < 2:
        return [[i] for i in range(count)]
    try:
        words = TfidfVectorizer(stop_words="english", sublinear_tf=True, dtype=np.float32).fit_transform(texts)
        shared = (words @ words.T).toarray()
    except ValueError:  # nothing but stop words
        shared = np.zeros((count, count), dtype=np.float32)
    distance = 1 - (MEANING_WEIGHT * (vectors @ vectors.T) + (1 - MEANING_WEIGHT) * shared)
    distance = np.clip(distance, 0, 2)
    places = [countries_in(t) for t in texts]
    named = sorted(set().union(*places))
    if named:
        mentions = np.array([[c in found for c in named] for found in places], dtype=np.float32)
        has_place = mentions.any(axis=1)
        distance[(mentions @ mentions.T == 0) & has_place[:, None] & has_place[None, :]] += DIFFERENT_PLACE_PENALTY
    times = np.asarray(times, dtype=float)
    distance[np.abs(times[:, None] - times[None, :]) > window_hours * 3600] = 2
    np.fill_diagonal(distance, 0)
    labels = AgglomerativeClustering(
        n_clusters=None, metric="precomputed", linkage="average", distance_threshold=threshold
    ).fit_predict(distance)
    groups: dict[int, list[int]] = {}
    for position, label in enumerate(labels):
        groups.setdefault(int(label), []).append(position)
    return list(groups.values())


def lead_article(members: list[int], vectors: np.ndarray) -> int:
    """The member closest to the middle of the event: its most typical headline."""
    block = vectors[members]
    return members[int(np.argmax(block @ block.mean(axis=0)))]


def story_closeness(centres: np.ndarray, texts: list[str]) -> np.ndarray:
    """How much two events have in common beyond what any two news stories do.

    The average story is taken out of every event first. Without that, everything that mentions India and the new
    year looks alike: one live "story" held 68 unrelated articles.
    """
    unit = centres / np.maximum(np.linalg.norm(centres, axis=1, keepdims=True), 1e-9)
    own = unit - unit.mean(axis=0) * len(unit) / (len(unit) + 50)  # a handful of events says little about the average
    own /= np.maximum(np.linalg.norm(own, axis=1, keepdims=True), 1e-9)
    try:
        words = TfidfVectorizer(stop_words="english", sublinear_tf=True, token_pattern=_YEARLESS).fit_transform(texts)
        shared = (words @ words.T).toarray()
    except ValueError:  # nothing but stop words
        shared = np.zeros((len(texts), len(texts)))
    return 0.5 * (own @ own.T) + 0.5 * shared


def group_stories(centres: np.ndarray, texts: list[str], places: list[set], order: list[int]) -> list[list[int]]:
    """Link related events into stories, so one big story takes one slot.

    An event joins a story when both name the same country and it fits the story's main event and, on average,
    all of its events. Being close to just one of them is not enough: that is how chains form.
    `order` lists event positions, most important first. Stories and their members come back in that order.
    """
    if not order:
        return []
    close = story_closeness(centres, texts)
    stories: list[list[int]] = []
    for event in order:
        best, best_fit = None, 0.0
        for story in stories:
            if not places[event] & places[story[0]] or close[event, story[0]] < STORY_LEAD:
                continue
            rest = close[event, story].mean()
            if rest >= STORY_REST and close[event, story[0]] + rest > best_fit:
                best, best_fit = story, close[event, story[0]] + rest
        if best is None:
            stories.append([event])
        else:
            best.append(event)
    return stories
