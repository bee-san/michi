//! Asks other sites which title this is: Jiten first, then VNDB for visual
//! novels and games, TVmaze for shows and Open Library for books.
//! docs/COVERS.md has their terms, and why it is this order.
//!
//! Only a title's name, or its ID at the site, goes out. Nothing here has the
//! log, and [`Ask`] has no room for more.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use anyhow::{Context, bail};
use regex::Regex;
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::facts::{Facts, Found, Link, Match, Outcome, Taken};
use crate::model::Origin;
use crate::pictures;

mod jiten;
mod sites;

pub use sites::{NoUse, internet};

/// One request. With a body it is a POST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub url: String,
    pub body: Option<String>,
    /// The most bytes the answer may have.
    pub most: usize,
}

/// Sends a request and gives the body of the answer. Tests have recorded ones.
pub type Asker = Arc<dyn Fn(&Ask) -> anyhow::Result<Vec<u8>> + Send + Sync>;

/// The most suggestions to choose from.
const MOST: usize = 6;

const JSON_LIMIT: usize = 4 << 20;

fn json_of(ask: &Asker, url: String, body: Option<Value>) -> anyhow::Result<Value> {
    let bytes = ask(&Ask { url, body: body.map(|body| body.to_string()), most: JSON_LIMIT })?;
    serde_json::from_slice(&bytes).map_err(|_| NoUse("the answer isn't JSON".into()).into())
}

/// The sites for what an activity has in it, the first one first. Others, such
/// as podcasts and notes, are never asked about by themselves.
pub fn sites_for(builtin: &str) -> &'static [Origin] {
    match builtin {
        "visual_novels" => &[Origin::Jiten, Origin::Vndb],
        "watching" => &[Origin::Jiten, Origin::Tvmaze],
        "reading" => &[Origin::Jiten, Origin::OpenLibrary],
        _ => &[],
    }
}

/// Whether this can be an ID at the site. It becomes part of an address.
pub fn is_id(source: Origin, id: &str) -> bool {
    let digits =
        |text: &str| (1..=10).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
    match source {
        Origin::Vndb => id.strip_prefix('v').is_some_and(digits),
        Origin::Jiten | Origin::Tvmaze => digits(id),
        Origin::OpenLibrary => id.strip_prefix("OL").and_then(|id| id.strip_suffix('W')).is_some_and(digits),
        Origin::Gsm => false,
    }
}

/// What the site finds for some words, the best first.
fn search(ask: &Asker, source: Origin, words: &str) -> anyhow::Result<Vec<Match>> {
    match source {
        Origin::Jiten => jiten::search(ask, words),
        Origin::Vndb => novels(ask, json!(["search", "=", words]), "searchrank"),
        Origin::Tvmaze => {
            let found =
                json_of(ask, format!("https://api.tvmaze.com/search/shows?q={}", quoted(words)), None)?;
            let ids = found.as_array().into_iter().flatten().filter_map(|found| {
                let show = &found["show"];
                let japanese = show["language"] == "Japanese";
                show["id"].as_i64().map(|id| (japanese, id))
            });
            let mut ids: Vec<_> = ids.collect();
            // Stable, so the best stay first in both halves.
            ids.sort_by_key(|(japanese, _)| !japanese);
            // The other names come only with one show at a time.
            ids.iter().take(MOST).map(|(_, id)| show(ask, &id.to_string())).collect()
        }
        Origin::OpenLibrary => books(ask, words),
        Origin::Gsm => bail!("GSM isn't a site"),
    }
}

/// What the site finds for words of theirs, with small pictures to choose by.
/// What fits the activity comes first.
pub fn search_for_them(
    ask: &Asker,
    source: Origin,
    builtin: Option<&str>,
    words: &str,
    explicit: bool,
) -> anyhow::Result<Vec<Found>> {
    let mut found = search(ask, source, words)?;
    if let Some(builtin) = builtin.filter(|_| source == Origin::Jiten) {
        // Stable, so the best stay first in both halves.
        found.sort_by_key(|one| !jiten::fits(one, builtin));
    }
    found.truncate(MOST);
    if let Err(error) = rate(ask, &mut found) {
        // They can still choose. They only stay “not rated”.
        tracing::warn!("Pictures of Jiten without VNDB's rating: {error:#}");
    }
    Ok(with_pictures(ask, found, explicit))
}

