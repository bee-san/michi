//! The way to the sites: which ones there are, how long Michi waits between two
//! requests, and what it does when a site says to wait longer.

use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use chrono::{DateTime, Utc};

use super::Asker;
use crate::facts::site_of;

/// The sites, whose turn a request takes, and how many milliseconds later the
/// next one may go out: within what they allow (docs/COVERS.md). Anything else
/// is refused, also as a redirect.
const HOSTS: &[(&str, &str, u64)] = &[
    // One queue, so that Jiten gets one request a second in all.
    ("api.jiten.moe", "Jiten", 1000),
    ("cdn.jiten.moe", "Jiten", 1000),
    ("api.vndb.org", "VNDB", 1500),
    ("t.vndb.org", "VNDB’s pictures", 200),
    ("api.tvmaze.com", "TVmaze", 550),
    ("static.tvmaze.com", "TVmaze’s pictures", 200),
    ("openlibrary.org", "Open Library", 1100),
    ("covers.openlibrary.org", "Open Library’s covers", 500),
    // Where Open Library keeps its covers.
    ("archive.org", "archive.org", 200),
    (".archive.org", "archive.org", 200),
];

fn turn_for(url: &str) -> anyhow::Result<(&'static str, Duration)> {
    let host = url.strip_prefix("https://").and_then(|rest| rest.split('/').next()).unwrap_or_default();
    let known = |name: &str| if name.starts_with('.') { host.ends_with(name) } else { host == name };
    match HOSTS.iter().find(|(name, ..)| known(name)) {
        Some((_, who, pause)) => Ok((who, Duration::from_millis(*pause))),
        None => bail!("“{host}” isn't one of the sites Michi asks"),
    }
}

/// A request waits this long for its turn at most. A site that wants to be left
/// alone for longer isn't asked at all until then.
const PATIENCE: Duration = Duration::from_secs(60);

/// For a site that says it is too much, but not for how long, and the longest
/// that is believed.
const USUAL_REST: Duration = Duration::from_secs(60);
const LONGEST_REST: Duration = Duration::from_secs(24 * 60 * 60);

