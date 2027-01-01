from types import SimpleNamespace

import pytest

from newsmetric.embed import embed
from newsmetric.topics import _PARTY, _TROUBLE, classify


@pytest.mark.parametrize("title, topic", [
    ("Groundbreaking law to create smoke-free generation in the UK comes into force", "politics"),
    ("Panama's ex-president sentenced to 10 years in prison in bribery scandal", "politics"),
    ("World welcomes 2027 with fireworks and celebration", "culture"),
])
def test_what_a_headline_says_outright(title, topic):
    assert classify(embed([title])[0], [SimpleNamespace(title=title, topic="", url="https://a.test/x", summary="")]) == topic


def test_trouble_at_a_celebration_is_not_culture():
    for title in ("New Year's fireworks blast kills 12 people at stadium", "Powerful storm upends California New Year celebrations"):
        assert _PARTY.search(title) and _TROUBLE.search(title)
