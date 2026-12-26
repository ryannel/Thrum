//! What each built-in tool takes. `tools/list` gives these shapes to a client, `arguments`
//! checks every call against them, and `thrum describe tools` prints them.

use serde_json::{Map, Value, json};

use crate::command_table::{McpEntry, Need};

/// An argument: its name, its shape and whether every call needs it.
type Field = (&'static str, Value, bool);

pub(crate) fn text(about: &str) -> Value {
    json!({"type": "string", "description": about})
}

pub(crate) fn choice(about: &str, allowed: &[&str]) -> Value {
    json!({"type": "string", "enum": allowed, "description": about})
}

pub(crate) fn flag(about: &str) -> Value {
    json!({"type": "boolean", "description": about})
}

/// A whole number from `least`, up to `most` where there is one.
pub(crate) fn whole(about: &str, least: u64, most: Option<u64>) -> Value {
    let mut shape = json!({"type": "integer", "minimum": least, "description": about});
    if let Some(most) = most {
        shape["maximum"] = most.into();
    }
    shape
}

fn texts(about: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": about})
}

/// Some of a few names.
fn choices(about: &str, allowed: &[&str]) -> Value {
    json!({"type": "array", "items": {"type": "string", "enum": allowed}, "description": about})
}

/// Two numbers, such as a place or a stick's push.
fn pair(about: &str) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": about})
}

fn anything(about: &str) -> Value {
    json!({"description": about})
}

pub(crate) fn object(about: &str, properties: &Value, required: &[&str]) -> Value {
    let mut shape = json!({"type": "object", "properties": properties,
        "additionalProperties": false, "description": about});
    if !required.is_empty() {
        shape["required"] = json!(required);
    }
    shape
}

/// Give a shape the value the tool takes when a call leaves the argument out.
trait WithDefault {
    fn with_default(self, value: &str) -> Self;
}

impl WithDefault for Value {
    fn with_default(mut self, value: &str) -> Self {
        self["default"] = value.into();
        self
    }
}

/// The seat actions that `experiment` and `takes` play.
pub(crate) fn actions(about: &str) -> Value {
    json!({"type": "array", "maxItems": 32, "description": about,
    "examples": [[{"map": "Pilot", "field": "steer", "edit": {"kind": "steer", "x": 1}, "at": 0, "ticks": 6}]],
    "items": {
    "type": "object", "required": ["map", "field", "edit"], "additionalProperties": false,
    "properties": {
        "at": {"type": "integer", "minimum": 0, "maximum": 119,
            "description": "When it starts, from 0."},
        "seat": {"type": "integer", "minimum": 0, "maximum": 255, "default": 0,
            "description": "The player's seat."},
        "map": text(MAP), "field": text(ACTION), "edit": edit(),
        "ticks": {"type": "integer", "minimum": 1, "maximum": 120,
            "description": "How long it lasts. Default 1."},
    }}})
}

/// What `experiment` and `takes` read beside each picture.
pub(crate) fn read(about: &str) -> Value {
    let mut shape = object(
        about,
        &json!({
            "resource": text("A resource name. Give this or `entity`."),
            "entity": text("An ID from `entities`."),
            "components": texts("With `entity`, which to read."),
            "field": texts(PATH),
        }),
        &[],
    );
    shape["examples"] = json!([{"resource": "Helm"}, {"entity": "7", "components": ["Health"], "field": ["points"]}]);
    shape
}

/// As `read`, for a list of them.
pub(crate) fn reads(about: &str) -> Value {
    json!({"type": "array", "maxItems": 8, "description": about, "items": read("One thing to read.")})
}

fn edit() -> Value {
    object(
        "The change.",
        &json!({
            "kind": choice("Press or hold a button, steer by x and y, or release either.",
                &["press", "hold", "release", "steer"]),
            "x": {"type": "number", "description": "From -1 to 1, a heading or yaw in turns, or the size of a zoom."},
            "y": {"type": "number", "description": "The second axis, or a pitch in turns."},
        }),
        &["kind"],
    )
}

const MAP: &str = "An action map from `catalog`.";
const ACTION: &str = "An action of that map.";
const PATH: &str = "The field's path, such as [\"position\", \"x\"].";
const ENTITY: &str = "An ID from `entities`.";
const SMALL: &str = "Half the size: a quarter of the tokens.";
const SIDE: &str = "Which version.";
const GPU: &str = "Time GPU passes. Default true.";

