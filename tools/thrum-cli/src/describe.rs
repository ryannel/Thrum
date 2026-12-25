//! What this Thrum offers, as one versioned document that is generated from the tool itself: the
//! command table, the MCP tools' schemas, and the book's tasks, missing things and error codes.
//! Nothing here is written twice, so it cannot say what the tool does not do.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::{
    book,
    command_table::{CliEntry, CommandTable, Flag},
    reach,
    refusal::{CODES, Ending, Refusal, nearest},
    source,
};

/// The document's shape. Raise it when a field changes its meaning or goes away.
const SCHEMA_VERSION: u32 = 2;

pub(crate) const SECTIONS: &[&str] = &["capabilities", "commands", "tools", "errors", "settings"];

/// Environment variables the tool reads, and whether a maker or the repository's own harnesses
/// set each.
const ENVIRONMENT: &[(&str, bool, &str)] = &[
    (
        "RUSTC",
        true,
        "The Rust compiler to use instead of the one rustup selects.",
    ),
    (
        "CARGO_HOME",
        true,
        "Where Cargo keeps its registry and installed tools.",
    ),
    (
        "CARGO_BUILD_JOBS",
        true,
        "How many compile jobs to run. Builds then run one after another.",
    ),
    (
        "THRUM_HOME",
        true,
        "The folder that keeps the compiled engine for every game. It is .thrum in your home folder otherwise.",
    ),
    (
        "THRUM_BUILD",
        true,
        "source compiles a released engine on this computer, for a compiler or a computer it does not come compiled for.",
    ),
    (
        "THRUM_DOWNLOADS",
        true,
        "The address or the folder to fetch a released engine from, in place of the release's own.",
    ),
    (
        "THRUM_LAUNCHER",
        false,
        "The thrum that started this one and starts the tool of any version. It sets this itself.",
    ),
    (
        "THRUM_BROWSER",
        true,
        "The browser program that opens a page.",
    ),
    (
        "THRUM_BACKGROUND",
        true,
        "1 opens no browser or window by itself. 0 opens them even for an automated run.",
    ),
    (
        "THRUM_WEB_DEBUG_NAMES",
        true,
        "1 keeps function names in a web build, for named stacks and profiles.",
    ),
    (
        "THRUM_IOS_DEVICE",
        true,
        "The iPhone simulator to run on, by name or ID.",
    ),
    (
        "THRUM_HOST_BIND",
        true,
        "With `thrum serve`, the address a match service gives the host.",
    ),
    (
        "THRUM_HOST_EMPTY_SECONDS",
        true,
        "With `thrum serve`, how long an empty match stays open.",
    ),
    (
        "THRUM_HOST_LONGEST_SECONDS",
        true,
        "With `thrum serve`, how long a match can last.",
    ),
    (
        "THRUM_PROOF_ASSETS",
        false,
        "A cooked store to use instead of cooking.",
    ),
    (
        "THRUM_TRACE_SILENCE_MS",
        false,
        "How long a trace's replay may commit no tick.",
    ),
    (
        "THRUM_ONLY_COMPILE",
        false,
        "1 ends `run`, `shot` or `view` once everything it needs is compiled.",
    ),
    (
        "THRUM_LEASE_BUILD_MODE",
        false,
        "Build under a display lease.",
    ),
    (
        "THRUM_LEASE_BUILD_JOIN",
        false,
        "Let a lease's build share the job budget.",
    ),
    ("THRUM_IOS_WITNESS", false, "Record what the simulator did."),
    (
        "THRUM_IOS_TOUCH_SCRIPT",
        false,
        "Play scripted touches in the simulator.",
    ),
    (
        "THRUM_SOUND_TAP",
        false,
        "Write the game's sound to a file and mute it.",
    ),
    (
        "THRUM_SOUND_TAP_SECONDS",
        false,
        "How much sound the tap keeps.",
    ),
];

