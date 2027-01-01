"""Outlets that print the same text are one report."""

from types import SimpleNamespace

from newsmetric.copies import count_reports, coverage_reason
from newsmetric.scoring import score_event


def article(outlet, title, summary="", region="Europe"):
    return SimpleNamespace(outlet=outlet, title=title, summary=summary, region=region, published=0.0)


FLOOD = "Flash floods hit Indonesia's Sulawesi island, leaving at least 4 people dead and 13 missing"


def test_one_agency_text_in_three_papers_is_one_report():
    assert count_reports([article("A", FLOOD), article("B", FLOOD), article("C", "Sulawesi: " + FLOOD)]) == 1


def test_a_new_headline_on_the_same_text_is_still_a_copy():
    text = "An avalanche buried a remote village in the mountains on Thursday after days of heavy snow, officials said."
    assert count_reports([article("A", "Village buried by snow", text), article("B", "Dozens feared dead in avalanche", text)]) == 1


def test_reports_that_share_names_and_short_quotes_stay_separate():
    assert count_reports([
        article("A", "Moyes warns Everton fans: 'Be careful what you wish for'", "The manager came under pressure after a home defeat."),
        article("B", "Football's David Moyes warns Everton fans to be 'careful what you wish for'", "There were boos after the loss to Sunderland."),
        article("C", "Everton manager hits back at critics", "Moyes said supporters should remember where the club was."),
    ]) == 3


def test_copies_are_found_through_a_third_outlet_and_within_one_outlet():
    first, second = "one two three four five six seven eight nine ten", "ten nine eight seven six five four three two one"
    assert count_reports([article("A", "Alpha story today", first), article("B", "Beta story today", second),
                          article("C", "Gamma story today", first), article("C", "Delta story today", second)]) == 1
    assert count_reports([article("A", "x"), article("A", "y")]) == 1


def test_copies_do_not_raise_the_score():
    separate = ["Four killed as floods sweep Sulawesi", "Sulawesi floods: villages cut off, four dead", FLOOD]
    copied = score_event([article(o, FLOOD) for o in "ABC"], "disaster")
    real = score_event([article(o, t) for o, t in zip("ABC", separate)], "disaster")
    assert copied.parts["coverage"] == 0 < real.parts["coverage"]
    assert copied.reasons["coverage"] == "3 outlets, 1 separate report"


def test_the_reason_reads_well():
    assert coverage_reason(1, 1) == "1 outlet"
    assert coverage_reason(4, 2) == "4 outlets, 2 separate reports"