/// One title by its ID there.
pub fn by_id(ask: &Asker, source: Origin, id: &str) -> anyhow::Result<Option<Match>> {
    if !is_id(source, id) {
        return Ok(None);
    }
    let found = match source {
        Origin::Jiten => jiten::by_id(ask, id)?,
        Origin::Vndb => novels(ask, json!(["id", "=", id]), "id")?,
        Origin::Tvmaze => vec![show(ask, id)?],
        Origin::OpenLibrary => books(ask, &format!("key:/works/{id}"))?,
        Origin::Gsm => vec![],
    };
    Ok(found.into_iter().find(|found| found.id == id))
}

pub fn picture(ask: &Asker, url: &str) -> anyhow::Result<Vec<u8>> {
    ask(&Ask { url: url.to_owned(), body: None, most: pictures::LARGEST_FILE })
}

/* ---------- Whether it is sure ---------- */

/// A name without what people write differently: width, case, spaces, signs.
pub fn plain(name: &str) -> String {
    name.replace('×', "x")
        .nfkc()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn has_japanese(text: &str) -> bool {
    text.chars().any(|letter| matches!(letter, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}'))
}

/// Whether a name says enough to be only one thing. “AIR” is a novel, a game,
/// a film and more, and VNDB knows only one of them.
fn is_telling(name: &str) -> bool {
    let letters = plain(name).chars().count();
    let kanji = name.chars().filter(|letter| matches!(letter, '\u{3400}'..='\u{9fff}')).count();
    if has_japanese(name) {
        letters >= 5 || kanji >= 4
    } else {
        letters >= 8 && name.split_whitespace().count() >= 2
    }
}

fn has_name(found: &Match, name: &str) -> bool {
    found.names.iter().any(|other| plain(other) == name)
}

/// Its names in Japanese, rōmaji and English, without the other names.
fn own_names(one: &Match) -> impl Iterator<Item = &str> {
    [&one.facts.name, &one.facts.romaji, &one.facts.english].into_iter().flatten().map(String::as_str)
}

/// The one that is surely meant, if there is one. A wrong cover is worse than
/// none, so everything here leans to no:
/// - The whole name has to be the same, and it has to be telling.
/// - Only one title may have it.
/// - A show is looked up under its other names too: “Yuru Camp” finds only the
///   drama, and “ゆるキャン△” also the anime.
/// - On Jiten it has to be its own name, not one of its other names: those are
///   often the same for two editions. It too is asked again, by the Japanese
///   name. A light novel is left open, because of the manga.
/// - Books of Open Library are never sure: many have the same name, and it
///   doesn't have most Japanese ones.
///
/// `found` only has what fits the activity.
fn sure(ask: &Asker, builtin: &str, name: &str, found: &[Match]) -> anyhow::Result<Option<usize>> {
    let wanted = plain(name);
    let same: Vec<usize> = (0..found.len()).filter(|at| has_name(&found[*at], &wanted)).collect();
    let [at] = same[..] else { return Ok(None) };
    let one = &found[at];
    match one.source {
        _ if !is_telling(name) => Ok(None),
        Origin::Jiten => {
            let own: HashSet<String> = own_names(one).map(plain).collect();
            if !own.contains(&wanted) || jiten::may_have_a_manga(one) {
                return Ok(None);
            }
            let original = one.facts.name.as_deref().unwrap_or_default();
            if plain(original) != wanted {
                for second in search(ask, Origin::Jiten, original)? {
                    let shares = second.names.iter().any(|name| own.contains(&plain(name)));
                    if second.id != one.id && jiten::fits(&second, builtin) && shares {
                        return Ok(None);
                    }
                }
            }
            Ok(Some(at))
        }
        Origin::Vndb => Ok(Some(at)),
        Origin::Tvmaze => {
            let theirs: HashSet<String> = one.names.iter().map(|name| plain(name)).collect();
            let others: Vec<&String> = one
                .names
                .iter()
                .filter(|other| plain(other) != wanted && (has_japanese(other) || other.is_ascii()))
                .take(3)
                .collect();
            for other in &others {
                for second in search(ask, Origin::Tvmaze, other)? {
                    if second.id != one.id && second.names.iter().any(|name| theirs.contains(&plain(name))) {
                        return Ok(None);
                    }
                }
            }
            // Without another name there is nothing to check it with.
            Ok((!others.is_empty()).then_some(at))
        }
        Origin::OpenLibrary | Origin::Gsm => Ok(None),
    }
}

/// What one site says to a name.
pub enum Answer {
    Sure(Box<Match>),
    /// Titles that have this name, but it isn't sure which one is meant.
    Named(Vec<Match>),
    /// None has it, or only as another name.
    Others(Vec<Match>),
}

/// Asks one site which title of an activity has a name.
pub fn ask_one(ask: &Asker, source: Origin, builtin: &str, name: &str) -> anyhow::Result<Answer> {
    let mut found = search(ask, source, name)?;
    if source == Origin::Jiten {
        found.retain(|one| jiten::fits(one, builtin));
    }
    if let Some(at) = sure(ask, builtin, name, &found)? {
        return Ok(Answer::Sure(Box::new(found.swap_remove(at))));
    }
    let wanted = plain(name);
    let named = found.iter().filter(|one| has_name(one, &wanted)).count();
    let own = found.iter().any(|one| own_names(one).any(|name| plain(name) == wanted));
    Ok(if named > 1 || own { Answer::Named(found) } else { Answer::Others(found) })
}

/// Lets VNDB's readers say which pictures of Jiten can be shown, with one
/// request for all of them. What they can't say stays “not rated”.
fn rate(ask: &Asker, found: &mut [Match]) -> anyhow::Result<()> {
    let unrated = |one: &Match| one.source == Origin::Jiten && one.marked.is_some() && !one.adults;
    let mut ids: Vec<String> = found
        .iter()
        .filter(|one| unrated(one))
        .filter_map(|one| vndb_id(&one.facts.links))
        .map(str::to_owned)
        .collect();
    // Two editions are often one novel there.
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    let filters = match &ids[..] {
        [] => return Ok(()),
        [id] => json!(["id", "=", id]),
        ids => std::iter::once(json!("or")).chain(ids.iter().map(|id| json!(["id", "=", id]))).collect(),
    };
    let rated: HashMap<String, Match> =
        novels(ask, filters, "id")?.into_iter().map(|novel| (novel.id.clone(), novel)).collect();
    for one in found.iter_mut().filter(|one| unrated(one)) {
        let novel = vndb_id(&one.facts.links).and_then(|id| rated.get(id));
        if let Some(novel) = novel.filter(|novel| novel.picture.is_some()) {
            one.marked = novel.marked;
        }
    }
    Ok(())
}

/// Whether a picture waits until they choose it. None does if they take
/// explicit ones.
fn is_held_back(marked: Option<&str>, explicit: bool) -> bool {
    marked.is_some() && !explicit
}

/// Small pictures to choose by. One that is held back isn't fetched.
fn with_pictures(ask: &Asker, found: Vec<Match>, explicit: bool) -> Vec<Found> {
    let small = |found: &Match| {
        let url = found.thumbnail.as_deref().filter(|_| !is_held_back(found.marked, explicit))?;
        // A title without a picture can still be chosen.
        pictures::small(&picture(ask, url).ok()?).ok()
    };
    found
        .into_iter()
        .take(MOST)
        .map(|found| (small(&found), found))
        .map(|(small, found)| (found, small))
        .collect()
}

/// The page of a novel on VNDB among some links, as GSM and Jiten keep them.
fn vndb_id(links: &[Link]) -> Option<&str> {
    links
        .iter()
        .filter_map(|link| link.url.strip_prefix("https://vndb.org/"))
        .find(|id| is_id(Origin::Vndb, id))
}

/// Looks a title up by itself. `links` are those that are known already.
/// `explicit` is whether they take pictures that are sexual, violent or not
/// rated.
pub fn look_up(
    ask: &Asker,
    builtin: &str,
    name: &str,
    links: &[Link],
    explicit: bool,
) -> anyhow::Result<Outcome> {
    let known = match (vndb_id(links), jiten::id_in(links)) {
        (Some(id), _) => by_id(ask, Origin::Vndb, id)?,
        (None, Some(id)) => by_id(ask, Origin::Jiten, id)?,
        (None, None) => None,
    };
    if let Some(known) = known {
        return take(ask, known, explicit);
    }
    let mut could_be = vec![];
    let sites = sites_for(builtin);
    for source in sites {
        match ask_one(ask, *source, builtin, name) {
            Ok(Answer::Sure(one)) => return take(ask, *one, explicit),
            // Two editions, or a show and a film: which one is theirs to say, and
            // another site knows no better.
            Ok(Answer::Named(found)) => {
                could_be = found;
                break;
            }
            Ok(Answer::Others(found)) if could_be.is_empty() => could_be = found,
            Ok(Answer::Others(_)) => {}
            // One site that has changed doesn't take the others along.
            Err(error) if error.is::<NoUse>() && Some(source) != sites.last() => {
                tracing::warn!("{} is left out: {error:#}", source.name());
            }
            Err(error) => return Err(error),
        }
    }
    could_be.truncate(MOST);
    rate(ask, &mut could_be)?;
    Ok(Outcome { sure: None, suggestions: with_pictures(ask, could_be, explicit) })
}

/// Takes the facts and the picture of a title that is sure.
fn take(ask: &Asker, mut sure: Match, explicit: bool) -> anyhow::Result<Outcome> {
    // The picture VNDB's readers rated is VNDB's, and Jiten can have another
    // one. So a novel that nobody looks at first gets the rated one.
    let novel = match vndb_id(&sure.facts.links).filter(|_| sure.source == Origin::Jiten) {
        Some(id) => by_id(ask, Origin::Vndb, id)?.filter(|novel| novel.picture.is_some()),
        None => None,
    };
    let from = novel.unwrap_or_else(|| sure.clone());
    if is_held_back(from.marked, explicit) {
        // The facts are right, but the picture is theirs to choose.
        sure.marked = from.marked;
        return Ok(Outcome { sure: Some((sure.clone(), None)), suggestions: vec![(sure, None)] });
    }
    let bytes = match from.picture.as_deref().map(|url| picture(ask, url)) {
        // There is none, and there won't be one tomorrow.
        Some(Err(error)) if error.is::<NoUse>() => {
            tracing::warn!("A cover from {}: {error:#}", from.source.name());
            None
        }
        Some(bytes) => Some(bytes?),
        None => None,
    };
    let cover = bytes.and_then(|bytes| {
        pictures::cover(&bytes)
            .inspect_err(|error| tracing::warn!("A cover from {}: {error}", from.source.name()))
            .ok()
    });
    let cover = cover.zip(from.picture).map(|(picture, made_from)| Taken {
        picture,
        source: from.source,
        page: from.facts.page,
        made_from,
    });
    Ok(Outcome { sure: Some((sure, cover)), suggestions: vec![] })
}

/* ---------- The sites ---------- */

fn quoted(text: &str) -> String {
    text.bytes().fold(String::new(), |mut all, byte| {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => all.push(byte as char),
            _ => all += &format!("%{byte:02X}"),
        }
        all
    })
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

const NOVEL_FIELDS: &str = "id,title,alttitle,titles{lang,title,latin,official},released,description,\
     image{url,thumbnail,sexual,violence,votecount},tags{name,category,rating,spoiler},extlinks{label,url}";

fn novels(ask: &Asker, filters: Value, sort: &str) -> anyhow::Result<Vec<Match>> {
    let body = json!({ "filters": filters, "fields": NOVEL_FIELDS, "sort": sort, "results": 10 });
    let answer = json_of(ask, "https://api.vndb.org/kana/vn".into(), Some(body))?;
    let all = answer["results"].as_array().ok_or_else(|| NoUse("VNDB's answer has no results".into()))?;
    Ok(all.iter().filter_map(novel).collect())
}

fn novel(sent: &Value) -> Option<Match> {
    let id = text(&sent["id"])?;
    let titles = || sent["titles"].as_array().into_iter().flatten();
    let in_language = |language: &str| {
        let mut all: Vec<&Value> = titles().filter(|title| title["lang"] == language).collect();
        all.sort_by_key(|title| title["official"] != true);
        all.into_iter().next()
    };
    let japanese = in_language("ja");
    let mut names: Vec<String> = [&sent["title"], &sent["alttitle"]].into_iter().filter_map(text).collect();
    names.extend(titles().flat_map(|title| [text(&title["title"]), text(&title["latin"])]).flatten());

    let mut tags: Vec<(f64, String)> = sent["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|tag| tag["category"] == "cont" && tag["spoiler"] == 0)
        .filter_map(|tag| {
            Some((tag["rating"].as_f64().filter(|rating| *rating >= 1.5)?, text(&tag["name"])?))
        })
        .collect();
    tags.sort_by(|a, b| b.0.total_cmp(&a.0));

    let page = format!("https://vndb.org/{id}");
    let image = &sent["image"];
    let links = sent["extlinks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|link| Some(Link { name: text(&link["label"])?, url: text(&link["url"])? }));
    let facts = Facts {
        name: text(&sent["title"]),
        japanese: japanese.and_then(|title| text(&title["title"])),
        romaji: japanese.and_then(|title| text(&title["latin"])),
        english: in_language("en").and_then(|title| text(&title["title"])),
        kind: Some("Visual novel".into()),
        description: text(&sent["description"]).map(|text| without_codes(&text)),
        released: text(&sent["released"]).filter(|day| day != "TBA"),
        genres: genres(tags.into_iter().map(|(_, name)| name).collect()),
        links: std::iter::once(Link { name: "VNDB".into(), url: page.clone() })
            .chain(links)
            .take(8)
            .collect(),
        page: Some(page),
        ..Facts::default()
    };
    Some(Match {
        source: Origin::Vndb,
        id,
        facts: facts.tidy(),
        picture: text(&image["url"]),
        thumbnail: text(&image["thumbnail"]),
        marked: mark(image),
        adults: false,
        names,
    })
}

/// VNDB has thousands of tags, down to the colour of somebody's hair. These are
/// the ones that say what kind of story it is.
const GENRES: &[&str] = &[
    "Action",
    "Comedy",
    "Crime",
    "Detective Work",
    "Drama",
    "Fantasy",
    "Horror",
    "Life and Death Drama",
    "Mystery",
    "Romance",
    "School",
    "Science Fiction",
    "Slice of Life",
    "Suspense",
    "Thriller",
    "War",
];

fn genres(tags: Vec<String>) -> Vec<String> {
    tags.into_iter().filter(|tag| GENRES.contains(&tag.as_str())).take(6).collect()
}

/// VNDB's readers rate pictures from 0 to 2. From 0.4 on, VNDB itself no
/// longer calls one safe. One that nobody has rated could be anything.
fn mark(image: &Value) -> Option<&'static str> {
    if image.is_null() {
        return None;
    }
    let rated = |name: &str| image[name].as_f64().unwrap_or(2.0) > 0.4;
    match (rated("sexual"), rated("violence")) {
        _ if image["votecount"].as_i64().unwrap_or(0) == 0 => Some("not rated"),
        (true, true) => Some("sexual and violent"),
        (true, false) => Some("sexual"),
        (false, true) => Some("violent"),
        (false, false) => None,
    }
}

/// VNDB's descriptions have codes such as [b] and [url=…] in them, and what is
/// in [spoiler] is left out.
fn without_codes(text: &str) -> String {
    static SPOILER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)\[spoiler\].*?(\[/spoiler\]|$)").expect("the pattern is valid"));
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[/?(b|i|u|s|url|quote|raw|code)(=[^\]]*)?\]").expect("the pattern is valid")
    });
    CODE.replace_all(&SPOILER.replace_all(text, ""), "").trim().to_owned()
}