fn tool(
    name: &'static str,
    about: &'static str,
    fields: Vec<Field>,
    needs: &'static [Need],
) -> (&'static str, McpEntry) {
    let required: Vec<_> = fields.iter().filter(|row| row.2).map(|row| row.0).collect();
    let properties: Map<_, _> = fields
        .into_iter()
        .map(|(name, shape, _)| (name.to_owned(), shape))
        .collect();
    let mut schema =
        json!({"type": "object", "properties": properties, "additionalProperties": false});
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    (name, McpEntry::builtin(about, schema).with_needs(needs))
}

/// Every built-in tool, in the order `tools/list` gives them.
pub(crate) fn builtin_tools() -> Vec<(&'static str, McpEntry)> {
    let mut tools = session_tools();
    tools.extend(world_tools());
    tools.extend(change_tools());
    tools.extend(measure_tools());
    for (name, entry) in &mut tools {
        if ONE_SIDED.contains(name) {
            entry.input_schema["properties"]["side"] = choice(SIDE, &["a", "b"]);
        }
        entry.seldom = SELDOM.contains(name);
    }
    tools.push(more());
    tools
}

/// The tools that `more` calls. `takes` is a module's own, which says there that it is one.
const SELDOM: [&str; 12] = [
    "changes",
    "inspect",
    "takes",
    "minds",
    "figure",
    "frame_costs",
    "profile",
    "watch_entity",
    "events",
    "unsubscribe",
    "network",
    "scenes",
];

fn more() -> (&'static str, McpEntry) {
    tool(
        "more",
        "Call a tool left out of this list. changes lists, undoes and keeps what was set by hand. takes keeps, replays and compares turns. minds says what 3D people think, figure how they walk. frame_costs reads a picture's costs again. profile times every rule, watch_entity follows an entity, events gives their rows, unsubscribe ends them. network reads or worsens a match's link, inspect reads a model. scenes lists engine scenes.",
        vec![
            ("tool", choice("Which tool.", &SELDOM), true),
            (
                "arguments",
                json!({"type": "object", "additionalProperties": true, "description": "What it takes. Left out: a description of that."}),
                false,
            ),
        ],
        &[],
    )
}

/// The tools that look at, or change, one of two versions of a game.
const ONE_SIDED: [&str; 9] = [
    "status", "entities", "entity", "resource", "settings", "edit", "picture", "pixel", "log",
];

fn beside() -> Value {
    object(
        "A second version, to step with this one.",
        &json!({
            "set": {"type": "object", "additionalProperties": true, "description": "Other settings, by key."},
            "source": text("The game at a commit, such as HEAD."),
            "take": text("A take's ID or label, played by its own rules."),
        }),
        &[],
    )
}

fn inspect() -> (&'static str, McpEntry) {
    tool(
        "inspect",
        "Report on a model, rig or instance list. Default: the kinds of file. With clip or out, write where a model's joints and vertices are at a moment, as numbers.",
        vec![
            ("path", text("A file of the game."), false),
            (
                "picture",
                flag("Show it too. Not with clip, time or out."),
                false,
            ),
            (
                "clip",
                text(
                    "The clip to pose the model by. Without it, out has the model as its file rests.",
                ),
                false,
            ),
            (
                "time",
                json!({"type": "number", "minimum": 0, "description": "Seconds into the clip."}),
                false,
            ),
            (
                "out",
                text("The folder that pose.json, vertices.f32 and normals.f32 go to."),
                false,
            ),
        ],
        &[],
    )
}

fn watch() -> Value {
    json!({"type": "array", "maxItems": 4, "description": "With `beside`, what to compare: {\"resource\":\"Climb\"} or {\"component\":\"Hero\"}.",
        "items": {"type": "object", "additionalProperties": true}})
}

