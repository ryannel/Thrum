//! What a development session keeps outside its program, so that a rule which never comes back or a
//! crash ends the program and not the session.
//!
//! In the folder that the tool names are the rule that runs now ([`thrum_link::pulse`]) and the run
//! since the last launch or reload, a line for each tick that worked. When the tool has to start the
//! program again it leaves why beside them, and the game goes on from the last of those ticks.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

use serde_json::Value;

use super::{Recording, STREAM, Stream};
use crate::{Error, Game, Result, TestGame, game::Stopped};

const RUN: &str = "run.thrum-rec";
/// Why the program before this one ended.
const WHY: &str = "stopped.json";
/// How long the program may be at one thing after its tool has gone.
const ALONE: Duration = Duration::from_secs(3);

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// The file of the run, and how much of the running recording it holds.
pub(in crate::game) struct Kept {
    file: Stream,
    root: (u64, u64),
    ticks: usize,
}

/// Keep this session's run and what it is at in this folder.
pub(in crate::game) fn keep_in(folder: &Path) -> Result {
    let error = |why: std::io::Error| Error::invalid(folder.display().to_string(), why.to_string());
    let pulse =
        thrum_link::pulse::Pulse::in_file(&folder.join(thrum_link::pulse::FILE)).map_err(error)?;
    crate::fault::beat(pulse);
    crate::fault::said::to_tool();
    let _once = FOLDER.set(folder.to_owned());
    let tool = std::os::unix::process::parent_id();
    let alone = move || {
        let mut at = None;
        loop {
            std::thread::sleep(ALONE);
            let now = pulse.busy().map(|busy| busy.turn);
            // Nobody is left to end a program that will not end by itself.
            if now.is_some() && now == at && std::os::unix::process::parent_id() != tool {
                std::process::exit(1);
            }
            at = now;
        }
    };
    let watch = std::thread::Builder::new().name("thrum-alone".into());
    watch.spawn(alone).map(drop).map_err(error)
}

impl TestGame {
    /// Bring the file up to the last tick. One that cannot be written leaves the game as it is: the
    /// session then starts anew when its program ends.
    pub(in crate::game) fn keep_run(&mut self) {
        let Some(folder) = FOLDER.get() else {
            return;
        };
        let (Some(live), Some(Recording(run))) = (&mut self.trace_live, &self.recording) else {
            return;
        };
        let root = (run.initial_tick(), run.initial_digest);
        let follows = |kept: &&mut Kept| kept.root == root && kept.ticks + 1 == run.ticks.len();
        if let Some(kept) = live.kept.as_mut().filter(follows) {
            let last = run.ticks.last().expect("a tick follows");
            if kept.file.append(last).is_ok() {
                kept.ticks += 1;
                return;
            }
        }
        live.kept = Kept::write(folder, run, root).ok();
    }
}

impl Kept {
    /// Write the whole run, and only then put it in the place of the one before.
    fn write(folder: &Path, run: &super::RecordedRun, root: (u64, u64)) -> Result<Self> {
        use std::io::Write as _;
        let error = |why: std::io::Error| Error::invalid("the session's run", why.to_string());
        let next = folder.join("next.thrum-rec");
        let mut file = std::fs::File::create(&next).map_err(error)?;
        file.write_all(STREAM).map_err(error)?;
        let mut file = Stream {
            file,
            bytes: STREAM.len() as u64,
        };
        file.append(&run.without_ticks())?;
        for tick in &run.ticks {
            file.append(tick)?;
        }
        std::fs::rename(&next, folder.join(RUN)).map_err(error)?;
        Ok(Self {
            file,
            root,
            ticks: run.ticks.len(),
        })
    }
}

impl Game {
    /// Go on where the program before this one ended, if the tool says that one did.
    pub(in crate::game) fn go_on(self) -> Result<std::result::Result<TestGame, Self>> {
        let Some(folder) = FOLDER.get() else {
            return Ok(Err(self));
        };
        let Ok(why) = std::fs::read(folder.join(WHY)) else {
            return Ok(Err(self));
        };
        // Whatever comes of it, a start after this one is an ordinary one.
        let _taken = std::fs::remove_file(folder.join(WHY));
        let why: Value =
            serde_json::from_slice(&why).map_err(|why| Error::invalid(WHY, why.to_string()))?;
        let run = Recording::read(folder.join(RUN))?;
        let last = run.0.ticks.last();
        let held = last.map_or(run.0.tool_hold, |tick| tick.tool_hold);
        let entry = self
            .description
            .rules_module
            .and_then(|module| module.entry);
        let entry = entry.ok_or_else(|| Error::invalid("session", "the game names no entry"))?;
        let again = crate::library::with_set(self.description.library_set, entry);
        let mut played = crate::fault::quietly(|| again.play_run(run))?;
        let handoff = played.take_code_handoff()?;
        let (mut game, _) = self.start_for_reload(handoff)?;
        game.screen.tool_hold = held;
        // One that drew when the program ended would end this one too.
        let drew = why["fault"]["frame_function"].as_str();
        let names = game.frames.iter().flatten().map(|function| function.name);
        game.screen.left_out = Some(names.filter(|name| drew == Some(name)).collect());
        game.screen.stopped = Some(Box::new(Stopped::before(why)));
        Ok(Ok(game))
    }
}
