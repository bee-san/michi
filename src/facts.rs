//! What is known about a title besides the log: its other names, what it is
//! about, and its cover (docs/API.md, `GET /titles/{id}`).
//!
//! It comes from GSM's file, from other sites (`lookup.rs`), or from them. What
//! they have chosen is never replaced by either of the others: every automatic
//! write goes through [`found`] or [`from_gsm`], which look for that first.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::colours::{self, Colours};
use crate::model::{Activity, Cover, Origin, utc_text};
use crate::pictures::{self, Picture};
use crate::titles::{self, Title};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub url: String,
}

/// How hard the Japanese of something is, on the scale of the source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difficulty {
    pub level: i64,
    pub name: String,
}

/// Every text is as the source has it, without its markup.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// What the source itself calls it.
    pub name: Option<String>,
    pub japanese: Option<String>,
    pub romaji: Option<String>,
    pub english: Option<String>,
    /// “Visual novel”, “Anime”, “Book”.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    /// A year, or a day.
    pub released: Option<String>,
    pub genres: Vec<String>,
    /// How long the whole of it is, if the source counts that.
    pub characters: Option<i64>,
    /// How many books are in those characters, if it is a series.
    pub volumes: Option<i64>,
    pub difficulty: Option<Difficulty>,
    pub links: Vec<Link>,
    /// Its page at the source, which the credit links to.
    pub page: Option<String>,
}

fn cut(text: &mut Option<String>, most: usize) {
    if let Some(old) = text.take() {
        let old = old.trim();
        let long = old.chars().count() > most;
        let new: String = old.chars().filter(|letter| *letter != '\0').take(most).collect();
        *text = (!new.is_empty()).then(|| if long { format!("{}…", new.trim_end()) } else { new });
    }
}

/// Whether an address can be a link on a page. Anything else, such as
/// `javascript:`, could run there.
pub fn is_web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 500
        && !url.contains(|letter: char| letter.is_whitespace() || letter.is_control())
}

/// The name of a site, from an address.
pub fn site_of(url: &str) -> &str {
    let host = url.split("://").nth(1).and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or(url);
    host.strip_prefix("www.").unwrap_or(host)
}

impl Facts {
    /// Nothing endless, nothing empty, and no links but those to the web.
    pub fn tidy(mut self) -> Self {
        for title in [&mut self.name, &mut self.japanese, &mut self.romaji, &mut self.english] {
            cut(title, 300);
        }
        cut(&mut self.kind, 40);
        cut(&mut self.author, 200);
        cut(&mut self.released, 20);
        cut(&mut self.description, 4000);
        self.genres.retain(|genre| !genre.trim().is_empty() && genre.chars().count() <= 60);
        self.genres.truncate(12);
        self.links.retain(|link| is_web(&link.url));
        self.links.truncate(12);
        self.page = self.page.filter(|page| is_web(page));
        self
    }

    /// Whether they say more than a name and a type.
    pub fn say_something(&self) -> bool {
        self.description.is_some()
            || !self.genres.is_empty()
            || !self.links.is_empty()
            || self.released.is_some()
    }
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gsm => "GameSentenceMiner",
            Self::Jiten => "Jiten",
            Self::Vndb => "VNDB",
            Self::Tvmaze => "TVmaze",
            Self::OpenLibrary => "Open Library",
        }
    }

    /// The licence it asks to be named, and where that is.
    fn licence(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Jiten => Some(("CC BY-SA 4.0", "https://creativecommons.org/licenses/by-sa/4.0/")),
            Self::Vndb => Some(("Open Database License", "https://vndb.org/d17#4")),
            Self::Tvmaze => Some(("CC BY-SA", "https://creativecommons.org/licenses/by-sa/4.0/")),
            Self::Gsm | Self::OpenLibrary => None,
        }
    }

    /// The credit, with the page something is from.
    pub fn credit(self, page: Option<&str>) -> Value {
        let licence = self.licence().map(|(name, url)| json!({ "name": name, "url": url }));
        json!({ "id": self, "name": self.name(), "url": page, "licence": licence })
    }

    /// The same for a picture. The licence of Jiten is for what it has counted,
    /// and it doesn't say that of its covers.
    fn picture_credit(self, page: Option<&str>) -> Value {
        let mut credit = self.credit(page);
        if self == Self::Jiten {
            credit["licence"] = Value::Null;
        }
        credit
    }
}

