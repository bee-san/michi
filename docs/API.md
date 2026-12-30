# The API

What devices, the web pages and the importers call. Every example here is run by `tests/docs.rs` against a real server, so the answers are what the server really says. The examples ask about a made-up log, on Friday 18 December 2026 at 20:00.

The address is `/api/v1` on your Michi: `http://localhost:27800/api/v1` if nothing is set. All answers are JSON. A language model has a door of its own, `/mcp`: [MCP.md](MCP.md).

| Call | Does |
|---|---|
| [`GET /health`](#get-health) | Version and database state |
| [`GET /today`](#get-today) | Everything about today |
| [`GET /days/{day}`](#get-daysday) | One day with its entries |
| [`GET /history`](#get-history) | One row for each day |
| [`GET /stats/summary`](#get-statssummary) | A day, week, month, year or any days, by activity and title, against the time before |
| [`GET /stats/series`](#get-statsseries) | One row for each day, week or month, for charts |
| [`GET /stats/speed`](#get-statsspeed) | How fast you read: over time, by title and by hour |
| [`GET /stats/anki`](#get-statsanki) | What was remembered, where the cards stood, and cards mined for every 10,000 characters |
| [`GET /stats/words`](#get-statswords), [`POST /words`](#post-words) | New words, the titles they are from and those on cards; and counting the words in a file |
| [`GET /kanji`](#get-kanji), [`GET /kanji/{kanji}`](#get-kanjikanji), [`GET /stats/kanji`](#get-statskanji) | Every kanji by how well you know it, one of them with your words, and how many you knew when |
| [`GET /anki/coming`](#get-ankicoming), [`GET /anki/cards`](#get-ankicards) | What comes back in the next 30 days, and the cards there are: by state, deck, title and month |
| [`GET /titles`](#get-titles), [`GET /titles/{id}`](#get-titlesid) | Every novel, game, book and show, and one of them over time |
| [`GET /titles/{id}/sessions`](#get-titlesidsessions) | The sessions of a title |
| [`PATCH /titles/{id}`](#patch-titlesid) | Mark a title as reading, finished, paused or dropped, set its length, or move it to another activity or name |
| [`POST /titles/{id}/join`](#post-titlesidjoin), [`POST /titles/{id}/split`](#post-titlesidsplit) | Join two names of the same title, and undo that |
| [`GET /titles/{id}/cover`](#get-titlesidcover), [`PUT /titles/{id}/cover`](#put-titlesidcover), [`DELETE /titles/{id}/cover`](#delete-titlesidcover) | The cover: get it, upload one, or have none |
| [`POST /titles/{id}/suggestions`](#post-titlesidsuggestions), [`GET /titles/{id}/suggestions`](#get-titlesidsuggestions) | Search for a title at Jiten, VNDB, TVmaze or Open Library |
| [`PUT /titles/{id}/facts`](#put-titlesidfacts), [`PATCH /titles/{id}/facts`](#patch-titlesidfacts) | Take the facts and the cover from one of them, or fix some facts by hand |
| [`POST /titles/{id}/facts/undo`](#post-titlesidfactsundo) | Take back what was chosen or fixed last |
| [`GET /goals`](#get-goals), [`PUT /goals`](#put-goals) | Read or set goals |
| [`POST /plans`](#post-plans), [`PATCH /plans/{id}`](#patch-plansid), [`DELETE /plans/{id}`](#delete-plansid) | Goals with an end |
| [`PUT /rest-days`](#put-rest-days) | Days that don’t end the streak |
| [`GET /milestones`](#get-milestones), [`POST /milestones/seen`](#post-milestonesseen) | What you have reached, and what comes next |
| [`GET /recaps`](#get-recaps) | Each week that is over, in a few words |
| [`GET /wrapped`](#get-wrapped) | A month, a year or any days as a handful of cards, one fact each |
| [`GET /achievements`](#get-achievements), [`POST /achievements/seen`](#post-achievementsseen) | What you have earned, and how far the others are |
| [`GET /activities`](#get-activities), [`POST /activities`](#post-activities), [`PATCH /activities/{id}`](#patch-activitiesid) | List, add, rename, recolour, archive |
| [`POST /entries`](#post-entries), [`PATCH /entries/{id}`](#patch-entriesid) | Add or change time |
| [`DELETE /entries/{id}`](#delete-entriesid), [`POST /entries/{id}/restore`](#post-entriesidrestore) | Delete time, and undo that |
| [`POST /timer/start`](#post-timerstart), [`POST /timer/stop`](#post-timerstop) | One timer at a time |
| [`POST /ingest/{source}`](#post-ingestsource) | Send another app's data |
| [`POST /ingest/anki`](#post-ingestanki) | Read Anki now |
| [`GET /ingest/status`](#get-ingeststatus) | How the last run of each source went |
| [`GET /settings`](#get-settings), [`PATCH /settings`](#patch-settings) | When a day starts, and whether titles are looked up |
| [`GET /devices`](#get-devices), [`POST /devices/{id}/revoke`](#post-devicesidrevoke) | List the tokens, stop one |
| [`GET /anki/decks`](#get-ankidecks), [`PATCH /anki/decks/{id}`](#patch-ankidecksid) | Which Anki decks count |
| [`GET /anki/note-types`](#get-ankinote-types), [`PATCH /anki/note-types/{id}`](#patch-ankinote-typesid) | Which field of a note has the word |

## Who may call

**Any program that can reach Michi, without a key.** There is no log-in: whoever can reach it can read and change the log, so [your network has to be the lock](DEPLOY.md#who-can-reach-it).

```console
$ MICHI=http://localhost:27800
$ curl "$MICHI/api/v1/today"
```

**A page of another website may not**, although your browser could reach Michi for it. A request is refused with 403 if its `Origin` isn't Michi's own (`null` neither), or if its `Sec-Fetch-Site` is anything but `same-origin` or `none`. This goes for reading too, and with a token as well. Browsers set these headers by themselves, so a program must not send them:

```sh
curl "$MICHI/api/v1/entries" -H "Origin: https://example.com" \
  -d '{"activity": "Reading", "minutes": 25}'
```

```json 403
{
  "error": "Another website sent this, so nothing was done. Use Michi’s own pages, or an app."
}
```

### Tokens

An app without a key leaves the `Authorization` header out. A token says who is calling, and can be made so that it only reads. [`/mcp`](MCP.md) asks for one, everything else does without. One is made on the server, with the same `MICHI_DB` as the site:

```console
$ michi token add "Study bot"
michi_…
Copy the token now. It can't be shown again.
$ michi token add --read-only "Desk display"
$ michi token list
$ michi token revoke "Study bot"
```

**A token that is sent has to work.** A wrong or revoked one gets 401, also where none is needed, so an app notices that its key is no good:

```sh
curl "$MICHI/api/v1/today" -H "Authorization: Bearer michi_wrong"
```

```json 401
{
  "error": "This token doesn’t work: it is unknown or was revoked. Apps need none: remove the key in the app’s settings."
}
```

With a token that can only read, every change gets 403:

```sh
curl "$MICHI/api/v1/entries" -H "Authorization: Bearer $READER" \
  -d '{"activity": "Reading", "minutes": 25}'
```

```json 403
{
  "error": "This token can only read, so nothing was changed. It was made that way on purpose. Make the change on Michi’s own pages."
}
```

This keeps a bot from changing something by mistake. It is no lock, since the same program could leave its token out.

**An older Michi** answers 401 to a call without a token.

## Rules for every call

- **Times** are ISO 8601 with an offset: `2026-12-18T13:05:00+00:00`. A time without an offset is refused. Send the offset of the place you are in: the entry then belongs to the day it was there. A time that ends in `Z` says when, but not where, so Michi uses the time zone in its settings (Europe/London).
- **Days** are `2026-12-18`. A day starts at 04:00 local time, a week on Monday.
- **Lengths** in answers are whole seconds. Goals and `minutes` are in minutes.
- **Each minute counts once.** Where two entries overlap, the surer source gets the time: a timer or time added by hand, then GSM, Gromit, Telly and LearnFromGames, then Anki, then window rules and Toggl. Equally sure entries share it.
- **A running timer** counts up to now.
- **Day at goal** means the daily minutes for all Japanese were reached. On days without such a goal, one minute is enough.
- **Bodies** are JSON objects of at most 1 MB. Leaving a field out and sending `null` are the same, except for the `target` of a goal. A field that doesn't exist is refused.
- New fields can be added to answers at any time, so ignore the ones you don't know.

## Errors

`error` says what happened and what to do. `field` is there when one field is at fault.

```sh
curl "$MICHI/api/v1/entries" \
  -d '{"activity": "Reading", "minutes": 0}'
```

```json 400
{
  "error": "“minutes” is 0. Send a whole number from 1 to 1440.",
  "field": "minutes"
}
```

| Status | Means |
|---|---|
| 400 | Something in the request is wrong |
| 401 | The token that was sent is wrong or revoked |
| 403 | A page of another website sent it, or it is a change with a token that can only read |
| 404 | There is no such call, ID or source |
| 405 | The address doesn't take this method. The `Allow` header lists what it takes |
| 409 | It doesn't go with what is there: a second timer, a name that is taken, a change to a deleted entry |
| 413 | The body is over 1 MB, the file over 50 MB, or the picture over 10 MB |
| 421 | The request was for another host name. See [`MICHI_HOST`](COMMANDS.md#variables) |
| 500 | Something broke in Michi. The reason is in its log |
| 501 | This source can't be read yet |
| 502 | Another site didn't answer. Nothing was changed |
| 503 | Only from `/health`: the database can't be read |

A device should send a call again after a 500 or when there is no answer, and not after a 4xx.

## A change and what follows, in one call

A page that saves something needs its numbers again. With the header `Michi-Then`, they come in the same answer. It takes up to 16 addresses of this API that are read with GET, without `/api/v1` and with spaces between them:

```sh
curl -X PATCH "$MICHI/api/v1/settings" -H "Michi-Then: /anki/decks" \
  -d '{"rollover_hour": 4}'
```

```json 200
{
  "answer": {
    "rollover_hour": 4,
    "time_zone": "Europe/London",
    "look_up": true,
    "explicit_covers": false,
    "keep_lines": false,
    "achievements": true
  },
  "then": {
    "/anki/decks": {
      "decks": []
    }
  }
}
```

The answer then has two parts: `answer` is what the change says by itself, and `then` has what each address says after it, by address. One that can't be read is left out, so ask for it by itself to see why. A change that is refused answers as ever, and nothing is read. On a GET, the header does nothing.

## Reading

### `GET /health`

Answers 503 with `"status": "error"` when the database can't be read.

```sh
curl "$MICHI/api/v1/health"
```

```json 200
{
  "status": "ok",
  "version": "0.1.0",
  "db": {
    "ok": true,
    "schema": 17
  }
}
```

### `GET /today`

Everything a widget needs, in one call.

```sh
curl "$MICHI/api/v1/today"
```

```json 200
{
  "day": "2026-12-18",
  "now": "2026-12-18T20:00:00+00:00",
  "ends_at": "2026-12-19T04:00:00+00:00",
  "first_day": "2026-12-07",
  "seconds": 7680,
  "goal": {
    "kind": "daily_minutes",
    "target": 120,
    "reached": true,
    "reached_at": "2026-12-18T18:55:00+00:00",
    "left": 0,
    "text": "Goal reached."
  },
  "plans": [],
  "week": {
    "from": "2026-12-14",
    "seconds": 38760,
    "target": 960,
    "percent": 67,
    "left": 314,
    "a_day": 157,
    "text": "5 h 14 min to go. 2 h 37 min a day gets there by Sunday.",
    "days_at_goal": 5,
    "same_point_last_week": 35460,
    "pace": {
      "kind": "on_pace",
      "text": "On pace for your best week: 55 min ahead of it at this point."
    }
  },
  "streak": {
    "days": 12,
    "includes_today": true,
    "longest": 12,
    "at_goal_last_30": 12,
    "goal_days_last_30": {
      "set": 18,
      "reached": 12
    },
    "rest_today": false,
    "text": "12 days in a row."
  },
  "steps": [
    3600,
    7200,
    14400
  ],
  "cards": 140,
  "characters": 9800,
  "cards_mined": 3,
  "activities": [
    {
      "id": "01a2b933-df8e-7442-9121-f35023ed058a",
      "name": "Anki",
      "colour": 0,
      "seconds": 1500
    },
    {
      "id": "01a2b933-df8e-7442-9121-f35119418d09",
      "name": "Visual novels",
      "colour": 1,
      "seconds": 3300
    },
    {
      "id": "01a2b933-df8e-7442-9121-f3539aaea4db",
      "name": "Watching",
      "colour": 3,
      "seconds": 2880
    }
  ],
  "colours": {
    "light": {
      "ground": "#fce7bb",
      "track": "#e2cb9c",
      "ink": "#332400",
      "quiet": "#584826",
      "fill": "#74591b",
      "spark": "#63b0fd",
      "on_spark": "#0d2339",
      "wall": "#604912",
      "on_wall": "#fbf3e1"
    },
    "dark": {
      "ground": "#2e2001",
      "track": "#4d3c14",
      "ink": "#f6eedc",
      "quiet": "#d5c29c",
      "fill": "#c7aa6e",
      "spark": "#71b6fd",
      "on_spark": "#0d2339",
      "wall": "#4c3700",
      "on_wall": "#fbf3e1"
    }
  },
  "titles": [
    {
      "id": "f3a212263d195ce2",
      "title": "Yuru Camp 5",
      "other_names": [],
      "type": null,
      "activity": "Watching",
      "activity_id": "01a2b933-df8e-7442-9121-f3539aaea4db",
      "colour": 3,
      "seconds": 2880,
      "characters": 0,
      "cards_mined": 0,
      "speed": null,
      "days": 1,
      "sessions": 1,
      "first_day": "2026-12-18",
      "last_day": "2026-12-18",
      "general": false,
      "status": null,
      "status_day": null,
      "length": null,
      "length_source": null,
      "left": null,
      "cover": null,
      "names": [
        {
          "id": "f3a212263d195ce2",
          "title": "Yuru Camp 5",
          "activity": "Watching",
          "sources": [
            "telly"
          ],
          "seconds": 2880,
          "characters": 0
        }
      ],
      "facts": null,
      "suggestions": 0,
      "colours": {
        "light": {
          "ground": "#fce7bb",
          "track": "#e2cb9c",
          "ink": "#332400",
          "quiet": "#584826",
          "fill": "#74591b",
          "spark": "#63b0fd",
          "on_spark": "#0d2339",
          "wall": "#604912",
          "on_wall": "#fbf3e1"
        },
        "dark": {
          "ground": "#2e2001",
          "track": "#4d3c14",
          "ink": "#f6eedc",
          "quiet": "#d5c29c",
          "fill": "#c7aa6e",
          "spark": "#71b6fd",
          "on_spark": "#0d2339",
          "wall": "#4c3700",
          "on_wall": "#fbf3e1"
        }
      },
      "session": {
        "id": "01a2b933-df97-73df-89c9-35c4ba003857",
        "activity": "Watching",
        "activity_id": "01a2b933-df8e-7442-9121-f3539aaea4db",
        "title": "Yuru Camp 5",
        "start": "2026-12-18T18:15:00+00:00",
        "end": "2026-12-18T19:03:00+00:00",
        "seconds": 2880,
        "characters": 0,
        "lines": 0,
        "cards_mined": 0,
        "source": "telly",
        "source_key": "telly:2026-12-18T18:15:00.000Z",
        "edited": false,
        "deleted": false,
        "day": "2026-12-18",
        "counted": 2880,
        "speed": null
      }
    },
    {
      "id": "c9fe49ec9ace63b6",
      "title": "Summer Pockets",
      "other_names": [],
      "type": null,
      "activity": "Visual novels",
      "activity_id": "01a2b933-df8e-7442-9121-f35119418d09",
      "colour": 1,
      "seconds": 70620,
      "characters": 122000,
      "cards_mined": 36,
      "speed": 6219,
      "days": 12,
      "sessions": 12,
      "first_day": "2026-12-07",
      "last_day": "2026-12-18",
      "general": false,
      "status": null,
      "status_day": null,
      "length": null,
      "length_source": null,
      "left": null,
      "cover": null,
      "names": [
        {
          "id": "c9fe49ec9ace63b6",
          "title": "Summer Pockets",
          "activity": "Visual novels",
          "sources": [
            "gsm"
          ],
          "seconds": 70620,
          "characters": 122000
        }
      ],
      "facts": null,
      "suggestions": 0,
      "colours": {
        "light": {
          "ground": "#fdd6c5",
          "track": "#eab7a0",
          "ink": "#3e1b0a",
          "quiet": "#5e3b2c",
          "fill": "#854d33",
          "spark": "#63b0fd",
          "on_spark": "#0d2339",
          "wall": "#6f3e28",
          "on_wall": "#fef0ea"
        },
        "dark": {
          "ground": "#38190a",
          "track": "#593423",
          "ink": "#feeae1",
          "quiet": "#e4baa7",
          "fill": "#dc9d81",
          "spark": "#71b6fd",
          "on_spark": "#0d2339",
          "wall": "#5a2c15",
          "on_wall": "#fef0ea"
        }
      },
      "session": {
        "id": "01a2b933-df97-73df-89c9-35c3f73586b2",
        "activity": "Visual novels",
        "activity_id": "01a2b933-df8e-7442-9121-f35119418d09",
        "title": "Summer Pockets",
        "start": "2026-12-18T13:05:00+00:00",
        "end": "2026-12-18T14:00:00+00:00",
        "seconds": 3300,
        "characters": 9800,
        "lines": 326,
        "cards_mined": 3,
        "source": "gsm",
        "source_key": "gsm:2026-12-18T13:05:00.000Z",
        "edited": false,
        "deleted": false,
        "day": "2026-12-18",
        "counted": 3300,
        "speed": 10691
      }
    }
  ],
  "entries": [
    {
      "id": "01a2b933-df97-73df-89c9-35c2e93909b5",
      "activity": "Anki",
      "activity_id": "01a2b933-df8e-7442-9121-f35023ed058a",
      "title": "",
      "start": "2026-12-18T08:10:00+00:00",
      "end": "2026-12-18T08:35:00+00:00",
      "seconds": 1500,
      "characters": 0,
      "lines": 0,
      "cards_mined": 0,
      "source": "anki",
      "source_key": "anki:2026-12-18T08:10:00.000Z",
      "edited": false,
      "deleted": false,
      "counted": 1500,
      "title_id": null,
      "cover": null
    },
    {
      "id": "01a2b933-df97-73df-89c9-35c3f73586b2",
      "activity": "Visual novels",
      "activity_id": "01a2b933-df8e-7442-9121-f35119418d09",
      "title": "Summer Pockets",
      "start": "2026-12-18T13:05:00+00:00",
      "end": "2026-12-18T14:00:00+00:00",
      "seconds": 3300,
      "characters": 9800,
      "lines": 326,
      "cards_mined": 3,
      "source": "gsm",
      "source_key": "gsm:2026-12-18T13:05:00.000Z",
      "edited": false,
      "deleted": false,
      "counted": 3300,
      "title_id": "c9fe49ec9ace63b6",
      "cover": null
    },
    {
      "id": "01a2b933-df97-73df-89c9-35c4ba003857",
      "activity": "Watching",
      "activity_id": "01a2b933-df8e-7442-9121-f3539aaea4db",
      "title": "Yuru Camp 5",
      "start": "2026-12-18T18:15:00+00:00",
      "end": "2026-12-18T19:03:00+00:00",
      "seconds": 2880,
      "characters": 0,
      "lines": 0,
      "cards_mined": 0,
      "source": "telly",
      "source_key": "telly:2026-12-18T18:15:00.000Z",
      "edited": false,
      "deleted": false,
      "counted": 2880,
      "title_id": "f3a212263d195ce2",
      "cover": null
    }
  ],
  "timer": null,
  "milestones_new": [
    {
      "key": "hours:10",
      "name": "10 hours of Japanese",
      "day": "2026-12-11",
      "reached_at": "2026-12-11T21:09:00+00:00"
    },
    {
      "key": "streak:7",
      "name": "7 days in a row",
      "day": "2026-12-13",
      "reached_at": "2026-12-13T21:17:00+00:00"
    },
    {
      "key": "cards:1000",
      "name": "1,000 cards reviewed",
      "day": "2026-12-14",
      "reached_at": "2026-12-14T21:24:00+00:00"
    },
    {
      "key": "characters:100000",
      "name": "100,000 characters read",
      "day": "2026-12-16",
      "reached_at": "2026-12-16T21:24:00+00:00"
    }
  ],
  "achievements_new": []
}
```

| Field | Meaning |
|---|---|
| `day`, `now`, `ends_at` | Today, the time of this answer, and when the next day starts |
| `first_day` | The first day with anything in it, or `null` |
| `goal` | The daily minutes for all Japanese, or `null` if none is set. `left` is in minutes, rounded up |
| `week` | Monday until now. `target` and `left` are in minutes, and `percent` is rounded down. `a_day` is how many minutes on each remaining day reach the target, or `null` if only one day is left. All of them and `text` are `null` without a weekly goal. `same_point_last_week` is what last week had by this weekday and time. `pace` compares this week with earlier ones, as `{"kind": …, "text": …}`, or is `null`. [GOALS.md](GOALS.md#pace) lists the kinds |
| `text` | A sentence to show as it is, in `goal`, `week`, `week.pace` and `streak` |
| `streak` | Days in a row at the goal. Today joins once it is reached, and doesn't break the streak before that. `at_goal_last_30` includes today. Without a daily goal, a day with a minute counts in both. `goal_days_last_30` has only the days that had a goal: how many there were (`set`), and how many reached it (`reached`). To say “at goal”, use that one |
| `steps` | From how many seconds on a day has the second, third and fourth shade in the squares of a year. The same as in [`/stats/habits`](#get-statshabits). `null` while there is no time at all |
| `cards` | Different Anki cards answered |
| `characters` | Characters read, from every source |
| `cards_mined` | Cards made from what you read or watched. Not part of `cards`. A card that Telly finished on a note from more than a day before was there already, and isn't in here |
| `activities` | Time for each activity that has any, in the order pages show them. `colour` is a palette slot, 0 to 7 |
| `colours` | What a page about this day can wear: the [colours](#colours) of the first of `titles`, or Michi's own |
| `plans` | What the [goals with an end](#post-plans) ask for today, in `a_day` and `today`. It is part of the same day: it adds nothing to `goal`, and the streak doesn't look at it. Also a title whose length is reached, until it is marked as finished, and on that day |
| `titles` | What you are on: today's titles, the one that is running or was last first. Podcasts and study come after the others, unless they are running. On a day without any, the last one from the 14 days before, if it isn't finished, paused or dropped, and isn't a podcast or study. At most 8, and empty if there is none. Each is the title as in [`GET /titles/{id}`](#get-titlesid), without `rows`, and `session` is its last entry, with `day`, `counted` and `speed` |
| `entries` | Today's entries, oldest first. See [An entry](#an-entry). `counted` is the time each one adds to today, which is less than `seconds` if it overlaps another or runs over the start of a day. `title_id` is the title it is a part of, which can have another name after joining, and `cover` is the [cover](#covers-and-facts) of that title. Both are `null` for Anki and without a title |
| `timer` | The entry that is running, also with `title_id` and `cover`, or `null` |
| `milestones_new` | Milestones no page has shown yet, the first one first. See [`GET /milestones`](#get-milestones) |
| `achievements_new` | The same for achievements, with the fields of [`GET /achievements`](#get-achievements). `[]` while they are hidden |

### `GET /days/{day}`

One day with its entries. The fields are those of `/today`, and `sources` as in `/history`. `hours` has the hours with time in them: `hour` counts from the start of the day, and they add up to `seconds`.

`speed` is in characters an hour. The day has one for each kind of reading, and each entry its own, or `null`. [`GET /stats/speed`](#get-statsspeed) says what has a speed. `/today` leaves them out, apart from the ones in `titles`.

```sh
curl "$MICHI/api/v1/days/2026-12-17"
```

```json 200
{
  "day": "2026-12-17",
  "seconds": 7860,
  "goal": {
    "target": 120,
    "reached": true
  },
  "rest": false,
  "cards": 139,
  "characters": 10700,
  "cards_mined": 3,
  "activities": [
    {
      "id": "01a2b86e-f517-74a4-9f99-633753f51537",
      "name": "Visual novels",
      "colour": 1,
      "seconds": 6420
    },
    {
      "id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
      "name": "Watching",
      "colour": 3,
      "seconds": 1440
    }
  ],
  "sources": [
    "anki",
    "gsm",
    "telly"
  ],
  "hours": [
    {
      "hour": 14,
      "start": "2026-12-17T18:00:00+00:00",
      "seconds": 3600,
      "activities": [
        {
          "id": "01a2b86e-f517-74a4-9f99-633753f51537",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 3600
        }
      ]
    },
    {
      "hour": 15,
      "start": "2026-12-17T19:00:00+00:00",
      "seconds": 2820,
      "activities": [
        {
          "id": "01a2b86e-f517-74a4-9f99-633753f51537",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 2820
        }
      ]
    },
    {
      "hour": 17,
      "start": "2026-12-17T21:00:00+00:00",
      "seconds": 1440,
      "activities": [
        {
          "id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
          "name": "Watching",
          "colour": 3,
          "seconds": 1440
        }
      ]
    }
  ],
  "speed": [
    {
      "activity": "Visual novels",
      "activity_id": "01a2b86e-f517-74a4-9f99-633753f51537",
      "colour": 1,
      "seconds": 6420,
      "characters": 10700,
      "speed": 6000
    }
  ],
  "entries": [
    {
      "id": "01a2b86e-f522-745f-bdb7-cfcf2aa9f55b",
      "activity": "Visual novels",
      "activity_id": "01a2b86e-f517-74a4-9f99-633753f51537",
      "title": "Summer Pockets",
      "start": "2026-12-17T18:00:00+00:00",
      "end": "2026-12-17T19:47:00+00:00",
      "seconds": 6420,
      "characters": 10700,
      "lines": 356,
      "cards_mined": 3,
      "source": "gsm",
      "source_key": "gsm:2026-12-17T18:00:00.000Z",
      "edited": false,
      "deleted": false,
      "counted": 6420,
      "title_id": "c45684e2f1a6d1ce",
      "cover": null,
      "speed": 6000
    },
    {
      "id": "01a2b86e-f522-745f-bdb7-cfd01379b362",
      "activity": "Watching",
      "activity_id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
      "title": "Yuru Camp 3",
      "start": "2026-12-17T21:00:00+00:00",
      "end": "2026-12-17T21:24:00+00:00",
      "seconds": 1440,
      "characters": 0,
      "lines": 0,
      "cards_mined": 0,
      "source": "telly",
      "source_key": "telly:2026-12-17T21:00:00.000Z",
      "edited": false,
      "deleted": false,
      "counted": 1440,
      "title_id": "3d2537b76562f4a5",
      "cover": null,
      "speed": null
    }
  ]
}
```

### `GET /history`

One row for each day from `from` to `to`, both included, also for days with nothing. At most 400 days.

```sh
curl "$MICHI/api/v1/history?from=2026-12-06&to=2026-12-07"
```

```json 200
{
  "from": "2026-12-06",
  "to": "2026-12-07",
  "days": [
    {
      "day": "2026-12-06",
      "seconds": 0,
      "goal": {
        "target": 120,
        "reached": false
      },
      "rest": false,
      "cards": 0,
      "characters": 0,
      "cards_mined": 0,
      "activities": [],
      "sources": []
    },
    {
      "day": "2026-12-07",
      "seconds": 7260,
      "goal": {
        "target": 120,
        "reached": true
      },
      "rest": false,
      "cards": 129,
      "characters": 9700,
      "cards_mined": 3,
      "activities": [
        {
          "id": "01a2b86e-f517-74a4-9f99-633753f51537",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 5820
        },
        {
          "id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
          "name": "Watching",
          "colour": 3,
          "seconds": 1440
        }
      ],
      "sources": [
        "anki",
        "gsm",
        "telly"
      ]
    }
  ]
}
```

`goal` is the daily goal that applied on that day, or `null`. `sources` lists what the numbers came from.

### `GET /stats/summary`

| Parameter | Meaning |
|---|---|
| `range` | `day`, `week`, `month`, `year` or `all` |
| `anchor` | Any day in the period. Today if left out. `all` doesn't use it |
| `from`, `to` | The first and last day, in place of `range` and `anchor` |

```sh
curl "$MICHI/api/v1/stats/summary?range=week&anchor=2026-12-18"
```

```json 200
{
  "range": "week",
  "from": "2026-12-14",
  "to": "2026-12-20",
  "days": 5,
  "seconds": 38760,
  "cards": 690,
  "characters": 52000,
  "cards_mined": 15,
  "days_with_time": 5,
  "days_at_goal": 5,
  "goal_days": {
    "set": 5,
    "reached": 5
  },
  "average": {
    "seconds": 7752,
    "cards": 138,
    "characters": 10400
  },
  "best_day": {
    "day": "2026-12-17",
    "seconds": 7860
  },
  "activities": [
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd2d6708365",
      "name": "Anki",
      "colour": 0,
      "seconds": 1500
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd3407f4c69",
      "name": "Visual novels",
      "colour": 1,
      "seconds": 28620
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd58ae1c559",
      "name": "Watching",
      "colour": 3,
      "seconds": 8640
    }
  ],
  "titles": [
    {
      "activity": "Visual novels",
      "activity_id": "01a2b5bd-90f0-716d-9f66-bcd3407f4c69",
      "title": "Summer Pockets",
      "seconds": 28620,
      "characters": 52000,
      "cards_mined": 15,
      "last_day": "2026-12-18"
    },
    {
      "activity": "Watching",
      "activity_id": "01a2b5bd-90f0-716d-9f66-bcd58ae1c559",
      "title": "Yuru Camp 3",
      "seconds": 5760,
      "characters": 0,
      "cards_mined": 0,
      "last_day": "2026-12-17"
    },
    {
      "activity": "Watching",
      "activity_id": "01a2b5bd-90f0-716d-9f66-bcd58ae1c559",
      "title": "Yuru Camp 5",
      "seconds": 2880,
      "characters": 0,
      "cards_mined": 0,
      "last_day": "2026-12-18"
    },
    {
      "activity": "Anki",
      "activity_id": "01a2b5bd-90f0-716d-9f66-bcd2d6708365",
      "title": "",
      "seconds": 1500,
      "characters": 0,
      "cards_mined": 0,
      "last_day": "2026-12-18"
    }
  ],
  "titles_in_all": 4,
  "previous": {
    "from": "2026-12-07",
    "to": "2026-12-13",
    "seconds": 52080,
    "seconds_at_same_point": 35460,
    "cards": 924,
    "characters": 70000,
    "cards_mined": 21,
    "days_with_time": 7,
    "days_at_goal": 7
  }
}
```

| Field | Meaning |
|---|---|
| `from`, `to` | The whole period, also the part that hasn't come yet. For `all`, the first day with anything on it, and today |
| `days` | Days of the period so far, today included. `average` is the total divided by this, so days off count |
| `goal_days` | Of the days so far, how many had a daily goal (`set`), and how many of those reached it (`reached`). `days_at_goal` also counts days without a goal that have a minute, as a streak does |
| `best_day` | The day with the most time, or `null` |
| `titles` | What the time went into, the most time first, at most 50. Their `seconds` add up to the whole. `title` is empty for entries without one, such as Anki's. `last_day` is the last day of these with something of it. Characters without an entry, such as subtitles from Tidepool, have no title |
| `titles_in_all` | How many titles there are, also those that aren't shown |
| `previous` | The whole period before, or `null` for `all`. For `from` and `to`, as many days as they have |
| `previous.seconds_at_same_point` | What the period before had when it was as old as this one is now. Compare with this while a period is going on. `null` once it is over |

With `from` and `to`, `range` in the answer is `days`:

```sh
curl "$MICHI/api/v1/stats/summary?from=2026-12-16&to=2026-12-17"
```

```json 200
{
  "range": "days",
  "from": "2026-12-16",
  "to": "2026-12-17",
  "days": 2,
  "seconds": 15660,
  "cards": 277,
  "characters": 21300,
  "cards_mined": 6,
  "days_with_time": 2,
  "days_at_goal": 2,
  "goal_days": {
    "set": 2,
    "reached": 2
  },
  "average": {
    "seconds": 7830,
    "cards": 139,
    "characters": 10650
  },
  "best_day": {
    "day": "2026-12-17",
    "seconds": 7860
  },
  "activities": [
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd3407f4c69",
      "name": "Visual novels",
      "colour": 1,
      "seconds": 12780
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd58ae1c559",
      "name": "Watching",
      "colour": 3,
      "seconds": 2880
    }
  ],
  "titles": [
    {
      "activity": "Visual novels",
      "activity_id": "01a2b5bd-90f0-716d-9f66-bcd3407f4c69",
      "title": "Summer Pockets",
      "seconds": 12780,
      "characters": 21300,
      "cards_mined": 6,
      "last_day": "2026-12-17"
    },
    {
      "activity": "Watching",
      "activity_id": "01a2b5bd-90f0-716d-9f66-bcd58ae1c559",
      "title": "Yuru Camp 3",
      "seconds": 2880,
      "characters": 0,
      "cards_mined": 0,
      "last_day": "2026-12-17"
    }
  ],
  "titles_in_all": 2,
  "previous": {
    "from": "2026-12-14",
    "to": "2026-12-15",
    "seconds": 15420,
    "seconds_at_same_point": null,
    "cards": 273,
    "characters": 20900,
    "cards_mined": 6,
    "days_with_time": 2,
    "days_at_goal": 2
  }
}
```

### `GET /stats/series`

What the charts are drawn from: one row for each day, week or month from `from` to `to`, both included. At most 400 rows.

| Parameter | Meaning |
|---|---|
| `by` | `day`, `week` or `month`. `day` if left out |
| `from`, `to` | Any days. The first day with anything on it, and today, if left out |
| `titles` | How many titles to name, from 1 to 50. None if left out |

```sh
curl "$MICHI/api/v1/stats/series?by=week&from=2026-12-10&to=2026-12-20"
```

```json 200
{
  "by": "week",
  "from": "2026-12-10",
  "to": "2026-12-20",
  "rows": [
    {
      "from": "2026-12-10",
      "to": "2026-12-13",
      "seconds": 30120,
      "target": 960,
      "days_at_goal": 4,
      "rest_days": 0,
      "cards": 534,
      "characters": 40600,
      "cards_mined": 12,
      "known_cards": 813,
      "cards_reset": false,
      "activities": [
        {
          "id": "01a2b86e-f517-74a4-9f99-633753f51537",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 24360
        },
        {
          "id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
          "name": "Watching",
          "colour": 3,
          "seconds": 5760
        }
      ]
    },
    {
      "from": "2026-12-14",
      "to": "2026-12-20",
      "seconds": 38760,
      "target": 960,
      "days_at_goal": 5,
      "rest_days": 0,
      "cards": 690,
      "characters": 52000,
      "cards_mined": 15,
      "known_cards": 818,
      "cards_reset": false,
      "activities": [
        {
          "id": "01a2b86e-f517-74a4-9f99-6336745d0926",
          "name": "Anki",
          "colour": 0,
          "seconds": 1500
        },
        {
          "id": "01a2b86e-f517-74a4-9f99-633753f51537",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 28620
        },
        {
          "id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
          "name": "Watching",
          "colour": 3,
          "seconds": 8640
        }
      ]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `from`, `to` | The days of the row. The first and last one are cut to what was asked for, so the rows add up to it |
| `target` | The goal for a day, or for a whole week, in minutes, as it was at the end of the row. `null` if there was none, and for months |
| `known_cards` | Cards known at the end of the row. A day without reviews has the number of the day before. `null` before the first review, and for days to come |
| `cards_reset` | Whether on a day of the row at least a tenth of the cards you had studied were set back to new. That explains a fall in `known_cards` |

With `titles`, the answer also says what the time went into: the titles with the most time first, and for each row their seconds in the same order.

```sh
curl "$MICHI/api/v1/stats/series?by=week&from=2026-12-14&to=2026-12-20&titles=2"
```

```json 200
{
  "by": "week",
  "from": "2026-12-14",
  "to": "2026-12-20",
  "titles": [
    {
      "id": "c45684e2f1a6d1ce",
      "title": "Summer Pockets",
      "activity": "Visual novels",
      "activity_id": "01a2b86e-f517-74a4-9f99-633753f51537",
      "cover": null,
      "seconds": 28620,
      "characters": 52000,
      "cards_mined": 15
    },
    {
      "id": "3d2537b76562f4a5",
      "title": "Yuru Camp 3",
      "activity": "Watching",
      "activity_id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
      "cover": null,
      "seconds": 5760,
      "characters": 0,
      "cards_mined": 0
    }
  ],
  "titles_in_all": 3,
  "rows": [
    {
      "from": "2026-12-14",
      "to": "2026-12-20",
      "seconds": 38760,
      "target": 960,
      "days_at_goal": 5,
      "rest_days": 0,
      "cards": 690,
      "characters": 52000,
      "cards_mined": 15,
      "known_cards": 818,
      "cards_reset": false,
      "activities": [
        {
          "id": "01a2b86e-f517-74a4-9f99-6336745d0926",
          "name": "Anki",
          "colour": 0,
          "seconds": 1500
        },
        {
          "id": "01a2b86e-f517-74a4-9f99-633753f51537",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 28620
        },
        {
          "id": "01a2b86e-f518-7428-b872-c220fae3b9dc",
          "name": "Watching",
          "colour": 3,
          "seconds": 8640
        }
      ],
      "titles": [
        28620,
        5760
      ]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `titles` | Each title with its time, characters and mined cards in this stretch, and its `cover`, or `null`. `id` leads to [`GET /titles/{id}`](#get-titlesid) |
| `titles_in_all` | How many titles there are in this stretch, those not named here too |
| `rows[].titles` | Seconds of each of `titles` in this row. Time without a title, like most of Anki's, is only in `seconds` of the row |

### `GET /stats/speed`

How fast you read, in characters an hour. The parameters are those of [`/stats/series`](#get-statsseries), and so are the rows: `by`, `from` and `to`, with at most 400 rows.

```sh
curl "$MICHI/api/v1/stats/speed?by=week&from=2026-12-07&to=2026-12-20"
```

```json 200
{
  "by": "week",
  "from": "2026-12-07",
  "to": "2026-12-20",
  "trend_days": 91,
  "kinds": [
    {
      "activity": "Visual novels",
      "activity_id": "01a2b493-84b7-74b3-9736-99fd74c736c4",
      "colour": 1,
      "seconds": 70620,
      "characters": 122000,
      "speed": 6219,
      "faster": null,
      "rows": [
        {
          "from": "2026-12-07",
          "to": "2026-12-13",
          "seconds": 42000,
          "characters": 70000,
          "speed": 6000,
          "trend": 6000
        },
        {
          "from": "2026-12-14",
          "to": "2026-12-20",
          "seconds": 28620,
          "characters": 52000,
          "speed": 6541,
          "trend": 6219
        }
      ],
      "titles_in_all": 1,
      "titles": [
        {
          "title": "Summer Pockets",
          "title_id": "cac404fede9414d9",
          "cover": null,
          "seconds": 70620,
          "characters": 122000,
          "speed": 6219,
          "last_day": "2026-12-18"
        }
      ],
      "hours": []
    }
  ]
}
```

**Every speed is all characters over all of their time**, so a long evening weighs more than ten minutes. Don't average speeds: add up `characters` and `seconds`, and divide.

**What has a speed:** entries with both characters and time, such as those of GameSentenceMiner, LearnFromGames and Gromit Reader, or added by hand. Telly, and everything that counts as watching or listening, has none: subtitles come as fast as the show does. The time is the entry's own, without its pauses. It is the same if another entry covers a part of it, so `seconds` can differ from the other calls.

| Field | Meaning |
|---|---|
| `kinds` | One for each activity with reading in these days, the one with the most time first. They are never added up, since a page of a novel and a line of a game aren't read alike. Empty if nothing was read |
| `speed` | `null` with less than 10 minutes of reading in an entry or a day, or 30 minutes in a week, a month or a title. The one of a whole kind follows its rows |
| `trend` | The speed over the last `trend_days` days up to the end of the row, also from before `from`. 28 for days, 91 for weeks, 182 for months. `null` with less than an hour, and for days to come |
| `titles` | Those with a speed, the one read last first. At most 50, of `titles_in_all`. Entries without a title are left out. `title_id` and `cover` are those of the title it is a part of, as in [`GET /today`](#get-today) |
| `hours` | Hours on the clock where you were: 21 is from 21:00 to 22:00. The first one is the hour a day starts with. Only hours with an hour of reading from 3 days or more, and only if there are at least 3 of them. The characters of an entry are spread evenly over it |
| `faster` | Good news, or `null`: the last 4 weeks next to the same 4 weeks 13 weeks earlier, whatever `from` and `to` are. Only with 5 hours of reading on 5 days in both, and from 5%. A slower speed says nothing, because a harder book does that |

With `faster`, there is a sentence to show, and what it rests on:

```json
{
  "percent": 18,
  "text": "You read 18% faster than three months ago.",
  "now": { "from": "2026-11-21", "to": "2026-12-18", "seconds": 72000, "characters": 236000, "speed": 11800 },
  "before": { "from": "2026-08-22", "to": "2026-09-18", "seconds": 64800, "characters": 180000, "speed": 10000 }
}
```

### `GET /stats/habits`

When you study, the most there has been, and each day of a year.

| Field | |
|---|---|
| `from`, `to` | The days `when` and `bests` look at. Without them, everything until today |
| `year` | Such as `year=2026`: each day of that year as well, whatever `from` and `to` are |

```sh
curl "$MICHI/api/v1/stats/habits?from=2026-12-01&to=2026-12-31"
```

```json 200
{
  "from": "2026-12-01",
  "to": "2026-12-31",
  "when": null,
  "bests": {
    "session": {
      "id": "01a2b78a-7f2f-750d-b9e1-e952b1294859",
      "activity": "Visual novels",
      "activity_id": "01a2b78a-7f2a-7508-a57c-9237fb3454f4",
      "title": "Summer Pockets",
      "start": "2026-12-17T18:00:00+00:00",
      "end": "2026-12-17T19:47:00+00:00",
      "seconds": 6420,
      "characters": 10700,
      "lines": 356,
      "cards_mined": 3,
      "source": "gsm",
      "source_key": "gsm:2026-12-17T18:00:00.000Z",
      "edited": false,
      "deleted": false,
      "day": "2026-12-17",
      "counted": 6420,
      "title_id": "77c0c3a2486c17f6",
      "cover": null
    },
    "time": {
      "day": "2026-12-17",
      "seconds": 7860
    },
    "characters": {
      "day": "2026-12-17",
      "characters": 10700
    },
    "cards": {
      "day": "2026-12-18",
      "cards": 140
    },
    "week": null,
    "month": null
  }
}
```

**`when` needs 14 days with time**, and is `null` before that. With them, it looks like this:

```json
{
  "weekdays": [51, 51, 51, 51, 51, 50, 50],
  "steps": [180, 360, 720],
  "hours": [
    { "hour": 4, "seconds": [0, 0, 0, 0, 0, 0, 0], "days": [0, 0, 0, 0, 0, 0, 0] },
    { "hour": 5, "seconds": [0, 0, 0, 0, 900, 0, 0], "days": [0, 0, 0, 0, 1, 0, 0] }
  ]
}
```

| Field | Meaning |
|---|---|
| `hours` | All 24, from the one a day starts with. `hour` is the one on the clock where you were: 21 is from 21:00 to 22:00 |
| `seconds`, `days` | From Monday to Sunday: the time in that hour, and on how many days there was some. An hour after midnight stands with the evening before, so 1 on a Friday is the night to Saturday. All seconds add up to the time of these days |
| `weekdays` | How many Mondays, Tuesdays and so on there were, also those without any time, but none from before the log began. Divide `seconds` by it for an average |
| `steps` | Where the second, third and fourth of four shades can begin, in seconds of that average |

**`bests`** has the most there was, or `null`. The first one, if there are several.

| Field | Meaning | From at least |
|---|---|---|
| `session` | The entry with the most time, as in [`GET /days/{day}`](#get-daysday), with the `day` it began. `counted` is its time without what another entry has. A timer that is running isn't one yet | 7 entries |
| `time`, `characters`, `cards` | The day with the most of it | 7 days that had some |
| `week`, `month` | The one with the most time. Always whole, and it belongs to the day it begins on: a week from 29 December to 4 January is one of the old year | 3 that had some |

**`year`** has every day of that year until today, for a calendar of squares. In short:

```json
{
  "year": 2026,
  "first_year": 2025,
  "last_year": 2026,
  "steps": { "seconds": [1200, 2400, 4800], "characters": [2000, 4000, 8000], "cards": [50, 100, 200] },
  "days": [
    { "day": "2026-12-18", "seconds": 7800, "characters": 12400, "cards": 140, "at_goal": ["seconds"] }
  ]
}
```

| Field | Meaning |
|---|---|
| `first_year`, `last_year` | The years the log has |
| `steps` | Where the second, third and fourth of four shades can begin. Each is twice the one before, and they are chosen so that all four are used about as often. They come from the whole log, so a shade means the same in each year. `null` if the log has none of it |
| `at_goal` | Which goals for a day were reached: `seconds`, `characters`, `cards`. Only goals that this day had, and only those for all Japanese |

### `GET /stats/anki`

What Anki says about each day, week or month: how much was remembered, how long the reviews took, and where the cards stood at the end. The parameters are those of [`/stats/series`](#get-statsseries), and so are the rows: `by`, `from` and `to`, with at most 400 rows.

```sh
curl "$MICHI/api/v1/stats/anki?by=week&from=2026-12-07&to=2026-12-20"
```

```json 200
{
  "by": "week",
  "from": "2026-12-07",
  "to": "2026-12-20",
  "trend_days": 91,
  "answers": 2430,
  "cards": 1614,
  "seconds": 17280,
  "seconds_a_card": 10.7,
  "due": 1230,
  "remembered": 1086,
  "retention": 88,
  "characters": 122000,
  "cards_mined": 36,
  "mined_per_10000": 3.0,
  "text": "Of 100 cards that came back after a day or more, 88 were remembered right away.",
  "rows": [
    {
      "from": "2026-12-07",
      "to": "2026-12-13",
      "answers": 1400,
      "cards": 924,
      "seconds": 10080,
      "seconds_a_card": 10.9,
      "due": 700,
      "remembered": 616,
      "retention": 88,
      "characters": 70000,
      "cards_mined": 21,
      "mined_per_10000": 3.0,
      "retention_trend": 88,
      "mined_trend": 3.0,
      "known": 813,
      "new": 310,
      "learning": 9,
      "young": 240,
      "mature": 560,
      "suspended": null
    },
    {
      "from": "2026-12-14",
      "to": "2026-12-20",
      "answers": 1030,
      "cards": 690,
      "seconds": 7200,
      "seconds_a_card": 10.4,
      "due": 530,
      "remembered": 470,
      "retention": 89,
      "characters": 52000,
      "cards_mined": 15,
      "mined_per_10000": 2.9,
      "retention_trend": 88,
      "mined_trend": 3.0,
      "known": 818,
      "new": 298,
      "learning": 11,
      "young": 246,
      "mature": 571,
      "suspended": 164
    }
  ]
}
```

Decks that are left out are in none of these numbers. [INGEST.md](INGEST.md#a-deeper-look) has the rules.

| Field | Meaning |
|---|---|
| `answers`, `cards` | Answers given, and different cards answered on each day. `cards` is the same number as in the other calls |
| `seconds` | Time spent answering, with at most 5 minutes for one answer |
| `seconds_a_card` | `seconds` over `cards`. `null` with fewer than 20 cards |
| `due`, `remembered` | Answers to cards that came back after a day or more, and those that weren't Again. This is what Anki calls true retention |
| `retention` | Of 100 such cards, how many were remembered. `null` with fewer than 20 of them on a day, or 50 in anything longer. `text` says it as a sentence |
| `retention_trend` | The same over the last `trend_days` days up to the end of the row, also from before `from`: 28 for days, 91 for weeks, 182 for months. `null` with fewer than 100 |
| `new`, `learning`, `young`, `mature` | Where the cards that are in use now stood at the end of the row. A card is mature once it comes back after 21 days or more |
| `suspended` | Suspended cards. `null` before the first day Michi read the collection, because Anki doesn't keep since when |
| `known` | Known cards at the end of the row, as `known_cards` in `/stats/series` |
| `characters`, `cards_mined` | From GameSentenceMiner, LearnFromGames and LearnFromGames Desktop only, the apps that know both |
| `mined_per_10000` | Cards mined for every 10,000 of these characters. `null` with fewer than 5,000 characters on a day, or 10,000 in anything longer. `mined_trend` goes back as far as `retention_trend`, and needs 20,000 |

To put rows together, add up `due` and `remembered`, or `cards_mined` and `characters`, and divide. Don't average the shares.

### `GET /stats/words`

The words you met in what you read: how many were new, which titles brought them, and how many are on your cards. [INGEST.md](INGEST.md#words) says what a word is. The parameters are those of [`/stats/series`](#get-statsseries), and so are the rows: `by`, `from` and `to`, with at most 400 rows.

```sh
curl "$MICHI/api/v1/stats/words?by=week&from=2026-12-07&to=2026-12-20"
```

```json 200
{
  "by": "week",
  "from": "2026-12-07",
  "to": "2026-12-20",
  "counting": true,
  "since": "2026-12-08",
  "keeps_lines": false,
  "lines_kept": 0,
  "first_day": "2026-12-08",
  "last_day": "2026-12-16",
  "new_words": 131,
  "characters": 49000,
  "per_10000": 26.7,
  "rows": [
    {
      "from": "2026-12-07",
      "to": "2026-12-13",
      "new_words": 92,
      "characters": 24000,
      "per_10000": 38.3
    },
    {
      "from": "2026-12-14",
      "to": "2026-12-20",
      "new_words": 39,
      "characters": 25000,
      "per_10000": 15.6
    }
  ],
  "titles": [
    {
      "title": "Summer Pockets",
      "activity_id": "01a2b89f-5044-7003-a834-0bd047a6b8a4",
      "title_id": "b5117d5449545ffd",
      "cover": null,
      "new_words": 130,
      "characters": 45000,
      "per_10000": 28.9
    },
    {
      "title": "こころ",
      "activity_id": "01a2b89f-5044-7003-a834-0bd1faf007c7",
      "title_id": null,
      "cover": null,
      "new_words": 1,
      "characters": 4000,
      "per_10000": null
    }
  ],
  "titles_in_all": 2,
  "met": {
    "words": 131,
    "on_cards": 110,
    "known": 88,
    "of_100": {
      "on_cards": 84,
      "known": 67
    }
  },
  "to_learn": [
    {
      "id": 129,
      "word": "灯台",
      "times": 11,
      "titles": [
        "Summer Pockets",
        "こころ"
      ],
      "lines": 0
    },
    {
      "id": 130,
      "word": "面影",
      "times": 5,
      "titles": [
        "Summer Pockets",
        "こころ"
      ],
      "lines": 0
    }
  ],
  "to_learn_in_all": 2
}
```

| Field | |
|---|---|
| `counting` | Whether Michi has a dictionary. Without one it counts no words, and what is there stays |
| `since` | The day from which words were counted as lines came. What is from before came from a file |
| `keeps_lines`, `lines_kept` | Whether [the text of lines](#the-text-of-lines) is kept, and how many there are |
| `first_day`, `last_day` | The first and last day with text whose words were counted. `null` if there is none |
| `new_words` | Words whose first day is in these days. A word that was read earlier in another title isn't new |
| `characters` | Those of the lines whose words were counted. An app that sends only the length of its lines isn't in here, so this can be less than in `/stats/series` |
| `per_10000` | New words in 10,000 characters. `null` below 5,000 characters for a day, and below 10,000 for everything longer |
| `titles` | At most 50 of `titles_in_all`, the most new words first. A word belongs to the title it was first in, and on the same day to the one that has it more often. `title_id` is `null` if the title has no time in the log |
| `met` | **All words, whatever the days:** how many different ones, how many are on a card (`on_cards`), and how many of those are known, as with [known cards](INGEST.md#the-numbers-of-a-day). `of_100` counts a word each time it comes up. `null` below 100 different words or without any from Anki |
| `to_learn` | Also from all words: at most 30 of `to_learn_in_all` that are on no card and came 5 times or more, in 2 titles or more. `times` is how often in all, and the title with the most is first. Words only in hiragana aren't here, since かける can be 掛ける on a card. `lines` is in how many kept lines the word is, for [`/words/{id}/lines`](#get-wordsidlines) |

### `GET /kanji`

Every kanji of a list, by how well you know it, and those you have read that are on none of your cards. `by` is `grade` (the school grades, and the default), `jlpt` or `common` (by how often a kanji stands in newspapers). [INGEST.md](INGEST.md#kanji) says what counts and where the lists are from.

```sh
curl "$MICHI/api/v1/kanji?by=grade"
```

```json 200
{
  "read_at": "2026-12-18T19:52:10+00:00",
  "by": "grade",
  "joyo": {
    "kanji": 2136,
    "known": 3,
    "text": "You know 3 of the 2,136 jōyō kanji."
  },
  "in_anki": 6,
  "known": 4,
  "groups": [
    {
      "key": "grade1",
      "name": "Grade 1",
      "kanji": 80,
      "known": 1,
      "all": "一右雨円王音下火花貝学気休玉金九空月犬見五口校左三山四子糸字耳七車手十出女小上森人水正生青石赤先千川早草足村大男竹中虫町天田土二日入年白八百文本名木目夕立力林六",
      "levels": {
        "well_known": "青",
        "known": "",
        "studied": "",
        "new": "",
        "not_in_anki": "一右雨円王音下火花貝学気休玉金九空月犬見五口校左三山四子糸字耳七車手十出女小上森人水正生石赤先千川早草足村大男竹中虫町天田土二日入年白八百文本名木目夕立力林六"
      }
    },
    {
      "key": "grade2",
      "name": "Grade 2",
      "kanji": 160,
      "known": 1,
      "all": "引羽雲園遠黄何夏家科歌画会回海絵外角楽活間丸岩顔帰汽記弓牛魚京強教近兄形計元原言古戸午後語交光公工広考行高合国黒今才細作算姉市思止紙寺時自室社弱首秋週春書少場色食心新親図数星晴声西切雪線船前組走多太体台谷知地池茶昼朝長鳥直通弟店点電冬刀東当答頭同道読内南肉馬買売麦半番父風分聞米歩母方北妹毎万明鳴毛門夜野矢友曜用来理里話",
      "levels": {
        "well_known": "海",
        "known": "",
        "studied": "",
        "new": "",
        "not_in_anki": "引羽雲園遠黄何夏家科歌画会回絵外角楽活間丸岩顔帰汽記弓牛魚京強教近兄形計元原言古戸午後語交光公工広考行高合国黒今才細作算姉市思止紙寺時自室社弱首秋週春書少場色食心新親図数星晴声西切雪線船前組走多太体台谷知地池茶昼朝長鳥直通弟店点電冬刀東当答頭同道読内南肉馬買売麦半番父風分聞米歩母方北妹毎万明鳴毛門夜野矢友曜用来理里話"
      }
    },
    {
      "key": "grade3",
      "name": "Grade 3",
      "kanji": 200,
      "known": 0,
      "all": "悪安暗委意医育員飲院運泳駅央横屋温化荷界開階寒感漢館岸期起客宮急球究級去橋業局曲銀区苦具君係軽決血研県庫湖向幸港号根祭坂皿仕使始指死詩歯事持次式実写者主取守酒受州拾終習集住重宿所暑助勝商昭消章乗植深申真神身進世整昔全想相送息速族他打対待代第題炭短談着柱注丁帳調追定庭笛鉄転登都度島投湯等豆動童農波配倍箱畑発反板悲皮美鼻筆氷表病秒品負部服福物平返勉放味命面問役薬油有由遊予様洋羊葉陽落流旅両緑礼列練路和",
      "levels": {
        "well_known": "",
        "known": "",
        "studied": "岸",
        "new": "",
        "not_in_anki": "悪安暗委意医育員飲院運泳駅央横屋温化荷界開階寒感漢館期起客宮急球究級去橋業局曲銀区苦具君係軽決血研県庫湖向幸港号根祭坂皿仕使始指死詩歯事持次式実写者主取守酒受州拾終習集住重宿所暑助勝商昭消章乗植深申真神身進世整昔全想相送息速族他打対待代第題炭短談着柱注丁帳調追定庭笛鉄転登都度島投湯等豆動童農波配倍箱畑発反板悲皮美鼻筆氷表病秒品負部服福物平返勉放味命面問役薬油有由遊予様洋羊葉陽落流旅両緑礼列練路和"
      }
    },
    {
      "key": "grade4",
      "name": "Grade 4",
      "kanji": 202,
      "known": 0,
      "all": "愛案以位衣井茨印栄英塩岡沖億加果課貨芽賀改械害街各覚潟完官管観関願器岐希旗機季議求泣給挙漁競共協鏡極熊訓群軍郡径景芸欠結健建験固候功好康香佐差最菜材阪崎埼昨刷察札参散産残司氏試児滋治辞鹿失借種周祝順初唱松焼照省笑城信臣成清静席積折節説戦浅選然倉巣争側束続卒孫帯隊達単置仲兆低底的典伝徒努灯働徳特栃奈縄熱念敗梅博飯飛必媛標票不付夫富府阜副兵別変辺便包法望牧末満未民無約勇要養浴利梨陸料良量輪類令例冷連労老録",
      "levels": {
        "well_known": "",
        "known": "",
        "studied": "",
        "new": "",
        "not_in_anki": "愛案以位衣井茨印栄英塩岡沖億加果課貨芽賀改械害街各覚潟完官管観関願器岐希旗機季議求泣給挙漁競共協鏡極熊訓群軍郡径景芸欠結健建験固候功好康香佐差最菜材阪崎埼昨刷察札参散産残司氏試児滋治辞鹿失借種周祝順初唱松焼照省笑城信臣成清静席積折節説戦浅選然倉巣争側束続卒孫帯隊達単置仲兆低底的典伝徒努灯働徳特栃奈縄熱念敗梅博飯飛必媛標票不付夫富府阜副兵別変辺便包法望牧末満未民無約勇要養浴利梨陸料良量輪類令例冷連労老録"
      }
    },
    {
      "key": "grade5",
      "name": "Grade 5",
      "kanji": 193,
      "known": 0,
      "all": "圧囲易移因営永衛液益演往応仮価可河過解快格確額刊幹慣眼喜基寄紀規技義逆久救旧居許境興均禁句型経潔件検険減現限個故護効厚構耕航講鉱告混査再妻採災際在罪財桜殺雑賛酸史士師志支枝資飼似示識質舎謝授修術述準序招証象賞常情条状織職制勢性政精製税績責接設絶祖素総像増造則測属損態貸団断築貯張停提程適統堂導銅得毒独任燃能破判版犯比肥費非備評貧婦布武復複仏粉編弁保墓報豊暴貿防脈務夢迷綿輸余容率略留領歴",
      "levels": {
        "well_known": "",
        "known": "",
        "studied": "",
        "new": "航",
        "not_in_anki": "圧囲易移因営永衛液益演往応仮価可河過解快格確額刊幹慣眼喜基寄紀規技義逆久救旧居許境興均禁句型経潔件検険減現限個故護効厚構耕講鉱告混査再妻採災際在罪財桜殺雑賛酸史士師志支枝資飼似示識質舎謝授修術述準序招証象賞常情条状織職制勢性政精製税績責接設絶祖素総像増造則測属損態貸団断築貯張停提程適統堂導銅得毒独任燃能破判版犯比肥費非備評貧婦布武復複仏粉編弁保墓報豊暴貿防脈務夢迷綿輸余容率略留領歴"
      }
    },
    {
      "key": "grade6",
      "name": "Grade 6",
      "kanji": 191,
      "known": 0,
      "all": "異胃遺域宇映延沿恩我灰拡閣革割株巻干看簡危揮机貴疑吸供胸郷勤筋敬系警劇激穴券憲権絹厳源呼己誤后孝皇紅鋼降刻穀骨困砂座済裁策冊蚕姿私至視詞誌磁射捨尺若樹収宗就衆従縦縮熟純処署諸除傷将承障蒸針仁垂推寸盛聖誠舌宣専泉洗染銭善創奏層操窓装臓蔵存尊退宅担探誕暖段値宙忠著庁潮腸頂賃痛敵展党糖討届難乳認納脳派俳拝背肺班晩否批秘俵腹奮並閉陛片補暮宝訪亡忘棒枚幕密盟模訳優郵預幼欲翌乱卵覧裏律臨朗論",
      "levels": {
        "well_known": "",
        "known": "",
        "studied": "",
        "new": "",
        "not_in_anki": "異胃遺域宇映延沿恩我灰拡閣革割株巻干看簡危揮机貴疑吸供胸郷勤筋敬系警劇激穴券憲権絹厳源呼己誤后孝皇紅鋼降刻穀骨困砂座済裁策冊蚕姿私至視詞誌磁射捨尺若樹収宗就衆従縦縮熟純処署諸除傷将承障蒸針仁垂推寸盛聖誠舌宣専泉洗染銭善創奏層操窓装臓蔵存尊退宅担探誕暖段値宙忠著庁潮腸頂賃痛敵展党糖討届難乳認納脳派俳拝背肺班晩否批秘俵腹奮並閉陛片補暮宝訪亡忘棒枚幕密盟模訳優郵預幼欲翌乱卵覧裏律臨朗論"
      }
    },
    {
      "key": "secondary",
      "name": "Secondary School",
      "kanji": 1110,
      "known": 1,
      "all": "亜哀挨握扱宛闇依偉威尉慰椅為畏維緯萎違壱逸稲芋咽姻淫陰隠韻臼渦唄浦餌影詠鋭疫悦謁越閲宴怨援炎煙猿縁艶鉛汚凹奥押旺欧殴翁憶臆乙俺卸穏佳嫁寡暇架禍稼箇苛華菓蚊牙雅餓介塊壊怪悔懐戒拐皆劾崖慨概涯蓋該骸垣柿嚇核殻獲穫較郭隔岳顎掛喝括渇滑葛褐轄且釜鎌刈瓦乾冠勘勧喚堪寛患憾換敢棺款歓汗環甘監緩缶肝艦貫還鑑閑陥韓含玩頑企伎奇幾忌既棋棄畿祈軌輝飢騎鬼亀偽儀宜戯擬欺犠菊吉喫詰却脚虐丘及朽窮糾巨拒拠虚距享凶叫峡恐恭挟況狂狭矯脅響驚仰凝暁僅巾錦斤琴緊菌襟謹吟駆駒愚虞偶遇隅串屈掘窟靴繰桑勲薫傾刑啓契恵慶憩掲携渓稽継茎蛍詣鶏迎鯨撃隙桁傑倹兼剣圏堅嫌懸拳献肩謙賢軒遣鍵顕幻弦玄舷孤弧枯股虎誇雇顧鼓互呉娯御悟碁乞侯勾喉坑孔巧恒慌抗拘控攻更梗江洪溝甲硬稿絞綱肯荒衡貢購郊酵項剛拷豪克酷獄腰込頃墾婚恨懇昆痕紺魂唆沙詐鎖挫債催塞宰彩栽歳采砕斎載剤咲削搾柵索錯拶撮擦傘惨桟斬暫伺刺嗣施旨祉紫肢脂諮賜雌侍慈璽軸執嫉湿漆疾芝赦斜煮遮蛇邪爵酌釈寂朱殊狩珠腫趣儒呪寿需囚愁秀臭舟襲蹴酬醜充柔汁渋獣銃叔淑粛塾俊瞬准循旬殉潤盾巡遵庶緒叙徐償匠升召奨宵尚床彰抄掌昇晶沼渉焦症硝礁祥称粧紹肖衝訟詔詳鐘丈冗剰壌嬢浄畳譲醸錠嘱飾拭殖触辱尻伸侵唇娠寝審慎振浸紳芯薪診辛震刃尋甚尽腎迅陣須酢吹帥炊睡粋衰遂酔随髄崇枢据杉裾澄瀬畝是凄姓征牲誓請逝醒斉隻惜戚斥析籍脊跡拙摂窃仙占扇栓潜煎旋繊羨腺薦詮践遷鮮漸禅繕膳塑措曽狙疎礎租粗訴阻遡僧双喪壮爽捜掃挿曹槽燥痩荘葬藻遭霜騒憎贈促即捉俗賊袖遜汰唾堕妥惰駄堆耐怠戴替泰滞胎袋逮滝卓択拓沢濯託濁諾但奪脱棚誰丹嘆旦淡端綻胆鍛壇弾恥痴稚致遅畜蓄逐秩窒嫡抽衷酎鋳駐弔彫徴懲挑眺聴超跳勅捗朕沈珍鎮陳津墜椎塚漬潰坪爪釣鶴亭偵貞呈堤帝廷抵締艇訂諦逓邸泥摘滴溺哲徹撤迭添貼殿吐塗妬斗渡賭途奴怒倒凍唐塔悼搭桃棟盗痘筒到藤謄踏逃透陶騰闘憧洞瞳胴峠匿督篤凸突屯豚頓曇鈍那謎鍋軟尼弐匂虹如尿妊忍寧猫捻粘悩濃把覇婆罵廃排杯輩培媒賠陪伯拍泊舶薄迫漠爆縛箸肌鉢髪伐罰抜閥伴帆搬斑氾汎畔繁般藩販範煩頒盤蛮卑妃彼扉披泌疲碑罷被避尾微眉匹膝肘姫漂描苗浜賓頻敏瓶怖扶敷普浮符腐膚譜賦赴附侮舞封伏幅覆払沸噴墳憤紛雰丙併塀幣弊柄蔽壁癖蔑偏遍舗捕穂募慕簿倣俸奉峰崩抱泡砲縫胞芳蜂褒邦飽乏傍剖坊妨帽忙房某冒紡肪膨謀貌僕墨撲朴睦勃没堀奔翻凡盆摩磨魔麻埋昧膜枕又抹繭慢漫魅岬蜜妙眠矛霧婿娘冥銘滅免麺茂妄猛盲網耗黙餅戻紋冶弥厄躍柳愉癒諭唯幽悠憂湧猶裕誘雄融与誉妖庸揚揺擁溶窯謡踊抑沃翼羅裸頼雷絡酪嵐欄濫藍吏履璃痢離硫粒隆竜侶慮虜了僚寮涼猟療瞭糧陵倫厘隣瑠塁涙累励鈴隷零霊麗齢暦劣烈裂廉恋錬呂炉賂露廊弄楼浪漏郎麓賄脇惑枠湾腕丼傲刹哺喩嗅嘲毀彙恣惧慄憬拉摯曖楷鬱璧瘍箋籠緻羞訃諧貪踪辣錮填頬叱剥",
      "levels": {
        "well_known": "",
        "known": "賊",
        "studied": "",
        "new": "",
        "not_in_anki": "亜哀挨握扱宛闇依偉威尉慰椅為畏維緯萎違壱逸稲芋咽姻淫陰隠韻臼渦唄浦餌影詠鋭疫悦謁越閲宴怨援炎煙猿縁艶鉛汚凹奥押旺欧殴翁憶臆乙俺卸穏佳嫁寡暇架禍稼箇苛華菓蚊牙雅餓介塊壊怪悔懐戒拐皆劾崖慨概涯蓋該骸垣柿嚇核殻獲穫較郭隔岳顎掛喝括渇滑葛褐轄且釜鎌刈瓦乾冠勘勧喚堪寛患憾換敢棺款歓汗環甘監緩缶肝艦貫還鑑閑陥韓含玩頑企伎奇幾忌既棋棄畿祈軌輝飢騎鬼亀偽儀宜戯擬欺犠菊吉喫詰却脚虐丘及朽窮糾巨拒拠虚距享凶叫峡恐恭挟況狂狭矯脅響驚仰凝暁僅巾錦斤琴緊菌襟謹吟駆駒愚虞偶遇隅串屈掘窟靴繰桑勲薫傾刑啓契恵慶憩掲携渓稽継茎蛍詣鶏迎鯨撃隙桁傑倹兼剣圏堅嫌懸拳献肩謙賢軒遣鍵顕幻弦玄舷孤弧枯股虎誇雇顧鼓互呉娯御悟碁乞侯勾喉坑孔巧恒慌抗拘控攻更梗江洪溝甲硬稿絞綱肯荒衡貢購郊酵項剛拷豪克酷獄腰込頃墾婚恨懇昆痕紺魂唆沙詐鎖挫債催塞宰彩栽歳采砕斎載剤咲削搾柵索錯拶撮擦傘惨桟斬暫伺刺嗣施旨祉紫肢脂諮賜雌侍慈璽軸執嫉湿漆疾芝赦斜煮遮蛇邪爵酌釈寂朱殊狩珠腫趣儒呪寿需囚愁秀臭舟襲蹴酬醜充柔汁渋獣銃叔淑粛塾俊瞬准循旬殉潤盾巡遵庶緒叙徐償匠升召奨宵尚床彰抄掌昇晶沼渉焦症硝礁祥称粧紹肖衝訟詔詳鐘丈冗剰壌嬢浄畳譲醸錠嘱飾拭殖触辱尻伸侵唇娠寝審慎振浸紳芯薪診辛震刃尋甚尽腎迅陣須酢吹帥炊睡粋衰遂酔随髄崇枢据杉裾澄瀬畝是凄姓征牲誓請逝醒斉隻惜戚斥析籍脊跡拙摂窃仙占扇栓潜煎旋繊羨腺薦詮践遷鮮漸禅繕膳塑措曽狙疎礎租粗訴阻遡僧双喪壮爽捜掃挿曹槽燥痩荘葬藻遭霜騒憎贈促即捉俗袖遜汰唾堕妥惰駄堆耐怠戴替泰滞胎袋逮滝卓択拓沢濯託濁諾但奪脱棚誰丹嘆旦淡端綻胆鍛壇弾恥痴稚致遅畜蓄逐秩窒嫡抽衷酎鋳駐弔彫徴懲挑眺聴超跳勅捗朕沈珍鎮陳津墜椎塚漬潰坪爪釣鶴亭偵貞呈堤帝廷抵締艇訂諦逓邸泥摘滴溺哲徹撤迭添貼殿吐塗妬斗渡賭途奴怒倒凍唐塔悼搭桃棟盗痘筒到藤謄踏逃透陶騰闘憧洞瞳胴峠匿督篤凸突屯豚頓曇鈍那謎鍋軟尼弐匂虹如尿妊忍寧猫捻粘悩濃把覇婆罵廃排杯輩培媒賠陪伯拍泊舶薄迫漠爆縛箸肌鉢髪伐罰抜閥伴帆搬斑氾汎畔繁般藩販範煩頒盤蛮卑妃彼扉披泌疲碑罷被避尾微眉匹膝肘姫漂描苗浜賓頻敏瓶怖扶敷普浮符腐膚譜賦赴附侮舞封伏幅覆払沸噴墳憤紛雰丙併塀幣弊柄蔽壁癖蔑偏遍舗捕穂募慕簿倣俸奉峰崩抱泡砲縫胞芳蜂褒邦飽乏傍剖坊妨帽忙房某冒紡肪膨謀貌僕墨撲朴睦勃没堀奔翻凡盆摩磨魔麻埋昧膜枕又抹繭慢漫魅岬蜜妙眠矛霧婿娘冥銘滅免麺茂妄猛盲網耗黙餅戻紋冶弥厄躍柳愉癒諭唯幽悠憂湧猶裕誘雄融与誉妖庸揚揺擁溶窯謡踊抑沃翼羅裸頼雷絡酪嵐欄濫藍吏履璃痢離硫粒隆竜侶慮虜了僚寮涼猟療瞭糧陵倫厘隣瑠塁涙累励鈴隷零霊麗齢暦劣烈裂廉恋錬呂炉賂露廊弄楼浪漏郎麓賄脇惑枠湾腕丼傲刹哺喩嗅嘲毀彙恣惧慄憬拉摯曖楷鬱璧瘍箋籠緻羞訃諧貪踪辣錮填頬叱剥"
      }
    },
    {
      "key": "rest",
      "name": "Not Jōyō",
      "kanji": 1,
      "known": 1,
      "all": "嘘",
      "levels": {
        "well_known": "",
        "known": "嘘",
        "studied": "",
        "new": "",
        "not_in_anki": ""
      }
    }
  ],
  "read": {
    "first_day": "2026-12-08",
    "last_day": "2026-12-16",
    "kanji": 4,
    "not_in_anki": [
      {
        "kanji": "灯",
        "times": 15,
        "titles": [
          "Summer Pockets",
          "こころ"
        ]
      },
      {
        "kanji": "面",
        "times": 5,
        "titles": [
          "こころ"
        ]
      }
    ],
    "not_in_anki_in_all": 2
  }
}
```

| Field | Meaning |
|---|---|
| `read_at` | When Michi last read a collection of Anki that had changed |
| `joyo` | How many of the jōyō kanji you know. `text` says it as a sentence, and is `null` while there are no words from Anki |
| `in_anki`, `known` | Different kanji in the words on your cards, and those of them that you know, jōyō or not |
| `groups` | In the order of the list. The last one, `rest`, has the kanji of your cards that are in none of the others. It isn't there if that is none |
| `kanji`, `known` | How many the group has, and how many of those you know |
| `all` | The kanji of the group, in the order of the list: as taught at school, or the most common first |
| `levels` | The same kanji again, each in one of five: `well_known` (known, and the card comes back after 21 days or more), `known`, `studied` (and not known now), `new` (on a card that wasn't studied yet) and `not_in_anki` |
| `read` | From the lines that apps have sent since `first_day`. `kanji` is how many different ones. `not_in_anki` are at most 100 of `not_in_anki_in_all` that were read 3 times or more and are on no card, the most read first |

**Show the credit where you show a group:** the grades and `common` are from [KANJIDIC2](https://www.edrdg.org/wiki/index.php/KANJIDIC_Project) (EDRDG, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)), and `jlpt` is by Jonathan Waller (tanos.co.uk, CC BY).

### `GET /kanji/{kanji}`

One kanji, with your words that have it, since when you know it, and where you have read it. The kanji stands in the address as it is, or as UTF-8 with `%`.

```sh
curl "$MICHI/api/v1/kanji/%E6%B5%B7"
```

```json 200
{
  "kanji": "海",
  "level": "well_known",
  "known_since": "2026-11-03",
  "first_known": "2026-10-02",
  "grade": "Grade 2",
  "jlpt": "N4",
  "common": 200,
  "words": [
    {
      "word": "海",
      "level": "well_known"
    },
    {
      "word": "海賊",
      "level": "known"
    },
    {
      "word": "海岸",
      "level": "studied"
    },
    {
      "word": "航海",
      "level": "new"
    }
  ],
  "words_in_all": 4,
  "read": {
    "times": 17,
    "first_day": "2026-12-08",
    "last_day": "2026-12-16",
    "titles": [
      {
        "title": "Summer Pockets",
        "activity_id": "01a2b83c-fb96-733f-94da-e7922fc3f6b2",
        "title_id": "3fa749590d0d39fd",
        "cover": null,
        "times": 14
      },
      {
        "title": "こころ",
        "activity_id": "01a2b83c-fb96-733f-94da-e79348408505",
        "title_id": null,
        "cover": null,
        "times": 3
      }
    ]
  }
}
```

| Field | Meaning |
|---|---|
| `level` | As in [`/kanji`](#get-kanji) |
| `known_since`, `first_known` | Since when you have known it without a break, and the first day you did. `known_since` is `null` if you don't now |
| `grade`, `jlpt` | The name of its group, or `null` |
| `common` | 1 for the most common one, up to 2,501, or `null` |
| `words` | At most 100 of `words_in_all`, the best known first |
| `read` | How often it was in what you read, by title. `title_id` is `null` if the title has no time in the log. `read` is `null` if it never was |

400 if it isn't one kanji. One that is on no list and no card is an answer with `not_in_anki`.

### `GET /stats/kanji`

How many kanji you knew at the end of each day, week or month. The parameters are those of [`/stats/series`](#get-statsseries), and so are the rows: `by`, `from` and `to`, with at most 400 rows.

```sh
curl "$MICHI/api/v1/stats/kanji?by=month&from=2026-09-01&to=2026-12-18"
```

```json 200
{
  "by": "month",
  "from": "2026-09-01",
  "to": "2026-12-18",
  "joyo_in_all": 2136,
  "rows": [
    {
      "from": "2026-09-01",
      "to": "2026-09-30",
      "known": null,
      "joyo": null,
      "cards_reset": false
    },
    {
      "from": "2026-10-01",
      "to": "2026-10-31",
      "known": 0,
      "joyo": 0,
      "cards_reset": false
    },
    {
      "from": "2026-11-01",
      "to": "2026-11-30",
      "known": 2,
      "joyo": 2,
      "cards_reset": false
    },
    {
      "from": "2026-12-01",
      "to": "2026-12-18",
      "known": 4,
      "joyo": 3,
      "cards_reset": false
    }
  ]
}
```

`joyo` counts the jōyō kanji, of which there are `joyo_in_all`, and `known` all of them. Both are `null` before the first one was known, and for days still to come. They go by the same rule as [known cards](INGEST.md#known-cards), so a card that is deleted later is gone from earlier days too. `cards_reset` is as in [`/stats/series`](#get-statsseries).

### `GET /anki/coming`

How many cards come back on which day, from the due dates in the collection.

```sh
curl "$MICHI/api/v1/anki/coming"
```

```json 200
{
  "read_at": "2026-12-18T19:52:10+00:00",
  "today": "2026-12-18",
  "ready": 42,
  "next_7_days": 115,
  "next_30_days": 141,
  "days": [
    {
      "day": "2026-12-19",
      "cards": 74
    },
    {
      "day": "2026-12-20",
      "cards": 0
    },
    {
      "day": "2026-12-21",
      "cards": 0
    },
    {
      "day": "2026-12-22",
      "cards": 41
    },
    {
      "day": "2026-12-23",
      "cards": 0
    },
    {
      "day": "2026-12-24",
      "cards": 0
    },
    {
      "day": "2026-12-25",
      "cards": 0
    },
    {
      "day": "2026-12-26",
      "cards": 0
    },
    {
      "day": "2026-12-27",
      "cards": 0
    },
    {
      "day": "2026-12-28",
      "cards": 0
    },
    {
      "day": "2026-12-29",
      "cards": 0
    },
    {
      "day": "2026-12-30",
      "cards": 0
    },
    {
      "day": "2026-12-31",
      "cards": 0
    },
    {
      "day": "2027-01-01",
      "cards": 0
    },
    {
      "day": "2027-01-02",
      "cards": 0
    },
    {
      "day": "2027-01-03",
      "cards": 0
    },
    {
      "day": "2027-01-04",
      "cards": 0
    },
    {
      "day": "2027-01-05",
      "cards": 0
    },
    {
      "day": "2027-01-06",
      "cards": 0
    },
    {
      "day": "2027-01-07",
      "cards": 0
    },
    {
      "day": "2027-01-08",
      "cards": 0
    },
    {
      "day": "2027-01-09",
      "cards": 26
    },
    {
      "day": "2027-01-10",
      "cards": 0
    },
    {
      "day": "2027-01-11",
      "cards": 0
    },
    {
      "day": "2027-01-12",
      "cards": 0
    },
    {
      "day": "2027-01-13",
      "cards": 0
    },
    {
      "day": "2027-01-14",
      "cards": 0
    },
    {
      "day": "2027-01-15",
      "cards": 0
    },
    {
      "day": "2027-01-16",
      "cards": 0
    },
    {
      "day": "2027-01-17",
      "cards": 0
    }
  ]
}
```

`ready` are the cards that can be reviewed now: those of today, and those from earlier days. The other numbers begin tomorrow. It is what the due dates say today. Usually it will be more by then, because a card that is answered comes back as well, and new cards aren't in it. `read_at` is when Michi last read a collection that had changed, or `null` if it never has.

### `GET /anki/cards`

The cards that are in Anki now, and where they are from.

```sh
curl "$MICHI/api/v1/anki/cards"
```

```json 200
{
  "read_at": "2026-12-18T19:52:10+00:00",
  "cards": {
    "all": 1290,
    "new": 298,
    "learning": 11,
    "young": 246,
    "mature": 571,
    "suspended": 164
  },
  "known": 818,
  "decks": [
    {
      "name": "Japanese::Mining",
      "cards": 1290,
      "known": 818
    }
  ],
  "titles": [
    {
      "title": "Summer Pockets",
      "title_id": "4f617fb737059e56",
      "cover": null,
      "activity_id": "01a2b78c-0309-74a1-93dd-709373d5f977",
      "cards": 210,
      "known": 131
    },
    {
      "title": "Yuru Camp",
      "title_id": null,
      "cover": null,
      "activity_id": null,
      "cards": 24,
      "known": 20
    }
  ],
  "mined": [
    {
      "month": "2026-11",
      "cards": 60,
      "known": 41,
      "studied": 17,
      "new": 0,
      "suspended": 2
    },
    {
      "month": "2026-12",
      "cards": 33,
      "known": 9,
      "studied": 6,
      "new": 18,
      "suspended": 0
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `cards` | All cards in the decks that count, by where they stand. `null` if the collection hasn't been read yet |
| `decks` | Each deck with cards, without those that are left out. A deck inside another one has its own cards only |
| `titles` | From the tags that GameSentenceMiner, LearnFromGames and Telly put on a card. `title_id`, `activity_id` and `cover` are those of the title in the log, or `null` if none or several fit. Cards without such a tag are in no title |
| `mined` | Cards made one at a time or by Yomine, by the month they were made, and what has become of them: `known`, `studied` but not known, `new` (not studied yet) and `suspended`. A deck that was imported isn't in here |

## Titles

A title is what the entries with its name and activity have in common. Nothing has to be added first: a new novel is there with its first entry. The episodes of a show are one title, “Yuru Camp” for “Yuru Camp, episode 5”. Entries without a title and those of Anki are in none.

What you say about a title is kept next to the log. **No entry is ever changed by the calls here.**

### `GET /titles`

All of them, the one you were at last first. There is nothing to filter by: a device has them all and can sort and search itself. What you read then stays out of addresses, which end up in logs.

```sh
curl "$MICHI/api/v1/titles"
```

```json 200
{
  "titles": [
    {
      "id": "0840cc6b44b3dfca",
      "title": "Summer Pockets",
      "other_names": [],
      "type": null,
      "activity": "Visual novels",
      "activity_id": "01a2baaf-893e-769e-b7bf-9d2cbe334d80",
      "colour": 1,
      "seconds": 70620,
      "characters": 122000,
      "cards_mined": 36,
      "speed": 6219,
      "days": 12,
      "sessions": 12,
      "first_day": "2026-12-07",
      "last_day": "2026-12-18",
      "general": false,
      "status": null,
      "status_day": null,
      "length": null,
      "length_source": null,
      "left": null,
      "cover": null,
      "names": [
        {
          "id": "0840cc6b44b3dfca",
          "title": "Summer Pockets",
          "activity": "Visual novels",
          "sources": [
            "gsm"
          ],
          "seconds": 70620,
          "characters": 122000
        }
      ]
    },
    {
      "id": "4364ff71847b2967",
      "title": "Yuru Camp 5",
      "other_names": [],
      "type": null,
      "activity": "Watching",
      "activity_id": "01a2baaf-893e-769e-b7bf-9d2e3324a62c",
      "colour": 3,
      "seconds": 2880,
      "characters": 0,
      "cards_mined": 0,
      "speed": null,
      "days": 1,
      "sessions": 1,
      "first_day": "2026-12-18",
      "last_day": "2026-12-18",
      "general": false,
      "status": null,
      "status_day": null,
      "length": null,
      "length_source": null,
      "left": null,
      "cover": null,
      "names": [
        {
          "id": "4364ff71847b2967",
          "title": "Yuru Camp 5",
          "activity": "Watching",
          "sources": [
            "telly"
          ],
          "seconds": 2880,
          "characters": 0
        }
      ]
    },
    {
      "id": "51d7b023eaf1194d",
      "title": "Yuru Camp 3",
      "other_names": [],
      "type": null,
      "activity": "Watching",
      "activity_id": "01a2baaf-893e-769e-b7bf-9d2e3324a62c",
      "colour": 3,
      "seconds": 15840,
      "characters": 0,
      "cards_mined": 0,
      "speed": null,
      "days": 11,
      "sessions": 11,
      "first_day": "2026-12-07",
      "last_day": "2026-12-17",
      "general": false,
      "status": null,
      "status_day": null,
      "length": null,
      "length_source": null,
      "left": null,
      "cover": null,
      "names": [
        {
          "id": "51d7b023eaf1194d",
          "title": "Yuru Camp 3",
          "activity": "Watching",
          "sources": [
            "telly"
          ],
          "seconds": 15840,
          "characters": 0
        }
      ]
    }
  ],
  "only_cards": []
}
```

| Field | Meaning |
|---|---|
| `id` | For the other calls. It stays the same as long as the entries keep their title and activity |
| `other_names` | What it is called elsewhere, in Japanese, rōmaji and English, to search in. Without `title` itself |
| `type` | “Visual novel”, “Anime”, “Book” and so on, from its [facts](#facts), or `null` |
| `seconds` | The time that counts, each minute once, as in [`/stats/summary`](#get-statssummary) |
| `characters`, `cards_mined` | Read in it, and cards made from it |
| `speed` | Characters an hour, or `null` with less than 30 minutes of reading, and for what is watched or listened to. [`GET /stats/speed`](#get-statsspeed) has the rules |
| `days`, `sessions` | Days with something of it, and entries |
| `first_day`, `last_day` | The first and the last of those days |
| `general` | Whether it is no title, but a site, an app or a kind of thing: “Netflix”, “Manga”, and what is studied with. The shelf has those last. Never with a `cover` |
| `status`, `status_day` | `reading` (also for what is watched), `finished`, `paused` or `dropped`, and the day of that. `null` if you haven’t said |
| `length` | Characters in the whole of it: as you typed it in or else, for what is read, as the source of its [facts](#covers-and-facts) has counted them. `null` if nobody knows |
| `length_source` | Who counted `length`, to credit as with a cover. `null` if you typed it in, or if there is none |
| `left` | What is left, or `null`: without a `length`, without characters, and once it is finished or dropped |
| `left.percent` | How much of the length is read, rounded down |
| `left.seconds`, `left.speed` | How long the rest takes at your own speed: the one in this title or, with too little reading for that, the one of the last 4 weeks in its activity. `null` without either |
| `left.text` | The same as a sentence to show |
| `names` | The names that are joined in it, its own first, with the apps each one comes from |
| `plan` | Only for one title: its [goal with an end](#post-plans), or `null` without one or once it is reached |
| `cover` | Its [cover](#covers-and-facts), or `null` |

`only_cards` has the titles that only have Anki cards, with the same fields: no time, no characters, and nothing you have said about them, such as a status, a goal or a cover you chose. They are on no list and in no count, here or in any other answer. Offer them in a search. They move to `titles` with their first minutes or characters.

### `GET /titles/{id}`

One title over time: everything from the list, its [facts](#covers-and-facts), its [colours](#colours), how many `suggestions` wait for you, and one row for each day, week or month. The ID of a joined name leads to the title it is in.

| Parameter | Meaning |
|---|---|
| `from`, `to` | Any days. The first and last day of the title, if left out |
| `by` | `day`, `week` or `month`. If left out, days for up to 93 days, weeks for up to 800, then months. At most 400 rows |

```sh
curl "$MICHI/api/v1/titles/$TITLE?by=week"
```

```json 200
{
  "id": "9be495aeeb5288ac",
  "title": "Summer Pockets",
  "other_names": [],
  "type": null,
  "activity": "Visual novels",
  "activity_id": "01a2c054-2202-7282-bdbe-739264593d3d",
  "colour": 1,
  "seconds": 70620,
  "characters": 122000,
  "cards_mined": 36,
  "speed": 6219,
  "days": 12,
  "sessions": 12,
  "first_day": "2026-12-07",
  "last_day": "2026-12-18",
  "general": false,
  "status": null,
  "status_day": null,
  "length": null,
  "length_source": null,
  "left": null,
  "cover": null,
  "names": [
    {
      "id": "9be495aeeb5288ac",
      "title": "Summer Pockets",
      "activity": "Visual novels",
      "sources": [
        "gsm"
      ],
      "seconds": 70620,
      "characters": 122000
    }
  ],
  "facts": null,
  "suggestions": 0,
  "colours": {
    "light": {
      "ground": "#fdd6c5",
      "track": "#eab7a0",
      "ink": "#3e1b0a",
      "quiet": "#5e3b2c",
      "fill": "#854d33",
      "spark": "#63b0fd",
      "on_spark": "#0d2339",
      "wall": "#6f3e28",
      "on_wall": "#fef0ea"
    },
    "dark": {
      "ground": "#38190a",
      "track": "#593423",
      "ink": "#feeae1",
      "quiet": "#e4baa7",
      "fill": "#dc9d81",
      "spark": "#71b6fd",
      "on_spark": "#0d2339",
      "wall": "#5a2c15",
      "on_wall": "#fef0ea"
    }
  },
  "anki": {
    "cards": 210,
    "known": 131,
    "text": "210 cards in Anki, 131 known."
  },
  "plan": null,
  "by": "week",
  "from": "2026-12-07",
  "to": "2026-12-18",
  "trend_days": 91,
  "rows": [
    {
      "from": "2026-12-07",
      "to": "2026-12-13",
      "seconds": 42000,
      "characters": 70000,
      "cards_mined": 21,
      "speed": 6000,
      "trend": 6000
    },
    {
      "from": "2026-12-14",
      "to": "2026-12-18",
      "seconds": 28620,
      "characters": 52000,
      "cards_mined": 15,
      "speed": 6541,
      "trend": 6219
    }
  ]
}
```

`anki` has the cards in Anki with a tag for this title, and how many of them are known, also as a sentence in `text`. It is `null` if there are none. [`GET /anki/cards`](#get-ankicards) says which tags. It isn't `cards_mined`, which is what the apps have counted while you read.

`rows` have what was read in them. Their `speed` needs 10 minutes in a day and 30 in a week or month, and `trend` is the speed in this title over the last `trend_days` days, as in [`/stats/speed`](#get-statsspeed). Everything outside `rows` is about the whole title, whatever `from` and `to` are.

### `GET /titles/{id}/sessions`

The entries of a title, the newest first. `from` and `to` cut them to some days, by the day they began. `most` is how many to send, from 1 to 1000, and 30 if left out. `whole` is how many of those are sent with everything, all of them if left out: the ones after it have only `id`, `day`, `start`, `counted` and `characters`, which is enough for a picture of all sessions.

```sh
curl "$MICHI/api/v1/titles/$TITLE/sessions?most=1"
```

```json 200
{
  "from": "2026-12-07",
  "to": "2026-12-18",
  "sessions_in_all": 12,
  "sessions": [
    {
      "id": "01a2b3cc-0075-7416-abec-59ff17e7607c",
      "activity": "Visual novels",
      "activity_id": "01a2b3cc-006d-7690-bb50-245ba101e9e3",
      "title": "Summer Pockets",
      "start": "2026-12-18T13:05:00+00:00",
      "end": "2026-12-18T14:00:00+00:00",
      "seconds": 3300,
      "characters": 9800,
      "lines": 326,
      "cards_mined": 3,
      "source": "gsm",
      "source_key": "gsm:2026-12-18T13:05:00.000Z",
      "edited": false,
      "deleted": false,
      "day": "2026-12-18",
      "counted": 3300,
      "speed": 10691
    }
  ]
}
```

Each one is [an entry](#an-entry) with its `day` and `speed`. `counted` is the time it adds to the log.

### `PATCH /titles/{id}`

Only what is sent changes, and `null` takes it away. The answer is the title as in the list, with its `facts`.

| Field | Meaning |
|---|---|
| `status` | `reading`, `finished`, `paused` or `dropped` |
| `day` | The day of the status. Today if left out, or the day it has if the status stays the same. `last` is the last day it had some time |
| `length` | Characters in the whole of it, from 1 to 100000000 |
| `activity` | The name or ID of the activity it belongs to, such as `Games`. All its time counts there, also what its app sends later |
| `name` | Another name for it. If there is a title with that name already, the two are one then |

`activity` and `name` can be sent together, but not with the others. No entry changes. The answer has another `id`, since it is another title now, and the old one still leads to it. [`POST /titles/{id}/split`](#post-titlesidsplit) with the old ID undoes it. Time from Anki has no titles, so `Anki` is refused.

```sh
curl -X PATCH "$MICHI/api/v1/titles/$TITLE" \
  -d '{"status": "reading", "day": "2026-12-07", "length": 850000}'
```

```json 200
{
  "id": "4afa1814b19ef146",
  "title": "Summer Pockets",
  "other_names": [],
  "type": null,
  "activity": "Visual novels",
  "activity_id": "01a2b579-eb38-771f-93a4-e2d69c100d79",
  "colour": 1,
  "seconds": 70620,
  "characters": 122000,
  "cards_mined": 36,
  "speed": 6219,
  "days": 12,
  "sessions": 12,
  "first_day": "2026-12-07",
  "last_day": "2026-12-18",
  "general": false,
  "status": "reading",
  "status_day": "2026-12-07",
  "length": 850000,
  "length_source": null,
  "left": {
    "percent": 14,
    "characters": 728000,
    "seconds": 421418,
    "speed": 6219,
    "text": "728,000 characters to go: about 117 h, at 6,219 characters an hour."
  },
  "cover": null,
  "names": [
    {
      "id": "4afa1814b19ef146",
      "title": "Summer Pockets",
      "activity": "Visual novels",
      "sources": [
        "gsm"
      ],
      "seconds": 70620,
      "characters": 122000
    }
  ],
  "facts": null,
  "suggestions": 0,
  "colours": {
    "light": {
      "ground": "#fdd6c5",
      "track": "#eab7a0",
      "ink": "#3e1b0a",
      "quiet": "#5e3b2c",
      "fill": "#854d33",
      "spark": "#63b0fd",
      "on_spark": "#0d2339",
      "wall": "#6f3e28",
      "on_wall": "#fef0ea"
    },
    "dark": {
      "ground": "#38190a",
      "track": "#593423",
      "ink": "#feeae1",
      "quiet": "#e4baa7",
      "fill": "#dc9d81",
      "spark": "#71b6fd",
      "on_spark": "#0d2339",
      "wall": "#5a2c15",
      "on_wall": "#fef0ea"
    }
  }
}
```

A finished title is a [milestone](GOALS.md#milestones), “Finished Summer Pockets”. If the status is changed again within 24 hours, that was a slip, and the milestone goes too. After that it stays, also if you read it once more.

### `POST /titles/{id}/join`

Makes the title in `title` a part of the one in the address, which keeps its name. For the same game under two names, or a novel that is in two activities. All its time then counts for the activity of the title in the address, and no entry changes.

```sh
curl "$MICHI/api/v1/titles/$TITLE/join" \
  -d "{\"title\": \"$OTHER\"}"
```

```json 200
{
  "id": "4afa1814b19ef146",
  "title": "Summer Pockets",
  "other_names": [],
  "type": null,
  "activity": "Visual novels",
  "activity_id": "01a2b579-eb38-771f-93a4-e2d69c100d79",
  "colour": 1,
  "seconds": 86460,
  "characters": 122000,
  "cards_mined": 36,
  "speed": 6219,
  "days": 12,
  "sessions": 23,
  "first_day": "2026-12-07",
  "last_day": "2026-12-18",
  "general": false,
  "status": "reading",
  "status_day": "2026-12-07",
  "length": 850000,
  "length_source": null,
  "left": {
    "percent": 14,
    "characters": 728000,
    "seconds": 421418,
    "speed": 6219,
    "text": "728,000 characters to go: about 117 h, at 6,219 characters an hour."
  },
  "cover": null,
  "names": [
    {
      "id": "4afa1814b19ef146",
      "title": "Summer Pockets",
      "activity": "Visual novels",
      "sources": [
        "gsm"
      ],
      "seconds": 70620,
      "characters": 122000
    },
    {
      "id": "049ebd50f6774e10",
      "title": "Yuru Camp 3",
      "activity": "Visual novels",
      "sources": [
        "telly"
      ],
      "seconds": 15840,
      "characters": 0
    }
  ],
  "facts": null,
  "suggestions": 0,
  "colours": {
    "light": {
      "ground": "#fdd6c5",
      "track": "#eab7a0",
      "ink": "#3e1b0a",
      "quiet": "#5e3b2c",
      "fill": "#854d33",
      "spark": "#63b0fd",
      "on_spark": "#0d2339",
      "wall": "#6f3e28",
      "on_wall": "#fef0ea"
    },
    "dark": {
      "ground": "#38190a",
      "track": "#593423",
      "ink": "#feeae1",
      "quiet": "#e4baa7",
      "fill": "#dc9d81",
      "spark": "#71b6fd",
      "on_spark": "#0d2339",
      "wall": "#5a2c15",
      "on_wall": "#fef0ea"
    }
  }
}
```

If you have only said something about the part, such as its length, that holds for the whole until you set it there. Two that are one title already get 409.

### `POST /titles/{id}/split`

Undoes a join. The ID is that of the name to split off, from `names`. It stands alone again with what was said about it, and with the names that had been joined to it before. The answer is that title.

```sh
curl -X POST "$MICHI/api/v1/titles/$OTHER/split"
```

```json 200
{
  "id": "049ebd50f6774e10",
  "title": "Yuru Camp 3",
  "other_names": [],
  "type": null,
  "activity": "Watching",
  "activity_id": "01a2b579-eb38-771f-93a4-e2d8764ba6ba",
  "colour": 3,
  "seconds": 15840,
  "characters": 0,
  "cards_mined": 0,
  "speed": null,
  "days": 11,
  "sessions": 11,
  "first_day": "2026-12-07",
  "last_day": "2026-12-17",
  "general": false,
  "status": null,
  "status_day": null,
  "length": null,
  "length_source": null,
  "left": null,
  "cover": null,
  "names": [
    {
      "id": "049ebd50f6774e10",
      "title": "Yuru Camp 3",
      "activity": "Watching",
      "sources": [
        "telly"
      ],
      "seconds": 15840,
      "characters": 0
    }
  ],
  "facts": null,
  "suggestions": 0,
  "colours": {
    "light": {
      "ground": "#fce7bb",
      "track": "#e2cb9c",
      "ink": "#332400",
      "quiet": "#584826",
      "fill": "#74591b",
      "spark": "#63b0fd",
      "on_spark": "#0d2339",
      "wall": "#604912",
      "on_wall": "#fbf3e1"
    },
    "dark": {
      "ground": "#2e2001",
      "track": "#4d3c14",
      "ink": "#f6eedc",
      "quiet": "#d5c29c",
      "fill": "#c7aa6e",
      "spark": "#71b6fd",
      "on_spark": "#0d2339",
      "wall": "#4c3700",
      "on_wall": "#fbf3e1"
    }
  }
}
```

A title that isn’t a part of another one gets 409.


## Covers and facts

Michi looks a new title up by itself, once, and only takes what is sure. [COVERS.md](COVERS.md) has the rules, the sites and their terms. Until there is a cover, draw something of your own from the title and the colour of its activity.

| Field of `cover` | Meaning |
|---|---|
| `small`, `medium`, `large` | The addresses, on this server. The picture at such an address never changes, so keep it |
| `width`, `height` | Pixels of the large one: 600 × 900 at most. The others have the same shape, within 200 × 300 and 400 × 600 |
| `own` | Whether it is your own picture |
| `source` | Who to credit, or `null`: `name`, `url` of the page there, and the `licence`. **Show this near the cover** |

### Colours

`/today` and each title have `colours`, so that a widget can wear the cover like the pages do. They come from the cover, or from the colour of the activity without one. A day without a title has Michi's own. `light` and `dark` have the same fields, each as `#rrggbb`:

| Field of `light` and `dark` | Meaning |
|---|---|
| `ground` | The background |
| `track` | What isn't filled yet, and lines |
| `ink` | Text, at least 10:1 on the ground |
| `quiet` | Quiet text, at least 7:1 |
| `fill` | Bars, at least 3:1 on ground and track |
| `spark`, `on_spark` | Today, and text on it |
| `wall`, `on_wall` | A strong background next to or in place of the cover, and text on it |

### Facts

| Field of `facts` | Meaning |
|---|---|
| `name` | What the source calls it |
| `japanese`, `romaji`, `english` | Its names, where the source says which is which |
| `type` | “Visual novel”, “Anime”, “Drama”, “Book”, or what GSM says |
| `author`, `description`, `released`, `genres`, `links` | As the source has them. `released` is a day or a year. The text can be in any language |
| `characters` | How long the whole of it is, if GSM or Jiten has counted that |
| `volumes` | How many books those characters are in, if it is a series. They don’t become the `length` of the title then, because you may have only one of them |
| `difficulty` | How hard Jiten finds it: `level` from 0 to 5, and its `name` there, from “Beginner” to “Insane” |
| `own` | The names of the fields you fixed by hand. They show your text, or `null` if you hid them |
| `source` | Who to credit, as with the cover. `null` if all of it is yours |

### `POST /titles/{id}/suggestions`

Searches a site and keeps what it finds, at most 6, to choose from. This can take some seconds.

| Field | Meaning |
|---|---|
| `search` | The words. The name of the title if left out |
| `source` | `jiten` (all kinds), `vndb` (visual novels and games), `tvmaze` (shows) or `openlibrary` (books). `jiten` if left out |

```sh
curl "$MICHI/api/v1/titles/$OTHER/suggestions" \
  -d '{"search": "Yuru Camp", "source": "tvmaze"}'
```

```json 200
{
  "suggestions": [
    {
      "source": "tvmaze",
      "id": "53783",
      "picture": "/api/v1/titles/345d8ba61f6c3335/suggestions/0/picture",
      "marked": null,
      "facts": {
        "name": "Yuru Camp",
        "japanese": "ゆるキャン△",
        "romaji": null,
        "english": null,
        "type": "Drama",
        "author": null,
        "description": "A made-up text about a show.",
        "released": "2020-01-10",
        "genres": [
          "Comedy",
          "Adventure"
        ],
        "characters": null,
        "volumes": null,
        "difficulty": null,
        "links": [
          {
            "name": "TVmaze",
            "url": "https://www.tvmaze.com/shows/53783/yuru-camp"
          },
          {
            "name": "Official site",
            "url": "https://www.tv-tokyo.co.jp/yurucamp/"
          },
          {
            "name": "IMDb",
            "url": "https://www.imdb.com/title/tt11311514/"
          }
        ],
        "source": {
          "id": "tvmaze",
          "name": "TVmaze",
          "url": "https://www.tvmaze.com/shows/53783/yuru-camp",
          "licence": {
            "name": "CC BY-SA",
            "url": "https://creativecommons.org/licenses/by-sa/4.0/"
          }
        }
      }
    }
  ]
}
```

`picture` is a small one, or `null`. `marked` says why there is none: the source calls it `sexual`, `violent` or `sexual and violent`, or it is `not rated`.

### `GET /titles/{id}/suggestions`

The same list again, without asking anybody. It is empty once you have chosen. The pictures are at `GET /titles/{id}/suggestions/{place}/picture`.

### `PUT /titles/{id}/facts`

Takes the facts and the cover from one title at a site, for good. `source` and `id` are those of a suggestion, or of any title there: `v20424` is in the address of its page on VNDB. `{"source": null}` means that none fits: it takes away what came from a source, and Michi doesn't look the title up again.

```sh
curl -X PUT "$MICHI/api/v1/titles/$TITLE/facts" \
  -d '{"source": "jiten", "id": "78"}'
```

```json 200
{
  "id": "5a2e65d4f0641182",
  "title": "Summer Pockets",
  "other_names": [],
  "type": "Visual novel",
  "activity": "Visual novels",
  "activity_id": "01a2bab7-4fe0-7022-bf01-7aece31cb4bb",
  "colour": 1,
  "seconds": 70620,
  "characters": 122000,
  "cards_mined": 36,
  "speed": 6219,
  "days": 12,
  "sessions": 12,
  "first_day": "2026-12-07",
  "last_day": "2026-12-18",
  "general": false,
  "status": "reading",
  "status_day": "2026-12-07",
  "length": 850000,
  "length_source": null,
  "left": {
    "percent": 14,
    "characters": 728000,
    "seconds": 421418,
    "speed": 6219,
    "text": "728,000 characters to go: about 117 h, at 6,219 characters an hour."
  },
  "cover": {
    "small": "/api/v1/titles/5a2e65d4f0641182/cover?size=small&v=b7220911ce70",
    "medium": "/api/v1/titles/5a2e65d4f0641182/cover?size=medium&v=b7220911ce70",
    "large": "/api/v1/titles/5a2e65d4f0641182/cover?size=large&v=b7220911ce70",
    "width": 420,
    "height": 600,
    "own": false,
    "source": {
      "id": "jiten",
      "name": "Jiten",
      "url": "https://jiten.moe/decks/media/78/detail",
      "licence": null
    }
  },
  "names": [
    {
      "id": "5a2e65d4f0641182",
      "title": "Summer Pockets",
      "activity": "Visual novels",
      "sources": [
        "gsm"
      ],
      "seconds": 70620,
      "characters": 122000
    }
  ],
  "facts": {
    "name": "Summer Pockets",
    "japanese": "Summer Pockets",
    "romaji": "Summer Pockets",
    "english": "Summer Pockets",
    "type": "Visual novel",
    "author": null,
    "description": "A made-up text in place of the real one.",
    "released": "2018-06-29",
    "genres": [
      "Comedy",
      "Romance",
      "Slice of Life"
    ],
    "characters": 732095,
    "volumes": null,
    "difficulty": {
      "level": 2,
      "name": "Average"
    },
    "links": [
      {
        "name": "Jiten",
        "url": "https://jiten.moe/decks/media/78/detail"
      },
      {
        "name": "VNDB",
        "url": "https://vndb.org/v20424"
      }
    ],
    "source": {
      "id": "jiten",
      "name": "Jiten",
      "url": "https://jiten.moe/decks/media/78/detail",
      "licence": {
        "name": "CC BY-SA 4.0",
        "url": "https://creativecommons.org/licenses/by-sa/4.0/"
      }
    },
    "own": []
  },
  "suggestions": 0,
  "colours": {
    "light": {
      "ground": "#d1d1d1",
      "track": "#b6b6b6",
      "ink": "#242424",
      "quiet": "#3d3d3d",
      "fill": "#5d5d5d",
      "spark": "#f2bb31",
      "on_spark": "#2d1f01",
      "wall": "#4d4d4d",
      "on_wall": "#f3f3f3"
    },
    "dark": {
      "ground": "#191919",
      "track": "#343434",
      "ink": "#eeeeee",
      "quiet": "#c4c4c4",
      "fill": "#aeaeae",
      "spark": "#f2bb31",
      "on_spark": "#2d1f01",
      "wall": "#3a3a3a",
      "on_wall": "#f3f3f3"
    }
  }
}
```

A picture that is marked is taken too, since you chose it. If there is none, a picture of your own stays.

### `PATCH /titles/{id}/facts`

Fixes facts by hand: `japanese`, `romaji`, `english`, `type`, `released`, `author` and `description`. Only the fields that are sent change. A text is shown in place of what the source says, an empty one hides the field, and `null` brings the source's back. They stay when other facts are chosen.

```console
$ curl -X PATCH "$MICHI/api/v1/titles/$TITLE/facts" -d '{"type": "Kinetic novel", "description": ""}'
```

The answer is the title, as from `PUT`.

### `POST /titles/{id}/facts/undo`

Takes back the last `PUT` or `PATCH` of its facts, or the last `PUT` or `DELETE` of its cover. One step is kept for each title, for as long as it takes. A second call brings back what the first took away. The answer is the title. 409 if there is nothing to take back.

```console
$ curl -X POST "$MICHI/api/v1/titles/$TITLE/facts/undo"
```

### `GET /titles/{id}/cover`

The cover as JPEG. `size` is `small`, `medium` or `large`, and `large` if left out. The addresses in `cover` have a `v` at the end, and with it the answer can be kept for good. Without it, ask again with `If-None-Match`. 404 if there is no cover.

```console
$ curl "$MICHI/api/v1/titles/$TITLE/cover?size=small" -o cover.jpg
```

### `PUT /titles/{id}/cover`

Your own picture, as `multipart/form-data` in the field `file`: JPEG, PNG or WebP, at most 10 MB and 16 million pixels. The facts stay.

```sh
curl -X PUT "$MICHI/api/v1/titles/$OTHER/cover" -F file=@cover.png
```

```json 200
{
  "id": "049ebd50f6774e10",
  "title": "Yuru Camp 3",
  "other_names": [],
  "type": null,
  "activity": "Watching",
  "activity_id": "01a2b579-eb38-771f-93a4-e2d8764ba6ba",
  "colour": 3,
  "seconds": 15840,
  "characters": 0,
  "cards_mined": 0,
  "speed": null,
  "days": 11,
  "sessions": 11,
  "first_day": "2026-12-07",
  "last_day": "2026-12-17",
  "general": false,
  "status": null,
  "status_day": null,
  "length": null,
  "length_source": null,
  "left": null,
  "cover": {
    "small": "/api/v1/titles/049ebd50f6774e10/cover?size=small&v=b7220911ce70",
    "medium": "/api/v1/titles/049ebd50f6774e10/cover?size=medium&v=b7220911ce70",
    "large": "/api/v1/titles/049ebd50f6774e10/cover?size=large&v=b7220911ce70",
    "width": 420,
    "height": 600,
    "own": true,
    "source": null
  },
  "names": [
    {
      "id": "049ebd50f6774e10",
      "title": "Yuru Camp 3",
      "activity": "Watching",
      "sources": [
        "telly"
      ],
      "seconds": 15840,
      "characters": 0
    }
  ],
  "facts": null,
  "suggestions": 1,
  "colours": {
    "light": {
      "ground": "#d1d1d1",
      "track": "#b6b6b6",
      "ink": "#242424",
      "quiet": "#3d3d3d",
      "fill": "#5d5d5d",
      "spark": "#f2bb31",
      "on_spark": "#2d1f01",
      "wall": "#4d4d4d",
      "on_wall": "#f3f3f3"
    },
    "dark": {
      "ground": "#191919",
      "track": "#343434",
      "ink": "#eeeeee",
      "quiet": "#c4c4c4",
      "fill": "#aeaeae",
      "spark": "#f2bb31",
      "on_spark": "#2d1f01",
      "wall": "#3a3a3a",
      "on_wall": "#f3f3f3"
    }
  }
}
```

### `DELETE /titles/{id}/cover`

No cover, for good. The facts stay here too.

```sh
curl -X DELETE "$MICHI/api/v1/titles/$OTHER/cover"
```

```json 200
{
  "id": "049ebd50f6774e10",
  "title": "Yuru Camp 3",
  "other_names": [],
  "type": null,
  "activity": "Watching",
  "activity_id": "01a2b579-eb38-771f-93a4-e2d8764ba6ba",
  "colour": 3,
  "seconds": 15840,
  "characters": 0,
  "cards_mined": 0,
  "speed": null,
  "days": 11,
  "sessions": 11,
  "first_day": "2026-12-07",
  "last_day": "2026-12-17",
  "general": false,
  "status": null,
  "status_day": null,
  "length": null,
  "length_source": null,
  "left": null,
  "cover": null,
  "names": [
    {
      "id": "049ebd50f6774e10",
      "title": "Yuru Camp 3",
      "activity": "Watching",
      "sources": [
        "telly"
      ],
      "seconds": 15840,
      "characters": 0
    }
  ],
  "facts": null,
  "suggestions": 1,
  "colours": {
    "light": {
      "ground": "#fce7bb",
      "track": "#e2cb9c",
      "ink": "#332400",
      "quiet": "#584826",
      "fill": "#74591b",
      "spark": "#63b0fd",
      "on_spark": "#0d2339",
      "wall": "#604912",
      "on_wall": "#fbf3e1"
    },
    "dark": {
      "ground": "#2e2001",
      "track": "#4d3c14",
      "ink": "#f6eedc",
      "quiet": "#d5c29c",
      "fill": "#c7aa6e",
      "spark": "#71b6fd",
      "on_spark": "#0d2339",
      "wall": "#4c3700",
      "on_wall": "#fbf3e1"
    }
  }
}
```

## Goals

[GOALS.md](GOALS.md) has the rules: when a goal is reached, what a streak is, and which milestones there are.

### `GET /goals`

```sh
curl "$MICHI/api/v1/goals"
```

```json 200
{
  "day": "2026-12-18",
  "goals": [
    {
      "kind": "daily_minutes",
      "activity": null,
      "activity_id": null,
      "target": 120,
      "from": "2026-12-01",
      "done": 128,
      "left": 0,
      "reached": true,
      "a_day": null,
      "text": "Goal reached."
    },
    {
      "kind": "weekly_minutes",
      "activity": null,
      "activity_id": null,
      "target": 960,
      "from": "2026-12-01",
      "done": 646,
      "left": 314,
      "reached": false,
      "a_day": 157,
      "text": "5 h 14 min to go. 2 h 37 min a day gets there by Sunday."
    }
  ],
  "plans": [],
  "heading": [],
  "rest_days": [],
  "week": {
    "from": "2026-12-14",
    "seconds": 38760,
    "target": 960,
    "percent": 67,
    "left": 314,
    "a_day": 157,
    "text": "5 h 14 min to go. 2 h 37 min a day gets there by Sunday.",
    "days_at_goal": 5,
    "same_point_last_week": 35460,
    "pace": {
      "kind": "on_pace",
      "text": "On pace for your best week: 55 min ahead of it at this point."
    }
  },
  "streak": {
    "days": 12,
    "includes_today": true,
    "longest": 12,
    "at_goal_last_30": 12,
    "goal_days_last_30": {
      "set": 18,
      "reached": 12
    },
    "rest_today": false,
    "text": "12 days in a row."
  },
  "best_day": {
    "day": "2026-12-17",
    "seconds": 7860
  },
  "best_week": {
    "from": "2026-12-07",
    "seconds": 52080
  },
  "milestones_new": [
    {
      "key": "hours:10",
      "name": "10 hours of Japanese",
      "day": "2026-12-11",
      "reached_at": "2026-12-11T21:09:00+00:00"
    },
    {
      "key": "streak:7",
      "name": "7 days in a row",
      "day": "2026-12-13",
      "reached_at": "2026-12-13T21:17:00+00:00"
    },
    {
      "key": "cards:1000",
      "name": "1,000 cards reviewed",
      "day": "2026-12-14",
      "reached_at": "2026-12-14T21:24:00+00:00"
    },
    {
      "key": "characters:100000",
      "name": "100,000 characters read",
      "day": "2026-12-16",
      "reached_at": "2026-12-16T21:24:00+00:00"
    }
  ],
  "earlier": []
}
```

| Field | Meaning |
|---|---|
| `goals` | The goals that apply today |
| `done`, `left` | How far today or this week is, in the unit of the goal. Minutes are rounded down in `done` and up in `left` |
| `a_day` | For `weekly_minutes`: how many minutes on each remaining day reach it. `null` for other goals, and if only one day is left |
| `text` | What is left, as a sentence |
| `week`, `streak`, `milestones_new` | The same as in [`/today`](#get-today) |
| `best_day`, `best_week` | The day and the week with the most time so far, or `null`. A week is named by its Monday |
| `from`, `to` | The first and last day a goal applied |
| `earlier` | Goals that were changed or ended, the newest first |

`plans` are the goals with an end, as [`POST /plans`](#post-plans) answers. `heading` says around when the next number comes, at the pace of the last 30 days: always as a span, and nothing from too little. [GOALS.md](GOALS.md#where-this-is-heading) has the rules. `a_day` is in minutes for hours. `rest_days` are spans, the latest first.

### `PUT /goals`

Sets the goals in the list and leaves all others as they are. A goal applies from today on, and earlier days keep the goal they had. `"target": null` ends a goal. If one goal in the list is refused, none is set. The answer is that of `GET /goals`.

| `kind` | `target` | `activity` |
|---|---|---|
| `daily_minutes` | 1 to 1440 | Can have one |
| `weekly_minutes` | 1 to 10080 | Can have one |
| `weekly_days` | 1 to 7 days at the daily goal | – |
| `daily_cards` | 1 to 10000 | – |
| `daily_characters` | 1 to 1000000 | – |

`daily_minutes` without an activity is the goal the streak uses.

```sh
curl -X PUT "$MICHI/api/v1/goals" \
  -d '{"goals": [{"kind": "daily_minutes", "target": 90},
                 {"kind": "daily_minutes", "activity": "Reading", "target": 30},
                 {"kind": "weekly_minutes", "target": null}]}'
```

```json 200
{
  "day": "2026-12-18",
  "goals": [
    {
      "kind": "daily_minutes",
      "activity": null,
      "activity_id": null,
      "target": 90,
      "from": "2026-12-18",
      "done": 128,
      "left": 0,
      "reached": true,
      "a_day": null,
      "text": "Goal reached."
    },
    {
      "kind": "daily_minutes",
      "activity": "Reading",
      "activity_id": "01a2b86e-f518-7428-b872-c21fbb670de7",
      "target": 30,
      "from": "2026-12-18",
      "done": 0,
      "left": 30,
      "reached": false,
      "a_day": null,
      "text": "30 min to go."
    }
  ],
  "plans": [],
  "heading": [],
  "rest_days": [],
  "week": {
    "from": "2026-12-14",
    "seconds": 38760,
    "target": null,
    "percent": null,
    "left": null,
    "a_day": null,
    "text": null,
    "days_at_goal": 5,
    "same_point_last_week": 35460,
    "pace": {
      "kind": "on_pace",
      "text": "On pace for your best week: 55 min ahead of it at this point."
    }
  },
  "streak": {
    "days": 12,
    "includes_today": true,
    "longest": 12,
    "at_goal_last_30": 12,
    "goal_days_last_30": {
      "set": 18,
      "reached": 12
    },
    "rest_today": false,
    "text": "12 days in a row."
  },
  "best_day": {
    "day": "2026-12-17",
    "seconds": 7860
  },
  "best_week": {
    "from": "2026-12-07",
    "seconds": 52080
  },
  "milestones_new": [
    {
      "key": "hours:10",
      "name": "10 hours of Japanese",
      "day": "2026-12-11",
      "reached_at": "2026-12-11T21:09:00+00:00"
    },
    {
      "key": "streak:7",
      "name": "7 days in a row",
      "day": "2026-12-13",
      "reached_at": "2026-12-13T21:17:00+00:00"
    },
    {
      "key": "cards:1000",
      "name": "1,000 cards reviewed",
      "day": "2026-12-14",
      "reached_at": "2026-12-14T21:24:00+00:00"
    },
    {
      "key": "characters:100000",
      "name": "100,000 characters read",
      "day": "2026-12-16",
      "reached_at": "2026-12-16T21:24:00+00:00"
    }
  ],
  "earlier": [
    {
      "kind": "weekly_minutes",
      "activity": null,
      "activity_id": null,
      "target": 960,
      "from": "2026-12-01",
      "to": "2026-12-17"
    },
    {
      "kind": "daily_minutes",
      "activity": null,
      "activity_id": null,
      "target": 120,
      "from": "2026-12-01",
      "to": "2026-12-17"
    }
  ]
}
```

## Milestones


### `POST /plans`

Adds a goal with an end: so much by a day. `GET /goals` has them all in `plans`, the one that ends first at the start.

| Field | |
|---|---|
| `kind` | `minutes`, `characters`, `cards`, `known_words` or `title` |
| `target` | In the unit of the kind: 60 to 6,000,000 minutes, up to 1,000,000,000 characters, 10,000,000 cards or 1,000,000 words. Not for `title`, which has a `length` |
| `to` | The last day that counts |
| `from` | The first day that counts, also an earlier or a later one. Without it, today. Not for `known_words` and `title`, which count everything so far |
| `activity` | For `minutes`: only one activity, by name or ID. With `title`: what it is |
| `title_id` | Only for `title`: what to finish |
| `title` | In place of `title_id`, the name of a title that isn’t in the log yet, with its `activity` |
| `unit` | Only for `title`: what its length is in, `characters`, `episodes` or `minutes`. Without it, the usual one for its activity |
| `length` | Only for `title`: how long the whole of it is, in that unit. Without it, the characters that are known, if any |

```sh
curl -X POST "$MICHI/api/v1/plans" \
  -d '{"kind": "characters", "target": 1000000, "from": "2026-12-01", "to": "2027-06-30"}'
```

```json 201
{
  "id": "01a2c054-2be7-72a7-8371-85c695bbd1f1",
  "kind": "characters",
  "activity": null,
  "activity_id": null,
  "title": null,
  "title_id": null,
  "title_activity_id": null,
  "title_type": null,
  "started": false,
  "cover": null,
  "of_title": null,
  "from": "2026-12-01",
  "to": "2027-06-30",
  "state": "open",
  "unit": "characters",
  "target": 1000000,
  "done": 122000,
  "left": 878000,
  "percent": 12,
  "reached_on": null,
  "days_left": 195,
  "rest_days": 0,
  "a_day": 4553,
  "every_days": 1,
  "today": {
    "done": 9800,
    "left": 0
  },
  "heading": null,
  "text": "4,553 characters a day gets there by 30 June 2027."
}
```

A title to finish that hasn’t been started. A second goal for the same title is refused with 409.

```sh
curl -X POST "$MICHI/api/v1/plans" \
  -d '{"kind": "title", "title": "CLANNAD", "activity": "Visual novels", "length": 1200000, "to": "2027-06-30"}'
```

```json 201
{
  "id": "01a2c054-2bfa-706b-a80b-704418438c9a",
  "kind": "title",
  "activity": null,
  "activity_id": null,
  "title": "CLANNAD",
  "title_id": "9bf5e8c1109c61c7",
  "title_activity_id": "01a2c054-2202-7282-bdbe-739264593d3d",
  "title_type": null,
  "started": false,
  "cover": null,
  "of_title": null,
  "from": "2026-12-18",
  "to": "2027-06-30",
  "state": "open",
  "unit": "characters",
  "target": 1200000,
  "done": 0,
  "left": 1200000,
  "percent": 0,
  "reached_on": null,
  "days_left": 195,
  "rest_days": 0,
  "a_day": 6154,
  "every_days": 1,
  "today": {
    "done": 0,
    "left": 6154
  },
  "heading": null,
  "text": "6,154 characters a day gets there by 30 June 2027."
}
```

| Field | |
|---|---|
| `state` | `coming`, `open`, `reached` or `ended` |
| `unit` | What `target`, `done`, `left`, `a_day` and `today` are in: `minutes`, `characters`, `cards`, `words` or `episodes` |
| `done`, `left` | `left` is `null` for a title whose length isn’t known |
| `started` | Whether the title has time in the log. `title_id` is its ID only then |
| `of_title` | What the title has so far: `status`, `status_day`, `last_day`, `seconds`, `characters` and `length`. `null` if it isn’t started |
| `title_type` | “Visual novel”, “Anime”, or `null` if no site has said it |
| `days_left` | The days that remain, with today and without rest days |
| `a_day` | What gets there on each of those days. It stays the same all day, and is worked out again when the next one begins. `null` if a day doesn’t have that much time |
| `every_days` | `a_day` is needed once in so many days. More than 1 only if there are fewer episodes than days |
| `today` | How much of that there is today, and what is left of it. `null` on a rest day, between two episodes with `every_days`, and for `known_words` |
| `heading` | Around when it comes at the pace of the last 30 days, or `null`. [GOALS.md](GOALS.md#where-this-is-heading) says when there is one |
| `reached_on` | The day it was reached |

A title is reached when its status is `finished`, and not when its characters are read. The parts of today are also in `plans` of [`/today`](#get-today), with a title that could be marked as finished or was finished today.

### `PATCH /plans/{id}`

Changes `target`, `from` or `to`, or for a title `unit`, `length` or `title_id`. A later `to` opens one again that has ended. `title_id` is for a title that was started under another name.

```sh
curl -X PATCH "$MICHI/api/v1/plans/$PLAN" -d '{"to": "2027-03-31"}'
```

```json 200
{
  "id": "01a2c054-2bfa-706b-a80b-704418438c9a",
  "kind": "title",
  "activity": null,
  "activity_id": null,
  "title": "CLANNAD",
  "title_id": "9bf5e8c1109c61c7",
  "title_activity_id": "01a2c054-2202-7282-bdbe-739264593d3d",
  "title_type": null,
  "started": false,
  "cover": null,
  "of_title": null,
  "from": "2026-12-18",
  "to": "2027-03-31",
  "state": "open",
  "unit": "characters",
  "target": 1200000,
  "done": 0,
  "left": 1200000,
  "percent": 0,
  "reached_on": null,
  "days_left": 104,
  "rest_days": 0,
  "a_day": 11539,
  "every_days": 1,
  "today": {
    "done": 0,
    "left": 11539
  },
  "heading": null,
  "text": "11,539 characters a day gets there by 31 March 2027."
}
```

### `DELETE /plans/{id}`

Takes one away, and answers with what was there. Nothing else changes: the log stays.

```sh
curl -X DELETE "$MICHI/api/v1/plans/$PLAN"
```

```json 200
{
  "id": "01a2c054-2bfa-706b-a80b-704418438c9a",
  "kind": "title",
  "activity": null,
  "activity_id": null,
  "title": "CLANNAD",
  "title_id": "9bf5e8c1109c61c7",
  "title_activity_id": "01a2c054-2202-7282-bdbe-739264593d3d",
  "title_type": null,
  "started": false,
  "cover": null,
  "of_title": null,
  "from": "2026-12-18",
  "to": "2027-03-31",
  "state": "open",
  "unit": "characters",
  "target": 1200000,
  "done": 0,
  "left": 1200000,
  "percent": 0,
  "reached_on": null,
  "days_left": 104,
  "rest_days": 0,
  "a_day": 11539,
  "every_days": 1,
  "today": {
    "done": 0,
    "left": 11539
  },
  "heading": null,
  "text": "11,539 characters a day gets there by 31 March 2027."
}
```

### `PUT /rest-days`

Makes days rest days, such as those of a long flight. A rest day doesn’t end the streak and doesn’t add to it, unless it reaches the goal all the same. Earlier days can be rest days too. `to` is the last day, or without it only `from` is one. `note` is what it is for, up to 60 characters. `"rest": false` makes them ordinary days again. At most 366 days in one call.

```sh
curl -X PUT "$MICHI/api/v1/rest-days" \
  -d '{"from": "2026-12-26", "to": "2026-12-27", "note": "Visiting family"}'
```

```json 200
{
  "rest_days": [
    {
      "from": "2026-12-26",
      "to": "2026-12-27",
      "days": 2,
      "note": "Visiting family"
    }
  ]
}
```

The answer has all of them, as spans of days with the same note, the latest first. `GET /goals` has the same in `rest_days`.

### `GET /milestones`

```sh
curl "$MICHI/api/v1/milestones"
```

```json 200
{
  "reached": [
    {
      "key": "characters:100000",
      "name": "100,000 characters read",
      "day": "2026-12-16",
      "reached_at": "2026-12-16T21:24:00+00:00",
      "new": true
    },
    {
      "key": "cards:1000",
      "name": "1,000 cards reviewed",
      "day": "2026-12-14",
      "reached_at": "2026-12-14T21:24:00+00:00",
      "new": true
    },
    {
      "key": "streak:7",
      "name": "7 days in a row",
      "day": "2026-12-13",
      "reached_at": "2026-12-13T21:17:00+00:00",
      "new": true
    },
    {
      "key": "hours:10",
      "name": "10 hours of Japanese",
      "day": "2026-12-11",
      "reached_at": "2026-12-11T21:09:00+00:00",
      "new": true
    },
    {
      "key": "streak:3",
      "name": "3 days in a row",
      "day": "2026-12-09",
      "reached_at": "2026-12-09T21:21:00+00:00",
      "new": false
    },
    {
      "key": "day_at_goal",
      "name": "First day at goal",
      "day": "2026-12-07",
      "reached_at": "2026-12-07T21:23:00+00:00",
      "new": false
    }
  ],
  "next": [
    {
      "key": "streak:14",
      "name": "14 days in a row",
      "target": 14,
      "done": 12,
      "left": 2
    },
    {
      "key": "hours:50",
      "name": "50 hours of Japanese",
      "target": 50,
      "done": 25,
      "left": 25
    },
    {
      "key": "cards:5000",
      "name": "5,000 cards reviewed",
      "target": 5000,
      "done": 1614,
      "left": 3386
    },
    {
      "key": "characters:500000",
      "name": "500,000 characters read",
      "target": 500000,
      "done": 122000,
      "left": 378000
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `reached` | Every milestone reached, the latest first. They stay, whatever happens to the log |
| `key` | Stays the same, so a page can choose a picture by it. [GOALS.md](GOALS.md#milestones) lists all of them |
| `name` | What to show |
| `title_id`, `cover` | Only on “Finished …”: the title, and its [cover](#covers-and-facts) or `null`. In `milestones_new` as well |
| `day`, `reached_at` | When it happened. For cards and characters only the day is exact |
| `new` | No page has shown it yet |
| `next` | The next one of each kind that has numbers, with how far it is |

### `POST /milestones/seen`

Tells Michi which milestones a page or a device has shown, so that they leave `milestones_new`. Send the keys that were really shown: another one may have been reached in the meantime. A key that wasn't reached is refused, and then none is noted. Sending one twice is fine. The answer is that of `GET /milestones`.

```sh
curl "$MICHI/api/v1/milestones/seen" \
  -d '{"keys": ["hours:10", "streak:7", "cards:1000"]}'
```

```json 200
{
  "reached": [
    {
      "key": "characters:100000",
      "name": "100,000 characters read",
      "day": "2026-12-16",
      "reached_at": "2026-12-16T21:24:00+00:00",
      "new": true
    },
    {
      "key": "cards:1000",
      "name": "1,000 cards reviewed",
      "day": "2026-12-14",
      "reached_at": "2026-12-14T21:24:00+00:00",
      "new": false
    },
    {
      "key": "streak:7",
      "name": "7 days in a row",
      "day": "2026-12-13",
      "reached_at": "2026-12-13T21:17:00+00:00",
      "new": false
    },
    {
      "key": "hours:10",
      "name": "10 hours of Japanese",
      "day": "2026-12-11",
      "reached_at": "2026-12-11T21:09:00+00:00",
      "new": false
    },
    {
      "key": "streak:3",
      "name": "3 days in a row",
      "day": "2026-12-09",
      "reached_at": "2026-12-09T21:21:00+00:00",
      "new": false
    },
    {
      "key": "day_at_goal",
      "name": "First day at goal",
      "day": "2026-12-07",
      "reached_at": "2026-12-07T21:23:00+00:00",
      "new": false
    }
  ],
  "next": [
    {
      "key": "streak:14",
      "name": "14 days in a row",
      "target": 14,
      "done": 12,
      "left": 2
    },
    {
      "key": "hours:50",
      "name": "50 hours of Japanese",
      "target": 50,
      "done": 25,
      "left": 25
    },
    {
      "key": "cards:5000",
      "name": "5,000 cards reviewed",
      "target": 5000,
      "done": 1614,
      "left": 3386
    },
    {
      "key": "characters:500000",
      "name": "500,000 characters read",
      "target": 500000,
      "done": 122000,
      "left": 378000
    }
  ]
}
```

### `GET /achievements`

What your whole history has brought, each with the day it was reached. [GOALS.md](GOALS.md#achievements) lists all of them and has the rules.

```sh
curl "$MICHI/api/v1/achievements"
```

```json 200
{
  "on": true,
  "earned": 3,
  "secrets": 10,
  "latest": [
    {
      "key": "moment:hooked",
      "name": "Can’t put it down",
      "badge": "magnet",
      "label": "",
      "step": 1,
      "what": "The same title seven days in a row",
      "day": "2026-12-13",
      "new": false,
      "title": "Summer Pockets",
      "title_id": "f53357df1e8e4d48",
      "cover": {
        "small": "/api/v1/titles/f53357df1e8e4d48/cover?size=small&v=b7220911ce70",
        "medium": "/api/v1/titles/f53357df1e8e4d48/cover?size=medium&v=b7220911ce70",
        "large": "/api/v1/titles/f53357df1e8e4d48/cover?size=large&v=b7220911ce70",
        "width": 420,
        "height": 600,
        "own": false,
        "source": {
          "id": "jiten",
          "name": "Jiten",
          "url": "https://jiten.moe/decks/media/78/detail",
          "licence": null
        }
      }
    },
    {
      "key": "first:watching",
      "name": "First show",
      "badge": "watching",
      "label": "First",
      "step": 1,
      "day": "2026-12-07",
      "new": false,
      "title": "Yuru Camp 3",
      "title_id": "aeef7071597bc179",
      "cover": null
    },
    {
      "key": "first:visual_novels",
      "name": "First visual novel",
      "badge": "visual_novels",
      "label": "First",
      "step": 1,
      "day": "2026-12-07",
      "new": false,
      "title": "Summer Pockets",
      "title_id": "f53357df1e8e4d48",
      "cover": {
        "small": "/api/v1/titles/f53357df1e8e4d48/cover?size=small&v=b7220911ce70",
        "medium": "/api/v1/titles/f53357df1e8e4d48/cover?size=medium&v=b7220911ce70",
        "large": "/api/v1/titles/f53357df1e8e4d48/cover?size=large&v=b7220911ce70",
        "width": 420,
        "height": 600,
        "own": false,
        "source": {
          "id": "jiten",
          "name": "Jiten",
          "url": "https://jiten.moe/decks/media/78/detail",
          "licence": null
        }
      }
    }
  ],
  "nearest": [
    {
      "key": "hours:100",
      "name": "100 hours of Japanese",
      "badge": "road",
      "label": "100",
      "step": 1,
      "done": 25,
      "target": 100,
      "text": "25 of 100 hours"
    },
    {
      "key": "visual_novels:100",
      "name": "100 hours of visual novels",
      "badge": "visual_novels",
      "label": "100 h",
      "step": 1,
      "done": 19,
      "target": 100,
      "text": "19 of 100 hours"
    },
    {
      "key": "words:1000",
      "name": "1,000 different words met",
      "badge": "words",
      "label": "1,000",
      "step": 1,
      "done": 131,
      "target": 1000,
      "text": "131 of 1,000 words"
    }
  ],
  "groups": [
    {
      "key": "hours",
      "name": "All Japanese",
      "achievements": [
        {
          "key": "hours:100",
          "name": "100 hours of Japanese",
          "badge": "road",
          "label": "100",
          "step": 1,
          "done": 25,
          "target": 100,
          "text": "25 of 100 hours"
        },
        {
          "key": "hours:500",
          "name": "500 hours of Japanese",
          "badge": "road",
          "label": "500",
          "step": 2,
          "done": 25,
          "target": 500,
          "text": "25 of 500 hours"
        },
        {
          "key": "hours:1000",
          "name": "1,000 hours of Japanese",
          "badge": "road",
          "label": "1,000",
          "step": 3,
          "done": 25,
          "target": 1000,
          "text": "25 of 1,000 hours"
        },
        {
          "key": "hours:2000",
          "name": "2,000 hours of Japanese",
          "badge": "road",
          "label": "2,000",
          "step": 4,
          "done": 25,
          "target": 2000,
          "text": "25 of 2,000 hours"
        },
        {
          "key": "hours:3000",
          "name": "3,000 hours of Japanese",
          "badge": "road",
          "label": "3,000",
          "step": 5,
          "done": 25,
          "target": 3000,
          "text": "25 of 3,000 hours"
        },
        {
          "key": "hours:4000",
          "name": "4,000 hours of Japanese",
          "badge": "road",
          "label": "4,000",
          "step": 6,
          "done": 25,
          "target": 4000,
          "text": "25 of 4,000 hours"
        },
        {
          "key": "hours:5000",
          "name": "5,000 hours of Japanese",
          "badge": "road",
          "label": "5,000",
          "step": 7,
          "done": 25,
          "target": 5000,
          "text": "25 of 5,000 hours"
        }
      ]
    },
    {
      "key": "kinds",
      "name": "Time by Activity",
      "achievements": [
        {
          "key": "visual_novels:100",
          "name": "100 hours of visual novels",
          "badge": "visual_novels",
          "label": "100 h",
          "step": 1,
          "done": 19,
          "target": 100,
          "text": "19 of 100 hours"
        },
        {
          "key": "visual_novels:1000",
          "name": "1,000 hours of visual novels",
          "badge": "visual_novels",
          "label": "1,000 h",
          "step": 2,
          "done": 19,
          "target": 1000,
          "text": "19 of 1,000 hours"
        },
        {
          "key": "watching:100",
          "name": "100 hours of watching",
          "badge": "watching",
          "label": "100 h",
          "step": 1,
          "done": 5,
          "target": 100,
          "text": "5 of 100 hours"
        },
        {
          "key": "watching:1000",
          "name": "1,000 hours of watching",
          "badge": "watching",
          "label": "1,000 h",
          "step": 2,
          "done": 5,
          "target": 1000,
          "text": "5 of 1,000 hours"
        },
        {
          "key": "anki:100",
          "name": "100 hours of Anki",
          "badge": "anki",
          "label": "100 h",
          "step": 1,
          "done": 0,
          "target": 100,
          "text": "0 of 100 hours"
        },
        {
          "key": "anki:1000",
          "name": "1,000 hours of Anki",
          "badge": "anki",
          "label": "1,000 h",
          "step": 2,
          "done": 0,
          "target": 1000,
          "text": "0 of 1,000 hours"
        }
      ]
    },
    {
      "key": "reading",
      "name": "Characters, Words, and Kanji",
      "achievements": [
        {
          "key": "characters:1000000",
          "name": "1 million characters read",
          "badge": "characters",
          "label": "1 M",
          "step": 1,
          "done": 122000,
          "target": 1000000,
          "text": "122,000 of 1,000,000 characters"
        },
        {
          "key": "characters:5000000",
          "name": "5 million characters read",
          "badge": "characters",
          "label": "5 M",
          "step": 2,
          "done": 122000,
          "target": 5000000,
          "text": "122,000 of 5,000,000 characters"
        },
        {
          "key": "words:1000",
          "name": "1,000 different words met",
          "badge": "words",
          "label": "1,000",
          "step": 1,
          "done": 131,
          "target": 1000,
          "text": "131 of 1,000 words"
        },
        {
          "key": "words:10000",
          "name": "10,000 different words met",
          "badge": "words",
          "label": "10,000",
          "step": 2,
          "done": 131,
          "target": 10000,
          "text": "131 of 10,000 words"
        },
        {
          "key": "kanji:500",
          "name": "500 jōyō kanji known",
          "badge": "kanji",
          "label": "500",
          "step": 1,
          "done": 3,
          "target": 500,
          "text": "3 of 500 kanji"
        },
        {
          "key": "kanji:1000",
          "name": "1,000 jōyō kanji known",
          "badge": "kanji",
          "label": "1,000",
          "step": 2,
          "done": 3,
          "target": 1000,
          "text": "3 of 1,000 kanji"
        },
        {
          "key": "kanji:2136",
          "name": "All 2,136 jōyō kanji known",
          "badge": "kanji",
          "label": "2,136",
          "step": 3,
          "done": 3,
          "target": 2136,
          "text": "3 of 2,136 kanji"
        }
      ]
    },
    {
      "key": "cards",
      "name": "Anki",
      "achievements": [
        {
          "key": "cards:50000",
          "name": "50,000 cards reviewed",
          "badge": "cards",
          "label": "50,000",
          "step": 1,
          "done": 1614,
          "target": 50000,
          "text": "1,614 of 50,000 cards"
        },
        {
          "key": "cards:100000",
          "name": "100,000 cards reviewed",
          "badge": "cards",
          "label": "100,000",
          "step": 2,
          "done": 1614,
          "target": 100000,
          "text": "1,614 of 100,000 cards"
        },
        {
          "key": "cards:250000",
          "name": "250,000 cards reviewed",
          "badge": "cards",
          "label": "250,000",
          "step": 3,
          "done": 1614,
          "target": 250000,
          "text": "1,614 of 250,000 cards"
        },
        {
          "key": "known:1000",
          "name": "1,000 cards known",
          "badge": "known",
          "label": "1,000",
          "step": 1,
          "done": 818,
          "target": 1000,
          "text": "818 of 1,000 cards"
        },
        {
          "key": "known:5000",
          "name": "5,000 cards known",
          "badge": "known",
          "label": "5,000",
          "step": 2,
          "done": 818,
          "target": 5000,
          "text": "818 of 5,000 cards"
        },
        {
          "key": "known:10000",
          "name": "10,000 cards known",
          "badge": "known",
          "label": "10,000",
          "step": 3,
          "done": 818,
          "target": 10000,
          "text": "818 of 10,000 cards"
        }
      ]
    },
    {
      "key": "days",
      "name": "Days",
      "achievements": [
        {
          "key": "streak:30",
          "name": "30 days in a row",
          "badge": "streak",
          "label": "30",
          "step": 1,
          "done": 12,
          "target": 30,
          "text": "12 of 30 days"
        },
        {
          "key": "streak:100",
          "name": "100 days in a row",
          "badge": "streak",
          "label": "100",
          "step": 2,
          "done": 12,
          "target": 100,
          "text": "12 of 100 days"
        },
        {
          "key": "streak:365",
          "name": "365 days in a row",
          "badge": "streak",
          "label": "365",
          "step": 3,
          "done": 12,
          "target": 365,
          "text": "12 of 365 days"
        },
        {
          "key": "days:500",
          "name": "500 days with Japanese",
          "badge": "days",
          "label": "500",
          "step": 1,
          "done": 12,
          "target": 500,
          "text": "12 of 500 days"
        },
        {
          "key": "days:1000",
          "name": "1,000 days with Japanese",
          "badge": "days",
          "label": "1,000",
          "step": 2,
          "done": 12,
          "target": 1000,
          "text": "12 of 1,000 days"
        },
        {
          "key": "days:2000",
          "name": "2,000 days with Japanese",
          "badge": "days",
          "label": "2,000",
          "step": 3,
          "done": 12,
          "target": 2000,
          "text": "12 of 2,000 days"
        },
        {
          "key": "year:300",
          "name": "300 days with Japanese in one year",
          "badge": "year",
          "label": "300",
          "step": 1,
          "done": 12,
          "target": 300,
          "text": "12 of 300 days this year"
        }
      ]
    },
    {
      "key": "titles",
      "name": "Titles",
      "achievements": [
        {
          "key": "first:visual_novels",
          "name": "First visual novel",
          "badge": "visual_novels",
          "label": "First",
          "step": 1,
          "day": "2026-12-07",
          "new": false,
          "title": "Summer Pockets",
          "title_id": "f53357df1e8e4d48",
          "cover": {
            "small": "/api/v1/titles/f53357df1e8e4d48/cover?size=small&v=b7220911ce70",
            "medium": "/api/v1/titles/f53357df1e8e4d48/cover?size=medium&v=b7220911ce70",
            "large": "/api/v1/titles/f53357df1e8e4d48/cover?size=large&v=b7220911ce70",
            "width": 420,
            "height": 600,
            "own": false,
            "source": {
              "id": "jiten",
              "name": "Jiten",
              "url": "https://jiten.moe/decks/media/78/detail",
              "licence": null
            }
          }
        },
        {
          "key": "first:watching",
          "name": "First show",
          "badge": "watching",
          "label": "First",
          "step": 1,
          "day": "2026-12-07",
          "new": false,
          "title": "Yuru Camp 3",
          "title_id": "aeef7071597bc179",
          "cover": null
        },
        {
          "key": "title:100",
          "name": "100 hours in one title",
          "badge": "hourglass",
          "label": "100 h",
          "step": 1,
          "done": 19,
          "target": 100,
          "text": "19 of 100 hours"
        }
      ]
    },
    {
      "key": "japan",
      "name": "Japan by Numbers",
      "achievements": [
        {
          "key": "japan:fuji",
          "name": "To the top of Fuji",
          "badge": "fuji",
          "label": "",
          "step": 1,
          "what": "3,776 hours of Japanese, one for each metre of the mountain",
          "done": 25,
          "target": 3776,
          "text": "25 of 3,776 hours"
        },
        {
          "key": "japan:tower",
          "name": "Up the tallest tower",
          "badge": "tower",
          "label": "",
          "step": 1,
          "what": "634 days with a visual novel, one for each metre of the tallest tower in Japan",
          "done": 12,
          "target": 634,
          "text": "12 of 634 days"
        },
        {
          "key": "japan:prefectures",
          "name": "All 47 prefectures",
          "badge": "map",
          "label": "",
          "step": 1,
          "what": "47 titles with two hours or more, one for each prefecture",
          "done": 2,
          "target": 47,
          "text": "2 of 47 titles"
        },
        {
          "key": "japan:kyoto",
          "name": "The road to Kyoto",
          "badge": "bridge",
          "label": "",
          "step": 1,
          "what": "53 days in a row, one for each stop on the old road from Edo",
          "done": 12,
          "target": 53,
          "text": "12 of 53 days"
        },
        {
          "key": "japan:cranes",
          "name": "A thousand cranes",
          "badge": "crane",
          "label": "",
          "step": 1,
          "what": "1,000 cards made from what you read and watched",
          "done": 36,
          "target": 1000,
          "text": "36 of 1,000 cards"
        },
        {
          "key": "finished:seven",
          "name": "The seven lucky gods",
          "badge": "ship",
          "label": "",
          "step": 1,
          "what": "Seven titles finished, one for each god on the treasure ship",
          "done": 0,
          "target": 7,
          "text": "0 of 7 titles"
        }
      ]
    },
    {
      "key": "year",
      "name": "Through the Year",
      "achievements": [
        {
          "key": "on:seasons",
          "name": "Four seasons",
          "badge": "leaf",
          "label": "",
          "step": 1,
          "what": "Japanese in spring, summer, autumn, and winter of one year",
          "done": 1,
          "target": 4,
          "text": "1 of 4 seasons this year"
        },
        {
          "key": "on:cat_day",
          "name": "Cat Day",
          "badge": "cat",
          "label": "",
          "step": 1,
          "what": "Japanese on 22 February, when 2/22 sounds like nyan nyan nyan"
        },
        {
          "key": "on:star_festival",
          "name": "Star festival",
          "badge": "stars",
          "label": "",
          "step": 1,
          "what": "Japanese on 7 July, when two stars meet across the Milky Way"
        }
      ]
    },
    {
      "key": "moments",
      "name": "Moments",
      "achievements": [
        {
          "key": "moment:long_day",
          "name": "The long day",
          "badge": "clock",
          "label": "",
          "step": 1,
          "what": "8 hours of Japanese in one day",
          "done": 2,
          "target": 8,
          "text": "2 of 8 hours"
        },
        {
          "key": "moment:early",
          "name": "Before the birds",
          "badge": "sunrise",
          "label": "",
          "step": 1,
          "what": "Japanese between 4 and 6 in the morning"
        },
        {
          "key": "moment:five_kinds",
          "name": "Five petals",
          "badge": "blossom",
          "label": "",
          "step": 1,
          "what": "Five activities in one day",
          "done": 3,
          "target": 5,
          "text": "3 of 5 activities"
        },
        {
          "key": "moment:lunch",
          "name": "Lunch break",
          "badge": "lunch",
          "label": "",
          "step": 1,
          "what": "Japanese between 12 and 1 at midday on five days of one week",
          "done": 0,
          "target": 5,
          "text": "0 of 5 days"
        },
        {
          "key": "moment:hooked",
          "name": "Can’t put it down",
          "badge": "magnet",
          "label": "",
          "step": 1,
          "what": "The same title seven days in a row",
          "day": "2026-12-13",
          "new": false,
          "title": "Summer Pockets",
          "title_id": "f53357df1e8e4d48",
          "cover": {
            "small": "/api/v1/titles/f53357df1e8e4d48/cover?size=small&v=b7220911ce70",
            "medium": "/api/v1/titles/f53357df1e8e4d48/cover?size=medium&v=b7220911ce70",
            "large": "/api/v1/titles/f53357df1e8e4d48/cover?size=large&v=b7220911ce70",
            "width": 420,
            "height": 600,
            "own": false,
            "source": {
              "id": "jiten",
              "name": "Jiten",
              "url": "https://jiten.moe/decks/media/78/detail",
              "licence": null
            }
          }
        },
        {
          "key": "finished:week",
          "name": "Cover to cover",
          "badge": "covers",
          "label": "",
          "step": 1,
          "what": "A title begun and finished within a week"
        },
        {
          "key": "finished:year",
          "name": "Good things take time",
          "badge": "snail",
          "label": "",
          "step": 1,
          "what": "A title finished a year or more after you began it"
        }
      ]
    }
  ]
}
```

| Field | |
|---|---|
| `on` | `false` if you have hidden them. Then everything else is empty |
| `earned` | How many you have |
| `secrets` | How many are left that aren't named before they are earned |
| `latest` | The last four, the last one first |
| `nearest` | Up to three that have the most of their way behind them |
| `groups` | All of them by kind, those that aren't earned too. One that your log has nothing for, such as cards without Anki, isn't there |
| `key` | Stays the same for good |
| `badge`, `label` | Which drawing the pages have for it, and the few signs on it. `label` can be empty |
| `step` | Which step of its kind it is, 1 for the lowest: 100 hours are 1, and 500 are 2 |
| `what` | What it takes. Only if the name doesn't say it |
| `day`, `new` | Only if it is earned: when, and whether no page has shown it yet |
| `title`, `title_id`, `cover` | Only if one title earned it. `cover` as [here](#covers-and-facts), or `null` |
| `done`, `target`, `text` | Only if it isn't earned and has a number. Hours are whole ones |

**For a week, a month or a year,** take those of `groups` with a `day` in it.

### `POST /achievements/seen`

Tells Michi which achievements a page or a device has shown, so that they leave `achievements_new`. Send the keys that were really shown. One that isn't earned is refused, and then none is noted. Sending one twice is fine. The answer has those that are still new.

```sh
curl "$MICHI/api/v1/achievements/seen" \
  -d '{"keys": ["first:visual_novels"]}'
```

```json 200
{
  "achievements_new": []
}
```

## Activities

### `GET /recaps`

Each week that is over, the last one first. A new one is there on Monday at 04:00, so `?most=1` is what a bot can send that morning.

| Parameter | Meaning |
|---|---|
| `most` | How many, from 1 to 60. 12 if left out |
| `before` | Only weeks before the one with this day. To go on, send the last `from` of the answer |

```sh
curl "$MICHI/api/v1/recaps?most=1"
```

```json 200
{
  "recaps": [
    {
      "from": "2026-12-07",
      "to": "2026-12-13",
      "quiet": false,
      "text": "14 h 28 min of Japanese on 7 days.",
      "seconds": 52080,
      "days_with_time": 7,
      "best_day": {
        "day": "2026-12-13",
        "seconds": 7620
      },
      "activities": [
        {
          "id": "01a2b933-a858-7389-be2d-9ab194b5eb77",
          "name": "Visual novels",
          "colour": 1,
          "seconds": 42000
        },
        {
          "id": "01a2b933-a858-7389-be2d-9ab362d95a55",
          "name": "Watching",
          "colour": 3,
          "seconds": 10080
        }
      ],
      "titles": [
        {
          "id": "81f29c1c4a7acd1a",
          "title": "Summer Pockets",
          "activity": "Visual novels",
          "activity_id": "01a2b933-a858-7389-be2d-9ab194b5eb77",
          "cover": {
            "small": "/api/v1/titles/81f29c1c4a7acd1a/cover?size=small&v=b7220911ce70",
            "medium": "/api/v1/titles/81f29c1c4a7acd1a/cover?size=medium&v=b7220911ce70",
            "large": "/api/v1/titles/81f29c1c4a7acd1a/cover?size=large&v=b7220911ce70",
            "width": 420,
            "height": 600,
            "own": false,
            "source": {
              "id": "jiten",
              "name": "Jiten",
              "url": "https://jiten.moe/decks/media/78/detail",
              "licence": null
            }
          },
          "days": 7,
          "seconds": 42000,
          "characters": 70000
        },
        {
          "id": "cd3d9ba8c100bb47",
          "title": "Yuru Camp 3",
          "activity": "Watching",
          "activity_id": "01a2b933-a858-7389-be2d-9ab362d95a55",
          "cover": null,
          "days": 7,
          "seconds": 10080,
          "characters": 0
        }
      ],
      "titles_in_all": 2,
      "characters": 70000,
      "cards": 924,
      "cards_mined": 21,
      "milestones": [
        {
          "key": "day_at_goal",
          "name": "First day at goal",
          "day": "2026-12-07",
          "reached_at": "2026-12-07T21:23:00+00:00"
        },
        {
          "key": "streak:3",
          "name": "3 days in a row",
          "day": "2026-12-09",
          "reached_at": "2026-12-09T21:21:00+00:00"
        },
        {
          "key": "hours:10",
          "name": "10 hours of Japanese",
          "day": "2026-12-11",
          "reached_at": "2026-12-11T21:09:00+00:00"
        },
        {
          "key": "streak:7",
          "name": "7 days in a row",
          "day": "2026-12-13",
          "reached_at": "2026-12-13T21:17:00+00:00"
        }
      ],
      "better": {
        "kind": "kanji",
        "text": "You know 1 more kanji than the week before."
      }
    }
  ],
  "more": false
}
```

| Field | Meaning |
|---|---|
| `text` | The week in a sentence. Never what wasn't done |
| `quiet` | Less than an hour. The sentence is then a short, kind one, and pages leave the numbers out |
| `best_day` | `null` if only one day had some time |
| `titles` | The five with the most time, of `titles_in_all`. Names such as “YouTube” aren't in here; `activities` has their time |
| `milestones` | Those reached in that week, without the best week, which `better` has |
| `better` | One thing that got better, or `null`. [GOALS.md](GOALS.md#recaps) has the list |
| `more` | Whether there are weeks before the last one here |

Nothing of it is stored, so a corrected entry corrects the recap of its week.

### `GET /wrapped`

A month, a year or any days as cards to turn, one fact on each. The parameters are those of [`/stats/summary`](#get-statssummary): `range` with `anchor`, or `from` and `to`.

```sh
curl "$MICHI/api/v1/wrapped?from=2026-12-16&to=2026-12-18"
```

```json 200
{
  "range": "days",
  "from": "2026-12-16",
  "to": "2026-12-18",
  "name": "16 – 18 December 2026",
  "over": false,
  "cards": [
    {
      "kind": "time",
      "lead": "You spent",
      "big": "6 h 29 min",
      "after": "with Japanese, on 3 days.",
      "hidden": null,
      "by": "day",
      "rows": [
        {
          "from": "2026-12-16",
          "to": "2026-12-16",
          "value": 7800
        },
        {
          "from": "2026-12-17",
          "to": "2026-12-17",
          "value": 7860
        },
        {
          "from": "2026-12-18",
          "to": "2026-12-18",
          "value": 7680
        }
      ]
    },
    {
      "kind": "title",
      "lead": "You spent the most time with",
      "big": "Summer Pockets",
      "after": "4 h 28 min on 3 days.",
      "hidden": {
        "lead": "One title had",
        "big": "4 h 28 min",
        "after": "of your time, on 3 days."
      },
      "titles": [
        {
          "id": "1a20c392774a64be",
          "title": "Summer Pockets",
          "activity": "Visual novels",
          "activity_id": "01a2b947-4595-7519-bae4-469fb06108cc",
          "cover": {
            "small": "/api/v1/titles/1a20c392774a64be/cover?size=small&v=b7220911ce70",
            "medium": "/api/v1/titles/1a20c392774a64be/cover?size=medium&v=b7220911ce70",
            "large": "/api/v1/titles/1a20c392774a64be/cover?size=large&v=b7220911ce70",
            "width": 420,
            "height": 600,
            "own": false,
            "source": {
              "id": "jiten",
              "name": "Jiten",
              "url": "https://jiten.moe/decks/media/78/detail",
              "licence": null
            }
          },
          "colours": {
            "light": {
              "ground": "#d1d1d1",
              "track": "#b6b6b6",
              "ink": "#242424",
              "quiet": "#3d3d3d",
              "fill": "#5d5d5d",
              "spark": "#f2bb31",
              "on_spark": "#2d1f01",
              "wall": "#4d4d4d",
              "on_wall": "#f3f3f3"
            },
            "dark": {
              "ground": "#191919",
              "track": "#343434",
              "ink": "#eeeeee",
              "quiet": "#c4c4c4",
              "fill": "#aeaeae",
              "spark": "#f2bb31",
              "on_spark": "#2d1f01",
              "wall": "#3a3a3a",
              "on_wall": "#f3f3f3"
            }
          },
          "seconds": 16080,
          "characters": 31100,
          "days": 3
        }
      ]
    },
    {
      "kind": "characters",
      "lead": "You read",
      "big": "31,100",
      "after": "characters.",
      "hidden": null,
      "novels": 0,
      "by": "day",
      "rows": [
        {
          "from": "2026-12-16",
          "to": "2026-12-16",
          "value": 10600
        },
        {
          "from": "2026-12-17",
          "to": "2026-12-17",
          "value": 10700
        },
        {
          "from": "2026-12-18",
          "to": "2026-12-18",
          "value": 9800
        }
      ]
    },
    {
      "kind": "cards",
      "lead": "You reviewed",
      "big": "417 cards",
      "after": "on 3 days.",
      "hidden": null,
      "by": "day",
      "rows": [
        {
          "from": "2026-12-16",
          "to": "2026-12-16",
          "value": 138
        },
        {
          "from": "2026-12-17",
          "to": "2026-12-17",
          "value": 139
        },
        {
          "from": "2026-12-18",
          "to": "2026-12-18",
          "value": 140
        }
      ]
    },
    {
      "kind": "all",
      "lead": "16 – 18 December 2026 so far",
      "big": "6 h 29 min",
      "after": "of Japanese.",
      "hidden": null,
      "numbers": [
        {
          "name": "Characters read",
          "text": "31,100"
        },
        {
          "name": "Cards reviewed",
          "text": "417"
        },
        {
          "name": "Days with Japanese",
          "text": "3"
        }
      ]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `name` | What these days are called: “December 2026”, “2026”, “9 – 15 March 2026”, “Everything so far” |
| `over` | Whether all of them are over. While they go on, say “so far” |
| `cards` | At most nine, in the order they are turned. Empty without any time |
| `lead`, `big`, `after` | The fact, with what comes before and after it. Together they are a sentence |
| `hidden` | **The same without the name of a title,** or `null` if the card has none. Use it for anything that is shared, and leave out `titles` as well |

Each `kind` has something to draw it from, and is there only from so much on:

| `kind` | With | From at least |
|---|---|---|
| `time` | `rows` of `value` in seconds, by `by`: day, week, month or year | a minute |
| `best_day` | `day`, and `days`: the seconds of each day from `from` on. Of more than 400 days, only its month | 7 days with time |
| `title` | `titles` with one, the one with the most time. `colours` are [those of its cover](#colours) | an hour |
| `characters` | `rows`, and `novels`: how many novels of 100,000 characters that is | 1,000 |
| `faster` | `speed`: characters an hour `now`, and `before` in as many days before these. `now_name` and `before_name` are what those times are called | 5 hours of reading in both, and 5% |
| `kanji` | `kanji`: those you knew for the first time in these days, the first one first. Also one whose card was set back later, and not one that was only learned again. At most 3,000 | 3 |
| `cards` | `rows` | 100 |
| `words` | `rows`. Not if counting words began less than 30 days before: then nearly every word is new | 10 |
| `when` | `hours`: all 24, from the one a day starts with, and their seconds in all | 14 days with time |
| `streak` | `streak`: `days`, `from`, `to`. The longest one within these days | 5 |
| `finished` | `titles`, at most 12 | 1 |
| `all` | `numbers`: a `name` and a `text` for each | 2 other cards |

If more than seven would stand between `time` and `all`, the ones that are left out are, in this order: `words`, `cards`, `streak`, `best_day`, `characters`, `when`.

### `GET /activities`

All of them, archived ones too, in the order pages show them. `colour` is one of the eight colours of charts, from 0 to 7. `colours` are those of the pages about all titles, with the same fields as in [`GET /today`](#get-today).

```sh
curl "$MICHI/api/v1/activities"
```

```json 200
{
  "activities": [
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd2d6708365",
      "name": "Anki",
      "colour": 0,
      "builtin": "anki",
      "position": 0,
      "archived": false
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd3407f4c69",
      "name": "Visual novels",
      "colour": 1,
      "builtin": "visual_novels",
      "position": 1,
      "archived": false
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd4e6770c1f",
      "name": "Reading",
      "colour": 2,
      "builtin": "reading",
      "position": 2,
      "archived": false
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd58ae1c559",
      "name": "Watching",
      "colour": 3,
      "builtin": "watching",
      "position": 3,
      "archived": false
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd6defc28af",
      "name": "Listening",
      "colour": 4,
      "builtin": "listening",
      "position": 4,
      "archived": false
    },
    {
      "id": "01a2b5bd-90f0-716d-9f66-bcd77dd0222a",
      "name": "Study",
      "colour": 5,
      "builtin": "study",
      "position": 5,
      "archived": false
    }
  ],
  "colours": {
    "light": {
      "ground": "#e6eaef",
      "track": "#cbd3dc",
      "ink": "#13181e",
      "quiet": "#3d4753",
      "fill": "#095fb6",
      "spark": "#095fb6",
      "on_spark": "#ffffff",
      "wall": "#cfe0f3",
      "on_wall": "#0d2238"
    },
    "dark": {
      "ground": "#121418",
      "track": "#363d47",
      "ink": "#f4f6f8",
      "quiet": "#b4bcc7",
      "fill": "#52b4ff",
      "spark": "#52b4ff",
      "on_spark": "#06243c",
      "wall": "#1f3a57",
      "on_wall": "#f1f6fb"
    }
  }
}
```

`builtin` is set on the six that every Michi has. It stays the same when you rename one, so a device can use it as the name.

### `POST /activities`

| Field | |
|---|---|
| `name` | Needed. At most 60 characters, and not one that is there already |
| `colour` | 0 to 7. If left out, the first one that is free |

```sh
curl "$MICHI/api/v1/activities" -d '{"name": "Podcasts"}'
```

```json 201
{
  "id": "01a2b1c5-b9d0-7019-a1f3-1f61b8b9b509",
  "name": "Podcasts",
  "colour": 6,
  "builtin": null,
  "position": 6,
  "archived": false
}
```

### `PATCH /activities/{id}`

Changes `name`, `colour` or `archived`, whichever are sent. An archived activity keeps its time, and pages stop offering it. Activities can't be deleted.

```sh
curl -X PATCH "$MICHI/api/v1/activities/$ACTIVITY" \
  -d '{"colour": 7, "archived": true}'
```

```json 200
{
  "id": "01a2b1c5-b9d0-7019-a1f3-1f61b8b9b509",
  "name": "Podcasts",
  "colour": 7,
  "builtin": null,
  "position": 6,
  "archived": true
}
```

## Time

### An entry

| Field | Meaning |
|---|---|
| `activity`, `activity_id` | Its name and its ID |
| `start`, `end` | `end` is `null` while a timer runs |
| `seconds` | The time in it. Less than from `start` to `end` when the source leaves out time away |
| `characters`, `lines`, `cards_mined` | 0 if the source doesn't say |
| `source` | `added`, `timer`, `gsm`, `gromit`, `telly`, `lfg`, `anki`, `auto` (Tidepool's window rules) or `toggl` |
| `source_key` | The name the source gave it, or `null` |
| `edited` | You changed it, so its source no longer does |
| `deleted` | It doesn't count. It can be restored |

### `POST /entries`

| Field | |
|---|---|
| `activity` | Needed. A name, an ID, or a built-in key such as `visual_novels` |
| `title` | At most 500 characters |
| `start`, `end`, `minutes` | `start` and `end`, or one of them with `minutes`, or only `minutes` for time that ends now. At most 24 hours, and not in the future |
| `characters` | Characters read |
| `source_key` | A name the device chooses, so that sending an entry again adds nothing. Use a UUID, since all devices share the names |

```sh
curl "$MICHI/api/v1/entries" \
  -d '{"activity": "Reading", "title": "こころ",
       "start": "2026-12-18T19:10:00+00:00", "end": "2026-12-18T19:35:00+00:00",
       "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11"}'
```

```json 201
{
  "id": "01a2b1c5-b9ed-7057-b46a-588563a43194",
  "activity": "Reading",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f57ebc487e7",
  "title": "こころ",
  "start": "2026-12-18T19:10:00+00:00",
  "end": "2026-12-18T19:35:00+00:00",
  "seconds": 1500,
  "characters": 0,
  "lines": 0,
  "cards_mined": 0,
  "source": "added",
  "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11",
  "edited": false,
  "deleted": false
}
```

The same `source_key` again gets 200 and the entry as it is now, whatever else was sent. It stays changed or deleted if you did that in the meantime. So a phone that was offline can send its list until it gets an answer:

```sh
curl "$MICHI/api/v1/entries" \
  -d '{"activity": "Reading", "minutes": 25, "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11"}'
```

```json 200
{
  "id": "01a2b1c5-b9ed-7057-b46a-588563a43194",
  "activity": "Reading",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f57ebc487e7",
  "title": "こころ",
  "start": "2026-12-18T19:10:00+00:00",
  "end": "2026-12-18T19:35:00+00:00",
  "seconds": 1500,
  "characters": 0,
  "lines": 0,
  "cards_mined": 0,
  "source": "added",
  "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11",
  "edited": false,
  "deleted": false
}
```

### `PATCH /entries/{id}`

Changes `activity`, `title`, `start`, `end`, `minutes` or `characters`, whichever are sent. `minutes` alone keeps the start. After a change of time, all of the new length counts.

```sh
curl -X PATCH "$MICHI/api/v1/entries/$ENTRY" \
  -d '{"minutes": 20, "characters": 3100}'
```

```json 200
{
  "id": "01a2b1c5-b9ed-7057-b46a-588563a43194",
  "activity": "Reading",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f57ebc487e7",
  "title": "こころ",
  "start": "2026-12-18T19:10:00+00:00",
  "end": "2026-12-18T19:30:00+00:00",
  "seconds": 1200,
  "characters": 3100,
  "lines": 0,
  "cards_mined": 0,
  "source": "added",
  "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11",
  "edited": true,
  "deleted": false
}
```

### `DELETE /entries/{id}`

The entry stops counting, and its source doesn't bring it back. Deleting a running timer drops its time.

```sh
curl -X DELETE "$MICHI/api/v1/entries/$ENTRY"
```

```json 200
{
  "id": "01a2b1c5-b9ed-7057-b46a-588563a43194",
  "activity": "Reading",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f57ebc487e7",
  "title": "こころ",
  "start": "2026-12-18T19:10:00+00:00",
  "end": "2026-12-18T19:30:00+00:00",
  "seconds": 1200,
  "characters": 3100,
  "lines": 0,
  "cards_mined": 0,
  "source": "added",
  "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11",
  "edited": true,
  "deleted": true
}
```

### `POST /entries/{id}/restore`

Undoes a delete. Needs no body.

```sh
curl -X POST "$MICHI/api/v1/entries/$ENTRY/restore"
```

```json 200
{
  "id": "01a2b1c5-b9ed-7057-b46a-588563a43194",
  "activity": "Reading",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f57ebc487e7",
  "title": "こころ",
  "start": "2026-12-18T19:10:00+00:00",
  "end": "2026-12-18T19:30:00+00:00",
  "seconds": 1200,
  "characters": 3100,
  "lines": 0,
  "cards_mined": 0,
  "source": "added",
  "source_key": "6f0c1f0e-7f0b-4b52-9c37-0d5f3f0f7a11",
  "edited": true,
  "deleted": false
}
```

### `POST /timer/start`

Takes `activity` and `title`, as `POST /entries` does. Gets 409 if a timer is running already.

```sh
curl "$MICHI/api/v1/timer/start" \
  -d '{"activity": "listening", "title": "Nihongo con Teppei"}'
```

```json 201
{
  "id": "01a2b1c5-ba30-7260-9040-ca0bdf12f57d",
  "activity": "Listening",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f59a002904b",
  "title": "Nihongo con Teppei",
  "start": "2026-12-18T20:00:00+00:00",
  "end": null,
  "seconds": 0,
  "characters": 0,
  "lines": 0,
  "cards_mined": 0,
  "source": "timer",
  "source_key": null,
  "edited": false,
  "deleted": false
}
```

To change the start, use `PATCH /entries/{id}`.

### `POST /timer/stop`

Needs no body. Gets 409 if no timer is running. If the timer ran on by mistake, stop it and then change its `end`.

```sh
curl -X POST "$MICHI/api/v1/timer/stop"
```

```json 200
{
  "id": "01a2b1c5-ba30-7260-9040-ca0bdf12f57d",
  "activity": "Listening",
  "activity_id": "01a2b1c5-b920-75ce-b985-1f59a002904b",
  "title": "Nihongo con Teppei",
  "start": "2026-12-18T20:00:00+00:00",
  "end": "2026-12-18T20:25:00+00:00",
  "seconds": 1500,
  "characters": 0,
  "lines": 0,
  "cards_mined": 0,
  "source": "timer",
  "source_key": null,
  "edited": false,
  "deleted": false
}
```

## Data from other apps

### `POST /words`

Counts the words and the [kanji](#get-kanji) in the file of GameSentenceMiner (`gsm.db`) or LearnFromGames (`lfg.db`), to read the past. **Nothing else changes:** no time, no characters, no cards. Michi sees by itself which of the two it is. The file goes into the field `file`, at most 50 MB; a larger one can be read on the server with `michi words gsm.db`.

```sh
curl "$MICHI/api/v1/words" -F file=@lfg.db
```

```json 200
{
  "source": "lfg",
  "lines": 3,
  "characters": 30,
  "new_words": 4,
  "text_kept": 0,
  "problems": [],
  "note": "3 lines with 30 characters, and 4 new words."
}
```

- **A line counts once.** Sending a file again only adds what is new in it. That goes for lines that came through `/ingest` too, and for those of LearnFromGames that GameSentenceMiner has copies of.
- **The file is deleted after it was read.** The text of its lines is kept only if you [want that](#the-text-of-lines). `text_kept` is how many lines have theirs now and hadn't before. That can be lines whose words were counted long ago: they get their text and count no second time.
- A day that was read later than others can make a word older: it is then new on the earlier day.
- 400 says what is wrong with the file, 409 that the same lines came from somewhere else at that moment, and 501 that Michi has no dictionary.

### The text of lines

Michi keeps the text of lines from GameSentenceMiner, LearnFromGames and LearnFromGames Desktop only if `keep_lines` is on in the [settings](#patch-settings). It is off until somebody switches it on. **Whoever can call Michi can then read the lines, and they are in every copy of its database.** [INGEST.md](INGEST.md#the-text-of-lines) has the rules.

```sh
curl -X PATCH "$MICHI/api/v1/settings" \
  -d '{"keep_lines": true}'
```

```json 200
{
  "rollover_hour": 4,
  "time_zone": "Europe/London",
  "look_up": true,
  "explicit_covers": false,
  "keep_lines": true,
  "achievements": true
}
```

The file from above, once more. Its words were counted, and now its lines are kept:

```sh
curl "$MICHI/api/v1/words" -F file=@lfg.db
```

```json 200
{
  "source": "lfg",
  "lines": 0,
  "characters": 0,
  "new_words": 0,
  "text_kept": 3,
  "problems": [],
  "note": "Added the text of 3 lines. The words were there already."
}
```

### `GET /lines`

Whether lines are kept (`keep`), how many there are, and the first and last day they are from. There can be some while `keep` is `false`: those from before it was switched off.

```sh
curl "$MICHI/api/v1/lines"
```

```json 200
{
  "keep": true,
  "lines": 3,
  "first_day": "2026-12-18",
  "last_day": "2026-12-18"
}
```

### `POST /lines/search`

The kept lines that have `search` in them, the newest first. Parts with a space between them all have to be there, in any order. Large and small letters, ａ and a, and ア and あ are the same; nothing else is. `most` is how many come at once, 20 if it isn't sent and at most 200. `skip` leaves out so many at the start, for the next page.

This only reads, but it is a `POST`, so that what is looked for isn't in an address, which a proxy may write down. A token that can only read is refused here.

```sh
curl "$MICHI/api/v1/lines/search" \
  -d '{"search": "海 青", "most": 1}'
```

```json 200
{
  "lines": 3,
  "skip": 0,
  "found": [
    {
      "id": 3,
      "at": "2026-12-18T16:00:10+00:00",
      "day": "2026-12-18",
      "source": "lfg",
      "text": "夏の海は、とても青いね。",
      "marks": [
        [
          2,
          1
        ],
        [
          8,
          1
        ]
      ],
      "title": "ドラゴンクエスト",
      "activity_id": "01a2b89f-5044-7003-a834-0bd047a6b8a4",
      "title_id": null,
      "cover": null
    }
  ],
  "words": []
}
```

| Field | |
|---|---|
| `lines` | How many there are in all |
| `found` | One page of them. `at` is the time with its offset, and `day` the day it counts for. `title`, `title_id` and `cover` are as in [`/stats/words`](#get-statswords) |
| `marks` | Where what was asked for stands in `text`: the first character and how many, counted from 0. They are whole characters (Unicode code points), so in JavaScript use `[...text]` |
| `words` | On the first page only: your words that are written just like `search`, and are in kept lines. A search for 食べる doesn't find 食べた, but the word does |

### `GET /words/{id}/lines`

The kept lines a word is in, in any of its forms, the newest first. The ID comes from `/lines/search` or from `to_learn` in [`/stats/words`](#get-statswords). It is good for a short time only: counting again can give a word another one. `skip` and `most` are as above.

```sh
curl "$MICHI/api/v1/words/132/lines?most=1"
```

```json 200
{
  "id": 132,
  "word": "とても",
  "times": 3,
  "times_in_lines": 3,
  "lines": 3,
  "skip": 0,
  "found": [
    {
      "id": 3,
      "at": "2026-12-18T16:00:10+00:00",
      "day": "2026-12-18",
      "source": "lfg",
      "text": "夏の海は、とても青いね。",
      "marks": [
        [
          5,
          3
        ]
      ],
      "title": "ドラゴンクエスト",
      "activity_id": "01a2b89f-5044-7003-a834-0bd047a6b8a4",
      "title_id": null,
      "cover": null
    }
  ]
}
```

`times` is how often you met it in all, `times_in_lines` how many of those are in kept lines, and `lines` how many lines that are. The others came without their text, or before it was kept. 404 if there is no such word.

### `POST /lines/recount`

Finds the words of all kept lines again, for when Michi has become better at it, and corrects every count. `changed` is the number of lines with other words than before; if nothing is different, every number stays. Words from lines without their text are left as they are, since nothing says which line they are from. A hundred thousand lines take about 12 seconds, and other calls are answered in between. If it stops halfway, no line counts twice; call it again. 501 without a dictionary.

```sh
curl -X POST "$MICHI/api/v1/lines/recount"
```

```json 200
{
  "lines": 3,
  "changed": 0,
  "new_words": 0,
  "note": "3 lines counted again, and every number is as before."
}
```

### `DELETE /lines`

Deletes the text of every line. **This can't be undone.** All counts stay, and so does the setting. The database file is written anew, so nothing of the text is left in it (`clean`); that takes a few seconds with a large one, and other calls wait. Copies of the database from before still have the text.

```sh
curl -X DELETE "$MICHI/api/v1/lines"
```

```json 200
{
  "deleted": 3,
  "clean": true,
  "keep": true,
  "note": "The text of 3 lines is deleted. The counts of words stay."
}
```

Switching the setting off keeps no new lines, and leaves those there are:

```sh
curl -X PATCH "$MICHI/api/v1/settings" \
  -d '{"keep_lines": false}'
```

```json 200
{
  "rollover_hour": 4,
  "time_zone": "Europe/London",
  "look_up": true,
  "explicit_covers": false,
  "keep_lines": false,
  "achievements": true
}
```

### `POST /ingest/{source}`

`source` is `gsm` (GameSentenceMiner), `telly`, `lfg` (LearnFromGames), `bsm` (LearnFromGames Desktop), `gromit` (Gromit Reader), `tidepool` or `anki`. Michi reads [Anki](#post-ingestanki) by itself. [INGEST.md](INGEST.md) says what is counted for each app.

A call sends one of these:

| Body | |
|---|---|
| The app's SQLite file | As `multipart/form-data`, in the field `file`. At most 50 MB. Send a copy made while the app is closed, or with `sqlite3 log.sqlite ".backup copy.sqlite"`, or its newest rows can be missing |
| `{"rows": […]}` | At most 1 MB for each call. Send more in several calls |
| Nothing | For Anki only |

**A row has the names and values of the columns in the app's own table**, in the units used there, so an app can send its rows as they are. Extra fields are ignored. `table` says which table a row is from; without it, it is from the first one in the list below. Rows can come in any order, a few at a time, and again: Michi remembers the lines it has and works the sessions out from all of them.

The answer:

| Field | |
|---|---|
| `added`, `updated`, `skipped` | Entries of this app that are new, that changed, and that are as before. All of its entries are counted, not only those the rows are about. For Tidepool, a day with subtitles counts as one too |
| `problems` | A sentence for each row that was left out, at most 50 |
| `note` | What Michi now has from the app |

- **Words are counted from `line_text`,** for GameSentenceMiner, LearnFromGames and LearnFromGames Desktop, if Michi has a [dictionary](DEPLOY.md#the-dictionary). A row with `chars` in its place adds none, and one can have both. The text is kept only if you [want that](#the-text-of-lines).
- **A line that comes again with another text** takes the place of the old one, if that was kept. One that LearnFromGames sends with `interface_text` 1 loses its text.
- **Kanji are counted from `line_text` too,** without a dictionary. An app that sends `chars` can send `kanji` next to it: the kanji of the line in any order, each as often as it is there, such as `"夏海青"`. That is best sorted, so that it says nothing about the line.
- **Sending something twice adds nothing.** Each entry has a `source_key`, such as `telly:episode:12@1797617700000`.
- **What you changed or deleted stays that way.** Such entries are skipped.
- **One bad row doesn't stop the others.**
- **A file also takes away** what was deleted in the app, from the first row in the file on. For Telly and LearnFromGames it only does with a token: they can be on several devices, and without one nothing says which of them a file is from. Rows never take anything away.
- **With or without a token** makes no difference to what an entry is. An app that sent its rows with one and sends them again without adds nothing.
- **An error leaves nothing behind.** The whole call is undone, and `/ingest/status` shows the error. 400 says what is wrong with the file or the rows, 413 that it is too large.

#### Telly

```sh
curl "$MICHI/api/v1/ingest/telly" -F file=@telly-log.sqlite
```

```json 200
{
  "added": 4,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "4 entries on 2 days, the last one on 2026-12-18. 9,300 characters and 3 cards mined."
}
```

| Table | Fields |
|---|---|
| `episodes_played` | `id`, `show_title`, `episode`, `started_at`, `ended_at` (Unix milliseconds), `seconds`, `lines`, `chars` |
| `cards_mined` | `note_id`, `show_title`, `episode`, `mined_at` (Unix milliseconds) |

```sh
curl "$MICHI/api/v1/ingest/telly" \
  -H 'Content-Type: application/json' -d '{"rows": [
    {"id": 5, "show_title": "Yuru Camp", "episode": 6, "started_at": 1797620400000, "ended_at": 1797621840000, "seconds": 1400, "lines": 290, "chars": 3500},
    {"table": "cards_mined", "note_id": 14, "show_title": "Yuru Camp", "episode": 6, "mined_at": 1797621000000}
  ]}'
```

```json 200
{
  "added": 1,
  "updated": 0,
  "skipped": 4,
  "problems": [],
  "note": "5 entries on 2 days, the last one on 2026-12-18. 12,800 characters and 4 cards mined."
}
```

#### GameSentenceMiner

```sh
curl "$MICHI/api/v1/ingest/gsm" -F file=@gsm.db
```

```json 200
{
  "added": 6,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "6 entries on 3 days, the last one on 2026-12-18. 210 characters and 3 cards mined."
}
```

| Table | Fields |
|---|---|
| `game_lines` | `id`, `timestamp` (Unix seconds), `line_text` or `chars`, `game_id`, `game_name`. If there are cards: `note_ids`, `screenshot_in_anki`, `audio_in_anki` |
| `games` | `id`, `title_original` (or `title_romaji`, `title_english`), `type`. For the [cover and facts](COVERS.md): `description`, `image` (Base64), `genres`, `links`, `release_date`, `character_count`, `vndb_id` |
| `stats_reading_breaks` | `id`, `timestamp` (Unix seconds) |
| `mobile_receipts` | `timestamp` (Unix seconds, the same as the line's), `session` |

An app that would rather not send the text can count the characters itself and send `chars`. Michi doesn't keep the text either way.

```sh
curl "$MICHI/api/v1/ingest/gsm" \
  -H 'Content-Type: application/json' -d '{"rows": [
    {"id": "e1", "timestamp": 1797622200.0, "line_text": "夏の海は、とても青いね。", "game_id": "g1", "note_ids": "[\"1794\"]"},
    {"id": "e2", "timestamp": 1797622208.5, "chars": 10, "game_id": "g1"}
  ]}'
```

```json 200
{
  "added": 1,
  "updated": 0,
  "skipped": 6,
  "problems": [],
  "note": "7 entries on 3 days, the last one on 2026-12-18. 230 characters and 4 cards mined."
}
```

#### LearnFromGames

```sh
curl "$MICHI/api/v1/ingest/lfg" -F file=@lfg.db
```

```json 200
{
  "added": 2,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "2 entries on 1 day, the last one on 2026-12-18. 30 characters and 2 cards mined."
}
```

| Table | Fields |
|---|---|
| `game_lines` | `id`, `timestamp` (Unix seconds), `line_text` or `chars`, `game_id`, `game_name`, `language`, `source`, `interface_text` |
| `games` | `id`, `title` |
| `cards` | `id`, `line_id`, `state`, `created_at` (Unix milliseconds). `game_id` if the line isn't sent |

```sh
curl "$MICHI/api/v1/ingest/lfg" \
  -H 'Content-Type: application/json' -d '{"rows": [
    {"id": "l7", "timestamp": 1797622800.0, "line_text": "夏の海は、とても青いね。", "game_id": "q", "language": "ja"},
    {"id": "l8", "timestamp": 1797622806.0, "line_text": "夏の海は、とても青いね。", "game_id": "q", "language": "ja"},
    {"table": "cards", "id": 5, "line_id": "l7", "state": "added", "created_at": 1797622803000}
  ]}'
```

```json 200
{
  "added": 1,
  "updated": 1,
  "skipped": 1,
  "problems": [],
  "note": "3 entries on 1 day, the last one on 2026-12-18. 50 characters and 3 cards mined."
}
```

#### LearnFromGames Desktop

```sh
curl "$MICHI/api/v1/ingest/bsm" -F file=@bsm.db
```

```json 200
{
  "added": 2,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "2 entries on 1 day, the last one on 2026-12-18. 36 characters and 2 cards mined."
}
```

| Table | Fields |
|---|---|
| `game_lines` | `id`, `timestamp` (Unix seconds), `line_text` or `chars`, `game_id`, `game_name`. `note_ids` if the app has it |
| `games` | `id`, `title_original` |
| `cards` | `id`, `line_id`, `state`, `created_at` (Unix milliseconds). `game_id` if the line isn't sent |

```sh
curl "$MICHI/api/v1/ingest/bsm" \
  -H 'Content-Type: application/json' -d '{"rows": [
    {"id": "b6", "timestamp": 1797616800.0, "line_text": "夏の海は、とても青いね。", "game_id": "q", "game_name": "Quest"},
    {"id": "b7", "timestamp": 1797616806.0, "line_text": "夏の海は、とても青いね。", "game_id": "q", "game_name": "Quest"},
    {"table": "cards", "id": 4, "line_id": "b7", "state": "added", "created_at": 1797616809000}
  ]}'
```

```json 200
{
  "added": 1,
  "updated": 1,
  "skipped": 1,
  "problems": [],
  "note": "3 entries on 1 day, the last one on 2026-12-18. 56 characters and 3 cards mined."
}
```

#### Gromit Reader

```sh
curl "$MICHI/api/v1/ingest/gromit" -F file=@reading-log.sqlite
```

```json 200
{
  "added": 4,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "4 entries on 2 days, the last one on 2026-12-18. 1,530 characters and 0 cards mined."
}
```

| Table | Fields |
|---|---|
| `pages_read` | `id`, `book_id`, `book_title`, `book_path`, `mode`, `chars`, `started_at` (Unix milliseconds), `duration_ms` |

```sh
curl "$MICHI/api/v1/ingest/gromit" \
  -H 'Content-Type: application/json' -d '{"rows": [
    {"id": 7, "book_id": "k", "book_title": "こころ", "mode": "reader", "chars": 410, "started_at": 1797613200000, "duration_ms": 75000}
  ]}'
```

```json 200
{
  "added": 1,
  "updated": 0,
  "skipped": 4,
  "problems": [],
  "note": "5 entries on 2 days, the last one on 2026-12-18. 1,940 characters and 0 cards mined."
}
```

#### Tidepool

```sh
curl "$MICHI/api/v1/ingest/tidepool" -F file=@tidepool.db
```

```json 200
{
  "added": 8,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "6 entries, the last one on 2026-12-18. 250 characters of subtitles."
}
```

| Table | Fields |
|---|---|
| `log_entries` | `id`, `activity` (its name) or `activity_id`, `title`, `start_at`, `end_at` (text, `2026-12-18T17:00:00.000Z`), `utc_offset_min`, `seconds`, `source`, `source_key`, `detail` (`chars`, `lines`, `mined`, `from`, `note`, `reviews`), `hidden` |
| `activities` | `id`, `name`, `builtin`. Only needed for rows with `activity_id` |
| `subtitle_counts` | `id`, `site`, `video_id`, `title`, `minute_at` (text), `utc_offset_min`, `chars`, `lines` |

A row with `hidden` above 0 takes its entry away again.

```sh
curl "$MICHI/api/v1/ingest/tidepool" \
  -H 'Content-Type: application/json' -d '{"rows": [
    {"id": "e9", "activity": "Podcasts", "title": "Nihongo con Teppei", "start_at": "2026-12-18T17:10:00.000Z", "end_at": "2026-12-18T17:40:00.000Z", "utc_offset_min": 0, "source": "added"},
    {"table": "subtitle_counts", "id": "s4", "site": "youtube", "video_id": "x3", "title": "Comprehensible Japanese", "minute_at": "2026-12-18T17:50:00.000Z", "utc_offset_min": 0, "chars": 140, "lines": 9}
  ]}'
```

```json 200
{
  "added": 1,
  "updated": 1,
  "skipped": 1,
  "problems": [],
  "note": "7 entries, the last one on 2026-12-18. 390 characters of subtitles."
}
```

### `GET /ingest/status`

`status` is `never`, `ok` or `error`, as the last run went. `detail` is a sentence to show next to it: what the source has, or what went wrong and what to do. `checked_at` is when Michi last looked. For Anki that can be later than the last run, because a look that finds nothing new isn't a run.

`last_run` is `null` before the first one. After that it has `started_at`, `finished_at`, `added`, `updated`, `skipped`, `ok` and `error`. While a run is going on, `finished_at` and `ok` are `null`.

```sh
curl "$MICHI/api/v1/ingest/status"
```

```json 200
{
  "sources": [
    {
      "source": "anki",
      "status": "never",
      "checked_at": null,
      "detail": null,
      "last_run": null
    },
    {
      "source": "gsm",
      "status": "ok",
      "checked_at": "2026-12-28T12:07:07+00:00",
      "detail": "7 entries on 3 days, the last one on 2026-12-18. 230 characters and 4 cards mined.",
      "last_run": {
        "started_at": "2026-12-28T12:07:07+00:00",
        "finished_at": "2026-12-28T12:07:07+00:00",
        "added": 1,
        "updated": 0,
        "skipped": 6,
        "ok": true,
        "error": null
      }
    },
    {
      "source": "telly",
      "status": "ok",
      "checked_at": "2026-12-28T12:07:07+00:00",
      "detail": "5 entries on 2 days, the last one on 2026-12-18. 12,800 characters and 4 cards mined.",
      "last_run": {
        "started_at": "2026-12-28T12:07:06+00:00",
        "finished_at": "2026-12-28T12:07:07+00:00",
        "added": 1,
        "updated": 0,
        "skipped": 4,
        "ok": true,
        "error": null
      }
    },
    {
      "source": "lfg",
      "status": "ok",
      "checked_at": "2026-12-28T12:07:07+00:00",
      "detail": "3 entries on 1 day, the last one on 2026-12-18. 50 characters and 3 cards mined.",
      "last_run": {
        "started_at": "2026-12-28T12:07:07+00:00",
        "finished_at": "2026-12-28T12:07:07+00:00",
        "added": 1,
        "updated": 1,
        "skipped": 1,
        "ok": true,
        "error": null
      }
    },
    {
      "source": "gromit",
      "status": "ok",
      "checked_at": "2026-12-28T12:07:07+00:00",
      "detail": "5 entries on 2 days, the last one on 2026-12-18. 1,940 characters and 0 cards mined.",
      "last_run": {
        "started_at": "2026-12-28T12:07:07+00:00",
        "finished_at": "2026-12-28T12:07:07+00:00",
        "added": 1,
        "updated": 0,
        "skipped": 4,
        "ok": true,
        "error": null
      }
    },
    {
      "source": "tidepool",
      "status": "ok",
      "checked_at": "2026-12-28T12:07:07+00:00",
      "detail": "7 entries, the last one on 2026-12-18. 390 characters of subtitles.",
      "last_run": {
        "started_at": "2026-12-28T12:07:07+00:00",
        "finished_at": "2026-12-28T12:07:07+00:00",
        "added": 1,
        "updated": 1,
        "skipped": 1,
        "ok": true,
        "error": null
      }
    },
    {
      "source": "bsm",
      "status": "ok",
      "checked_at": "2026-12-28T12:07:07+00:00",
      "detail": "3 entries on 1 day, the last one on 2026-12-18. 56 characters and 3 cards mined.",
      "last_run": {
        "started_at": "2026-12-28T12:07:07+00:00",
        "finished_at": "2026-12-28T12:07:07+00:00",
        "added": 1,
        "updated": 1,
        "skipped": 1,
        "ok": true,
        "error": null
      }
    }
  ]
}
```

### `POST /ingest/anki`

Reads Anki's collection from your sync server now. Michi also looks every 15 minutes, so a device needs this only right after a sync. Send no body. The answer comes when the reading is done, which takes about 3 seconds with 300,000 reviews.

```sh
curl -X POST "$MICHI/api/v1/ingest/anki"
```

```json 200
{
  "added": 4,
  "updated": 0,
  "skipped": 0,
  "problems": [],
  "note": "9 reviews on 3 days, the last one on 2026-12-18. 1 card known."
}
```

`added`, `updated` and `skipped` count sittings, the entries with the source `anki`. If the collection has no reviews yet, the status is still 200, and `note` says “0 reviews; collection has no review history yet.”

502 means that the collection couldn't be fetched or read, and 501 that Michi hasn't been told where it is. A body with `rows` or a file is refused with 400: a device can't choose which collection is read.

[INGEST.md](INGEST.md) explains what is read and what each number counts.

## Settings

### `GET /settings`

```sh
curl "$MICHI/api/v1/settings"
```

```json 200
{
  "rollover_hour": 4,
  "time_zone": "Europe/London",
  "look_up": true,
  "explicit_covers": false,
  "keep_lines": false,
  "achievements": true
}
```

`time_zone` is the one of today. `look_up` says whether Michi may ask other sites about titles, and `explicit_covers` whether it takes covers that are sexual, violent or not rated. `keep_lines` says whether it keeps [the text of lines](#the-text-of-lines).

### `PATCH /settings`

`rollover_hour` is the local hour a day starts at, from 0 to 23. Another one applies to earlier days too, so their totals and the streak can change. The cards of a day follow when Anki is read the next time.

`time_zone` is where you are from now on, such as `Asia/Tokyo` after a flight. Days start by the clock there from then on. The day of the move is shorter or longer, and earlier days keep what they had. An entry that comes with its own offset from UTC never needs it. A zone that is changed again within three hours, or changed back within a day, was a slip: it is taken out, as if it had never been set ([GOALS.md](GOALS.md#days-and-weeks)).

With `look_up` `false`, [no other site is asked](COVERS.md#what-leaves-the-server). The covers that are here stay.

With `explicit_covers` `true`, covers that are rated sexual or violent, or that nobody has rated, are taken and shown like others, for titles that are looked up from then on. It is `false` until it is set.

With `keep_lines` `true`, [the text of lines](#the-text-of-lines) is kept from then on. `false` keeps no new ones and leaves the others; `DELETE /lines` deletes them. It is `false` until it is set.

With `achievements` `false`, [achievements](#get-achievements) are hidden everywhere. Those that were earned stay, and nothing that was reached in the meantime is new afterwards. It is `true` until it is set.

```sh
curl -X PATCH "$MICHI/api/v1/settings" \
  -d '{"rollover_hour": 4}'
```

```json 200
{
  "rollover_hour": 4,
  "time_zone": "Europe/London",
  "look_up": true,
  "explicit_covers": false,
  "keep_lines": false,
  "achievements": true
}
```

### `GET /devices`

Every device with a token, the oldest first, also revoked ones. The tokens are never shown. `read_only` is true if one can only read. What calls without a token isn't in the list; `/ingest/status` says when each app last sent something.

```sh
curl "$MICHI/api/v1/devices"
```

```json 200
{
  "devices": [
    {
      "id": "01a2b3f0-8da2-77d3-83fe-dc6f00949b9f",
      "name": "Study bot",
      "created_at": "2026-12-01T12:00:00+00:00",
      "last_seen_at": null,
      "revoked_at": null,
      "read_only": false
    },
    {
      "id": "01a2b3f0-8da2-77d3-83fe-dc70940191fc",
      "name": "Desk display",
      "created_at": "2026-12-01T12:00:00+00:00",
      "last_seen_at": "2026-12-18T20:00:00+00:00",
      "revoked_at": null,
      "read_only": true
    },
    {
      "id": "01a2b3f0-8da3-73c9-ac03-c40f85b24001",
      "name": "Old bot",
      "created_at": "2026-12-01T12:00:00+00:00",
      "last_seen_at": null,
      "revoked_at": null,
      "read_only": false
    }
  ]
}
```

### `POST /devices/{id}/revoke`

Stops a token from working. This can't be undone. Revoking twice changes nothing. New tokens are made on the server only, with `michi token add`.

```sh
curl -X POST "$MICHI/api/v1/devices/$DEVICE/revoke"
```

```json 200
{
  "id": "01a2b3f0-8da3-73c9-ac03-c40f85b24001",
  "name": "Old bot",
  "created_at": "2026-12-01T12:00:00+00:00",
  "last_seen_at": null,
  "revoked_at": "2026-12-18T20:25:00+00:00",
  "read_only": false
}
```

### `GET /anki/decks`

The decks as Anki had them at the last reading. `counts` is false for one that was left out.

```sh
curl "$MICHI/api/v1/anki/decks"
```

```json 200
{
  "decks": [
    {
      "id": 100,
      "name": "Japanese::Mining",
      "cards": 4,
      "counts": true
    },
    {
      "id": 200,
      "name": "歴史",
      "cards": 1,
      "counts": true
    }
  ]
}
```

### `PATCH /anki/decks/{id}`

Leaves a deck out, or counts it again. This applies when Anki is read the next time, within 15 minutes.

```sh
curl -X PATCH "$MICHI/api/v1/anki/decks/200" \
  -d '{"counts": false}'
```

```json 200
{
  "id": 200,
  "name": "歴史",
  "cards": 1,
  "counts": false
}
```

### `GET /anki/note-types`

The note types of the cards that count, the one with the most notes first, and which field has the word. The [kanji](#get-kanji) and the [words on your cards](#get-statswords) come from that field.

```sh
curl "$MICHI/api/v1/anki/note-types"
```

```json 200
{
  "note_types": [
    {
      "id": 1794000000000,
      "name": "Mining",
      "notes": 3,
      "fields": [
        "Expression",
        "Reading",
        "Sentence"
      ],
      "field": "Expression",
      "chosen": false,
      "waits": false,
      "examples": [
        "海賊",
        "青い",
        "海"
      ]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `fields` | The names of its fields, in the order they have in Anki |
| `field` | The one with the word, or `null` if there is none |
| `chosen` | `false` if Michi found it by itself |
| `waits` | `true` if it was chosen after the last reading. It counts from the next one on |
| `examples` | The words of the newest notes, at most 3, to see whether it is the right field |

### `PATCH /anki/note-types/{id}`

Chooses the field with the word: the name of a field, or `null` if none has one. This applies when Anki is read the next time, within 15 minutes, and to all reviews of the past.

```sh
curl -X PATCH "$MICHI/api/v1/anki/note-types/1794000000000" \
  -d '{"field": "Expression"}'
```

```json 200
{
  "id": 1794000000000,
  "name": "Mining",
  "notes": 3,
  "fields": [
    "Expression",
    "Reading",
    "Sentence"
  ],
  "field": "Expression",
  "chosen": true,
  "waits": false,
  "examples": [
    "海賊",
    "青い",
    "海"
  ]
}
```
