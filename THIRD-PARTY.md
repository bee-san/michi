# What Michi uses from others

Michi's own code, texts, icons and the drawings in `examples/` are under the [GPL-3.0-or-later](LICENSE). These parts have licences of their own:

| What | Where | From | Licence |
|---|---|---|---|
| Font | `src/web/fonts/` | LINE Seed JP, © LY Corporation. Cut into parts by `scripts/fonts.py` | [SIL Open Font License 1.1](src/web/fonts/OFL.txt) |
| School grades and common kanji | `src/kanji/lists.txt` | [KANJIDIC2](https://www.edrdg.org/wiki/index.php/KANJIDIC_Project), © Electronic Dictionary Research and Development Group | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), and so is that file |
| JLPT levels of kanji | `src/kanji/lists.txt` | Jonathan Waller's [JLPT Resources](http://www.tanos.co.uk/jlpt/) | CC BY |
| Time zones | `src/web/zones.js` | The tz database | Public domain |
| Answers for the tests | `tests/lookup_data/` | [Jiten](https://jiten.moe) (CC BY-SA 4.0), [VNDB](https://vndb.org) (ODbL), [TVmaze](https://www.tvmaze.com) (CC BY-SA), [Open Library](https://openlibrary.org) | Shortened. The descriptions are made up |
| Letters on the drawn covers | `examples/story/covers/` | Dela Gothic One, Kaisei Decol, Yuji Syuku, M PLUS Rounded 1c, as pictures | SIL Open Font License 1.1 |
| Rust crates | `Cargo.lock` | crates.io | Each its own: `cargo tree --format "{p} {l}"` |

## Not in here

- **The dictionary** for counting words, [SudachiDict](https://github.com/WorksApplications/SudachiDict) (Apache-2.0, with parts of UniDic and NEologd). `deploy/dictionary.sh` downloads it with its licences.
- **Covers of real games, shows and books.** They belong to their publishers. Each Michi fetches them for the person who runs it: [docs/COVERS.md](docs/COVERS.md#the-sites-and-their-terms).
- **Code of the apps Michi reads.** It only knows their files. GameSentenceMiner is by [bpwhelan and others](https://github.com/bpwhelan/GameSentenceMiner).
