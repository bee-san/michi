//! Reads the apps that record Japanese by themselves: GameSentenceMiner, Telly,
//! LearnFromGames, Gromit Reader and Tidepool. docs/INGEST.md has the rules.
//!
//! Each app has a reader that turns what was sent into records ([`records`]).
//! Those are remembered, and the entries are worked out from all of them
//! ([`runs`]), so a few new lines at a time end up as one session. Tidepool has
//! a log of its own, whose entries are copied as they are.

pub mod bsm;
pub mod gromit;
pub mod gsm;
pub mod lfg;
pub(crate) mod records;
mod runs;
pub(crate) mod tables;
pub mod telly;
pub mod tidepool;
