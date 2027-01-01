"""Score an event on the project's six-part rubric (testing/image.png), each part 0 to 3.

A seventh part, newsroom interest, is learned (see learn.py). It is left out until something has been learned.

Every part has a fixed scale, so a score means the same thing today and tomorrow, and every
part says in words what it was based on. The earlier version rescaled each batch and could
not be compared between days.
"""

import math
import re
import time
from dataclasses import dataclass

from .copies import count_reports, coverage_reason
from .places import GLOBAL_RE, countries_in

WEIGHTS = {"severity": 0.28, "scope": 0.22, "coverage": 0.25, "novelty": 0.08, "persistence": 0.09, "cascading": 0.08,
           "pickup": 0.11}
NAMES = {"severity": "Severity", "scope": "Reach", "coverage": "Coverage", "novelty": "Rarity",
         "persistence": "Lasting effect", "cascading": "Knock-on effects", "pickup": "Newsroom interest"}

# "Important to the world" is not the same as "popular", so these topics count for less.
TOPIC_FACTOR = {"sport": 0.45, "culture": 0.5, "crime": 0.85}

_UNITS = {w: i for i, w in enumerate(
    "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen "
    "sixteen seventeen eighteen nineteen twenty".split())}
_VAGUE = {"dozens": 24, "scores": 40, "hundreds": 200, "thousands": 2000}  # read cautiously
_NUM = r"(?P<n>(?:two|three|four|five|six) dozen|\d{1,3}(?:,\d{3})+|\d{1,6}|" + "|".join([*list(_UNITS)[1:], *_VAGUE]) + r")"
_DEAD = r"(?:dead|killed|dies?|died|deaths|bodies|drown(?:ed)?|martyred|beheaded|lives|fatalities|people dead)"
_QUALIFIER = r"(?:(?:at least|more than|over|about|around|nearly|up to|as many as|some|another)\s+)?"
_TOLL = [
    # "23 people killed", "30 dead", "nine civilians were killed"
    re.compile(rf"\b{_NUM}(?!\s*(?:%|per cent|percent|years?|yrs?|days?|months?|hours?|-year|million|billion|crore|lakh))"
               rf"(?:[\s-]+(?!(?:injured|wounded|after|when|where|who|as|in|and|but|while|missing|hurt|arrested|year)\b)[a-z'’-]+){{0,3}}?\s+"
               rf"(?:(?:have|has|had|were|was|are|feared|reported|been)\s+){{0,3}}{_DEAD}\b", re.I),
    # "kills at least 23", "killing 9", "claims 12 lives"
    re.compile(rf"\b(?:kill(?:s|ed|ing)?|behead(?:s|ed|ings? of)?|massacre of|death toll[a-z ]{{0,25}}?)\s+{_QUALIFIER}{_NUM}"
               rf"(?![\s-]*(?:%|per cent|percent|years?|days?|months?|hours?|million|billion|crore|lakh|injured|wounded|missing|hurt|homeless|attacks?))\b", re.I),
    re.compile(rf"\bclaim(?:s|ed|ing)\s+{_QUALIFIER}{_NUM}\s+lives\b", re.I),
]
_PAST = re.compile(r"\b(?:since|anniversary|years? ago|a year on|one year on|(?:last|past|previous) (?:year|winter|summer|season|decade)|each year|every year|annual(?:ly)?|(?:in|over) (?:the (?:last|past) )?\d+ years|in (?:19|20)\d\d|history|archives?|"
                   r"memorials?|mourners|bereaved|remember(?:s|ed|ing)?|commemorat\w+)\b", re.I)
# A court ruling is today's news about deaths that are not. These words say nothing about the age of the story itself.
_COURT = re.compile(r"\b(?:re-?trials?|trials?|sentenced|convicted|verdict)\b", re.I)
# A sentence of background: an event with an old date, or how long something had been true.
_BACKGROUND = re.compile(r"\b(?:9/11|(?:january|february|march|april|may|june|july|august|september|october|november|december) \d{1,2},? (?P<year>(?:19|20)\d\d)|"
                         r"september 11(?:th)?(?: attacks)?|(?:from|between|since|back in) (?P<since>(?:19|20)\d\d)|for the (?:past|last) \d+ years|years? ago|decades? ago)\b", re.I)
# One private person. Sad, but it does not touch the world, unless the person leads a country. "National", "student" and "driver"
# also describe grids, protests and strikes, so those words count only right before what happened to that person.
_FATE = (r"(?:['’]s (?:death|murder|body|killing|family)|(?: \w+){0,2} (?:drowns?|drowned|dies|died|killed|dead|shot|stabbed|murdered|missing|arrested|detained|jailed|"
         r"deported|rescued|injured|beaten|found|wins|won))\b")