fn session_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "start",
            "Start this folder's game or engine scene, paused. `catalog` then gives a game's names, `settings` a scene's.",
            vec![
                (
                    "target",
                    choice(
                        "offscreen (default) opens no window. attach joins an open `thrum run` and keeps its pause.",
                        &["offscreen", "mac-metal", "chrome-webgpu", "attach"],
                    ),
                    false,
                ),
                (
                    "scene",
                    text("A scene to start in, as Rust writes it: `Room(number: 3)`."),
                    false,
                ),
                (
                    "folder",
                    text("An engine scene from `scenes`. Default: this folder."),
                    false,
                ),
                (
                    "options",
                    json!({"type": "object", "additionalProperties": true, "description": "An engine scene's THRUM_ launch options."}),
                    false,
                ),
                (
                    "record",
                    text("A file to record the session to. Mac targets only."),
                    false,
                ),
                (
                    "slots",
                    text(
                        "Folder for saves, `player` for the player's own. Default: a new one, gone after.",
                    ),
                    false,
                ),
                (
                    "sound",
                    flag("Play the sound aloud. Default: only in a window."),
                    false,
                ),
                (
                    "auto_reload",
                    flag("Make `time` step and `picture` wait for saved edits. Solo games only."),
                    false,
                ),
                (
                    "host",
                    flag("Host a match. The reply holds its ticket."),
                    false,
                ),
                ("join", text("A match's ticket to join with."), false),
                ("beside", beside(), false),
                (
                    "take",
                    text("A take's ID or label, for its own rules."),
                    false,
                ),
                (
                    "marker",
                    text("Stand at the tick this marker names."),
                    false,
                ),
                ("watch", watch(), false),
                (
                    "tools_url",
                    text("With attach, the address that it printed."),
                    false,
                ),
                (
                    "wait_ms",
                    whole("With attach, the longest wait.", 0, Some(120_000)),
                    false,
                ),
            ],
            &[],
        ),
        tool(
            "scenes",
            "List the engine scenes of this workspace, which `start` opens by folder.",
            vec![],
            &[],
        ),
        tool(
            "reload",
            "Bring saved code, content, shaders and art into the solo game. Says what was kept and each step's time.",
            vec![],
            &[],
        ),
        tool(
            "stop",
            "Stop the game, or leave one that was attached to.",
            vec![],
            &[],
        ),
        tool(
            "experiment",
            "Bring a save in, show the picture before and after and name the fields that differ. `frames` and `actions` play on from the paused tick, and it goes back. Send {} after each save. Solo games only.",
            vec![
                (
                    "frames",
                    json!({"type": "array", "minItems": 1, "maxItems": 12, "uniqueItems": true,
                    "items": {"type": "integer", "minimum": 0, "maximum": 120},
                    "description": "Tick offsets to picture, in order."}),
                    false,
                ),
                ("actions", actions("Input to play on the way."), false),
                (
                    "read",
                    read("One resource or entity to read beside each picture."),
                    false,
                ),
                ("label", text("A name for this result."), false),
                (
                    "pairs",
                    flag("Earlier pictures whole, or none. Default: the part that changed."),
                    false,
                ),
                ("small", flag(SMALL), false),
                ("pin", flag("Compare later results with this one."), false),
            ],
            &[],
        ),
        tool(
            "check",
            "Check the game's rules without running it. A failure lists files, lines and fixes.",
            vec![(
                "cook",
                flag("First cook new and changed assets and write their names into src/art.rs."),
                false,
            )],
            &[],
        ),
        inspect(),
        tool(
            "docs",
            "Look up a chapter, SDK item, error code, command or tool by name, or search for words.",
            vec![
                (
                    "name",
                    text(
                        "Such as `rules`, `Query`, `T0305`, `run` or `trace_input`. `chapter#section` opens one section.",
                    ),
                    false,
                ),
                (
                    "search",
                    text("Words to look for when the name is unknown."),
                    false,
                ),
                (
                    "full",
                    flag("With a chapter's name, return the whole chapter."),
                    false,
                ),
            ],
            &[],
        ),
        tool(
            "describe",
            "Whether a game can do something: any words as name, such as split screen, get yes with code, or no with what there is instead. With a section, one entry. Default: the index.",
            vec![
                (
                    "section",
                    choice("The section to read.", crate::describe::SECTIONS),
                    false,
                ),
                (
                    "name",
                    text("A question, or the section's entry to read."),
                    false,
                ),
            ],
            &[],
        ),
    ]
}

