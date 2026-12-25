//! What a game can do with Thrum and what it cannot, answered in anybody's words.
//!
//! Two chapters hold the answers, so there is no third list to keep: `howto` says what to use for a
//! task and for a word from another engine, and `not-built` says what is not there and what there
//! is instead. A question that no row speaks for is held against the SDK's public items. The tests
//! below hold both chapters to those items: a row that names something the SDK lacks fails, a
//! member of the wrong type included, and so does a row that calls something missing which the SDK
//! has.

use std::{borrow::Cow, sync::LazyLock};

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
    pub(crate) told: Cow<'static, str>,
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
    /// A public item of the SDK, for a question that no row speaks for.
    Item,
}

impl Want {
    fn new(part: &'static str, cells: [&'static str; 2], read: String, kind: Kind) -> Self {
        let [asked, told] = cells;
        let listed = matches!(kind, Kind::Word | Kind::Missing);
        let commas = |character| listed && character == ',';
        let names = asked.split(commas).map(str::trim);
        Self {
            part,
            asked,
            told: told.into(),
            read,
            kind,
            names: names.map(|name| (Search::new(name), name)).collect(),
        }
    }

    fn item(item: &'static book::Item) -> Self {
        let own = item.path.strip_prefix("thrum::").unwrap_or(item.path);
        let mut want = Self::new("", [own, ""], own.to_owned(), Kind::Item);
        want.told = format!("`{own}`: {}", item.summary()).into();
        want
    }

    pub(crate) fn built(&self) -> bool {
        self.kind != Kind::Missing
    }

    /// What it is called in a list.
    pub(crate) fn title(&self) -> &'static str {
        self.names.first().map_or(self.asked, |(_, name)| name)
    }

    /// The row under one of its names.
    fn row(&self, said: &str) -> Value {
        if self.built() {
            json!({"task": self.asked, "use": self.told, "read": self.read})
        } else {
            json!({"not_built": said, "instead": self.told, "read": self.read})
        }
    }

    /// The lines that show it, from the documentation of the first item it names. The SDK's tests
    /// compile them.
    fn example(&self) -> Option<String> {
        let items = book::items();
        spans(&self.told).find_map(|span| {
            let path = item(items, span)?;
            // A trait and its derive share a path, and either may have the example.
            let own = items.iter().filter(|item| item.path == path);
            own.into_iter().find_map(|item| shown(item.text))
        })
    }

    /// The answer for a person, under one of its names. A row that is only near says what it is
    /// about and answers nothing.
    fn text(&self, said: Said, name: &str) -> String {
        if !self.built() {
            let opening = match said {
                Said::Nearest => "Near, not built",
                _ => "No. Not built",
            };
            return format!(
                "{opening}: {name}.\nInstead: {}\nRead: thrum docs {}",
                self.told, self.read
            );
        }
        let example = self.example().map_or_else(String::new, |lines| {
            format!("\n    {}", lines.replace('\n', "\n    "))
        });
        let opening = match said {
            Said::Whole | Said::Apart => "Yes.",
            Said::Part => "In part.",
            Said::Nearest => "Near:",
        };
        format!(
            "{opening} {name}\nUse: {}{example}\nRead: thrum docs {}",
            self.told, self.read
        )
    }
}

/// Everything the two chapters answer, in their order.
pub(crate) fn wants() -> &'static [Want] {
    static WANTS: LazyLock<Vec<Want>> = LazyLock::new(read_wants);
    &WANTS
}

/// The SDK's public items as answers, without what only a test uses or a macro writes.
fn items() -> &'static [Want] {
    static ITEMS: LazyLock<Vec<Want>> = LazyLock::new(|| {
        let inner = [
            "Test",
            "Drawn",
            "Data::",
            "Actions::",
            "Game::dev",
            "SaveType::",
        ];
        let own = book::items().iter().filter(|item| {
            let path = item.path.strip_prefix("thrum::").unwrap_or(item.path);
            !inner.iter().any(|start| path.starts_with(start))
        });
        own.map(Want::item).collect()
    });
    &ITEMS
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
    /// How many words of the question the name is.
    pub(crate) words: usize,
}

