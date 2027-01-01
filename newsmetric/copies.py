"""How many separate reports stand behind a story.

Four outlets that print the same agency text are one report, not four confirmations. Feeds almost never name the
agency (1% of items when this was written), so copies are found by their words: a long run of identical words, or
nearly the whole headline. Rewritten copies are missed, so the true number of separate reports can be lower.
"""

import math
import re

SAME_RUN = 10          # independent reports of one event shared up to 9 words in a row, mostly names and quotes
HEADLINE_SHARE = 0.75  # of the shorter headline
MIN_HEADLINE_RUN = 6

_WORD = re.compile(r"\w+")


def _runs(words: list[str], size: int) -> set[tuple]:
    return {tuple(words[i:i + size]) for i in range(len(words) - size + 1)}


def _same_text(a: tuple, b: tuple) -> bool:
    (title_a, runs_a), (title_b, runs_b) = a, b
    if runs_a & runs_b:
        return True
    size = max(MIN_HEADLINE_RUN, math.ceil(HEADLINE_SHARE * min(len(title_a), len(title_b))))
    return bool(_runs(title_a, size) & _runs(title_b, size))


def count_reports(articles: list) -> int:
    """Outlets, counting those that share text as one."""
    texts = {}
    for a in articles:
        title, summary = _WORD.findall(a.title.lower()), _WORD.findall((a.summary or "").lower())
        texts.setdefault(a.outlet, []).append((title, _runs(title, SAME_RUN) | _runs(summary, SAME_RUN)))
    groups: list[list[str]] = []
    for outlet, mine in texts.items():
        linked = [g for g in groups if any(_same_text(x, y) for other in g for x in mine for y in texts[other])]
        groups = [g for g in groups if g not in linked] + [[outlet, *(o for g in linked for o in g)]]
    return len(groups)


def coverage_reason(outlets: int, reports: int) -> str:
    found = f"{outlets} outlet{'' if outlets == 1 else 's'}"
    return found if reports >= outlets else f"{found}, {reports} separate report{'' if reports == 1 else 's'}"
