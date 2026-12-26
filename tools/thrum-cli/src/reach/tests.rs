//! What the tool says a game can do, held to the SDK's public items and to the tool's own table.
//!
//! The items come from the reference in the book, which `scripts/test_sdk_guides.py` holds to the
//! crate itself.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::command_table::CommandTable;

/// Words of what is not built that a public item has for something else. Each excuses that one
/// item and no other, so a new item with the same word is still found.
const SHARED: &[(&str, &str, &str)] = &[
    ("rain", "Weather::rain", RAIN),
    ("rain", "Weather::rain_now", RAIN),
    ("rain", "Weather::rain_at", RAIN),
    ("rain", "Weather::set_rain", RAIN),
    ("editor", "editor", "the command that a code editor asks"),
    ("snow", "SoilAsset::SNOW", "snow that lies on the ground"),
];
const RAIN: &str = "a number for the rules, which nothing draws";

/// Every public name, as code writes it and in its words.
struct Surface {
    table: CommandTable,
    /// Types, traits, functions and macros, and modules, each with what may follow its `::`.
    items: BTreeMap<String, BTreeSet<String>>,
    /// What an attribute may say.
    attributes: BTreeSet<String>,
    /// Each public name and the tool's own commands and flags: its path, and it in its words.
    apart: Vec<(String, Vec<String>)>,
}

impl Surface {
    fn new() -> Self {
        let mut items = BTreeMap::<String, BTreeSet<String>>::new();
        let mut attributes = BTreeSet::new();
        for item in book::items() {
            let own = item.path.strip_prefix("thrum::").unwrap_or(item.path);
            let own = own.trim_end_matches('!');
            let (of, member) = own.rsplit_once("::").unwrap_or((own, ""));
            let members = items.entry(of.to_owned()).or_default();
            if !member.is_empty() {
                members.insert(member.to_owned());
            }
            // Fields and variants stand in the signature, attributes in an example.
            let mut blocks = item.text.split("```rust").skip(1);
            let signature = blocks.next().unwrap_or_default();
            let signature = signature.split("```").next().unwrap_or_default();
            if ["pub struct", "pub enum"]
                .iter()
                .any(|kind| signature.contains(kind))
            {
                members.extend(signature.lines().skip(2).filter_map(|line| {
                    let line = line.trim();
                    let line = line.strip_prefix("pub ").unwrap_or(line);
                    let name = words(line).next()?;
                    (!name.is_empty()).then(|| name.to_owned())
                }));
            }
            for attribute in item.text.split("#[").skip(1) {
                attributes.extend(words(attribute).next().map(str::to_owned));
            }
        }
        // These are no items: `#[bind(..)]` reads them, and the chapter on input lists them.
        let input = book::chapter("input").unwrap_or_default();
        for path in ["Keys::", "Mouse::", "Touch::"] {
            let of = path.trim_end_matches(':');
            let after = input.split(path).skip(1);
            let members = after.filter_map(|after| words(after).next().map(str::to_owned));
            items.insert(of.to_owned(), members.collect());
        }
        let table = CommandTable::default_table().unwrap();
        let mut apart = Vec::new();
        for (of, members) in &items {
            apart.push((of.clone(), self::apart(of)));
            let members = members.iter();
            apart.extend(members.map(|name| (format!("{of}::{name}"), self::apart(name))));
        }
        let mut tool = |name: &str| apart.push((name.to_owned(), self::apart(name)));
        for name in &attributes {
            tool(name);
        }
        for entry in table.entries() {
            tool(entry.name);
            for flag in entry.cli.iter().flat_map(|cli| cli.flags) {
                tool(flag.name);
            }
        }
        Self {
            table,
            items,
            attributes,
            apart,
        }
    }

