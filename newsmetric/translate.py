"""Headlines in other languages, turned into English on this computer.

Uses the small Opus-MT models (Helsinki-NLP, Apache 2.0) through ONNX. About 115 MB for each language, downloaded the
first time a language is needed. Nothing is sent to a translation service.
"""

import json
import logging
import os
import re
import unicodedata

import numpy as np

from .places import countries_in
from .text import shorten

log = logging.getLogger(__name__)
LANGUAGES = {"es": "Spanish", "ar": "Arabic", "fr": "French"}  # Hindi was tried and left out: it invents things, see docs/EVIDENCE.md
# Fixed versions, so the files cannot change under a running site.
_VERSIONS = {"es": "eadfd7c658a9d8929ac3b8e996b68a68e2c7d480", "ar": "09c7556866400dcc53562ba8d7035119e7d9a2c1",
             "fr": "6b166a182780e118c997879d0ad5be4b53671644"}
_FILES = ["onnx/encoder_model_quantized.onnx", "onnx/decoder_model_merged_quantized.onnx", "tokenizer.json", "config.json"]
LAYERS, HEADS, HEAD_SIZE = 6, 8, 64
MAX_TOKENS = 96
BATCH = 16
BEAMS = 4
SURE = 0.5  # below this, half of the headlines checked by hand had lost their meaning
# The Arabic model garbles names it does not know. It copies most Latin words as they are, so give it those.
_NAMES = {"ar": {
    "نتنياهو": "Netanyahu", "بوتين": "Putin", "زيلينسكي": "Zelensky", "ماكرون": "Macron", "ستارمر": "Starmer", "ميلوني": "Meloni",
    "خامنئي": "Khamenei", "بزشكيان": "Pezeshkian", "عراقجي": "Araghchi", "أردوغان|إردوغان": "Erdogan", "مورينيو": "Mourinho", "رونالدو": "Ronaldo",
    "مبابي": "Mbappe", "آيفون": "iPhone", "إنفيديا": "Nvidia", "الفاشر": "El-Fasher", "الحوثيون|الحوثيين|الحوثي": "Houthis", "بشار الأسد|الأسد": "Assad"}}
