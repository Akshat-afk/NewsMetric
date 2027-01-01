"""Is a grave story really under-reported? Three answers: widely reported, few reports found, or cannot tell.

The first version looked at the last 72 hours of our own outlets and called a late follow-up "reported by 1 of 78 outlets",
when 74 had reported the event five days earlier. Now a claim needs 14 days of our own headlines and of GDELT's, compares
events instead of articles, and carries its proof. When in doubt an older report counts as the same event, because hiding
a true claim does less harm than showing a false one.

Nothing is shown to readers until enough claims have been checked by hand in a search engine the app does not use.
"""

import re
import time
from types import SimpleNamespace
from urllib.parse import urlsplit

from .blindspots import _GRAVE, MANY_DEATHS
from .copies import count_reports
from .outside import LOOK_BACK_DAYS, SPECIFIC, completeness, kinds_in, places_in
from .places import COUNTRY_NAMES
from .scoring import _COURT, _PAST, death_toll

WIDELY, FEW, UNKNOWN = "widely reported", "few reports found", "cannot tell"
WIDE = 6                 # separate reports, anywhere
WIDE_COPIES = 25         # sites that carried it, copies included. One agency text in 25 papers was not overlooked
COMPLETE = 0.95          # share of GDELT's files that must have been read
MOST_COMPARED = 60       # different headlines looked at before the answer is plainly "widely"
SHOWN = 10
# The pass mark from docs/PLAN.md.
NEEDED, NEEDED_DAYS, NEEDED_RIGHT = 30, 5, 0.9

_NAME = re.compile(r"(?<![.!?:]\s)(?<!^)\b[A-Z][a-zà-ÿ]{3,}(?:-[A-Z]\w+)?\b")
_NOT_A_NAME = set("""Islamic State Christmas Year People President Minister Police Army Officials Government World News Health Death Killed Dead Least
    Attack Attacks January February March April June July August September October November December Monday Tuesday Wednesday Thursday Friday Saturday
    Sunday Northern Southern Eastern Western Central South North East West Republic Democratic United States Headline Catholics Christians Muslims
    Governorship Candidate Campaign Suspends Stampede Outbreak Cases Deaths Capital Bring Home Fear Stirring Resolve Militants Behead""".split())


_COUNTRY_WORDS = {word for name in COUNTRY_NAMES for word in re.findall(r"\w+", name)}


def names_in(title: str) -> set[str]:
    """Words that look like the name of a place or person, such as Ebonyi. Countries are compared separately.

    Where a headline Writes Most Words Like This, capitals say nothing, so it gives no names.
    """
    long = re.findall(r"[^\W\d_]{4,}", title)
    if sum(w[0].isupper() for w in long) > len(long) / 2:
        return set()
    return {n for n in _NAME.findall(title) if n not in _NOT_A_NAME and n not in _COUNTRY_WORDS and not kinds_in(n)}


def event_of(articles: list, countries: list[str]) -> dict:
    """What a report has to have in common with a story: a kind of event, and a country or a name."""
    titles = [a.title for a in articles]
    counted = [kinds_in(t) for t in titles]
    kinds = {k for found in counted for k in found if sum(k in f for f in counted) >= max(1, len(titles) / 3)}
    return {"kinds": kinds & set(SPECIFIC) or kinds - {"deaths"} or kinds, "countries": set(countries) | set().union(*(places_in(t) for t in titles)),
            "names": set().union(*(names_in(t) for t in titles)), "toll": max(death_toll(t)[0] for t in titles),
            "first": min(a.published for a in articles)}


def same_event(event: dict, title: str, kinds: set, places: set, published: float) -> bool:
    shared = event["kinds"] & kinds
    names = {n for n in event["names"] if n in title}
    if not shared or not (names or event["countries"] & places):
        return False
    if shared & set(SPECIFIC) or names:
        return True
    # "Attack" and "Nigeria" fit many events. Two that clearly differ are kept apart: far apart in time, or in the number of dead.
    toll = death_toll(title)[0]
    far = abs(published - event["first"]) > 3 * 86400
    return not far and not (toll and event["toll"] and max(toll, event["toll"]) > 2 * min(toll, event["toll"]))


def _site(url: str) -> str:
    return urlsplit(url).netloc.lower().removeprefix("www.")


