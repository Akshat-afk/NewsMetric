"""Cleaning helpers shared by the live feeds and the CSV ranker."""

import html
import re

_TAG = re.compile(r"<[^<>]{0,2000}>")
# Articles.csv holds tags that lost a bracket: "strong>KARACHI ... </strongIn the"
_BROKEN_TAG = re.compile(r"</?(?:strong|em|b|i|p|br|span|div)(?=[A-Z\s\"'(]|$)|\b(?:strong|em|span|div)>")
_SPACE = re.compile(r"\s+")


def clean_text(value) -> str:
    """Plain text from a feed or CSV field: no markup, entities or odd spacing."""
    if value is None or value != value:  # None or NaN
        return ""
    text = html.unescape(html.unescape(str(value)))
    text = _TAG.sub(" ", text)
    text = _BROKEN_TAG.sub(" ", text)
    return _SPACE.sub(" ", text).strip()


def shorten(text: str, limit: int = 280) -> str:
    """Cut at a word boundary."""
    if len(text) <= limit:
        return text
    return text[:limit].rsplit(" ", 1)[0].rstrip(" ,;:-") + "…"