_NAMES = {language: [(re.compile(rf"(?<!\w)([ولب]?)(?:{old})(?!\w)"), new) for old, new in pairs.items()] for language, pairs in _NAMES.items()}
_TRUMP = re.compile(r"ترامب|ترمب")
_NOT_TRUMP = re.compile(r"\b(?:Tr[aieu]mb?p?|Tromp|Tramb|Turmp|Rembrandt|TORmp|Trumb)\b")
# It also stops at the first break in a headline, so each piece is translated by itself.
_BREAK = {"ar": re.compile(r"\s*(?:\.{2,}|…|(?<=\w{4})[\"»]?:\s)\s*")}
# Country names in the other languages. A country that appears only in the English was made up.
_PLACES = {
    "United States": "ee\\.? ?uu|estados unidos|états[- ]unis|etats[- ]unis|u\\.?s\\.?a?|estadounid|americ|améric|washington|trump|california|florida|texas|nueva york|new york|أمريك|أميرك|الولايات المتحدة|واشنطن|ترامب|ترمب|نيويورك|كاليفورنيا|الأبيض",
    "Cuba": "cub|haban|havane|كوب|هافانا", "Iran": "ir[aá]n|teher|téhér|إيران|ايران|طهران", "Israel": "israel|israël|netanyahu|jerusal|jérusal|إسرائيل|اسرائيل|نتنياهو|القدس",
    "Palestinian territories": "palestin|gaza|ham[aá]s|cisjord|فلسطين|غزة|حماس|الضفة", "Lebanon": "l[ií]ban|beir|beyrouth|hezbol|لبنان|بيروت|حزب الله", "Syria": "siri|syri|damas|سوري|دمشق",
    "Iraq": "ira[kq]|bagd|عراق|بغداد", "Yemen": "y[eé]men|hut[ií]|houthi|يمن|حوثي|صنعاء", "Saudi Arabia": "saud|arabie|riad|riyad|سعودي|الرياض", "Egypt": "egip|égypt|cair|مصر|القاهرة",
    "Russia": "rus|mosc|krem|putin|poutin|روس|موسكو|بوتين|الكرملين", "Ukraine": "u[ck]ra[nï]|kiev|kyiv|zelensk|أوكران|اوكران|كييف|زيلينسكي", "China": "chin|pek[ií]n|beijing|صين|بكين",
    "India": "indi|inde|delhi|cachemir|هند|دلهي|كشمير", "Pakistan": "pa[kq]u?ist|باكستان", "Afghanistan": "afgan|afghan|talib|أفغان|طالبان", "Turkey": "turqu|erdog|ankar|estamb|istanb|ترك|أنقرة|إسطنبول|أردوغان",
    "France": "franc|franç|par[ií]s|macron|فرنس|باريس|ماكرون|سان جيرمان", "Germany": "aleman|allemag|berl[ií]n|ألمان|برلين", "United Kingdom": "reino unido|brit[áa]n|ingl[ae]|angla|anglet|royaume|londr|escoc|بريطان|لندن|إنجل",
    "Spain": "españ|espagn|madr|barcelon|إسبان|مدريد|برشلون", "Italy": "ital|rom[ae]\\b|إيطال|روما", "Mexico": "m[eé][xj]i[cq]|مكسيك", "Venezuela": "v[eé]n[eé]z|maduro|carac|فنزويل|مادورو", "Colombia": "colomb|bogot|كولومب",
    "Argentina": "argent|milei|buenos aires|أرجنت", "Chile": "chile|chili|santiago|تشيل", "Peru": "per[uú]|pérou|lima|بيرو", "Brazil": "br[aeé][sz]il|brés|lula|sao paulo|são paulo|برازيل", "Ecuador": "ecuat|ecuad|équat|الإكوادور",
    "South Africa": "sud[aá]fr|afrique du sud|جنوب أفريقيا|جنوب إفريقيا", "Sudan": "sud[aá]n|soudan|jartum|khart|darf|سودان|الخرطوم|دارفور|الفاشر", "Ethiopia": "etiop|éthiop|إثيوب|اثيوب", "Somalia": "somal|صومال",
    "DR Congo": "congo|rdc|kinsh|كونغو", "Senegal": "s[eé]n[eé]gal|dakar|سنغال", "Mali": "mali|bamako|مالي", "Nigeria": "nig[eé]ri|نيجيري", "Morocco": "marr?[ou]|maroc|مغرب", "Algeria": "arg[eé]l|alg[eé]r|جزائر",
    "Tunisia": "t[uú]n[ei]|تونس", "Libya": "lib[iy]|ليبي|طرابلس", "Japan": "jap[oó]n|tok|يابان|طوكيو", "South Korea": "core|coré|seúl|séoul|كوري|سيول", "North Korea": "core|coré|kim|كوري|كيم", "Australia": "austral|أسترال|سيدني",
    "Ivory Coast": "ivoir|marfil|abidjan|ساحل العاج|كوت ديفوار", "Switzerland": "sui[sz]|سويسر", "Netherlands": "pa[ií]ses bajos|holand|pays-bas|holland|néerl|هولند", "Hungary": "h[uo]ngr|المجر",
    "Greece": "grec|grèc|grieg|يونان", "Sweden": "suec|suèd|suéd|السويد", "Norway": "norue|norv|النرويج", "Denmark": "dinam|danem|dano|الدنمارك", "Greenland": "groenl|nuuk|غرينلاند|جرينلاند", "Czechia": "chec|tch[eè]|التشيك",
    "Thailand": "tail|thaï|تايلاند", "Philippines": "filip|phili|الفلبين", "Myanmar": "birman|myan|ميانمار", "New Zealand": "nueva zel|nouvelle[- ]zél|neoz|نيوزيلند", "Qatar": "[qc]at[aá]r|doha|قطر|الدوحة",
    "United Arab Emirates": "[eé]mirat|dub[aá]|uae|eau\\b|الإمارات|دبي", "Kuwait": "k[uo][wv]|koweï|الكويت", "Chad": "cha[dt]|tchad|تشاد", "Cameroon": "cam[eé]r|الكاميرون", "Central African Republic": "centr[eoa]|bangui|أفريقيا الوسطى",
    "Dominican Republic": "dominic|الدومينيك", "El Salvador": "salvad|bukele|السلفادور", "Republic of the Congo": "congo|brazza|كونغو", "Equatorial Guinea": "guin", "Papua New Guinea": "pap[uú]",
    "Cyprus": "chipr|chypr|nicosi|قبرص", "Belize": "bel[ií][cz]|بليز", "Suriname": "surinam|سورينام", "Puerto Rico": "puerto ric|puertorr|porto[- ]?ric|بورتوريكو|بورتو ريكو",
    "Brunei": "brun[eé]i|بروناي", "Timor-Leste": "timor|تيمور", "Solomon Islands": "salom[oó]n|سليمان", "New Caledonia": "caledoni|calédoni|kanak|كاليدونيا",
    "Cape Verde": "cabo verde|cap[- ]vert|الرأس الأخضر", "Vatican City": "vatican|santa sede|saint[- ]si[eè]ge|فاتيكان", "San Marino": "san marin|saint[- ]marin|سان مارينو", "Sao Tome and Principe": "tom[eé]|ساو تومي",
    "Grenada": "gr[ae]nad|غرينادا", "Saint Lucia": "luc[ií]|لوسيا", "Saint Vincent and the Grenadines": "vicente|vincent|سانت فنسنت", "Saint Kitts and Nevis": "crist[oó]bal|christophe|kitts|كيتس", "Mauritius": "mauric|موريشيوس",
    "Falkland Islands": "malvin|malouin|falkland|فوكلاند|مالفيناس", "Western Sahara": "sahara|saharau|sahraoui|polisario|الصحراء|البوليساريو", "Antarctica": "ant[aá]rt|antarct|القطب الجنوبي|أنتاركتيكا",
}
_PLACES = {country: re.compile(pattern, re.I) for country, pattern in _PLACES.items()}
_LARGE = re.compile(r"millon|million|milliard|billion|مليار|مليون|mil millones", re.I)
_TAIL = re.compile(r"\s*[·|-]\s*Global Voices.*$")  # left over from what the models were trained on
_NUMBER = re.compile(r"\d+(?:[.,  ]\d{3})*(?:[.,]\d+)?")


