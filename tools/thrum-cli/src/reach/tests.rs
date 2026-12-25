//! What the tool says a game can do, held to the SDK's public items and to the tool's own table.
//!
//! The items come from the reference in the book, which `scripts/test_sdk_guides.py` holds to the
//! crate itself.

use std::collections::BTreeSet;

use super::*;
use crate::command_table::CommandTable;

/// Every public name, as code writes it and in its words.
struct Surface {
    table: CommandTable,
    names: BTreeSet<String>,
    /// The same names and the tool's own commands and flags, each in its words.
    apart: Vec<(String, Vec<String>)>,
}

impl Surface {
    fn new() -> Self {
        let mut names = BTreeSet::new();
        for item in book::items() {
            let own = item.path.strip_prefix("thrum::").unwrap_or(item.path);
            names.extend(
                own.split("::")
                    .map(|name| name.trim_end_matches('!').to_owned()),
            );
            // Fields and variants stand in the signature, attributes in an example.
            let mut blocks = item.text.split("```rust").skip(1);
            let signature = blocks.next().unwrap_or_default();
            let signature = signature.split("```").next().unwrap_or_default();
            if ["pub struct", "pub enum"]
                .iter()
                .any(|kind| signature.contains(kind))
            {
                names.extend(signature.lines().skip(2).filter_map(|line| {
                    let line = line.trim();
                    let line = line.strip_prefix("pub ").unwrap_or(line);
                    let name = words(line).next()?;
                    (!name.is_empty()).then(|| name.to_owned())
                }));
            }
            for attribute in item.text.split("#[").skip(1) {
                names.extend(words(attribute).next().map(str::to_owned));
            }
        }
        // What `#[bind(..)]` takes for a finger is read by the macro and is no item.
        names.insert("Touch".to_owned());
        names.insert("stick".to_owned());
        let table = CommandTable::default_table().unwrap();
        let mut all: Vec<_> = names.iter().cloned().collect();
        for entry in table.entries() {
            all.push(entry.name.to_owned());
            if let Some(cli) = &entry.cli {
                all.extend(cli.flags.iter().map(|flag| flag.name.to_owned()));
            }
        }
        Self {
            table,
            names,
            apart: all
                .into_iter()
                .map(|name| (name.clone(), apart(&name)))
                .collect(),
        }
    }

    /// Why a piece of code in a row is not to be had, if it is not.
    fn lacks(&self, code: &str) -> Option<String> {
        if let Some(line) = code.strip_prefix("thrum ") {
            let mut line = line.split(' ');
            let command = line.next()?;
            if self.table.find_cli(command).is_none() {
                return Some(format!("the tool has no command {command}"));
            }
            return line.find_map(|flag| self.table.check_cli_flag(command, flag).err());
        }
        if code.starts_with("--") {
            let flag = code.split(' ').next()?;
            let commands = self.table.entries().iter();
            let known = commands.filter(|entry| entry.cli.is_some());
            let mut known = known.map(|entry| self.table.check_cli_flag(entry.name, flag));
            return (!known.any(|flag| flag.is_ok())).then(|| format!("no command takes {flag}"));
        }
        // Another program's command, or a file.
        let files = [".glb", ".gltf", ".wav", ".ogg"];
        if code.starts_with("cargo ") || code.contains('/') || files.contains(&code) {
            return None;
        }
        // Capital letters stand for a name of the maker's own, and so does what a dot follows.
        let own = |name: &str| !name.chars().any(char::is_lowercase);
        let mut at = 0;
        for name in words(code).filter(|name| !name.is_empty()) {
            let start = at + code[at..].find(name)?;
            at = start + name.len();
            let (before, after) = (&code[..start], &code[at..]);
            let quoted = before.matches('"').count() % 2 == 1;
            let receiver = after.starts_with('.') && !before.ends_with(['.', ':']);
            let number = name.starts_with(|first: char| first.is_ascii_digit());
            let member = before.ends_with(['.', ':']);
            let named = member
                || name.starts_with(char::is_uppercase)
                || after.starts_with('(')
                || code.len() == name.len();
            if quoted || receiver || number || !named || own(name) && !member {
                continue;
            }
            let tool = self.table.find_mcp(name).is_some();
            if !(self.names.contains(name) || tool || ["derive", "Some"].contains(&name)) {
                return Some(format!("the SDK has nothing public named {name}"));
            }
        }
        None
    }

