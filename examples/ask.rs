//! Asks the real sites about titles and shows what Michi would do with the
//! answers. Nothing is kept. For trying out the rules in src/lookup.rs:
//!
//!     cargo run --example ask -- visual_novels "Summer Pockets"
//!     cargo run --example ask -- --compare reading names.txt
//!
//! The second one asks each site by itself, one name in each line of the file.

use anyhow::Context;
use michi::lookup::{self, Answer};

fn main() -> anyhow::Result<()> {
    let mut words = std::env::args().skip(1).peekable();
    let compare = words.next_if(|word| word == "--compare").is_some();
    let kind = words.next().filter(|kind| !lookup::sites_for(kind).is_empty());
    let kind = kind.context("Name an activity: visual_novels, watching or reading")?;
    let name = words.next().context("Then a title, in quotes")?;
    let ask = lookup::internet();
    if compare {
        for name in std::fs::read_to_string(&name)?.lines() {
            println!("{name}");
            for source in lookup::sites_for(&kind) {
                let said = match lookup::ask_one(&ask, *source, &kind, name) {
                    Ok(Answer::Sure(one)) => {
                        let facts = &one.facts;
                        format!("sure: {} {:?}, {:?}, {:?}", one.id, facts.name, facts.kind, facts.released)
                    }
                    Ok(Answer::Named(found) | Answer::Others(found)) => {
                        let names: Vec<_> =
                            found.iter().take(4).filter_map(|one| one.facts.name.as_deref()).collect();
                        format!("open: {} {names:?}", found.len())
                    }
                    Err(error) => format!("{error:#}"),
                };
                println!("  {}: {said}", source.name());
            }
        }
        return Ok(());
    }
    let outcome = lookup::look_up(&ask, &kind, &name, &[], false)?;
    if let Some((sure, cover)) = &outcome.sure {
        println!("Sure: {} {}", sure.id, serde_json::to_string_pretty(&sure.facts)?);
        match cover {
            Some(cover) => println!(
                "Cover from {}: {} × {}, {} and {} bytes",
                cover.source.name(),
                cover.picture.width,
                cover.picture.height,
                cover.picture.large.len(),
                cover.picture.small.len()
            ),
            None => println!("No cover. Marked: {:?}", sure.marked),
        }
    }
    for (found, small) in &outcome.suggestions {
        let bytes = small.as_ref().map(Vec::len);
        println!(
            "Could be: {} {} {:?}, {:?}, {:?} characters, picture {bytes:?}, marked {:?}",
            found.source.name(),
            found.id,
            found.facts.name,
            found.facts.kind,
            found.facts.characters,
            found.marked
        );
    }
    Ok(())
}