fn world_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "status",
            "The tick, scene, phase, pause state, what this game supports, and `sound`: what plays, the loops near, what was not heard and why.",
            vec![],
            &[],
        ),
        tool(
            "catalog",
            "The game's names: scenes, phases, prefabs, components with counts and fields, actions with their edits, settings with ranges.",
            vec![
                (
                    "section",
                    choice(
                        "Return one section.",
                        &[
                            "scenes",
                            "prefabs",
                            "components",
                            "resources",
                            "actions",
                            "settings",
                        ],
                    ),
                    false,
                ),
                (
                    "name",
                    text("With a section, the one entry to read."),
                    false,
                ),
            ],
            &[],
        ),
        tool(
            "entities",
            "List entities of a prefab or with a component. Each row names all its components.",
            vec![
                (
                    "group",
                    object(
                        "Which entities.",
                        &json!({
                            "by": choice("unassigned means entities that no prefab made.", &["prefab", "component", "unassigned"]),
                            "name": text("The prefab or component name. `unassigned` takes none."),
                        }),
                        &["by"],
                    ),
                    true,
                ),
                (
                    "has",
                    text("Keep only entities with this component too."),
                    false,
                ),
                (
                    "components",
                    texts("Components to read. Default: none."),
                    false,
                ),
                ("limit", whole("The most rows.", 0, None), true),
            ],
            &[
                Need {
                    field: "group.by",
                    value: "prefab",
                    needs: &["name"],
                },
                Need {
                    field: "group.by",
                    value: "component",
                    needs: &["name"],
                },
            ],
        ),
        tool(
            "entity",
            "Read one entity.",
            vec![
                ("entity", text(ENTITY), true),
                (
                    "components",
                    texts("Components to read. Default: all."),
                    false,
                ),
                (
                    "field",
                    texts("With one component, the field to read, from the outside in."),
                    false,
                ),
            ],
            &[],
        ),
        tool(
            "minds",
            "What a 3D game's characters have in mind, in words: their orders and the lines that gave them, how it goes, whom they know and why they don't see the others.",
            vec![(
                "entity",
                text("One entity's ID. Default: everybody."),
                false,
            )],
            &[],
        ),
        tool(
            "figure",
            "What the last picture had each Figure doing: its clip, and how far each planted foot slid or hung in the air. worst adds the worst steps of the last eight seconds, each with its tick.",
            vec![
                ("entity", text("An entity's ID. Default: all."), false),
                (
                    "worst",
                    whole("How many of the worst steps.", 0, Some(50)),
                    false,
                ),
            ],
            &[],
        ),
        tool(
            "resource",
            "Read one resource.",
            vec![
                ("name", text("A resource from `catalog`."), true),
                ("field", texts(PATH), false),
            ],
            &[],
        ),
        tool(
            "settings",
            "List the settings with ranges and owners, a 3D scene's under `scene`, or set one. A value outside its range moves to its end.",
            vec![
                (
                    "operation",
                    choice("Default list. set needs key and value.", &["list", "set"]),
                    false,
                ),
                (
                    "key",
                    text("A setting's key, such as `feel.run_speed`."),
                    false,
                ),
                (
                    "value",
                    json!({"type": ["number", "boolean", "string"], "description": "The new value, in the units the list shows."}),
                    false,
                ),
            ],
            &[Need {
                field: "operation",
                value: "set",
                needs: &["key", "value"],
            }],
        ),
    ]
}

fn time_tool() -> (&'static str, McpEntry) {
    tool(
        "time",
        "Pause, resume, step, or go to any tick of the last minutes. A paused solo game can mark a tick and rewind to it, until a reload.",
        vec![
            (
                "operation",
                choice(
                    "After go, step plays what happened then. take_over forgets it.",
                    &[
                        "pause",
                        "resume",
                        "step",
                        "go",
                        "take_over",
                        "mark",
                        "rewind",
                    ],
                ),
                true,
            ),
            (
                "ticks",
                whole("With step, how many ticks.", 1, Some(120)),
                false,
            ),
            ("tick", whole("With go, where to stand.", 0, None), false),
            (
                "mark",
                text("With rewind, the mark. Default: the last."),
                false,
            ),
        ],
        &[
            Need {
                field: "operation",
                value: "step",
                needs: &["ticks"],
            },
            Need {
                field: "operation",
                value: "go",
                needs: &["tick"],
            },
        ],
    )
}

