//! Answer one name, whatever kind of thing it is, in a few hundred words.

use std::fmt::Write as _;

use super::{Section, chapter, chapters, codes, items, sections, whole};
use crate::{
    command_table::CommandTable,
    describe, reach,
    refusal::{CODES, Refusal, nearest},
    template,
};

/// The most bytes an answer holds unless the whole text was asked for.
pub(crate) const SHORT: usize = 4000;

/// What a name opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) kind: &'static str,
    pub(crate) name: String,
    pub(crate) text: String,
    /// Other things of that name, each written as the name that opens it.
    pub(crate) also: Vec<String>,
}

/// Look `name` up among the chapters, SDK items, error codes, commands, tools and templates.
/// Without a name, the book's contents page or with `full` all of it.
pub(crate) fn find(
    table: &CommandTable,
    name: Option<&str>,
    full: bool,
) -> Result<Answer, Refusal> {
    let Some(name) = name else {
        return Ok(Answer {
            kind: "contents",
            name: "book".to_owned(),
            text: whole(full).to_owned(),
            also: Vec::new(),
        });
    };
    let asked = name.trim().trim_end_matches("()");
    let (kind, asked) = match asked.split_once(':') {
        Some((kind, rest)) if !rest.starts_with(':') => (Some(kind), rest),
        _ => (None, asked),
    };
    let mut found: Vec<Answer> = Vec::new();
    for (named, open) in KINDS {
        if kind.is_none_or(|kind| kind == *named) {
            found.extend(open(table, asked, full)?);
        }
    }
    if found.is_empty() && kind.is_none_or(|kind| kind == "item") {
        found.extend(open_member(asked));
    }
    if found.is_empty() {
        return Err(unknown(table, name));
    }
    let mut answer = found.remove(0);
    answer.also = found
        .into_iter()
        .map(|other| format!("{}:{}", other.kind, other.name))
        .collect();
    if !full {
        shorten(&mut answer.text, &answer.name);
    }
    Ok(answer)
}

type Open = fn(&CommandTable, &str, bool) -> Result<Option<Answer>, Refusal>;

/// The kinds of thing a name can open. A name that several share opens the first.
const KINDS: &[(&str, Open)] = &[
    ("code", |_, name, _| Ok(open_code(name))),
    ("chapter", |_, name, full| open_chapter(name, full)),
    ("item", |_, name, _| Ok(open_item(name))),
    ("command", |table, name, _| Ok(open_command(table, name))),
    ("tool", |table, name, _| Ok(open_tool(table, name))),
    ("template", |_, name, _| Ok(open_template(name))),
];

fn answer(kind: &'static str, name: impl Into<String>, text: impl Into<String>) -> Answer {
    Answer {
        kind,
        name: name.into(),
        text: text.into(),
        also: Vec::new(),
    }
}

fn open_code(name: &str) -> Option<Answer> {
    if let Some(code) = codes()
        .into_iter()
        .find(|code| code.name.eq_ignore_ascii_case(name))
    {
        let text = format!(
            "{}\n\nMeaning: {}\nRemedy: {}\n\nThe `errors` chapter lists every code.",
            code.name, code.meaning, code.remedy
        );
        return Some(answer("code", code.name, text));
    }
    let (code, meaning) = CODES.iter().find(|(code, _)| *code == name)?;
    let text = format!("{code}\n\nMeaning: {meaning}\n\nThe tool gives this code in `error_code`.");
    Some(answer("code", *code, text))
}

fn open_chapter(name: &str, full: bool) -> Result<Option<Answer>, Refusal> {
    let (name, wanted) = match name.split_once('#') {
        Some((name, wanted)) => (name, Some(wanted)),
        None => (name, None),
    };
    let name = name.strip_suffix(".md").unwrap_or(name);
    let Some(text) = chapter(name) else {
        return Ok(None);
    };
    let parts = sections(text, 3);
    if let Some(wanted) = wanted {
        let Some(part) = parts.iter().find(|part| part.slug() == wanted) else {
            let slugs: Vec<_> = parts.iter().skip(1).map(Section::slug).collect();
            let near = nearest(wanted, slugs.iter().map(String::as_str), 5);
            let listed = if near.is_empty() {
                slugs.join(", ")
            } else {
                near.join(", ")
            };
            return Err(Refusal::new(
                "unknown-name",
                format!("{name} has no section `{wanted}`. The nearest are {listed}"),
            )
            .with("nearest", near));
        };
        return Ok(Some(answer(
            "chapter",
            format!("{name}#{wanted}"),
            part.text,
        )));
    }
    if full || text.len() <= SHORT {
        return Ok(Some(answer("chapter", name, text)));
    }
    Ok(Some(answer("chapter", name, outline(name, text, &parts))))
}