/// The rows asked for by a name. The longest name comes first: a collision event is more than a
/// collision. Of names as long, what is not built comes first, since a wrong yes costs more than a
/// wrong no.
pub(crate) fn named(asked: &Search) -> Vec<Named> {
    let mut found: Vec<_> = wants()
        .iter()
        .filter_map(|want| {
            // A task goes by its whole sentence.
            let task = want.kind == Kind::Task;
            let held = want.names.iter().filter_map(|(name, said)| {
                if task && asked != name {
                    return None;
                }
                let words = asked.holds(name)?;
                Some(Named {
                    want,
                    name,
                    said,
                    words,
                })
            });
            held.max_by_key(|named| named.words)
        })
        .collect();
    found.sort_by_key(|named| (std::cmp::Reverse(named.words), named.want.built()));
    found
}

/// How much of a question its rows speak for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Whole,
    /// All of it, each row for a part. That there are textures and that there is animation is no
    /// yes to animated textures.
    Apart,
    /// Some words of it are left. That there is input is no yes to gyroscope input.
    Part,
    /// None of it: the rows only share words with it.
    Nearest,
}

/// What answers a question, best first.
struct Answers {
    /// Each with the name of its own that was asked for.
    rows: Vec<(&'static Want, &'static str)>,
    said: Said,
    /// The words of the question that they do not speak for.
    left: Vec<String>,
}

/// The rows that answer a question: those asked for by the longest name, and each that speaks for
/// a word that they leave. A yes must not hide a no: a Tiled tile map is both.
fn answers(words: &str) -> Answers {
    let asked = Search::new(words);
    let mut rows: Vec<Named> = Vec::new();
    for named in named(&asked) {
        let first = rows.first().is_none_or(|first| first.words == named.words);
        let more = !named.name.left_by(&names(&rows)).is_empty();
        if rows.len() < 4 && (first || more) && !told_twice(&rows, &named) {
            rows.push(named);
        }
    }
    let speaks = |row: &Named| {
        let names: Vec<_> = row.want.names.iter().map(|(name, _)| name).collect();
        asked.left_by(&names).is_empty()
    };
    let answered = |rows: &[Named]| rows.iter().any(|row| speaks(row) || !row.want.built());
    if !answered(&rows) {
        let left = match asked.left_by(&names(&rows)) {
            left if left.is_empty() => asked.left_by(&[]),
            left => left,
        };
        // What is nearly named and not built comes first where it speaks for more of the question.
        let missing = nearly_missing(&asked, &left);
        let whole = whole(&asked);
        if !whole.is_empty() {
            rows = whole;
        }
        if let Some(missing) = missing {
            let best = rows.iter().map(|row| row.words).max().unwrap_or(0);
            rows.insert(if missing.words > best { 0 } else { rows.len() }, missing);
        }
    }
    if rows.is_empty() {
        return Answers {
            rows: nearest(&asked),
            said: Said::Nearest,
            left: Vec::new(),
        };
    }
    // A row speaks for all its names, and for the code in its answer.
    let code: Vec<_> = rows
        .iter()
        .flat_map(|row| spans(&row.want.told).map(Search::new))
        .collect();
    let own = rows.iter().flat_map(|row| &row.want.names);
    let known: Vec<_> = own.map(|(name, _)| name).chain(&code).collect();
    let left = asked.left_by(&known).into_iter().map(str::to_owned);
    let left: Vec<_> = left.collect();
    Answers {
        said: if !left.is_empty() {
            Said::Part
        } else if rows.len() > 1 && !answered(&rows) {
            Said::Apart
        } else {
            Said::Whole
        },
        left,
        rows: rows.iter().map(|row| (row.want, row.said)).collect(),
    }
}

fn names(rows: &[Named]) -> Vec<&'static Search> {
    rows.iter().map(|row| row.name).collect()
}

fn told_twice(rows: &[Named], named: &Named) -> bool {
    let told = |row: &Named| (&row.want.read, &row.want.told);
    rows.iter().any(|row| told(row) == told(named))
}

/// What is not built and has most of its name in the question, one of the words that no row speaks
/// for among them.
fn nearly_missing(asked: &Search, left: &[&str]) -> Option<Named> {
    let left: Vec<_> = left.iter().map(|word| Search::new(word)).collect();
    let missing = wants().iter().filter(|want| !want.built());
    let names = missing.flat_map(|want| {
        want.names.iter().map(move |(name, said)| Named {
            want,
            name,
            said,
            words: asked.shared(name),
        })
    });
    let near = names.filter(|named| {
        let most = named.words > 1 && named.words * 3 >= named.name.len() * 2;
        most && left.iter().any(|word| word.shared(named.name) > 0)
    });
    near.max_by_key(|named| (named.words, std::cmp::Reverse(named.name.len())))
}

