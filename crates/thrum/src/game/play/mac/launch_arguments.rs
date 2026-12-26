//! Every argument that a game's own program takes. The tool passes them; `--help` lists them.

use thrum_app::arguments::{Argument, Stop};

use crate::Error;

/// What `--help` says after the list.
pub(super) const TOOL: &str = "`thrum run` builds the game and passes these for you. `thrum shot picture.png` draws a picture and \
opens no window. What follows a lone -- is left for the game's own code to read.";

macro_rules! arguments {
    ($($([$feature:literal])? $name:literal $value:literal: $says:literal;)+) => {
        pub(super) const ARGUMENTS: &[Argument] = &[$(
            $(#[cfg(feature = $feature)])?
            Argument { name: $name, value: $value, says: $says },
        )+];

        /// The arguments of the parts of the engine that a build can leave out, with the part.
        const PARTS: &[(&str, &str)] = &[$($(($name, $feature),)?)+];
    };
}

arguments! {
    "--thrum-scene" "<scene>": "Start in this scene, such as Room or 'Room(number: 3)'.";
    "--thrum-shot" "<file.png>": "Draw one picture there, 0.75 s into play. Opens no window.";
    "--thrum-shot-size" "<width>x<height>": "The size in pixels of what is drawn without a window.";
    "--thrum-shot-density" "<times>": "Pixels to a point of the interface in a shot, such as 2.";
    "--thrum-shot-witness" "<file.json>": "Say beside a shot what world it showed.";
    "--thrum-fixed" "<folder>": "Film into this folder on the world's own clock. Opens no window.";
    "--thrum-realtime" "<folder>": "Film into this folder on the wall's clock. Opens no window.";
    "--thrum-capture-plan" "<file.json>": "What a player presses and where the mouse goes, how long and at how many pictures a second. With --thrum-shot the last picture is kept.";
    "--thrum-record" "<file.run>": "Keep the run in this file.";
    "--thrum-replay" "<file.run>": "Play a kept run.";
    "--thrum-replay-start" "<tick>": "Start a kept run at this tick.";
    "--thrum-slot-directory" "<folder>": "Keep saves, settings and controls here.";
    "--thrum-costs" "<file.json>": "Record what each picture cost. Opens no window.";
    "--thrum-paired" "<name>": "Draw a picture whenever `thrum-bench pairs` asks, in turns with another build. Opens no window.";
    ["dev"] "--thrum-shader-edits" "<file>": "Draw with these edits of the engine's shaders, to time a trial that nobody has built.";
    ["multiplayer"] "--thrum-host" "<address>": "Host a match on this address, such as 127.0.0.1:0.";
    ["multiplayer"] "--thrum-join" "<ticket>": "Join a match.";
    ["sound"] "--thrum-sound" "<on|off>": "Whether the speakers play. Without it only a game in a window is heard.";
    ["sound"] "--thrum-listen" "<file.wav>": "Write what a player would hear, with what there is to say of it. Opens no window and plays nothing. Draws only what --thrum-shot or --thrum-fixed asks for.";
    ["sound"] "--thrum-listen-only" "<sound>": "With --thrum-listen, write this sound by itself, as loud as it is in the game.";
    ["sound"] "--thrum-sound-tap" "<file.wav>": "Write the mix there and play nothing.";
    ["sound"] "--thrum-sound-tap-seconds" "<seconds>": "How much of the mix to write.";
    "--thrum-entry-in" "<file>": "Enter the scene a stopped game was in.";
    "--thrum-entry-out" "<file>": "Keep the scene being played for the next start.";
    ["dev"] "--thrum-turn" "<file.run>": "Play a kept run's hands as a turn of this game, whatever its rules are.";
    ["dev"] "--thrum-dev-session" "<offscreen|mac-metal>": "Start paused for a tool.";
    ["dev"] "--thrum-dev-link" "<address>": "Answer the tools that listen there.";
    ["dev"] "--thrum-keep" "<folder>": "Keep the run and the rule that runs there, and go on from them after a crash.";
    ["dev"] "--thrum-check-candidate" "<receipt>": "Start without a device, check and end.";
    ["dev"] "--thrum-trace-content" "<file>": "Read the content records a run was kept with.";
    "--thrum-log" "<level>": "Print what the engine logs, such as warn or wgpu=info.";
    "--thrum-pad-script" "<file>": "Play a scripted pad.";
    "--thrum-pad-trace" "<file>": "Write what the pad gave.";
    ["ui"] "--thrum-window-interface-proof" "<file>": "Play a scripted interface in the window.";
    "--thrum-proof-window" "<folder>": "Film the window on request.";
    "--thrum-full-screen" "<seconds>": "Go to full screen, check the pictures for that long and end.";
    "--thrum-window-witness" "<file>": "Write what the window showed.";
    "--thrum-window-pointer-proof" "<file>": "Write what the window showed, with a moving pointer.";
}

/// Name the part of the engine that this build left out, where that is why an argument is unknown.
pub(super) fn left_out(stop: Stop) -> Stop {
    match stop {
        Stop::Refused { argument, cause } => {
            let part = PARTS.iter().find(|(name, _)| *name == argument);
            let known = ARGUMENTS.iter().any(|known| known.name == argument);
            let cause = match part.filter(|_| !known) {
                Some((_, feature)) => format!(
                    "this game is built without its {feature} feature, which takes that argument, so it was not started"
                ),
                None => cause,
            };
            Stop::Refused { argument, cause }
        }
        help @ Stop::Help(_) => help,
    }
}

/// What a wrong value of an argument is refused with: the argument as it was given, and why.
pub(super) fn wrong_value(flag: &str, value: &str, refused: &Error) -> Error {
    let takes = ARGUMENTS.iter().find(|argument| argument.name == flag);
    let takes = takes.map_or("", |argument| argument.value);
    Error::refused(
        refused.code(),
        format!("{flag} {value}"),
        refused.why(),
        format!("It takes {takes}. Correct it and start again."),
    )
}
