//! What a game can do with Thrum and what it cannot, answered in anybody's words.
//!
//! Two chapters hold the answers, so there is no third list to keep: `howto` says what to use for a
//! task and for a word from another engine, and `not-built` says what is not there and what there
//! is instead. The tests below hold both to the SDK's public items: a row that names something the
//! SDK lacks fails, and so does a row that calls something missing which the SDK has.

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::{
    book::{self, Row, Search},
    refusal::Refusal,
};

/// The part of `howto` that says what other engines' words are here.
const ELSEWHERE: &str = "Words from other engines";

/// Something a maker may ask for.
#[derive(Debug, Clone)]
pub(crate) struct Want {
    /// The part of its chapter it stands in.
    pub(crate) part: &'static str,
    /// A task in a sentence, or the names people have for one thing, with commas between.
    pub(crate) asked: &'static str,
    /// What to use, or for what is not built, what there is instead.
    pub(crate) told: &'static str,
    /// The section that teaches it, as `docs` opens it.
    pub(crate) read: String,
    pub(crate) kind: Kind,
    /// The names it goes by, as a question is compared with them. A task has its sentence alone.
    names: Vec<(Search, &'static str)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Built, and asked for as a task.
    Task,
    /// Built, and asked for by the name it has in another engine.
    Word,
    /// Not built.
    Missing,
}

impl Want {
    fn new(part: &'static str, cells: [&'static str; 2], read: String, kind: Kind) -> Self {
        let [asked, told] = cells;
        let commas = |character| kind != Kind::Task && character == ',';
        let names = asked.split(commas).map(str::trim);
        Self {
            part,
            asked,
            told,
            read,
            kind,
            names: names.map(|name| (Search::new(name), name)).collect(),
        }
    }

    pub(crate) fn built(&self) -> bool {
        self.kind != Kind::Missing
    }

    /// What it is called in a list.
    pub(crate) fn title(&self) -> &'static str {
        self.names.first().map_or(self.asked, |(_, name)| name)
    }

    fn row(&self) -> Value {
        if self.built() {
            json!({"task": self.asked, "use": self.told, "read": self.read})
        } else {
            json!({"not_built": self.title(), "instead": self.told, "read": self.read})
        }
    }

    fn answer(&self) -> Value {
        let mut row = self.row();
        row["answer"] = if self.built() { "yes" } else { "no" }.into();
        if self.built()
            && let Some(lines) = self.example()
        {
            row["example"] = lines.into();
        }
        row
    }

    /// The lines that show it, from the documentation of the first item it names. The SDK's tests
    /// compile them.
    fn example(&self) -> Option<String> {
        let items = book::items();
        spans(self.told).find_map(|span| {
            let path = item(items, span)?;
            // A trait and its derive share a path, and either may have the example.
            let own = items.iter().filter(|item| item.path == path);
            own.into_iter().find_map(|item| shown(item.text))
        })
    }

    /// The answer for a person.
    fn text(&self) -> String {
        if !self.built() {
            return format!(
                "No. Not built: {}.\nInstead: {}\nRead: thrum docs {}",
                self.asked, self.told, self.read
            );
        }
        let example = self.example().map_or_else(String::new, |lines| {
            format!("\n    {}", lines.replace('\n', "\n    "))
        });
        format!(
            "Yes. {}\nUse: {}{example}\nRead: thrum docs {}",
            self.asked, self.told, self.read
        )
    }
}

/// Everything the two chapters answer, in their order.
pub(crate) fn wants() -> &'static [Want] {
    static WANTS: LazyLock<Vec<Want>> = LazyLock::new(read_wants);
    &WANTS
}

fn read_wants() -> Vec<Want> {
    let of = |chapter: &'static str, kind: fn(&str) -> Kind| {
        book::rows(chapter).into_iter().filter_map(move |row| {
            let Row {
                part,
                cells: [asked, told, link],
            } = row;
            Some(Want::new(part, [asked, told], target(link)?, kind(part)))
        })
    };
    let built = of("howto", |part| {
        if part == ELSEWHERE {
            Kind::Word
        } else {
            Kind::Task
        }
    });
    built.chain(of("not-built", |_| Kind::Missing)).collect()
}

/// What `docs` opens for the first link in a table's cell.
fn target(link: &str) -> Option<String> {
    let (_, target) = link.split_once("](")?;
    let (target, _) = target.split_once(')')?;
    Some(target.replace(".md", ""))
}

