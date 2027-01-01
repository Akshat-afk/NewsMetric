import time
from email.utils import formatdate

from newsmetric.feeds import is_news, canonical_url, load_sources, parse_feed, permitted
from newsmetric.text import clean_text

SOURCE = {"outlet": "Test", "region": "Europe"}


def feed(*items):
    return ("<rss version='2.0'><channel>" + "".join(items) + "</channel></rss>").encode()


def item(title, link="https://example.com/a", age_hours=1.0, summary=""):
    return (f"<item><title>{title}</title><link>{link}</link><description>{summary}</description>"
            f"<pubDate>{formatdate(time.time() - age_hours * 3600)}</pubDate></item>")


def test_reads_an_item_and_strips_markup():
    [found] = parse_feed(feed(item("Big storm hits the coast", summary="&lt;p&gt;Heavy &amp;amp; wet&lt;/p&gt;")), SOURCE)
    assert (found.title, found.summary, found.outlet) == ("Big storm hits the coast", "Heavy & wet", "Test")


def test_skips_old_items_clips_and_unsafe_links():
    assert parse_feed(feed(
        item("An old story from last week", age_hours=200),
        item("Watch: a dog rides a skateboard"),
        item("Opinion piece about the budget", link="https://example.com/opinion/x"),
        item("A link that runs a script", link="javascript:alert(1)"),
    ), SOURCE) == []


def test_future_dates_are_capped_at_now():
    now = time.time()
    [found] = parse_feed(feed(item("Story dated in the future", age_hours=-48)), SOURCE, now=now)
    assert found.published <= now


def test_broken_feed_gives_nothing():
    assert parse_feed(b"<html>Access denied</html>", SOURCE) == []


def test_tracking_parameters_are_dropped():
    assert canonical_url("https://EX.com/a?utm_source=x&id=3&at_medium=rss#top") == "https://ex.com/a?id=3"


def test_clean_text_repairs_the_tags_in_articles_csv():
    assert clean_text("strong>KARACHI: Fakhar slammed.</strongIn the final") == "KARACHI: Fakhar slammed. In the final"
    assert clean_text(float("nan")) == ""


def test_sources_are_complete():
    for source in load_sources():
        assert source["outlet"] and source["region"] and source["url"].startswith("https://")


def test_daily_price_listings_are_not_news_but_price_changes_are():
    for listing in ("Dollar Price in Mexico Today, Friday January 1, 2027", "Gasoline price in Nuevo León this January 1st",
                    "What is the price of gasoline today Friday January 1st in Puebla?", "Weather forecast in Iquitos before leaving home"):
        assert not is_news(listing), listing
    for news in ("Petrol price in India hiked by 3 rupees", "The government raises the price of gasoline by 10.8%", "Dollar falls as oil prices jump"):
        assert is_news(news), news


def test_pages_made_anew_every_day_are_not_news():
    for title in ("Earthquake in Colombia TODAY, Friday, January 1: epicenter of the last earthquake", "Temblor en Chile hoy, viernes 1 de enero: epicentro y magnitud",
                  "Bitcoin today: quotation and price of the BTC on Friday 1 January 2027"):
        assert not is_news(title)
    for title in ("Earthquake in Colombia kills 12", "The legal retirement age goes up to 67 years from today, 1 January", "Earthquake hits Japan today, 40 feared dead"):
        assert is_news(title)


def test_a_public_site_drops_feeds_whose_terms_do_not_allow_it(monkeypatch):
    sources = load_sources()
    assert {s["terms"] for s in sources} == {"allowed", "personal only", "forbidden", "unclear"}
    left = {}
    for mode in ("", "1", "strict"):
        monkeypatch.setenv("NEWSMETRIC_PUBLIC", mode)
        left[mode] = permitted(sources)
    assert left[""] == sources
    assert {s["terms"] for s in left["1"]} == {"allowed", "unclear"} and {s["terms"] for s in left["strict"]} == {"allowed"}
