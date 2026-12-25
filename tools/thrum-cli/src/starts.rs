//! Runs a program that only checks how a game starts, and ends it when the game's own code does not
//! come back.
//!
//! Such a program answers nobody before it ends. It notes what it is at in a file ([`pulse`]), and
//! what is read there says which rule hangs. The terminal hears that after a second. An agent's call
//! is answered then, because it can ask again, and nothing else tells it anything meanwhile.

use std::{
    ffi::OsString,
    io::{self, Read, Write as _},
    path::Path,
    process::{Child, Command, ExitStatus, Output, Stdio},
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use thrum_link::pulse::{self, Busy, GAME, Kind, Pulse};

use crate::{
    Result,
    fs::{self, Run as _},
    rules::Cargo,
};

const LOOK: Duration = Duration::from_millis(5);
/// The most that one look adds to how long a rule takes, so that a computer which was asleep is not
/// taken for a rule that hangs.
const LONGEST: Duration = Duration::from_millis(250);
/// How long a rule takes before anybody hears of it.
pub(crate) const TOLD: Duration = Duration::from_secs(1);

/// How long a rule may take, and the way on when it takes longer.
struct Limits {
    told: Duration,
    ends: Duration,
    way: &'static str,
}

/// Somebody sees at the terminal what the check is at.
const TERMINAL: Limits = Limits {
    told: TOLD,
    ends: Duration::from_secs(10),
    way: "",
};
/// An agent sees nothing until its call is answered.
const AGENT: Limits = Limits {
    told: TOLD,
    ends: Duration::from_millis(1500),
    way: " If it only has much to do, ask again without a change, and it is given 20 seconds.",
};
/// An agent that asks again for the same files knows that they have much to do.
const PATIENT: Limits = Limits {
    told: TOLD,
    ends: Duration::from_secs(20),
    way: "",
};

/// The checks that an agent heard of that they took too long, and the saved files they were of.
static SLOW: Mutex<(u64, Vec<OsString>)> = Mutex::new((0, Vec::new()));

/// Run a check, which keeps what it is at in this folder. When the game's own code hangs or crashes
/// in it, that is what it said last.
pub(crate) fn run(command: &mut Command, cargo: &Cargo<'_>, folder: &Path) -> Result<Output> {
    let check = Path::new(command.get_program()).file_name();
    let check = check.unwrap_or_default().to_owned();
    let slow = || SLOW.lock().unwrap_or_else(PoisonError::into_inner);
    let saved = if cargo.agent {
        crate::launch::saved_files(cargo)?
    } else {
        0
    };
    let known = {
        let mut slow = slow();
        if slow.0 != saved {
            *slow = (saved, Vec::new());
        }
        slow.1.contains(&check)
    };
    let limits = if !cargo.agent {
        &TERMINAL
    } else if known {
        &PATIENT
    } else {
        &AGENT
    };
    let say = |line: &str| {
        // A closed terminal has nobody to tell.
        let _said = writeln!(io::stderr().lock(), "{line}");
    };
    let (output, hung) = watched(command, folder, limits, &say)?;
    if hung && !known {
        slow().1.push(check);
    }
    Ok(output)
}

/// Run it, and whether it had to be ended.
fn watched(
    command: &mut Command,
    folder: &Path,
    limits: &Limits,
    say: &dyn Fn(&str),
) -> Result<(Output, bool)> {
    let file = folder.join(pulse::FILE);
    let _old = fs::remove_file(&file);
    // A check that calls `game` by itself puts this in the file's place while it does.
    let makes = Pulse::default();
    makes.begin(GAME, 0, Kind::Game);
    fs::write(file.with_extension("game"), makes.bytes())?;
    let mut child = command
        .env(pulse::VARIABLE, &file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .start()?;
    let (stdout, stderr) = (read(child.stdout.take()), read(child.stderr.take()));
    let ended = until_it_ends(&mut child, &file, limits, say);
    if ended.is_err() {
        let _stopped = child.kill();
        let _waited = child.wait();
    }
    let (status, why) = ended?;
    let text = |read: thread::JoinHandle<Vec<u8>>| read.join().unwrap_or_default();
    let mut output = Output {
        status,
        stdout: text(stdout),
        stderr: text(stderr),
    };
    let hung = why.is_some();
    if let Some(why) = why {
        output.stderr = why.into_bytes();
    } else if (status.code().is_none() || !status.success() && output.stderr.is_empty())
        && let Some(busy) = at(&file)
    {
        let said = String::from_utf8_lossy(&output.stderr);
        output.stderr = ended_in(&busy, status, said.lines()).into_bytes();
    }
    Ok((output, hung))
}

/// What the program is at, or was when it ended.
fn at(file: &Path) -> Option<Busy> {
    Busy::read(&fs::read(file).ok()?)
}

fn read(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            // What came before a pipe broke is still worth telling.
            let _read = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

/// Wait for the program, and end it when one thing in it takes too long. Then it is said why.
fn until_it_ends(
    child: &mut Child,
    file: &Path,
    limits: &Limits,
    say: &dyn Fn(&str),
) -> Result<(ExitStatus, Option<String>)> {
    let (mut before, mut taking, mut told) = (None, Duration::ZERO, false);
    let mut last = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((status, None));
        }
        let now = at(file);
        if now.is_none() || now != before {
            if let Some(busy) = before.filter(|_| told) {
                let taken = taking.as_secs_f64();
                say(&format!("{busy}: came back after {taken:.1} s."));
            }
            (before, taking, told) = (now, Duration::ZERO, false);
        }
        taking += last.elapsed().min(LONGEST);
        last = Instant::now();
        if let Some(busy) = &before {
            if taking > limits.told && !told {
                told = true;
                say(&busy.hangs(taking));
            }
            if taking > limits.ends {
                child.kill()?;
                let (hangs, way) = (busy.hangs(taking), limits.way);
                let why = format!("{hangs} The check of the game was ended.{way}");
                return Ok((child.wait()?, Some(why)));
            }
        }
        thread::sleep(LOOK);
    }
}

/// What to say of a program that this ended, by what the program said last.
pub(crate) fn ended_in<'a>(
    busy: &Busy,
    status: ExitStatus,
    said: impl DoubleEndedIterator<Item = &'a str> + Clone,
) -> String {
    if said
        .clone()
        .any(|line| line.contains("overflowed its stack"))
    {
        return busy.overflows();
    }
    let last = last_said(said);
    format!("T0307: {busy}: ended the program ({status}). It said last: {last}")
}