fn show(ask: &Asker, id: &str) -> anyhow::Result<Match> {
    let sent = json_of(ask, format!("https://api.tvmaze.com/shows/{id}?embed=akas"), None)?;
    let name = text(&sent["name"]).context("TVmaze's answer has no name")?;
    let akas = || sent["_embedded"]["akas"].as_array().into_iter().flatten();
    let from = |country: &str| {
        akas().find(|aka| aka["country"]["code"] == country).and_then(|aka| text(&aka["name"]))
    };
    let names: Vec<String> =
        std::iter::once(name.clone()).chain(akas().filter_map(|aka| text(&aka["name"]))).collect();
    let genres: Vec<String> = sent["genres"].as_array().into_iter().flatten().filter_map(text).collect();
    let kind = match sent["type"].as_str() {
        Some("Animation") if sent["language"] == "Japanese" => "Anime",
        Some("Scripted") => "Drama",
        Some(other) => other,
        None => "Show",
    };
    let page = text(&sent["url"]);
    let link = |name: &str, url: Option<String>| url.map(|url| Link { name: name.into(), url });
    let imdb = text(&sent["externals"]["imdb"]).map(|id| format!("https://www.imdb.com/title/{id}/"));
    let links = [
        link("TVmaze", page.clone()),
        link("Official site", text(&sent["officialSite"])),
        link("IMDb", imdb),
    ];
    let facts = Facts {
        name: Some(name),
        japanese: names.iter().find(|name| has_japanese(name)).cloned(),
        english: from("US").or_else(|| from("GB")),
        kind: Some(kind.into()),
        description: text(&sent["summary"]).map(|text| without_tags(&text)),
        released: text(&sent["premiered"]),
        genres: genres.into_iter().filter(|genre| genre != kind).collect(),
        links: links.into_iter().flatten().collect(),
        page,
        ..Facts::default()
    };
    Ok(Match {
        source: Origin::Tvmaze,
        id: id.to_owned(),
        facts: facts.tidy(),
        picture: text(&sent["image"]["original"]),
        thumbnail: text(&sent["image"]["medium"]),
        // Neither TVmaze nor Open Library says so about a picture.
        marked: None,
        adults: false,
        names,
    })
}

