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
    let (said, apart) = (spelled(words), spelled(&parted(words)));
    let mut hits = elsewhere(&[said.as_slice(), &apart].concat());
    named(table, &said, &mut hits);
    if hits.is_empty() {
        named(table, &apart, &mut hits);
    }
    hits.sort_by(|left, right| (right.0, right.1, &left.2).cmp(&(left.0, left.1, &right.2)));
    let mut seen = std::collections::HashSet::new();
    hits.retain(|hit| seen.insert(hit.2.clone()));
    hits.into_iter()
        .take(MOST)
        .map(|(_, _, name, about)| Hit { name, about })
        .collect()
}

/// Everything in the book that has any of these words.
fn named(table: &CommandTable, words: &[String], hits: &mut Vec<Ranked>) {
    let mut add = |name: String, about: &str, title: &str, body: &str| {
        let (matched, score) = rank(words, title, body);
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
    // Each task that `howto` answers is a result of its own, at the section that teaches it.
    for (task, answer, link) in table_rows(|title| title != ELSEWHERE) {
        if let Some(target) = target(link) {
            add(target, &format!("{task}: {answer}"), task, answer);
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
}

/// The parts of names written as other engines write them: `RigidBody3D` is a rigid body.
fn parted(words: &str) -> String {
    let mut apart = String::new();
    for word in words.split_whitespace() {
        let flat = ["2D", "3D", "2d", "3d"]
            .iter()
            .find_map(|size| word.strip_suffix(size))
            .unwrap_or(word);
        let mut before = ' ';
        for character in flat.chars() {
            if character.is_uppercase() && before.is_lowercase() {
                apart.push(' ');
            }
            apart.push(character);
            before = character;
        }
        apart.push(' ');
    }
    apart
}

/// The words that say something, each in one spelling for a noun and its plural.
fn spelled(words: &str) -> Vec<String> {
    words
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|word| word.len() > 1 && !COMMON.contains(&word.to_lowercase().as_str()))
        .map(|word| {
            let word = word.to_lowercase();
            word.strip_suffix('s')
                .filter(|stem| stem.len() > 2 && !stem.ends_with('s'))
                .map_or(word.clone(), str::to_owned)
        })
        .collect()
}

/// A result with the words it matched and its score.
type Ranked = (usize, usize, String, String);

/// The part of `howto` that says what other engines' words are here.
const ELSEWHERE: &str = "Words from other engines";

/// The three cells of each row in the tables of `howto`, in the parts whose title is `wanted`.
fn table_rows(
    wanted: impl Fn(&str) -> bool,
) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    let parts = sections(chapter("howto").unwrap_or_default(), 2);
    let parts = parts
        .into_iter()
        .skip(1)
        .filter(move |part| wanted(part.title));
    parts.flat_map(|part| part.text.lines()).filter_map(|row| {
        let mut cells = row.trim_matches('|').split('|').map(str::trim);
        Some((cells.next()?, cells.next()?, cells.next()?))
    })
}

/// What `docs` opens for the first link in a table's cell.
fn target(link: &str) -> Option<String> {
    let (_, target) = link.split_once("](")?;
    let (target, _) = target.split_once(')')?;
    Some(target.replace(".md", ""))
}

/// The sections that the book gives for the words other engines use.
fn elsewhere(words: &[String]) -> Vec<Ranked> {
    table_rows(|title| title == ELSEWHERE)
        .filter_map(|(theirs, ours, link)| {
            // The longest of the names said: a collision event is more than a collision.
            let (length, said) = theirs
                .split(',')
                .map(|name| (spelled(name), name.trim()))
                .filter(|(name, _)| name.iter().all(|word| words.contains(word)))
                .map(|(name, said)| (name.len(), said))
                .max_by_key(|(length, _)| *length)
                .filter(|(length, _)| *length > 0)?;
            Some((length, 1000, target(link)?, format!("{said} is {ours}")))
        })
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

    #[test]
    fn a_word_from_another_engine_finds_its_section_first() {
        let table = CommandTable::default_table().unwrap();
        for (words, section) in [
            ("restitution", "bodies#ice-rubber-and-a-moving-deck"),
            ("torque", "bodies#move-a-body-from-a-rule"),
            ("rigidbody", "bodies#give-a-prefab-a-body"),
            ("trigger", "bodies#bodies-in-3d"),
            ("collision", "bodies#read-a-contact"),
            ("collisions", "bodies#read-a-contact"),
            ("collision event", "bodies#read-a-contact"),
            ("RigidBody3D", "bodies#give-a-prefab-a-body"),
            ("CharacterBody3D", "levels3d#move-a-character"),
            ("OnTriggerEnter", "bodies#bodies-in-3d"),
            ("joint", "joints"),
            ("ragdoll", "acting#fall-and-get-up-again"),
            ("animation layer", "acting#wave-crouch-and-roll"),
            (
                "raycast",
                "levels3d#ask-what-is-near-in-sight-and-underfoot",
            ),
        ] {
            let hits = search(&table, words);
            assert_eq!(hits[0].name, section, "{words}: {hits:#?}");
        }
        for (words, section) in [
            ("how do I move a platform", "bodies#move-a-body-from-a-rule"),
            ("know what hit what", "bodies#read-a-contact"),
            ("make things fall", "bodies#give-a-prefab-a-body"),
        ] {
            let hits = search(&table, words);
            let first: Vec<_> = hits.iter().take(3).map(|hit| hit.name.as_str()).collect();
            assert!(first.contains(&section), "{words}: {hits:#?}");
        }
        // Every row leads to a section that is there.
        let mut rows = 0;
        for (task, _, link) in table_rows(|_| true).filter(|row| row.2.contains(".md")) {
            let target = target(link).expect(task);
            let (name, slug) = target.split_once('#').unwrap_or((&target, ""));
            let parts = sections(chapter(name).expect(name), 3);
            let is_there = slug.is_empty() || parts.iter().any(|part| part.slug() == slug);
            assert!(is_there, "{target}");
            rows += 1;
        }
        assert!(rows > 80, "{rows}");
    }
}