/// The fields they can fix by hand, and how long each can be.
pub const FIXABLE: [(&str, usize); 7] = [
    ("japanese", 300),
    ("romaji", 300),
    ("english", 300),
    ("type", 40),
    ("released", 20),
    ("author", 200),
    ("description", 4000),
];

/// What they typed in, by the name of the field. An empty text hides it.
pub type Own = BTreeMap<String, String>;

impl Facts {
    fn field(&mut self, name: &str) -> Option<&mut Option<String>> {
        Some(match name {
            "japanese" => &mut self.japanese,
            "romaji" => &mut self.romaji,
            "english" => &mut self.english,
            "type" => &mut self.kind,
            "released" => &mut self.released,
            "author" => &mut self.author,
            "description" => &mut self.description,
            _ => return None,
        })
    }

    /// With theirs over those of the source.
    fn fixed(mut self, own: &Own) -> Self {
        for (name, text) in own {
            if let Some(field) = self.field(name) {
                *field = (!text.is_empty()).then(|| text.clone());
            }
        }
        self
    }
}

/// A picture that is there, without its bytes.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    tag: String,
    width: u32,
    height: u32,
    source: Option<Origin>,
    page: Option<String>,
    colours: Option<Colours>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub source: Option<Origin>,
    pub facts: Option<Facts>,
    pub chosen: bool,
    pub cover: Option<Cover>,
    pub looked: bool,
    suggestions: i64,
    own: Own,
    picture: Option<Kept>,
}

/// What is known about all titles.
#[derive(Debug, Default, PartialEq)]
pub struct Known(HashMap<String, Row>);

impl Known {
    pub fn read(conn: &Connection) -> rusqlite::Result<Self> {
        conn.prepare_cached(
            "SELECT title_id, title_facts.source, facts, chosen, cover, looked_at IS NOT NULL,
                 (SELECT count(*) FROM title_suggestions WHERE title_id = title_facts.title_id),
                 tag, width, height, covers.source, page, colours, own
             FROM title_facts LEFT JOIN covers USING (title_id)",
        )?
        .query_map([], |row| {
            let facts: Option<Value> = row.get(2)?;
            let tag: Option<String> = row.get(7)?;
            let picture = match tag {
                Some(tag) => Some(Kept {
                    tag,
                    width: row.get(8)?,
                    height: row.get(9)?,
                    source: row.get(10)?,
                    page: row.get(11)?,
                    colours: row
                        .get::<_, Option<Value>>(12)?
                        .and_then(|colours| serde_json::from_value(colours).ok()),
                }),
                None => None,
            };
            let own: Option<Value> = row.get(13)?;
            let known = Row {
                source: row.get(1)?,
                facts: facts.and_then(|facts| serde_json::from_value(facts).ok()),
                chosen: row.get(3)?,
                cover: row.get(4)?,
                looked: row.get(5)?,
                suggestions: row.get(6)?,
                own: own.and_then(|own| serde_json::from_value(own).ok()).unwrap_or_default(),
                picture,
            };
            Ok((row.get(0)?, known))
        })?
        .collect::<rusqlite::Result<_>>()
        .map(Self)
    }

