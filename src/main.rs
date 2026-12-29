use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};
use chrono::{DateTime, Utc};
use clap::{Args, Parser, Subcommand};
use michi::ingest::{self, Batch, Payload};
use michi::model::IngestSource;
use michi::{anki, api, db, devices, lookup, words};
use rusqlite::Connection;

/// A Japanese study tracker that you run yourself.
///
/// It has no login: whoever can reach it can read and change the log.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// The database file
    #[arg(long, global = true, env = "MICHI_DB", default_value_os_t = home().join("michi.db"))]
    db: PathBuf,
    /// Sudachi's dictionary, for counting words. Without it, none are counted
    #[arg(
        long,
        global = true,
        env = "MICHI_DICTIONARY",
        default_value_os_t = home().join("dictionary/system_core.dic")
    )]
    dictionary: PathBuf,
    #[command(subcommand)]
    command: Command,
}

/// Where Michi keeps its files unless told otherwise.
fn home() -> PathBuf {
    let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let data = set("XDG_DATA_HOME").or_else(|| Some(set("HOME")?.join(".local/share")));
    data.unwrap_or_default().join("michi")
}

#[derive(Subcommand)]
enum Command {
    /// Run the site and the API
    Serve {
        /// The address to listen on
        #[arg(long, env = "MICHI_BIND", default_value = "127.0.0.1:27800")]
        bind: SocketAddr,
        /// The name in the address of the site. Requests for any other name are refused, except localhost
        #[arg(long, env = "MICHI_HOST", default_value = "localhost")]
        host: String,
        /// How many minutes to wait between two looks for new Anki reviews. 0 turns them off
        #[arg(long, env = "MICHI_ANKI_MINUTES", default_value_t = 15)]
        anki_minutes: u32,
        #[command(flatten)]
        anki: AnkiPlace,
    },
    /// Make the database, or bring it up to date
    Migrate,
    /// Make and stop tokens. Bots need one, apps don't
    #[command(subcommand)]
    Token(Token),
    /// Read Anki's reviews, and choose which decks count
    #[command(subcommand)]
    Anki(Anki),
    /// Read another app's data file
    Ingest {
        /// gsm, telly, lfg, bsm, gromit or tidepool
        #[arg(value_parser = app)]
        source: IngestSource,
        /// Its SQLite file. If there is one that ends in -wal next to it, that is read too
        file: PathBuf,
    },
    /// Count the words in a file of GameSentenceMiner, LearnFromGames or LearnFromGames Desktop, and leave the log as it is
    Words {
        /// gsm.db, lfg.db or bsm.db
        file: PathBuf,
    },
}

/// A source with a file. Anki has a command of its own.
fn app(name: &str) -> Result<IngestSource, String> {
    match IngestSource::parse(name) {
        Some(IngestSource::Anki) => Err("Anki is read with: michi anki sync".into()),
        Some(source) => Ok(source),
        None => Err("Use gsm, telly, lfg, bsm, gromit or tidepool".into()),
    }
}

#[derive(Subcommand)]
enum Token {
    /// Add a device and show its token, once
    Add {
        name: String,
        /// The token can look at everything and change nothing
        #[arg(long)]
        read_only: bool,
    },
    /// Show every device
    List,
    /// Stop a device's token from working
    Revoke { name: String },
}

#[derive(Subcommand)]
enum Anki {
    /// Read the collection now
    Sync(AnkiPlace),
    /// Show every deck, and whether it counts
    Decks,
    /// Leave a deck out, so that its reviews and cards don't count
    Skip { deck: String },
    /// Let a deck count again
    Count { deck: String },
}

/// Where Anki's collection is. Without either, Anki isn't read.
#[derive(Args)]
struct AnkiPlace {
    /// The folder on this machine with collection.anki2 in it
    #[arg(long, env = "MICHI_ANKI_DIR")]
    anki_dir: Option<PathBuf>,
    /// That folder on another machine or of another user, over SSH, as user@host:folder
    #[arg(long, env = "MICHI_ANKI_SSH")]
    anki_ssh: Option<String>,
    /// The key for SSH. ~/.ssh/id_ed25519 if this isn't set
    #[arg(long, env = "MICHI_ANKI_KEY")]
    anki_key: Option<PathBuf>,
}

