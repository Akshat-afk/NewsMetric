"""A wrong translation is worse than none."""

import time

import pytest

from newsmetric import pipeline, translate
from newsmetric.feeds import Article, load_sources
from newsmetric.store import Store


@pytest.mark.parametrize("source, english", [
    ("Al menos 23 muertos en un accidente en Turquía", "At least 23 dead in an accident in Turkey"),
    ("Desvían chips por 2.500 millones de dólares", "Chips worth $2.5 billion diverted"),
    ("Le SMIG grimpe à 82 500 FCFA en Côte d’Ivoire", "The minimum wage climbs to 82,500 FCFA in Ivory Coast"),
    ("مقتل ١٥ فلسطينياً في غزة", "15 Palestinians killed in Gaza"),
])
def test_faithful_translations_pass(source, english):
    assert translate.trustworthy(source, english)


@pytest.mark.parametrize("source, english, sure", [
    ("12.5 مليار دولار تضع ليكرز على أعتاب صفقة", "$123 billion puts Lakers close to a deal", 0.9),  # another number
    ("Deshielos en Atacama y Coquimbo", "Dishes in the city of Beijing and Coquimbo", 0.9),            # another country
    ("Un an après le putsch manqué au Bénin", "A year after the failed Vietnamese in Benin", 0.9),
    ("Soudan : une attaque de drones", "Sudan: " + "U.S. " * 20, 0.9),                                 # a loop
    ("إسرائيل.. تحرك لمنع نتنياهو من رئاسة الحكومة", "Israel. Move to stop the Inganyahu from heading the government", 0.9),  # a garbled name
    ("El Ceuta pretende cuatro refuerzos", "Four reinforcements are sought by the Grain", 0.3),        # unsure
    ("Una noticia", "", 0.9),
])
def test_bad_translations_are_dropped(source, english, sure):
    assert not translate.trustworthy(source, english, sure)


def test_arabic_is_translated_in_pieces_and_names_are_repaired():
    asked = []

    def fake(texts):
        asked.extend(texts)
        return [("Trimb", 0.9), ("There is nothing imminent about Iran", 0.9)]
    assert translate.translate(["ترامب: لا يوجد شيء وشيك بخصوص إيران"], "ar", fake) == ["Trump: There is nothing imminent about Iran"]
    assert len(asked) == 2


def test_languages_can_be_chosen(monkeypatch):
    monkeypatch.setenv("NEWSMETRIC_LANGUAGES", "es, xx")
    assert translate.enabled() == {"es"}
    monkeypatch.setenv("NEWSMETRIC_LANGUAGES", "")
    assert translate.enabled() == set()
    monkeypatch.delenv("NEWSMETRIC_LANGUAGES")
    assert {s.get("lang", "en") for s in load_sources()} - {"en"} == translate.enabled() == set(translate.LANGUAGES)


def foreign(n, title, lang="es"):
    return Article(f"f{n}", f"https://example.com/f{n}", title, "", "La Prueba", "Latin America", "", time.time() - 3600, lang)


def test_each_headline_is_translated_once_and_rejects_are_remembered(tmp_path, monkeypatch):
    store, calls = Store(str(tmp_path / "x.db")), []

    def fake(articles, language):
        calls.append([a.id for a in articles])
        return [("" if "malo" in a.title else "Good headline about a storm", "") for a in articles]
    monkeypatch.setattr(pipeline, "translate_articles", fake)
    found = [foreign(1, "Titular bueno"), foreign(2, "Titular malo")]
    ready, failed = pipeline.in_english(store, found, time.time())
    assert [a.title for a in ready] == ["Good headline about a storm"] and not failed
    assert [a.id for a in pipeline.in_english(store, found, time.time())[0]] == ["f1"] and calls == [["f1", "f2"]]


def test_one_broken_language_does_not_stop_the_rest(tmp_path, monkeypatch):
    def fake(articles, language):
        if language == "ar":
            raise OSError("no connection")
        return [("Good headline about a storm", "")] * len(articles)
    monkeypatch.setattr(pipeline, "translate_articles", fake)
    ready, failed = pipeline.in_english(Store(str(tmp_path / "x.db")), [foreign(1, "Hola a todos"), foreign(2, "مرحبا", "ar")], time.time())
    assert [a.id for a in ready] == ["f1"] and failed == {"ar"}