    fn rows<'a>(&'a self, title: &'a Title) -> impl Iterator<Item = (&'a str, &'a Row)> {
        title.ids().into_iter().filter_map(|id| self.0.get(id).map(|row| (id, row)))
    }

    /// The row that decides about the facts: the title's own, or else that of
    /// a name joined to it. “None of these” decides too.
    pub fn facts_row<'a>(&'a self, title: &'a Title) -> Option<&'a Row> {
        self.rows(title).map(|(_, row)| row).find(|row| row.facts.is_some() || row.chosen)
    }

    /// The same for the cover.
    fn cover_row<'a>(&'a self, title: &'a Title) -> Option<(&'a str, &'a Row)> {
        self.rows(title).find(|(_, row)| row.cover.is_some() || row.chosen)
    }

    /// Whether other sites could still be asked about it.
    pub fn is_open(&self, title: &Title) -> bool {
        let facts = self.facts_row(title);
        !self.0.get(&title.id).is_some_and(|row| row.looked)
            && !facts.is_some_and(|row| row.chosen)
            && (facts.is_none() || self.cover_row(title).is_none())
    }

    /// Whether it is no title of its own, but a site, an app or a kind of thing.
    /// What is studied with, and activities they added, are mostly that.
    pub fn is_general(&self, title: &Title, activities: &[Activity]) -> bool {
        let activity = activities.iter().find(|activity| activity.id == title.activity_id);
        let has_titles = activity.is_some_and(|activity| {
            titles::is_games(activity)
                || activity.builtin.as_deref().is_some_and(|builtin| builtin != "study")
        });
        let has_cover = self.cover_row(title).is_some_and(|(_, row)| row.picture.is_some());
        !has_cover && (!has_titles || titles::is_general(&title.name))
    }

    pub fn cover_json(&self, title: &Title) -> Value {
        let Some((id, Row { picture: Some(picture), cover, .. })) = self.cover_row(title) else {
            return Value::Null;
        };
        let address = |size: &str| format!("/api/v1/titles/{id}/cover?size={size}&v={}", picture.tag);
        json!({
            "small": address("small"),
            "medium": address("medium"),
            "large": address("large"),
            "width": picture.width,
            "height": picture.height,
            "own": *cover == Some(Cover::Own),
            "source": picture.source.map(|source| source.picture_credit(picture.page.as_deref())),
        })
    }

    /// What a page about it wears: the colours of its cover, or else those made
    /// from the colour of its activity.
    pub fn colours(&self, title: &Title, activities: &[Activity]) -> Colours {
        let cover = self.cover_row(title).and_then(|(_, row)| row.picture.as_ref()?.colours.clone());
        cover.unwrap_or_else(|| {
            let activity = activities.iter().find(|activity| activity.id == title.activity_id);
            colours::of_activity(activity.map_or(0, |activity| activity.colour.into()))
        })
    }

    /// What they fixed, field by field: what they said about the title itself
    /// comes before what they said about a name joined to it.
    fn own(&self, title: &Title) -> Own {
        let mut own = Own::new();
        for (_, row) in self.rows(title) {
            for (name, text) in &row.own {
                own.entry(name.clone()).or_insert_with(|| text.clone());
            }
        }
        own
    }

    /// The facts as a page shows them, and who the rest of them is from.
    fn facts(&self, title: &Title) -> Option<(Option<Origin>, Facts, Own)> {
        let own = self.own(title);
        let row = self.facts_row(title).and_then(|row| Some((row.source?, row.facts.clone()?)));
        let (source, facts) = row.unzip();
        (facts.is_some() || !own.is_empty()).then(|| (source, facts.unwrap_or_default().fixed(&own), own))
    }

    pub fn facts_json(&self, title: &Title) -> Value {
        let Some((source, facts, own)) = self.facts(title) else { return Value::Null };
        let mut answer = described(source, &facts);
        answer["own"] = json!(own.keys().collect::<Vec<_>>());
        answer
    }

    /// Its type, and every other name it goes by, for a list to be searched in.
    pub fn told_apart(&self, title: &Title) -> (Option<String>, Vec<String>) {
        let Some((_, facts, _)) = self.facts(title) else { return (None, vec![]) };
        let mut names: Vec<String> = vec![];
        for name in [facts.japanese, facts.romaji, facts.english, facts.name].into_iter().flatten() {
            if name != title.name && !names.contains(&name) {
                names.push(name);
            }
        }
        (facts.kind, names)
    }

    /// How long the whole of a title is, and who says so: nobody if they typed
    /// it in, which always wins. Else it is what the source of its facts has
    /// counted. That says nothing about something they watch or listen to,
    /// nor about one book of a series.
    pub fn length(&self, title: &Title, activities: &[Activity]) -> Option<(i64, Value)> {
        if let Some(length) = title.length {
            return Some((length, Value::Null));
        }
        let activity = activities.iter().find(|activity| activity.id == title.activity_id)?;
        if matches!(activity.builtin.as_deref(), Some("watching" | "listening")) {
            return None;
        }
        let row = self.facts_row(title)?;
        let (source, facts) = (row.source?, row.facts.as_ref()?);
        let characters = facts.characters.filter(|count| *count > 0 && facts.volumes.is_none())?;
        Some((characters, source.credit(facts.page.as_deref())))
    }

    pub fn suggestions_of(&self, title: &Title) -> i64 {
        self.0.get(&title.id).map_or(0, |row| row.suggestions)
    }
}

