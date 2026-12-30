# Commands and settings

## Commands

| Command | Does |
|---|---|
| `michi serve` | Runs the site and the API |
| `michi anki sync` | Reads Anki now. `michi anki decks`, `skip` and `count` choose the decks |
| `michi ingest telly FILE` | Reads the file of an app: `gsm`, `telly`, `lfg`, `bsm`, `gromit` or `tidepool` |
| `michi words gsm.db` | Counts the words in a file again, and leaves the log as it is |
| `michi token add "Study bot"` | Makes a token for a bot. `token list` and `token revoke` do the rest |

## Variables

| Variable | Default | |
|---|---|---|
| `MICHI_DB` | `~/.local/share/michi/michi.db` | The database |
| `MICHI_BIND` | `127.0.0.1:27800` | The address to listen on. Michi has no login: read [who can reach it](DEPLOY.md#who-can-reach-it) first |
| `MICHI_HOST` | `localhost` | The name in the address you open. Other names are refused |
| `MICHI_ANKI_DIR` | | The folder with Anki's collection. [More for Anki](INGEST.md#how-it-is-read) |
| `MICHI_DICTIONARY` | `~/.local/share/michi/dictionary/system_core.dic` | The dictionary |
