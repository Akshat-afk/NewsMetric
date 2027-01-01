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

## 5. Speed and safety

- A refresh takes 5 to 35 seconds, depending on how many feeds are slow. One laptop sent about 4,300 digests a second to 8 connections on the same machine, which leaves out the network.
- Vote and open floods from one address are cut off. A database from the previous version upgrades in place, checked on a copy.

## What did not work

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

1. Ratings by people. At least three raters for 200 events, from several days.
2. Real readers. Show some the page with learning and some without, and compare how many come back after two weeks.
3. The same tables after 30 days of news. `newsmetric history` shows every attempt.
