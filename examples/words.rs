//! Prints the words Michi counts in each line of its input, to judge the rules
//! in `src/words/splitter.rs` on real text:
//!
//!     cargo run --release --example words -- system_core.dic < lines.txt
//!
//! Each line has its words as “dictionary form/key”, with a tab between them.
//! `--cards` takes each line as the first field of a card.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use clap::Parser;
use michi::words::Splitter;

#[derive(Parser)]
struct Options {
    dictionary: PathBuf,
    #[arg(long)]
    cards: bool,
}

fn main() -> anyhow::Result<()> {
    let options = Options::parse();
    let splitter = Splitter::open(&options.dictionary)?;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let words = if options.cards {
            splitter.on_card(&line)?.into_iter().collect()
        } else {
            splitter.words(&line)?
        };
        let words: Vec<_> = words.iter().map(|word| format!("{}/{}", word.word, word.key)).collect();
        writeln!(out, "{}", words.join("\t"))?;
    }
    Ok(())
}
