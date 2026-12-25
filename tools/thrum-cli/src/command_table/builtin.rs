//! The commands that `thrum` itself brings: what each is for, its flags and its usage lines.

use super::{BuiltinCli, CliEntry, FORMAT, Flag, PROOF_FLAGS};

const SCENE: Flag = Flag::taking(
    "--scene",
    "<name>",
    "Start in this scene, such as Room or 'Room(number: 3)'",
);
const RECORD: Flag = Flag::taking("--record", "<file>", "Record the session to a file");
const REPLAY: Flag = Flag::taking("--replay", "<file>", "Play a recording");
const LOG: Flag = Flag::taking(
    "--log",
    "<level>",
    "Print what the engine logs, such as warn or wgpu=info",
);
const SLOTS: Flag = Flag::taking(
    "--slot-directory",
    "<folder>",
    "Keep saves and local settings in this folder",
);

/// Every built-in command by name, in the order the command table lists them.
pub(super) fn commands() -> Vec<(&'static str, CliEntry)> {
    let mut commands = play_commands();
    commands.extend(make_commands());
    commands.extend(ask_commands());
    commands.push(crate::cloth::command());
    commands.push(crate::figure::command());
    commands.push(crate::get::command());
    commands.push(crate::editor::command());
    commands.push(crate::view::command());
    commands.push(crate::listen::command());
    commands
}

fn play_commands() -> Vec<(&'static str, CliEntry)> {
    vec![
        (
            "new",
            CliEntry::builtin(
                BuiltinCli::New,
                "Make a new game in a folder from a template.",
                const {
                    &[
                        Flag::taking(
                            "--template",
                            "2d|platformer|top-down|3d|3d-empty|first-person|stealth|multiplayer",
                            "What to start from (default 2d)",
                        ),
                        FORMAT,
                    ]
                },
                &[],
                &[(
                    0,
                    "thrum new <folder> [--template 2d|platformer|top-down|3d|3d-empty|first-person|stealth|multiplayer]",
                )],
            ),
        ),
        (
            "run",
            CliEntry::builtin(
                BuiltinCli::Run,
                "Build and play the game in this folder, and bring in each save. Runs until the game closes.",
                const {
                    &[
                        Flag::new("--mac", "Play in a Mac window (default)"),
                        Flag::new("--web", "Play in Chrome with WebGPU"),
                        Flag::new("--ios", "Play in the iPhone simulator"),
                        Flag::new(
                            "--offscreen",
                            "Run without a window, for an agent or the tools page",
                        ),
                        SCENE,
                        RECORD,
                        REPLAY,
                        LOG,
                        Flag::taking(
                            "--replay-start",
                            "<tick>",
                            "With --replay, start at this tick",
                        ),
                        Flag::new("--host", "Host a match and print its ticket"),
                        Flag::taking("--bind", "<address:port>", "Host a match at this address"),
                        Flag::taking("--join", "<ticket|code|link>", "Join a match"),
                        SLOTS,
                        Flag::taking("--pad-script", "<file>", "Play a scripted controller"),
                        Flag::taking("--pad-trace", "<file>", "Record what the controller read"),
                    ]
                },
                PROOF_FLAGS,
                &[
                    (
                        1,
                        "thrum run [--mac|--web|--ios] [--scene <name>] [--record <file>|--replay <file>]",
                    ),
                    (2, "thrum run --offscreen [--scene <name>]"),
                    (4, "thrum run [--mac|--web] [--host|--join <ticket>]"),
                    (5, "thrum run --ios --join <invite link|code|ticket>"),
                ],
            ),
        ),
        (
            "serve",
            CliEntry::builtin(
                BuiltinCli::Serve,
                "Host a match without a window. Runs until the match ends.",
                const {
                    &[
                        Flag::taking("--port", "<port>", "Listen on this local port"),
                        Flag::taking("--bind", "<address:port>", "Listen at this address"),
                        SLOTS,
                        LOG,
                        Flag::taking("--match-trace", "<file>", "Record what the match did"),
                    ]
                },
                PROOF_FLAGS,
                &[(3, "thrum serve [--port <port>|--bind <address>]")],
            ),
        ),
    ]
}