impl AnkiPlace {
    /// Copies are made next to the database: /tmp can be a small RAM disk.
    /// `None` if nobody has said where the collection is.
    fn with_copies_beside(self, db: &Path) -> anyhow::Result<Option<api::Anki>> {
        // A variable that is there and empty is one that isn't set.
        let folder = self.anki_dir.filter(|folder| !folder.as_os_str().is_empty());
        let ssh = self.anki_ssh.filter(|place| !place.is_empty());
        let place = match (folder, ssh) {
            (Some(folder), _) => anki::Place::Folder(folder),
            (None, None) => return Ok(None),
            (None, Some(place)) => match place.split_once(':') {
                Some((host, folder)) if !host.is_empty() && !folder.is_empty() => {
                    let usual = || std::env::home_dir().unwrap_or_default().join(".ssh/id_ed25519");
                    let key = self.anki_key.unwrap_or_else(usual);
                    anki::Place::Ssh { host: host.into(), key, folder: folder.into() }
                }
                _ => bail!("“{place}” isn't a folder over SSH. Write it as user@host:folder."),
            },
        };
        let beside = db.parent().filter(|folder| !folder.as_os_str().is_empty());
        Ok(Some(api::Anki { place, copies: beside.unwrap_or(Path::new(".")).to_owned() }))
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,rmcp=warn".into()),
        )
        // Standard output is for what a command answers.
        .with_writer(std::io::stderr)
        .init();
    let conn = db::open(&cli.db)?;
    let dictionary = words::dictionary_at(cli.dictionary.clone());
    match cli.command {
        Command::Serve { bind, host, anki_minutes, anki } => {
            let mut app = api::App::new(conn, &host);
            app.anki = anki.with_copies_beside(&cli.db)?;
            app.ask = Some(lookup::internet());
            app.words = dictionary;
            serve(app, bind, Duration::from_secs(u64::from(anki_minutes) * 60))
        }
        Command::Migrate => {
            println!("{} is at version {}.", cli.db.display(), db::schema_version(&conn)?);
            Ok(())
        }
        Command::Token(Token::Add { name, read_only }) => {
            let add = if read_only { devices::add_read_only } else { devices::add };
            // Only the token goes to standard output, so it can be piped.
            println!("{}", add(&conn, &name)?);
            eprintln!("Copy the token now. It can't be shown again.");
            Ok(())
        }
        Command::Token(Token::List) => list(&devices::devices(&conn)?),
        Command::Token(Token::Revoke { name }) => devices::revoke(&conn, &name),
        Command::Anki(Anki::Sync(place)) => {
            let place = place.with_copies_beside(&cli.db)?;
            let place = place.context(
                "Michi doesn't know where Anki's collection is. Set MICHI_ANKI_DIR to the folder with \
                 collection.anki2 in it. docs/INGEST.md says where that is",
            )?;
            sync_anki(conn, dictionary, &place)
        }
        Command::Anki(Anki::Decks) => list_decks(&conn),
        Command::Anki(Anki::Skip { deck }) => count_deck(&conn, &deck, false),
        Command::Anki(Anki::Count { deck }) => count_deck(&conn, &deck, true),
        Command::Ingest { source, file } => ingest_file(conn, dictionary, &cli.db, source, &file),
        Command::Words { file } => count_words(conn, dictionary, &cli.db, &file),
    }
}

fn list(devices: &[devices::Device]) -> anyhow::Result<()> {
    if devices.is_empty() {
        println!("No tokens yet. Only bots need one: michi token add \"Study bot\"");
        return Ok(());
    }
    let time = |at: Option<DateTime<Utc>>, never: &str| {
        at.map_or(never.to_owned(), |at| at.format("%Y-%m-%d %H:%M UTC").to_string())
    };
    println!("{:<24} {:<22} {:<22} {:<8} Revoked", "Name", "Added", "Last seen", "May");
    for device in devices {
        println!(
            "{:<24} {:<22} {:<22} {:<8} {}",
            device.name,
            time(Some(device.created_at), ""),
            time(device.last_seen_at, "never"),
            if device.read_only { "read" } else { "change" },
            time(device.revoked_at, "no"),
        );
    }
    Ok(())
}

fn sync_anki(mut conn: Connection, words: Option<PathBuf>, anki: &api::Anki) -> anyhow::Result<()> {
    let copied = anki.place.copy(&anki.copies, None);
    let report = anki::store(&mut conn, Utc::now(), None, words, copied)
        .map_err(|error| anyhow::anyhow!(error.message))?
        .unwrap_or_default();
    println!("{}", report.note.unwrap_or_default());
    let counts = report.counts;
    println!("Sittings: {} added, {} updated, {} as before.", counts.added, counts.updated, counts.skipped);
    Ok(())
}