/// A row, and the name of its own by which it was asked for.
#[derive(Clone, Copy)]
pub(crate) struct Named {
    pub(crate) want: &'static Want,
    name: &'static Search,
    pub(crate) said: &'static str,
}

impl Named {
    /// How many words the name has.
    pub(crate) fn len(&self) -> usize {
        self.name.len()
    }
}

/// The rows asked for by a name. The longest name comes first: a collision event is more than a
/// collision. Of names as long, what is not built comes first, since a wrong yes costs more than a
/// wrong no.
pub(crate) fn named(asked: &Search) -> Vec<Named> {
    let mut found: Vec<_> = wants()
        .iter()
        .filter_map(|want| {
            let task = want.kind == Kind::Task;
            let said = want.names.iter().filter(|(name, _)| {
                if task {
                    asked == name
                } else {
                    asked.holds(name)
                }
            });
            let (name, said) = said.max_by_key(|(name, _)| name.len())?;
            Some(Named { want, name, said })
        })
        .collect();
    found.sort_by_key(|named| (std::cmp::Reverse(named.len()), named.want.built()));
    found
}

/// Words that a question may have without asking for more.
const EMPTY: &[&str] = &[
    "any", "between", "file", "files", "game", "games", "get", "have", "has", "like", "made",
    "make", "making", "need", "one", "own", "player", "players", "some", "support", "system",
    "there", "two", "use", "using", "want",
];

/// What answers a question, best first.
struct Answers {
    rows: Vec<&'static Want>,
    /// Whether they were asked for by a name. If not, they are only the nearest.
    exact: bool,
    /// The words of the question that none of those names has.
    left: Vec<String>,
}

/// The rows that answer a question: those asked for by the longest name, and whatever else the
/// question names that is not built. A yes must not hide a no: a Tiled tile map is both.
fn answers(words: &str) -> Answers {
    let asked = Search::new(words);
    let mut rows: Vec<Named> = Vec::new();
    for named in named(&asked) {
        let names: Vec<_> = rows.iter().map(|row| row.name).collect();
        let first = rows.first().is_none_or(|first| first.len() == named.len());
        let more = !named.want.built() && named.name.adds_to(&names);
        let twice =
            |row: &Named| (&row.want.read, row.want.told) == (&named.want.read, named.want.told);
        if rows.len() < 4 && (first || more) && !rows.iter().any(twice) {
            rows.push(named);
        }
    }
    if !rows.is_empty() {
        // A row speaks for all its names, and for what its answer says.
        let told: Vec<_> = rows.iter().map(|row| Search::new(row.want.told)).collect();
        let names = rows
            .iter()
            .flat_map(|row| row.want.names.iter().map(|(name, _)| name));
        let known: Vec<_> = names.chain(&told).collect();
        let words = words.split(|character: char| !character.is_alphanumeric() && character != '_');
        let left = words.filter(|word| {
            !EMPTY.contains(&word.to_lowercase().as_str()) && Search::new(word).adds_to(&known)
        });
        return Answers {
            rows: rows.iter().map(|row| row.want).collect(),
            exact: true,
            left: left.map(str::to_owned).collect(),
        };
    }
    let mut near: Vec<_> = wants()
        .iter()
        .map(|want| (asked.rank(want.asked, want.told), want))
        .filter(|((matched, _), _)| *matched > 0)
        .collect();
    near.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
    // Rows that share fewer of the words than the best say nothing beside it.
    let most = near.first().map_or(0, |((matched, _), _)| *matched);
    let near = near
        .into_iter()
        .filter(|((matched, _), _)| *matched == most);
    Answers {
        rows: near.map(|(_, want)| want).take(4).collect(),
        exact: false,
        left: Vec::new(),
    }
}

fn unknown(words: &str) -> Refusal {
    Refusal::new(
        "unknown-name",
        format!(
            "neither what a game can do nor what is not built speaks of `{words}`. Try another word for it, or search the whole book with `thrum docs --search {words}`"
        ),
    )
    .with("nearest", Vec::<String>::new())
}

/// Whether a game can do what these words say, in the document that an agent reads.
pub(crate) fn asked(words: &str, document: &mut Value) -> Result<(), Refusal> {
    let Answers { rows, exact, left } = answers(words);
    if rows.is_empty() {
        return Err(unknown(words));
    }
    let rows = rows.iter().map(|want| {
        let mut row = want.answer();
        if !exact {
            // A row that only shares words with the question may be about something else.
            row["answer"] = "nearest".into();
            row["built"] = want.built().into();
        }
        row
    });
    document["capabilities"] = rows.collect();
    if !left.is_empty() {
        document["not_answered"] = left.into();
    }
    Ok(())
}

