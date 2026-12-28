# The database

One SQLite file, `~/.local/share/michi/michi.db` unless `MICHI_DB` says otherwise. The tables are made by the files in `src/schema/`, which have the same notes next to each column.

## Rules for every table

- **Instants** are UTC text with milliseconds and a Z: `2026-12-18T13:05:00.000Z`. Comparing the text compares the times, and the tables refuse any other format for the columns that are searched. In Rust, write them with `model::utc_text`.
- **Days** are local days, `2026-12-18`. A day starts at the rollover hour (04:00), a week on Monday. Work them out with `days.rs`, never by adding 24 hours.
- **IDs** are UUIDv7 text (`model::new_id`).
- Tables are `STRICT`: SQLite refuses a value of the wrong type.
- `id`, `day`, `created_at` and `updated_at` mean the same everywhere, so they aren't explained for each table.
- Foreign keys are on, and the journal is a WAL. To copy the file while Michi runs, use `sqlite3 michi.db ".backup copy.db"`, or copy `michi.db-wal` with it.

## Changing the schema

`PRAGMA user_version` holds how many migrations have run. `db.rs` lists them in `MIGRATIONS`.

1. Add `src/schema/017_what_it_does.sql` and put it at the end of `MIGRATIONS`. Never edit a file that has been deployed.
2. Migrations run when Michi starts, or with `michi migrate`. They run in one transaction: either all of them work, or the database stays as it was.
3. A database from a newer Michi is refused, so going back a version also means going back to the database from before the update ([DEPLOY.md](DEPLOY.md#update)).

Changing a `CHECK` (a new `source`, for example) means making the table again with its rows, because SQLite can't change one in place. `007_jiten.sql` does that for three tables that belong together.

## Tables

### `settings`

Single values, as text. A missing key means its default.

| Key | At first | Meaning |
|---|---|---|
| `rollover_hour` | `4` | The local hour a day starts at, 0 to 23 |
| `name` | `Michi` | What the site calls itself |
| `cookie_secret` | | Not used any more. Older databases have it |
| `anki_decks_left_out` | missing | The Anki decks that don't count, as a JSON list of their IDs. `michi anki skip` changes it |
| `keep_lines` | missing, which is `no` | Whether [the text of lines](INGEST.md#the-text-of-lines) is kept. Only `yes` switches it on |
| `look_up` | missing, which is `yes` | Whether other sites are asked about titles ([COVERS.md](COVERS.md)). `no` switches it off |

### `zones`

Which time zone you were in, from when. Sources such as Anki don't say where a review happened, so a single setting would move old reviews to other days after a move. A stay that was a slip has no row ([GOALS.md](GOALS.md#days-and-weeks)).

| Column | Meaning |
|---|---|
| `effective_from` | From this instant. The first row also covers everything before it |
| `tz` | A name such as `Europe/London`, which is the first row |

### `activities`

What Japanese time is spent on. A new database has six, in this order:

| Colour slot | Colour | Name | `builtin` |
|---|---|---|---|
| 0 | blue | Anki | `anki` |
| 1 | orange | Visual novels | `visual_novels` |
| 2 | aqua | Reading | `reading` |
| 3 | yellow | Watching | `watching` |
| 4 | magenta | Listening | `listening` |
| 5 | green | Study | `study` |

| Column | Meaning |
|---|---|
| `name` | Unique, and “Anki” and “anki” are the same |
| `colour` | A chart palette slot, 0 to 7 |
| `builtin` | Set on the six above. Sources look activities up by it, so you can rename them |
| `position` | Order on pages |
| `archived` | 1 hides it where a new entry is made. Its time still counts |

### `entries`

The one log of Japanese time, from every source.

| Column | Meaning |
|---|---|
| `activity_id` | What it was |
| `title` | What exactly, such as the visual novel |
| `start_at`, `end_at` | When. `end_at` is empty only while a timer runs |
| `utc_offset_min` | Minutes ahead of UTC where you were: 60 in a British summer |
| `seconds` | The time that counts. Less than the length when a source leaves out time away. Empty only while a timer runs |
| `chars`, `lines`, `cards_mined` | Characters read, lines read and Anki cards made. 0 if the source doesn't say |
| `source` | What made the data: `auto` (Tidepool's window rules), `anki`, `gsm`, `telly`, `lfg`, `bsm`, `gromit`, `toggl`, `added` (by hand) or `timer` |
| `via` | The app that passed it on, `tidepool`. Empty when the source sent it itself |
| `device_id` | The device whose token sent it. Empty if it came without one, as from most apps |
| `detail` | Anything else the source knows, a JSON object |
| `edited` | 1 once you have changed it. Reading the source again must leave it alone |
| `hidden` | 0 counts. 1 is a copy of time that is already counted. 2 was deleted by you and must not come back |
| `source_key` | The source's own name for it, such as `gsm:g1:1797599100000`. Unique, so reading a source twice adds nothing. A key a device chose has `added:` in front |
| `updated_at` | When the row last changed |

Only one timer can run at a time; the database refuses a second one.

### `goals`

Goals, and the days they applied. Changing a goal ends the old row and adds a new one, so earlier days keep the goal they had.

| Column | Meaning |
|---|---|
| `kind` | `daily_minutes`, `weekly_minutes`, `weekly_days`, `daily_cards` or `daily_characters` |
| `activity_id` | Empty for all Japanese. Only the two kinds that count minutes can have one |
| `target` | Minutes, days (1 to 7), cards or characters |
| `effective_from` | The first day it applies |
| `effective_to` | The first day it no longer applies. Empty while it does |

Each kind has at most one current goal for each activity. A goal that is changed twice on one day has its row changed, since a goal for no days isn't allowed.

### `anki_days`

One row for each day with Anki reviews, worked out from Anki's own history. [INGEST.md](INGEST.md#the-numbers-of-a-day) says exactly what each number counts.

| Column | Meaning |
|---|---|
| `reviews`, `cards` | Answers given, and different cards answered |
| `seconds` | Time spent answering, as Anki noted it. The time that counts is in `entries` |
| `retention` | Share of all answers that were Good or Easy, 0 to 1. Empty if there is nothing to count |
| `new_cards` | Cards seen for the first time |
| `known_cards` | Cards known at the end of the day |

### `anki_known`

`net` is how many more cards were known after a day than before it. Below zero when more were forgotten than learned. A day without a change has no row.

### `anki_counts`

The cards in Anki on each day the collection was read: `notes`, and cards that are `new`, `learning`, in `review` and `suspended`. Anki doesn't keep these for the past, so other days have no row.

### `anki_decks`

The decks at the last reading, with Anki's `id`, `name` and number of `cards`.

### `anki_reviews`, `anki_stages`, `anki_due`, `anki_mined`, `anki_origins`

A deeper look at the same collection, from migration 010. [INGEST.md](INGEST.md#a-deeper-look) has the rules. All of it is worked out again at each reading of a collection that has changed.

| Table | One row for | Columns |
|---|---|---|
| `anki_reviews` | A day with reviews | `due` and `remembered` make the retention. `seconds` has at most 5 minutes for one answer |
| `anki_stages` | A day on which a card changed its stage | How many were `new`, `learning`, `young` and `mature` at its end. A day without a row is like the one before |
| `anki_due` | A day on which cards come back | `cards`, as it was at the last reading. Up to a year ahead |
| `anki_mined` | A day on which you made cards | `cards`, and how many of them are `known`, `new` or `suspended` by now |
| `anki_origins` | A deck, game or show (`kind`) | `name` as Anki has it, `cards`, and how many are `known` |

### `anki_read_days`

Days on which Anki's collection has reviews, also if they are all in decks that don't count. Tidepool's copy of Anki's time is hidden on them ([INGEST.md](INGEST.md#counting-once)).

### `app_records`

What the other apps recorded: one row for each line, page, episode, card, break, and minute of subtitles. Entries are worked out from these each time an app sends something. There is no text in here; [`lines`](#lines-line_words-lines_gone) has it, if it is kept.

| Column | Meaning |
|---|---|
| `source`, `id` | Which app, and the app's own ID with its kind in front: `line:…`. Unique together |
| `kind` | `line`, `page`, `episode`, `card`, `break` or `subtitles` |
| `device_id` | The last token it came with. Sending it again without one leaves this as it is |
| `work` | The game, book, episode or video: `app_works.id` |
| `at_us`, `length_us` | When and how long, in microseconds. `at_us` is Unix time |
| `counted_us` | The part of the length the app counts |
| `chars`, `lines`, `cards` | What it adds |
| `sitting` | Lines with different ones are never in one session |
| `utc_offset_min` | Where you were, if the app says so |

These are the only times that aren't text: the apps' rules need them more exact than milliseconds, for hundreds of thousands of lines.

### `app_works`

The title of each game, book, episode and video, and its `kind`: GSM's type, Gromit's mode, Telly's number of the episode, or the site.

### `words`, `word_works`, `word_counts`, `word_days`, `word_lines`

The words of what you read ([INGEST.md](INGEST.md#words)). There is no line in here, and nothing that says which words stood together.

| Table | Meaning |
|---|---|
| `words` | A word. `key` is the same for every spelling, `word` the dictionary form as it was first written |
| `word_works` | The game or book of an app. `title` and the built-in `activity` say which title it is. It has a table of its own, because a file that is only read for its words adds nothing to `app_works` |
| `word_counts` | How often a word was in a work, and the `first_day`. When a word was new is the earliest of its rows. `kept` says how many of `count` are from lines whose text is kept, and only those are counted again |
| `word_days` | The characters whose words were counted, for each work and day |
| `word_lines` | The lines that were counted: 63 bits of a hash of the app's ID, so that none counts twice |

The setting `words_since` has the first day Michi ran with a dictionary.

### `lines`, `line_words`, `lines_gone`

The text of lines, if you want it kept ([INGEST.md](INGEST.md#the-text-of-lines)). Else all three are empty, except that `lines_gone` can have IDs.

| Table | Meaning |
|---|---|
| `lines` | A line: `line` is its ID in `word_lines`, `work` its game in `word_works`, which also says the app, and `app_id` the ID there. `at_us` is when it was read, in Unix microseconds, `day` the day it was counted on, and `text` the text. `counted` is 1 if exactly the words in `line_words` are in `word_counts` for it. With 0, nothing says which are its own, or there was no dictionary |
| `line_words` | The words of a line, how often each is in it, and the `place` of the first: its first character times 256, plus its length |
| `lines_gone` | Lines that LearnFromGames has taken back, by the same ID and without anything else, so that no copy brings one back |

### `anki_words`

The words on your cards at the last reading of Anki, with the `key` of `words`, and whether one of the cards is `known`.

### `anki_note_types`, `anki_card_words`, `anki_kanji_known`

What your cards say about kanji ([INGEST.md](INGEST.md#kanji)). All of it is made again at each reading.

| Table | Meaning |
|---|---|
| `anki_note_types` | The note types with cards that count: their `fields`, the `field` with the word, and three `examples` |
| `anki_card_words` | The words as they are written on the cards, with the `level` of the best card: 1 new, 2 studied, 3 known, 4 known and mature. `anki_words` has the keys of the dictionary instead, which can't be shown. How well a kanji is known isn't kept, since it is the best of its words |
| `anki_kanji_known` | The days on which a kanji became known (1) or no longer was (0). For one kanji they take turns, and the first is always a 1 |

The setting `anki_word_fields` has the fields you chose, by the ID of the note type: `{"1762071852534": "Expression"}`, or `null` for none.

### `kanji_read`, `kanji_lines`

How often a kanji was in what you read, for each day and work of `word_works`, and the lines that were counted, with the same IDs as `word_lines`. The two differ where there was no dictionary, or where an app sent only the kanji.

### `day_chars`

Characters and lines that have no time of their own, such as subtitles on YouTube and Netflix, for each day and source. They are added to the characters in `entries`.

### `titles`

What you say about a title. One you have said nothing about has no row, since titles are worked out from the entries ([API.md](API.md#titles)). Nothing in here changes an entry.

| Column | Meaning |
|---|---|
| `id` | The first 16 hex digits of the SHA-256 of the activity's ID, a line break and the name |
| `activity_id`, `name` | As in the entries, but without the number of an episode. Unique together |
| `joined_to` | The title it is a part of, which can itself be a part of another one. Empty if it stands alone |
| `status`, `status_day`, `status_at` | `reading`, `finished`, `paused` or `dropped`, since which day, and when you said so. All three or none |
| `length` | Characters in the whole of it, as you typed it in |

If entries get another title or activity, the row stays and is used again if they come back.

### `title_facts`

What GSM and other sites say about a title, and what you chose ([COVERS.md](COVERS.md)). A title nobody has asked about has no row.

| Column | Meaning |
|---|---|
| `title_id` | As in `titles`. That table needs no row for it |
| `source`, `source_id` | Where the facts are from: `gsm`, `jiten`, `vndb`, `tvmaze` or `openlibrary`, and the ID there |
| `facts` | JSON with the fields of the API |
| `chosen` | 1 if you chose the source, or said that none fits. Nothing changes the facts by itself then |
| `cover` | `source`, `own` (your picture) or `none` (you want none). Empty if there is none yet |
| `looked_at` | When a site was asked. Never again by itself after that |

`own` is JSON with the facts you typed in, by field. They lie over those in `facts`, which stay as the source sent them. An empty text hides a field.

### `title_facts_before`, `covers_before`, `title_suggestions_before`

What a title had before you last chose or fixed something, for Undo. They have the columns of the tables without `_before`, in the same order, because rows are copied as they are: **a migration that adds a column to one adds it to the other.** A test compares them. Undo swaps the two, and each title keeps one step.

### `covers`

The picture of a title as JPEG, `small` and `large`. `tag` comes from its bytes and is part of its address. `source` and `page` are for the credit and can differ from those of the facts, and `made_from` (an address, or a hash of what GSM sent) saves making the same picture twice.

`colours` is JSON with the [colours](API.md#colours) of the picture. Where it is empty, Michi works it out from `small` when it opens the database. When the rules in `src/colours.rs` change, a migration sets it to `NULL` for all.

`medium` is the picture within 400 × 600, for the shelf. Where it is empty, Michi makes it from `large` when it opens the database.

### `title_suggestions`

What could be a title when it isn't sure, with a small picture. `marked` says why a picture isn't shown. The rows go once you have chosen.

### `ingest_sources`

The apps data comes from: `anki`, `gsm`, `telly`, `lfg`, `gromit`, `tidepool` and `bsm`. All seven are there from the start, so Settings can show one that has never sent anything.

| Column | Meaning |
|---|---|
| `last_run_at` | When Michi last looked, whether that worked or not |
| `cursor` | Whatever the source needs to go on from where it stopped. For Anki, the version of the collection and of the settings the numbers are from |
| `status` | `never`, `ok` or `error` |
| `detail` | What the source has, or what went wrong and what to do about it |

### `ingest_runs`

One row each time a source was read: `added`, `updated` and `skipped` rows, and `ok` (empty until it has finished) with the `error`.

### `devices`

The tokens, one for each bot. Apps need none. `token_hash` is the SHA-256 of the token; the token itself isn't kept anywhere. A revoked device stays in the table, because its entries point at it, and its name can be used again. With `read_only` 1, the token is refused for every change.

### `plans`

Goals with an end. How far one is isn't stored.

| Column | |
|---|---|
| `kind` | `minutes`, `characters`, `cards`, `known_words` or `title` |
| `target` | In that unit. Empty for a title, whose length is known elsewhere |
| `activity_id` | Only for `minutes`. Empty for all Japanese |
| `title` | The ID of the title. One you haven't started has a row in `titles` with its name |
| `unit` | Only for a title: `characters`, `minutes` or `episodes` |
| `length` | How long the title is, in minutes or episodes. Empty for characters, which are in `titles` or known from a site |
| `from_day`, `to_day` | The first and the last day that count |
| `reached_on` | Only for `known_words`, whose number can go down again |

### `rest_days`

`day` and `note`. A day that is in here doesn't end a streak.

### `milestones`

Milestones reached, once and for good. `key` names it, such as `streak:30` or `finished:` and the ID of a title; [GOALS.md](GOALS.md#milestones) lists them. `reached_at` is when it really happened, also for imported history. `seen_at` is when a page first showed it, or when Michi found it if it was more than 7 days old by then.

### `achievements`

Achievements that were earned, once and for good. Which ones there are is in `src/achievements.rs`; [GOALS.md](GOALS.md#achievements) lists them. A key that a later Michi no longer knows stays here and isn't shown.

| Column | |
|---|---|
| `key` | Names it, such as `hours:1000` |
| `day` | The day it was reached, also for imported history. It only ever moves to an earlier one |
| `title` | The ID of the title that earned it, if one did. No reference, because most titles have no row in `titles` |
| `noted_at` | When Michi found it |
| `seen_at` | When a page first showed it, or the same as `noted_at` if it was no news |

In `settings`, `achievements` is `no` while they are hidden, and `achievements_since` is the day Michi first looked. What was reached before that day is no news. `achievements_looked_for` has the keys Michi knew when it last looked, so that one which comes with an update is no news either.