/// Facts with their credit. Nobody is credited for what is all theirs.
pub fn described(source: Option<Origin>, facts: &Facts) -> Value {
    let mut answer = json!(facts);
    let page = answer.as_object_mut().and_then(|fields| fields.shift_remove("page"));
    answer["source"] = json!(source.map(|source| source.credit(page.as_ref().and_then(Value::as_str))));
    answer
}

/// A row to write to.
fn touch(conn: &Connection, now: DateTime<Utc>, id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO title_facts (title_id, updated_at) VALUES (?1, ?2)
         ON CONFLICT (title_id) DO UPDATE SET updated_at = excluded.updated_at",
        [id, &utc_text(now)],
    )?;
    Ok(())
}

fn put_facts(
    conn: &Connection,
    id: &str,
    source: Origin,
    source_id: &str,
    facts: &Facts,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE title_facts SET source = ?2, source_id = ?3, facts = ?4 WHERE title_id = ?1",
        params![id, source, source_id, json!(facts)],
    )?;
    Ok(())
}

/// Where a picture is from.
pub struct From<'a> {
    pub source: Option<Origin>,
    pub page: Option<&'a str>,
    pub made_from: &'a str,
}

fn put_cover(
    conn: &Connection,
    id: &str,
    cover: Cover,
    picture: &Picture,
    from: &From,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO covers (title_id, tag, width, height, source, page, made_from, small, large, colours, medium)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
            picture.tag,
            picture.width,
            picture.height,
            from.source,
            from.page,
            from.made_from,
            picture.small,
            picture.large,
            json!(picture.colours),
            picture.medium,
        ],
    )?;
    conn.execute("UPDATE title_facts SET cover = ?2 WHERE title_id = ?1", params![id, cover])?;
    Ok(())
}

fn drop_cover(conn: &Connection, id: &str, cover: Option<Cover>) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM covers WHERE title_id = ?1", [id])?;
    conn.execute("UPDATE title_facts SET cover = ?2 WHERE title_id = ?1", params![id, cover])?;
    Ok(())
}

fn drop_suggestions(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM title_suggestions WHERE title_id = ?1", [id])?;
    Ok(())
}

