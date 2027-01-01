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

# Third plan: make the claims true, then find out if anyone wants this

Written on 1 January 2027, after comparing the app with Google News, Kagi News, Ground News and Wikipedia's list of current events.

**Status on 1 January 2027**

| Step | Built | Done when |
| --- | --- | --- |
| 1. Stop being wrong | Yes | Partly met. The false claims are gone and no death toll changed. The Panama story rose from 275th to 67th, not to the top 50 |
| 2. Under-reported | Yes, hidden and switched off | Waiting: 0 of 30 claims checked. Needs GDELT switched on, a download of about 1.7 GB or 14 days of running, and a person to check the claims |
| 3. Outside exam | Yes | Waiting: 0 of 10 settled days. The first day is recorded only in a test copy. Needs a contact address for Wikipedia |
| 4. Ranking by cause | Yes, without the trained model | Waiting for the ten days of step 3. Held-out accuracy is 0.898, above the 0.88 limit |
| 5. Permission | The list, the marks and the switch | Partly met. With the switch no feed marked as forbidden is used, and what is left was measured for one day. 35 outlets are still unclear. Asking outlets and legal advice are open |
| 6. Online with 20 testers | Instructions only | Not started. Nothing is online |

Details: sections 9 and 12 to 14 of [the evidence](EVIDENCE.md).

## What went wrong

| Problem | Example | Cause |
| --- | --- | --- |
| Most "under-reported" claims are false | Ebola passing 7,000 deaths: "1 of 78 outlets". Google News shows 74, and five of them are outlets this app reads | The app looks back 72 hours. The others reported it five days earlier. A late follow-up looked like a story nobody had |
| The test missed it | "7 of 8 were grave" | It checked whether the stories were serious, never whether they were under-reported |
| A former president's 10-year sentence ranked 275th | Panama, Martinelli | "Sentenced" was added to the words that mean old news, to fix death tolls. It now marks every court ruling as old |
| One drowned tourist ranked 22nd | "emergency visas", "for the past 20 years" | Words are counted without their meaning: an emergency, and an effect that lasts 20 years |
| A 9/11 conspiracy theory ranked 41st, as a disaster | "September 11, 2001 attacks" in the summary | An event from 2001 is counted as today's |
| The end of a trade deal for two countries has severity 0 | South Africa and Rwanda | Severity knows deaths and disruption, not decisions |
| Laws and fireworks are filed under science | UK smoking ban | Known: one story in four has the wrong topic |
| 4 or 5 of Wikipedia's 14 events were not in the app at all | A bank closing in Bangladesh, 12 dead in South Africa | None of the 79 outlets had them, or they were missed |
| Nobody uses it | | It is not online |
| Permission to use the feeds is unclear | The terms of Al Jazeera, the New York Times and the UN say personal, non-commercial use only. The Times of India also forbids aggregating | Never checked outlet by outlet |

## Step 1. Stop being wrong

1. Hide "Under-reported" until step 2 passes its test.
2. Correct the false Ebola line in EVIDENCE.md, and say how the mistake was made.
3. "Sentenced", "convicted" and similar words mark old deaths only, not old news.

**Done when** the false claims are gone from the site and the documents, the Panama story is back near the top 50, and the 20 of 21 correct death tolls stay correct.

## Step 2. Rebuild "Under-reported" so each claim has proof

1. **Look back 14 days, not 3.** The archive already keeps every headline for 400 days. Search it before saying anything.
2. **Look outside our own outlets.** GDELT publishes a free list of the headlines it finds worldwide, in small files, and allows any use, including commercial. Its search service refused our requests, so the files are the way. Google News is not an option: the terms we found forbid automated use.
3. **Compare the event, not the article.** "Ebola" and "DR Congo" in any report counts, whatever the death toll that day.
4. **Three answers, not two:** widely reported, few reports found, or cannot tell. Only the second is shown. Without 14 days of history or without GDELT, the answer is "cannot tell".
5. **Show the proof.** "We checked N sites over 14 days and found these 3 reports", with links. No more "no outlet in Europe".
6. **Count copies once.** Four papers with the same agency text are one report.
7. **Use the same list to find what we miss.** Grave events that GDELT has and our outlets do not are the best candidates.

**Done when**, on at least 30 flagged stories from 5 different days, 9 in 10 are confirmed by hand in a search engine the app does not use. The four stories known to be wrong must disappear and the Benin arrests must stay. If this cannot be reached, the feature is removed for good.

## Step 3. An exam we do not write ourselves

Until now the same AI wrote the rules, the ratings and the tests. That is how the mistakes above got through.

1. Every day, save the events that Wikipedia's editors list, and count how many are in our top 20. Record the same for other front pages by hand on the test days.
2. Put the result on the public track record page, good or bad.
3. New rule for all work: a claim shown to readers must be checked against an outside source before release.

**Done when** ten days are recorded. Starting point: 5 of 14 in our top 20, 3 in Google's World page, 2 on its front page.

## Step 4. Fix the ranking by cause, not by word

1. **Whose event is it?** Only words about what happened now count. Events with an old date and background sentences do not.
2. **How many people does it touch?** A story about one person gets a low limit on severity and reach, unless that person holds or held high office.
3. **Decisions count.** Ending a treaty, a trade deal, a bank or a government gets severity without deaths.
4. **Newsroom interest cannot lift small stories.** It gave the drowned tourist 9 points. It will count less when severity is low.
5. **Daily listings out:** earthquake, price and weather pages that are made every day.
6. **Topics:** laws go to politics, celebrations to culture. Measure again on outlets not used for learning.
7. **If rules are not enough,** train a small model on rated events and keep whichever does better on step 3.

**Done when**, tuned on days 1 to 5 and tested on days 6 to 10: more Wikipedia events in the top 20 than Google's World page on at least 4 of the 5 test days, at most 1 trivial story in the top 20 per day, and held-out pair accuracy not below 0.88.

## Step 5. Permission

1. List all 79 outlets with what their terms say: allowed, personal use only, forbidden, or unclear.
2. Mark each feed in `sources.json`, so that a public site can switch off those that do not allow it.
3. Show less where that helps: headline, link and our own facts, without the outlet's summary.
4. Ask outlets that matter for permission. Get legal advice before earning money.

**Done when** the public version uses no feed whose terms forbid it, and steps 3 and 4 have been measured again with the feeds that are left.

## Step 6. Put it online and ask 20 people

1. Run it on a server that is always on. The hindsight record needs 8 days without long gaps.
2. Find 20 people who follow world news and are not friends doing a favour. Students of journalism or politics, and aid workers, are the best fit.
3. Ask them one thing after two weeks: would you miss it? Count how many come back without a reminder, and what they open.

**Done when** at least 8 of 20 still come back in the second week. If fewer than 4 do, the idea needs to change, not the code.

## Not now

Audio, AI summaries, more languages and accounts. (Apps were on this list too. The owner asked for them on 1 January 2027: see [the phone app](APP.md).) Kagi and Particle already do most of this well. Only readers asking for it puts one of these on the list.

## Order

Step 1 first, alone. Then 2 and 3 together, because 3 needs days to fill. Step 4 after five days of step 3. Step 5 can start at any time and must end before step 6.

## What could go wrong

- **GDELT may be slow, incomplete or stop.** Then the answer is "cannot tell" and nothing is shown. A paid news service is the fallback.
- **Few stories may be truly under-reported.** An empty list on some days is fine. A wrong one is not.
- **Permission may remove big outlets.** Better to know before launch than after.
- **Wikipedia's editors have their own blind spots.** They are a second opinion, not the truth.
