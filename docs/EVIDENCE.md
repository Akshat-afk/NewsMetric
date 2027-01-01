# Evidence

What was measured, what was read, and what did not work. Measured on 1 January 2027 on live news. The plan these results answer is in [PLAN.md](PLAN.md).

**Read this first.** Everything here comes from one day of news. The importance ratings were made by an AI from headlines, not by people. The readers in section 4 are simulated. Nothing here shows yet that real readers are happier: that needs real readers.

## 1. Does a reader get what they asked for?

One topic set to "More", everything else left alone. Stories of that topic in the top 10:

| Topic | Old app | New feeds, old ranking | New app |
| --- | --- | --- | --- |
| Sport | 1 | 2 | 4 |
| Culture | 1 | 1 | 4 |
| Science | 1 | 2 | 4 |
| Technology | 2 | 2 | 4 |
| Politics | 2 | 2 | 3 |
| Crime | 2 | 2 | 3 |
| Business | 3 | 4 | 5 |
| Disasters | 4 | 4 | 4 |
| World | 9 | 8 | 5 |

More feeds alone did not fix it. Reserving places did. "World" falls because the page now keeps room for other topics: 5 or 6 topics appear in every one of these top tens.

Sport articles in the last two days rose from 83 to 468, from 99 feeds of 57 outlets.

## 2. Is the order within a topic any good?

Pair accuracy: of two rated events, how often the more important one is ranked higher. 0.5 is guessing.

| | Events | Topic's own score | World score | Counting outlets |
| --- | --- | --- | --- | --- |
| Used for tuning | 65 | 0.861 | 0.755 | 0.730 |
| Held out | 65 | **0.734** | 0.699 | 0.642 |

The fall from 0.861 to 0.734 means the word lists fit the tuning events better than new ones. The held-out lead over the world score (0.035) is small for 65 events. All 130 headlines had also been seen before the word lists were written. Treat 0.734 as the optimistic end.

The world ranking did not get worse: 0.895 on held-out events, as before.

## 3. Does the ranking really improve itself?

**The teacher.** Hide every outlet of one world region, score events from the rest, and ask whether the score predicts what the hidden editors ran. This needs no readers.

| | Before | After | 95% interval of the gain | Result |
| --- | --- | --- | --- | --- |
| First attempt | 0.587 | 0.627 | +0.014 to +0.070 | Went live |
| Second attempt | 0.619 | 0.623 | includes zero | Rejected |

**Can luck get through?** Outcomes were shuffled, so that there was nothing to learn, and attempts were made over and over:

| Current version | Attempts | Accepted by luck |
| --- | --- | --- |
| The starting point | 967 | 24 (2.5%) |
| One that has learned | 640 | 11 (1.7%) |

The limit set in the plan was 5%. At one attempt a day, pure noise would still get through every month or two. The fixed rated events limit the harm, and any version can be undone.

**Limits of this teacher.** It rewards predicting editors, and editors are not always right. Whether something actually happened (rather than a quiz or a guide) barely predicted what editors ran (0.493, no better than guessing). It is kept because it serves readers, and learning may not lower its weight, or that of severity.

## 4. Does it learn a reader?

Simulated readers asked only for "More" of a topic but really loved one interest inside it. 60 readers for each row, 28 days, all drawn from one day's stories. Loved stories in the top 10 during week 4:

| Hidden interest | Learning off | Learning on |
| --- | --- | --- |
| Cricket | 1.28 | 1.82 |
| Tennis | 0.01 | 0.61 |
| Artificial intelligence | 1.12 | 1.29 |
| Space | 0.00 | 0.78 |
| Music | 1.67 | 2.08 |
| Energy | 0.82 | 0.99 |

Learning kept about 4 topics in the top ten, even for readers who opened stories at random. The simulation was also used to design this feature, so it shows that the mechanism works, not how much real readers gain.

## 5. Are stories put together correctly?

Found after the first release: the 11th most important story in the world was "India Cricket Team Full Schedule 2027". It was 68 unrelated articles, chained together because each resembled one other article that mentioned India and the new year. It was credited with 16 outlets.

An event now has to fit the story's main event and, on average, every event already in it. What the average story has in common is taken out first.

Pairs of headlines were labelled "same story" or not by an AI, without seeing what the app had decided. Unclear pairs were left out.