fn change_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "screen",
            "Play as a player does, through the game's own menus, bindings and pauses. Gives the screen's texts and controls. Without arguments it only reads.",
            vec![
                ("click", text("A button's label."), false),
                (
                    "choose",
                    text(
                        "A control's `key`, or its label and a value: Music volume=40%, Your name=Ada.",
                    ),
                    false,
                ),
                (
                    "key",
                    texts("Keys to press together: W, Escape, Up, MouseLeft."),
                    false,
                ),
                (
                    "pad",
                    texts("Pad buttons to press together: SOUTH, START, DPAD_UP."),
                    false,
                ),
                (
                    "with_pad",
                    whole("Which pad, where several play at one screen.", 1, Some(4)),
                    false,
                ),
                (
                    "left_stick",
                    pair("The pad's left stick, right and up, -1 to 1."),
                    false,
                ),
                ("right_stick", pair("Its right stick."), false),
                (
                    "triggers",
                    pair("Its left and right trigger, 0 to 1."),
                    false,
                ),
                (
                    "pointer",
                    pair("Where to put the pointer, in picture pixels."),
                    false,
                ),
                (
                    "ticks",
                    whole("How long to hold it. Default 1.", 0, Some(120)),
                    false,
                ),
                ("picture", flag("Add a picture of it."), false),
            ],
            &[],
        ),
        tool(
            "input",
            "Queue a player's input for the next tick. A closed map, such as play under a menu, ignores it.",
            vec![
                (
                    "seat",
                    whole("The player's seat, from 0.", 0, Some(255)),
                    true,
                ),
                ("map", text(MAP), true),
                ("field", text(ACTION), true),
                ("edit", edit(), true),
                (
                    "ticks",
                    whole(
                        "Ticks a hold or steer lasts; 1 for a press. Needed while paused. Else held until release.",
                        1,
                        Some(120),
                    ),
                    false,
                ),
            ],
            &[Need {
                field: "edit.kind",
                value: "steer",
                needs: &["x"],
            }],
        ),
        time_tool(),
        tool(
            "edit",
            "Change the world: a component's or resource's field, or spawn or despawn an entity.",
            vec![
                (
                    "operation",
                    choice(
                        "component needs entity, name, field and value, resource all but entity, spawn prefab and despawn entity.",
                        &["component", "resource", "spawn", "despawn"],
                    ),
                    true,
                ),
                ("entity", text(ENTITY), false),
                ("prefab", text("A prefab from `catalog`."), false),
                ("name", text("The component or resource name."), false),
                (
                    "field",
                    texts("The field to change, from the outside in. [] replaces the whole value."),
                    false,
                ),
                (
                    "value",
                    anything("The new value, shaped as in `catalog`."),
                    false,
                ),
            ],
            &[
                Need {
                    field: "operation",
                    value: "component",
                    needs: &["entity", "name", "field", "value"],
                },
                Need {
                    field: "operation",
                    value: "resource",
                    needs: &["name", "field", "value"],
                },
                Need {
                    field: "operation",
                    value: "spawn",
                    needs: &["prefab"],
                },
                Need {
                    field: "operation",
                    value: "despawn",
                    needs: &["entity"],
                },
            ],
        ),
        tool(
            "network",
            "Read a match's live link figures, or set the conditions it plays under.",
            vec![
                ("operation", choice("Default get.", &["get", "set"]), false),
                (
                    "delay_ms",
                    whole("Added delay each way.", 0, Some(120_000)),
                    false,
                ),
                (
                    "jitter_ms",
                    whole(
                        "Variation in that delay, no more than delay_ms.",
                        0,
                        Some(120_000),
                    ),
                    false,
                ),
                (
                    "loss_ppm",
                    whole("Packets lost in a million.", 0, Some(1_000_000)),
                    false,
                ),
                (
                    "seat",
                    whole("One player's link. Default: every link.", 0, Some(255)),
                    false,
                ),
            ],
            &[],
        ),
    ]
}

