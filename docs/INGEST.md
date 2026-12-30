# Reading other apps

How Michi gets the data of each app, and what its numbers mean. [API.md](API.md) has the calls, [SCHEMA.md](SCHEMA.md) the tables.

## What each app sends

| App | What Michi gets | How |
|---|---|---|
| [Anki](https://apps.ankiweb.net) | Reviews, the time they took, known cards, the words and kanji on cards | Michi reads a copy of the collection every 15 minutes. It never writes to it |
| [GameSentenceMiner](https://github.com/bpwhelan/GameSentenceMiner) | Lines with their text, time and game, cards made, covers | Upload its file in Settings |
| [LearnFromGames](https://github.com/bee-san/LearnFromGames) | Lines with their time and game, cards made. The text only if you switch that on there | By itself, once Michi's address is in its settings |
| LearnFromGames Desktop (not released yet) | Lines with their text, time and game, cards made | By itself, the same way |
| [Telly](https://github.com/bee-san/telly) | Episodes, how long they played, characters in the subtitles, cards made | By itself, the same way |
| [Gromit Reader](https://github.com/bee-san/gromit-reader) | Pages, the time on each, characters, the title | Upload its file in Settings |
| Tidepool (not released yet) | Time by activity from the windows on a PC, with their titles | By itself, the same way |

You can also add time by hand, run a timer, or use the [API](API.md):

```sh
curl localhost:27800/api/v1/entries -d '{"activity": "reading", "title": "こころ", "minutes": 25}'
```

### How it gets here

| Source | How its data gets here |
|---|---|
| [Anki](#anki) | Read from its collection, every 15 minutes, once Michi knows [where that is](#where-it-is) |
| [Telly](#telly), [GameSentenceMiner](#gamesentenceminer), [LearnFromGames](#learnfromgames), [LearnFromGames Desktop](#learnfromgames-desktop), [Gromit Reader](#gromit-reader), [Tidepool](#tidepool) | Telly, LearnFromGames, LearnFromGames Desktop and Tidepool send by themselves once Michi's address is in their settings and sending is switched on; they need no key. For the others, and at any time: [upload the file](#send-a-file-by-hand) |

[Counting once](#counting-once) says what happens when two of them know about the same time.

## Anki

### Where it is

Michi reads Anki's own database, the collection. It looks for nothing until you say where that is:

```sh
export MICHI_ANKI_DIR=~/.local/share/Anki2/User\ 1
michi anki sync
```

That is the folder with `collection.anki2` in it: the profile of Anki on the same machine, or the folder of a user on a [sync server of your own](https://docs.ankiweb.net/sync-server.html), which has the reviews of every device. If it is on another machine, or only another user may read it, Michi can fetch it over SSH: `MICHI_ANKI_SSH=user@host:folder` and `MICHI_ANKI_KEY`.

| File | |
|---|---|
| `collection.anki2` | The collection, an SQLite database (schema 18, tested with Anki 26.11) |
| `collection.anki2-wal` | The newest changes, which SQLite hasn't moved into it yet |

Michi knows only what has been synced. Reviews on a phone appear after the phone has synced, and at most 15 minutes later.

### How it is read

1. Anki keeps the collection locked. So Michi copies both files into a folder of its own next to its database, and deletes that afterwards. It never writes to the original. Over SSH it runs only `stat` and `cat`.
2. Before copying, it compares the size and time of change of both files with the last time. If nothing has changed, it stops here. That is a look and not a run: it moves `checked_at` and adds no row to `ingest_runs`.
3. If a sync changes the files during the copy, it copies again, up to five times.
4. It opens the copy read-only and works everything out from the whole history. With 300,000 rows in the history that takes about a second.
5. It writes in one transaction, so an error leaves everything as it was.

**Every day that has reviews in the collection is worked out again. Other days are left alone.** So an empty or new collection takes nothing away. Reading the same collection twice changes nothing.

`POST /ingest/anki` and `michi anki sync` always read, also if nothing has changed.

| Command | Does |
|---|---|
| `michi anki sync` | Reads the collection now |
| `michi anki decks` | Shows every deck, and whether it counts |
| `michi anki skip "History"` | Leaves a deck out |
| `michi anki count "History"` | Lets it count again |

| Variable | Default | |
|---|---|---|
| `MICHI_ANKI_MINUTES` | `15` | How long to wait between two looks. `0` turns them off |
| `MICHI_ANKI_DIR` | | The folder with the collection, on this machine |
| `MICHI_ANKI_SSH` | | The same over SSH, as `user@host:folder`. `MICHI_ANKI_DIR` wins if both are set |
| `MICHI_ANKI_KEY` | `~/.ssh/id_ed25519` | The SSH key, without a password. The host has to be in `known_hosts` already |

### What counts as a review

An answer with Again, Hard, Good or Easy. Learning steps, relearning and filtered decks count too, so a card that comes up three times in a day is three reviews. Rows that Anki writes when a due date is set or the scheduler moves a card (types 4 and 5) are left out.

Reviews of cards that have been deleted since still count: the time was spent. Anki doesn't keep the deck they were in, so they count even if that deck is left out.

A day starts at 04:00 where you were (`zones` in SCHEMA.md). Anki has a setting of its own for that. If it isn't 04:00 there, reviews of the hours between can be on another day in Anki's statistics.

### The numbers of a day

In `anki_days`:

| Number | Counts |
|---|---|
| `reviews` | All answers |
| `cards` | Different cards answered. This is what goals and `/today` use |
| `seconds` | The time cards were open, as Anki noted it |
| `retention` | Good and Easy, as a share of **all** answers. Hard counts as not right here. Learning steps are in it, so it is lower than the retention Anki shows, which takes only reviews that were due |
| `new_cards` | Cards answered for the first time ever |
| `known_cards` | Cards known at the end of the day, by the rule below |

`anki_known` has the change in known cards on the days there was one.

### Known cards

The rule is Tidepool's. Only the **first** answer of each day says anything about a card: one that was missed and then got right the same day was missed.

- A card that has come up on two days or more is known if it was right (Hard, Good or Easy) on the first try of the last two of them.
- A card that has come up on one day only is known if its first answer was Good or Easy.
- **A card that is suspended now counts up to its last answer.** It can't have been suspended before that, and the history doesn't say when it was. It is gone at the end of that day.
- **A card that was set back to new counts up to that day,** and again from its next answer on. Anki notes when it was (type 4 without an interval). For the few without such a note, the day of the last answer is taken.
- **A deleted card is in no day.** Its answers are still there, but not its word.
- What is known **today** doesn't depend on any of this.
- A look in a filtered deck that doesn't reschedule is no test of a card, so it doesn't count here.

### Time in the log

Time counts only through `entries`, so the reviews also go in there, as **sittings**: reviews with less than 5 minutes between them. Each is one entry with the activity Anki. `detail` has the number of `reviews` and `cards`.

- **One answer adds at most 5 minutes.** A card that is open for longer was left open: Anki can note hours for one. That is why the log can have less time than `anki_days.seconds`.
- **Two devices at once** don't make more time than there was.
- **Answers without a time** make no entry on their own. Anki notes none for cards that were graded in bulk.
- The `source_key` is `anki:` and Anki's ID of a review in the sitting. If a sitting grows, its entry grows. If you have changed or deleted an entry, it stays that way.

### Cards, notes and decks

`anki_counts` has one row for each day Michi read the collection: notes, and cards that are new, learning (relearning too), in review and suspended, as they were at the last reading of that day. Anki doesn't keep these for the past, so earlier days can't be filled in. A suspended card is only in `suspended`.

`anki_decks` has the decks at the last reading, with their cards. A deck inside another one is written `Japanese::Mining`. Leaving out a deck doesn't leave out the ones inside it.

### A deeper look

[`GET /stats/anki`](API.md#get-statsanki), [`/anki/coming`](API.md#get-ankicoming) and [`/anki/cards`](API.md#get-ankicards) have more, worked out at each reading. Decks that are left out are in none of it. Of the notes, only the ID and the title in the tags are used here. The [word on a card](#the-word-on-a-card) is all that Michi reads of what is written there.

| Number | Counts |
|---|---|
| `due` | Answers to cards that came back after a day or more: reviews, and any other answer where the interval before was at least a day. This is Anki's true retention (`calculate_true_retention`). Looks in a filtered deck that doesn't reschedule aren't in it |
| `remembered` | Those that weren't Again. **Hard counts as remembered**, as in Anki |
| `new`, `learning`, `young`, `mature` | Where each card stood at the end of a day, from the intervals in the review history. Mature is 21 days or more. Today's row is from the cards as they are now |
| `suspended` | From `anki_counts`, so only since Michi reads the collection |
| Cards that come back | The due dates, counted from the day the collection was made. A buried card comes back tomorrow at the earliest |
| Mined cards | Cards of notes made one at a time, by the day of the note: with less than a second to the next one, a note came with a deck or from a script. Notes with the tag `yomine` count however fast they were made, since Yomine mines in batches. Notes from before the first review aren't in it |

**Two numbers are called retention, and both stay.** `retention` in `anki_days` is the older one: Good and Easy, of all answers. It is lower, and nothing about it has changed. The one on the page and in `/stats/anki` is Anki's.

**The titles are from tags:** `Game::` from GameSentenceMiner and LearnFromGames, and `telly::` from Telly. A title in the log is found if only letters and digits are compared, without what stands in brackets (`千恋＊万花(FullHD)`), and among the names a site knows for it. If two titles fit, it is neither. Cards without such a tag are in no title.

**What the past can't say:** the history doesn't have the cards that were deleted, so they are in no day. A suspended card is in the days up to its last answer.

### The word on a card

The kanji and the [words](#words) need to know which field of a note has the word. Every note type has its own names and order, so Michi looks at the 200 newest notes of each type:

1. **Most of a field has to look like words:** at least half of the notes have something there with at most 8 characters, at least half of them Japanese. So a sentence, a definition in English or a frequency is out, whatever the field is called.
2. Of those, one with a usual name wins: Expression, Word, Vocabulary, Kanji, 単語 and the like (`NAMES` in `src/anki/fields.rs`).
3. Without one, the field with the most kanji, since a reading has none. If two have as many, the first.

**You can say it better in Settings**, or with [`PATCH /anki/note-types/{id}`](API.md#patch-ankinote-typesid). `null` is for a type without words. If a field you have chosen gets another name in Anki, Michi guesses again.

What is in the field counts as a word if it has at most 20 characters, some Japanese, and none of 。、？！「. HTML and readings such as 食[た]べる are taken out. Nothing else of a note is kept.

It finds `Expression` for the note type Kiku, for example, and `Kanji` for one with single kanji. A note type for grammar often has no word, which is right.

### Kanji

[`GET /kanji`](API.md#get-kanji) has every kanji in these words. A kanji is as well known as the best card with it:

| Level | The best card with it |
|---|---|
| `well_known` | Is [known](#known-cards), and comes back after 21 days or more, which Anki calls mature |
| `known` | Is known |
| `studied` | Was studied, and isn't known now. Suspended cards that were studied are here too |
| `new` | Wasn't studied yet |

- **Known over time** goes by the same rule and the whole review history: a kanji is known on a day if one of its cards was. Suspended cards and those set back to new count as long as [known cards](#known-cards) do.
- 𠮟, 塡, 剝 and 頰 are the official forms of four jōyō kanji, and nearly everybody writes 叱, 填, 剥 and 頬. Michi takes them as the same. 々 is no kanji.

**The lists** are in `src/kanji/lists.txt`, made by `scripts/kanji-lists.py`:

| List | From | Licence |
|---|---|---|
| School grades and jōyō (2,136), and the 2,501 most common in newspapers | [KANJIDIC2](https://www.edrdg.org/wiki/index.php/KANJIDIC_Project), © the Electronic Dictionary Research and Development Group | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), and so is `lists.txt` |
| JLPT N5 to N1 (2,211) | Jonathan Waller's JLPT Resources (tanos.co.uk, gone by now; [a copy](https://web.archive.org/web/2020/http://www.tanos.co.uk/jlpt/)) | [Creative Commons BY](https://web.archive.org/web/2020/http://www.tanos.co.uk/jlpt/sharing/). There is no official list since 2010 |

The page shows the credit below the kanji, and it has to stay.

### What Michi can't know

- **Since when a card has been suspended.** The history doesn't say. It counts up to its last answer, which can be weeks too early.
- **Which words deleted cards had.** They are left out of every day, so deleting cards lowers the whole curve afterwards.
- **What hasn't been synced,** as above.
- **Which deck a card was in when it was reviewed.** Only the deck it is in now is known. A card in a filtered deck counts for its own deck.
- **AnkiConnect** isn't used, and nothing here depends on it.

### If it stops working

`GET /ingest/status` shows the reason in `detail`, and Michi's log has the details (`Can't copy Anki's collection: …`). Check in this order:

1. Is `collection.anki2` in the folder, and may Michi's user read it?
2. Over SSH: does `ssh -F none -o BatchMode=yes -i <key> <user@host> true` work, as the user Michi runs as?
3. After an update of Anki, the tables can be different. Michi then says that the collection can't be read. The queries are in `src/anki/collection.rs`.

Michi tries again at every look, and the numbers it has stay until then.

## The other apps

### Where their files are

| Source | App | File |
|---|---|---|
| `telly` | Telly | `%APPDATA%\Telly\telly-log.sqlite` |
| `gsm` | GameSentenceMiner | `%APPDATA%\GameSentenceMiner\gsm.db`. If the data folder was moved, GSM shows it in Settings → Data Folder |
| `lfg` | LearnFromGames (Android) | `lfg.db`, in the zip from Settings → Backup → Back up… Android doesn't let other apps open it where it is |
| `bsm` | LearnFromGames Desktop | `bsm.db` |
| `gromit` | Gromit Reader | `%APPDATA%\Gromit Reader\reading-log.sqlite`, or the folder in `GROMIT_DATA_DIR` |
| `tidepool` | Tidepool | `%LOCALAPPDATA%\Tidepool\tidepool.db` |

### Send a file by hand

**In the browser:** Settings → Sources → Upload File next to the app. In the file window of Windows, paste the path from the table above into the field for the name.

**With `curl`,** in PowerShell on the PC. Windows has `curl.exe`; without `.exe`, older versions of PowerShell run something else.

```powershell
$MICHI = "https://michi.example.com"
curl.exe "$MICHI/api/v1/ingest/telly" -F "file=@$env:APPDATA\Telly\telly-log.sqlite"
curl.exe "$MICHI/api/v1/ingest/gsm" -F "file=@$env:APPDATA\GameSentenceMiner\gsm.db"
curl.exe "$MICHI/api/v1/ingest/gromit" -F "file=@$env:APPDATA\Gromit Reader\reading-log.sqlite"
curl.exe "$MICHI/api/v1/ingest/tidepool" -F "file=@$env:LOCALAPPDATA\Tidepool\tidepool.db"
curl.exe "$MICHI/api/v1/ingest/lfg" -F "file=@lfg.db"
curl.exe "$MICHI/api/v1/ingest/bsm" -F "file=@bsm.db"
```

The last two are for the folder where the zip from LearnFromGames was unpacked, and for the folder with `bsm.db`. These six lines haven't been tried on Windows; the same calls are tested on Linux.

- **Close the app first,** or its newest rows can be missing: they are in a second file that ends in `-wal`. The backups of LearnFromGames and Telly (Settings → Backup and your data → Back up…) are whole, also while the app is open. Telly's zip has `telly-log.sqlite` in it.
- **Sending the same file again is fine.** Only what is new is added.
- **The whole file goes to the server,** also what Michi doesn't read, such as the text of lines or Tidepool's window titles. Michi reads only the tables listed in [API.md](API.md#post-ingestsource), and deletes the file afterwards.
- **An upload can have 50 MB.** Copy a larger file to the server and read it there with `michi ingest`, below.

**For an app that sends by itself,** rows as JSON are better: only what is new, and only the fields Michi reads. [API.md](API.md#post-ingestsource) has the fields and a tested `curl` with rows for each app.

### Read a file on the server

```console
$ michi ingest telly telly-log.sqlite
4 entries on 2 days, the last one on 2026-12-18. 9,300 characters and 3 cards mined.
Entries: 4 added, 0 updated, 0 as before.
```

The command reads a copy and never opens the original. If a file that ends in `-wal` is next to it, that is read too, so it works while the app is open. It has no limit on size; an upload can have 50 MB.

The tables these files need are listed in `src/apps/`, at the top of each app's file. A file without one of them, or without a column, is refused with its name. More tables and columns don't matter.

### What becomes what

| Source | Row | Activity | Title | Time | Characters | Cards mined |
|---|---|---|---|---|---|---|
| Telly | A sitting with an episode | Watching | “Yuru Camp, episode 5” | Time playing, without pauses | Subtitles | From `cards_mined` |
| GSM | A session of lines | By the game's type, below | The game's title | GSM's own rule | Lines | From the lines |
| LearnFromGames | A session of lines | Visual novels | The game's title | The app's own rule | Lines | From `cards` |
| LearnFromGames Desktop | A session of lines | Visual novels | The game's title | The same rule as LearnFromGames | Lines | From `cards` |
| Gromit | A stretch of pages | Reading | The book's title, or the name of its file | Time each page was shown | Pages | None |
| Tidepool | An entry in its log | The same one | The same | The same | The same | The same |

What GSM calls Manga, Book, Novel or Light Novel is Reading; Anime, Video and Drama are Watching; everything else is Visual novels.

**Characters** are counted without punctuation, symbols and spaces, as GSM counts them. Telly and Gromit count that way themselves.

**The text isn't kept,** unless you [switch that on](#the-text-of-lines) for lines. For each line, page, episode and card Michi remembers when it was, how long and how many characters, in `app_records`. It needs that to work sessions out again when a few more lines come. The [words](#words) and the [kanji](#kanji-in-what-you-read) of a line are counted before it goes.

### Words

Where a line of GameSentenceMiner, LearnFromGames or LearnFromGames Desktop has its text, Michi splits it into words with [Sudachi](https://github.com/WorksApplications/sudachi.rs) and its dictionary. **It keeps the dictionary form, the first day, the title and a count.** The line itself is dropped, unless its text [is to be kept](#the-text-of-lines). To count no line twice, it keeps 63 bits of a hash of the app's ID of each line, which says nothing about the text.

**Who sends text:**

| From | Text |
|---|---|
| A file of any of them, uploaded in Settings, on Charts, or with `michi words` | Yes |
| Rows with `line_text`, from any program | Yes |
| LearnFromGames, by itself | Only if “Send the text of lines” is on in the app. Else it sends `chars` alone |
| LearnFromGames Desktop, by itself | Yes |
| Tidepool, for GameSentenceMiner | No |
| Days that GameSentenceMiner has archived | No, they have none any more |

So without that switch, the words grow when a file is sent, and from LearnFromGames Desktop's lines.

**What counts as a word:** common nouns, verbs, adjectives, na-adjectives and adverbs that are in the dictionary. 食べた is 食べる, and 付ける and つける are one. The longest unit counts: 日本語, not 日本 and 語.

**Left out:**

- names, as far as the dictionary knows them, and nouns before さん, ちゃん, 先輩 and the like, or next to a name;
- who speaks, in 【雪】 or before 「;
- numbers, single kana, particles, and what isn't in the dictionary;
- する, こと, もの and よう, and verbs that only help another: みる in 食べてみる.

About 4 of 100 are wrong all the same. Most of those are names that are also words, such as 鷹.

**Words from Anki** come with each reading of the collection, from the [field with the word](#the-word-on-a-card), if it is about one: 順番 for 順番に. The word is known if one of its cards is. Decks that are left out in Settings are left out here too.

### The text of lines

In Settings, **Keep the text of lines** is off until somebody switches it on. Then Michi keeps each line of GameSentenceMiner, LearnFromGames or LearnFromGames Desktop that comes with its text: the app and its ID for the line, the game, the time, and the text. No picture, no sound, no translation. A word on Charts then opens the lines it was in, the lines can be searched, and their words can be counted again when Michi gets better at finding them.

**Who can read them:** anyone who can open this Michi, and anyone who has a copy of its database. The text is in the table `lines` and nowhere else: not in the log of the server, in no message about an error, and not in `/health`.

- **Lines that were counted before get their text when they come again,** and count no second time. So the way to fill it is to switch it on and send `gsm.db`, `lfg.db` or `bsm.db` once more.
- **A line from both apps is one line.** GameSentenceMiner cleans its copies, so the text from LearnFromGames wins.
- **A line that comes with another text** takes the place of the old one, in the words and kanji too. If it isn't known which words were counted for the old one (see below), the counts stay.
- **A line that LearnFromGames takes back** (`interface_text` 1, or practice) loses its text at once, also while the switch is off, and its words are taken out again where they are known. A copy in GameSentenceMiner doesn't bring it back; LearnFromGames can.
- **A line that is no longer in a file** keeps its text here. GameSentenceMiner archives old days and drops their text, and that is no reason to lose it.
- **Switching it off** keeps no new lines and leaves the others. **Delete the Text** deletes all of them and leaves the counts. The database file is written anew for that, so nothing stays in it. Copies of the database from before still have the text, and Michi says so next to the button.
- **Counting again** is only for lines with their text. For each count, Michi knows how many are from such lines (`word_counts.kept`) and leaves the rest alone. For a line that was counted before its text was kept, it looks whether all of its words are among those counted for that game. If not, it was counted by other rules or with another text, and its counts are left alone too.
- **Without a dictionary** the text is kept all the same, and its words are counted once there is one: by counting again, or when the line comes again.

Three million characters, which is about 110,000 lines, take about 39 MB in the database.

### Kanji in what you read

From the same lines, and without a dictionary, Michi counts the kanji. **It keeps how often each one was there, by day and title,** and not their order. A line counts once, also if it comes from two apps.

- **This works from the first line on that comes after the update.** Michi had no text of what was read before. A file that is read for its words (Settings, Charts or `michi words`) brings the kanji of the past too, also if its words were counted earlier.
- **An app that sends no text can send `kanji` next to `chars`:** those of the line, sorted, each as often as it is there. None does so far. LearnFromGames can send the whole line instead.
- "Read, but Not in Anki Yet" has those that came 3 times or more. LearnFromGames reads them off the screen, and gets one wrong now and then.

### Rules for all of them

- **A session ends** when the game, book or mode changes, or when 5 minutes or more go by that don't count. A shorter break stays inside: the entry is longer than its `seconds`. This is Tidepool's rule.
- **The last line** of a session has no time, because nothing comes after it. A line that is all alone adds its characters to the session of the same game before it on that day. Without one it is an entry with 0 seconds.
- **A card** belongs to the session it was made in, or to the last one of that game or episode if it ended less than 30 minutes before. Any other card is an entry with 0 seconds, so it counts on the day it was made.
- **Days** start at 04:00 where you were, by `zones`. An entry across 04:00 is split between the two days, with its characters and cards.
- **An entry you changed or deleted stays that way**, also when its session grows.
- **Sending a file takes away what was deleted in the app**, from the first row in the file on. What is older stays, so an app that starts over with an empty file takes nothing with it. Rows as JSON never take anything away.
- **Except for Telly and LearnFromGames**, which can be on a phone and a PC, each with a log of its own. The file of one says nothing about the other, and without a token Michi can't tell them apart. So their file only adds. What was deleted there can be deleted in Michi. With a token, a file takes away what came with the same token, for these two as well.
- **It doesn't matter whether a row came with a token.** The `source_key` below has no device in it, so an app that had a key and now sends without one makes nothing double.
- **The `source_key`** is `telly:episode:12@1797617700000` (Telly's number and the start, because the numbers begin again in a new log), `gsm:<game>:<start>`, `lfg:<game>:<start>`, `bsm:<game>:<start>`, `gromit:<book>#<mode>:<start>` or `tidepool:<Tidepool's key or ID>`. A card with an entry of its own has `telly:card:<note>`, `lfg:card:<id>@<time>` or `bsm:card:<id>@<time>`.

### Telly

- Less than 30 seconds of playing isn't an entry. That was the wrong episode.
- A note that was finished twice is one card, made the first time.
- **A card on an old note wasn't mined that day.** Telly also puts pictures and sound on cards that are in Anki already, and sends them like new ones. If the note is more than a day older than that, the card counts nowhere. A note's ID is the millisecond it was made, so this doesn't wait for Anki; an ID that isn't a time counts as mined. The rows stay in the database, and the rule is applied whenever the log is read.
- Telly's `cards_mined` has no number for the show, so cards and episodes are matched by the show's title and the episode.

### GameSentenceMiner

The reading time of a day is what GSM's own statistics show, to the millisecond. The tests compare it with six sessions worked out by GSM's code.

- A line counts until the next one, but at most 2.5 times what it takes at the median speed of that session, and between 2 seconds and 5 minutes. A gap of over 30 minutes starts another session, and so does midnight, because GSM adds each calendar day up by itself.
- Breaks you marked in GSM don't count.
- A phone that sends lines to GSM has sessions of its own.
- **Days GSM has archived** are read too. They have no text any more, but still the time, characters and cards of each line. They are only in the file, not in rows.
- **Left out:** `third_party_stats` (what GSM took over from other trackers, which has only totals for days), goals, and the daily rollups, which are worked out from the same lines.
- If you have set another session gap than 30 minutes in GSM, Michi's time differs. The setting isn't in the file.

### LearnFromGames

- A line counts until the next one, but at most 2.5 times what it takes at your pace in that game, and between 2 seconds and 5 minutes. The pace starts at 1.2 seconds a character and is learned over the whole history of the game. These are the app's own numbers (`ReadingStats.kt`).
- Three or more long lines in a row in under a second each were skipped through, and don't count.
- **Left out:** menus and names (`interface_text`), practice, and other languages than Japanese, with their cards.
- Cards that were refused or failed don't count, nor does a change to a card that was there before. A card that still waits for AnkiDroid does.

### LearnFromGames Desktop

- Its lines are read the way LearnFromGames' are: a line counts until the next one, but at most 2.5 times what it takes at the pace learned over the whole history of that game, and between 2 seconds and 5 minutes. Three or more long lines in a row in under a second each were skipped through, and don't count.
- **Left out:** cards whose `state` is `failed`, `refused` or `updated`. A card from an old line counts on the day it was made.
- Cards are counted from `cards`, not from `note_ids` on a line.

### Gromit Reader

- A page counts for as long as it was shown, at most 5 minutes. One that was shown for under 2 seconds was flicked past: no time and no characters.
- `lines` has the number of pages.
- `detail.mode` says how it was read: `reader`, `vn` or `manga`.

### Tidepool

Its log is copied entry by entry, with `via` set to `tidepool` and the `source` Tidepool has: `auto` for its window rules, `toggl`, `added`, `timer`, or the app it read.

- **Activities** are matched by what they are (the six built-in ones, also if renamed), then by name. One that Michi doesn't have is added.
- **Left out:** entries that Tidepool hides, because something surer covers them, and a timer that is still running. It comes once it has stopped.
- **An entry that is changed in Tidepool** changes here too, unless you have changed it in Michi.
- **Subtitles** on YouTube and Netflix are characters without time (`day_chars`). Their time is in the entries of the window rules.
- **Its own offset from UTC** comes with each entry, and decides the day if you were somewhere `zones` doesn't say.

### Counting once

Two rules, in this order:

1. **The app wins over Tidepool's copy.** Tidepool also reads GSM, Telly, Gromit and Anki. On a day for which the app itself has sent something, Tidepool's entries from that app are hidden (`hidden = 1`): their time, characters and cards don't count. On all other days they do. This is worked out again after every import, so the order in which things arrive doesn't matter.
2. **For minutes that are still in two entries, the surest source wins:** timer and added by hand, then GSM, Gromit, Telly and LearnFromGames, then Anki, then window rules and Toggl. Two equally sure ones share the minutes. So a window rule that saw Telly in front adds nothing to what Telly says.

For example, Telly says 18:15 to 18:39, 1,380 seconds and 3,700 characters. Tidepool has the same from Telly. The day has 1,380 seconds and 3,700 characters, whichever came first.

Characters and cards aren't tied to a minute, so only the first rule keeps them from counting twice. Besides Tidepool's copies there is one more:

- **GSM can take over the lines of Telly and LearnFromGames** (its ExStatic import). They keep their IDs, so Michi knows them. A LearnFromGames line is left out of GSM's if Michi has it from the app, and a Telly line on a day for which Telly has sent something.

An entry from Tidepool that you changed in Michi is hidden like the others when the app itself sends that day. Your version isn't lost, but it doesn't count.

### What Michi can't know about these apps

- **A day that the app sent only in part.** Tidepool's copy is hidden for the whole day, so until the app sends the rest, that is missing.
- **Lines that GSM took over, inside Tidepool's copy of GSM.** Tidepool passes on sessions and not lines, so if GSM itself sends nothing, those characters can count twice.
- **Anki's window without reviews.** Tidepool notes the time Anki was in front. The part of it with no reviews, such as looking for a card, counts in addition to the reviews.