/// Whether they chose the facts, and what there is to say about the cover.
fn state(conn: &Connection, id: &str) -> rusqlite::Result<(bool, Option<Cover>)> {
    let row = conn
        .query_row("SELECT chosen, cover FROM title_facts WHERE title_id = ?1", [id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    Ok(row.unwrap_or_default())
}

/* ---------- What comes by itself ---------- */

/// Whether GSM's picture for this title is another one than before, and may
/// be used at all.
pub fn wants_from_gsm(conn: &Connection, id: &str, made_from: &str) -> rusqlite::Result<bool> {
    let (chosen, cover) = state(conn, id)?;
    let same = conn
        .query_row("SELECT made_from = ?2 FROM covers WHERE title_id = ?1", [id, made_from], |row| row.get(0))
        .optional()?;
    Ok(!chosen && !matches!(cover, Some(Cover::Own | Cover::None)) && same != Some(true))
}

/// What GSM knows about a game. It replaces what a site said, since it is what
/// they see in GSM, but nothing that they chose here.
pub fn from_gsm(
    conn: &Connection,
    now: DateTime<Utc>,
    id: &str,
    game: &str,
    facts: &Facts,
    picture: Option<(&Picture, &str)>,
) -> rusqlite::Result<()> {
    let (chosen, cover) = state(conn, id)?;
    if chosen {
        return Ok(());
    }
    touch(conn, now, id)?;
    if facts.say_something() {
        put_facts(conn, id, Origin::Gsm, game, facts)?;
        drop_suggestions(conn, id)?;
    }
    if let Some((picture, made_from)) = picture
        && !matches!(cover, Some(Cover::Own | Cover::None))
    {
        let from = From { source: Some(Origin::Gsm), page: None, made_from };
        put_cover(conn, id, Cover::Source, picture, &from)?;
        drop_suggestions(conn, id)?;
    }
    Ok(())
}

/// Something a site has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub source: Origin,
    pub id: String,
    pub facts: Facts,
    /// The addresses of its picture and of a smaller one.
    pub picture: Option<String>,
    pub thumbnail: Option<String>,
    /// Why its picture is only used if they choose it: “sexual”, “violent”.
    pub marked: Option<&'static str>,
    /// Whether the source says that it is only for adults.
    pub adults: bool,
    /// Every name it goes by there.
    pub names: Vec<String>,
}

/// Something to choose, with a small picture.
pub type Found = (Match, Option<Vec<u8>>);

/// A cover that was fetched. It can be from another site than the facts.
#[derive(Debug)]
pub struct Taken {
    pub picture: Picture,
    pub source: Origin,
    pub page: Option<String>,
    pub made_from: String,
}

/// What looking a title up by itself led to: one that is sure, or a few that
/// could be it.
#[derive(Debug, Default)]
pub struct Outcome {
    pub sure: Option<(Match, Option<Taken>)>,
    pub suggestions: Vec<Found>,
}

/// Keeps that, unless they or GSM have said something meanwhile.
pub fn found(conn: &Connection, now: DateTime<Utc>, id: &str, outcome: &Outcome) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    touch(&tx, now, id)?;
    tx.execute("UPDATE title_facts SET looked_at = ?2 WHERE title_id = ?1", [id, &utc_text(now)])?;
    let (chosen, cover) = state(&tx, id)?;
    let has_facts: bool =
        tx.query_row("SELECT facts IS NOT NULL FROM title_facts WHERE title_id = ?1", [id], |row| {
            row.get(0)
        })?;
    if !chosen {
        if let Some((sure, taken)) = &outcome.sure {
            if !has_facts {
                put_facts(&tx, id, sure.source, &sure.id, &sure.facts)?;
            }
            if let (Some(taken), None) = (taken, cover) {
                let Taken { picture, source, page, made_from } = taken;
                let from = From { source: Some(*source), page: page.as_deref(), made_from };
                put_cover(&tx, id, Cover::Source, picture, &from)?;
            }
        }
        suggest(&tx, id, &outcome.suggestions)?;
    }
    tx.commit()
}

fn suggest(conn: &Connection, id: &str, all: &[Found]) -> rusqlite::Result<()> {
    drop_suggestions(conn, id)?;
    for (place, (found, small)) in (0..).zip(all) {
        conn.execute(
            "INSERT INTO title_suggestions (title_id, place, source, source_id, facts, marked, small)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, place, found.source, found.id, json!(found.facts), found.marked, small],
        )?;
    }
    Ok(())
}

/* ---------- What they choose ---------- */

/// What a title has, and with the same columns its copy from before. The other
/// two belong to the first one, and go with it.
const KEPT: [(&str, &str); 3] = [
    ("title_facts", "title_facts_before"),
    ("covers", "covers_before"),
    ("title_suggestions", "title_suggestions_before"),
];

/// The rows of a title in one table, as they are.
type Rows = Vec<Vec<rusqlite::types::Value>>;

fn rows_in(conn: &Connection, table: &str, id: &str) -> rusqlite::Result<Rows> {
    let mut rows = conn.prepare(&format!("SELECT * FROM {table} WHERE title_id = ?1"))?;
    let columns = rows.column_count();
    rows.query_map([id], |row| (0..columns).map(|column| row.get(column)).collect())?.collect()
}