    /// The public name that has all the words of a missing thing in a row, such as `SplitScreen`
    /// or `--split-screen` for split screen.
    fn has(&self, missing: &str) -> Option<String> {
        let wanted = apart(missing);
        let flat = !wanted.iter().any(|word| word == "2d" || word == "3d");
        // `--windows` exports to Windows.
        let target = missing.strip_prefix("export to ").map(str::to_lowercase);
        let named = self.apart.iter().find(|(name, words)| {
            let words = words
                .iter()
                .filter(|word| !flat || *word != "2d" && *word != "3d");
            let words: Vec<_> = words.collect();
            words
                .windows(wanted.len())
                .any(|part| part.iter().copied().eq(&wanted))
                || target.is_some() && name.strip_prefix("--") == target.as_deref()
        });
        named.map(|(name, _)| name.clone())
    }
}

fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|character: char| !character.is_alphanumeric() && character != '_')
}

/// The words of a name in either case, singular and small: `HingeJoint2D` is hinge, joint, 2d.
fn apart(name: &str) -> Vec<String> {
    let mut text = String::new();
    let mut before = ' ';
    for character in name.chars() {
        let starts = character.is_uppercase() && before.is_lowercase()
            || character.is_ascii_digit() && before.is_alphabetic();
        if starts || !character.is_alphanumeric() {
            text.push(' ');
        }
        if character.is_alphanumeric() {
            text.push(character);
        }
        before = character;
    }
    text.to_lowercase()
        .split_whitespace()
        .filter(|word| !["a", "in", "to", "of", "the"].contains(word))
        .map(|word| {
            word.strip_suffix('s')
                .filter(|word| word.len() > 2)
                .unwrap_or(word)
                .to_owned()
        })
        .collect()
}

/// Everything the rows say that is not so.
fn faults(surface: &Surface, wants: &[Want]) -> Vec<String> {
    let mut faults = Vec::new();
    for want in wants {
        let codes: Vec<_> = spans(want.told).collect();
        for code in &codes {
            if let Some(why) = surface.lacks(code) {
                faults.push(format!("{}: {why}", want.title()));
            }
        }
        if want.built() {
            if codes.is_empty() {
                faults.push(format!("{}: names nothing to use", want.title()));
            }
            continue;
        }
        for (words, name) in &want.names {
            if let Some(there) = surface.has(name) {
                faults.push(format!(
                    "{name} is said not to be built, and {there} is there. If that is it, take the row out of docs/sdk/not-built.md and add one to docs/sdk/howto.md"
                ));
            }
            let mut built = wants.iter().filter(|other| other.built());
            if built.any(|other| other.names.iter().any(|(other, _)| other == words)) {
                faults.push(format!("{name} is said to be built and not to be"));
            }
        }
    }
    faults
}

