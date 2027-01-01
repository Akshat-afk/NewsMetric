"""Which stories turned out to matter, and did the ranking see it coming?

Every day the app saves the first score of each story. A week later it looks back: a story lasted if at least
LASTING_OUTLETS outlets still published on it 3 to 7 days after that day. The definition was fixed on 1 January 2027,
before there was anything to judge.

Two uses. The track record is shown to readers whether it flatters the ranking or not. And the judged stories teach the
ranking, in the same shape as the newsroom examples: the day takes the place of the hidden region.
"""

import calendar
import time
from collections import defaultdict

DAY = 86400
FIRST_DAY, LAST_DAY = 3, 7
LASTING_OUTLETS = 2
DAYS_RUNNING = 4      # of the 5 days looked back on. A computer that was off sees every story end.
TOP = 10


def start_of(day: str) -> float:
    return float(calendar.timegm(time.strptime(day, "%Y-%m-%d")))


def window(day: str) -> tuple[float, float]:
    """The days on which a story saved on `day` has to come back."""
    start = start_of(day)
    return start + FIRST_DAY * DAY, start + (LAST_DAY + 1) * DAY


def judge_days(store, now: float) -> int:
    """Settle every day that is old enough. Returns how many days were judged."""
    days = store.unjudged_days()
    running = set(store.days_saved())
    judged = 0
    for day in days:
        begin, end = window(day)
        if now < end:
            continue
        seen = sum(time.strftime("%Y-%m-%d", time.gmtime(begin + n * DAY)) in running for n in range(LAST_DAY - FIRST_DAY + 1))
        store.judge_day(day, begin, end if seen >= DAYS_RUNNING else None)
        judged += seen >= DAYS_RUNNING
    return judged


def track_record(rows: list[tuple]) -> dict:
    """How many of each day's top ten lasted, next to the ten with the most outlets and to all stories.

    `rows` holds (day, title, score, outlets, later outlets) for judged stories.
    """
    by_day = defaultdict(list)
    for day, title, score, outlets, later in rows:
        by_day[day].append((title, score, outlets, later >= LASTING_OUTLETS, later))
    days = []
    for day, stories in sorted(by_day.items(), reverse=True):
        if len(stories) < 2 * TOP:
            continue
        top = sorted(stories, key=lambda s: -s[1])[:TOP]
        rival = sorted(stories, key=lambda s: (-s[2], s[0]))[:TOP]
        missed = max((s for s in stories if s not in top and s[3]), key=lambda s: s[4], default=None)
        days.append({"day": day, "top": sum(s[3] for s in top), "most_outlets": sum(s[3] for s in rival),
                     "all": round(TOP * sum(s[3] for s in stories) / len(stories), 1), "stories": len(stories),
                     "top_stories": [{"title": s[0], "lasted": s[3]} for s in top],
                     "missed": missed and missed[0]})
    total = len(days)
    mean = lambda key: round(sum(d[key] for d in days) / total, 1) if total else None  # noqa: E731
    return {"days": days, "top": mean("top"), "most_outlets": mean("most_outlets"), "all": mean("all"), "judged": total}


def examples(rows: list[dict]) -> list[dict]:
    """Judged stories as learning examples. Each story teaches once, on the first day it was seen."""
    found = {}
    for r in sorted(rows, key=lambda r: r["day"]):
        if r["story"] not in found:
            found[r["story"]] = {"event": r["story"], "region": r["day"], "topic": r["topic"], "newest": start_of(r["day"]),
                                 "picked_up": int(r["later"] >= LASTING_OUTLETS), "parts": r["parts"], "vector": r["vector"]}
    return list(found.values())