/// A long chapter's opening and the names of its sections.
fn outline(name: &str, text: &str, parts: &[Section]) -> String {
    let opening = parts
        .iter()
        .find(|part| part.level > 1)
        .and_then(|first| text.find(first.text))
        .map_or(text, |end| text[..end].trim_end());
    let mut list = String::new();
    for part in parts.iter().filter(|part| part.level > 1) {
        let indent = if part.level > 2 { "  " } else { "" };
        let _written = write!(list, "\n{indent}- {name}#{}", part.slug());
    }
    let ending = format!(
        "\n\nSections. Open one by its name, or the whole chapter ({} KB) with --full:{list}",
        text.len().div_ceil(1024)
    );
    let mut opening = opening.to_owned();
    cut(&mut opening, SHORT.saturating_sub(ending.len()));
    opening + &ending
}

fn open_item(name: &str) -> Option<Answer> {
    let name = name.replace('.', "::");
    let all = items();
    let fits = |path: &str, wanted: &str| {
        let short = path.strip_prefix("thrum::").unwrap_or(path);
        let bare = short.trim_end_matches('!');
        let last = bare.rsplit("::").next().unwrap_or(bare);
        let wanted = wanted.strip_prefix("thrum::").unwrap_or(wanted);
        let wanted = wanted.trim_end_matches('!');
        // A whole path, or a top-level item by its last name.
        bare == wanted || path.starts_with("thrum::") && last == wanted
    };
    let mut paths: Vec<&str> = all
        .iter()
        .map(|item| item.path)
        .filter(|path| fits(path, &name))
        .collect();
    if paths.is_empty() {
        let lower = name.to_lowercase();
        paths = all
            .iter()
            .map(|item| item.path)
            .filter(|path| fits(&path.to_lowercase(), &lower))
            .collect();
    }
    let path = *paths.first()?;
    // A trait and its derive share a path, so both texts answer.
    let mut text = all
        .iter()
        .filter(|item| item.path == path)
        .map(|item| item.text)
        .collect::<Vec<_>>()
        .join("\n\n");
    let own = path.rsplit("::").next().unwrap_or(path);
    let members: Vec<_> = all
        .iter()
        .filter(|item| {
            path.starts_with("thrum::")
                && item
                    .path
                    .strip_prefix(own)
                    .is_some_and(|rest| rest.starts_with("::"))
        })
        .collect();
    if !members.is_empty() {
        text.push_str("\n\nMembers. Open one by its name:\n");
        for member in members {
            let _written = write!(text, "\n- `{}`: {}", member.path, member.summary());
        }
    }
    Some(answer("item", path, text))
}

/// A member's own name, such as `each_frame`: the one type that has it, or the list of them.
fn open_member(name: &str) -> Option<Answer> {
    let ending = format!("::{name}");
    let all = items();
    let mut paths: Vec<&str> = all
        .iter()
        .map(|item| item.path)
        .filter(|path| path.ends_with(&ending))
        .collect();
    paths.dedup();
    match paths.as_slice() {
        [] => None,
        [only] => open_item(only),
        many => {
            let text = format!(
                "Several items have a member `{name}`. Open one by its path:\n\n- {}",
                many.join("\n- ")
            );
            Some(answer("item", name, text))
        }
    }
}

fn open_command(table: &CommandTable, name: &str) -> Option<Answer> {
    let name = name.strip_prefix("thrum ").unwrap_or(name);
    table
        .command_help(name)
        .map(|text| answer("command", name, text))
}

fn open_tool(table: &CommandTable, name: &str) -> Option<Answer> {
    let tool = table.find_mcp(name)?;
    let mut text = format!("{name}, a tool of `thrum mcp`\n\n{}\n", tool.description);
    describe::arguments(&mut text, &tool.input_schema, 0);
    for need in tool.needs {
        let _written = write!(
            text,
            "\nWhen `{}` is `{}` it needs {}.",
            need.field,
            need.value,
            need.needs.join(", ")
        );
    }
    Some(answer("tool", name, text))
}

fn open_template(name: &str) -> Option<Answer> {
    let name = *template::NAMES.iter().find(|known| **known == name)?;
    let text = format!(
        "{name}, a template of `thrum new`\n\n{}\n\n```sh\nthrum new <folder> --template {name}\n```\n\nThe `new` chapter lists every template.",
        template::about(name).unwrap_or_default()
    );
    Some(answer("template", name, text))
}

fn unknown(table: &CommandTable, name: &str) -> Refusal {
    let (paths, codes) = (items(), codes());
    let (types, members): (Vec<&str>, Vec<&str>) = paths
        .iter()
        .map(|item| item.path)
        .partition(|path| path.starts_with("thrum::"));
    let known: Vec<&str> = chapters()
        .chain(types)
        .chain(codes.iter().map(|code| code.name))
        .chain(table.entries().iter().map(|entry| entry.name))
        .chain(template::NAMES)
        .chain(members)
        .collect();
    let bare = name.rsplit([':', '.']).next().unwrap_or(name);
    let near = nearest(bare, known, 5);
    // Somebody may have named what another engine has: say whether there is such a thing here.
    let known = reach::named(&super::Search::new(name));
    let hint = if let Some(row) = known.first() {
        let (said, want) = (row.said, row.want);
        let told = if want.built() {
            "In Thrum it is"
        } else {
            "Not built. Instead:"
        };
        format!(
            " {said}: {told} {} (`thrum docs {}`).",
            want.told.trim_end_matches('.'),
            want.read
        )
    } else if near.is_empty() {
        String::new()
    } else {
        format!(" The nearest are {}.", near.join(", "))
    };
    Refusal::new(
        "unknown-name",
        format!(
            "the book has nothing named `{name}`.{hint} Search it with `thrum docs --search {bare}`"
        ),
    )
    .with("nearest", near)
}