_ONE_PERSON = re.compile(r"\b(?:man|woman|boy|girl|teenager|toddler|hiker|swimmer|actress|singer|rapper|influencer|comedian|footballer|cricketer|celebrity|husband|wife|"
                         r"actor(?! strike)|couple(?! of)|ex-minister|former (?:mp|minister|lawmaker|senator|mayor))\b"
                         rf"|\b(?:\w+(?:an|ese|ish|[iy]|ch) national|(?<!national )(?:student|driver|teacher|tourist|mother|father|son|daughter|baby))(?! (?:protest|strike|walkout|union|group|bod)\w*){_FATE}", re.I)
_LEADER = r"(?:president(?! of the (?:club|board|university|company))|prime minister|\bPM\b|premier|chancellor|king|queen|pope|emperor|supreme leader|head of state)"
_HIGH_OFFICE = re.compile(rf"(?<!vice[- ])\b{_LEADER}\b", re.I)
_AGREEMENT = r"(?:treaty|trade (?:deal|agreement|pact)|accord|convention|alliance|peace (?:deal|agreement)|constitution)"
_DECISION = re.compile(
    rf"\b(?:ends?|ended|scraps?|suspends?|terminat\w+|cancels?|withdraws?|pull(?:s|ed)? out|quits?|leaves|exits?|removes?|expels?|exclu(?:des?|ded|sion)|signs?|ratif\w+|revokes?)\b.{{0,60}}\b{_AGREEMENT}\b"
    rf"|\b{_AGREEMENT}\b.{{0,25}}\b(?:ends|expires|scrapped|suspended|terminated|signed|ratified|enters? (?:into )?force|takes effect)\b"
    rf"|\b(?:government|coalition|parliament|cabinet|bank)\b.{{0,15}}\b(?:collapses?|dissolved?|falls|toppled|fails|nationali[sz]ed|shut down)\b"
    rf"|\b(?:dissolves?|topples?|nationali[sz]es?)\b.{{0,25}}\b(?:government|parliament|cabinet|bank)\b"
    rf"|(?<!vice[- ])\b{_LEADER}\b.{{0,40}}\b(?:ousted|impeached|sentenced|convicted|jailed|resigns|resigned|arrested|deposed|overthrown|removed from office)\b", re.I)
_DEATH_WORD = re.compile(r"\b(?:killed|kills|killing|behead\w*|dead|deadly|deaths?|fatal(?:ly)?|dies|died|murder(?:ed)?|massacre)\b", re.I)

_CONFLICT = re.compile(r"\b(?:(?<!cold )(?<!trade )(?<!tariff )(?<!price )(?<!culture )(?<!star )wars?|air ?strikes?|(?:strikes?|attacks?) on|invasion|invade[sd]?|missiles?|nuclear|coup|genocide|"
                       r"terror(?:ist)? attack|hijack\w*|militants?|bombing|martial law|massacre|drone (?:attacks?|strikes?))\b", re.I)
_EMERGENCY = re.compile(r"\b(?:famine|state of emergency|declares? (?:state of )?emergency|epidemic|pandemic|outbreak|earthquake|"
                        r"tsunami|avalanche|landslides?|mudslides?|tornado|cyclone|hurricane|typhoon)\b", re.I)
_DISRUPTIVE = re.compile(r"\b(?:tariffs?|sanctions?|bans?|banned|banning|evacuat\w+|floods?|storms?|tornado|wildfires?|outage|"
                         r"cyber ?attacks?|hack(?:s|ed)?|data breach|layoffs?|recession|crisis|shutdown|protests?|ceasefire|"
                         r"clashes|curfew|blackouts?|shortages?|collapse[sd]?|hostages?|refugees?|attack(?:s|ed)?|truce|"
                         r"emergency|threat(?:s|ens?)?|plunge[sd]?|crash(?:es|ed)?|blasts?|explosion|trapped|rescue (?:teams?|ops|operations?)|stranded|buri(?:es|ed)|derail\w*|capsiz\w+)\b", re.I)
_NATIONAL = re.compile(r"\b(?:parliament|president(?:ial)?|prime minister|chancellor|supreme court|congress|senate|nationwide|"
                       r"national|country's|federal|central bank|cabinet|general election|PM|Lok Sabha|minister)\b", re.I)
