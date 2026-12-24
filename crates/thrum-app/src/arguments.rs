//! What a program was started with, held against what it says it takes.
//!
//! A program that ignores a word it does not know opens its window all the same, on somebody's
//! screen, and never says why. So every program of the engine reads its arguments here before it
//! opens a window, a device or a sound: one it does not take is refused by name, and `--help`
//! prints the list.

use std::{ffi::OsString, fmt::Write as _};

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
        if matches!(name.as_ref(), "--help" | "-h") {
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
        read.push((argument.name, value));
    }
    Ok(read)
}

fn unknown(program: &str, takes: &[Argument], name: &str) -> String {
    // `--scene` for `--thrum-scene`, or else the one that starts most alike.
    let stem = name.trim_start_matches('-');
    let ending = |argument: &&Argument| {
        let before = argument.name.strip_suffix(stem);
        !stem.is_empty() && before.is_some_and(|before| before.ends_with('-'))
    };
    let alike = |argument: &&Argument| {
        let same = argument.name.bytes().zip(name.bytes());
        same.take_while(|(a, b)| a == b).count()
    };
    let nearest = takes.iter().find(ending).or_else(|| {
        let nearest = takes.iter().max_by_key(alike);
        // `--` alone says nothing.
        nearest.filter(|argument| alike(argument) > 2 && alike(argument) * 2 > name.len())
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

/// Go on only if this process was started with what the program takes. Otherwise print the help and
/// end well, or name what was refused and end with 2.
#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the program answers whoever started it"
)]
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
    match read(config.name, takes, &notes, std::env::args_os().skip(1)) {
        Ok(_) => {}
        Err(Stop::Help(text)) => {
            print!("{text}");
            std::process::exit(0);
        }
        Err(refused @ Stop::Refused { .. }) => {
            eprintln!("{}: {refused}", config.name);
            std::process::exit(2);
        }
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
    fn help_lists_what_the_program_takes() {
        for word in ["--help", "-h"] {
            let Err(Stop::Help(text)) = given(&["--scene", "Room", word]) else {
                panic!("{word} is not help");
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
