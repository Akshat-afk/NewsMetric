# Plan: news that fits the reader, and a ranking that improves itself

Written on 1 January 2027, before the code. Results are in [EVIDENCE.md](EVIDENCE.md), including what did not work.

## What went wrong

A reader chose sport and got almost none. On that day's live digest:

| Answers | Sport stories in the top 10 |
| --- | --- |
| Sport "Some" | 0 |
| Sport "More" | 1 |
| Sport "More", mostly what matters to me | 2 |

1. **Supply.** 2 of 32 feeds covered sport. Nothing downstream can fix missing articles.
2. **Measurement.** Sport was scored on deaths, conflict and countries involved. All 17 sport stories scored 5 to 13 out of 100, so the order within sport was close to random.
3. **Allocation.** Answers added points to a world score. A nudge cannot promise a reader anything.

## Purpose

Two honest questions instead of one blurred feed: *what matters to the world?* and *what matters in the things I follow?* A finite page, a visible reason for every placement, and a ranking whose every change is public, tested and reversible.

## Decisions

| # | Decision | Why |
| --- | --- | --- |
| 1 | 99 feeds, every topic covered from several regions | The failure starts with supply |
| 2 | Each topic has its own "field score" | A final and a flood cannot share one yardstick |
| 3 | Answers reserve places on the page | Calibrated recommendation (Steck, 2018): a list should reflect interests in proportion |
| 4 | Some places always go to the top world stories | Guards against a closed bubble. A 20% personal share already helped readers and widened what they read at Aftenposten (Holzleitner et al., 2025) |
| 5 | The shared ranking learns first from newsrooms | Hide one region's outlets, predict what they covered. Real editorial judgement, new every day, no readers needed |
| 6 | World ranking never learns from clicks | In an audit of Twitter, people did not prefer the political posts that engagement ranking chose (Milli et al., 2025) |
| 7 | Clicks are compared only with stories skipped above them | Corrects for people clicking whatever is on top |
| 8 | Taste is learned in the browser, is shown to the reader and can be deleted | Readers value a profile they can read and change (Harambam et al., 2019) |
| 9 | A new version goes live only after passing fixed gates | Recommenders that retrain on their own output drift (Mansoury et al., 2020) |
| 10 | One story in ten tries an interest the reader has not shown yet | Added during testing: learning could not find what it never showed |
| 11 | Coverage counts separate reports, not outlets | Four papers printing one agency text are one source |
| 12 | Headlines and first scores are kept for 400 days | To judge the ranking later by which stories turned out to matter, not only by what editors chose |

The owner decided: anonymous clicks may be collected, changes that pass the gates go live by themselves, the target is a public site, and the MIND click dataset is not used for now.

## Gates for a new version

All must pass, or the current version stays:

1. Better than the current version on newer examples it was not fitted on, with the whole 95% interval above zero.
2. No more than 0.01 worse on the fixed reference events.
3. No weight moves by more than 0.05 in one step, and none drops below 0.02.
4. If there are enough reader votes (or clicks, for topic scores), it may not agree with them less.

Every attempt is recorded, including rejected ones. Any version can be restored.

## What would show this failed

- A reader who wants more of a topic gets under 3 of 10 stories from it on a normal day.
- Field scores do not beat simply counting outlets.
- Random votes or clicks get a new version accepted more than 5% of the time.

# Second plan: hindsight, memory, blind spots and other languages

Written on 1 January 2027, before the code.

| # | Decision | Why |
| --- | --- | --- |
| 13 | Foreign headlines are translated to English on this computer, then treated like any other | The scoring rules read English. Matching stories across languages without translating would group a report but could not tell how serious it is |
| 14 | A translated headline leads a story only when no English one fits, and is marked as translated | Machine translation makes mistakes, and the reader should know |
| 15 | A story's death toll is the figure several outlets agree on, with newer reports counting first | One story said "6 deaths" under a headline about 23 |
| 16 | Each change in a story is saved with the time the app learned it | "Since your last visit" has to mean what this reader could not have seen |
| 17 | Under-reported means: many killed or a major emergency, old enough to have been picked up, and few separate reports | Three checks that can be explained to a reader. The page also names the parts of the world that have not reported it |
| 18 | A story "lasted" if two or more outlets still published on it 3 to 7 days later | One number, fixed in advance, that anyone can check |
| 19 | Days when the app was not running are not judged | A laptop that was asleep would otherwise look like a world that lost interest |
| 20 | With enough judged stories, hindsight becomes the main teacher. A new version must be clearly better at predicting lasting stories or hidden newsrooms, and not worse at the other | Lasting importance over hype, without forgetting what already works |
| 21 | The track record is public, good or bad, next to a simple rival: the stories with the most outlets | A score nobody can check is only a claim |

Added during testing: Hindi was dropped because its translations invented facts, and war stories show no toll changes because separate attacks were compared.

## What would show this failed

- Fewer than 9 in 10 translated headlines keep their meaning, or a death toll changes in translation.
- The toll shown is wrong for more than 1 story in 10.
- More than 1 in 4 stories flagged as under-reported are not serious events.
- Random outcomes get a new version accepted more than 5% of the time.