_RARE = re.compile(r"\b(?:unprecedented|first time|first[- ]ever|historic|landmark|groundbreaking|record[- ](?:high|low|breaking)|"
                   r"breaks? records?|(?:worst|biggest|largest|deadliest|warmest|hottest|highest|lowest)\b.{0,30}\b(?:in|since|ever|on record)|"
                   r"never before|coup|assassinat\w+|ousted|abdicat\w+|declares? war|invasion|invades?|emergency meeting)\b", re.I)
_ROUTINE = re.compile(r"\b(?:annual|anniversary|weekly|daily|every year|new year(?:'s|’s)?|schedule|preview|year in review|"
                      r"explained|explainer|what to know|what are the|why |how |who am i|things to|recap|best of|timetable|inaugurat\w+)\b", re.I)
_LONG = re.compile(r"\b(?:(?:for|until|till|through)[a-z ]{0,20}(?:\d+ years|20[3-9]\d)|permanent(?:ly)?|generations?|constitution(?:al)?|treaty|"
                   r"climate change|wars?|legislation|new law|signs? (?:bill|law|order)|signs? .{0,40}\b(?:bill|law|order|act|ban)\b|"
                   r"act gets|annex\w*|independence)\b", re.I)
_MEDIUM = re.compile(r"\b(?:months?|weeks?|ongoing|continu(?:es|ing)|tariffs?|sanctions?|ceasefire|truce|ban(?:s|ned)?|reform|deal|"
                     r"escalat\w+|election|ruling|crisis|outbreak)\b", re.I)
_SECTORS = {
    "the economy": r"econom(?:y|ic)|markets?|stocks?|trade|tariffs?|inflation|jobs|investors?|recession|exports?|imports?",
    "energy": r"oil|gas|energy|power grid|fuel|electricity|opec",
    "security": r"military|army|troops|missiles?|war|strikes? on|defen[cs]e|militants?|terror\w*|nuclear|security",
    "diplomacy": r"sanctions?|diplomat\w*|foreign minister|treaty|united nations|u\.?n\.?|nato|allies|ambassador|negotiat\w+",
    "health": r"health|hospitals?|disease|virus|outbreak|cholera|vaccines?|medical",
    "migration": r"refugees?|migrants?|displaced|asylum|stranded|fled|flee(?:ing)?",
    "food and water": r"food|famine|crops?|farm\w*|drought|water supply",
    "transport": r"flights?|airports?|airlines?|railways?|shipping|ports?|highways?|roads? closed",
    "climate": r"climate|emissions|warming|el ni[nñ]o|record (?:heat|temperature)",
    "law and rights": r"court|law|legislation|rights|constitution\w*|ban(?:s|ned)?",
}
_SECTORS = {name: re.compile(rf"\b(?:{pattern})\b", re.I) for name, pattern in _SECTORS.items()}


@dataclass
class Score:
    total: float           # 0 to 100
    parts: dict            # part -> 0..3
    reasons: dict          # part -> plain sentence
    countries: list
    touches: list          # every sector the event mentions, for "For you"


def pickup_reason(level: float) -> str:
    if level >= 2.25:
        return "The kind of story newsrooms in other regions usually pick up"
    return "Sometimes picked up in other regions" if level >= 1.2 else "Rarely picked up outside its own region"


def contributions(parts: dict, topic: str, weights: dict | None = None) -> dict:
    """Points each part adds to the total. They sum to it, so the page can draw the score honestly."""
    weights = {k: (weights or WEIGHTS)[k] for k in parts}
    factor = TOPIC_FACTOR.get(topic, 1.0) * 100 / (3 * sum(weights.values()))
    return {k: round(weights[k] * parts[k] * factor, 1) for k in parts}


def damped(pickup: float, severity: float) -> float:
    """Newsroom interest, held back when nothing serious happened: many newsrooms ran it, but it changes little."""
    return pickup * (0.4 + 0.6 * min(1.0, severity / 1.2))


def looks_back(article) -> bool:
    """Whether the headline is about the past. "In 2026" is, in 2027. "In 2027" is not."""
    year = time.gmtime(article.published).tm_year
    return bool(_PAST.search(re.sub(r"\bin (20\d\d)\b", lambda m: m[0] if int(m[1]) < year else "", article.title, flags=re.I)))


def about_now(article) -> str:
    """The headline, and the sentences of the summary that are not background."""
    year = time.gmtime(article.published).tm_year
    kept = []
    for sentence in re.split(r"(?<=[.!?;])\s+", article.summary or ""):
        old = next((m for m in _BACKGROUND.finditer(sentence) if int(m["year"] or m["since"] or 0) < year - 1), None)
        if not old:
            kept.append(sentence)
    return f"{article.title}. {' '.join(kept)}"


