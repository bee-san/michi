//! Jiten: how long novels, games, books and manga are and how hard, with a
//! cover for most of them, and for shows too.
//!
//! Its API needs no key for this, and a key would open their account there
//! (docs/COVERS.md). It isn't promised to stay the same, so an answer that
//! can't be understood is only no answer.

use serde_json::Value;

use super::sites::NoUse;
use super::{Asker, is_id, json_of, quoted, text, without_tags};
use crate::facts::{Difficulty, Facts, Link, Match, site_of};
use crate::model::Origin;

const API: &str = "https://api.jiten.moe/api/media-deck/get-media-decks";
const PAGES: &str = "https://jiten.moe/decks/media/";
const PICTURES: &str = "https://cdn.jiten.moe/";

/// Those with the very same name come first, so more wouldn't tell more.
const RESULTS: usize = 20;

/// Its kinds of media (`MediaType` in its code), and the activity each fits.
const KINDS: &[(i64, &str, &str)] = &[
    (1, "Anime", "watching"),
    (2, "Drama", "watching"),
    (3, "Movie", "watching"),
    (4, "Novel", "reading"),
    (5, "Nonfiction", "reading"),
    (6, "Video game", "visual_novels"),
    (VISUAL_NOVEL, "Visual novel", "visual_novels"),
    (WEB_NOVEL, "Web novel", "reading"),
    (9, "Manga", "reading"),
    (10, "Audio", "listening"),
    (11, "YouTube", "watching"),
];
const VISUAL_NOVEL: i64 = 7;
const WEB_NOVEL: i64 = 8;

/// `Genre` in its code. The last one, 18, says who may see it, and isn't one.
const GENRES: &[&str] = &[
    "Action",
    "Adventure",
    "Comedy",
    "Drama",
    "Ecchi",
    "Fantasy",
    "Horror",
    "Mecha",
    "Music",
    "Mystery",
    "Psychological",
    "Romance",
    "Science Fiction",
    "Slice of Life",
    "Sports",
    "Supernatural",
    "Thriller",
];
const ADULT_ONLY: i64 = 18;

/// `LinkType` in its code.
const LINKS: &[(i64, &str)] = &[
    (2, "VNDB"),
    (3, "TMDB"),
    (4, "AniList"),
    (5, "MyAnimeList"),
    (6, "Google Books"),
    (7, "IMDb"),
    (8, "IGDB"),
    (9, "Syosetu"),
    (10, "Bookmeter"),
    (11, "Amazon"),
    (12, "YouTube"),
    (13, "Kakuyomu"),
];

/// What its pages call the difficulties from 0 to 5.
const DIFFICULTIES: &[&str] = &["Beginner", "Easy", "Average", "Hard", "Expert", "Insane"];

pub fn search(ask: &Asker, words: &str) -> anyhow::Result<Vec<Match>> {
    decks(ask, &format!("titleFilter={}&limit={RESULTS}", quoted(words)))
}

pub fn by_id(ask: &Asker, id: &str) -> anyhow::Result<Vec<Match>> {
    decks(ask, &format!("deckIds={id}"))
}

fn decks(ask: &Asker, query: &str) -> anyhow::Result<Vec<Match>> {
    let answer = json_of(ask, format!("{API}?{query}"), None)?;
    let all = answer["data"].as_array().ok_or_else(|| NoUse("Jiten's answer has no titles".into()))?;
    Ok(all.iter().filter_map(deck).collect())
}

/// Whether something is of the kind an activity is about.
pub fn fits(found: &Match, builtin: &str) -> bool {
    KINDS.iter().any(|(_, name, activity)| *activity == builtin && found.facts.kind.as_deref() == Some(name))
}

/// Whether this is a light novel or a web novel. Nearly all of them are a manga
/// of the same name too, and Jiten often doesn't have that one. It says nothing
/// about light novels, but it knows them from AniList, and other books not.
pub fn may_have_a_manga(found: &Match) -> bool {
    let from_anilist = || found.facts.links.iter().any(|link| link.name == "AniList");
    match found.facts.kind.as_deref() {
        Some("Web novel") => true,
        Some("Novel") => from_anilist(),
        _ => false,
    }
}

