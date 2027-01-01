# NewsMetric

**The ten stories that mattered today, and why.** NewsMetric reads the news feeds of 28 outlets around the world, groups reports of the same event, and ranks the events by how much they matter. The bigger the headline, the more important the story.

- **For the world**: one ranking, the same for everyone.
- **For you**: pick your topics and a country to move up. This is saved in your browser and never changes the world ranking.
- **Every score is explained**: open a story to see its six scores, the reason for each, and every outlet that covered it.

## Run it

Needs Python 3.10 or newer.

```bash
pip install -e .
```

```bash
newsmetric serve
```

Open http://127.0.0.1:8000. The first ranking takes about a minute, because a 90 MB language model is downloaded once. After that the news refreshes every 30 minutes.

| Command | What it does |
| --- | --- |
| `newsmetric serve --host 0.0.0.0 --port 8000` | Runs the website and keeps it up to date |
| `newsmetric refresh` | Updates the ranking once, for example from cron |
| `newsmetric rank Articles.csv -o ranked.csv` | Ranks your own CSV |
| `newsmetric evaluate` | Checks the ranking against labelled events |
| `newsmetric votes` | Shows what readers voted up and down |

| Setting | Default | Meaning |
| --- | --- | --- |
| `NEWSMETRIC_DB` | `var/newsmetric.db` | Where the SQLite database is kept |
| `NEWSMETRIC_REFRESH_MINUTES` | `30` | Minutes between refreshes. `0` turns them off |

Run one `serve` process per database: each process refreshes by itself. Votes have no login or rate limit, so add one in front of the site before you open it to the public.

## How the ranking works

1. **Fetch** (`feeds.py`): headline, short summary and link only. Full articles are never stored. Outlets are listed in `sources.json`.
2. **Group** (`events.py`): articles are one event when they share meaning (MiniLM embeddings), words and place within 72 hours. Related events are then folded into one story.
3. **Score** (`scoring.py`): each event gets 0 to 3 on six questions, on a fixed scale, so scores can be compared between days.

| Part | Weight | Based on |
| --- | --- | --- |
| Severity | 28% | Deaths, conflict, emergencies, disruption |
| Coverage | 25% | Number of different outlets |
| Reach | 22% | Countries involved, global bodies |
| Lasting effect | 9% | Laws, wars, treaties, time in the news |
| Rarity | 8% | Firsts and records, or routine |
| Knock-on effects | 8% | Economy, energy, health, migration and so on |

In the world ranking, sport counts for 45%, culture for 50% and crime for 85% of its score.

## How good is it?

`newsmetric evaluate` uses 140 events from 1 January 2027, rated 0 to 3 for importance. "Pair accuracy" is how often the more important of two events is ranked higher (0.5 is chance).

| | Pair accuracy | Counting outlets only |
| --- | --- | --- |
| Events used for tuning | 0.90 | 0.76 |
| Held-out events | 0.90 | 0.77 |

Read these numbers with care. The ratings were made by an AI (Claude) from headlines, not by people, they cover one day, and the same author wrote the scoring rules. The held-out events were not used to tune the scores directly, but they also appeared in the live ranking that was looked at while fixing bugs. Replace them with your own: copy `newsmetric/data/reference_events.json`, change the labels and run `newsmetric evaluate --labels yours.json`.

Known limits: English only, rules can misread unusual wording, and big but under-reported events can rank too low.

## Ranking your own CSV

`Heading` is required. `Article`, `NewsType`, `Date` and `Outlet` are used when present. The result adds `Score`, `Topic`, `Event`, `ArticlesInEvent` and `Why`.

## Development

```bash
pip install -e '.[dev]'
```

```bash
pytest
```

The notebooks in `testing/` are the original experiments. The package replaces them: the first ranker put 9 cricket articles in its top 10, because its "events" were whole topics.

The Archivo typeface in `newsmetric/static/fonts` is under the SIL Open Font License.

## Contact

- Akshat Bhadani: e22cseu1417@bennett.edu.in
- Satvik Karan: e22cseu1332@bennett.edu.in
- Sargam Tyagi: e22cseu1583@bennett.edu.in