#[test]
fn what_a_game_can_do_is_what_the_sdk_has() {
    let wants = wants();
    let of = |kind| wants.iter().filter(|want| want.kind == kind).count();
    assert!(of(Kind::Task) > 90 && of(Kind::Word) > 90 && of(Kind::Missing) > 60);
    let faults = faults(&Surface::new(), wants);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A row that lies, either way round, is found.
#[test]
fn a_row_that_lies_fails() {
    let surface = Surface::new();
    let lie = |kind, asked, told| Want::new("Planted", [asked, told], "feel".to_owned(), kind);
    for (row, found) in [
        // The two that the kept list had wrong on 25 December 2026.
        (
            lie(Kind::Missing, "particles 3D", "Nothing"),
            "Particle3d is there",
        ),
        (
            lie(Kind::Word, "split screen", "`Split::screens(2)`"),
            "screens",
        ),
        (lie(Kind::Missing, "decals", "Nothing"), "decal"),
        (
            lie(Kind::Missing, "rigid body", "`Body3d::rigidly()`"),
            "rigidly",
        ),
        (lie(Kind::Missing, "export to iOS", "Nothing"), "--ios"),
        (
            lie(Kind::Task, "Export for Windows", "`thrum export --windows`"),
            "--windows",
        ),
        (lie(Kind::Task, "Play a film", "Yes"), "names nothing"),
    ] {
        let told = faults(&surface, std::slice::from_ref(&row)).join("\n");
        assert!(told.contains(found), "{row:?}: {told}");
    }
    let both = [
        lie(Kind::Missing, "a vibraphone", "Nothing"),
        lie(Kind::Word, "vibraphones", "`Sound`"),
    ];
    assert!(faults(&surface, &both)[0].contains("said to be built and not to be"));
}

#[test]
fn every_row_leads_to_a_section_and_is_found_by_its_names() {
    for want in wants() {
        let (chapter, slug) = want.read.split_once('#').unwrap_or((&want.read, ""));
        let text = book::chapter(chapter).unwrap_or_else(|| panic!("{}: no {chapter}", want.asked));
        let mut parts = book::sections(text, 3).into_iter();
        assert!(
            slug.is_empty() || parts.any(|part| part.slug() == slug),
            "{}",
            want.read
        );
        for (_, name) in &want.names {
            let Answers { rows, exact, left } = answers(name);
            let there = rows.iter().any(|row| row.asked == want.asked);
            assert!(
                exact && there && left.is_empty(),
                "{name}: {rows:?}, not {left:?}"
            );
        }
    }
}

/// Somebody who asks in their own words is told yes or no.
#[test]
fn a_question_is_answered_yes_or_no() {
    for (asked, built, told) in [
        ("particles in 3D", true, "Draw3d::burst"),
        ("ambient occlusion", true, "Contact"),
        ("does the sky have volumetric clouds?", true, "Weather"),
        ("split screen for two players", false, "Split::shared"),
        ("RigidBody3D", true, "Body3d"),
        ("HingeJoint2D", false, "3D"),
        ("ragdolls", false, "Body3d"),
        ("an inventory system", false, "Components"),
        ("export to Windows", false, "Chrome"),
        ("destructible meshes", false, "Joints"),
    ] {
        let Answers { rows, exact, .. } = answers(asked);
        assert!(exact, "{asked}: {rows:?}");
        assert_eq!(rows[0].built(), built, "{asked}: {rows:?}");
        assert!(rows[0].told.contains(told), "{asked}: {rows:?}");
    }
    assert!(!answers("a thing to stand on").exact);
    assert!(asked("zzqqxx", &mut Value::Null).is_err());
}

/// A word that is known does not speak for the ones beside it.
#[test]
fn a_yes_hides_neither_a_no_nor_a_word_it_does_not_answer() {
    let both = answers("tile maps with a Tiled file");
    let built: Vec<_> = both.rows.iter().map(|want| want.built()).collect();
    assert_eq!(built, [true, false], "{:?}", both.rows);
    let bloom = answers("bloom on a potato");
    assert!(bloom.rows[0].built());
    assert_eq!(bloom.left, ["potato"]);
}

#[test]
fn a_yes_shows_a_line_of_code() {
    let mut bare = Vec::new();
    for want in wants().iter().filter(|want| want.built()) {
        let code = spans(want.told).next().unwrap_or_default();
        let command = ["thrum ", "--", "cargo ", "#["]
            .iter()
            .any(|line| code.starts_with(line));
        let tool = want.told.contains("thrum mcp");
        if !command && !tool && !code.contains('(') && want.example().is_none() {
            bare.push(format!("{}: {}", want.title(), want.told));
        }
    }
    assert!(bare.is_empty(), "{}", bare.join("\n"));
}
