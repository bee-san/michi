//! Shows what a page makes of a cover (src/colours.rs):
//!
//!     cargo run --example colours -- cover.jpg another.png
//!
//! One line of JSON for each picture, made the way an upload is.

use anyhow::Context;
use michi::pictures;
use serde_json::json;

fn main() -> anyhow::Result<()> {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).with_context(|| format!("Can't read {path}"))?;
        match pictures::cover(&bytes) {
            Ok(cover) => println!(
                "{}",
                json!({ "file": path, "width": cover.width, "height": cover.height, "colours": cover.colours })
            ),
            Err(error) => println!("{}", json!({ "file": path, "error": error })),
        }
    }
    Ok(())
}
