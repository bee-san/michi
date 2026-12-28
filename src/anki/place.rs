//! Where the collection is, and copying it.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use axum::http::StatusCode;
use tempfile::TempDir;

use crate::error::{self, Error};

/// The collection, and what SQLite hasn't moved into it yet. Without the
/// second one the newest reviews are missing.
const FILES: [&str; 2] = ["collection.anki2", "collection.anki2-wal"];

/// How often to copy again when a sync changed the files meanwhile.
const TRIES: u32 = 5;

/// The name of a folder with a copy starts with this.
const COPY: &str = ".anki-copy-";

/// Where the sync server keeps the collection.
#[derive(Debug, Clone)]
pub enum Place {
    /// A folder on this machine.
    Folder(PathBuf),
    /// A folder that only another user can read, reached over SSH.
    Ssh { host: String, key: PathBuf, folder: String },
}

/// A copy of the collection. It is deleted when this goes.
#[derive(Debug)]
pub struct Copy {
    folder: TempDir,
    version: String,
}

impl Copy {
    pub fn file(&self) -> PathBuf {
        self.folder.path().join(FILES[0])
    }

    /// Size and time of change of both files. While this stays the same, so
    /// does the collection.
    pub fn version(&self) -> &str {
        &self.version
    }
}

impl Place {
    /// Copies the collection into a new folder inside `into`. `None` if it is
    /// still the version that was `seen`.
    pub fn copy(&self, into: &Path, seen: Option<&str>) -> error::Result<Option<Copy>> {
        self.try_copy(into, seen).map_err(|error| {
            tracing::error!("Can't copy Anki's collection: {error:#}");
            Error::new(
                StatusCode::BAD_GATEWAY,
                "Michi can’t get Anki’s collection from the sync server. Check that the server is running, \
                 then try again. Michi’s log has the reason.",
            )
        })
    }

    fn try_copy(&self, into: &Path, seen: Option<&str>) -> anyhow::Result<Option<Copy>> {
        let mut version = self.version()?;
        if seen == Some(version.as_str()) {
            return Ok(None);
        }
        remove_leftovers(into);
        for _ in 0..TRIES {
            let folder = tempfile::Builder::new()
                .prefix(COPY)
                .tempdir_in(into)
                .with_context(|| format!("Can't make a folder in {}", into.display()))?;
            for (name, state) in FILES.iter().zip(version.split(' ')) {
                if state != "-" {
                    self.fetch(name, &folder.path().join(name))
                        .with_context(|| format!("Can't copy {name}"))?;
                }
            }
            // Both files have to be from the same moment.
            let after = self.version()?;
            if after == version {
                return Ok(Some(Copy { folder, version }));
            }
            version = after;
            std::thread::sleep(Duration::from_secs(1));
        }
        bail!("It changed during each of {TRIES} copies, so a sync is probably going on")
    }

    /// The size of each file and when it changed, or “-” if there is none.
    fn version(&self) -> anyhow::Result<String> {
        let version = match self {
            Self::Folder(folder) => {
                format!("{} {}", state(&folder.join(FILES[0]))?, state(&folder.join(FILES[1]))?)
            }
            Self::Ssh { folder, .. } => {
                let [first, second] =
                    FILES.map(|name| format!("stat -c %s:%.9Y {name} 2>/dev/null || echo -"));
                let look = format!("cd {} && {{ {first}; {second}; }}", quoted(folder));
                String::from_utf8(self.ssh(&look, Stdio::piped())?)?
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        };
        if version.split(' ').count() != FILES.len() || version.starts_with('-') {
            bail!("There is no {} in {self:?}", FILES[0]);
        }
        Ok(version)
    }

    fn fetch(&self, name: &str, to: &Path) -> anyhow::Result<()> {
        match self {
            Self::Folder(folder) => {
                std::fs::copy(folder.join(name), to)?;
            }
            Self::Ssh { folder, .. } => {
                self.ssh(&format!("cat {}/{name}", quoted(folder)), File::create(to)?.into())?;
            }
        }
        Ok(())
    }

    /// Runs a command on the other side. Michi only ever sends the two above,
    /// which read.
    fn ssh(&self, command: &str, to: Stdio) -> anyhow::Result<Vec<u8>> {
        let Self::Ssh { host, key, .. } = self else { bail!("{self:?} isn't reached over SSH") };
        let output = Command::new("ssh")
            // No configuration files: everything needed is said here. In the sandbox of the
            // service, the system's file seems to belong to somebody else, which ssh refuses.
            .args(["-F", "none"])
            .arg("-i")
            .arg(key)
            .args(["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"])
            .args(["-o", "ServerAliveInterval=10", "-o", "ServerAliveCountMax=3"])
            .args(["--", host, command])
            .stdin(Stdio::null())
            .stdout(to)
            .stderr(Stdio::piped())
            .output()
            .context("Can't start ssh")?;
        if !output.status.success() {
            bail!("ssh to {host}: {}, {}", output.status, String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(output.stdout)
    }
}

fn state(file: &Path) -> anyhow::Result<String> {
    match file.metadata() {
        Ok(found) => {
            let changed = found.modified()?.duration_since(UNIX_EPOCH)?;
            Ok(format!("{}:{}.{:09}", found.len(), changed.as_secs(), changed.subsec_nanos()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok("-".to_owned()),
        Err(error) => Err(error).with_context(|| format!("Can't look at {}", file.display())),
    }
}

/// Text as one word for the shell on the other side.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Deletes copies that a killed Michi left behind. One that is younger than a
/// day may still be in use.
fn remove_leftovers(folder: &Path) {
    let old = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    for entry in folder.read_dir().into_iter().flatten().flatten() {
        let is_old = || entry.metadata().and_then(|data| data.modified()).is_ok_and(|at| at < old);
        if entry.file_name().to_string_lossy().starts_with(COPY) && is_old() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn a_folder_is_one_word_for_the_shell() {
        assert_eq!(quoted("apps/anki sync"), "'apps/anki sync'");
        assert_eq!(quoted("it's; ls"), r"'it'\''s; ls'");
    }
}