class Evidence:
    """Fourteen days of headlines, ours and GDELT's. Loaded once for all the claims of a refresh."""

    def __init__(self, store, now: float):
        since = now - LOOK_BACK_DAYS * 86400
        self.days = [time.strftime("%Y-%m-%d", time.gmtime(now - n * 86400)) for n in range(1, LOOK_BACK_DAYS + 1)]
        ran = set(store.days_saved())
        self.own_days = sum(d in ran for d in self.days)
        self.outside_share = completeness(store, now)
        self.rows, own_sites = [], set()
        for outlet, title, url, published in store.headlines(since):
            own_sites.add(outlet)
            if kinds := kinds_in(title):
                self.rows.append({"outlet": outlet, "site": _site(url), "title": title, "url": url, "published": published,
                                  "kinds": kinds, "places": places_in(title), "sites": 1, "ours": True})
        self.rows += [{**r, "outlet": r["site"], "ours": False} for r in store.outside_headlines(since)]
        self.sites = len(own_sites) + store.outside_sites()

    @property
    def complete(self) -> bool:
        return self.own_days >= LOOK_BACK_DAYS - 1 and self.outside_share >= COMPLETE

    def why_not(self) -> str:
        return (f"Our own history covers {self.own_days} of the last {LOOK_BACK_DAYS} days, "
                f"and {self.outside_share:.0%} of GDELT's files for them were read.")


def check(event: dict, evidence: Evidence) -> dict:
    """{"answer", "reports", "separate", "carried", "sites", "days"}. `reports` links one article for each separate wording."""
    found, wordings = {}, set()
    for r in evidence.rows:
        if same_event(event, r["title"], r["kinds"], r["places"], r["published"]):
            words = " ".join(re.findall(r"\w+", r["title"].lower()))
            if r["ours"] or words not in wordings:  # one article from each of our outlets, and each wording once from elsewhere
                found.setdefault(r["site"], r)
            wordings.add(words)
    reports = sorted(found.values(), key=lambda r: r["published"])
    compared = [SimpleNamespace(outlet=r["site"], title=r["title"], summary="") for r in reports[:MOST_COMPARED]]
    separate = count_reports(compared)
    carried = sum(r["sites"] for r in found.values())
    answer = WIDELY if separate >= WIDE or carried >= WIDE_COPIES else FEW if evidence.complete else UNKNOWN
    return {"answer": answer, "separate": separate, "carried": carried, "sites": evidence.sites, "days": LOOK_BACK_DAYS,
            "reports": [{k: r[k] for k in ("outlet", "title", "url", "published")} for r in reports[:SHOWN]]}


def unseen_by_us(evidence: Evidence, now: float) -> list[dict]:
    """Grave events of the last three days that GDELT lists and none of our outlets has: {"id", "title", "reason", "event", ...}."""
    found = []
    for r in sorted(evidence.rows, key=lambda r: -r["published"]):
        if r["ours"] or r["lang"] != "en" or now - r["published"] > 3 * 86400 or now - r["published"] < 6 * 3600 or _PAST.search(r["title"]) or _COURT.search(r["title"]):
            continue
        toll, words = death_toll(r["title"])
        grave = _GRAVE.search(r["title"])
        if toll < MANY_DEATHS and not grave:
            continue
        article = SimpleNamespace(**{k: r[k] for k in ("title", "published", "url")})
        event = event_of([article], sorted(r["places"]))
        if any(same_event(event, o["title"], o["kinds"], o["places"], o["published"]) for o in evidence.rows if o["ours"]):
            continue
        if any(same_event(f["event"], r["title"], r["kinds"], r["places"], r["published"]) for f in found):
            continue
        found.append({"id": "out-" + re.sub(r"\W", "", r["url"])[-20:], "title": r["title"], "url": r["url"], "site": r["site"],
                      "reason": words if toll >= MANY_DEATHS else f"Headline reports: {grave[0].lower()}", "event": event})
    return found


def find_claims(store, candidates: list[tuple[dict, list]], now: float) -> tuple[list[dict], dict]:
    """(claims that hold, how the check went). `candidates` holds (story, its main articles)."""
    evidence = Evidence(store, now)
    claims, answers = [], {WIDELY: 0, FEW: 0, UNKNOWN: 0}
    wanted = [(s["id"], s["title"], s["sources"][0]["url"], s["blind_spot"]["reason"], event_of(articles, s["countries"]), "ours") for s, articles in candidates]
    if evidence.complete:
        wanted += [(u["id"], u["title"], u["url"], u["reason"], u["event"], "elsewhere") for u in unseen_by_us(evidence, now)]
    for story_id, title, url, reason, event, origin in wanted:
        result = check(event, evidence)
        answers[result["answer"]] += 1
        if result["answer"] == FEW:
            claims.append({"id": story_id, "title": title, "url": url, "reason": reason, "origin": origin, **result})
    return claims, {"answers": answers, "complete": evidence.complete, "why_not": "" if evidence.complete else evidence.why_not()}


def hand_check(claims: list[dict]) -> dict:
    """Whether the claims checked by hand so far pass the mark that lets readers see the list."""
    judged = [c for c in claims if c["correct"] is not None]
    right, days = sum(c["correct"] for c in judged), len({c["day"] for c in judged})
    return {"checked": len(judged), "right": right, "days": days,
            "passed": len(judged) >= NEEDED and days >= NEEDED_DAYS and right >= NEEDED_RIGHT * len(judged)}