def _number(text: str) -> int:
    word = text.lower()
    if word.endswith(" dozen"):
        return 12 * _UNITS[word.split()[0]]
    return _UNITS.get(word) or _VAGUE.get(word) or int(word.replace(",", ""))


def death_toll(text: str) -> tuple[int, str]:
    """Largest number of deaths the text ties to this event, with words for it. (0, "") if none.

    An exact number beats "dozens", which in a summary is often dozens of something else.

    Only numbers next to a word for death count. The old score used the largest number
    anywhere, so years, cricket totals and ID strings all looked like disasters.
    """
    exact, vague = (0, ""), (0, "")
    for sentence in re.split(r"(?<=[.!?;])\s+", text):
        if _PAST.search(sentence) or _COURT.search(sentence):
            continue
        for pattern in _TOLL:
            for match in pattern.finditer(sentence):
                raw = match.group("n")
                value = _number(raw)
                if re.fullmatch(r"(?:19|20)\d\d", raw):  # a year
                    continue
                if raw.lower() in _VAGUE:
                    vague = max(vague, (value, f"{raw.capitalize()} of deaths reported"))
                else:
                    exact = max(exact, (value, f"{_plural(value, 'death')} reported"))
    return exact if exact[0] else vague


def agreed_toll(articles: list) -> tuple[int, str, int]:
    """The death toll of an event: (deaths, words for it, how many outlets support it).

    Each outlet speaks once, with its newest figure, and its headline counts before its summary. The answer is the highest
    figure that two outlets agree on within a tenth: tolls rise, and outlets that are behind should not hold it down. With
    no agreement it is the newest exact figure.
    """
    says = {}
    for a in sorted(articles, key=lambda a: a.published):
        toll = death_toll(a.title)
        toll = toll if toll[0] else death_toll(a.summary or "")
        if toll[0]:
            says[a.outlet] = (*toll, a.published, toll[1].split()[0].lower() not in _VAGUE)
    if not says:
        return 0, "", 0
    claims = [c for c in says.values() if c[3]] or list(says.values())
    support = {c[0]: sum(abs(o[0] - c[0]) <= max(1, 0.1 * c[0]) for o in claims) for c in claims}
    agreed = [c for c in claims if support[c[0]] >= 2 and c[0] > 3] or [c for c in claims if support[c[0]] >= 2]
    best = max(agreed, key=lambda c: c[0]) if agreed else max(claims, key=lambda c: c[2])
    return best[0], best[1], support[best[0]]


def headline_strength(title: str) -> int:
    """2 when the headline itself gives a death toll, 1 when it names the conflict or emergency, else 0."""
    if death_toll(title)[0]:
        return 2
    return int(bool(_CONFLICT.search(title) or _EMERGENCY.search(title)))


def _common(pattern, texts, share=0.34) -> bool:
    """True when the pattern appears in at least a third of the event's articles."""
    return sum(bool(pattern.search(t)) for t in texts) >= max(1, share * len(texts))


def _plural(count, word):
    return f"{count:,} {word}" + ("" if count == 1 else "s")