fn measure_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "trace_input",
            "Explain one tick: its input, each rule that ran or why it did not, what it matched and changed, and what was drawn. With ticks, only a live game's controls and changes.",
            vec![
                ("tick", whole("Which tick.", 1, None), true),
                ("ticks", whole("How many live ticks.", 1, Some(120)), false),
                ("recording", text("A .thrum-rec file. Default: the running game."), false),
                ("input", text("Try an input there: key:Space, pad:South, click:420,260 or touch:180,640."), false),
                ("pictures", flag("Add pictures from before and after the tick."), false),
                ("x", whole("With y, add what this pixel is.", 0, None), false),
                ("y", whole("Pixels from the top.", 0, None), false),
                ("costs", flag("Add the frame's costs."), false),
                ("width", whole("Pixels. Default 960.", 1, Some(16384)), false),
                ("height", whole("Pixels. Default 540.", 1, Some(16384)), false),
                ("target", choice("Default: as the running game.",
                    &["offscreen", "mac-metal", "chrome-webgpu"]), false),
            ],
            &[],
        ),
        tool(
            "picture",
            "Picture what the game shows.",
            vec![
                ("step", whole("First step a paused solo game this many ticks.", 0, Some(120)), false),
                ("show", choices("Draw characters' minds, or joints and wheels, over a 3D game.", &["minds", "physics"]), false),
                ("small", flag(SMALL), false),
                ("size", pair("Pixels across and down from now on. Offscreen only."), false),
                ("costs", flag("Add this frame's costs."), false),
                ("gpu", flag(GPU), false),
            ],
            &[],
        ),
        tool(
            "listen",
            "What a player hears, in words, a picture and a WAV: what clips, hides or goes unheard.",
            vec![
                ("ticks", whole("First step a paused solo game this many.", 0, Some(7200)), false),
                ("seconds", json!({"type": "number", "description": "Tell of so many."}), false),
                ("all", flag("Tell of every play."), false),
                ("only", text("A sound to hear alone."), false),
            ],
            &[],
        ),
        tool(
            "frame_costs",
            "What one pictured frame cost: the times of rules, host and GPU passes, what was drawn or culled, what the renderer chose and why, and memory by owner.",
            vec![
                ("operation", choice("read gives one picture's report. start keeps costs for later pictures. stop ends that.",
                    &["read", "start", "stop"]).with_default("read"), false),
                ("session", whole("The picture's `session`.", 0, None), false),
                ("submission", whole("The picture's `submission`.", 0, None), false),
                ("gpu", flag(GPU), false),
                ("wait_ms", whole("With read, the wait for the report. Default 2000.", 0, Some(10_000)), false),
            ],
            &[Need { field: "operation", value: "read", needs: &["session", "submission"] }],
        ),
        tool(
            "pixel",
            "What a pixel is: entity, prefab, asset, mesh, the Rust line that made it, what is behind it, its lamps. Without x and y, what the person points at.",
            vec![
                ("x", whole("Pixels from the left.", 0, None), false),
                ("y", whole("Pixels from the top.", 0, None), false),
                ("parts", flag("In a paused 3D game off screen: false adds its light, exposure and depth, true also each part of the look, in half a minute."), false),
                ("show", flag("Mark it in the person's window."), false),
                ("entity", text("Mark this entity instead."), false),
            ],
            &[],
        ),
        tool(
            "profile",
            "Time every rule and frame pass. The rows arrive in `events`.",
            vec![
                ("operation", choice("start replies with a subscription. stop needs it.", &["start", "stop"]), true),
                ("subscription", whole("The `id` that start replied with.", 0, None), false),
            ],
            &[Need { field: "operation", value: "stop", needs: &["subscription"] }],
        ),
        tool(
            "changes",
            "What a person or an agent set by hand in the running game: from what to what, by whom, and where the source says it.",
            vec![
                (
                    "operation",
                    choice(
                        "undo takes one back, and keep writes it into the source. Both need change.",
                        &["list", "undo", "keep"],
                    )
                    .with_default("list"),
                    false,
                ),
                (
                    "change",
                    whole("Its number in the list. Every new value has another.", 1, None),
                    false,
                ),
            ],
            &[
                Need {
                    field: "operation",
                    value: "undo",
                    needs: &["change"],
                },
                Need {
                    field: "operation",
                    value: "keep",
                    needs: &["change"],
                },
            ],
        ),
        tool(
            "watch_entity",
            "Follow one entity. A row arrives in `events` at every committed tick.",
            vec![
                ("entity", text(ENTITY), true),
                ("components", texts("Component names to follow."), false),
                ("field", texts(PATH), false),
            ],
            &[],
        ),
        tool(
            "unsubscribe",
            "End a profile or watch.",
            vec![("subscription", whole("The `id` that started it replied with.", 0, None), true)],
            &[],
        ),
        tool(
            "events",
            "Take the rows that profiles and watches have sent.",
            vec![("wait_ms", whole("Wait this long for the first row. Default 0.", 0, Some(3000)), false)],
            &[],
        ),
        tool(
            "log",
            "What went wrong, and what the code said since the last call.",
            vec![(
                "about",
                text("Search all that was said: a rule, an entity's ID or words."),
                false,
            )],
            &[],
        ),
    ]
}