/// TVmaze's summaries are HTML, and some descriptions on Jiten have a bit of it.
fn without_tags(html: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]*>").expect("the pattern is valid"));
    let text = TAG.replace_all(&html.replace("</p>", "\n").replace("<br", "\n<br"), "").into_owned();
    let signs =
        [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " "), ("&amp;", "&")];
    signs.iter().fold(text, |text, (code, sign)| text.replace(code, sign)).trim().to_owned()
}

fn books(ask: &Asker, words: &str) -> anyhow::Result<Vec<Match>> {
    let url = format!(
        "https://openlibrary.org/search.json?q={}&limit={MOST}&fields=key,title,author_name,cover_i,first_publish_year,subject",
        quoted(words),
    );
    let answer = json_of(ask, url, None)?;
    let all = answer["docs"].as_array().context("Open Library's answer has no books")?;
    Ok(all.iter().filter_map(book).collect())
}

fn book(sent: &Value) -> Option<Match> {
    let id = text(&sent["key"])?.strip_prefix("/works/")?.to_owned();
    let name = text(&sent["title"])?;
    let list = |name: &str| sent[name].as_array().into_iter().flatten().filter_map(text);
    let page = format!("https://openlibrary.org/works/{id}");
    let cover = |size: &str| {
        let number = sent["cover_i"].as_i64().filter(|number| *number > 0)?;
        Some(format!("https://covers.openlibrary.org/b/id/{number}-{size}.jpg?default=false"))
    };
    let mut authors: Vec<String> = list("author_name").take(3).collect();
    authors.dedup();
    let facts = Facts {
        japanese: has_japanese(&name).then(|| name.clone()),
        name: Some(name.clone()),
        kind: Some("Book".into()),
        author: Some(authors.join(", ")),
        released: sent["first_publish_year"].as_i64().map(|year| year.to_string()),
        // Its subjects are in many languages, and some are about the copy.
        genres: list("subject")
            .filter(|subject| subject.is_ascii() && !subject.contains([':', '=']))
            .take(5)
            .collect(),
        links: vec![Link { name: "Open Library".into(), url: page.clone() }],
        page: Some(page),
        ..Facts::default()
    };
    Some(Match {
        source: Origin::OpenLibrary,
        id,
        facts: facts.tidy(),
        picture: cover("L"),
        thumbnail: cover("M"),
        marked: None,
        adults: false,
        names: vec![name],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_same_however_they_are_written() {
        for (a, b) in [
            ("SPY×FAMILY", "Spy x Family"),
            ("ゆるキャン△", "ゆるキャン"),
            ("Ｓｕｍｍｅｒ　Ｐｏｃｋｅｔｓ", "summer pockets"),
            ("ペルソナ５", "ペルソナ5"),
        ] {
            assert_eq!(plain(a), plain(b));
        }
        assert_ne!(plain("Steins;Gate"), plain("Steins;Gate 0"));
        assert_ne!(plain("カード"), plain("カド"));
    }

    #[test]
    fn a_short_name_can_be_many_things() {
        for name in ["AIR", "Celeste", "CLANNAD", "こころ", "Air 2", ""] {
            assert!(!is_telling(name), "{name}");
        }
        for name in
            ["Summer Pockets", "千恋＊万花", "孤独のグルメ", "Kodoku no Gurume", "蒼の彼方のフォーリズム"]
        {
            assert!(is_telling(name), "{name}");
        }
    }

    #[test]
    fn ids_have_one_shape_each() {
        assert!(is_id(Origin::Vndb, "v20424") && is_id(Origin::Tvmaze, "53783"));
        assert!(is_id(Origin::Jiten, "105400"));
        assert!(is_id(Origin::OpenLibrary, "OL16087935W"));
        for (source, id) in [
            (Origin::Vndb, "20424"),
            (Origin::Vndb, "v1/../x"),
            (Origin::Tvmaze, "1?embed=x"),
            (Origin::Tvmaze, ""),
            (Origin::Jiten, "78&offset=50"),
            (Origin::Jiten, "78,79"),
            (Origin::OpenLibrary, "OL1M"),
            (Origin::Gsm, "1"),
        ] {
            assert!(!is_id(source, id), "{id}");
        }
    }

    #[test]
    fn markup_and_spoilers_are_left_out() {
        let text = "[b]Hairi[/b] comes to [url=/c1]an island[/url].[spoiler]He is[/spoiler]\n[From Key]";
        assert_eq!(without_codes(text), "Hairi comes to an island.\n[From Key]");
        assert_eq!(without_codes("a [spoiler]never closed"), "a");
        assert_eq!(without_tags("<p><b>Rin</b> &amp; Nadeshiko</p><p>&lt;b&gt;</p>"), "Rin & Nadeshiko\n<b>");
    }

    #[test]
    fn pictures_nobody_has_rated_are_marked() {
        let image = |sexual: f64, violence: f64, votes: i64| {
            mark(&json!({ "sexual": sexual, "violence": violence, "votecount": votes }))
        };
        assert_eq!(image(0.0, 0.1, 14), None);
        assert_eq!(image(1.2, 0.0, 14), Some("sexual"));
        assert_eq!(image(0.0, 0.9, 3), Some("violent"));
        assert_eq!(image(2.0, 1.0, 3), Some("sexual and violent"));
        assert_eq!(image(0.0, 0.0, 0), Some("not rated"));
        assert_eq!(mark(&json!({ "votecount": 3 })), Some("sexual and violent"));
        assert_eq!(mark(&Value::Null), None);
    }
}
