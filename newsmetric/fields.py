"""How big a story is within its own topic.

The world rubric asks about deaths, conflict and countries. That says nothing about a cup final, an album or
a discovery, so sport, culture, technology, science and business are judged on questions of their own.
World, politics, disaster and crime stories already fit the world rubric and keep it.
"""

import math
import re

from .copies import count_reports, coverage_reason
from .scoring import _RARE, NAMES, Score, _common, contributions, pickup_reason

FIELD_TOPICS = ("sport", "culture", "technology", "science", "business")
FIELD_WEIGHTS = {"coverage": 0.24, "reach": 0.12, "stakes": 0.24, "substance": 0.12, "rarity": 0.08, "pickup": 0.20}
FIELD_NAMES = {"coverage": "Coverage", "reach": "Reach", "stakes": "What is at stake",
               "substance": "Something happened", "rarity": "Rarity", "pickup": "Newsroom interest"}
FILLER_FACTOR = 0.35

_FILLER = re.compile(
    r"\?$|\?\s*[|–—-]|\b(?:odds|picks|predictions?|promo code|bonus bets|best bets|prop bets|fantasy|how to|where to (?:watch|buy|eat|stay)|"
    r"what to (?:know|watch|expect|read)|things (?:to|we)|quiz|most[- ]read|re-?imagined|resolutions?|gift guide|shop(?:ping)?|"
    r"deals?\s+(?:on|of the)|compared|review(?:ed)?|hands[- ]on|recipes?|horoscope|full schedule|timetable|photos|in pictures|"
    r"explainer|explained|tips|rumou?rs?|what if|power rankings|trade grades|"
    r"(?:best|biggest|greatest|top) .{3,40} (?:of|for|in) (?:20\d\d|the year)|the \d+ best|ranked|and more$)\b"
    r"|^\d+ (?:\w+ ){0,3}(?:ways|things|reasons|books|films|movies|shows|songs|apps?|tips|settings|places|questions)\b"
    r"|^(?:why|how|who|what|when|where|inside|meet|opinion|analysis|column|comment)\b(?!.*\b(?:dies|killed|wins?)\b)",
    re.I)
_TALK = re.compile(r"\b(?:says|said|hopes?|eyes?|could|may|might|expects?|plans?|set to|wants?|reveals?|insists?|believes?|urges?|"
                   r"denies|hints?|ready|looks?|aims?|ahead of|preview|reports?)\b", re.I)

# (high stakes, some stakes) for each topic
_STAKES = {
    "sport": (r"world cup|olympic\w*|grand slam|champions? league|championships?|finals?|titles?|gold|silver|trophy|world record|"
              r"retire[sd]?|retirement|sack(?:s|ed)|fired|trad(?:e|es|ed|ing)|blockbuster|doping|dies|dead|banned|suspend\w*",
              r"win(?:s|ning)?|won|beats?|victory|defeat(?:s|ed)?|lead(?:s|ers?)?|injur\w+|surgery|sign(?:s|ed|ing)?|transfer|appoint\w*|"
              r"replace[sd]?|draw|debut|record|coach|manager|captain|test|derby|qualif\w+"),
    "technology": (r"breach\w*|hack\w*|cyber ?attacks?|vulnerabilit\w+|exploits?|antitrust|ban(?:s|ned)?|courts?|judge|law|congress|senate|outage|"
                   r"fine[ds]?|lawsuits?|sues?|sued|acqui\w+|billions?|recalls?|regulat\w+|investigat\w+",
                   r"launch\w*|unveil\w*|releas\w+|chips?|models?|funding|raises|millions?|nvidia|openai|anthropic|google|apple|microsoft|meta|"
                   r"security|privacy|layoffs?|robots?"),
    "science": (r"outbreak|pandemic|epidemic|approv\w+|first evidence|discover\w*|breakthrough|cure|vaccines?|record (?:heat|temperature)|"
                r"kill(?:s|ed)|dead|deaths?|ban(?:s|ned)?|law|extinct\w*|landing|storms?|floods?",
                r"study|found|find(?:s|ing)?|astronomers|researchers|scientists|species|trials?|emissions|climate|mission|nasa|isro|"
                r"telescope|galaxy|evidence|reveal\w*|treatment|drug|patients|hospitals?"),
    "business": (r"tariffs?|interest rates?|central bank|rbi|fed|inflation|recession|bankrupt\w*|merg\w+|acqui\w+|takeover|billions?|ban(?:s|ned)?|"
                 r"sanctions?|defaults?|layoffs?|crash\w*|strikes?|stops? export\w*|export (?:ban|curbs?)|trade war|antitrust",
                 r"profits?|shares|stocks?|prices?|deals?|imports?|exports?|jobs|regulat\w+|ipo|gdp|investors?|funds?|markets?|sales|growth|oil|gold"),
    "culture": (r"dies|dead|died|death|oscars?|grammys?|emmys?|golden globes?|nobel|booker|pulitzer|charged|convicted|arrested|sues?|sued|"
                r"banned|denies certification|censor\w*|box office|honours list",
                r"albums?|announces?|premieres?|awards?|festival|releases?|hosts?|tour|cancel\w*|exhibition|museum|sequel|stream\w*|returns?"),
}
_STAKES = {topic: tuple(re.compile(rf"\b(?:{pattern})\b", re.I) for pattern in pair) for topic, pair in _STAKES.items()}