/// When each site may be asked next.
#[derive(Default)]
struct Turns(Mutex<HashMap<&'static str, Instant>>);

impl Turns {
    /// How long to wait before asking. The turn is taken then.
    fn take(&self, now: Instant, who: &'static str, pause: Duration) -> anyhow::Result<Duration> {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let turn = turns.get(who).map_or(now, |next| now.max(*next));
        let wait = turn - now;
        if wait > PATIENCE {
            bail!("{who} wants to be left alone for {} more minutes", wait.as_secs().div_ceil(60));
        }
        turns.insert(who, turn + pause);
        Ok(wait)
    }

    /// Nobody asks this site before that.
    fn rest(&self, now: Instant, who: &'static str, rest: Duration) {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let next = turns.entry(who).or_insert(now);
        *next = (*next).max(now + rest);
    }
}

/// What `Retry-After` says: seconds, or a time.
fn rest_of(header: Option<&str>, now: DateTime<Utc>) -> Duration {
    let seconds = |text: &str| text.parse().ok().map(Duration::from_secs);
    let until = |text: &str| {
        let until = DateTime::parse_from_rfc2822(text).ok()?;
        Some((until.to_utc() - now).to_std().unwrap_or_default())
    };
    let rest = header.map(str::trim).and_then(|text| seconds(text).or_else(|| until(text)));
    rest.unwrap_or(USUAL_REST).min(LONGEST_REST)
}

/// An answer that would be the same the next time: the site doesn't have this,
/// or says it in a way that this Michi doesn't know.
#[derive(Debug)]
pub struct NoUse(pub String);

impl fmt::Display for NoUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoUse {}

/// The real sites.
pub fn internet() -> Asker {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("Michi/", env!("CARGO_PKG_VERSION"), " (+", env!("CARGO_PKG_REPOSITORY"), ")"))
        .build()
        .into();
    let turns = Turns::default();
    Arc::new(move |ask| {
        let mut url = ask.url.clone();
        for _ in 0..5 {
            let (who, pause) = turn_for(&url)?;
            std::thread::sleep(turns.take(Instant::now(), who, pause)?);
            let mut answer = match &ask.body {
                Some(body) => agent.post(&url).header("Content-Type", "application/json").send(body.as_str()),
                None => agent.get(&url).call(),
            }
            .with_context(|| format!("{who} didn't answer"))?;
            let header = |name: &str| answer.headers().get(name).and_then(|value| value.to_str().ok());
            match answer.status().as_u16() {
                200..=299 => {}
                300..=399 => {
                    url = header("location").context("a redirect without an address")?.to_owned();
                    continue;
                }
                status @ (429 | 503) => {
                    let rest = rest_of(header("retry-after"), Utc::now());
                    turns.rest(Instant::now(), who, rest);
                    bail!("{who} answered {status} and gets a rest of {} seconds", rest.as_secs());
                }
                status @ (400..=407 | 409..=499) => {
                    return Err(NoUse(format!("{who} answered {status}")).into());
                }
                status => bail!("{who} answered {status}"),
            }
            let mut bytes = Vec::new();
            answer.body_mut().as_reader().take(ask.most as u64 + 1).read_to_end(&mut bytes)?;
            if bytes.len() > ask.most {
                return Err(NoUse(format!("the answer of {who} is larger than {} bytes", ask.most)).into());
            }
            return Ok(bytes);
        }
        bail!("too many redirects from {}", site_of(&ask.url))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sites_are_asked() {
        for url in [
            "https://api.jiten.moe/api/media-deck/get-media-decks?deckIds=78",
            "https://cdn.jiten.moe/78/cover.jpg",
            "https://api.vndb.org/kana/vn",
            "https://static.tvmaze.com/uploads/a.jpg",
            "https://ia601601.us.archive.org/view_archive.php?a=b",
        ] {
            assert!(turn_for(url).is_ok(), "{url}");
        }
        for url in [
            // The pages of Jiten are for people.
            "https://jiten.moe/decks/media/78/detail",
            "https://www.jiten.moe/",
            "http://api.vndb.org/kana/vn",
            "https://127.0.0.1:27800/",
            "https://api.vndb.org.example.com/",
            "https://api.vndb.org@example.com/",
            "https://evilarchive.org/",
            "file:///etc/passwd",
        ] {
            assert!(turn_for(url).is_err(), "{url}");
        }
    }

    #[test]
    fn jiten_gets_one_request_a_second_pictures_too() {
        let (turns, now) = (Turns::default(), Instant::now());
        let mut waits = vec![];
        for url in
            ["https://api.jiten.moe/api", "https://cdn.jiten.moe/1/cover.jpg", "https://api.jiten.moe/b"]
        {
            let (who, pause) = turn_for(url).unwrap();
            waits.push(turns.take(now, who, pause).unwrap().as_millis());
        }
        assert_eq!(waits, [0, 1000, 2000]);
        // Another site doesn't have to wait for that.
        let (who, pause) = turn_for("https://api.vndb.org/kana/vn").unwrap();
        assert_eq!(turns.take(now, who, pause).unwrap(), Duration::ZERO);
    }

    #[test]
    fn a_site_that_wants_a_rest_gets_it() {
        let (turns, now) = (Turns::default(), Instant::now());
        let second = Duration::from_secs(1);
        turns.rest(now, "Jiten", 30 * second);
        assert_eq!(turns.take(now, "Jiten", second).unwrap(), 30 * second);
        turns.rest(now, "Jiten", 600 * second);
        let error = turns.take(now, "Jiten", second).unwrap_err().to_string();
        assert_eq!(error, "Jiten wants to be left alone for 10 more minutes");
        assert_eq!(turns.take(now + 600 * second, "Jiten", second).unwrap(), Duration::ZERO);
        assert_eq!(turns.take(now, "VNDB", second).unwrap(), Duration::ZERO);
    }

    #[test]
    fn retry_after_is_seconds_or_a_time() {
        let now = "2026-12-26T21:00:00Z".parse().unwrap();
        for (header, seconds) in [
            (Some("17"), 17),
            (Some(" 0 "), 0),
            (Some("Sat, 26 Dec 2026 21:02:00 GMT"), 120),
            (Some("Sat, 26 Dec 2026 20:00:00 GMT"), 0),
            (Some("soon"), 60),
            (Some("99999999"), 86_400),
            (None, 60),
        ] {
            assert_eq!(rest_of(header, now).as_secs(), seconds, "{header:?}");
        }
    }
}
