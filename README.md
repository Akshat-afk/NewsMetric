# NewsMetric

**The ten stories that mattered today, and why.** NewsMetric reads 124 news feeds of 79 outlets around the world, in English, Spanish, French and Arabic, groups reports of the same event, and ranks the events by how much they matter. The bigger the headline, the more important the story.

- **For the world**: one ranking, the same for everyone.
- **For you**: say which topics, interests, teams, people and countries you care about. Each choice reserves places on your page, and some places always go to the biggest stories in the world. Every story says why it is there.
- **It remembers**: come back later and a story tells you what changed, such as "Deaths reported rose from 42 to 65".
- **It checks itself**: a week later it looks up which of its top stories still mattered, and each day it can compare its top 20 with the events Wikipedia's editors list. Both results are on the site, good or bad.
- **It learns**: your browser learns from what you open. You can see, delete or switch off what it learned. The shared ranking tries to improve once a day and has to prove it first. Every attempt is public on the site.
- **You see where it happens**: each top story is a beam of light on a planet that turns as you read. The taller the beam, the more the story matters.
- **It ends**: the briefing takes you through ten stories, one at a time, and then says you are done.
- **Every score is explained**: open a story to see its score, the reason for each part, and every outlet that covered it.

Why it works this way: [the plan](docs/PLAN.md) and [the evidence](docs/EVIDENCE.md), including what did not work.

## Run it

Needs Python 3.10 or newer.

```bash
pip install -e .
```

```bash
newsmetric serve
```

Open http://127.0.0.1:8000. The first ranking takes about a minute, because a 90 MB language model is downloaded once. Stories in other languages join a few minutes later: their translation models are another 350 MB, also downloaded once. After that the news refreshes every 30 minutes.

| Command | What it does |
| --- | --- |
| `newsmetric serve --host 0.0.0.0 --port 8000` | Runs the website and keeps it up to date |
| `newsmetric refresh` | Updates the ranking once, for example from cron |
| `newsmetric rank Articles.csv -o ranked.csv` | Ranks your own CSV |
| `newsmetric evaluate` | Checks the ranking against labelled events |
| `newsmetric votes` | Shows what readers voted up and down |
| `newsmetric history` | Shows every version of the ranking and its test results |
| `newsmetric track` | Shows how many top stories still mattered a week later. Needs 8 days of running |
| `newsmetric exam` | Compares our top 20 with Wikipedia's list of the day. `--rival 2027-01-05 "Some front page" headlines.txt` adds a front page you copied by hand |
| `newsmetric claims` | Lists the "under-reported" claims. Mark the ones you checked with `--right ID` or `--wrong ID` |
| `newsmetric backfill` | Shows how much GDELT data the last 14 days are (about 1.7 GB). `--yes` downloads it |
| `newsmetric restore 1` | Goes back to an earlier version. 1 is the ranking before it learned anything |

| Setting | Default | Meaning |
| --- | --- | --- |
| `NEWSMETRIC_DB` | `var/newsmetric.db` | Where the SQLite database is kept |
| `NEWSMETRIC_REFRESH_MINUTES` | `30` | Minutes between refreshes. `0` turns them off |
| `NEWSMETRIC_LANGUAGES` | `es,fr,ar` | Languages to translate. Leave it empty for English only and no extra download |
| `NEWSMETRIC_CONTACT` | empty | An email address or web page that Wikipedia may see. It asks automated readers for one. Without it the daily comparison does not run |
| `NEWSMETRIC_GDELT` | `0` | `1` reads GDELT's list of headlines worldwide, about 120 MB a day, to check "under-reported" claims |
| `NEWSMETRIC_PUBLIC` | empty | `1` drops feeds whose terms do not allow a public site. `strict` also drops those we are unsure about |

Run one `serve` process per database: each process refreshes by itself.

### On your phone

- **From the browser**: open the site and choose "Add to Home Screen" (iPhone) or "Install" (Android). It then opens like an app and shows the last news without a connection. Browsers allow this only over HTTPS or on `localhost`.
- **As a real app** for iPhone and Android: see [the phone app](docs/APP.md).

### Before you open it to the public

- Put a web server with HTTPS in front of it. Votes and opens are limited per address, so NewsMetric must see the real one: if the web server runs on another machine, set `FORWARDED_ALLOW_IPS` to its address.
- The limits stop simple floods, not a determined group with many addresses. Keep an eye on `newsmetric history`.
- The site stores votes with a random id, and counts of "this story was opened, that one above it was not" without any id. Sharing opens is on by default and can be switched off by the reader. Privacy laws may ask for consent first. Get advice for the countries you serve.
- Set `NEWSMETRIC_PUBLIC`. Most outlets do not allow a public site to use their feed: see [the list](docs/TERMS.md). Get legal advice first.
- [Running it on a server](docs/SERVER.md) has the steps, and [the tester guide](docs/TESTERS.md) the questions for your first readers.

## How the ranking works

