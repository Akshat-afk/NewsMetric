<div align="center">

<img src="newsmetric/static/icon.svg" width="88" alt="">

# NewsMetric

**The ten stories that mattered today, and why.**

[What you get](#what-you-get) · [Run it](#run-it) · [On your phone](#on-your-phone) · [How the ranking works](#how-the-ranking-works) · [How good is it?](#how-good-is-it)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/desktop-light.webp">
  <img src="docs/images/desktop-dark.webp" alt="The NewsMetric site: a planet with a beam of light for each top story, beside the day's stories with the largest headline first">
</picture>

</div>

NewsMetric reads 124 news feeds of 79 outlets around the world, in English, Spanish, French and Arabic. It groups reports of the same event and ranks the events by how much they matter. The bigger the headline, the more important the story. It runs on your own computer as a website, and by itself in an app for iPhone and Android.

## What you get

<table>
  <tr>
    <td width="25%"><img src="docs/images/today.webp" alt="Today: the date, the planet and the top story"></td>
    <td width="25%"><img src="docs/images/story.webp" alt="A story: seven reasons for its score, each with a bar"></td>
    <td width="25%"><img src="docs/images/for-you.webp" alt="For you: a page with more sport, technology and science"></td>
    <td width="25%"><img src="docs/images/briefing.webp" alt="The briefing: one story on a full screen"></td>
  </tr>
  <tr>
    <td valign="top"><b>Today</b><br>One ranking of the world, the same for everyone.</td>
    <td valign="top"><b>Every score explained</b><br>The reason for each part, and every outlet that covered it.</td>
    <td valign="top"><b>For you</b><br>More of your topics, teams, people and countries. Every story says why it is there.</td>
    <td valign="top"><b>The briefing</b><br>Ten stories, one at a time. Then it says you are done.</td>
  </tr>
</table>

### A planet you can explore

<img align="right" width="290" hspace="24" src="docs/images/zoom.webp" alt="Zooming in on the globe from space to the eastern Mediterranean, and back out">

Each top story is a beam of light where it happened. The taller the beam, the more it matters, and the planet turns as you read. The lit side is where the sun is up right now.

- **Turn it** with a finger or the mouse.
- **Come closer** with a pinch, a double tap or the plus button. Coasts get detailed and countries get their names.
- **Tap a country**, even the smallest, to see all of its news.
- **Search** every story of the day, or pick a topic.

### It keeps itself honest

- **It remembers.** Come back later and a story tells you what changed, such as "Deaths reported rose from 42 to 65".
- **It checks itself.** A week later it looks up which of its top stories still mattered, and each day it can compare its top 20 with the events Wikipedia's editors list. Both results are on the site, good or bad.
- **It learns, in the open.** Your browser learns from what you open, and you can see, delete or switch off what it learned. The shared ranking tries to improve once a day and has to prove it first. Every attempt is public on the site.

<br clear="right">

Why it works this way: [the plan](docs/PLAN.md) and [the evidence](docs/EVIDENCE.md), including what did not work.

## Run it

Needs [Rust](https://rustup.rs) 1.92 or newer, and a compiler for C: on a Mac `xcode-select --install`, on Ubuntu `sudo apt install build-essential`.

```bash
git clone https://github.com/Akshat-afk/NewsMetric.git && cd NewsMetric
```

```bash
cargo install --path engine
```

```bash
newsmetric serve
```

Building takes a few minutes, once. Then open http://127.0.0.1:8000. The first ranking takes about a minute, because a 90 MB language model is downloaded once. Stories in other languages join a few minutes later: their translation models are another 350 MB, also downloaded once. After that the news refreshes every 30 minutes.

It was built and tested on a Mac with Apple silicon. Linux and Windows should work, but nobody has tried them yet. There is no ready-made [ONNX Runtime](https://onnxruntime.ai) for Macs with an Intel processor, so there the build stops.

<details>
<summary><b>All commands</b></summary>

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

</details>

<details>
<summary><b>Settings</b></summary>

Set these as environment variables.

| Setting | Default | Meaning |
| --- | --- | --- |
| `NEWSMETRIC_DB` | `var/newsmetric.db` | Where the SQLite database is kept |
| `NEWSMETRIC_MODELS` | `~/.cache/newsmetric` | Where the language models are kept |
| `NEWSMETRIC_REFRESH_MINUTES` | `30` | Minutes between refreshes. `0` turns them off |
| `NEWSMETRIC_LANGUAGES` | `es,fr,ar` | Languages to translate. Leave it empty for English only and no extra download |
| `NEWSMETRIC_CONTACT` | empty | An email address or web page that Wikipedia may see. It asks automated readers for one. Without it the daily comparison does not run |
| `NEWSMETRIC_GDELT` | `0` | `1` reads GDELT's list of headlines worldwide, about 120 MB a day, to check "under-reported" claims |
| `NEWSMETRIC_PUBLIC` | empty | `1` drops feeds whose terms do not allow a public site. `strict` also drops those we are unsure about |

Run one `serve` process per database: each process refreshes by itself.

</details>

<details>
<summary><b>Before you open it to the public</b></summary>

- Put a web server with HTTPS in front of it. Votes and opens are limited per address, so NewsMetric must see the real one: if the web server runs on another machine, set `FORWARDED_ALLOW_IPS` to its address.
- The limits stop simple floods, not a determined group with many addresses. Keep an eye on `newsmetric history`.
- The site stores votes with a random id, and counts of "this story was opened, that one above it was not" without any id. Sharing opens is on by default and can be switched off by the reader. Privacy laws may ask for consent first. Get advice for the countries you serve.
- Set `NEWSMETRIC_PUBLIC`. Most outlets do not allow a public site to use their feed: see [the list](docs/TERMS.md). Get legal advice first.
- [Running it on a server](docs/SERVER.md) has the steps, and [the tester guide](docs/TESTERS.md) the questions for your first readers.

</details>

<details>
<summary><b>Ranking your own CSV</b></summary>

```bash
newsmetric rank Articles.csv -o ranked.csv
```

`Heading` is required. `Article`, `NewsType`, `Date` and `Outlet` are used when present. The result adds `Score`, `Topic`, `Event`, `ArticlesInEvent` and `Why`.

</details>

## On your phone

- **From the browser**: open the site and choose "Add to Home Screen" (iPhone) or "Install" (Android). It then opens like an app and shows the last news without a connection. Browsers allow this only over HTTPS or on `localhost`.
- **As an Android app**: download the `.apk` from [the latest release](https://github.com/Akshat-afk/NewsMetric/releases/latest), open it on your phone and allow the installation. Needs a 64-bit phone with Android 7 or newer, which almost all are.
- **As an iPhone app**: the same page has an `.ipa` for iOS 15.1 or newer. It is not signed, so it only installs after you sign it with your own Apple account. On a Mac you can also [build it in Xcode](docs/APP.md), which signs it once you choose your account there.

**The app needs no server.** It reads the English outlets and ranks the news on the phone, each time you open it and the last ranking is more than half an hour old. Your own server adds what a phone leaves out: outlets in Spanish, French and Arabic, and the comparison with Wikipedia. To use one, start it with `newsmetric serve --host 0.0.0.0` and enter your computer's address in the app's settings, such as `192.168.1.5:8000`.

Apps older than 1.2.0 always need a server. To build the apps yourself, see [the phone app](docs/APP.md).

## How the ranking works

```mermaid
flowchart TB
  A["124 feeds"] --> B["Translate to English"] --> C["Group reports of one event"] --> D["Score on seven questions"]
  D --> E["Today"]
  D --> F["For you, in your browser"]
  D --> G["Look back a week later"]
  G -- "improve, only if proven better" --> D
```

Each event gets 0 to 3 on seven questions, on a fixed scale, so scores can be compared between days.

| Part | Weight | Based on |
| --- | --- | --- |
| Severity | 28% | Deaths, conflict, emergencies, disruption, and decisions such as ending a treaty. Low for a story about one private person |
| Coverage | 25% | Number of separate reports. Outlets that print the same text count as one |
| Reach | 22% | Countries involved, global bodies |
| Lasting effect | 9% | Laws, wars, treaties, time in the news |
| Rarity | 8% | Firsts and records, or routine |
| Knock-on effects | 8% | Economy, energy, health, migration and so on |
| Newsroom interest | 11% | Learned: the kind of story newsrooms in other regions pick up. Counts less when nothing serious happened |

These are starting weights, scaled to add up to 100%. In the world ranking, sport counts for 45%, culture for 50% and crime for 85% of its score.

**For you** (`static/personal.js`, `static/taste.js`) runs on your own device, so answers are never sent to the server. Places are shared out between your choices in proportion, the way some parliaments share out seats. The seventh story of every ten tries something you have not asked for.

<details>
<summary><b>Every step in detail, with the file it is in</b></summary>

The files are in `engine/src`.

1. **Fetch** (`feeds.rs`): headline, short summary and link only. Full articles are never stored. Headlines, links and scores are kept for 400 days, without summaries, to check later which stories turned out to matter. Expect the database to grow by roughly 1.5 MB a day for the first ten weeks, and less after that. Outlets are listed in `engine/sources.json`.
2. **Translate** (`translate.rs`): Spanish, French and Arabic headlines are turned into English on your computer with the Opus-MT models. Nothing is sent to a translation service. A translation that changes a number, names a new country or looks unsure is thrown away, and the page marks every headline that was translated.
3. **Group** (`events.rs`): articles are one event when they share meaning (MiniLM embeddings), words and place within 72 hours. Related events are then folded into one story when they fit all of it, not just one part.
4. **Score** (`score.rs`, with its words and weights in `rules.json`): each event gets 0 to 3 on seven questions, on a fixed scale, so scores can be compared between days.
5. **Score within the topic** (also `score.rs`): sport, culture, technology, science and business also get a score on their own scale, such as what is at stake and whether something actually happened.
6. **Remember** (`digest.rs`, `toll.rs`): death tolls and new events are saved with the time the app learned them. The toll is the highest figure that two outlets agree on.
7. **Check for under-reported news** (`outside.rs`, `claims.rs`): hidden from readers for now. The first version made false claims. The new one looks through 14 days of our own headlines and GDELT's, and answers "widely reported", "few reports found" or "cannot tell". Readers will see it only after 30 claims from 5 days were checked by hand and 9 in 10 were right.
8. **Look back** (`hindsight.rs`, `exam.rs`): a story lasted if two or more outlets still published on it 3 to 7 days later. Days when the app was mostly off are not judged. The exam counts how many of Wikipedia's events were in our top 20.
9. **Improve** (`learn.rs`): once a day the app hides one region's newsrooms and learns to predict what they ran. A new version goes live only if it does better on newer events and still agrees with the rated ones. After about two weeks of judged days, hindsight becomes the main teacher. What readers open can only adjust the order within a topic, never the world ranking.

</details>

## How good is it?

`newsmetric evaluate` uses 140 events from 1 January 2027, rated 0 to 3 for importance. "Pair accuracy" is how often the more important of two events is ranked higher (0.5 is chance).

| | Pair accuracy | Counting outlets only |
| --- | --- | --- |
| Events used for tuning | 0.90 | 0.76 |
| Held-out events | 0.90 | 0.77 |

Within topics, on 130 other events, it is 0.86 on events used for tuning and 0.73 on held-out events (counting outlets: 0.73 and 0.64).

Read these numbers with care. The ratings were made by an AI from headlines, not by people, they cover one day, and the same author wrote the scoring rules. The held-out events were not used to tune the scores directly, but they also appeared in the live ranking that was looked at while fixing bugs. Replace them with your own: copy `engine/data/reference_events.json`, change the labels and run `newsmetric evaluate --labels yours.json`.

On the events Wikipedia listed for 31 December and 1 January, our top 20 had 5 of 15 and Google's World page 2 of 15, by automatic matching. That is one day, and the rules were adjusted on it. A fair test needs ten days.

> [!NOTE]
> Known limits: about 1 translated headline in 9 is still misleading, Hindi and Portuguese are not read, rules can misread unusual wording, separate attacks in one war are sometimes mixed, and about one story in four may be filed under the wrong topic.

## Development

```bash
cargo test --release --manifest-path engine/Cargo.toml
```

The pages have their own tests, which need Node.js:

```bash
node --test tests/*.test.mjs
```

| Where | What |
| --- | --- |
| `engine/` | The ranking, the server and the command line, in Rust. [Start here](engine/README.md) |
| `newsmetric/static/` | The pages: plain HTML, CSS and JavaScript modules, with no build step. Start reading at `app.js`; `globe.js` draws the planet |
| `mobile/` | The iPhone and Android app, which carries a copy of the pages and the engine |
| `tests/` | The tests of the pages |
| `docs/` | The plan, the evidence, and guides for servers, phones and testers |
| `testing/`, `IND/` | The original experiments and their data. The engine replaces them: the first ranker put 9 cricket articles in its top 10, because its "events" were whole topics |

## Credits

The Archivo typeface in `newsmetric/static/fonts` is under the SIL Open Font License. The country shapes in `world.json` and `coasts.json` are simplified from [Natural Earth](https://www.naturalearthdata.com), which is in the public domain. The programs contain [ONNX Runtime](https://onnxruntime.ai) (MIT License), and the phone apps a shrunken copy of the [all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) language model (Apache License 2.0). Headlines in the pictures belong to their outlets.
