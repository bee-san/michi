# The pages

Today, Shelf, Goals, History, Charts and Settings. **Today shows everything at a glance:** the title you are on with its cover, the day, this week next to the last one, the cards, and every day of the last twelve months. On a day without a title, the same page works without a hole in it.

From [GameSentenceMiner](https://github.com/bpwhelan/GameSentenceMiner) (GSM) comes the idea that the title you are on comes first, with its cover, facts and numbers. Michi has none of its code.

All pages are in one style: panels on a grey ground, and blue for your time. **The page of a title wears the colours of its cover**, with the same panels.

## What they look like

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="pictures/today-dark.png">
  <img src="pictures/today-light.png" alt="The page Today: a game with its cover and numbers, 2 h 15 min with the goal of 2 h reached, the time by activity, and this week day by day.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="pictures/shelf-dark.png">
  <img src="pictures/shelf-light.png" alt="The page Shelf: twelve covers with the time spent on each, and which are finished.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="pictures/charts-dark.png">
  <img src="pictures/charts-light.png" alt="The page Charts for December: the time of each day by title.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="pictures/kanji-dark.png">
  <img src="pictures/kanji-light.png" alt="Every kanji by JLPT level, coloured by how well it is known.">
</picture>

## How they work

- One HTML file for every page (`src/web/index.html`), and scripts that call [the API](API.md) like any device. What a page shows, a device can ask for too.
- Plain HTML, CSS and JavaScript, built into the program as they are. No framework, no build step, nothing from other servers.
- The page may run only its own files (`Content-Security-Policy` in `src/web.rs`). Text from other apps is always set as text, never as HTML.
- The address has the day, the range and the zoom, so a view can be reloaded or bookmarked: `/history?day=2026-12-09`, `/shelf?sort=time`, `/charts?range=year`.
- What a page asks for stands in `asks.js`, not in the page. That script is the first to run, so the calls are on their way while the rest loads, all at the same time. It also makes them when a mouse rests on a link or a finger touches the menu. An answer is used once, within five seconds, and any change throws away what was asked for before it.
- **A press answers at once.** `button()` and `iconButton()` take a function: if it gives back a promise, the button stays pressed until that is done (`aria-busy`), and a second press does nothing. A button of another kind gets the same with `pressing()`. An arrow has `data-turns`: each press counts, also while the last one is on its way, so it counts from the address and not from what is drawn.
- **A change brings the page's numbers with it.** Save with `change()` and not `call()`, and `reload()` after it asks for nothing (`Michi-Then` in [the API](API.md#a-change-and-what-follows-in-one-call)).
- **`go()` is for another part of the same page.** It keeps the answers that are the same, for a minute and as long as the window has the focus. Give the button `data-to`, the address it leads to, and it is asked for when a mouse rests on it.
- **A dialog opens before the server has answered.** What it needs from there comes into the open dialog.
- **What shows before it is saved goes back if that fails,** with a sentence that says so. Nothing shows a number before the server has said it, and deleting and revoking wait for the answer.
- Read all sizes before you change anything: a size that is read after a change makes the browser lay out the whole page there and then.
- Japanese that isn't bold goes in with `plain()`, as the font has only a bold weight for it.
- Today reads its numbers again every minute, and every page when it is opened again after a minute away. Not while a dialog is open. A part that is still the same stays on the page, and with it the focus, a selection, and where a screen reader is reading. So give everything that can have the focus an `id`.

| File | What |
|---|---|
| `app.js` | The frame: page links, timer, drawing a page, errors |
| `kit.js` | Elements, API calls, and how numbers, lengths and days are written |
| `asks.js` | Which calls each page needs, and making them ahead of the page |
| `days.js` | Counting with days |
| `letters.js`, `signs.js` | Telling the browser which files of the font a text needs. `signs.js` is made by `scripts/fonts.py` |
| `parts.js` | What several pages show: entries, bars, new milestones and achievements, notes |
| `achievements.js`, `badges.js` | The page of achievements, and drawing their badges |
| `dialogs.js` | Every form, and its checks |
| `chart.js` | One chart: its numbers, reading, zooming, table |
| `speed.js` | Reading speed, at the end of Charts |
| `anki.js` | Charts for Anki |
| `plans.js` | Goals with an end and their parts of today, where this is heading, and rest days, with their forms |
| `recaps.js` | The last week in a few words, and the earlier ones, on Goals |
| `wrapped.js` | Wrapped: the cards over the whole window, saving one, and choosing a time |
| `wrapped-art.js` | The pictures on those cards, for the page and for a file |
| `words.js` | Charts for words |
| `lines.js` | The lines of a word, and the search over lines |
| `kanji.js` | Every kanji, on Charts |
| `shelf.js` | The shelf: all titles by their covers |
| `titles.js` | The page of one title |
| `road.js` | The road of a title: its sittings, to scale |
| `covers.js` | The cover and facts of a title, and choosing them |
| `today.js`, `goals.js`, `history.js`, `charts.js`, `settings.js` | The pages |
| `now.js` | The title you are on, on Today |
| `wall.js` | What stands next to the page of a title: the cover, or its name as a poster |
| `year.js` | The last months on Today, a square for each day |
| `habits.js` | Each day of a year, the hours of the week and the bests, on Charts |
| `squares.js` | The squares of both: drawing them, and reading them one at a time |
| `timezone.js` | The time zone in Settings: its field, the list with a search, and the question before a move |
| `zones.js` | Every time zone with its country. Made by `scripts/zones.py` |
| `theme.js` | Light or dark, and the colours of the last visit, before anything is drawn |
| `app.css` | The look. All colours are at the top |
| `fonts/` | The font, cut into small files, with the style sheet for its Japanese. Made by `scripts/fonts.py` |
| `icon.svg`, `icons/` | The icon, and its pictures for a tab and a home screen. Made by `scripts/icons.mjs` |

A new file goes into the list in `src/web.rs`; a test fails if it is missing.

## The style

Four rules.

1. **One large number for each page**, the one that answers its question. Everything else is text size, or a bit above.
2. **What belongs together stands on one panel**, flat: no shadows, no gradients, no strips, and no panel inside another. Panels are 16 px apart, 12 on a phone.
3. **A colour has one meaning.** Below is the list. If something needs another colour, it probably needs a word.
4. **Nothing is there only to decorate**, and nothing needs a caption to be understood. [What a page may say](#the-words-on-a-page) is a rule of its own.

**A rule for every page is also one for Today, the shelf and the page of a title.** Today has its date below the heading, and the page of a title its cover next to it, so both have margins of their own there. After a change to a rule that pages share, look at those three as well, and not only at the page it was for.

### Colours

`src/colours.rs` makes nine colours from a cover, for the light and the dark look, when the cover comes. They are stored with it, and [the API](API.md#colours) sends them. The hues are the cover's; how light each one is, is Michi's, and moves until the contrast is right. A test tries every hue.

| Variable | Meaning | At least |
|---|---|---|
| `--ground` | The page | |
| `--track` | What isn't filled yet, lines, and what the pointer is on | |
| `--ink` | Text, **and the main button** | 10:1 on the ground |
| `--quiet` | Quiet text | 7:1 on the ground, 5:1 on the track |
| `--fill` | Time that was spent, and how far something is | 3:1 on ground and track |
| `--spark`, `--on-spark` | **Today, and nothing else:** its bar in a chart, its number in the calendar, and its part of the road of a title | 6:1 between the two |
| `--wall`, `--on-wall` | The side with the cover, where the cover isn't | 7:1 between the two |

- **The ground** has the hue that covers most of the picture. Skin counts for less, or half of all pages would look like old paper. A cover in black, white or grey makes a grey page, and so does one with every colour at once.
- **The spark** is the most striking hue that is clearly another. Without one it is gold (山吹), or blue on a yellow page.
- **A title without a cover** has the hue of its activity.
- **Every other page has Michi's own colours** (`own()` in `src/colours.rs`), Today as well, whatever its cover: a grey ground, and blue for your time. `app.css` begins with those, and a test keeps the two the same. So these pages need none from the API, and never open in those of a cover. For devices, [`GET /activities`](API.md#get-activities) has them.
- **The main button is ink on every cover**, so it never looks like a warning or switched off. A goal that is reached has a tick and says so. Errors are red (`--bad`), whatever the cover.
- `--surface` is the ground of panels, fields and dialogs: white, or a lighter grey in the dark. Next to a cover it is mixed from the ground of the page. Inside a panel, `--ground` is `--surface`.
- **An activity has its colour of the charts** (`.c0` to `.c7`): in the bar of a day, below it, and on its sign.
- **Next to a cover, activities** have tones of the page (`.t0` to `.t7`, always the same for an activity), with their sign and name next to it. 
- **In a stack**, the parts have the eight colours `.c0` to `.c7`, whether they are activities or titles. A test in `colours.rs` holds them to 3:1 on the ground and apart from each other, also for eyes without red, green or blue cones. **Each has a pattern as well** (`#weave-1` to `#weave-7` in `index.html`, and 0 is plain). Never draw one of them without its `swatch` and its name nearby. The last one, grey with crosses, is “everything else”.
- **Today in a chart has a line of ink around it:** the bar itself, or a foot below a stack. Next to a cover it is also in the spark of that cover, often gold. A week or a month never has it.

`cargo run --example colours -- cover.jpg` prints what a picture makes. Try a pale, a dark, a grey and a loud one after any change there, and set `covers.colours` to `NULL` in a migration, so that all of them are made again.

### Type

**LINE Seed JP**, from LY Corporation, under the [SIL Open Font License](../src/web/fonts/OFL.txt): regular (400) for text and extra bold (800) for the day, titles, numbers and buttons. There is nothing between the two. It was drawn for Latin and Japanese together, so 葬送のフリーレン and “2 h 10 min” are one voice. It has no ō, of all letters. A browser would put one together with the line next to the o, so U+0304 is left out of its `unicode-range`, and the ō of jōyō comes from the device's font.

- **Any kanji:** the bold weight is cut into small files by how often a sign is used: one for each kana, 8 of the common kanji to a file, and more of the rare ones. A browser fetches only those that a title needs. A sign in none of them comes from the device. Japanese in regular weight always does.
- `scripts/fonts.py` makes all of it from the two files of Google Fonts. The program has the Japanese ones as a single file, `japanese.bin`, with their lengths next to it.
- **Nothing waits and nothing jumps.** Text shows at once in Arial or Roboto, made as wide and as high as Seed (`size-adjust` in `app.css`). A kanji is as wide as any other anyway.
- A font is asked for once and then kept for a year. **Another cut of it needs new file names:** `CUT` in the script says where they stand.

Body text is 16 px, quiet text 15, and nothing is under 13. Numbers under each other have `tabular-nums`.

### Parts

| What | How |
|---|---|
| The one large number | `hugeTime(seconds, said)` or `huge(figures, said)` in `parts.js`, once on a page. `said` is for those who hear it |
| Another number that matters | `midTime(seconds, words)` or `mid(figures, words)` in `parts.js` |
| Smaller numbers with names | `facts([name, value, more], …)` in `parts.js` |
| A bar | `bar(share, label)` in `parts.js` |
| A tick with words | `done(text)` in `parts.js` |
| Two arrows | `pager(what, before, after)` in `parts.js`. **The word between them says what they turn:** “Title 1 of 2”, “12 months”, “Day” |
| The sign of an activity on its tone | `sign(activity)` in `parts.js`, next to the name |
| A cover next to a name | `thumb({ cover, activity_id })` in `parts.js`: 44 × 62 px with the sign in the corner, or 44 × 44 with only the sign |
| Covers side by side, with a time | `covers(titles, more)` in `parts.js`. Each leads to the page of its title |
| The time of a day, by activity | `dayBar({ activities, seconds, goal })` in `parts.js` |
| A colour of a chart with its pattern | `swatch(slot)` in `parts.js` |
| A chart | `chart({ … })` in `chart.js`. Its number goes into `figures` and `words`, a choice into `control`, and what the colours mean into `below` |
| Squares in seven lines | `squares({ … })` in `squares.js`, and `shades(…)` for what they mean. In a chart it goes into `picture` |
| Two or three parts next to each other | `.beside` and `.three`, below each other on a phone |
| “12 of 18 days” at goal | `goalDays({ set, reached })` in `parts.js`, from `goal_days` of the API |
| A finished title | `trophy(milestone)` in `parts.js` |
| A cover in a page | `cover(title, "large", { alt })` in `covers.js` |
| More, behind one press | `details` with a `summary` that names what is in it. On Today the description of the title is open on a PC and folded on a phone |
| Something to look at, without anything to fill in | `look({ title, content })` in `dialogs.js`. Escape, the button and a press next to it close it |
| Buttons | `.btn.primary`, one for a page; `.btn` with a line around it; `.btn.plain` underlined; `.icbtn` for a sign alone |
| A panel | `.panel`. A chart brings its own |

A picture always has a width, a height and an `alt`. All but the cover next to the page of a title load lazily. The `alt` is empty if the name stands next to it.

### Movement

All of it is at the end of `app.css`, and none of it runs with reduced motion.

- **A cover goes along** from the shelf, or from Today, to the page of its title, and back to its place (`carry` in `app.js`). 0.32 seconds, and only with a pointer or a finger: with the keys the page is there at once. A browser without view transitions changes the page as before.
- **Another title on Today** comes from the side of its arrow, and a dialog or a note comes up where it stays. 0.2 seconds.
- **The goal is reached:** the day fills up and the tick is set. Once a day in each browser.
- **A card of Wrapped comes up:** its picture builds itself from left to right.
- Buttons answer to being pressed.

Nothing repeats, and nothing has to end before you can go on. Back and a reload lead to where you were on a page.

### The icon

道, the path, in the bold weight of the font: white on Michi's blue. `icon.svg` has the shape, and `node scripts/icons.mjs` draws the pictures from it after a change. At 16 px the strokes would run into each other, so that one is drawn pixel by pixel in the script. Android gets one with room for the outline it cuts, and one in a single colour.

### Weight

- **A page names all its scripts,** so that they come at once and not one after the other (`made_page` in `web.rs`). The other pages' follow when it is there. What only a view needs, such as Anki on Charts, is asked for with `later()`.
- **The addresses of scripts and styles have the version in them,** and a browser keeps them until an update.

## Today

| Panel | What | When it isn't there |
|---|---|---|
| **The title you are on** (`now.js`) | The cover, whole and 210 px wide at most, next to the names, kind, genres, how far you are, and the numbers in all with those of the last session. Then the description, links and sources. The arrows go through the titles of today | Without a title. One without a cover has no hole in its place |
| **The day** | The time in large, the goal, the streak in words, a bar with each activity to scale, what goals with an end ask for today, and the entries | |
| **This week** | Its time, and a line for each day with the same day of last week below it | |
| **Cards** | Cards and characters of the week, what of it was today, and their goals | Characters, if there were none in two weeks |
| **The last 12 months** | A square for each day, six months on a phone | |

New milestones stand above all of it, and new achievements below those, until you close them. One that is both is only said once, as a milestone.

**What leads.** Once the day has some time, that is the large number. Before that the week is, on the wide side, and the day says “Nothing Yet Today” with a way to a goal. **That is said once.** The week then has a dash for today, the cards leave out their zero, and the months open on the last day that had some time. At 1440 × 900 all of a day like that is in one window.

**The week.** All seven days are on one scale, whose lines go through every row and say their time above. The heads of the two columns are the key. The scale fits a day of 24 hours.

**The months.** The steps come from the whole log, as on Charts (`steps` of `/today`), so a shade means the same on both, and all four are used whether your days are short or long. A day without time is hollow, so it can't be taken for a short one. Each shade has at least 1.55:1 to the next, and the steps are even (a check measures both). A dot is a day at goal. “At goal” is only said of a day that had one: `atGoal(row)` in `parts.js`, since for the server a minute is enough on a day without a goal. It is one stop for Tab: the arrow keys choose a day, Enter opens it. The arrows below go day by day, and those above by 12 months (`?until=` in the address).

On a phone the order is the title, the day, the week, cards, and the months. Without time today, the week comes before the day.

## Goals

1. **The goal for each day, in large**, with how far today is. Without one, how to begin. Next to it this week, last week by the same time, and all of last week.
2. **The other goals**, each with its number, a bar, a sentence and Edit.
3. **Goals with an end**, each with how far it is and what that means for each day. A title has its cover, and what it is stands below the name, since a novel and its show often share one. The form finds a title by any of its names, and takes a name that isn't there yet. The page of a title has Set Finish Date. One that is over stays for two weeks and then moves to Earlier Goals.
4. **The last week in a few words**: its time, one thing that got better, the best day, cards, milestones and covers. The earlier weeks are folded away below it, each behind one press. Next to it are the ways into **[Wrapped](#wrapped)**. Neither is on Today, so that page stays clean.
5. **The last 30 days**, each next to the goal it had then.
6. **Where this is heading**, in months and in words, never as a line in a chart. Without 30 days of data the panel isn't there, and **rest days** have the row to themselves.
7. **The last four achievements**, and the way to [all of them](#achievements).
8. **The milestones as roads:** a stretch for each step, and the last one is as full as you have come. Finished titles stand there with their covers.

**“At goal” is only said of days that had a goal.** For a streak a minute is enough on a day without one, so `days_at_goal` and `at_goal_last_30` count those too. Use `goal_days` and `goal_days_last_30` from the API, or `atGoal(row)`. If no day had a goal, say “days with Japanese”.

## Wrapped

A month, a year, everything or any days as at most nine cards, each with one fact over the whole window. The idea is from GSM Wrapped: one colour and one very large number for each card, your titles with their covers, and a picture to share. It is opened from Goals, or with `/goals?wrapped=2026`, `2026-12`, `all` or `2026-12-01_2026-12-16`. It isn't a page of its own, so it is a dialog, and Escape or a phone's back closes it.

- **What is in it, the server decides**, also every word ([API.md](API.md#get-wrapped)). A fact that would come from too little has no card.
- **Each card has a paper of its own hue** (`HUES` in `wrapped.js`): bright in the light look, deep in the dark one. That of a title wears its cover. There are four tones: `--paper`, `--ink`, `--soft` for a picture and `--faint` for what is empty. The one thing the card is about is in ink. A day and its month stay on one line, two times that are compared have their own names, and a title without a cover has the drawn one of the shelf. This is the one place where a colour has no meaning, and the rule for all others stays.
- **The picture is made of the fact itself:** a bar for each month, a square for each day, the kanji you learned, a book for each novel's worth of characters, a dot for each day in a row, a stack of cards. None needs a key.
- **Turning:** the arrow keys, Page Up and Page Down, Home and End, a swipe, or the two arrows. The cards that aren't there can't be reached with Tab. With reduced motion a card is there at once, and otherwise its picture builds itself once.
- **Save Picture** draws the card on a canvas of 1080 × 1350. `art()` in `wrapped-art.js` gives the same shapes to both, so a new picture is made once. **Titles and covers are hidden until you switch them on**, each time anew. The server sends a second version of the words for that (`hidden`), and a closed book stands in for a cover. Nothing is uploaded.
- **To add a card:** its words in `src/api/wrapped.rs`, its picture in `art()` and in words in `told()`, and a hue. `ui-check.mjs` then looks at it at every size.

## Achievements

`/achievements`, from Goals or from the note on Today. It isn't in the menu: a phone's bar has room for five pages, and Goals is marked there while it is open. The large number is how many you have. From the top:

1. **The Latest,** four of them.
2. **Coming Up:** the three with the most of their way behind them. Never a streak, so nothing here can be lost.
3. **All of them by kind.** Those you have, and the next step of each kind with a bar and its number. The steps after it are folded away under “4 More to Earn”. One with a name of its own is no step of anything, so it is always there: a place to go, or a day to look forward to.

- **A badge is a stamp,** as in the stamp book of a railway line: printed in full once it is earned, and before that an empty place with a dashed edge. So it needs no colour to be told apart, and an earned one has a tick and its day next to it. The colour is that of your time.
- **The edge says the kind:** round for time in all, for days and for the calendar, square for activities and cards, eight corners for reading and titles, six for Japan by Numbers, a flower for moments. The drawings are Michi's own, on the grid of its icons (`DRAWINGS` in `badges.js`).
- **The label is only on a badge of 96 px or more,** where it can be read. On the note on Today the drawing has the whole field.
- **A higher step of one kind has a richer edge** (`step`): one line, then two, then a row of beads, then beads and a line.
- **A title that earned one** stands below it with its cover, and leads to its page.
- **Nothing is ever said about one that would no longer be earned,** and there are no points.
- Settings has a switch that hides all of it.

## History

A month and the day you chose, next to each other. **A day fills up from below to its goal**, with the cover of what it had most of, or with blue. Days without a goal are measured by the longest of them in that month. A tick is a day at goal, today has its number on blue, and an outline is a day to come. The month can be turned without leaving the day (`?month=` in the address). Its days are one stop for Tab.

A day without entries says so once, and the week and the month stand in the room below it. On other days they are below the month: both in numbers, and the covers of what the month went into. In a list, the name of an app is never broken: `ui-check.mjs` looks at “GameSentenceMiner” at every width.

## Settings

What it is on the left, how it is set on the right (`part(id, name, about, …)` in `settings.js`). A source that needs you stands before the others.

**The time zone** is a field that opens a list with a search (`timezone.js`). First come the one in use, that of the device, and Tokyo, then all of them by the name of the place, each with its country and its clock. The search takes a city or a country, without accents too, and knows about 200 cities that give their name to no zone: “Osaka” finds Tokyo and says why. A choice says in one line whether today gets shorter or longer, and only the button makes the change. Enter chooses first and changes second. On a phone the list has the focus, not the search, or the keyboard would lie over it. `zones.js` is made by `scripts/zones.py`; `tests/zones.rs` fails if it and the server know different zones.

## Charts

One large number for the time, and below it a sentence for the average, the goal and the period before. **The time is shown by title or by activity** (`?of=`). By title, the five with the most time have a colour each, and the list below is the key to it: pattern, cover, name, bar and time. More than five can't be told apart in a bar. If those five have less than half of the time, activities are shown first, or most of the picture would be “everything else”.

**Bars and lines are measured from 0.** From 658 to 661, a line would else lie on the floor and jump, as if there was nothing before. Only dots with a trend, which are speeds and shares, begin higher. Two charts next to each other begin at the same height.

**A fall that you caused is marked.** On a day when many cards were set back to new, the known cards and kanji have a dotted line from top to bottom, and “Cards reset” in the legend and the readout. It says what happened, once, and nothing else.

Days up to 93 days, weeks up to 800 days, then months, so there are never too many bars. A range of one day shows its hours.

| To | Pointer or finger | Keys |
|---|---|---|
| Read a bar | Point at it, or tap it | Left and Right, Page Up and Page Down, Home and End |
| Zoom in | Drag across the days | Shift with Left or Right, then Enter |
| Zoom out | Zoom Out | Escape |
| See the numbers | Show Table | The same |

### Each day of a year

With Year and All, below the time: every day of one year as a square, by time, characters or cards (`?count=`). It is the picture of Today, drawn by the same script. With Year, the arrows of the page turn it. With All it has two of its own (`?year=`).

- **The shades fit the log.** Each begins at twice the one before, and the server chooses them so that all four are used about as often. They come from the whole log and not from the year, so the same shade is the same amount in each year. The key always names them. Today has fixed ones.
- **A dot is a day at the goal of what is shown:** the daily goal for time, characters or cards. A day without time is hollow, and one to come is a point.
- **A press opens the day in History.** A finger can't point first, so its first tap reads the day and the second one opens it. Enter and Open Day do the same.
- **On a phone** the year is in two halves, one below the other. A half that is all to come, or from before the log began, isn't there.

### The hours of the week, and the bests

Before reading speed. **Time by Weekday and Hour** has a square for each hour, in the shade of what an average day of that name had. It is the hour on the clock where you were. A line of squares is a day from its start at 04:00, so the hours after midnight stand at its end, and are called “Night to Saturday”. It is there from 14 days with time on, for a month as well.

**The bests** are with Year and All: the longest session, the most time, characters and cards in a day, and the best week and month. Each has its date and leads there. One that had too little to be chosen from isn't there ([API.md](API.md#get-statshabits) has the limits).

### Reading speed

At the end of Charts, for the same period: a dot for each day, week or month with the trend as a line, then the hours of the day and the titles. With more than one kind of reading, a list next to the heading chooses one (`?kind=`). Each part is there only if enough was read for it ([API.md](API.md#get-statsspeed) has the limits), and none of them for a single day, where the speed stands under Characters. In History, the day and its entries have theirs. Today has the speed in the numbers of a title and its session, as GSM does, and never a word on whether it went up or down.

### Anki

`/charts?show=anki`, for the same periods and with the same zoom. The large number is the known cards. From the top:

1. **Cards Remembered:** a dot for each day, week or month, and the trend as a line. It never says whether that is good.
2. **Where the Cards Stand:** learning, young and mature on top of each other. New cards are one press away (`?cards=all`), because thousands of them would leave the others flat. Suspended ones are only in the list below.
3. **Review Time**, and next to it **The Next 30 Days**. The second is there only if the period isn't over.
4. **Cards Mined per 10,000 Characters**, and next to it **Mined Cards by Month** with what has become of them. The months are the last twelve, or all of them with All.
5. **Titles on the Cards** and **Decks**, six of each before the rest is folded away.

A single day has its numbers in place of the charts over time. Numbers that would come from too little aren't there ([API.md](API.md#get-statsanki) has the limits), and a part without anything to show isn't either.

### Words

`/charts?show=words`, for the same periods and with the same zoom. The large number is the new words of the period. From the top:

1. **New Words** for each day, week or month, and next to it **New Words per 10,000 Characters**.
2. **Titles with the Most New Words**, six before the rest is folded away. The sentence says that each word is with the title it was met in first.
3. **Words You Know From Anki:** of 100 words you meet, those on a card you know, on another card, and on none. The three add up to 100. The last one says that you may know them anyway.
4. **Words Worth a Card**, in the large weight: here the words are the picture. Twelve before the rest is folded away. It says that some can be names. If the text of lines is kept, a word opens the lines it was in.
5. **Find a Line,** if there are kept lines: a search, with the word itself first if it is one of yours, and then the lines.
6. **Read the Past:** the button for a file, and whether lines are kept.

3 and 4 are about everything read so far and say so. They need 100 different words and Anki ([API.md](API.md#get-statswords) has the limits). Without any words there is only a sentence and the button.

**The lines of a word** are in a dialog, the newest first, 20 at a time. Each has the word marked (on a ground of its own and in bold, so not by colour alone), its title, which leads to the shelf, and when it was read. Show More adds the next ones, and the focus goes to the first of them. What is looked for is never in the address of the page: it can be a line, and addresses are written down in many places. Lines have the class `theirs`, and are put on the page as text, so nothing in them can become a part of it.

In Settings, **Lines You Read** has the switch. Who can read the lines stands right below it and not in a document, because that is what decides it. Deleting the text asks first, since it can't be undone, and next to the button it says that backups still have it.

### Kanji

`/charts?show=kanji`, with the same zoom. It opens on All, since kanji are learned over years, and a period that was chosen stays. The large number is the jōyō kanji you know, at the end of the period. From the top:

1. **Jōyō Kanji You Know**, as a line.
2. **Every Kanji**, by school grade, JLPT or how common it is (`by` in the address). Each is as strong as you know it, in the shades of the year (`--s1` to `--s4`): dark is known well, a line around it is not studied yet, and bare is not in Anki. The key has a number for each. No shade needs a colour to be told from the next.
3. **Read, but Not in Anki Yet**, with how often and in how many titles. Until there are some, it says which file to choose and where.

- **A group is one control**, like the squares of a year: one stop for the Tab key, the arrows move inside it, and Enter opens a kanji. Each says its name and its level to a screen reader (`listbox` and `aria-activedescendant`). With a mouse a kanji is 36 px wide, on a phone 44 px, so that a finger opens it at once.
- **On a phone, only the first group with something left to learn is open.** The bar in each heading shows the rest. What you open or fold stays so.
- **The kanji come from the device's own font**, in regular weight. In Seed, all of them would be 2 MB.
- **A press on a kanji** shows it large, how well and since when you know it, your words with it (the best known first, twelve before the rest is folded away), and where you have read it.
- **The credit for the list** is at the end of the panel and has to stay.

In Settings, **Words on Cards** has a choice of field for each note type, with three of its words below, so that a wrong one shows at once.

## The shelf

`/shelf` has every novel, game, book and show, its cover first. Below the cover: type, how far or finished, time, characters, and when it was started and last read.

- **The covers of a row stand on one line**, whatever their shape. The board below one is as full as the title is read, and only a thin line if nobody knows its length.
- **Without a cover**, the name stands in its place, and upright in Japanese. The sign says what it is.
- **Other Time** comes last, one line each: “Netflix”, “Manga” and what is studied with are time, but no title, so they have no place among the covers.
- **In Progress, Finished, Put Aside.** A title you have said nothing about counts as in progress. Paused and dropped ones are put aside.
- **The search** finds Japanese, rōmaji, English and joined names, and takes ａｂｃ for abc, o for ō and さまー for サマー. What is typed stays out of the address.
- On a phone, search, type and order are behind one press, so that the covers come first.
- A browser lays out only the covers near the screen (`content-visibility`), and takes the small or the medium picture, whichever is sharp enough.

**Where it is:** a page of its own, next to Today. A phone's bar has room for five, so Settings is at the top there. Links from before (`/history?title=`, `/history?view=titles`) lead to it.

## The page of a title

`/shelf?title=` and its ID. It wears its own cover, which stands next to it, whole, and stays in view while the page scrolls. A title without one has its name there as a poster, upright if it is Japanese. Up to 960 px wide, the cover stands next to the large number, and everything else is below both. From the top:

1. **Its names, and one large number:** how far you are, or the time it had if nobody knows its length.
2. **Where you stand:** characters read, what is left at your own speed, and the status. No date for the end.
3. **The road** (`road.js`): a stretch for each sitting, to scale. Every line runs from left to right and is the same round amount, with a stone at its start. So it says something without a length, too: then a line is some hours or characters, and the road ends where you are. Today has the spark, and what lies ahead is pale. It is one stop for Tab: the arrow keys, Home and End go through the sittings, two buttons do the same, and Show Table has all of them. Shows and podcasts are measured in time.
4. **About**, with the credit, Choose Cover and Fix Facts.
5. **All numbers, the charts** for time and reading speed, **the sessions**, and **the names** joined in it.

Parts without anything to show aren't there. Finishing a title shows its milestone right there. It is then no longer new for Today.

| Dialog | |
|---|---|
| Set Status | In progress, finished, paused, dropped or none, and the day. After “in progress” it suggests “finished”, on the last day with the title |
| Set Length | Characters in the whole of it. If a source has counted them, the dialog says so, and what you set is used instead until you remove it. If the facts aren't from Jiten, a link searches jiten.moe for the title |
| Fix Facts | Names, type, author, year and description. What you type is shown in place of what the source says, and an empty field is hidden. One button brings all of the source’s back |
| Choose Cover | What Michi found, a search at Jiten, VNDB, TVmaze or Open Library, a picture of your own, no cover, or none of these. Choosing closes it at once and offers Undo. A cover that a site marks is described in words until it is chosen |
| Join | Another title that is the same one. Undo and Split Off separate them again |

Without a cover, the page draws one from the title, in the colour and with the icon of its activity (`cover` in `covers.js`). It stands in for a picture that doesn't load, too. Text that comes from a source has the class `theirs`: it isn't written by Michi's rules, and `ui-check.mjs` leaves its wording out. The credit below it has to stay.

## The words on a page

**A page never says how Michi works**. Not how a number is worked out, stored, read or counted, not how often a server is asked, and not why a part is built as it is. That goes into these documents.

A sentence may stand on a page if you need it for one of these:

- **To understand a number:** “A word is new the first time you read it.” One short sentence, and only if the name doesn't say it already.
- **To do something:** what to press, which file to choose, how long to wait.
- **To know what went wrong,** and what to do next.
- **To know where your data goes** and who can see it.
- **To give credit** that a licence asks for.

If it is none of these, delete it. Don't reword it. The same goes for a `note` and for text the server writes for a page.

**No dots at the end of a label**. A button, a menu item or a link says Add Time and not Add Time…, also if a dialog comes first. KDE's guidelines say otherwise; Michi doesn't follow them there. “…” is only for text that really is cut short, and for something that is going on: Loading…, Searching…. Deleting and revoking still ask first.

## Look at them, and check them

`examples/demo.rs` serves a made-up log of a year and a half, always at 20:00 on Friday 18 December 2026:

```console
$ cargo run --example demo
The demo is on http://127.0.0.1:27899
```

`--empty` starts with nothing in it, `--cards` with a log that has only Anki, `--years 8` begins it eight years earlier, and `--db copy.db` with a copy of a real database. Nothing is kept.

The check needs Node 22 or later and a Chromium (`CHROME` has its path, if it isn't found).

```console
$ cargo build --example demo
$ node scripts/ui-check.mjs --shots shots
```

It opens every page at 1440 × 900, 768 × 1024, 390 × 844 and 360 × 780, light and dark, and Today also at 1440 × 700, 2560 × 1440 and 1024 × 768. The other pages are opened at the last two as well, in the light look. The pages with numbers are also opened empty, with one evening, and with nine years. It compares the numbers and colours with the API, puts ten kinds of covers on Today and on the page of their title, from all black to all colours at once, looks at Today with nothing in it yet and with 24 hours, and then uses the pages: adding, changing, deleting and restoring time, the timer, goals, days, charts, settings, wrong values, a new database, and no server at all.

`--live https://michi.example.com` looks at the pages of a site that is running in the same way and stops there. The browser then lets only reading requests out, so nothing can be changed.

## Time them

```console
$ node scripts/bench.mjs
```

It builds the demo and times every page, button, call and tool: on a computer next to the server, 60 ms away with 10 Mbit/s, and as a phone with a processor four times slower. That takes hours, so choose with `--only charts`, `--at pc` or `--part api,tools`. `--log copy.db` works on a copy of a real database. The result is in `target/bench.json`.

With `--check` it times nothing. It presses everything that saves twice, and once while the server is away, with the mouse, a finger and the keys: a change is made once, one that failed says so and leaves the page as it was, and the next try works.

A new page, button, call or tool needs a line in `scripts/bench-list.mjs`: how it is timed, or why it isn't. Without one the script ends with an error, and `--list` shows it right away.

To see what a change does, time the old and the new build in turn. Two runs from different hours can't be compared:

```console
$ node scripts/bench.mjs --program new/demo --against old/demo --only goals
```

## KDE HIG checklist

“Script” means that `ui-check.mjs` fails if it isn't so. “Read” means that somebody looked at the pictures and the text.

- [x] **Case:** title case for headings and buttons, sentence case for sentences and labels. Read
- [x] **Buttons start with a verb** (Add Time, Start Timer, Show Table), and have no “…” at the end, also if they ask for more first. This Month and the arrows name a direction. Read
- [x] **Real punctuation:** … ’ “ ” –. Script
- [x] **Errors say what to do next**, and nothing that was typed is lost. Script, for a wrong number, a refusal and no connection
- [x] **Empty states say what to do first.** Script and read
- [x] **No blaming words:** a day without study is “A day off”. Script, for missed, failed, behind and lost
- [x] **Undo in place of “Are you sure?”** for deleting time and ending a goal. Revoking a token asks, since it can't be undone. Script
- [x] **No message for a success the page shows already.** Stopping the timer and reading a source say what they added. Read
- [x] **Everything works with the keyboard**, focus is always visible and on the screen, and it comes back after a dialog. Script
- [x] **Contrast of text 4.5:1**, or 3:1 for large text. Script, from the pixels behind each text
- [x] **Text is 12 px or larger**, and nothing is cut with text at 200% on a PC and 130% on a phone. Script
- [x] **Targets are 44 px.** Script. The bars of a chart are as wide as their data; the arrow keys and the table do the same job. The days of the calendar are 44 px with their number. The squares of the months are smaller: all of them are one control, with arrows for a day at a time, and Open Day is the button
- [x] **No text lies over other text**, at the four sizes, 1024 and 2560 px, on every page and in the dialogs that the script opens. Script
- [x] **No sideways scrolling at 768, 390 and 360 px** (the cards of Wrapped are turned sideways, also with keys and buttons), and no label of a chart leaves the screen. Script
- [x] **Every control has a name of its own**, every page one main heading. Script
- [x] **Colour never means something alone:** ticks, words, a pattern for each colour of a chart, a gap between the parts of a bar, a table for each chart. Script for the patterns, and read
- [x] **Light, dark, and the system's choice.** Script
- [x] **Reduced motion:** nothing moves. Script

Not checked: a real screen reader, Firefox and Safari, and a real phone.