1. **Fetch** (`feeds.py`): headline, short summary and link only. Full articles are never stored. Headlines, links and scores are kept for 400 days, without summaries, to check later which stories turned out to matter. Expect the database to grow by roughly 1.5 MB a day for the first ten weeks, and less after that. Outlets are listed in `sources.json`.
2. **Translate** (`translate.py`): Spanish, French and Arabic headlines are turned into English on your computer with the Opus-MT models. Nothing is sent to a translation service. A translation that changes a number, names a new country or looks unsure is thrown away, and the page marks every headline that was translated.
3. **Group** (`events.py`): articles are one event when they share meaning (MiniLM embeddings), words and place within 72 hours. Related events are then folded into one story when they fit all of it, not just one part.
4. **Score** (`scoring.py`): each event gets 0 to 3 on seven questions, on a fixed scale, so scores can be compared between days.

| Part | Weight | Based on |
| --- | --- | --- |
| Severity | 28% | Deaths, conflict, emergencies, disruption, and decisions such as ending a treaty. Low for a story about one private person |
| Coverage | 25% | Number of separate reports. Outlets that print the same text count as one (`copies.py`) |
| Reach | 22% | Countries involved, global bodies |
| Lasting effect | 9% | Laws, wars, treaties, time in the news |
| Rarity | 8% | Firsts and records, or routine |
| Knock-on effects | 8% | Economy, energy, health, migration and so on |
| Newsroom interest | 11% | Learned: the kind of story newsrooms in other regions pick up. Counts less when nothing serious happened |

These are starting weights, scaled to add up to 100%. In the world ranking, sport counts for 45%, culture for 50% and crime for 85% of its score.

5. **Score within the topic** (`fields.py`): sport, culture, technology, science and business also get a score on their own scale, such as what is at stake and whether something actually happened.
6. **Remember** (`memory.py`): death tolls and new events are saved with the time the app learned them. The toll is the highest figure that two outlets agree on.
7. **Check for under-reported news** (`blindspots.py`, `outside.py`, `claims.py`): hidden from readers for now. The first version made false claims. The new one looks through 14 days of our own headlines and GDELT's, and answers "widely reported", "few reports found" or "cannot tell". Readers will see it only after 30 claims from 5 days were checked by hand and 9 in 10 were right.
8. **Look back** (`hindsight.py`, `exam.py`): a story lasted if two or more outlets still published on it 3 to 7 days later. Days when the app was mostly off are not judged. The exam counts how many of Wikipedia's events were in our top 20.
9. **Improve** (`learn.py`): once a day the app hides one region's newsrooms and learns to predict what they ran. A new version goes live only if it does better on newer events and still agrees with the rated ones. After about two weeks of judged days, hindsight becomes the main teacher. What readers open can only adjust the order within a topic, never the world ranking.

**For you** (`static/personal.js`, `static/taste.js`) runs in the browser, so answers are never sent to the server. Places are shared out between your choices in proportion, the way some parliaments share out seats. The seventh story of every ten tries something you have not asked for.

## How good is it?

`newsmetric evaluate` uses 140 events from 1 January 2027, rated 0 to 3 for importance. "Pair accuracy" is how often the more important of two events is ranked higher (0.5 is chance).

| | Pair accuracy | Counting outlets only |
| --- | --- | --- |
| Events used for tuning | 0.90 | 0.76 |
| Held-out events | 0.90 | 0.77 |

Within topics, on 130 other events, it is 0.86 on events used for tuning and 0.73 on held-out events (counting outlets: 0.73 and 0.64).

Read these numbers with care. The ratings were made by an AI from headlines, not by people, they cover one day, and the same author wrote the scoring rules. The held-out events were not used to tune the scores directly, but they also appeared in the live ranking that was looked at while fixing bugs. Replace them with your own: copy `newsmetric/data/reference_events.json`, change the labels and run `newsmetric evaluate --labels yours.json`.

On the events Wikipedia listed for 31 December and 1 January, our top 20 had 5 of 15 and Google's World page 2 of 15, by automatic matching. That is one day, and the rules were adjusted on it. A fair test needs ten days.

Known limits: about 1 translated headline in 9 is still misleading, Hindi and Portuguese are not read, rules can misread unusual wording, separate attacks in one war are sometimes mixed, and about one story in four may be filed under the wrong topic.

## Ranking your own CSV

`Heading` is required. `Article`, `NewsType`, `Date` and `Outlet` are used when present. The result adds `Score`, `Topic`, `Event`, `ArticlesInEvent` and `Why`.

## Development

```bash
pip install -e '.[dev]'
```

```bash
pytest
```

The "For you" page is tested with Node.js, and those tests are skipped if Node is not installed.

The notebooks in `testing/` are the original experiments. The package replaces them: the first ranker put 9 cricket articles in its top 10, because its "events" were whole topics.

The pages are plain HTML, CSS and JavaScript modules in `newsmetric/static`, with no build step. Start reading at `app.js`; `globe.js` draws the planet.

The Archivo typeface in `newsmetric/static/fonts` is under the SIL Open Font License. The country shapes in `world.json` are simplified from [Natural Earth](https://www.naturalearthdata.com), which is in the public domain.
