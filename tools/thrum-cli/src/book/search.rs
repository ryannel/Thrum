//! Rank everything the book names against a few words.

use super::{chapter, chapters, codes, items, sections};
use crate::{
    command_table::CommandTable,
    reach::{self, Kind},
    refusal::CODES,
};

/// The most results a search returns.
const MOST: usize = 10;

/// One result: the name that `docs` opens and what is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) name: String,
    pub(crate) about: String,
}

/// Somebody's words, as they are compared: each in one spelling, without the common ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Search {
    said: Vec<String>,
    /// The parts of names written as other engines write them.
    apart: Vec<String>,
}

impl Search {
    pub(crate) fn new(words: &str) -> Self {
        Self {
            said: spelled(words),
            apart: spelled(&parted(words)),
        }
    }

    /// How many words it is, with `HingeJoint2D` as three.
    pub(crate) fn len(&self) -> usize {
        self.said.len().max(self.apart.len())
    }

    /// Whether every word of a name was said.
    pub(crate) fn holds(&self, name: &Self) -> bool {
        let all = |words: &[String]| {
            let said = |word| self.said.contains(word) || self.apart.contains(word);
            !words.is_empty() && words.iter().all(said)
        };
        all(&name.said) || all(&name.apart)
    }

    /// Whether it has a word that none of these have.
    pub(crate) fn adds_to(&self, others: &[&Self]) -> bool {
        let known = |word| {
            others
                .iter()
                .any(|other| other.said.contains(word) || other.apart.contains(word))
        };
        !self.said.iter().all(known) && !self.apart.iter().all(known)
    }

    /// How many of the words a text has, and how well: a title counts for more than a body.
    pub(crate) fn rank(&self, title: &str, body: &str) -> (usize, usize) {
        rank(&self.said, title, body)
    }
}

/// The closest headings, items, codes, commands, tools, tasks and things that are not built, best
/// first.
pub(crate) fn search(table: &CommandTable, words: &str) -> Vec<Hit> {
    let words = Search::new(words);
    let mut hits = asked_by_name(&words);
    named(table, &words.said, &mut hits);
    if hits.is_empty() {
        named(table, &words.apart, &mut hits);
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
    // Each task that `howto` answers is a result of its own, at the section that teaches it, and
    // so is each thing that is not built.
    for want in reach::wants() {
        if want.kind == Kind::Task {
            let about = format!("{}: {}", want.asked, want.told);
            add(want.read.clone(), &about, want.asked, want.told);
        } else if want.kind == Kind::Missing {
            let about = format!("Not built: {}. Instead: {}", want.asked, want.told);
            add("not-built".to_owned(), &about, want.asked, "");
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
}

/// The parts of names written as other engines write them: `RigidBody3D` is a rigid body in 3D.
fn parted(words: &str) -> String {
    let mut apart = String::new();
    for word in words.split(|character: char| !character.is_alphanumeric()) {
        let (flat, size) = ["2D", "3D", "2d", "3d"]
            .iter()
            .find_map(|size| Some((word.strip_suffix(size)?, *size)))
            .unwrap_or((word, ""));
        let mut before = ' ';
        for character in flat.chars() {
            if character.is_uppercase() && before.is_lowercase() {
                apart.push(' ');
            }
            apart.push(character);
            before = character;
        }
        apart.push(' ');
        apart.push_str(size);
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
            if let Some(stem) = word.strip_suffix("ies").filter(|stem| stem.len() > 2) {
                return format!("{stem}y");
            }
            word.strip_suffix("es")
                .filter(|stem| stem.ends_with("sh") || stem.ends_with("ch") || stem.ends_with('x'))
                .or_else(|| word.strip_suffix('s'))
                .filter(|stem| stem.len() > 2 && !stem.ends_with('s'))
                .map_or(word.clone(), str::to_owned)
        })
        .collect()
}

/// A result with the words it matched and its score.
type Ranked = (usize, usize, String, String);

/// The rows asked for by a name of theirs. What is not built comes before all else, and so does a
/// name of several words: any text can share one word with the question.
fn asked_by_name(words: &Search) -> Vec<Ranked> {
    let rows = reach::named(words).into_iter();
    rows.filter(|row| row.want.kind != Kind::Task)
        .map(|row| {
            let (said, want) = (row.said, row.want);
            let first = if want.built() && row.len() < 2 {
                0
            } else {
                100
            };
            let about = if want.built() {
                format!("{said} is {}", want.told)
            } else {
                format!("Not built: {said}. Instead: {}", want.told)
            };
            (first + row.len(), 1000, want.read.clone(), about)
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
    }
}