def enabled() -> set[str]:
    """NEWSMETRIC_LANGUAGES=es,fr picks some, NEWSMETRIC_LANGUAGES= turns translation off."""
    wanted = os.environ.get("NEWSMETRIC_LANGUAGES")
    return set(LANGUAGES) if wanted is None else {w.strip() for w in wanted.split(",")} & set(LANGUAGES)


def _folder(language: str) -> str:
    from huggingface_hub import snapshot_download

    place = {"repo_id": f"Xenova/opus-mt-{language}-en", "revision": _VERSIONS[language], "allow_patterns": _FILES}
    try:
        return snapshot_download(**place, local_files_only=True)
    except FileNotFoundError:
        log.info("Downloading the %s translation model, about 115 MB", LANGUAGES[language])
        return snapshot_download(**place)


class Translator:
    def __init__(self, language: str):
        import onnxruntime
        from tokenizers import Tokenizer

        folder = _folder(language)
        self.names = _NAMES.get(language, [])
        with open(f"{folder}/tokenizer.json", encoding="utf-8") as file:
            rules = json.load(file)
        rules["normalizer"] = {"type": "NFKC"}  # the file holds an empty entry that the library cannot read
        self.words = Tokenizer.from_str(json.dumps(rules))
        with open(f"{folder}/config.json", encoding="utf-8") as file:
            config = json.load(file)
        self.end, self.pad = config["eos_token_id"], config["pad_token_id"]
        options = onnxruntime.SessionOptions()
        options.log_severity_level = 3
        options.intra_op_num_threads = 3  # the languages run side by side
        self.encoder, self.decoder = (
            onnxruntime.InferenceSession(f"{folder}/onnx/{name}_quantized.onnx", options, providers=["CPUExecutionProvider"])
            for name in ("encoder_model", "decoder_model_merged"))

    def __call__(self, texts: list[str]) -> list[tuple[str, float]]:
        """(English, how sure the model is, 0 to 1) in the order given. Short texts are translated together, so little time goes into padding."""
        texts = [t.replace("’", "'").replace("‘", "'") for t in texts]  # curly ones come back as commas
        for pattern, name in self.names:
            texts = [pattern.sub(rf"\1 {name}", t) for t in texts]
        tokens = [e.ids[:MAX_TOKENS - 1] + [self.end] if len(e.ids) > MAX_TOKENS else e.ids for e in self.words.encode_batch(texts)]
        found = [("", 0.0)] * len(texts)
        order = sorted(range(len(texts)), key=lambda i: len(tokens[i]))
        for start in range(0, len(order), BATCH):
            chosen = order[start:start + BATCH]
            for i, (value, ids) in zip(chosen, self._batch([tokens[i] for i in chosen])):
                found[i] = (self.words.decode(ids).strip(), float(np.exp(value)))
        return found

    def _batch(self, tokens: list[list[int]]) -> list[tuple[float, list[int]]]:
        longest, count = max(map(len, tokens)), len(tokens)
        ids = np.full((count, longest), self.pad, dtype=np.int64)
        for row, t in enumerate(tokens):
            ids[row, :len(t)] = t
        mask = (np.arange(longest) < np.array([len(t) for t in tokens])[:, None]).astype(np.int64)
        hidden = self.encoder.run(None, {"input_ids": ids, "attention_mask": mask})[0]
        # Beam search: keep the BEAMS best sentences so far. Taking only the best next word garbles names.
        rows = count * BEAMS
        hidden, mask = np.repeat(hidden, BEAMS, axis=0), np.repeat(mask, BEAMS, axis=0)
        empty = np.zeros((rows, HEADS, 0, HEAD_SIZE), dtype=np.float32)
        past = {f"past_key_values.{n}.{side}.{kind}": empty
                for n in range(LAYERS) for side in ("decoder", "encoder") for kind in ("key", "value")}
        names = [o.name.replace("present", "past_key_values") for o in self.decoder.get_outputs()][1:]
        last = np.full((rows, 1), self.pad, dtype=np.int64)
        total = np.tile([0.0] + [-np.inf] * (BEAMS - 1), (count, 1))
        said = np.zeros((rows, 0), dtype=np.int64)
        best: list[tuple[float, list[int]]] = [(-np.inf, [])] * count
        offset = np.arange(count)[:, None] * BEAMS
        for step in range(min(MAX_TOKENS, 2 * longest + 10)):
            scores, *present = self.decoder.run(None, {
                "input_ids": last, "encoder_hidden_states": hidden, "encoder_attention_mask": mask,
                "use_cache_branch": np.array([step > 0]), **past})
            # What was read from the source never changes, and is only returned by the first step.
            past.update({name: value for name, value in zip(names, present) if step == 0 or ".decoder." in name})
            scores = scores[:, -1].astype(np.float64)
            scores[:, self.pad] = -np.inf
            top = scores.max(axis=1, keepdims=True)
            scores -= top + np.log(np.exp(scores - top).sum(axis=1, keepdims=True))
            ends = total + scores[:, self.end].reshape(count, BEAMS)
            for i, beam in enumerate(ends.argmax(axis=1)):
                value = ends[i, beam] / (step + 1)
                if value > best[i][0]:
                    best[i] = (value, said[i * BEAMS + beam].tolist())
            scores[:, self.end] = -np.inf
            keep = np.argpartition(-scores, BEAMS, axis=1)[:, :BEAMS]  # no sentence can use more than BEAMS of its next words
            joined = (total.reshape(-1, 1) + np.take_along_axis(scores, keep, axis=1)).reshape(count, -1)
            chosen = np.argsort(-joined, axis=1)[:, :BEAMS]
            total = np.take_along_axis(joined, chosen, axis=1)
            if all(total[i, 0] / (step + 2) < best[i][0] for i in range(count)):
                break
            source = (chosen // BEAMS + offset).ravel()
            last = keep[source, (chosen % BEAMS).ravel()][:, None]
            said = np.hstack([said[source], last])
            past.update({name: value[source] for name, value in past.items() if ".decoder." in name})
        return best


def _numbers(text: str) -> set[str]:
    """Every number of two digits or more. Smaller ones are often spelled out in the other language."""
    plain = unicodedata.normalize("NFKC", text)
    digits = {str(int(re.sub(r"\D", "", m))) for m in _NUMBER.findall(plain)}
    if _LARGE.search(plain):  # 1.500 millones is 1.5 billion
        digits = {d.rstrip("0") for d in digits}
    return {d for d in digits if len(d) >= 2}


def _invented_place(source: str, english: str) -> bool:
    """Most country names start alike in French and Spanish. The table holds those that do not, and all Arabic ones."""
    plain = "".join(c for c in unicodedata.normalize("NFKD", source.lower()) if not unicodedata.combining(c))
    latin = bool(re.search("[a-z]{4}", plain))
    return any(not _PLACES[c].search(source) if c in _PLACES else latin and c[:3].lower() not in plain for c in countries_in(english))


def _lost_name(source: str, english: str) -> bool:
    """A leader or group named in the original is missing or garbled, such as "Inganyahu"."""
    found = re.sub(r"\W", "", english.lower())
    return any(pattern.search(source) and name.lower().replace("-", "").rstrip("s") not in found
               for pairs in _NAMES.values() for pattern, name in pairs)


def trustworthy(source: str, english: str, sure: float = 1.0) -> bool:
    """False when the model was unsure, numbers changed, a country was invented, a known name was lost, the text loops or nothing came out."""
    words = english.lower().split()
    loops = len(words) >= 12 and len(set(words)) < len(words) / 2
    return (bool(words) and sure >= SURE and not loops and _numbers(source) == _numbers(english)
            and not _invented_place(source, english) and not _lost_name(source, english))


def translate(texts: list[str], language: str, translator=None) -> list[str | None]:
    """English for each text, or None where the translation cannot be trusted. `translator` can be reused between calls."""
    if not texts:
        return []
    cut = _BREAK.get(language)
    pieces = [[p for p in cut.split(t) if p.strip()] or [t] if cut else [t] for t in texts]
    found = iter((translator or Translator(language))([p for group in pieces for p in group]))
    done = []
    for text, group in zip(texts, pieces):
        parts = [next(found) for _ in group]
        marks = [": " if ":" in m[0] else ". " for m in cut.finditer(text)] if cut else []
        english = _TAIL.sub("", parts[0][0]).strip()
        for mark, (piece, _) in zip([*marks, *[". "] * len(parts)], parts[1:]):
            english = english.rstrip(".") + mark + _TAIL.sub("", piece).strip()
        if language == "ar" and _TRUMP.search(text):
            english = _NOT_TRUMP.sub("Trump", english)
        english = english.replace(" &apos; ", "'")
        done.append(english if trustworthy(text, english, min(sure for _, sure in parts)) else None)
    return done


def translate_articles(articles: list, language: str) -> list[tuple[str, str]]:
    """(title, summary) in English for each article. The title is "" where it could not be trusted, the summary too."""
    translator = Translator(language)
    titles = translate([a.title for a in articles], language, translator)
    kept = [i for i, t in enumerate(titles) if t]
    summaries = dict(zip(kept, translate([shorten(articles[i].summary, 200) for i in kept], language, translator)))
    return [(title or "", summaries.get(i) or "") for i, title in enumerate(titles)]