| | Old | New |
| --- | --- | --- |
| First sample: joins that were right | 15 of 83 | |
| Fresh sample: wrong pairs that were joined | 54 of 58 | 15 of 58 |
| Fresh sample: right pairs that were joined | 8 of 8 | 7 of 8 |
| Both samples, after a stricter limit was chosen from them | | 10 of 15 joins right |
| Place of the cricket schedule in the world ranking | 11 | 284 |

The price is that one real story is more often split in two. About a third of joins may still be wrong, mostly neighbouring topics. The last limit was chosen on the same pairs it is reported on, so expect slightly worse on other days.

## 6. Are four outlets four reports?

Outlets that share a run of 10 words, or three quarters of a headline, now count as one report. 31 of 91 stories with three or more outlets contained such copies. Of 30 detected pairs checked by eye, about 25 were plainly the same text. The rest shared a stock phrase or a quoted ruling.

Agencies could not be identified by name: only 32 of 3,682 feed items credited one. Rewritten agency copy is missed, so the count of separate reports is still too high.

This did not make the ranking agree better with the rated events (0.893 on held-out events, from 0.895). It is kept because the count shown to readers should be true.

## 7. Can other languages be trusted?

25 feeds from 22 more outlets. Articles from Latin America went from under 2% to 12% of the total, and the Middle East and Africa from 4% to 8%. India fell from 35% to 29%.

Headlines are translated on this computer by small Opus-MT models. An AI that reads the languages graded them: does the English keep the meaning?

| | Unseen headlines that kept their meaning |
| --- | --- |
| Spanish | 36 of 39 |
| French | 20 of 23 |
| Arabic | 19 of 22 |
| Hindi | Most failed. "Snowfall in Kashmir" became "the roof of 4 days that died in Ur of Egypt", so Hindi is left out |

Together that is 75 of 84, or 89%. **This just misses the 9 in 10 set in the plan.** Spanish passes, French and Arabic do not. Typical mistakes: "Colonia" in Uruguay became Cologne, "cyberattacks in healthcare" became "Healthy Cyberattacks", and "a generation that will never buy cigarettes" became "Jill's never gonna buy cigarettes". No number or death toll was wrong. Translations are kept because each one is marked on the page, and an English headline leads the story when there is one.

What helped most: comparing four candidate sentences, translating Arabic piece by piece, and dropping translations that are unsure, change a number or name a country the original does not. About 1 in 10 headlines is dropped. These checks caught "the Democratic Republic of the Congo" in a headline about Guinea-Bissau, and "the city of Beijing" in one about Chile. After grading, one more check was added: a translation that loses a well-known name ("Inganyahu" for Netanyahu) is dropped. It would have removed one of the three Arabic mistakes.

## 8. Does it remember correctly?

- **Death tolls.** The old rule was wrong for 5 or 6 of 26 stories: "kills 33-year-old" was read as 33 deaths. After fixing each cause it was right for 20 of 21 on the same day's news. No other day has been tested. One mine accident is still mixed with another.
- **Rising tolls.** Replaying two days of news in steps, both "rises" it claimed were two separate attacks in a war. War stories no longer show toll changes. No true rise happened in the replay, so that case is only covered by made-up tests.

## 9. Is the under-reported list right?

Flagging by severity words gave 33 stories, and about half were nonsense, such as a feud over Christmas decorations. With plain facts instead (10 deaths or a named kind of catastrophe), 8 were flagged and 7 were grave. The eighth, a winter storm in Japan credited with a typhoon season's deaths, led to a fix. That test asked the wrong question.

**Correction.** This section used to say that Ebola passing 7,000 deaths in DR Congo was "found at 1 of 78 outlets" on 1 January 2027. That was false. Google News showed 74 outlets, and five of them are outlets this app reads. They had reported it on 26 December, five days earlier.

How the mistake was made: the app looked back 72 hours, so a late follow-up looked like a story nobody had. The check "7 of 8 were grave" only asked whether the stories were serious, never whether they were under-reported. Of the seven stories shown that day, four were widely reported (Ebola 74 outlets, the attacks on Riyadh 77, beheadings in Mozambique 60, a stampede in Nigeria 47), cholera in Mozambique had 11, mostly one agency text, influenza in Mexico could not be settled, and only the arrests after the coup attempt in Benin (2) was right.

**The new check** compares events, over 14 days of our own headlines and GDELT's worldwide list, and may answer "cannot tell". We tried it on those seven stories with 20 GDELT files (17 MB), about 1% of the 14 days:

| Story | Answer with 1% of the data | Separate reports found |
| --- | --- | --- |
| Ebola, DR Congo | Widely reported | 17 |
| Attacks on Riyadh | Widely reported | 59, some about other attacks |
| Stampede, Nigeria | Widely reported | 13 |
| Beheadings, Mozambique | Cannot tell | 4 |
| Cholera, Mozambique | Cannot tell | 2 |
| Coup arrests, Benin | Cannot tell | 2 |
| Influenza, Mexico | Cannot tell | 0 |

So none of the false claims would be shown. But neither would the true one: "few reports found" needs nearly all the data, and has only been tested with made-up headlines. The check also missed "ébola" in Spanish until a test caught it. GDELT itself does not see everything.

The list stays hidden, on the page and in the API, until 30 claims from 5 days have been checked by hand and 9 in 10 were right. So far 0 have been.

## 10. Does the ranking see what will last?

The real answer needs a week of waiting. Two checks were possible on the first day:

| Stories known 24 or 36 hours earlier: which were still reported in the last 14 hours? | Score | Number of outlets |
| --- | --- | --- |
| 36 hours earlier (17 of 364 lasted), told apart correctly | 86% | 64% |
| 24 hours earlier (35 of 519 lasted), told apart correctly | 75% | 68% |
| Of the top 10 from 36 / 24 hours earlier, still reported | 3 / 8 | 4 / 6 |

One day is not a week, and the numbers are small: the top 10 did not clearly beat counting outlets.

In simulations, random outcomes got a new version accepted in 1 of 100 tries. When lasting stories did share a trait, its weight rose as it should, and 3 of 12 versions went live. The rest were stopped, mostly by the rule that a version must still agree with the rated events.

## 11. Speed and safety

- A refresh takes 5 to 35 seconds, depending on how many feeds are slow. The first one also translates about 700 articles, which takes two to three minutes in the background. One laptop sent about 4,300 digests a second to 8 connections on the same machine, which leaves out the network.
- Vote and open floods from one address are cut off. A database from the previous version upgrades in place, checked on a copy.

## 12. Does an outside list of events agree?

Until now one AI wrote the rules, the ratings and the tests. Wikipedia's editors list the day's events by hand, so they are an exam we do not write ourselves.

- **Matching.** An event and a headline match when their meaning is close enough (0.65). That number was chosen on 14 events. On 36 other events, from 29 and 30 December, it found 10 matches: 8 right and 2 about the next step of the same story. It missed 4. So the results are a little too low.
- **First day.** 1 January: 0 of 4 events in our top 20, and 1 further down. Not settled: the list was read early in the day and will grow.
- **With 31 December added:** 5 of 15 in our top 20, 4 of 15 with the rules before the changes below, 2 of 15 in Google's World page. The Google page was saved half an hour earlier. These days were also used to find the mistakes, so this is not a test.
- No earlier day was filled in, because the app did not rank on it. Ten settled days are needed.
- The app read Wikipedia under a name that looked like a browser and was refused. Wikipedia's rules ask for an honest name and a way to reach the operator. The app now reads nothing from it until the operator sets one.

## 13. Did the ranking rules get better?

The known mistakes of 1 January were used to write the new rules, so this shows that the causes were found, not that the ranking is better.

Ranks are places in the list of about 580 stories that the app keeps, from the same news with the old and the new code.

| Story | Rank before | Rank after |
| --- | --- | --- |
| Former president of Panama sentenced to 10 years | 275 | 67 |
| Tourist drowned in Australia | 22 | 81 |
| Former minister doubts the 9/11 attacks | 41 | Too low to be kept |
| New year fireworks | 25 | 270 |
| South Africa and Rwanda removed from a trade deal | 62 | 20 |

