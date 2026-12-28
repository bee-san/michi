//! A Michi with a small dictionary, for the tests of words and lines.
#![allow(dead_code)] // Not every test needs all of it.

#[path = "dictionary.rs"]
pub mod dictionary;

use std::path::Path;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use chrono::{DateTime, Utc};
use michi::api::{self, App};
use michi::db;
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Value, json};
use tower::ServiceExt;

pub fn friday() -> DateTime<Utc> {
    "2026-12-18T20:00:00Z".parse().unwrap()
}

/// A Michi with the small dictionary, or without one.
pub struct Site(pub App);

impl Site {
    pub fn new(has_dictionary: bool) -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = friday;
        app.words = has_dictionary.then(dictionary::path);
        Self(app)
    }

    pub async fn ask(&self, method: Method, path: &str, kind: &str, body: Vec<u8>) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "michi.example")
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(body))
            .unwrap();
        let answer = api::router(self.0.clone()).oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    pub async fn stats(&self, query: &str) -> Value {
        let (status, answer) =
            self.ask(Method::GET, &format!("/stats/words{query}"), "text/plain", vec![]).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    pub async fn upload(&self, path: &str, sql: &str) -> (u16, Value) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("app.db");
        Connection::open(&file).unwrap().execute_batch(sql).unwrap();
        self.send(path, &file).await
    }

    pub async fn send(&self, path: &str, file: &Path) -> (u16, Value) {
        let mut body =
            b"--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\n\r\n".to_vec();
        body.extend(std::fs::read(file).unwrap());
        body.extend(b"\r\n--x--\r\n");
        self.ask(Method::POST, path, "multipart/form-data; boundary=x", body).await
    }

    pub async fn rows(&self, rows: Value) -> Value {
        let body = json!({ "rows": rows }).to_string().into_bytes();
        let (status, answer) = self.ask(Method::POST, "/ingest/gsm", "application/json", body).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    pub async fn sql(&self, sql: String) {
        self.0.run(move |conn, _| Ok(conn.execute_batch(&sql)?)).await.unwrap();
    }

    /// Everything in the database as text.
    pub async fn everything(&self) -> String {
        self.0
            .run(|conn, _| {
                let tables: Vec<String> = conn
                    .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let mut all = String::new();
                for table in tables {
                    let mut statement = conn.prepare(&format!("SELECT * FROM {table}"))?;
                    let columns = statement.column_count();
                    let mut rows = statement.query([])?;
                    while let Some(row) = rows.next()? {
                        for column in 0..columns {
                            match row.get_ref(column)? {
                                ValueRef::Text(text) => all += &String::from_utf8_lossy(text),
                                other => all += &format!("{other:?}"),
                            }
                            all.push(' ');
                        }
                    }
                }
                Ok(all)
            })
            .await
            .unwrap()
    }
}

pub fn line(id: &str, at: &str, text: &str) -> Value {
    let at = at.parse::<DateTime<Utc>>().unwrap().timestamp();
    json!({ "id": id, "game_id": "g", "game_name": "Quest", "line_text": text, "timestamp": at })
}