/// The document's index, one of its sections or one entry of a section.
pub(crate) fn document(
    table: &CommandTable,
    section: Option<&str>,
    name: Option<&str>,
) -> Result<Value, Refusal> {
    let mut document = json!({
        "schema_version": SCHEMA_VERSION,
        "thrum": {"version": source::VERSION, "revision": source::REVISION},
    });
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    // Words with no section ask what a game can do.
    let section = section.or(name.and(Some("capabilities")));
    let Some(section) = section else {
        index(table, &mut document);
        return Ok(document);
    };
    if !SECTIONS.contains(&section) {
        return Err(Refusal::new(
            "unknown-name",
            format!(
                "there is no section `{section}`. Choose {}",
                SECTIONS.join(", ")
            ),
        )
        .with("allowed", SECTIONS));
    }
    document["section"] = section.into();
    let Some(name) = name else {
        document[section] = rows(table, section);
        if section == "commands" {
            document["exit_codes"] = exit_codes();
        }
        return Ok(document);
    };
    if section == "capabilities" {
        reach::asked(name, &mut document)?;
        return Ok(document);
    }
    let Some(entry) = entry(table, section, name) else {
        let known = names(table, section);
        let known = || known.iter().map(String::as_str);
        let mut near = nearest(name, known(), 5);
        if near.is_empty() {
            near = known().collect();
        }
        return Err(Refusal::new(
            "unknown-name",
            format!(
                "{section} has no `{name}`. The nearest are {}",
                near.join(", ")
            ),
        )
        .with("nearest", near));
    };
    document[section] = json!([entry]);
    Ok(document)
}

fn index(table: &CommandTable, document: &mut Value) {
    document["sections"] = json!(SECTIONS);
    document["read"] = json!(
        "Name a section, and then one of its entries, to read more. `thrum docs <name>` explains anything named here."
    );
    document["capabilities"] = reach::index();
    let commands: Map<_, _> = table
        .entries()
        .iter()
        .filter_map(|entry| Some((entry.name.to_owned(), entry.cli.as_ref()?.summary.into())))
        .collect();
    document["commands"] = commands.into();
    document["tools"] = json!(names(table, "tools"));
    document["errors"] = json!({"sdk": book::codes().len(), "tool": CODES.len()});
    document["settings"] = json!(names(table, "settings"));
}

fn names(table: &CommandTable, section: &str) -> Vec<String> {
    let entries = table.entries().iter();
    match section {
        "capabilities" => {
            let wants = reach::wants().iter();
            wants.map(|want| want.title().to_owned()).collect()
        }
        "commands" => entries
            .filter(|entry| entry.cli.is_some())
            .map(|entry| entry.name.to_owned())
            .collect(),
        "tools" => entries
            .filter(|entry| entry.mcp.is_some())
            .map(|entry| entry.name.to_owned())
            .collect(),
        "errors" => book::codes()
            .iter()
            .map(|code| code.name)
            .chain(CODES.iter().map(|(code, _)| *code))
            .map(str::to_owned)
            .collect(),
        _ => ENVIRONMENT
            .iter()
            .filter(|(_, public, _)| *public)
            .map(|(name, ..)| (*name).to_owned())
            .collect(),
    }
}

/// A whole section, with the longest entries cut to what a reader chooses by.
fn rows(table: &CommandTable, section: &str) -> Value {
    match section {
        "capabilities" => reach::brief(),
        "tools" => table
            .entries()
            .iter()
            .filter_map(|entry| {
                let mcp = entry.mcp.as_ref()?;
                let arguments: Vec<_> = mcp.input_schema["properties"]
                    .as_object()
                    .into_iter()
                    .flat_map(Map::keys)
                    .collect();
                Some(json!({"name": entry.name, "about": mcp.description, "arguments": arguments}))
            })
            .collect(),
        _ => names(table, section)
            .iter()
            .filter_map(|name| entry(table, section, name))
            .collect(),
    }
}