/// The same for a person.
pub(crate) fn asked_text(words: &str) -> String {
    let Answers { rows, exact, left } = answers(words);
    let rows: Vec<_> = rows.iter().map(|want| want.text()).collect();
    let rows = rows.join("\n\n");
    if !exact {
        return format!("Nothing goes by exactly those words. The nearest:\n\n{rows}");
    }
    if left.is_empty() {
        return rows;
    }
    format!(
        "{rows}\n\nThis does not answer: {}. Ask for that in another word.",
        left.join(", ")
    )
}

/// Every task a game can do and everything that is not built. Other engines' words for the same
/// tasks are left out, for a question finds them.
pub(crate) fn rows() -> Value {
    let wants = wants();
    let listed = wants.iter().filter(|want| want.kind != Kind::Word);
    listed.map(Want::row).collect()
}

/// The list for a person.
pub(crate) fn text() -> String {
    let mut text =
        "Ask about anything, in your own words: `thrum describe capabilities split screen`.\n"
            .to_owned();
    let mut part = "";
    for want in wants().iter().filter(|want| want.kind != Kind::Word) {
        if want.part != part {
            part = want.part;
            let not = if want.built() { "" } else { "Not built: " };
            text = format!("{text}\n{not}{part}\n");
        }
        text = format!("{text}  {}: {}\n", want.title(), want.told);
    }
    text
}

/// How many tasks each part has, and the name of everything that is not built.
pub(crate) fn index() -> Value {
    let wants = wants();
    let mut tasks = serde_json::Map::new();
    for want in wants.iter().filter(|want| want.kind == Kind::Task) {
        let count = tasks.entry(want.part).or_insert_with(|| 0.into());
        *count = (count.as_u64().unwrap_or(0) + 1).into();
    }
    let missing = wants.iter().filter(|want| !want.built());
    json!({
        "ask": "Give any words as `name`, such as split screen, for yes with what to use, or no with what there is instead.",
        "tasks": tasks,
        "not_built": missing.map(Want::title).collect::<Vec<_>>(),
    })
}

/// The code in a cell.
fn spans(cell: &'static str) -> impl Iterator<Item = &'static str> {
    cell.split('`').skip(1).step_by(2)
}

/// The public item that a piece of code is about: `Light3d`, `Water::lake((0, 60))`, `space.ray`
/// or `.sensor()`.
fn item(items: &[book::Item], code: &str) -> Option<&'static str> {
    if code.starts_with("thrum ") || code.starts_with('-') {
        return None;
    }
    let of = |wanted: &str| {
        let own = |path: &'static str| path.strip_prefix("thrum::").unwrap_or(path);
        items
            .iter()
            .map(|item| item.path)
            .find(|path| own(path).trim_end_matches('!') == wanted)
    };
    // The whole path that opens the code, or the last word that names an item.
    let word = |character: char| character.is_alphanumeric() || character == '_';
    let path = |code: &str| {
        let end = code
            .find(|character: char| !word(character) && character != ':')
            .unwrap_or(code.len());
        code[..end].trim_end_matches(':').to_owned()
    };
    of(&path(code)).or_else(|| {
        let mut words = code.split(|character: char| !word(character) && character != ':');
        words
            .clone()
            .find_map(|name| of(name.trim_matches(':')))
            .or_else(|| {
                // `space.ray` is a member of the type its variable is named after.
                let receiver = words.next()?;
                let member = format!("::{}", words.find(|name| !name.is_empty())?);
                let paths = items.iter().map(|item| item.path);
                let mut fits = paths.filter(|path| {
                    path.ends_with(&member) && path.to_lowercase().starts_with(receiver)
                });
                fits.next()
            })
    })
}

/// The example under an item's signature, without the lines that only bring names in, if it is
/// short enough to read in an answer.
fn shown(text: &str) -> Option<String> {
    let example = text.split("```rust").nth(2)?;
    let (_, example) = example.split_once('\n')?;
    let (example, _) = example.split_once("```")?;
    let lines: Vec<_> = example
        .lines()
        .filter(|line| !line.starts_with("use ") && !line.trim().is_empty())
        .collect();
    (!lines.is_empty() && lines.len() <= 12).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests;