fn put_rows(conn: &Connection, table: &str, rows: Rows) -> rusqlite::Result<()> {
    for row in rows {
        let places = vec!["?"; row.len()].join(", ");
        conn.execute(&format!("INSERT INTO {table} VALUES ({places})"), rusqlite::params_from_iter(row))?;
    }
    Ok(())
}

/// Notes what a title has now, before they change it, for [`undo`].
fn remember(conn: &Connection, now: DateTime<Utc>, id: &str) -> rusqlite::Result<()> {
    touch(conn, now, id)?;
    conn.execute("DELETE FROM title_facts_before WHERE title_id = ?1", [id])?;
    for (table, before) in KEPT {
        put_rows(conn, before, rows_in(conn, table, id)?)?;
    }
    Ok(())
}

/// Takes back what they chose or fixed last, and says whether there was
/// something. What is there now is noted in turn, so that the next one brings
/// it back.
pub fn undo(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let mut swapped = vec![];
    for (table, before) in KEPT {
        swapped.push((table, rows_in(&tx, before, id)?));
        swapped.push((before, rows_in(&tx, table, id)?));
    }
    if swapped[0].1.is_empty() {
        return Ok(false);
    }
    // What belongs to these goes with them.
    for table in [KEPT[0].0, KEPT[0].1] {
        tx.execute(&format!("DELETE FROM {table} WHERE title_id = ?1"), [id])?;
    }
    for (table, rows) in swapped {
        put_rows(&tx, table, rows)?;
    }
    tx.commit()?;
    Ok(true)
}

/// Facts they fix: a text replaces that of the source, an empty one hides it,
/// and `None` brings the source's back. `ids` are the title and what is joined
/// to it.
pub fn fix(
    conn: &Connection,
    now: DateTime<Utc>,
    ids: &[&str],
    changes: &[(&str, Option<String>)],
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    remember(&tx, now, ids[0])?;
    for (name, text) in changes {
        let path = format!("$.{name}");
        match text {
            Some(text) => {
                tx.execute(
                    "UPDATE title_facts SET own = json_set(coalesce(own, '{}'), ?2, ?3) WHERE title_id = ?1",
                    params![ids[0], path, text],
                )?;
            }
            None => {
                for id in ids {
                    tx.execute(
                        "UPDATE title_facts SET own = nullif(json_remove(own, ?2), '{}') WHERE title_id = ?1",
                        [id, path.as_str()],
                    )?;
                }
            }
        }
    }
    tx.commit()
}

/// What a search of theirs found.
pub fn searched(conn: &Connection, now: DateTime<Utc>, id: &str, all: &[Found]) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    touch(&tx, now, id)?;
    tx.execute("UPDATE title_facts SET looked_at = ?2 WHERE title_id = ?1", [id, &utc_text(now)])?;
    suggest(&tx, id, all)?;
    tx.commit()
}

/// This is it. Without a picture there, one of their own stays.
pub fn choose(
    conn: &Connection,
    now: DateTime<Utc>,
    id: &str,
    chosen: &Match,
    picture: Option<&Picture>,
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    remember(&tx, now, id)?;
    put_facts(&tx, id, chosen.source, &chosen.id, &chosen.facts)?;
    tx.execute("UPDATE title_facts SET chosen = 1 WHERE title_id = ?1", [id])?;
    match (picture, &chosen.picture) {
        (Some(picture), Some(made_from)) => {
            let from = From { source: Some(chosen.source), page: chosen.facts.page.as_deref(), made_from };
            put_cover(&tx, id, Cover::Source, picture, &from)?;
        }
        _ if state(&tx, id)?.1 == Some(Cover::Source) => drop_cover(&tx, id, None)?,
        _ => {}
    }
    drop_suggestions(&tx, id)?;
    tx.commit()
}

/// None of them is it, and what was taken by itself was wrong.
pub fn choose_nothing(conn: &Connection, now: DateTime<Utc>, id: &str) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    remember(&tx, now, id)?;
    tx.execute(
        "UPDATE title_facts SET source = NULL, source_id = NULL, facts = NULL, chosen = 1 WHERE title_id = ?1",
        [id],
    )?;
    if state(&tx, id)?.1 == Some(Cover::Source) {
        drop_cover(&tx, id, None)?;
    }
    drop_suggestions(&tx, id)?;
    tx.commit()
}