fn entry(table: &CommandTable, section: &str, name: &str) -> Option<Value> {
    match section {
        "commands" => table.find_cli(name).map(|cli| command(name, cli)),
        "tools" => table.find_mcp(name).map(|mcp| {
            let mut row =
                json!({"name": name, "about": mcp.description, "input_schema": mcp.input_schema});
            if !mcp.needs.is_empty() {
                row["needs"] = mcp
                    .needs
                    .iter()
                    .map(|need| json!({"when": need.field, "is": need.value, "needs": need.needs}))
                    .collect();
            }
            row
        }),
        "errors" => book::codes()
            .iter()
            .find(|code| code.name == name)
            .map(|code| json!({"code": name, "meaning": code.meaning, "remedy": code.remedy}))
            .or_else(|| {
                let (_, meaning) = CODES.iter().find(|(code, _)| *code == name)?;
                Some(json!({"code": name, "meaning": meaning}))
            }),
        _ => ENVIRONMENT
            .iter()
            .find(|(variable, ..)| *variable == name)
            .map(|(name, public, about)| {
                let mut row = json!({"environment": name, "about": about});
                if !public {
                    row["internal"] = true.into();
                }
                row
            }),
    }
}

fn command(name: &str, cli: &CliEntry) -> Value {
    let flag = |flag: &Flag| {
        let mut row = json!({"flag": flag.name, "about": flag.help});
        if let Some(value) = flag.value {
            row["value"] = value.into();
        }
        row
    };
    let usage: Vec<_> = cli.help.iter().map(|line| line.text).collect();
    json!({
        "name": name, "about": cli.summary, "usage": usage,
        "flags": cli.flags.iter().map(flag).collect::<Vec<_>>(),
        "json": cli.answers_in_json(),
    })
}

fn exit_codes() -> Value {
    Ending::ALL
        .iter()
        .map(|ending| json!({"code": ending.code(), "meaning": ending.meaning()}))
        .collect()
}

/// Print a document for a person: a list for a section, an explanation for one entry.
pub(crate) fn text(table: &CommandTable, section: Option<&str>, name: Option<&str>) -> String {
    let mut text = String::new();
    match (section, name) {
        (Some(section), Some(name)) => {
            let kind = match section {
                "capabilities" => return reach::asked_text(name),
                "commands" => "command",
                "tools" => "tool",
                "errors" => "code",
                _ => return setting(name),
            };
            return book::find(table, Some(&format!("{kind}:{name}")), false)
                .map_or_else(|refusal| refusal.to_string(), |found| found.text);
        }
        (Some("capabilities"), None) => text = reach::text(),
        (Some("commands"), None) => {
            for entry in table.entries() {
                if let Some(cli) = &entry.cli {
                    let _written = writeln!(text, "{:12} {}", entry.name, cli.summary);
                }
            }
            text.push_str("\nExit codes:\n");
            for ending in Ending::ALL {
                let _written = writeln!(text, "{:12} {}", ending.code(), ending.meaning());
            }
        }
        (Some("tools"), None) => {
            for entry in table.entries() {
                if let Some(mcp) = &entry.mcp {
                    let _written = writeln!(text, "{:14} {}", entry.name, mcp.description);
                }
            }
        }
        (Some("errors"), None) => {
            for code in book::codes() {
                let _written = writeln!(text, "{:20} {}", code.name, code.meaning);
            }
            for (code, meaning) in CODES {
                let _written = writeln!(text, "{code:20} {meaning}");
            }
        }
        (Some(_), None) => {
            for (name, public, about) in ENVIRONMENT {
                if *public {
                    let _written = writeln!(text, "{name:28} {about}");
                }
            }
            text.push_str(
                "\nThese are environment variables. A running game's own settings are in the `catalog` tool.\n",
            );
        }
        (None, _) => {
            let wants = reach::wants();
            let count = |kind| wants.iter().filter(|want| want.kind == kind).count();
            let _written = writeln!(
                text,
                "thrum {} ({})\n\ncapabilities   {} things a game can do, and {} that are not built\ncommands       {}\ntools          {} tools of `thrum mcp`\nerrors         {} SDK codes and {} of the tool's own\nsettings       {}\n\nRead a section with `thrum describe <section>` and one entry with `thrum describe <section> <name>`.\nAsk whether a game can do something in any words: `thrum describe capabilities split screen`.",
                source::VERSION,
                source::REVISION,
                count(reach::Kind::Task),
                count(reach::Kind::Missing),
                names(table, "commands").join(", "),
                names(table, "tools").len(),
                book::codes().len(),
                CODES.len(),
                names(table, "settings").join(", "),
            );
        }
    }
    text.trim_end().to_owned()
}