/// A copy of an app's file, made next to the database: the original is never
/// opened, so nothing can happen to it. The folder has to stay until it is read.
fn copy_of(db: &Path, file: &Path) -> anyhow::Result<(tempfile::TempDir, Payload)> {
    let folder = std::path::absolute(db)?;
    let folder = tempfile::tempdir_in(folder.parent().unwrap_or(Path::new("/")))?;
    let copy = folder.path().join("copy.sqlite");
    std::fs::copy(file, &copy).with_context(|| format!("Can't copy {}", file.display()))?;
    let wal = |path: &Path| {
        let mut name = path.as_os_str().to_owned();
        name.push("-wal");
        PathBuf::from(name)
    };
    if wal(file).exists() {
        std::fs::copy(wal(file), wal(&copy)).context("Can't copy the file that ends in -wal")?;
    }
    let payload = Payload::File(tempfile::TempPath::try_from_path(copy)?);
    Ok((folder, payload))
}

fn ingest_file(
    mut conn: Connection,
    words: Option<PathBuf>,
    db: &Path,
    source: IngestSource,
    file: &Path,
) -> anyhow::Result<()> {
    let (_folder, payload) = copy_of(db, file)?;
    let reader = ingest::reader(source).context("There is no reader for this app")?;
    let batch = Batch { payload, device_id: None, now: Utc::now(), words };
    let report =
        ingest::run(&mut conn, source, reader, &batch).map_err(|error| anyhow::anyhow!(error.message))?;
    println!("{}", report.note.unwrap_or_default());
    let counts = report.counts;
    println!("Entries: {} added, {} updated, {} as before.", counts.added, counts.updated, counts.skipped);
    for problem in report.problems {
        println!("{problem}");
    }
    Ok(())
}

fn count_words(
    mut conn: Connection,
    dictionary: Option<PathBuf>,
    db: &Path,
    file: &Path,
) -> anyhow::Result<()> {
    let dictionary = dictionary.context("There is no dictionary. docs/DEPLOY.md says how to install it")?;
    let (_folder, payload) = copy_of(db, file)?;
    let batch = Batch { payload, device_id: None, now: Utc::now(), words: None };
    let plain = |error: michi::error::Error| anyhow::anyhow!(error.message);
    words::switch_on(&conn, batch.now)?;
    let upload = words::Upload::read(&dictionary, &batch, words::Before::read(&conn)?).map_err(plain)?;
    let problems = upload.problems.clone();
    println!("{}", upload.store(&mut conn).map_err(plain)?.text());
    for problem in problems {
        println!("{problem}");
    }
    Ok(())
}

fn list_decks(conn: &Connection) -> anyhow::Result<()> {
    let decks = anki::decks(conn)?;
    if decks.is_empty() {
        println!("No decks yet. Read the collection first, with: michi anki sync");
        return Ok(());
    }
    let left_out = anki::decks_left_out(conn)?;
    println!("Counts    Cards  Deck");
    for deck in decks {
        let counts = if left_out.contains(&deck.id) { "no" } else { "yes" };
        println!("{counts:<6} {:>8}  {}", deck.cards, deck.name);
    }
    Ok(())
}

fn count_deck(conn: &Connection, name: &str, counts: bool) -> anyhow::Result<()> {
    let Some(deck) = anki::decks(conn)?.into_iter().find(|deck| deck.name == name) else {
        bail!("There is no deck “{name}”. This lists them: michi anki decks");
    };
    anki::count_deck(conn, deck.id, counts)?;
    println!("Saved. To work the numbers out again now: michi anki sync");
    Ok(())
}

#[tokio::main]
async fn serve(app: api::App, bind: SocketAddr, anki_every: Duration) -> anyhow::Result<()> {
    let listener =
        tokio::net::TcpListener::bind(bind).await.with_context(|| format!("Can't listen on {bind}"))?;
    tracing::info!("Michi {} is on http://{}", env!("CARGO_PKG_VERSION"), listener.local_addr()?);
    if !bind.ip().is_loopback() {
        tracing::warn!(
            "Michi has no login. Whoever can reach {bind} can read and change the log, so only do this on a \
             private network, and never on the internet. docs/DEPLOY.md has a safer way"
        );
    }
    if app.words.is_some() {
        app.run(|conn, now| Ok(words::switch_on(conn, now)?))
            .await
            .map_err(|error| anyhow::anyhow!(error.message))?;
    }
    if !anki_every.is_zero() && app.anki.is_some() {
        tokio::spawn(app.clone().keep_reading_anki(anki_every));
    }
    tokio::spawn(app.clone().keep_looking_up());
    axum::serve(listener, api::router(app)).with_graceful_shutdown(stop_signal()).await?;
    tracing::info!("Stopped");
    Ok(())
}

/// Waits for Ctrl+C, or for systemd to stop the service.
async fn stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate()).expect("signals work on Unix");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}
