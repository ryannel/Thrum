//! What a program was started with, held against what it says it takes.
//!
//! A program that ignores a word it does not know opens its window all the same, on somebody's
//! screen, and never says why. So every program of the engine reads its arguments here before it
//! opens a window, a device or a sound: one it does not take is refused by name, and `--help`
//! prints the list.

use std::{
    ffi::{OsStr, OsString},
    fmt::Write as _,
};

/// One argument a program takes after its own name.
#[derive(Clone, Copy, Debug)]
pub struct Argument {
    /// As it is written, such as `--join-ticket`.
    pub name: &'static str,
    /// What follows it, such as `<file>`. Every argument takes one value.
    pub value: &'static str,
    /// What it does, for `--help`.
    pub says: &'static str,
}

/// An argument as it was given, with its value.
pub type Given = (&'static str, OsString);

/// Why a program should not start.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// It was asked what it takes. Print this and end well.
    Help(String),
    /// It was given something it does not take, or without its value.
    Refused {
        /// The argument at fault, as it was given.
        argument: String,
        /// What is wrong with it.
        cause: String,
    },
}

impl std::fmt::Display for Stop {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Help(text) => output.write_str(text),
            Self::Refused { argument, cause } => write!(output, "{argument}: {cause}"),
        }
    }
}

impl std::error::Error for Stop {}

/// Read what a program was `given` after its name. Everything after a lone `--` is the program's
/// own to read, and what macOS adds by itself is passed over.
///
/// # Errors
/// The program was asked for help, or given an argument that is not one of `takes`.
pub fn read(
    program: &str,
    takes: &[Argument],
    notes: &[&str],
    given: impl IntoIterator<Item = OsString>,
) -> Result<Vec<Given>, Stop> {
    let mut read = Vec::new();
    let mut given = given.into_iter();
    while let Some(word) = given.next() {
        let name = word.to_string_lossy();
        if name == "--" {
            break;
        }
        if asks_for_help(&word) {
            return Err(Stop::Help(help(program, takes, notes)));
        }
        // Finder, Xcode and `open` hand a program settings of AppKit's own.
        if name.starts_with("-psn_") {
            continue;
        }
        if name.starts_with("-NS") || name.starts_with("-Apple") {
            given.next();
            continue;
        }
        let Some(argument) = takes.iter().find(|argument| argument.name == name) else {
            return Err(Stop::Refused {
                cause: unknown(program, takes, &name),
                argument: name.into_owned(),
            });
        };
        let Some(value) = given.next() else {
            return Err(Stop::Refused {
                argument: name.into_owned(),
                cause: format!("it needs its value, {}", argument.value),
            });
        };
        // Somebody who wonders what goes there, and not a file of that name.
        if asks_for_help(&value) {
            return Err(Stop::Help(help(program, takes, notes)));
        }
        read.push((argument.name, value));
    }
    Ok(read)
}

fn asks_for_help(word: &OsStr) -> bool {
    word == "--help" || word == "-h"
}

/// How much of the names every argument of a program begins with, such as `--thrum-`.
fn shared(takes: &[Argument]) -> usize {
    let Some((first, rest)) = takes.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return 0;
    };
    let same = rest.iter().map(|argument| alike(first.name, argument.name));
    let same = same.min().unwrap_or(0);
    first.name[..same].rfind('-').map_or(0, |dash| dash + 1)
}

/// How many bytes two names begin with alike.
fn alike(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count()
}

fn unknown(program: &str, takes: &[Argument], name: &str) -> String {
    // `--scene` for `--thrum-scene`, or else the one that goes on most alike after what they share.
    let stem = name.trim_start_matches('-');
    let ending = |argument: &&Argument| {
        let before = argument.name.strip_suffix(stem);
        !stem.is_empty() && before.is_some_and(|before| before.ends_with('-'))
    };
    let shared = shared(takes);
    let own = name.get(shared..).unwrap_or_default();
    let same = |argument: &&Argument| alike(&argument.name[shared..], own);
    let nearest = takes.iter().find(ending).or_else(|| {
        let nearest = takes.iter().rev().max_by_key(same);
        nearest.filter(|argument| same(argument) >= 2 && same(argument) * 3 > own.len())
    });
    let mut cause = format!("{program} takes no such argument, so it was not started. ");
    if let Some(nearest) = nearest {
        let _written = write!(cause, "The nearest is {}. ", nearest.name);
    }
    cause
        .push_str("--help lists what it takes, and what follows a lone -- is left for the program");
    cause
}