fn setting(name: &str) -> String {
    ENVIRONMENT
        .iter()
        .find(|(variable, ..)| *variable == name)
        .map_or_else(String::new, |(name, _, about)| {
            format!("{name}, an environment variable of the tool\n\n{about}")
        })
}

/// List a tool's arguments and the shapes inside them.
pub(crate) fn arguments(text: &mut String, schema: &Value, depth: usize) {
    shape(text, schema, "", depth);
}

fn shape(text: &mut String, schema: &Value, path: &str, depth: usize) {
    let required = schema["required"].as_array();
    for (name, field) in schema["properties"].as_object().into_iter().flatten() {
        let path = if path.is_empty() {
            name.clone()
        } else {
            format!("{path}.{name}")
        };
        let mut kind = match &field["type"] {
            Value::String(kind) => kind.clone(),
            Value::Array(kinds) => kinds
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" or "),
            _ => "any value".to_owned(),
        };
        if let Some(allowed) = field["enum"].as_array() {
            let names: Vec<_> = allowed.iter().filter_map(Value::as_str).collect();
            kind = names.join("|");
        }
        if let (Some(least), Some(most)) = (field["minimum"].as_f64(), field["maximum"].as_f64()) {
            let _written = write!(kind, " {least} to {most}");
        }
        if required.is_some_and(|required| required.contains(&json!(name))) {
            kind.push_str(", required");
        }
        let about = field["description"].as_str().unwrap_or_default();
        let _written = write!(text, "\n{}- `{path}` ({kind}): {about}", "  ".repeat(depth));
        shape(text, field, &path, depth + 1);
        shape(text, &field["items"], &format!("{path}[]"), depth + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> CommandTable {
        CommandTable::default_table().unwrap()
    }

    #[test]
    fn the_index_names_everything_and_each_section_opens() {
        let table = table();
        let index = document(&table, None, None).unwrap();
        assert_eq!(index["schema_version"], SCHEMA_VERSION);
        assert!(
            index.to_string().len() < 6000,
            "{}",
            index.to_string().len()
        );
        for section in SECTIONS {
            let rows = document(&table, Some(section), None).unwrap();
            // What a game can do is a list to choose a question from, and the rest are rows.
            let rows = match *section {
                "capabilities" => &rows["capabilities"]["not_built"],
                section => &rows[section],
            };
            assert!(!rows.as_array().unwrap().is_empty(), "{section}");
            for name in names(&table, section) {
                let one = document(&table, Some(section), Some(&name)).unwrap();
                assert!(one[*section][0].is_object(), "{section} {name}");
                assert_ne!(text(&table, Some(section), Some(&name)), "");
            }
        }
        assert_eq!(
            document(&table, Some("tools"), Some("pictrue"))
                .unwrap_err()
                .to_string(),
            "tools has no `pictrue`. The nearest are picture"
        );
    }

    #[test]
    fn every_variable_the_tool_reads_is_described() {
        for (source, end) in [
            (include_str!("lib.rs"), "/// Dispatch the"),
            (include_str!("engine.rs"), "/// The wrapper Cargo would use"),
        ] {
            let read = &source[source.find("fn from_vars").unwrap()..source.find(end).unwrap()];
            let mut names = read
                .split('"')
                .filter(|word| {
                    word.starts_with("THRUM_")
                        && word.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
                })
                .peekable();
            assert!(names.peek().is_some());
            for name in names {
                assert!(
                    ENVIRONMENT.iter().any(|(known, ..)| *known == name),
                    "{name}"
                );
            }
        }
    }
}
