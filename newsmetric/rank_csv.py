"""Rank a CSV of articles with the same scoring as the live site.

Needs a Heading column. Article, NewsType, Date and Outlet are used when present.
"""

from types import SimpleNamespace

import numpy as np
import pandas as pd

from .embed import embed
from .events import group_events
from .scoring import score_event
from .text import clean_text
from .topics import TOPICS, classify

_TOPIC_NAMES = {"sports": "sport", "tech": "technology", "entertainment": "culture", "lifestyle": "culture",
                "economy": "business", "poli": "politics", "enter": "culture", "life": "culture"}


def read_csv(path) -> pd.DataFrame:
    # cp1252 before latin-1: latin-1 accepts any byte, so it would hide the right answer
    for encoding in ("utf-8", "cp1252", "latin-1"):
        try:
            return pd.read_csv(path, encoding=encoding)
        except UnicodeDecodeError:
            continue
    raise ValueError(f"Could not read {path}")


def rank_csv(path) -> pd.DataFrame:
    data = read_csv(path)
    if "Heading" not in data.columns:
        raise ValueError("The CSV needs a Heading column.")
    for column in ("Article", "NewsType", "Date", "Outlet"):
        if column not in data.columns:
            data[column] = ""
    for column in ("Heading", "Article"):
        data[column] = data[column].map(clean_text)
    data = data[data["Heading"] != ""].drop_duplicates("Article" if (data["Article"] != "").all() else ["Heading", "Article"])
    data = data.reset_index(drop=True)
    if data.empty:
        return data
    has_outlets = bool(data["Outlet"].map(clean_text).ne("").any())
    dates = pd.to_datetime(data["Date"], errors="coerce", format="mixed", utc=True)
    known = dates.notna()
    times = np.where(known, (dates - pd.Timestamp(0, tz="UTC")).dt.total_seconds(), 0.0)

    articles = [
        SimpleNamespace(title=row.Heading, summary=row.Article[:600], outlet=clean_text(row.Outlet), region="", url="",
                        topic=_topic(row.NewsType), published=float(stamp))
        for row, stamp in zip(data.itertuples(), times)
    ]
    texts = [f"{a.title}. {a.summary[:200]}" for a in articles]
    vectors = embed(texts)
    data["Event"], data["Topic"], data["Score"], data["Why"] = 0, "", 0.0, ""
    for number, members in enumerate(group_events(texts, vectors, times)):
        group = [articles[i] for i in members]
        topic = classify(vectors[members].mean(axis=0), group)
        score = score_event(group, topic, has_outlets=has_outlets)
        data.loc[members, "Event"] = number
        data.loc[members, "Topic"] = TOPICS[topic][0]
        data.loc[members, "Score"] = score.total
        data.loc[members, "Why"] = "; ".join(score.reasons[k] for k in ("severity", "scope", "cascading"))
    data["ArticlesInEvent"] = data.groupby("Event")["Event"].transform("size")
    return data.sort_values(["Score", "Event"], ascending=[False, True], kind="stable").reset_index(drop=True)


def _topic(value) -> str:
    name = clean_text(value).lower()
    name = _TOPIC_NAMES.get(name, name)
    return name if name in TOPICS else ""
