//! The book of the commit this tool was built from, printed with no network and no checkout.

use std::io::{self, Write};

include!(concat!(env!("OUT_DIR"), "/book.rs"));

/// Print `llms.txt` with no argument, `llms-full.txt` for `--full`, or one chapter by name.
pub(crate) fn print(what: Option<&str>) -> Result<(), String> {
    let text = match what {
        None => INDEX,
        Some("--full") => FULL,
        Some(name) => {
            let name = name.strip_suffix(".md").unwrap_or(name);
            CHAPTERS
                .iter()
                .find(|(chapter, _)| *chapter == name)
                .map(|(_, text)| *text)
                .ok_or_else(|| {
                    let names: Vec<_> = CHAPTERS.iter().map(|(chapter, _)| *chapter).collect();
                    format!("no chapter {name}. Chapters: {}", names.join(", "))
                })?
        }
    };
    io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(|error| error.to_string())
}

/// The chapters' names, in the book's order.
pub(crate) fn chapters() -> impl Iterator<Item = &'static str> {
    CHAPTERS.iter().map(|(name, _)| *name)
}
