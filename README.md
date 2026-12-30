<h1 align="center"><picture><source media="(max-width: 600px)" srcset="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/header-phone.webp"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/header.webp" width="830" alt="Michi. The kanji 道 means road, and here is one, with books, games and shows standing along it."></picture></h1>

<p align="center"><b>Keeps track of the Japanese you read, watch, play and review, from the apps you already use.</b></p>

<p align="center">
  <a href="https://cdn.jsdelivr.net/gh/bee-san/michi@b81d4875b1068e03661a1fcb1c09645d8c6b7754/michi-readme-v1.mp4"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@b81d4875b1068e03661a1fcb1c09645d8c6b7754/michi-readme-v1.gif" width="830" alt="Michi, a Japanese study tracker: a visual novel is opened from the shelf and given a finish date, the day's goal fills up as study time comes in, charts and a kanji grid show the progress, and the novel ends up finished on the shelf. Click for the 44-second video."></a>
</p>

<a id="run-it"></a><a id="try-it"></a>

## Install

```sh
cargo install --locked --git https://github.com/bee-san/michi
michi serve
```

Then open <http://localhost:27800>.

<sub>You need [Rust](https://rustup.rs), a C compiler and Git. Made for Linux; macOS and Windows aren't tested. Just looking? [Try the demo](docs/INSTALL.md#try-the-demo).</sub>

> [!CAUTION]
> **Michi has no login. Never put it on the open internet.** Anyone who can open it can read, change and delete your log. Out of the box, only your own machine can. For your phone, [use a private network](docs/DEPLOY.md#who-can-reach-it).

## Give it to your AI

Paste this to an AI that can run commands on your machine:

```text
Set up Michi for me and connect yourself to it:
https://github.com/bee-san/michi/blob/main/docs/MCP.md
```

Then start a new chat and ask "how much did I read this week?", or say "log 40 minutes of reading".

## Every title gets its own page

<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/shelf.gif" width="830" alt="The shelf. A cover is pressed and glides to a page of its own, and the whole page takes on the colours of that cover: yellow for a novel about a tofu shop cat, green for a game about a bus, pink for an anime about noodles in space.">
</p>

## See where your month went

<p align="center">
  <picture><source media="(max-width: 600px)" srcset="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/calendar-phone.webp"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/calendar.webp" width="830" alt="Three weeks of October as a calendar. Each day is filled with the cover of what it had most of, up to the goal of that day, and has a tick if it got there."></picture>
</p>

## Count your kanji

<p align="center">
  <picture><source media="(max-width: 600px)" srcset="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/charts-phone.webp"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/charts.webp" width="830" alt="Three months of study time as coloured bars, one colour for each title, and school kanji as tiles, in a stronger colour the better each one is known."></picture>
</p>

## Get your month Wrapped

<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/wrapped.gif" width="830" alt="Wrapped for December, nine cards to swipe through: 41 hours and 20 minutes of Japanese, the biggest day, the title with the most time, 282,016 characters, 14% faster than in November, the busiest hour, 18 days in a row, a novel finished, and everything together. Each can be saved as a picture.">
</p>

## Collect the stamps

<p align="center">
  <picture><source media="(max-width: 600px)" srcset="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/stamps-phone.webp"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/stamps.webp" width="830" alt="Ten achievements drawn as stamps. Earned: The seven lucky gods, Noodle Day, Can’t put it down, Three of a kind, Five petals and Channel hopping. Still to earn: A thousand cranes, To the top of Fuji, Cat Day and The road to Kyoto."></picture>
</p>

<a id="what-each-app-sends"></a>

## Your apps fill it in

<p align="center">
  <a href="https://apps.ankiweb.net"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-anki.webp" width="158" alt="Anki: reviews, words and kanji."></a>
  <a href="https://github.com/bpwhelan/GameSentenceMiner"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-gsm.webp" width="158" alt="GameSentenceMiner: visual novels and games."></a>
  <a href="https://github.com/bee-san/LearnFromGames"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-lfg.webp" width="158" alt="LearnFromGames: games on Android."></a>
  <a href="https://github.com/bee-san/telly"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-telly.webp" width="158" alt="Telly: anime."></a><br>
  <a href="https://github.com/bee-san/gromit-reader"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-gromit.webp" width="158" alt="Gromit Reader: books."></a>
  <a href="docs/INGEST.md#learnfromgames-desktop"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-lfg-desktop.webp" width="158" alt="LearnFromGames Desktop: games on a PC. Not released yet."></a>
  <a href="docs/INGEST.md#tidepool"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-tidepool.webp" width="158" alt="Tidepool: time on your PC. Not released yet."></a>
  <a href="docs/API.md"><img src="https://cdn.jsdelivr.net/gh/bee-san/michi@64aab8d7139390b2db8377769538d90b2d045acb/readme/app-other.webp" width="158" alt="Anything else: add it by hand, or with the API."></a>
</p>

If two of them saw the same minute, it counts once. [What each app sends, and how to connect it](docs/INGEST.md#what-each-app-sends).

## Privacy

- Your log is one file on your machine. There's no account and no telemetry, and the pages load nothing from other servers.
- **Michi sends the names of your titles to Jiten, VNDB, TVmaze and Open Library to find covers.** You can switch that off in Settings › Covers and Facts. [What leaves the server](docs/COVERS.md#what-leaves-the-server)
- The text of what you read isn't kept unless you switch on "Keep the text of lines". Words and kanji are counted either way.
- Michi makes no backups. [Make your own](docs/DEPLOY.md#backups).

<a id="commands"></a><a id="work-on-it"></a><a id="licence"></a>

## The small print

[Install](docs/INSTALL.md) · [Run it all the time](docs/DEPLOY.md) · [Commands and settings](docs/COMMANDS.md) · [Apps](docs/INGEST.md) · [MCP](docs/MCP.md) · [API](docs/API.md) · [Goals](docs/GOALS.md) · [Everything else](docs/README.md)

[Work on it](docs/DEVELOP.md) · [Security](SECURITY.md) · [GPL-3.0-or-later](LICENSE) · [Licences of the font, kanji lists and test data](THIRD-PARTY.md)