/// The tasks, or else the public items, that have every word of a question.
fn whole(asked: &Search) -> Vec<Named> {
    let telling = asked.telling();
    let having = |wants: &'static [Want], kind: Kind| {
        let of = wants.iter().filter(move |want| want.kind == kind);
        let named = of.map(|want| {
            let (name, said) = &want.names[0];
            Named {
                want,
                name,
                said,
                words: telling,
            }
        });
        let mut rows: Vec<_> = named
            .filter(|row| {
                let alone = telling == 1 && kind == Kind::Item && row.name.is(asked);
                (telling > 1 || alone) && asked.left_by(&[row.name]).is_empty()
            })
            .collect();
        let least = rows.iter().map(|row| row.name.len()).min();
        rows.retain(|row| Some(row.name.len()) == least);
        rows.truncate(2);
        rows
    };
    let tasks = having(wants(), Kind::Task);
    if tasks.is_empty() {
        having(items(), Kind::Item)
    } else {
        tasks
    }
}

/// The rows that share the most words with a question.
fn nearest(asked: &Search) -> Vec<(&'static Want, &'static str)> {
    let mut near: Vec<_> = wants()
        .iter()
        .map(|want| (asked.rank(want.asked, &want.told), want))
        .filter(|((matched, _), _)| *matched > 0)
        .collect();
    near.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
    // Rows that share fewer of the words than the best say nothing beside it.
    let most = near.first().map_or(0, |((matched, _), _)| *matched);
    let near = near
        .into_iter()
        .filter(|((matched, _), _)| *matched == most);
    near.map(|(_, want)| (want, want.title())).take(4).collect()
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
    let Answers { rows, said, left } = answers(words);
    if rows.is_empty() {
        return Err(unknown(words));
    }
    let rows = rows.iter().map(|(want, name)| {
        let mut row = want.row(name);
        if want.built()
            && let Some(lines) = want.example()
        {
            row["example"] = lines.into();
        }
        let answer = match said {
            // A row that only shares words with the question may be about something else.
            Said::Nearest => "nearest",
            _ if !want.built() => "no",
            Said::Whole | Said::Apart => "yes",
            Said::Part => "partly",
        };
        row["answer"] = answer.into();
        if said == Said::Nearest {
            row["built"] = want.built().into();
        }
        row
    });
    document["capabilities"] = rows.collect();
    if !left.is_empty() {
        document["not_answered"] = left.into();
    }
    if said == Said::Apart {
        document["note"] = APART.into();
    }
    Ok(())
}

const APART: &str =
    "Each row answers a part of the question. No row says that the parts go together.";

/// The same for a person.
pub(crate) fn asked_text(words: &str) -> String {
    let Answers { rows, said, left } = answers(words);
    let rows: Vec<_> = rows
        .iter()
        .map(|(want, name)| want.text(said, name))
        .collect();
    let rows = rows.join("\n\n");
    if said == Said::Nearest {
        return format!(
            "Neither yes nor no: nothing goes by exactly those words. The nearest:\n\n{rows}"
        );
    }
    if said == Said::Apart {
        return format!("{rows}\n\n{APART}");
    }
    if left.is_empty() {
        return rows;
    }
    format!(
        "{rows}\n\nThis does not answer: {}. Ask for that in another word.",
        left.join(", ")
    )
}

/// The tasks a game can do, by their part of the chapter, and the name of everything that is not
/// built, for a reader to ask about one of them. The whole rows cost six times as much.
pub(crate) fn brief() -> Value {
    let mut tasks = serde_json::Map::new();
    for want in wants().iter().filter(|want| want.kind == Kind::Task) {
        let part = tasks.entry(want.part).or_insert_with(|| json!([]));
        if let Some(part) = part.as_array_mut() {
            part.push(want.asked.into());
        }
    }
    json!({"ask": ASK, "tasks": tasks, "not_built": missing()})
}

/// How a list of what is there is read.
const ASK: &str = "Give any words as `name`, such as split screen, for yes with what to use, or no with what there is instead.";

fn missing() -> Vec<&'static str> {
    let missing = wants().iter().filter(|want| !want.built());
    missing.map(Want::title).collect()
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
    json!({"ask": ASK, "tasks": tasks, "not_built": missing()})
}

/// The code in a cell.
fn spans(cell: &str) -> impl Iterator<Item = &str> {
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