    /// Whether some item, or one whose name starts with these letters, has a member.
    fn has_member(&self, of: &str, member: &str) -> bool {
        let mut fits = self
            .items
            .iter()
            .filter(|(name, _)| name.to_lowercase().starts_with(of));
        fits.any(|(_, members)| members.contains(member))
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
        // Capital letters stand for a name of the maker's own.
        let own = |name: &str| !name.chars().any(char::is_lowercase);
        let mut at = 0;
        // What the name before stands for: a type, or the start of one after which a variable is
        // named, as `space.ray` is a member of `Space2d` and `Space3d`.
        let mut of = String::new();
        let mut outside = Vec::new();
        for name in words(code).filter(|name| !name.is_empty()) {
            let start = at + code[at..].find(name)?;
            for between in code[at..start].chars() {
                match between {
                    '(' => outside.push(of.clone()),
                    ')' => of = outside.pop().unwrap_or_default(),
                    _ => {}
                }
            }
            at = start + name.len();
            let (before, after) = (&code[..start], &code[at..]);
            let quoted = before.matches('"').count() % 2 == 1;
            if quoted || name.starts_with(|first: char| first.is_ascii_digit()) {
                continue;
            }
            if before.ends_with("::") {
                let known = self
                    .items
                    .get(&of)
                    .is_some_and(|members| members.contains(name));
                // A path of three names has a module before its type.
                let deeper = format!("{of}::{name}");
                if self.items.contains_key(&deeper) {
                    of = deeper;
                } else if !known {
                    return Some(format!("the SDK has no {of}::{name}"));
                }
            } else if before.ends_with('.') {
                // What a builder answers is the type it began with.
                let known = if self.items.contains_key(&of) {
                    self.items[&of].contains(name)
                } else {
                    self.has_member(&of, name)
                };
                if !known {
                    return Some(format!("the SDK has no {of}.{name}"));
                }
                // What a variable's method answers may be of any type.
                if !self.items.contains_key(&of) {
                    of.clear();
                }
            } else if after.starts_with('.') && !own(name) && !self.items.contains_key(name) {
                name.clone_into(&mut of);
            } else if own(name) && !self.items.contains_key(name) {
                of.clear();
            } else {
                let called = name.starts_with(char::is_uppercase)
                    || after.starts_with('(')
                    || after.starts_with("::")
                    || code.len() == name.len();
                let known = self.items.contains_key(name)
                    || self.attributes.contains(name)
                    || self.table.find_mcp(name).is_some()
                    || name.starts_with(char::is_lowercase) && self.has_member("", name)
                    || ["derive", "Some", "game"].contains(&name);
                let module = after.starts_with("::")
                    && self
                        .items
                        .keys()
                        .any(|path| path.starts_with(&format!("{name}::")));
                if called && !known && !module {
                    return Some(format!("the SDK has nothing public named {name}"));
                }
                name.clone_into(&mut of);
            }
        }
        None
    }

