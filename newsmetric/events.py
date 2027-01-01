"""Group articles that report the same event, and events that belong to the same story.

The first version clustered on meaning alone with no time limit, which produced topics
("cricket", 582 articles over 218 days) instead of events. Two changes fix that:
shared words count as well as meaning, and articles far apart in time cannot be grouped.
Places count too: a cholera outbreak in Mozambique is not the Ebola outbreak in DR Congo.
"""

import numpy as np
from scipy.sparse import csr_matrix
from scipy.sparse.csgraph import connected_components
from sklearn.cluster import AgglomerativeClustering
from sklearn.feature_extraction.text import TfidfVectorizer

from .places import countries_in

MEANING_WEIGHT = 0.7
DISTANCE_THRESHOLD = 0.62  # lower = smaller, stricter events
WINDOW_HOURS = 72
DIFFERENT_PLACE_PENALTY = 0.12
STORY_SIMILARITY = 0.57  # true links sat above 0.57 and false ones below 0.54 on live news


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


def group_stories(centres: np.ndarray, places: list[set], order: list[int]) -> list[list[int]]:
    """Link related events into stories, so one big story takes one slot.

    Events join when they are similar and share a country. Linking to any member, not only to the
    top one, keeps a story whole when scores shift between refreshes. `order` lists event positions,
    most important first. Stories and their members come back in that order.
    """
    if not order:
        return []
    block = centres[order] / np.maximum(np.linalg.norm(centres[order], axis=1, keepdims=True), 1e-9)
    similar = block @ block.T >= STORY_SIMILARITY
    named = sorted(set().union(*(places[i] for i in order)))
    mentions = np.array([[name in places[i] for name in named] for i in order], dtype=np.float32).reshape(len(order), -1)
    linked = similar & (mentions @ mentions.T > 0)
    _, labels = connected_components(csr_matrix(linked), directed=False)
    stories: dict[int, list[int]] = {}
    for position, label in zip(order, labels):
        stories.setdefault(int(label), []).append(position)
    return list(stories.values())
