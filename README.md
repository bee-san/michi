# Michi (道)

A self-hosted Japanese study tracker with goals, streaks and charts. It collects your reading, watching, gaming and Anki time from the apps you already use, and counts each minute once.

<a href="https://cdn.jsdelivr.net/gh/bee-san/michi@b81d4875b1068e03661a1fcb1c09645d8c6b7754/michi-readme-v1.mp4"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@b81d4875b1068e03661a1fcb1c09645d8c6b7754/michi-readme-v1.gif" width="830" alt="Michi, a Japanese study tracker: a visual novel is opened from the shelf and given a finish date, the day's goal fills up as study time comes in, charts and a kanji grid show the progress, and the novel ends up finished on the shelf. Click for the 44-second video."></a>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/today-dark.png">
  <img src="docs/pictures/today-light.png" alt="The page Today: a game with its cover and numbers, 2 h 15 min with the goal of 2 h reached, the time by activity, and this week day by day.">
</picture>

> [!WARNING]
> **Michi has no login. Never put it on the open internet.** Whoever can open it can read, change and delete your log. As it comes, only the machine it runs on can. To use it from your phone, put it in a private network such as Tailscale: [docs/DEPLOY.md](docs/DEPLOY.md#who-can-reach-it).

## Try it

You need a current [Rust](https://rustup.rs), a C compiler and Git. This opens a demo with a made-up log:

```sh
git clone https://github.com/bee-san/michi
cd michi
cargo run --example demo -- --story
```

Open <http://localhost:27899>. It is a Friday morning there. `curl -X POST localhost:27899/demo/next` moves the day on, in six steps, and `/demo/reset` begins it again. Nothing is kept when you stop it.

## Run it

```sh
cargo install --locked --path .
michi serve
```

Open <http://localhost:27800>. The log is one SQLite file, `~/.local/share/michi/michi.db`. Set your time zone and a goal, then connect your apps in Settings.

- **Anki:** start Michi with `MICHI_ANKI_DIR` set to the folder that has `collection.anki2` in it.
- **Words:** `deploy/dictionary.sh` downloads the dictionary that Michi counts words with (202 MB). Everything else works without it.
- **All the time, and from other devices:** [docs/DEPLOY.md](docs/DEPLOY.md).

Made for Linux. macOS and Windows aren't tested.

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

You can also add time by hand, run a timer, or use the [API](docs/API.md):

```sh
curl localhost:27800/api/v1/entries -d '{"activity": "reading", "title": "こころ", "minutes": 25}'
```

A bot can answer “how much did I read this week?” through [MCP](docs/MCP.md).

## More pictures

The titles and covers are invented, and so is the log.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/shelf-dark.png">
  <img src="docs/pictures/shelf-light.png" alt="The page Shelf: twelve covers with the time spent on each, and which are finished.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/charts-dark.png">
  <img src="docs/pictures/charts-light.png" alt="The page Charts for December: the time of each day by title.">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/kanji-dark.png">
  <img src="docs/pictures/kanji-light.png" alt="Every kanji by JLPT level, coloured by how well it is known.">
</picture>

## Privacy

- Your log stays in that one file. There is no account and no telemetry, and the pages load nothing from other servers.
- **To find covers, Michi sends the names of your titles** to Jiten, VNDB, TVmaze and Open Library. Settings › Covers and Facts switches that off. [What leaves the server](docs/COVERS.md#what-leaves-the-server)
- The text of what you read isn't kept unless you switch on “Keep the text of lines”. Words and kanji are counted either way.
- Michi makes no backups. [How to make one](docs/DEPLOY.md#backups)

## Commands

| Command | Does |
|---|---|
| `michi serve` | Runs the site and the API |
| `michi anki sync` | Reads Anki now. `michi anki decks`, `skip` and `count` choose the decks |
| `michi ingest telly FILE` | Reads the file of an app: `gsm`, `telly`, `lfg`, `bsm`, `gromit` or `tidepool` |
| `michi words gsm.db` | Counts the words in a file again, and leaves the log as it is |
| `michi token add "Study bot"` | Makes a token for a bot. `token list` and `token revoke` do the rest |

| Variable | Default | |
|---|---|---|
| `MICHI_DB` | `~/.local/share/michi/michi.db` | The database |
| `MICHI_BIND` | `127.0.0.1:27800` | The address to listen on. Read the warning above first |
| `MICHI_HOST` | `localhost` | The name in the address you open. Other names are refused |
| `MICHI_ANKI_DIR` | | The folder with Anki's collection. [More for Anki](docs/INGEST.md#how-it-is-read) |
| `MICHI_DICTIONARY` | `~/.local/share/michi/dictionary/system_core.dic` | The dictionary |

## Work on it

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build && python3 scripts/e2e.py
```

After a change to the pages, also run the [browser check](docs/UI.md#look-at-them-and-check-them). The tests run every example in `docs/API.md`; `MICHI_UPDATE_DOCS=1 cargo test --test docs` writes new answers into it.

[API](docs/API.md) · [MCP](docs/MCP.md) · [Apps](docs/INGEST.md) · [Goals](docs/GOALS.md) · [Covers](docs/COVERS.md) · [Database](docs/SCHEMA.md) · [Pages](docs/UI.md) · [Security](SECURITY.md)

## Licence

[GPL-3.0-or-later](LICENSE). The font, the kanji lists and some test data have licences of their own: [THIRD-PARTY.md](THIRD-PARTY.md).