pub(crate) fn last_said<'a>(mut said: impl DoubleEndedIterator<Item = &'a str>) -> &'a str {
    let last = said.rfind(|line| !line.trim().is_empty() && !line.starts_with("note:"));
    last.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Run this in a shell, with what a hanging rule leaves in `$HANGS`.
    fn check(name: &str, script: &str, ends: u64) -> (Output, bool, Vec<String>) {
        let folder = std::env::temp_dir().join(format!("thrum-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let rule = Pulse::default();
        rule.begin("marsh::rules::scatter", 0, Kind::Rule);
        fs::write(folder.join("hangs"), rule.bytes()).unwrap();
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", script])
            .env("HANGS", folder.join("hangs"));
        let limits = Limits {
            told: Duration::from_millis(100),
            ends: Duration::from_millis(ends),
            way: " Ask again.",
        };
        let said = RefCell::new(Vec::new());
        let say = |line: &str| said.borrow_mut().push(line.to_owned());
        let (output, hung) = watched(&mut command, &folder, &limits, &say).unwrap();
        fs::remove_dir_all(folder).unwrap();
        (output, hung, said.into_inner())
    }

    fn text(bytes: &[u8]) -> &str {
        std::str::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_rule_that_hangs_the_first_tick_is_named_and_its_check_ended() {
        let script = "cp \"$HANGS\" \"$THRUM_PULSE\"; exec sleep 60";
        let (output, hung, said) = check("scatter", script, 300);
        assert!(hung && !output.status.success());
        let begins = "T0318: rule marsh::rules::scatter at tick 0: has not come back for 0.";
        assert!(said.len() == 1 && said[0].starts_with(begins), "{said:?}");
        let why = text(&output.stderr);
        assert!(why.starts_with(begins), "{why}");
        assert!(
            why.ends_with("The check of the game was ended. Ask again."),
            "{why}"
        );
    }

    #[test]
    fn a_game_function_that_does_not_come_back_is_named() {
        let script = "mv \"$THRUM_PULSE.game\" \"$THRUM_PULSE\"; exec sleep 60";
        let (output, hung, _) = check("game", script, 150);
        let why = text(&output.stderr);
        assert!(
            hung && why.starts_with("T0318: the game's own `game()`: has not come back for 0."),
            "{why}"
        );
    }

    #[test]
    fn one_that_takes_long_or_fails_by_itself_says_what_it_says() {
        let script = "cp \"$HANGS\" \"$THRUM_PULSE\"; sleep 0.3; rm \"$THRUM_PULSE\"; echo well; sleep 0.1; echo 'note: ok' >&2";
        let (output, hung, said) = check("slow", script, 20_000);
        assert!(!hung && output.status.success());
        assert_eq!(
            (text(&output.stdout), text(&output.stderr)),
            ("well\n", "note: ok\n")
        );
        assert!(said[1].contains(": came back after 0."), "{said:?}");

        let crash = "cp \"$HANGS\" \"$THRUM_PULSE\"; echo 'thread has overflowed its stack' >&2; kill -ABRT $$";
        let (output, ..) = check("crash", crash, 20_000);
        let why = text(&output.stderr);
        assert!(
            why.starts_with("T0307: rule marsh::rules::scatter at tick 0: overflowed its stack."),
            "{why}"
        );
    }
}