- **Agreement with the ratings:** 0.898 on held-out events (0.895 before), 0.904 on tuning events (0.902). Within topics nothing changed: 0.735 held out.
- **Death tolls:** 41 events with a toll, none changed.
- **Trivial stories in the top 20,** on news fetched half an hour later: 1 before (a footballer's boat accident), 0 after. Most of those stories were the same as before, so this is not a test either.
- **Topics:** right for 69.3% of 1,340 articles from outlets not used for learning, before and after. The first rules made it slightly worse (69.1%), because newsrooms file trade laws under business. The smoking law is now politics and the fireworks are culture. This measure is stricter than the one that gave 76% below.
- **Found in review:** the first version of the "one person" rule matched "national", "student" and "driver" anywhere, so "National power grid collapses" counted as one person's story. All tests had passed. Those words now count only next to what happened to that person, and ten such headlines are tests.
- **Missed:** the plan wanted the Panama story near the top 50. It is 67th, and was 70th on news fetched half an hour later.
- A small trained model was not tried. First we need ten days to see whether the rules are enough.

## 14. May a public site use these feeds?

We opened the terms of all 79 outlets where they opened normally. [The full list](TERMS.md) has the page and a note for each.

| Terms | Outlets | Feeds |
| --- | --- | --- |
| Allowed, with conditions | 7 | 18 |
| Personal use only | 16 | 30 |
| Forbidden | 21 | 30 |
| Unclear: refused to open, not found, or silent | 35 | 46 |

| Feeds used | Outlets | Stories on 1 January | Wikipedia's 15 events in the top 20 |
| --- | --- | --- | --- |
| All, on your own computer | 79 | 1,280 | 5 |
| Without "personal only" and "forbidden" | 42 | 619 | 3 |
| Only "allowed" | 7 | 85 | 2 |

With only the allowed outlets this is no longer a world news service: 7 outlets, and only the BBC covers general news.

## What did not work

- **"Under-reported", first version.** Most of its claims were false. See section 9.

- **Hand-written topic scores alone.** On hidden newsrooms they did worse than counting outlets (0.628 against 0.653). Adding learned newsroom interest at 20% brought them to 0.696.
- **More weight on newsrooms in the world ranking.** 20% predicted editors better but agreed less with the ratings (0.860 on held-out events, from 0.895). It stays at about 10%.
- **Interests as bonus points.** A reader who chose cricket could still get only football. Interests now have reserved places.
- **Learning without trying.** The first version never found tennis or space for readers who loved them, because it never showed them. The seventh story of every ten now tries something new.
- **Topics from example sentences.** Right 69% of the time on outlets not seen before. Learning from the outlets' own sections: 76%. About one story in four may still be filed under the wrong topic.

## What the design is based on

| Finding | Source | Used for |
| --- | --- | --- |
| A list should reflect a person's interests in proportion, not only the strongest one | [Steck, 2018](https://scispace.com/pdf/calibrated-recommendations-4kfm63hhtr.pdf) | Reserved places |
| Almost all such studies (88% in one survey) were tested offline only | [Survey, 2025](https://arxiv.org/pdf/2507.02643) | Caution about our own numbers |
| Giving 20% of a front page to personal picks raised clicks, cut scrolling and widened what people read | [Aftenposten](https://arxiv.org/html/2510.09136) | Mixing world and personal stories |
| People did not prefer the political posts that engagement ranking picked for them | [Milli et al., 2025](https://pmc.ncbi.nlm.nih.gov/articles/PMC11894805/) | The world ranking never learns from clicks |
| Recommenders trained on their own output narrow over time | [Mansoury et al., 2020](https://arxiv.org/abs/2007.13019) | Newsrooms as the main teacher |
| Trying uncertain options on purpose raised news clicks by 12.5% (estimated offline) | [Li et al., 2010](https://arxiv.org/abs/1003.0146) | The seventh story |
| Readers value a profile they can read and edit | [Harambam et al., 2019](https://www.ivir.nl/publicaties/download/paper_recsys_19.pdf) | "What the app has learned about you" |
| Control raised the feeling of control, but not satisfaction, and settings were rarely used | [Amsterdam study](https://dare.uva.nl/id/ea1f946a-f4c9-401e-8a1d-b0fa8fd2e7b8) | The app must also work without answers |
| 42% of people sometimes or often avoid the news | [Reuters Institute, 2026](https://reutersinstitute.politics.ox.ac.uk/digital-news-report/2026/dnr-executive-summary) | A page that ends, and a filter for upsetting news |

## What to measure next

0. Wikipedia's list against our top 20, for ten settled days. Tune on the first five, test on the last five.
1. Ratings by people. At least three raters for 200 events, from several days.
2. Real readers. Show some the page with learning and some without, and compare how many come back after two weeks.
3. The same tables after 30 days of news. `newsmetric history` shows every attempt.
4. Hindsight. `newsmetric track` gives the first real answer 8 days after the app starts running, and the ranking starts to learn from it after about two weeks.