def score_event(articles: list, topic: str, has_outlets: bool = True, related: list | None = None,
                pickup: float | None = None, weights: dict | None = None) -> Score:
    """`articles` need title, summary, outlet, region and published. `related` holds articles on other events of the same
    story: they count for coverage only. Set has_outlets=False for data with no publisher column: coverage is then
    left out instead of guessed."""
    titles = [a.title for a in articles]
    texts = [about_now(a) for a in articles]
    past = sum(looks_back(a) for a in articles) >= max(1, 0.5 * len(articles))
    old_deaths = past or _common(_COURT, titles, 0.5)
    parts, reasons = {}, {}

    # Severity
    toll = agreed_toll(articles)[:2] if not old_deaths else (0, "")
    soft = topic in ("sport", "culture")
    if toll[0] and not soft:
        value, why = min(3.0, 1.3 + 0.85 * math.log10(toll[0])), toll[1]
    elif not soft and not old_deaths and _common(_DEATH_WORD, texts):
        value, why = 1.3, "Loss of life reported"
    else:
        value, why = 0.0, "Looks back at an earlier event" if past else "No deaths or major disruption reported"
    if not soft:
        if _common(_CONFLICT, titles) and not past:
            floor, label = 2.0, "Involves armed conflict or a serious threat of it"
        elif _common(_EMERGENCY, titles) and not past:
            floor, label = 2.0, "A major emergency"
        elif not past and (_common(_DISRUPTIVE, texts) or _common(_CONFLICT, texts) or _common(_EMERGENCY, texts)):
            floor, label = 1.2, "Causes disruption beyond those directly involved"
        else:
            floor, label = 0.0, ""
        if floor > value:
            value, why = floor, label
        elif floor == 2.0:
            value = min(3.0, value + 0.4)
        if value < 1.6 and not past and _common(_DECISION, titles, 0.3):
            value, why = 1.6, "A decision that changes how countries or their people are governed"
    alone = (toll[0] <= 1 and _common(_ONE_PERSON, titles, 0.5) and not _common(_HIGH_OFFICE, titles) and not _common(_DECISION, titles, 0.3)
             and not _common(_CONFLICT, titles) and not _common(_EMERGENCY, titles))
    if alone and value > 0.8:
        value, why = 0.8, "Concerns one person"
    parts["severity"], reasons["severity"] = value, why

    # Scope
    per_text = [countries_in(t) for t in texts]
    need = max(1, 0.25 * len(texts))
    places = {c for found in per_text for c in found if sum(c in f for f in per_text) >= need}
    places = sorted(places, key=lambda c: -sum(c in f for f in per_text))
    regions = {a.region for a in articles if a.region}
    value = {0: 0.4, 1: 0.9, 2: 1.8}.get(len(places), 2.2)
    if len(places) <= 1 and _common(_NATIONAL, texts, 0.5):
        value = max(value, 1.5)
    if _common(GLOBAL_RE, texts, 0.3):
        value += 0.5
    if has_outlets and len(regions) >= 3:
        value += 0.4
    parts["scope"] = min(1.0 if alone else 3.0, value)
    if alone:
        reasons["scope"] = "Concerns one person"
    elif len(places) >= 2:
        others = len(places) - 2
        reasons["scope"] = f"Involves {' and '.join(places)}" if not others else (
            f"Involves {places[0]}, {places[1]} and {others} other {'country' if others == 1 else 'countries'}")
    elif parts["scope"] >= 1.5:
        reasons["scope"] = f"National reach in {places[0]}" if places else "National or international reach"
    else:
        reasons["scope"] = f"Within {places[0]}" if places else "No wider reach found"

    # Coverage
    outlets, reports = len({a.outlet for a in [*articles, *(related or [])]}), count_reports([*articles, *(related or [])])
    parts["coverage"] = min(3.0, 3 * math.log(max(1, reports)) / math.log(12))
    reasons["coverage"] = coverage_reason(outlets, reports) + (f" in {len(regions)} regions" if len(regions) > 1 and reports >= outlets else "")

    # Novelty
    if _common(_RARE, texts, 0.2):
        parts["novelty"], reasons["novelty"] = 2.4, "Described as a first, a record or highly unusual"
    elif past or _common(_ROUTINE, titles, 0.5):
        parts["novelty"], reasons["novelty"] = 0.0, "Scheduled, recurring or looking back"
    else:
        parts["novelty"], reasons["novelty"] = 1.0, "Nothing marks it as unusual"

    # Persistence
    hours = (max(a.published for a in articles) - min(a.published for a in articles)) / 3600
    if _common(_LONG, texts, 0.25):
        value, why = 2.4, "Likely to matter for years"
    elif _common(_MEDIUM, texts, 0.25):
        value, why = 1.6, "Likely to run for weeks or months"
    else:
        value, why = 0.5, "Looks like a one-day story"
    if hours >= 30 and len(articles) >= 4:
        value = min(3.0, value + 0.5)
        why = f"Already in the news for {round(hours)} hours" if why.startswith("Looks") else why
    parts["persistence"], reasons["persistence"] = (0.3 if past or soft else value), (
        "Looks like a one-day story" if past or soft else why)

    # Cascading
    hit = [name for name, pattern in _SECTORS.items() if _common(pattern, texts, 0.25)]
    parts["cascading"] = 0.0 if soft else float(min(3, max(0, len(hit) - 1)))
    reasons["cascading"] = ("Touches " + ", ".join(hit[:3]) if parts["cascading"] else "No knock-on effects found")

    if pickup is not None:
        parts["pickup"], reasons["pickup"] = damped(pickup, parts["severity"]), pickup_reason(pickup)
    weights = {k: w for k, w in (weights or WEIGHTS).items() if k in parts and (has_outlets or k != "coverage")}
    total = 100 * sum(weights[k] * parts[k] for k in weights) / (3 * sum(weights.values()))
    total *= TOPIC_FACTOR.get(topic, 1.0)
    if not has_outlets:
        del parts["coverage"], reasons["coverage"]
    return Score(round(total, 1), {k: round(v, 2) for k, v in parts.items()}, reasons, places, hit)
