"""What the rest of the world reported: grave headlines from GDELT, to check a claim before it is shown.

GDELT lists the articles it finds on news sites worldwide, in files of about half a megabyte that appear eight times an
hour, and allows any use of them. Reading them all is about 120 MB a day, so this is off until NEWSMETRIC_GDELT=1. Only
headlines about grave events are kept, each wording once. See docs/PLAN.md, third plan, step 2.
"""

import calendar
import gzip
import hashlib
import json
import logging
import os
import re
import time

import httpx

from .feeds import USER_AGENT, canonical_url
from .places import countries_in
from .text import clean_text
from .translate import _PLACES

log = logging.getLogger(__name__)

ADDRESS = "https://data.gdeltproject.org/gdeltv3/gal/{}.gal.json.gz"
MINUTES = (1, 2, 16, 17, 31, 32, 46, 47)  # of every hour, when measured on two days
AVERAGE_BYTES = 620_000
MAX_BYTES = 12_000_000
LOOK_BACK_DAYS = 14
SETTLE = 2 * 3600     # a file that is missing this long after its time will not come
CATCH_UP = 24 * 3600  # how far back a normal refresh reads. Older gaps need `newsmetric backfill`
LANGUAGES = ("en", "es", "fr", "ar")

# What kind of event a headline is about, in English, Spanish, French and Arabic. The first group is specific: together
# with a place it names one event. The second is common, and needs more in common to be the same event.
SPECIFIC = {
    "ebola": r"[eé]bola|إيبولا", "cholera": r"cholera|c[oó]lera\b|choléra|كوليرا", "measles": r"measles|sarampi[oó]n|rougeole|حصبة", "mpox": r"mpox|monkeypox|viruela",
    "marburg": r"marburg", "polio": r"\bpolio", "influenza": r"influenza|\bflu\b|h1n1|h5n1|\bgripe\b|\bgrippe|إنفلونزا", "dengue": r"dengue", "meningitis": r"m[eé]ningiti",
    "beheading": r"behead|decapit|décapit|قطع رؤوس|ذبح", "coup": r"\bcoup\b(?! d[e’\'](?!\W?[eé]tat))|golpe de estado|putsch|انقلاب",
    "stampede": r"stampede|crowd crush|crushed to death|estampida|avalancha humana|bousculade|تدافع", "avalanche": r"avalanche|avalancha|انهيار ثلجي",
    "landslide": r"landslide|mudslide|deslizamiento|deslave|glissement de terrain|انهيار أرضي", "earthquake": r"earthquake|\bquake|terremoto|\bsismo|s[eé]isme|زلزال",
    "famine": r"famine|starvation|hambruna|مجاعة", "abduction": r"abduct|kidnap|secuestr|enlèvement|enlevé|خطف|اختطاف", "mass grave": r"mass grave|fosa com[uú]n|charnier|مقبرة جماعية",
}
COMMON = {
    "flood": r"flood|inundaci|inondation|فيضان|سيول", "storm": r"cyclone|hurricane|typhoon|\bstorm|cicl[oó]n|hurac[aá]n|tif[oó]n|tormenta|tempête|ouragan|إعصار|عاصفة",
    "fire": r"\bfires?\b|blaze|wildfire|incendi|حريق", "explosion": r"\bblasts?\b|explo[ds]|explosi|انفجار",
    "crash": r"crash|collision|collid|derail|capsiz|shipwreck|boat sinks|ferry|accident|naufrag|descarril|déraill|حادث|غرق", "collapse": r"collaps|derrumb|effondr|انهيار",
    "attack": r"attack|air ?strike|\bstrikes?\b|missile|drone|shelling|bomb|gunmen|militant|\braids?\b|ambush|massacre|clash|shooting|ataque|bombarde|tiroteo|masacre|attaque|frappe|fusillade|هجوم|غارة|غارات|قصف|مجزرة|صاروخ",
    "outbreak": r"outbreak|epidemic|brote|epidemia|épidémie|تفشي|وباء", "displacement": r"displaced|\bflee|\bfled\b|desplazad|déplacés|نزوح|نازح",
    "deaths": r"\bkill(?:s|ed|ing)?\b|\bdead\b|\bdies?\b|\bdied\b|death toll|\bdeaths\b|muertos|mueren|fallecid|\bmorts?\b|tués|مقتل|قتيل|قتلى|وفاة",
}
_KINDS = {name: re.compile(pattern, re.I) for name, pattern in {**SPECIFIC, **COMMON}.items()}
_ANY = re.compile("|".join([*SPECIFIC.values(), *COMMON.values()]), re.I)
_FOREIGN_PLACES = _PLACES
_TAIL = re.compile(r"\s+[|–—-]\s+[^|–—-]{2,40}$")
_WORD = re.compile(r"\w+")


