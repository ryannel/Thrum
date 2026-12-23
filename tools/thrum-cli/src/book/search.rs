//! Rank everything the book names against a few words.

use super::{chapter, chapters, codes, items, sections};
use crate::{command_table::CommandTable, describe, refusal::CODES};

/// The most results a search returns.
const MOST: usize = 10;

/// One result: the name that `docs` opens and what is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) name: String,
    pub(crate) about: String,
}

/// The closest headings, items, codes, commands, tools and capabilities, best first.
pub(crate) fn search(table: &CommandTable, words: &str) -> Vec<Hit> {
    let words: Vec<String> = words
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|word| word.len() > 1 && !COMMON.contains(&word.to_lowercase().as_str()))
        .map(|word| {
            let word = word.to_lowercase();
            // One spelling for a noun and its plural.
            word.strip_suffix('s')
                .filter(|stem| stem.len() > 2 && !stem.ends_with('s'))
                .map_or(word.clone(), str::to_owned)
        })
        .collect();
    let mut hits = Vec::new();
    let mut add = |name: String, about: &str, title: &str, body: &str| {
        let (matched, score) = rank(&words, title, body);
        if matched > 0 {
            hits.push((matched, score, name, about.to_owned()));
        }
    };
    for name in chapters() {
        for (index, part) in sections(chapter(name).unwrap_or_default(), 3)
            .iter()
            .enumerate()
        {
            let key = if index == 0 {
                name.to_owned()
            } else {
                format!("{name}#{}", part.slug())
            };
            // A chapter's own row stands for its title, not for every section under it.
            if index == 0 {
                add(key, part.title, &format!("{name} {}", part.title), "");
            } else {
                add(key, part.title, part.title, part.text);
            }
        }
    }
    for item in items() {
        let path = item.path.strip_prefix("thrum::").unwrap_or(item.path);
        let about = item.summary();
        add(path.to_owned(), &about, path, &about);
    }
    for code in codes() {
        add(code.name.to_owned(), code.meaning, code.name, code.meaning);
    }
    for (code, meaning) in CODES {
        add(code.to_owned(), meaning, code, meaning);
    }
    for entry in table.entries() {
        if let Some(cli) = &entry.cli {
            let name = format!("command:{}", entry.name);
            add(name, cli.summary, entry.name, cli.summary);
        }
        if let Some(mcp) = &entry.mcp {
            let name = format!("tool:{}", entry.name);
            add(name, mcp.description, entry.name, mcp.description);
        }
    }
    for row in describe::CAPABILITIES {
        let about = format!("{} ({})", row.name, row.reach());
        add(format!("capability:{}", row.id), &about, row.name, row.note);
    }
    hits.sort_by(|left, right| (right.0, right.1, &left.2).cmp(&(left.0, left.1, &right.2)));
    hits.dedup_by(|next, kept| next.2 == kept.2);
    hits.into_iter()
        .take(MOST)
        .map(|(_, _, name, about)| Hit { name, about })
        .collect()
}

const COMMON: &[&str] = &[
    "a", "an", "and", "are", "be", "can", "did", "do", "does", "for", "from", "how", "i", "in",
    "is", "it", "my", "not", "of", "on", "or", "so", "that", "the", "this", "to", "what", "when",
    "where", "which", "why", "with",
];

/// How many of the words a text has, and how well: a title counts for more than a body.
fn rank(words: &[String], title: &str, body: &str) -> (usize, usize) {
    let (title, body) = (title.to_lowercase(), body.to_lowercase());
    let (mut matched, mut score) = (0, 0);
    for word in words {
        let whole = title
            .split(|character: char| !character.is_alphanumeric())
            .any(|part| part == word || part.strip_suffix('s') == Some(word));
        let points = if whole {
            40
        } else if title.contains(word.as_str()) {
            15
        } else {
            body.matches(word.as_str()).count().min(6)
        };
        matched += usize::from(points > 0);
        score += points;
    }
    // Among equal matches, the shorter title is the closer one.
    (matched, score * 100 / (100 + title.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_find_the_chapter_item_and_command_that_teach_them() {
        let table = CommandTable::default_table().unwrap();
        for (words, name) in [
            ("save slots", "saves"),
            ("tile levels", "levels"),
            ("play a sound", "sound"),
            ("why did my rule not run", "rules"),
            ("export for the web", "ship"),
            ("scene never registered", "T0305"),
            ("water", "water"),
        ] {
            let hits = search(&table, words);
            assert!(hits.len() <= MOST);
            assert!(
                hits.iter().any(|hit| hit.name.contains(name)),
                "{words}: {hits:#?}"
            );
        }
        assert_eq!(search(&table, "zzqqxx").len(), 0);
    }
}
