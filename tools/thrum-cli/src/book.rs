//! The book of the commit this tool was built from, read with no network and no checkout: its
//! chapters, the reference to every SDK item, and the error codes its `errors` chapter lists.

use std::sync::LazyLock;

mod lookup;
mod search;
mod words;

pub(crate) use lookup::{Answer, find};
pub(crate) use search::{Hit, search};
pub(crate) use words::Search;
#[cfg(test)]
pub(crate) use words::lettered;

include!(concat!(env!("OUT_DIR"), "/book.rs"));

/// The chapters' names, in the book's order.
pub(crate) fn chapters() -> impl Iterator<Item = &'static str> {
    CHAPTERS.iter().map(|(name, _)| *name)
}

/// A heading and the text under it, the heading's own line included.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Section {
    pub(crate) level: usize,
    pub(crate) title: &'static str,
    pub(crate) text: &'static str,
}

impl Section {
    /// The name that opens the section, as in `rules#order-rules`.
    pub(crate) fn slug(&self) -> String {
        let mut slug = String::new();
        for character in self.title.chars() {
            if character.is_alphanumeric() || character == '_' {
                slug.extend(character.to_lowercase());
            } else if matches!(character, ' ' | '-') {
                slug.push('-');
            }
        }
        slug
    }
}

/// The sections of a Markdown text whose headings go no deeper than `depth`, skipping code.
/// A section's text runs to the next heading of its own level or above.
pub(crate) fn sections(text: &'static str, depth: usize) -> Vec<Section> {
    let mut heads = Vec::new();
    let mut at = 0;
    let mut code = false;
    for line in text.split_inclusive('\n') {
        if line.starts_with("```") {
            code = !code;
        } else if !code && line.starts_with('#') {
            let level = line.bytes().take_while(|byte| *byte == b'#').count();
            if level <= depth && line.as_bytes().get(level) == Some(&b' ') {
                heads.push((at, level, line[level..].trim()));
            }
        }
        at += line.len();
    }
    (0..heads.len())
        .map(|index| {
            let (start, level, title) = heads[index];
            let end = heads[index + 1..]
                .iter()
                .find(|head| head.1 <= level)
                .map_or(text.len(), |head| head.0);
            Section {
                level,
                title,
                text: text[start..end].trim_end(),
            }
        })
        .collect()
}

/// A row of three cells in one of a chapter's tables, with the title of the part it stands in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Row {
    pub(crate) part: &'static str,
    pub(crate) cells: [&'static str; 3],
}

/// Every such row of a chapter, headings among them.
pub(crate) fn rows(name: &str) -> Vec<Row> {
    let parts = sections(chapter(name).unwrap_or_default(), 2);
    let rows = parts.into_iter().skip(1).flat_map(|part| {
        part.text.lines().filter_map(move |line| {
            let line = line.strip_prefix('|')?.strip_suffix('|')?;
            let mut cells = line.split('|').map(str::trim);
            Some(Row {
                part: part.title,
                cells: [cells.next()?, cells.next()?, cells.next()?],
            })
        })
    });
    rows.collect()
}

/// An SDK item from the reference: a type, trait, function or macro, or a member of one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Item {
    /// Its path as the reference writes it, such as `thrum::Scene` or `Scene::camera`.
    pub(crate) path: &'static str,
    pub(crate) text: &'static str,
}

impl Item {
    /// The first sentence of prose in the item's text.
    pub(crate) fn summary(&self) -> String {
        let mut code = false;
        let mut prose = String::new();
        for line in self.text.lines().skip(1) {
            if line.starts_with("```") {
                code = !code;
            } else if !code && !line.trim().is_empty() {
                prose.push_str(line.trim());
                prose.push(' ');
                continue;
            }
            if !prose.is_empty() {
                break;
            }
        }
        let end = prose.find(". ").map_or(prose.len(), |end| end + 1);
        prose[..end].trim_end().to_owned()
    }
}

/// Every item of the reference that follows the chapters in the whole book.
pub(crate) fn items() -> &'static [Item] {
    static ITEMS: LazyLock<Vec<Item>> = LazyLock::new(read_items);
    &ITEMS
}

fn read_items() -> Vec<Item> {
    let start = FULL.rfind("\n# Reference\n").map_or(0, |at| at + 1);
    let all = sections(&FULL[start..], 3);
    all.iter()
        .enumerate()
        .filter_map(|(index, section)| {
            let path = section.title.strip_prefix('`')?.strip_suffix('`')?;
            // The macros call these; no game does.
            if path.contains("::__") {
                return None;
            }
            // An item's own text stops where its first member starts.
            let text = all[index + 1..]
                .iter()
                .take_while(|next| next.level > section.level)
                .find_map(|next| section.text.find(next.text))
                .map_or(section.text, |end| section.text[..end].trim_end());
            Some(Item { path, text })
        })
        .collect()
}

/// One error code with what it means and what to do.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Code {
    pub(crate) name: &'static str,
    pub(crate) meaning: &'static str,
    pub(crate) remedy: &'static str,
}

/// The SDK's codes, from the tables of the `errors` chapter.
pub(crate) fn codes() -> Vec<Code> {
    chapter("errors")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut cells = line.strip_prefix("| T")?.split(" | ");
            let name = &line[2..=2 + cells.next()?.len()];
            let meaning = cells.next()?;
            let remedy = cells.next()?.trim_end_matches(" |");
            Some(Code {
                name,
                meaning,
                remedy,
            })
        })
        .collect()
}

pub(crate) fn chapter(name: &str) -> Option<&'static str> {
    CHAPTERS
        .iter()
        .find(|(chapter, _)| *chapter == name)
        .map(|(_, text)| *text)
}

/// The whole book or its contents page.
pub(crate) fn whole(full: bool) -> &'static str {
    if full { FULL } else { INDEX }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_splits_into_sections_items_and_codes() {
        for (name, text) in CHAPTERS {
            assert!(!sections(text, 3).is_empty(), "{name}");
        }
        let items = items();
        assert!(items.len() > 500, "{}", items.len());
        let scene = items
            .iter()
            .find(|item| item.path == "thrum::Scene")
            .unwrap();
        assert_eq!(
            scene.summary(),
            "Describe a scene with its own rules and phase blocks."
        );
        assert!(!scene.text.contains("Scene::each_frame`"));
        let codes = codes();
        assert!(codes.len() > 50);
        let scene = codes.iter().find(|code| code.name == "T0305").unwrap();
        assert!(scene.meaning.contains("never registered"));
        assert_eq!(scene.remedy, "Add it with `Game::scene`.");
    }
}