def enabled() -> bool:
    return os.environ.get("NEWSMETRIC_GDELT", "0").strip().lower() in ("1", "true", "yes", "on")


def kinds_in(title: str) -> set[str]:
    return {name for name, pattern in _KINDS.items() if pattern.search(title)} if _ANY.search(title) else set()


def places_in(text: str, language: str = "en") -> set[str]:
    found = countries_in(text)
    if language != "en":
        found |= {name for name, pattern in _FOREIGN_PLACES.items() if pattern.search(text)}
    return found


def same_wording(title: str) -> str:
    """One key for one wording, whatever the capitals and punctuation."""
    return hashlib.sha256(" ".join(_WORD.findall(title.lower())).encode()).hexdigest()[:16]


def read_file(content: bytes) -> tuple[list[dict], set[str]]:
    """(grave headlines, every site in the file). Lines that cannot be read are skipped."""
    rows, sites = {}, set()
    for line in gzip.decompress(content).decode("utf-8", "replace").splitlines():
        try:
            item = json.loads(line)
            at = calendar.timegm(time.strptime(item["date"][:19], "%Y-%m-%dT%H:%M:%S"))
        except (ValueError, KeyError, TypeError):
            continue
        site = str(item.get("domain") or "").lower().removeprefix("www.")
        if not site:
            continue
        sites.add(site)
        language = item.get("lang")
        title = _TAIL.sub("", clean_text(item.get("title")))[:200]
        if language not in LANGUAGES or not (kinds := kinds_in(title)):
            continue
        url = canonical_url(item.get("url"))
        places = places_in(f"{title}. {clean_text(item.get('desc'))[:200]}", language)
        if not url or not places:
            continue
        key = same_wording(title)
        if key in rows:
            rows[key]["sites"].add(site)
        else:
            rows[key] = {"key": key, "title": title, "url": url, "site": site, "lang": language, "published": float(at),
                         "kinds": sorted(kinds), "places": sorted(places), "sites": {site}}
    return list(rows.values()), sites


def expected(begin: float, end: float) -> list[str]:
    """The names of every file due between two times, oldest first."""
    hour = int(begin // 3600) * 3600
    names = []
    while hour <= end:
        names += [time.strftime("%Y%m%d%H%M%S", time.gmtime(hour + m * 60)) for m in MINUTES if begin <= hour + m * 60 <= end]
        hour += 3600
    return names


def _due(name: str) -> float:
    return calendar.timegm(time.strptime(name, "%Y%m%d%H%M%S"))


def read_outside(store, now: float, names: list[str], pause: float = 0.0, get=None) -> dict:
    """Read the files that were not read before. Stops after three failures in a row, and continues next time."""
    done, result, failures = store.outside_files(), {"read": 0, "missing": 0, "bytes": 0, "kept": 0}, 0
    client = None if get else httpx.Client(timeout=30, follow_redirects=True, headers={"User-Agent": USER_AGENT})
    get = get or (lambda url: client.get(url))
    try:
        for name in names:
            if name in done:
                continue
            try:
                answer = get(ADDRESS.format(name))
                if answer.status_code == 404:
                    if now - _due(name) > SETTLE:
                        store.save_outside(name, [], set(), 0, now)
                        result["missing"] += 1
                    continue
                answer.raise_for_status()
                if len(answer.content) > MAX_BYTES:
                    raise ValueError("file is larger than the size limit")
                rows, sites = read_file(answer.content)
            except Exception as error:  # noqa: BLE001 - the claim check then says "cannot tell"
                failures += 1
                log.warning("GDELT file %s failed: %s", name, type(error).__name__)
                if failures >= 3:
                    break
                continue
            failures = 0
            store.save_outside(name, rows, sites, len(answer.content), now)
            result["read"] += 1
            result["bytes"] += len(answer.content)
            result["kept"] += len(rows)
            time.sleep(pause)
    finally:
        if client:
            client.close()
    return result


def keep_up(store, now: float) -> None:
    """Called at each refresh. Never stops one."""
    try:
        result = read_outside(store, now, expected(now - CATCH_UP, now))
        if result["read"]:
            log.info("GDELT: read %d files, %.1f MB, kept %d headlines", result["read"], result["bytes"] / 1e6, result["kept"])
    except Exception:  # noqa: BLE001
        log.exception("GDELT could not be read")


def completeness(store, now: float) -> float:
    """Share of the files of the last 14 days that were read."""
    names = [n for n in expected(now - LOOK_BACK_DAYS * 86400, now - SETTLE)]
    done = store.outside_files()
    return sum(n in done for n in names) / max(len(names), 1)