/// Keep an answer short, ending on a whole paragraph and saying how to read the rest.
fn shorten(text: &mut String, name: &str) {
    if text.len() > SHORT {
        let rest = format!("\n\n[Cut here. `thrum docs {name} --full` prints it all.]");
        cut(text, SHORT - rest.len());
        text.push_str(&rest);
    }
}

fn cut(text: &mut String, most: usize) {
    if text.len() <= most {
        return;
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let end = text[..end]
        .rfind("\n\n")
        .or_else(|| text[..end].rfind('\n'))
        .unwrap_or(end);
    text.truncate(end);
    // Close a code block that the cut opened.
    if text.lines().filter(|line| line.starts_with("```")).count() % 2 == 1 {
        text.push_str("\n```");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &str) -> Answer {
        find(&CommandTable::default_table().unwrap(), Some(name), false).unwrap()
    }

    #[test]
    fn each_kind_of_name_opens_a_short_answer() {
        for (name, kind, opened, part) in [
            ("T0305", "code", "T0305", "Game::scene"),
            ("no-running-game", "code", "no-running-game", "thrum run"),
            ("rules", "chapter", "rules", "- rules#"),
            ("Sprite", "item", "thrum::Sprite", "Sprite::named"),
            (
                "thrum::Sprite",
                "item",
                "thrum::Sprite",
                "pub struct Sprite",
            ),
            ("Sprite::named", "item", "Sprite::named", "fn named"),
            ("Sprite.named()", "item", "Sprite::named", "fn named"),
            ("check", "command", "check", "--message-format"),
            ("command:run", "command", "run", "--offscreen"),
            ("trace_input", "tool", "trace_input", "`tick`"),
            ("tool:input", "tool", "input", "`edit.kind`"),
            (
                "first-person",
                "template",
                "first-person",
                "thrum new <folder> --template first-person",
            ),
            (
                "each_frame",
                "item",
                "Scene::each_frame",
                "pub fn each_frame",
            ),
        ] {
            let found = open(name);
            assert_eq!((found.kind, found.name.as_str()), (kind, opened));
            assert!(found.text.contains(part), "{name}: {}", found.text);
        }
        assert!(open("run").also.contains(&"command:run".to_owned()));
        assert!(
            open("multiplayer")
                .also
                .contains(&"template:multiplayer".to_owned())
        );
        assert!(open("input").also.contains(&"tool:input".to_owned()));
    }

    #[test]
    fn every_name_answers_in_under_four_kilobytes() {
        let table = CommandTable::default_table().unwrap();
        let mut names: Vec<String> = chapters().map(|name| format!("chapter:{name}")).collect();
        for name in chapters() {
            let parts = sections(chapter(name).unwrap(), 3);
            names.extend(parts.iter().map(|part| format!("{name}#{}", part.slug())));
        }
        names.extend(table.entries().iter().map(|entry| entry.name.to_owned()));
        names.extend(["Game", "Scene", "Draw2d", "Ui", "Num"].map(str::to_owned));
        for name in names {
            let found = find(&table, Some(&name), false).unwrap();
            assert!(found.text.len() <= SHORT, "{name}: {}", found.text.len());
            assert!(!found.text.is_empty(), "{name}");
        }
        let whole = find(&table, Some("rules"), true).unwrap();
        assert_eq!(whole.text, chapter("rules").unwrap());
    }

    #[test]
    fn an_unknown_name_names_the_nearest() {
        let table = CommandTable::default_table().unwrap();
        let told = find(&table, Some("Sprit"), false).unwrap_err().to_string();
        assert!(told.contains("thrum::Sprite"), "{told}");
        let told = find(&table, Some("overcst"), false)
            .unwrap_err()
            .to_string();
        assert!(told.contains("Weather::overcast"), "{told}");
        for (name, answer) in [
            ("blend shape", "Not built. Instead:"),
            ("knockout", "In Thrum it is `Ragdoll::fall(velocity)`"),
            ("clouds", "In Thrum it is `Weather`"),
            ("rigidbody", "In Thrum it is `Body3d`"),
        ] {
            let told = find(&table, Some(name), false).unwrap_err().to_string();
            assert!(told.contains(answer), "{told}");
        }
        let told = find(&table, Some("combat"), false).unwrap_err().to_string();
        assert!(
            !told.contains("nearest") && told.contains("--search combat"),
            "{told}"
        );
        let told = find(&table, Some("rules#phase"), false)
            .unwrap_err()
            .to_string();
        assert!(told.contains("phases"), "{told}");
        assert!(find(&table, Some("command:sprites"), false).is_err());
    }
}