fn make_commands() -> Vec<(&'static str, CliEntry)> {
    vec![
        (
            "check",
            CliEntry::builtin(
                BuiltinCli::Check,
                "Check the game's rules and art without running it.",
                const {
                    &[
                        Flag::new(
                            "--cook",
                            "First cook new and changed assets and write their names into src/art.rs",
                        ),
                        FORMAT,
                    ]
                },
                &[],
                &[(6, "thrum check [--cook] [--message-format text|json]")],
            ),
        ),
        (
            "inspect",
            CliEntry::builtin(
                BuiltinCli::Inspect,
                "Report on one model, animation rig or instance list, or on the file kinds the cooker reads, or write where a model's joints and vertices are at a moment.",
                const {
                    &[
                        Flag::taking(
                            "--clip",
                            "<name>",
                            "Write the model as this clip has it (default: as its file rests)",
                        ),
                        Flag::taking(
                            "--time",
                            "<seconds>",
                            "The moment of the clip (default 0, its start)",
                        ),
                        Flag::taking(
                            "--out",
                            "<folder>",
                            "Where pose.json, vertices.f32 and normals.f32 go (default: <model>.pose here, or in target/view of a game)",
                        ),
                        FORMAT,
                    ]
                },
                &[],
                &[
                    (13, "thrum inspect [<file>] [--message-format text|json]"),
                    (
                        13,
                        "thrum inspect <model.glb|model.gltf> [--clip <name> [--time <seconds>]] [--out <folder>]",
                    ),
                ],
            ),
        ),
        (
            "shot",
            CliEntry::builtin(
                BuiltinCli::Shot,
                "Write one picture of the game to a PNG file, or film what a player does.",
                const {
                    &[
                        Flag::taking(
                            "--size",
                            "<width>x<height>",
                            "The picture's size in pixels (default 960x540)",
                        ),
                        Flag::taking(
                            "--density",
                            "<times>",
                            "The display's pixels to a point, such as 3 for a phone (default 1)",
                        ),
                        Flag::taking(
                            "--plan",
                            "<file.json>",
                            "Play this first: keys, mouse buttons and movement at moments in seconds. A <file.png> is then the last picture, and a <folder> keeps them all as a film",
                        ),
                        SCENE,
                        RECORD,
                        REPLAY,
                        LOG,
                        FORMAT,
                    ]
                },
                PROOF_FLAGS,
                &[(
                    8,
                    "thrum shot <file.png|folder> [--plan <file.json>] [--size <width>x<height>] [--density <times>] [--scene <name>|--replay <file>]",
                )],
            ),
        ),
        (
            "export",
            CliEntry::builtin(
                BuiltinCli::Export,
                "Build the game for players.",
                const {
                    &[
                        Flag::new("--mac", "An app for the Mac"),
                        Flag::new("--web", "A folder that any static host serves"),
                        Flag::new("--ios", "An Xcode project for the iPhone"),
                        Flag::new("--server", "A match host for Linux"),
                        Flag::taking(
                            "--out",
                            "<folder>",
                            "Where to write it (default target/export)",
                        ),
                        FORMAT,
                    ]
                },
                &[],
                &[(
                    7,
                    "thrum export --mac|--web|--ios|--server [--out <folder>]",
                )],
            ),
        ),
        (
            "trace",
            CliEntry::builtin(
                BuiltinCli::Trace,
                "Explain one tick: the input, each rule that ran or why it did not, what its queries matched, and what changed.",
                const {
                    &[
                        Flag::new("--live", "Trace the game that `thrum run` has open here"),
                        Flag::taking("--tick", "<tick>", "The committed tick to explain"),
                        Flag::taking(
                            "--input",
                            "<spec>",
                            "Try one input there: key:Space, pad:South, click:420,260 or touch:180,640",
                        ),
                        Flag::taking(
                            "--pictures",
                            "<folder>",
                            "Write pictures from before and after",
                        ),
                        Flag::new("--costs", "Add the frame's costs"),
                        Flag::new("--web", "Replay in Chrome with WebGPU"),
                        Flag::taking("--width", "<pixels>", "The replay's width (default 960)"),
                        Flag::taking("--height", "<pixels>", "The replay's height (default 540)"),
                        FORMAT,
                    ]
                },
                &[],
                &[(
                    9,
                    "thrum trace <recording>|--live --tick <T> [--input <spec>] [--pictures <dir>] [--costs] [--web] [--width <pixels> --height <pixels>] [--message-format=json]",
                )],
            ),
        ),
    ]
}

fn ask_commands() -> Vec<(&'static str, CliEntry)> {
    vec![
        (
            "tools",
            CliEntry::builtin(
                BuiltinCli::Tools,
                "Open the tools page of the game that `thrum run` has open here.",
                &[FORMAT],
                &[],
                &[(10, "thrum tools")],
            ),
        ),
        (
            "mcp",
            CliEntry::builtin(
                BuiltinCli::Mcp,
                "Serve an agent over standard input and output, with the tools that `thrum describe tools` lists. Runs until the client closes.",
                &[],
                &[],
                &[(11, "thrum mcp")],
            ),
        ),
        (
            "docs",
            CliEntry::builtin(
                BuiltinCli::Docs,
                "Look up a chapter, SDK item, error code, command or tool in this SDK's book, or search it.",
                const {
                    &[
                        Flag::taking("--search", "<words>", "List the closest headings and names"),
                        Flag::new(
                            "--full",
                            "Print a whole chapter, or without a name the whole book",
                        ),
                        FORMAT,
                    ]
                },
                &[],
                &[(12, "thrum docs [<name>|--search <words>] [--full]")],
            ),
        ),
        (
            "describe",
            CliEntry::builtin(
                BuiltinCli::Describe,
                "Say whether a game can do something, in any words, or list this Thrum's capabilities, commands, tools, errors and settings.",
                &[FORMAT],
                &[],
                &[(
                    14,
                    "thrum describe [capabilities [<words>]|commands|tools|errors|settings [<name>]]",
                )],
            ),
        ),
        (
            "help",
            CliEntry::builtin(
                BuiltinCli::Help,
                "List every command, or describe one.",
                &[FORMAT],
                &[],
                &[(15, "thrum help [<command>]")],
            ),
        ),
    ]
}