/// The ID in the address of a page of Jiten, as GSM keeps it.
pub fn id_in(links: &[Link]) -> Option<&str> {
    links
        .iter()
        .filter_map(|link| link.url.strip_prefix(PAGES)?.split('/').next())
        .find(|id| is_id(Origin::Jiten, id))
}

fn deck(sent: &Value) -> Option<Match> {
    let id = sent["deckId"].as_i64()?.to_string();
    let name = text(&sent["originalTitle"])?;
    let (romaji, english) = (text(&sent["romajiTitle"]), text(&sent["englishTitle"]));
    let numbers = |name: &str| sent[name].as_array().into_iter().flatten().filter_map(Value::as_i64);
    let count = |name: &str| sent[name].as_i64().filter(|count| *count > 0);

    let kind = sent["mediaType"].as_i64().and_then(|kind| KINDS.iter().find(|(number, ..)| *number == kind));
    let (number, activity) = kind.map_or((0, ""), |(number, _, activity)| (*number, *activity));
    let is_read = matches!(activity, "reading" | "visual_novels");
    // The parts of a game are its routes, and those of a web novel its
    // chapters. A book or a manga in parts is a series.
    let volumes = count("childrenDeckCount").filter(|count| *count > 1);
    let volumes = volumes.filter(|_| activity == "reading" && number != WEB_NOVEL);
    let hard = sent["difficultyRaw"].as_f64().filter(|hard| *hard >= 0.0).map(|hard| (hard as usize).min(5));

    let links: Vec<Link> = sent["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|link| {
            let url = text(&link["url"])?;
            let known = LINKS.iter().find(|(number, _)| link["linkType"] == *number);
            Some(Link {
                name: known.map_or_else(|| site_of(&url).to_owned(), |(_, name)| (*name).into()),
                url,
            })
        })
        .collect();
    let page = format!("{PAGES}{id}/detail");
    // Jiten says nothing about its pictures. Those of novels can be anything,
    // so somebody else has to have rated them, and VNDB's readers do.
    let adults = numbers("genres").any(|genre| genre == ADULT_ONLY);
    let unsure = number == VISUAL_NOVEL || adults || super::vndb_id(&links).is_some();
    let picture = text(&sent["coverName"]).filter(|url| url.starts_with(PICTURES));

    let mut names = vec![name.clone()];
    names.extend(romaji.clone());
    names.extend(english.clone());
    names.extend(sent["aliases"].as_array().into_iter().flatten().filter_map(text));
    let facts = Facts {
        japanese: Some(name.clone()),
        name: Some(name),
        romaji,
        english,
        kind: kind.map(|(_, name, _)| (*name).into()),
        description: text(&sent["description"]).map(|text| without_tags(&text)),
        released: text(&sent["releaseDate"])
            .map(|day| day.chars().take(10).collect())
            .filter(|day: &String| !day.starts_with("000")),
        genres: numbers("genres")
            .filter_map(|genre| GENRES.get(usize::try_from(genre).ok()?.checked_sub(1)?))
            .map(|genre| (*genre).to_owned())
            .collect(),
        // Of a show it counts the subtitles, which is no length of a show.
        characters: count("characterCount").filter(|_| is_read),
        volumes,
        difficulty: hard.map(|level| Difficulty { level: level as i64, name: DIFFICULTIES[level].into() }),
        links: std::iter::once(Link { name: "Jiten".into(), url: page.clone() }).chain(links).collect(),
        page: Some(page),
        ..Facts::default()
    };
    Some(Match {
        source: Origin::Jiten,
        id,
        facts: facts.tidy(),
        thumbnail: picture.clone(),
        marked: (unsure && picture.is_some()).then_some("not rated"),
        adults,
        picture,
        names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sent(kind: i64, more: Value) -> Match {
        let mut sent = json!({
            "deckId": 5, "mediaType": kind, "originalTitle": "本", "romajiTitle": "Hon", "englishTitle": null,
            "characterCount": 90_000, "childrenDeckCount": 0, "difficulty": 1, "difficultyRaw": 1.97,
            "coverName": "https://cdn.jiten.moe/5/cover.jpg", "releaseDate": "2005-08-30T00:00:00",
            "genres": [], "links": [], "aliases": [],
        });
        for (name, value) in more.as_object().unwrap() {
            sent[name] = value.clone();
        }
        deck(&sent).unwrap()
    }

    #[test]
    fn a_length_is_only_of_what_is_read_and_of_one_book() {
        let length = |kind, parts| {
            let facts = sent(kind, json!({ "childrenDeckCount": parts })).facts;
            (facts.characters, facts.volumes)
        };
        for kind in [4, 5, 6, 7, 8, 9] {
            assert_eq!(length(kind, 0), (Some(90_000), None), "{kind}");
            assert_eq!(length(kind, 1), (Some(90_000), None), "{kind}");
        }
        assert_eq!((length(4, 17), length(9, 15)), ((Some(90_000), Some(17)), (Some(90_000), Some(15))));
        assert_eq!((length(7, 3), length(8, 37)), ((Some(90_000), None), (Some(90_000), None)));
        for kind in [1, 2, 3, 10, 11, 12] {
            assert_eq!(length(kind, 12), (None, None), "{kind}");
        }
    }

    #[test]
    fn each_kind_fits_one_activity() {
        let fitting = |builtin: &str| -> Vec<i64> {
            (1..=12).filter(|kind| fits(&sent(*kind, json!({})), builtin)).collect()
        };
        assert_eq!(fitting("visual_novels"), [6, 7]);
        assert_eq!(fitting("reading"), [4, 5, 8, 9]);
        assert_eq!(fitting("watching"), [1, 2, 3, 11]);
        assert!(fitting("study").is_empty());
    }

    #[test]
    fn pictures_somebody_has_to_rate_first() {
        let mark = |kind, more| sent(kind, more).marked;
        let vndb = json!([{ "linkType": 2, "url": "https://vndb.org/v7" }]);
        assert_eq!(mark(7, json!({})), Some("not rated"));
        assert_eq!(mark(6, json!({ "links": vndb })), Some("not rated"));
        assert_eq!(mark(9, json!({ "genres": [4, 18] })), Some("not rated"));
        assert_eq!((mark(6, json!({})), mark(4, json!({ "genres": [4] }))), (None, None));
        // What isn't there needs no mark, and other addresses aren't taken.
        for none in ["nocover.jpg", "https://example.com/5/cover.jpg"] {
            let found = sent(7, json!({ "coverName": none }));
            assert_eq!((found.picture, found.thumbnail, found.marked), (None, None, None));
        }
    }

    #[test]
    fn the_rest_is_put_in_words() {
        let facts = sent(
            4,
            json!({ "genres": [10, 14, 18, 0, 99], "links": [
            { "linkType": 6, "url": "https://www.google.co.jp/books/edition/a/b" },
            { "linkType": 1, "url": "https://www.example.com/x" },
            { "linkType": 5, "url": "javascript:alert(1)" },
        ] }),
        )
        .facts;
        assert_eq!(facts.genres, ["Mystery", "Slice of Life"]);
        let links: Vec<_> = facts.links.iter().map(|link| link.name.as_str()).collect();
        assert_eq!(links, ["Jiten", "Google Books", "example.com"]);
        assert_eq!(facts.links[0].url, "https://jiten.moe/decks/media/5/detail");
        assert_eq!(facts.released.as_deref(), Some("2005-08-30"));
        let hard =
            |raw: Value| sent(4, json!({ "difficultyRaw": raw })).facts.difficulty.map(|hard| hard.name);
        assert_eq!(hard(json!(1.97)).as_deref(), Some("Easy"));
        assert_eq!(hard(json!(0)).as_deref(), Some("Beginner"));
        assert_eq!(hard(json!(5.4)).as_deref(), Some("Insane"));
        assert_eq!((hard(json!(-1)), hard(Value::Null)), (None, None));
        assert_eq!(sent(4, json!({ "releaseDate": "0001-01-01T00:00:00" })).facts.released, None);
    }

    #[test]
    fn gsm_keeps_the_address_of_its_page() {
        let link = |url: &str| [Link { name: String::new(), url: url.into() }];
        assert_eq!(id_in(&link("https://jiten.moe/decks/media/78/detail")), Some("78"));
        assert_eq!(id_in(&link("https://jiten.moe/decks/media/78")), Some("78"));
        for other in ["https://jiten.moe/decks/media/new", "https://jiten.moe.example.com/decks/media/7", ""]
        {
            assert_eq!(id_in(&link(other)), None);
        }
    }
}