fn help(program: &str, takes: &[Argument], notes: &[&str]) -> String {
    let mut text = format!("{program} opens its window when it is started with nothing.\n");
    if takes.is_empty() {
        text.push_str("It takes no arguments.\n");
    }
    for argument in takes {
        let _written = write!(
            text,
            "  {} {}\n      {}\n",
            argument.name, argument.value, argument.says
        );
    }
    for note in notes {
        text.push_str(note);
        text.push('\n');
    }
    text
}

/// End this process as `stop` says: with the help and well, or with what was refused and 2.
#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the program answers whoever started it"
)]
pub fn end(program: &str, stop: &Stop) -> ! {
    if let Stop::Help(text) = stop {
        print!("{text}");
        std::process::exit(0);
    }
    eprintln!("{program}: {stop}");
    std::process::exit(2);
}

/// Go on only if this process was started with what the program takes.
#[cfg(target_os = "macos")]
pub(crate) fn admit(config: &crate::Config, notes: &[&str]) {
    let Some(takes) = config.arguments else {
        return;
    };
    let frames = format!(
        "{}=<count> closes the window after that many pictures.",
        config.frames_variable
    );
    let notes: Vec<_> = std::iter::once(frames.as_str())
        .chain(notes.iter().copied())
        .collect();
    if let Err(stop) = read(config.name, takes, &notes, std::env::args_os().skip(1)) {
        end(config.name, &stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAKES: &[Argument] = &[
        Argument {
            name: "--scene",
            value: "<name>",
            says: "Start there.",
        },
        Argument {
            name: "--record",
            value: "<file>",
            says: "Keep the run.",
        },
    ];

    fn given(words: &[&str]) -> Result<Vec<Given>, Stop> {
        read(
            "yard",
            TAKES,
            &["A note."],
            words.iter().map(OsString::from),
        )
    }

    fn refused(words: &[&str]) -> String {
        match given(words) {
            Err(stop @ Stop::Refused { .. }) => stop.to_string(),
            other => panic!("{words:?} gave {other:?}"),
        }
    }

    #[test]
    fn an_unknown_argument_is_refused_by_name_with_the_nearest() {
        let text = refused(&["--scene", "Room", "--recrod", "a"]);
        assert!(
            text.starts_with("--recrod: yard takes no such argument"),
            "{text}"
        );
        assert!(text.contains("The nearest is --record"), "{text}");
        for word in ["--planted", "-x", "Room", "--"] {
            let refusal = given(&[word, "--scene"]);
            assert_eq!(refusal.is_err(), word != "--", "{word}: {refusal:?}");
        }
        assert!(!refused(&["--planted"]).contains("nearest"));
        assert!(refused(&["--scene"]).contains("it needs its value, <name>"));
    }

    #[test]
    fn a_shared_start_is_not_what_makes_two_arguments_alike() {
        let takes = [
            "--thrum-scene",
            "--thrum-shot-size",
            "--thrum-window-witness",
        ]
        .map(|name| Argument {
            name,
            value: "<value>",
            says: "",
        });
        let told = |word: &str| {
            let refused = read("yard", &takes, &[], [OsString::from(word)]);
            refused.expect_err(word).to_string()
        };
        for word in ["--thrum-nope", "--thrum-host", "--thrum-"] {
            assert!(!told(word).contains("nearest"), "{}", told(word));
        }
        for (word, nearest) in [
            ("--thrum-scnee", "--thrum-scene"),
            ("--scene", "--thrum-scene"),
            ("--thrum-shot-siez", "--thrum-shot-size"),
            ("--thrum-window", "--thrum-window-witness"),
        ] {
            let told = told(word);
            assert!(told.contains(&format!("nearest is {nearest}.")), "{told}");
        }
    }

    #[test]
    fn help_lists_what_the_program_takes() {
        for words in [
            &["--scene", "Room", "--help"][..],
            &["-h"],
            &["--record", "--help"],
        ] {
            let Err(Stop::Help(text)) = given(words) else {
                panic!("{words:?} is not help");
            };
            for part in [
                "yard opens its window",
                "--record <file>",
                "Keep the run.",
                "A note.",
            ] {
                assert!(text.contains(part), "{part:?} is not in: {text}");
            }
        }
    }

    #[test]
    fn a_program_reads_its_own_after_two_dashes_and_macos_adds_its_own() {
        let words = [
            "-NSQuitAlwaysKeepsWindows",
            "NO",
            "-psn_0_1",
            "--scene",
            "Room",
            "--",
            "-x",
        ];
        assert_eq!(given(&words), Ok(vec![("--scene", "Room".into())]));
    }
}