/// Their own picture, or with `None` no cover at all. The facts stay.
pub fn set_cover(
    conn: &Connection,
    now: DateTime<Utc>,
    id: &str,
    picture: Option<&Picture>,
) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    remember(&tx, now, id)?;
    match picture {
        Some(picture) => {
            let from = From { source: None, page: None, made_from: "upload" };
            put_cover(&tx, id, Cover::Own, picture, &from)?;
        }
        None => drop_cover(&tx, id, Some(Cover::None))?,
    }
    tx.commit()
}

/// Works out what covers from an older Michi don't have yet: their colours and
/// their middle size.
pub fn complete_covers(conn: &Connection) -> rusqlite::Result<()> {
    let without: Vec<(String, Vec<u8>)> = conn
        .prepare("SELECT title_id, small FROM covers WHERE colours IS NULL")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, small) in without {
        // One that can't be read stays without: the page then goes by its activity.
        if let Some(colours) = pictures::colours_of(&small) {
            conn.execute("UPDATE covers SET colours = ?2 WHERE title_id = ?1", params![id, json!(colours)])?;
        }
    }
    // One at a time: a hundred large pictures are too much memory at once.
    let without: Vec<String> = conn
        .prepare("SELECT title_id FROM covers WHERE medium IS NULL")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in without {
        let large: Vec<u8> =
            conn.query_row("SELECT large FROM covers WHERE title_id = ?1", [&id], |row| row.get(0))?;
        // One that can't be read stays without, and the large one is sent.
        if let Some(medium) = pictures::medium_of(&large) {
            conn.execute("UPDATE covers SET medium = ?2 WHERE title_id = ?1", params![id, medium])?;
        }
    }
    Ok(())
}

/* ---------- Reading ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Size {
    pub fn parse(text: &str) -> Option<Self> {
        [("small", Self::Small), ("medium", Self::Medium), ("large", Self::Large)]
            .into_iter()
            .find_map(|(name, size)| (name == text).then_some(size))
    }
}

/// The bytes of a cover and its tag.
pub fn cover(conn: &Connection, id: &str, size: Size) -> rusqlite::Result<Option<(String, Vec<u8>)>> {
    let size = match size {
        Size::Small => "small",
        Size::Medium => "coalesce(medium, large)",
        Size::Large => "large",
    };
    conn.prepare_cached(&format!("SELECT tag, {size} FROM covers WHERE title_id = ?1"))?
        .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()
}

/// The title whose row has the cover: itself, or a name joined to it.
pub fn cover_id(known: &Known, title: &Title) -> Option<String> {
    known.cover_row(title).map(|(id, _)| id.to_owned())
}

pub fn suggestion_picture(conn: &Connection, id: &str, place: &str) -> rusqlite::Result<Option<Vec<u8>>> {
    conn.query_row(
        "SELECT small FROM title_suggestions WHERE title_id = ?1 AND CAST(place AS TEXT) = ?2",
        [id, place],
        |row| row.get(0),
    )
    .optional()
    .map(Option::flatten)
}

pub fn suggestions(conn: &Connection, id: &str) -> rusqlite::Result<Vec<Value>> {
    conn.prepare_cached(
        "SELECT place, source, source_id, facts, marked, small IS NOT NULL
         FROM title_suggestions WHERE title_id = ?1 ORDER BY place",
    )?
    .query_map([id], |row| {
        let (place, source, source_id): (i64, Origin, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let facts: Facts = serde_json::from_value(row.get(3)?).unwrap_or_default();
        let (marked, has_picture): (Option<String>, bool) = (row.get(4)?, row.get(5)?);
        Ok(json!({
            "source": source,
            "id": source_id,
            "picture": has_picture.then(|| format!("/api/v1/titles/{id}/suggestions/{place}/picture")),
            "marked": marked,
            "facts": described(Some(source), &facts),
        }))
    })?
    .collect()
}
