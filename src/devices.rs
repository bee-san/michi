//! Tokens, and the devices they are for: the bots that use /mcp, and anything
//! else that should say who it is or only be able to read. Apps need none.
//!
//! A token is shown once, when it is made. The database keeps its SHA-256.
//! The token is 32 random bytes, so a plain hash is enough: there is nothing
//! to guess.

use anyhow::{Context, bail};
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::model::{new_id, utc_text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    /// Its token is refused for every change.
    pub read_only: bool,
}

/// Whose token a call came with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub id: String,
    pub read_only: bool,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 32 random bytes, as hex digits.
fn secret() -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).context("Can't get random bytes from the system")?;
    Ok(hex(&bytes))
}

/// What the database keeps of a token.
pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// Adds a device and returns its token, which can't be shown again.
pub fn add(conn: &Connection, name: &str) -> anyhow::Result<String> {
    add_with(conn, name, false)
}

/// The same, with a token that can only read.
pub fn add_read_only(conn: &Connection, name: &str) -> anyhow::Result<String> {
    add_with(conn, name, true)
}

fn add_with(conn: &Connection, name: &str, read_only: bool) -> anyhow::Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!("The device needs a name, for example “Study bot”.");
    }
    if devices(conn)?
        .iter()
        .any(|device| device.revoked_at.is_none() && device.name.eq_ignore_ascii_case(name))
    {
        bail!("“{name}” already has a token. Choose another name, or revoke that token first.");
    }
    let token = format!("michi_{}", secret()?);
    conn.execute(
        "INSERT INTO devices (id, name, token_hash, created_at, read_only) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![new_id(), name, token_hash(&token), utc_text(Utc::now()), read_only],
    )?;
    Ok(token)
}

/// The device a token belongs to, if the token works. Notes that the device was
/// seen, at most once a minute to save writes.
pub fn seen(conn: &Connection, token: &str, now: DateTime<Utc>) -> rusqlite::Result<Option<Seen>> {
    let found: Option<(Seen, Option<DateTime<Utc>>)> = conn
        .prepare_cached(
            "SELECT id, read_only, last_seen_at FROM devices WHERE token_hash = ?1 AND revoked_at IS NULL",
        )?
        .query_row([token_hash(token)], |row| {
            Ok((Seen { id: row.get(0)?, read_only: row.get(1)? }, row.get(2)?))
        })
        .optional()?;
    let Some((device, last_seen)) = found else { return Ok(None) };
    let is_old = last_seen.is_none_or(|seen| now - seen >= Duration::minutes(1));
    // Not while an import is writing: the next call notes it.
    if is_old && conn.is_autocommit() {
        conn.execute(
            "UPDATE devices SET last_seen_at = ?2 WHERE id = ?1",
            params![device.id, utc_text(now)],
        )?;
    }
    Ok(Some(device))
}

/// Stops a device's token from working. Its entries stay.
pub fn revoke(conn: &Connection, name: &str) -> anyhow::Result<()> {
    let changed = conn.execute(
        "UPDATE devices SET revoked_at = ?2 WHERE name = ?1 AND revoked_at IS NULL",
        params![name.trim(), utc_text(Utc::now())],
    )?;
    if changed == 0 {
        bail!("No device called “{name}” has a working token. See “michi token list”.");
    }
    Ok(())
}

/// The same for the device with this ID. `None` if there is none. Revoking one
/// twice keeps the first time.
pub fn revoke_by_id(conn: &Connection, id: &str, now: DateTime<Utc>) -> rusqlite::Result<Option<Device>> {
    conn.execute(
        "UPDATE devices SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
        params![id, utc_text(now)],
    )?;
    Ok(devices(conn)?.into_iter().find(|device| device.id == id))
}

/// Every device, oldest first, revoked ones too.
pub fn devices(conn: &Connection) -> rusqlite::Result<Vec<Device>> {
    conn.prepare_cached(
        "SELECT id, name, created_at, last_seen_at, revoked_at, read_only FROM devices ORDER BY created_at, id",
    )?
    .query_map([], |row| {
        Ok(Device {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
            last_seen_at: row.get(3)?,
            revoked_at: row.get(4)?,
            read_only: row.get(5)?,
        })
    })?
    .collect()
}
