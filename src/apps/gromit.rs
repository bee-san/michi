//! Gromit Reader, the book reader: one row for each page it showed. The rules
//! are Gromit's own, as Tidepool has them (its `gromit.rs`).

use rusqlite::Connection;
use serde_json::json;

use super::records::{self, Found, MILLISECOND, Record, SECOND, Work};
use super::runs::{self, Credit, Shown};
use super::tables::{App, Table, Tables};
use crate::error::Result;
use crate::ingest::{Batch, Report};
use crate::model::{IngestSource, Source};

const APP: App = App {
    name: "Gromit Reader",
    file: "reading-log.sqlite",
    tables: &[Table {
        name: "pages_read",
        needs: &["id", "book_id", "book_title", "book_path", "mode", "chars", "started_at", "duration_ms"],
        takes: &[],
        optional: false,
    }],
};

/// A page shown for less than this was flicked past.
const FLICKED: i64 = 2 * SECOND;

/// The most a page counts for. After that, they were away.
const LONGEST_PAGE: i64 = 300 * SECOND;

pub fn read(conn: &Connection, batch: &Batch) -> Result<Report> {
    let tables = Tables::open(batch, &APP)?;
    let mut found = Found::default();
    let mut works = Vec::new();
    found.records = tables.read("pages_read", &mut found.problems, |row| {
        let (at, shown) = (row.at("started_at", MILLISECOND)?, row.length("duration_ms", MILLISECOND)?);
        let mode = Some(row.text("mode")).filter(|mode| !mode.is_empty()).unwrap_or("reader");
        // A run ends where the mode changes, so a book has a work for each.
        let work = format!("{}#{mode}", row.id("book_id")?);
        let title = Some(row.text("book_title")).filter(|title| !title.is_empty());
        let title = title.unwrap_or_else(|| file_name(row.text("book_path"))).to_owned();
        works.push((work.clone(), Work { title, kind: mode.to_owned() }));
        Ok(Record {
            id: format!("page:{}@{}", row.id("id")?, at / MILLISECOND),
            kind: "page".into(),
            work,
            at,
            length: shown,
            counted: shown,
            chars: row.count("chars")?,
            lines: 1,
            ..Record::default()
        })
    })?;
    found.works = works.into_iter().collect();
    records::store(conn, IngestSource::Gromit, batch, &found)?;

    let mut report = rebuild(conn, batch)?;
    report.problems = found.problems;
    Ok(report)
}

/// What a file is called, without its folder and its ending.
fn file_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |(name, _)| name).trim()
}

fn rebuild(conn: &Connection, batch: &Batch) -> anyhow::Result<Report> {
    let mut pages = records::records(conn, IngestSource::Gromit)?;
    for page in &mut pages {
        if page.counted < FLICKED {
            (page.counted, page.chars, page.lines) = (0, 0, 0);
        }
        page.counted = page.counted.min(LONGEST_PAGE);
    }
    let credits: Vec<_> = pages.iter().map(|page| Credit { time: page.counted, ends: false }).collect();
    let mut runs = runs::runs(&pages.iter().collect::<Vec<_>>(), &credits);
    runs.retain(|run| run.counted > 0);
    let works = records::works(conn, IngestSource::Gromit)?;
    runs::write(conn, batch, Source::Gromit, &works, runs, |work| Shown {
        activity: "reading",
        title: if work.title.is_empty() { "Unknown book".into() } else { work.title.clone() },
        detail: Some(json!({ "mode": work.kind })),
    })
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn a_book_without_a_title_is_called_by_its_file() {
        assert_eq!(file_name("C:\\Users\\me\\Books\\無題.epub"), "無題");
        assert_eq!(file_name("/home/me/こころ.v2.pdf"), "こころ.v2");
        assert_eq!(file_name("C:\\Books\\.epub"), "");
    }
}
