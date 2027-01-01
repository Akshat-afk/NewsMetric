"""Grave news that few outlets report.

Coverage raises a story in the world ranking, so something terrible that only two outlets noticed can sink. This finds
those. The tests are plain facts on purpose: words such as "war" or "attack" also flag feuds over Christmas lights.
"""

import re

import numpy as np

from .scoring import _PAST, agreed_toll

MANY_DEATHS = 10
FEW_REPORTS = 3
TIME_TO_NOTICE = 6 * 3600   # a story this young may simply be new
WIDELY_COVERED = 6          # separate reports
SAME_MATTER = 0.24          # closeness to a widely covered story that makes this a side story of it

_GRAVE = re.compile(
    r"\b(?:(?:attempted|failed|military) coup|coup (?:attempt|d['’]?[eé]tat)|famine|massacres?|ethnic cleansing|genocide|mass graves?|"
    r"(?:cholera|ebola|measles|mpox|marburg|polio) (?:outbreak|epidemic|cases|spreads|kills)|(?:outbreak|epidemic) of|"
    r"(?:abduct|kidnap)(?:s|ed|ped|pings?)? (?:of )?(?:at least |more than |over )?(?:dozens|hundreds|\d{2,})|"
    r"(?:\d{1,3}(?:,\d{3})+|thousands|tens of thousands|hundreds of thousands|millions?) (?:of )?(?:people |civilians |residents |families )?"
    r"(?:\w+ )?(?:displaced|flee|fled|forced to flee|evacuated|starv\w+|face (?:hunger|famine|starvation)))\b", re.I)
_NOT_A_REPORT = re.compile(r"\?|^(?:why|how|what|opinion|analysis|remembering|inside|summary)\b|\bin review\b|"
    r"\b1[89]\d\d\b|\b(?:monument|museum|film|novel|documentary|anniversary|news in brief)\b", re.I)
REGIONS = ("Europe", "North America", "Latin America", "Middle East & Africa", "India", "Asia-Pacific")


def grave(title: str, main: list) -> str:
    """Why this is grave, in words, or "" when it is not."""
    titles = [a.title for a in main]
    if _NOT_A_REPORT.search(title) or sum(bool(_PAST.search(t)) for t in titles) * 2 >= len(titles):
        return ""
    reports = [a for a in main if not _NOT_A_REPORT.search(a.title)]  # "Why ..." pieces count the dead of a whole season
    toll, words, _ = agreed_toll(reports)
    if toll >= MANY_DEATHS:
        return words
    found = next((m for t in (a.title for a in reports) if (m := _GRAVE.search(t))), None)
    return f"Headline reports: {found[0].lower()}" if found else ""


def blind_spot(title: str, main: list, others: list, reports: int, now: float) -> dict | None:
    """Facts for the page if this story is grave, old enough to have been noticed, and reported by few."""
    everyone = [*main, *others]
    if reports > FEW_REPORTS or now - min(a.published for a in main) < TIME_TO_NOTICE:
        return None
    reason = grave(title, main)
    if not reason:
        return None
    seen = {a.region for a in everyone}
    return {"reason": reason, "missing": [r for r in REGIONS if r not in seen]}


def drop_side_stories(stories: list[dict], closeness: np.ndarray) -> None:
    """A report about one family in a disaster that everyone covers is not a blind spot. `closeness` is between main events."""
    wide = [i for i, s in enumerate(stories) if s["report_count"] >= WIDELY_COVERED]
    for i, story in enumerate(stories):
        if story.get("blind_spot") and any(
                set(stories[j]["countries"]) & set(story["countries"]) and closeness[i, j] >= SAME_MATTER for j in wide):
            story["blind_spot"] = None