    /// The public name that has all the words of a missing thing in a row, such as `SplitScreen`
    /// or `--split-screen` for split screen.
    fn has(&self, missing: &str) -> Option<String> {
        let wanted = apart(&book::words::lettered(missing));
        let flat = !wanted.iter().any(|word| word == "2d" || word == "3d");
        // `--windows` exports to Windows.
        let target = missing.strip_prefix("export to ").map(str::to_lowercase);
        let shared = |path: &str| {
            let mut shared = SHARED.iter();
            shared.any(|(word, item, _)| *item == path && apart(word) == wanted)
        };
        let named = self.apart.iter().find(|(path, words)| {
            let words = words
                .iter()
                .filter(|word| !flat || *word != "2d" && *word != "3d");
            let words: Vec<_> = words.collect();
            let same = words
                .windows(wanted.len())
                .any(|part| part.iter().copied().eq(&wanted));
            (same || target.is_some() && path.strip_prefix("--") == target.as_deref())
                && !shared(path)
        });
        named.map(|(path, _)| path.clone())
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
        let codes: Vec<_> = spans(&want.told).collect();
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
        // Each word is public, on another type.
        (
            lie(Kind::Word, "haze", "`Look::haze(0.4)`"),
            "no Look::haze",
        ),
        (
            lie(Kind::Word, "glow", "`Sky::bloom(2.0)`"),
            "no Sky::bloom",
        ),
        (lie(Kind::Word, "hole", "`Ui::decal(..)`"), "no Ui::decal"),
        (
            lie(Kind::Word, "sea of cloud", "`Sky::clear().bloom(2.0)`"),
            "no Sky.bloom",
        ),
        (
            lie(Kind::Word, "kick", "`space.kick(Kick::up(1.5))`"),
            "no space.kick",
        ),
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

/// A word that a public item only shares is excused for that item alone, and for no longer than it
/// is there.
#[test]
fn a_shared_word_is_excused_for_one_item() {
    let mut surface = Surface::new();
    for (word, item, why) in SHARED {
        assert!(
            surface.apart.iter().any(|(path, _)| path == item),
            "{word}: {item} is gone, so take out its line ({why})"
        );
        assert_eq!(surface.has(word), None, "{word}");
    }
    let new = "Draw3d::rain".to_owned();
    surface.apart.push((new.clone(), apart("rain")));
    assert_eq!(surface.has("rain"), Some(new));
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
            let Answers { rows, said, .. } = answers(name);
            let there = rows.iter().any(|(row, _)| row.asked == want.asked);
            assert!(said == Said::Whole && there, "{name}: {said:?}, {rows:?}");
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
        ("ragdolls", true, "Ragdoll"),
        ("blend shapes", false, "Joints in the head"),
        ("an inventory system", false, "Components"),
        ("export to Windows", false, "Chrome"),
        ("destructible meshes", false, "Joints"),
        // One word, or two, as people say them.
        ("haptics", true, "Rumble"),
        ("sliders", true, "ui.slider"),
        ("camera zoom", true, "Camera2d::zoom"),
        ("opening doors", true, "Door3d"),
        ("splitscreen", false, "Split::shared"),
        ("two cameras", false, "One camera"),
        ("rain", false, "Draw3d::emit"),
        ("nav mesh in 2D", false, "Space2d"),
        ("moving water level", false, "stands still"),
        // No row speaks of it, and the SDK has it.
        ("physics substeps", true, "Physics2d::substeps"),
    ] {
        let Answers { rows, said, .. } = answers(asked);
        assert!(said != Said::Nearest, "{asked}: {rows:?}");
        assert_eq!(rows[0].0.built(), built, "{asked}: {rows:?}");
        assert!(rows[0].0.told.contains(told), "{asked}: {rows:?}");
    }
    assert_eq!(answers("a thing to stand on").said, Said::Nearest);
    let near = asked_text("a thing to stand on");
    assert!(!near.contains("Yes.") && !near.contains("No."), "{near}");
    assert!(asked("zzqqxx", &mut Value::Null).is_err());
}

/// A word that is known does not speak for the ones beside it.
#[test]
fn a_yes_hides_neither_a_no_nor_a_word_it_does_not_answer() {
    let both = answers("tile maps with a Tiled file");
    let built: Vec<_> = both.rows.iter().map(|(want, _)| want.built()).collect();
    assert_eq!(built, [true, false], "{:?}", both.rows);
    let bloom = answers("bloom on a potato");
    assert!(bloom.rows[0].0.built());
    assert_eq!(
        (bloom.said, bloom.left),
        (Said::Part, vec!["potato".to_owned()])
    );
    let text = asked_text("bloom on a potato");
    assert!(
        text.starts_with("In part.") && !text.contains("Yes."),
        "{text}"
    );
    // What nearly has the name of a missing thing is shown beside what there is.
    let level = answers("water level");
    let built: Vec<_> = level.rows.iter().map(|(want, _)| want.built()).collect();
    assert_eq!(built, [true, false], "{:?}", level.rows);
    // There are buttons and there is animation, and nobody says that a button may be animated.
    let both = answers("animated buttons");
    assert!(both.rows.len() > 1 && both.rows.iter().all(|(want, _)| want.built()));
    assert_eq!(both.said, Said::Apart);
    assert!(asked_text("animated buttons").ends_with(APART));
}

#[test]
fn a_yes_shows_a_line_of_code() {
    let mut bare = Vec::new();
    for want in wants().iter().filter(|want| want.built()) {
        let code = spans(&want.told).next().unwrap_or_default();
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