def field_parts(articles: list, topic: str, related: list | None = None,
                pickup: float | None = None) -> tuple[dict, dict]:
    """The questions, each 0 to 3, with a reason in words. `articles` need title, summary, outlet and region."""
    titles = [a.title for a in articles]
    texts = [f"{a.title}. {a.summary}" for a in articles]
    parts, why = {}, {}

    outlets, reports = len({a.outlet for a in [*articles, *(related or [])]}), count_reports([*articles, *(related or [])])
    regions = {a.region for a in articles if a.region}
    parts["coverage"] = min(3.0, 3 * math.log(max(1, reports)) / math.log(8))
    why["coverage"] = coverage_reason(outlets, reports)
    parts["reach"] = {0: 0.0, 1: 0.0, 2: 1.2, 3: 2.2}.get(len(regions), 3.0)
    why["reach"] = f"Reported in {len(regions)} regions of the world" if len(regions) > 1 else "Reported in one region"

    high, some = _STAKES[topic]
    if _common(high, titles, 0.4):
        parts["stakes"], why["stakes"] = 3.0 if _common(high, titles, 0.75) else 2.4, "A major kind of event in this topic"
    elif _common(some, titles, 0.4) or _common(high, texts, 0.5):
        parts["stakes"], why["stakes"] = 1.4, "Matters to people who follow this topic"
    else:
        parts["stakes"], why["stakes"] = 0.3, "No clear consequence found"

    if _common(_FILLER, titles, 0.5):
        parts["substance"], why["substance"] = 0.0, "A guide, list, question or promotion, not a report"
    elif _common(_TALK, titles, 0.5):
        parts["substance"], why["substance"] = 1.3, "Mostly what someone said or plans"
    else:
        parts["substance"], why["substance"] = 3.0, "Reports something that happened"

    rare = _common(_RARE, texts, 0.25)
    parts["rarity"], why["rarity"] = (2.5, "Described as a first or a record") if rare else (0.5, "Nothing marks it as unusual")
    if pickup is not None:
        parts["pickup"], why["pickup"] = pickup, pickup_reason(pickup)
    return parts, why


def field_total(parts: dict, weights: dict) -> float:
    total = 100 * sum(weights[k] * parts[k] for k in parts) / (3 * sum(weights[k] for k in parts))
    return total * (FILLER_FACTOR if parts["substance"] == 0 else 1)


def score_field(articles: list, topic: str, world: Score, factor: float, weights: dict | None = None,
                related: list | None = None, pickup: float | None = None, world_weights: dict | None = None) -> dict:
    """{"score", "parts"} for the page; the points of the parts add up to the score.

    `factor` is what the world ranking multiplied this topic by. Topics that keep the world rubric lose that discount here.
    """
    if topic in FIELD_TOPICS:
        weights = weights or FIELD_WEIGHTS
        parts, why = field_parts(articles, topic, related, pickup)
        names, total = FIELD_NAMES, field_total(parts, weights)
        raw = {k: weights[k] * parts[k] for k in parts}
    else:
        parts, why, names, total = world.parts, world.reasons, NAMES, world.total / factor
        raw = contributions(parts, "world", world_weights)
    share = total / max(sum(raw.values()), 1e-9)
    return {"score": round(total, 1),
            "parts": [{"key": k, "name": names[k], "level": round(parts[k], 2), "points": round(raw[k] * share, 1), "reason": why[k]}
                      for k in names if k in parts]}
