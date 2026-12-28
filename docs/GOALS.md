# Goals, streaks and milestones

The rules Michi counts by, in plain words. The code is `src/totals.rs` (days, streak, weeks), `src/progress.rs` (what is left, pace, the sentences), `src/plans.rs` (goals with an end), `src/heading.rs`, `src/recap.rs`, `src/milestones.rs` and `src/achievements.rs`. `tests/goals.rs` checks each rule here. [API.md](API.md) shows the answers.

Nothing here is stored except goals, rest days, milestones and achievements. Everything else is worked out from the log each time, so a corrected entry corrects every number.

## Days and weeks

- A day starts at 04:00 local time. Reading at 01:30 belongs to the evening before.
- A week starts on Monday at 04:00.
- An entry that runs over 04:00 is split between the two days.
- When the clocks change, the Saturday has 23 or 25 hours. Nothing is lost or counted twice.
- **After a flight** days start by the clock there, once Michi knows (Settings, or [`PATCH /settings`](API.md#patch-settings)). The day of the move is shorter or longer: from Berlin to Singapore in summer, the day you leave has 20 hours and the next one 22, if you land at 06:00. On the way back one has 30. Each is still one day with one goal. Until Michi knows, days go on by the clock at home, and 04:00 in Berlin is 10:00 in Singapore.
- **The wrong time zone, changed again, leaves no trace.** Without a rule, London, Tokyo and London again at 20:00 would begin the next day eight hours early, and it would last 32 hours. So a stay of less than three hours isn't one, nor is one of less than a day that ends where it began. It is taken out, and what was noted meanwhile goes to the day it is at home: time, goals set “from today”, words and characters, and a milestone that only that day had made. The code is `src/moves.rs`.

**The total of a day** is the time in `entries`, each minute once ([API.md](API.md#rules-for-every-call) has the order of sources). Characters are those of the entries and of `day_chars`. Cards are the different cards answered in Anki that day (`anki_days.cards`); one that comes up three times counts once.

## Goals

| Kind | Reached when | Target |
|---|---|---|
| `daily_minutes` | today's time ≥ target | 1 to 1,440 minutes |
| `weekly_minutes` | time since Monday ≥ target | 1 to 10,080 minutes |
| `weekly_days` | days at goal since Monday ≥ target | 1 to 7 days |
| `daily_cards` | today's cards ≥ target | 1 to 10,000 cards |
| `daily_characters` | today's characters ≥ target | 1 to 1,000,000 characters |

The two that count minutes can also be for one activity.

**`daily_minutes` for all Japanese is the goal.** “Day at goal”, the streak and `weekly_days` use only that one. The others show how far they are and never break anything.

**A new goal starts today.** Every earlier day keeps the goal it had, so a harder goal doesn't spoil a good week. For a goal for the week, the target of today is the one that is shown.

**Without a daily goal**, one minute is enough for a day at goal, and so for a streak. To show “at goal” truthfully, use `goal_days` from [the API](API.md#get-statssummary): it has only the days that had a goal.

## Streak

The number of days in a row at goal.

- Today joins as soon as it reaches the goal. Until then the streak ends with yesterday and isn't broken.
- A day that ends below its goal ends the streak, and so does a day with nothing.
- **A rest day** that you chose, such as one of a long flight, doesn't end it and doesn't add to it. If you reach the goal all the same, it counts like any other. It can be a day that is over, too: nobody plans a cold. A milestone that a streak brings that way stays, also if the rest day is taken back.
- `goal_days` leaves out a rest day that didn't reach its goal, so “12 of 18 days” is of the days you meant to study.
- `longest` is the longest there has been, and `at_goal_last_30` how many of the last 30 days were at goal, today included. One missed day hardly moves that one.

## What is left

`left` = target − what there is, rounded up. `done` is rounded down. So “0 min to go” always means that the goal is reached.

For `weekly_minutes`, `a_day` is a way to get there: `left` ÷ the days that remain, rounded up. Today is one of them, unless it has reached the daily goal already. Rest days aren't. With only one day left there is no `a_day`.

If the time that remains can't be enough, the sentence only says what there is: “12 h 29 min this week.”

## Pace

One sentence about this week, or `null`. The first line that fits:

| `kind` | When | Says |
|---|---|---|
| `best_week` | This week has more than any week before it | Your best week so far. |
| `on_pace` | It has more than the best week had at this point | On pace for your best week: 55 min ahead of it at this point. |
| `ahead` | It has more than last week had at this point | 49 min ahead of this point last week. |
| `level` | It has as much, to the minute | Level with this point last week. |
| `last_week` | It has less | Last week had 11 h 40 min at this point. |

- **This point** is the same weekday, as long after 04:00 as it is now.
- The best week is compared only once a whole week lies behind, from Monday to Sunday. `on_pace` begins on Tuesday, since one good Monday says little.
- `on_pace` compares, it doesn't predict.

**Best day** and **best week** are the ones with the most time. If two have the same, the first one.

## Goals with an end

So much by a day: “finish this novel by 1 March”, “a million characters this year”, “2,000 known words by June”.

| Kind | Counts | From |
|---|---|---|
| `minutes` | time, of all Japanese or of one activity | its first day on |
| `characters`, `cards` | the same numbers as everywhere | its first day on |
| `known_words` | the words on your cards that you know, as in [Words](API.md#get-statswords) | everything so far |
| `title` | the characters, episodes or time of one title, up to its length | everything so far |

- **What it means each day** is what was left when today began ÷ the days that remain, with today and without rest days, rounded up. So it stays the same all day.
- **After days off it is another number, and that is all.** No sentence says why, or what it was before.
- **On its last day** it says what is left. After that, how far it came: “812,000 of 1,000,000 characters by 1 March.” With a later last day it goes on.
- If a day would need more than 24 hours, it only says what there is.
- **Moving the last day** changes what each day needs from that moment, and nothing else.
- **A title is reached when you say it is finished.** The length is what somebody counted, and the last scene doesn't always come at the last character. Once all of it is there, Today and Goals offer to mark it as finished. Finished before its last day, it says how many days early. After its last day it can still be finished, or get a new date.
- **Known words can become fewer** when a card is forgotten. The day you had enough is noted when Michi first sees it, and stays.
- A goal with an end never touches the streak. It isn't a milestone either: you can change it, and a milestone is for good.

### Finishing a title

- **Any title that isn't finished or dropped**, and one you haven't started: then its name and what it is (visual novel, show, …) are enough. It has no time in the log and isn't on the shelf until some comes.
- **When it comes**, the goal finds it by its name, also if the app writes that in other letters or if a site knows it under the other name. It has to be the same kind, the only one with that name, and to have begun since the goal was made. If you started it under quite another name, you choose it in the goal.
- **Its length** is in characters, episodes or hours. Characters come from its page or from the site that counted them. Without a length you are asked for one.
- **A numbered episode** counts on the first day it was on, however much of it that was. Time with a show that has no number (a timer, an entry by hand) counts as an episode for each 24 minutes.
- **Fewer episodes than days** means one now and then: 24 episodes in 76 days are “1 episode every 3 days”. A day asks for one once so many days have gone by since the last, without rest days. One a day would be done in 24 days, which isn't what you chose.
- One goal for each title at a time.

### What they ask for today

Today has the part of each goal with an end below the daily goal: “Summer Pockets: 1,200 of 6,200 characters”, with a tick once it is done. On a rest day there is none.

- **It is the same reading.** An hour with Summer Pockets is an hour of the 3 h a day, and its characters are characters of the day. The part says what to spend the time on, not how much more. Nothing is added to the time, the characters or the daily goal.
- **The streak doesn't know about it.** A day is at goal by its time alone, whether the part is done or not. If the parts of a day need more time than the daily goal, that is yours to weigh: you can move a date, or raise the goal.
- **Nothing is carried over** as a debt. Tomorrow's part comes from what is left tomorrow.

## Where this is heading

“At the pace of the last 30 days, 1,000 hours comes around May or June.” For the next milestone in hours, characters and cards, or the next round number if that one is too far. Goals with an end have the same sentence.

**Michi had no predictions at first**, because a guess from two days is often wrong. That still holds, so there is one only

- with 30 whole days behind the first one, of which 10 had some. Today isn't one of them, since it isn't over.
- as **a span in months**: from 0.7 to 1.6 times the days it would take at exactly this pace. Never a day, and never “you will”. If the months are in two years, each has its own: “around December 2026 or January 2027”.
- for what is at most 180 days away at this pace. For anything further, nothing is shown.

These numbers come from a test on one real log of several years: for every day in it, when did the next so many hours, characters or cards really come? The span held the real day this often:

| Away, at that pace | Time | Cards | Characters |
|---|---|---|---|
| 14 days | 77% | 90% | 64% |
| 30 days | 73% | 88% | 66% |
| 90 days | 63% | 83% | 65% |
| 180 days | 53% | 65% | 52% |
| 365 days | 47% | 54% | 41% |

A narrower span, from 0.8 to 1.25, was right only 33% to 37% of the time at 180 days, for time and cards. So the span looks wide because the truth is, and a year ahead it would be wrong more often than right.

## Milestones

Reached once, and kept for good. Deleting time or missing a day never takes one away.

| Key | Reached |
|---|---|
| `day_at_goal` | First day at goal |
| `week_at_goal` | First week at goal |
| `streak:` 3, 7, 14, 30, 50, 100, 200, 365 | Days in a row |
| `hours:` 10, 50, 100, 250, 500, 1000, 2000 | Hours of Japanese in all |
| `cards:` 1000, 5000, 10000, 25000, 50000, 100000 | Cards reviewed: the cards of all days added up |
| `characters:` 100000, 500000, 1000000, 2000000, 5000000, 10000000 | Characters read in all |
| `best_week:2026-12-14` | More time than in any week before. One for each such week, by its Monday |
| `finished:` and the ID of a title | A title that you marked as finished: “Finished Summer Pockets”. Once for each title |

- **First day and first week at goal** need a goal that was set. The rule of one minute isn't used for them. It is for streaks, so that a milestone never disagrees with the streak on the page.
- **A week is at goal** when it reaches every goal for a week that applies: the minutes, the days, or both. Goals for one activity don't matter here. If a goal is raised in the middle of the week, a week that had already reached the lower one was at goal.
- **A best week** needs a whole week before it. Imported history brings only one, for the best week of all, and not one for each of its first weeks.
- **A finished title** is the only one that comes from you and not from the log, so it can be a slip. If the status is changed again within 24 hours, the milestone goes. After that it stays, also while you read it once more. With another day for “finished”, its date moves.
- **A running timer** doesn't bring a milestone until it is stopped. A forgotten timer can be corrected, a milestone can't.

**When.** Michi looks for new ones whenever `/today`, `/goals` or `/milestones` is called. Only a finished title is noted when you say so. So it doesn't matter whether the time came from a phone, an import or the command line.

**The date** is when it really happened, also in imported history. For time that is exact to the second. For cards and characters only the day is known, so the end of the last entry of that day is noted. If older history is imported later, the date can move to an earlier day, and never to a later one.

**New.** `milestones_new` has those no page has shown yet. A page that has shown some sends their keys to `POST /milestones/seen`. One that is more than 7 days old when Michi finds it isn't new: importing years of Anki shouldn't bring 20 announcements.

## Recaps

Each week that is over has one, from the week the log begins in. [`GET /recaps`](API.md#get-recaps) has them, and Goals shows the last one with the earlier ones in a list. The code is `src/recap.rs`.

- **A week is over** on Monday at 04:00. This week has no recap yet.
- **A quiet week**, with less than an hour, gets a sentence and no numbers next to it: “A quiet week with 25 min of Japanese. It all counts.” With nothing at all: “A quiet week. Your 412 hours so far are all still there.” If all seven were rest days, it is “A week of rest.”
- **One thing that got better**, the first of these that is true:

| `kind` | When | Says |
|---|---|---|
| `best_week` | More time than any week before, of which at least 4 had some | Your best week so far. Once another has beaten it: Your best week up to then. |
| `best_week_since` | More than any of the last 8 weeks or longer | Your best week since May. |
| `remembered` | Of 100 cards that came back, 3 more than in the four weeks before. With 200 of them in the week and 400 before it | You remembered 91 of 100 cards, up from 88 in the four weeks before. |
| `speed` | [Faster than three months before](API.md#get-statsspeed), and by 3% more than that was a week ago | Visual novels: 18% faster than three months before. |
| `kanji` | More kanji known at its end than at the end of the week before | You know 12 more kanji than the week before. |
| `time` | 10 minutes more than the week before | 1 h 20 min more than the week before. |
| `days` | More days with time than the week before | 2 more days with Japanese than the week before. |

If none is true, nothing is said. A recap never says that something was less.

**Kanji learned, in [Wrapped](API.md#get-wrapped),** are another number than kanji known. One counts in the time in which it first became known, also if its card was set back later. Learning it again doesn't count again.

## Achievements

What your whole history has brought so far, each with the day it was reached. The table is `GROUPS` in `src/achievements.rs`: a new line there is a new achievement, on the page, in the API and for bots. A test keeps the list here the same.

| Key | Earned |
|---|---|
| `hours:` `100`, `500`, `1000`, `2000`, `3000`, `4000`, `5000` | Hours of Japanese in all |
| `visual_novels:` `100`, `1000` | Hours of visual novels |
| `reading:` `100`, `500` | Hours of reading |
| `watching:` `100`, `1000` | Hours of watching |
| `anki:` `100`, `1000` | Hours of Anki |
| `listening:` `50`, `200` | Hours of listening |
| `games:` `50`, `200` | Hours of games, if there is an activity with that name |
| `characters:` `1000000`, `5000000` | Characters read |
| `words:` `1000`, `10000` | Different words met in what you read |
| `kanji:` `500`, `1000`, `2136` | Jōyō kanji known, as in [the grid](API.md#get-statskanji) |
| `cards:` `50000`, `100000`, `250000` | Cards reviewed: the cards of all days added up |
| `known:` `1000`, `5000`, `10000` | Cards known on one day |
| `streak:` `30`, `100`, `365` | Days in a row |
| `days:` `500`, `1000`, `2000` | Days with time |
| `year:` `300` | Days with time in one calendar year |
| `first:` `visual_novels`, `reading`, `watching`, `games` | The first title of a kind |
| `finished:` `visual_novels`, `reading`, `watching`, `games` | The first title of a kind that you marked as finished |
| `title:` `100` | Hours in one title |
| `japan:` `fuji` | 3,776 hours, one for each metre of Mount Fuji |
| `japan:` `tower` | 634 days with a visual novel, one for each metre of Tokyo Skytree |
| `japan:` `prefectures` | 47 titles with two hours or more, one for each prefecture |
| `japan:` `kyoto` | 53 days in a row, one for each station of the Tōkaidō from Edo to Kyoto |
| `japan:` `temples` | 88 days of listening, one for each temple of the Shikoku pilgrimage |
| `japan:` `cranes` | 1,000 cards mined, as many as the cranes one folds for a wish |
| `finished:` `seven` | Seven titles that you marked as finished, one for each of the Seven Lucky Gods |
| `on:` `seasons` | Time in spring (March to May), summer, autumn and winter of one calendar year |
| `on:` `cat_day` | Time on 22 February, Cat Day in Japan: 2/22 can be read “nyan nyan nyan” |
| `on:` `star_festival` | Time on 7 July, Tanabata |
| `on:` `noodle_day` | Secret. Time on 11 November, a noodle day in Japan because of its four ones |
| `on:` `leap_day` | Secret. Time on 29 February |
| `moment:` `long_day` | 8 hours in one day |
| `moment:` `early` | A session of a minute or more that began between 4 and 6 in the morning, where you were |
| `moment:` `five_kinds` | Five activities in one day, each for a minute or more |
| `moment:` `back` | Secret. Time again after 30 days without any |
| `moment:` `old_friend` | Secret. A title again after a year without it |
| `moment:` `new_year` | Secret. Time on 1 January |
| `moment:` `lunch` | A minute or more between 12:00 and 13:00, where you were, on five days from Monday to Sunday |
| `moment:` `hooked` | Time with the same title on seven days in a row |
| `finished:` `week` | A title that you marked as finished at most seven days after its first day |
| `finished:` `year` | A title that you marked as finished 365 days or more after its first day |
| `moment:` `one_more_line` | Secret. A minute or more of a visual novel or a book between 00:00 and 04:00, where you were |
| `moment:` `hopping` | Secret. Four titles in one day, each for a minute or more |
| `moment:` `exactly` | Secret. A day that ended with its daily goal, and less than a minute more |
| `moment:` `same_digits` | Secret. Exactly 111, 222 or 333 cards in one day |
| `moment:` `anniversary` | Secret. Time on the day of the year on which your log begins, in a later year |

- **The numbers are those of Charts, Goals and the shelf**, so nothing here can disagree with them. “Netflix” is time and no title, as on the shelf.
- **Once earned, it stays:** also if an entry is corrected or deleted, a card is set back to new, or a streak ends. Nothing says so. The day can only move to an earlier one, when older history is imported.
- **A title marked as finished by a slip:** if that is changed within 24 hours, the achievements it brought go with the milestone. Another title that was finished before then has it.
- **The wrong time zone, changed back,** takes those with it that only it had made, as with milestones.
- **A source with nothing in it** has no achievements at all, in place of a row of zeros: no words, no Anki, no games.
- **A day of the calendar** is a day of Michi, so it ends at 04:00 too, by the clock where you were.
- **An exact number** (a day on its goal, 111 cards) is looked at once the day has been over for a whole day. Until then a phone can still send more of it.
- **A secret one** isn't named before it is earned. `secrets` says how many there are.
- **A running timer** earns nothing until it is stopped, as with milestones.
- **The next ones** are the three with the most of their way behind them, of what only ever grows: hours, characters, words, cards, titles and days. Never a streak or a year.

**New.** `achievements_new` of `/today` has those no page has shown yet. When Michi looks for the first time, all it finds is there with its day, and none of it is new. The same goes for achievements that come with an update. After that, one is new if it was reached since then and at most 7 days ago. One that is a milestone too (30 days in a row, a finished title) is only announced as that. Michi looks when `/today` or `/achievements` is called.

**Hidden** (Settings, or `achievements` in [`PATCH /settings`](API.md#patch-settings)): no page, note, bot or call has any. What was earned stays. What was reached in the meantime is there afterwards, and isn't new.

They are no points, and none is worth more than another.

## Words

The server writes the sentences (`text`), so that a widget and a page say the same. They say what is there and what is left. They never say missed, failed, lost, only or behind. After a streak has ended: “Your longest is 23 days. Today can start the next one.”

## No points

There is no XP and there are no levels. Hours, cards and characters are real numbers that only go up. A made-up score next to them would compete with the goal.
