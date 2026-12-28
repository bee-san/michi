# Covers and facts

Each title can have a cover and facts: its names in Japanese, rōmaji and English, its type, what it is about, genres and links. Michi keeps them itself, so a page never loads anything from another server. [API.md](API.md#covers-and-facts) has the calls.

## Where they come from

1. **GameSentenceMiner**, from the table `games` in the file it sends. This is what you see in GSM, so it comes first. GSM got it from Jiten, VNDB, AniList or IGDB, or from you.
2. **Jiten** for everything that is read, played or watched.
3. If Jiten isn't enough: **VNDB** for visual novels and games, **TVmaze** for shows, and **Open Library** for books.
4. **Your own picture**, and facts you fix by hand.

What you choose in Michi is final. Neither GSM nor looking up ever changes it: another title at a site, a picture of your own, “No Cover” and “None of These” all stay until you choose again. Undo takes the last choice back.

**Fix Facts** changes names, type, author, year and description. Your text lies over the source’s, field by field, and stays if you choose another source. “Use Those of Jiten” takes all of it away again.

## Colours

When a cover comes, Michi also works out the colours for the page of a title like this one, and Today wears them. [UI.md](UI.md#colours) has the rules, and [API.md](API.md#colours) the fields.

## Length and difficulty

Jiten counts the characters of novels, games, books and manga, and GSM often has that number too. It is the length of the title, so “What Is Left” works without typing anything, and the page says who counted. **What you set in Set Length always wins.**

- Of a show, Jiten counts the subtitles. That isn't its length, so Michi leaves it out.
- Of a series of books, it counts all volumes together. About says so, “in 17 volumes”, but it isn't the length of the title: you may be reading one of them.

Jiten rates how hard the Japanese is, from 0 to 5: Beginner, Easy, Average, Hard, Expert and Insane. About has it as one line.

## What leaves the server

Only the name of a title, or its ID at the site. VNDB also gets the IDs of novels that Jiten found, to ask how their covers are rated. Never times, characters, lines, or that it is about you. The program calls itself `Michi/0.1.0`, with the address of this repository, and says nothing about whose it is. As with every request, a site sees the address of the server.

A title is looked up once, within 5 minutes of its first entry. These are never looked up by themselves:

- Podcasts, notes, and activities you added.
- Names that only Tidepool’s rules for windows gave. They can be the title of any window.
- Names that say a site, an app or a kind of thing: “Netflix”, “Manga”, “Graded Readers”. The list is `GENERAL` in `src/titles.rs`. They get no cover, and the shelf has them last.

Names from Toggl are looked up, since somebody typed them.

## Games

GSM and LearnFromGames don't say which games are visual novels, so all of theirs start as one. When Jiten calls it a video game and has no link to VNDB for it, Michi files it under Games, if there is an activity with that name. You can move any title yourself ([`PATCH /titles/{id}`](API.md#patch-titlesid)), and what you have moved or joined is left alone.

**Settings › Covers and Facts** switches it all off. Then no site is asked at all, not even when you press Search.

## When a match is sure

A wrong cover is worse than none, so Michi takes one by itself only if all of this is so:

- The whole name is the same, apart from case, width, spaces and signs.
- Only one title there has that name.
- The name says enough: two words and 8 letters, 5 letters with kana, or 4 kanji. “AIR” is one novel on VNDB, but also a game, a film and more.
- On Jiten, it is the Japanese, rōmaji or English name, and the kind fits the activity: no anime for a novel. Jiten's list of other names isn't enough, because サマーポケッツ is there for both editions of Summer Pockets.
- For Jiten and TVmaze, a second search under its own names finds nobody else with them. TVmaze finds only the drama for “Yuru Camp”; “ゆるキャン△” also finds the anime.
- It isn't a light novel or a web novel. Most are also a manga with the same name, and Jiten often has only one of the two.
- It isn't a book from Open Library. Many are called こころ, and it doesn't have most Japanese ones.

If Jiten has the name but it isn't sure which one is meant, no other site is asked: that is yours to say.

If GSM has the ID at VNDB or Jiten, that is sure too. Everything else is left open: up to 6 suggestions wait on the page of the title.

A picture that VNDB's readers rate over 0.4 of 2 as sexual or violent, or that nobody has rated, is never taken by itself, nor shown as a suggestion. The suggestion says so in words, and you can choose it. TVmaze, Open Library and GSM don't rate theirs.

**Settings › Covers and Facts › Include explicit covers** takes all of these the same as others. It is off in a new Michi.

Jiten doesn't either, so its novels have to pass VNDB's mark:

- For a sure match, the facts are Jiten's and the cover is VNDB's own, the one that was rated.
- A suggestion shows Jiten's picture only if VNDB has a rated picture of that novel and it is fine.
- A visual novel without a link to VNDB, and anything Jiten has as only for adults, counts as “not rated”.

## The sites and their terms

Read on 26 December 2026. All of them work without an account, a key or payment.

| Site | Terms | Limit there | Michi waits | Credit |
|---|---|---|---|---|
| [Jiten](https://jiten.moe) | [Terms](https://jiten.moe/terms), 5b: programs may use the documented API within its limits. 5c: no copying in bulk. Its guide welcomes personal projects. What it has counted is under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). It doesn't say that of covers and descriptions | 120 requests a minute without a key. It can change at any time | 1 s, pictures included | Name and link. The licence for the facts only |
| [VNDB](https://api.vndb.org/kana) | Free for non-commercial use. Data under the [Open Database License](https://vndb.org/d17#4). Pictures and descriptions come from others and can have terms of their own | 200 requests in 5 minutes | 1.5 s | Name, link and licence |
| [TVmaze](https://www.tvmaze.com/api) | CC BY-SA: a link back. It recommends keeping copies of pictures | 20 requests in 10 s | 0.55 s | Name, link and licence |
| [Open Library](https://openlibrary.org/developers/api) | Open, not for bulk use. No crawling of covers | 1 request a second without a contact address | 1.1 s | Name and link, which it appreciates |

The page of a title shows the credit below its facts. The API sends it as `source`.

**Covers belong to their publishers.** None is in this repository or the program. Each Michi fetches them for the person who runs it, so keep yours private: a site that shows them to everybody needs permission for that.

Not used:

| Site | Why |
|---|---|
| AniList | Its terms prohibit use in “anime and manga list or tracker services”. Michi lists what you watch with a status and tracks the time, so it is too close. Asking them would settle it |
| IGDB, RAWG, MobyGames | They need an account and a key |
| Wikidata | Its rules want a way to contact whoever runs the program, and Michi doesn't pass that on |
| PCGamingWiki | It refuses the call that would be needed |
| Steam | Its shop has no documented API for this |
| National Diet Library (Japan) | Its API is free for private use, but which records may be used differs by provider |

Michi has no key for Jiten and needs none. **Don't add one:** a key gives complete access to an account there. Its terms and guides are in its [public code](https://github.com/Sirush/Jiten).

## Why Jiten comes first

62 names, asked at each site on 26 December 2026 by the rules above:

| Kind | Names | Jiten sure | The other site sure |
|---|---|---|---|
| Visual novels and games | 24 | 16 | VNDB 9 |
| Shows and films | 18 | 10 | TVmaze 7 |
| Books and manga | 20 | 10 | Open Library 0 |

- **Games:** both were sure of the same 9 visual novels. Jiten also knew 7 games, among them ドラゴンクエストXI, Final Fantasy X and 十三機兵防衛圏.
- **Shows:** Jiten had 4 that TVmaze didn't, such as 半沢直樹 and 葬送のフリーレン. TVmaze was sure of one that Jiten left open, 孤独のグルメ, and it shouldn't have been: there is an anime with that name too.
- **Books:** コンビニ人間, 人間失格, ノルウェイの森, 容疑者Xの献身 and 6 more are sure now. None was before.
- **Left open, as they should be:** サマーポケッツ (two editions), AIR, ゆるキャン△, こころ, かがみの孤城 (novel and manga), 涼宮ハルヒの憂鬱 (light novel).
- **Not on Jiten:** 龍が如く7. The other sites don't have it either.

So Jiten is first for all three kinds, and the other site is asked if Jiten has nobody by that name.

## The pictures

JPEG, PNG and WebP, up to 10 MB and 16 million pixels. The type and the size are read before anything is unpacked, and it may take 72 MB of memory at most, one picture at a time. Each is written again as JPEG in three sizes, large (within 600 × 900), medium (within 400 × 600) and small (within 200 × 300), so nothing of the original file is kept, such as the place a photo was taken.

They are in the database, so a copy of it has them too. A title with a cover needs about 130 kB.

## Try the rules

```console
$ cargo run --example ask -- watching "Yuru Camp"
$ cargo run --example ask -- --compare reading names.txt
```

The first asks the real sites and shows what Michi would do. The second asks each site by itself, one name in each line of the file. The tests use answers that were recorded (`tests/lookup_data`).
