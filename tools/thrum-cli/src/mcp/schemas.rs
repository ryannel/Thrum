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

fn anything(about: &str) -> Value {
    json!({"description": about})
}

pub(crate) fn object(about: &str, properties: &Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required,
        "additionalProperties": false, "description": about})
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
    json!({"type": "array", "maxItems": 32, "description": about, "items": {
    "type": "object", "required": ["map", "field", "edit"], "additionalProperties": false,
    "properties": {
        "at": {"type": "integer", "minimum": 0, "maximum": 119, "default": 0,
            "description": "The tick it starts before, counted from the start."},
        "seat": {"type": "integer", "minimum": 0, "maximum": 255, "default": 0,
            "description": "The player's seat."},
        "map": text(MAP), "field": text(ACTION), "edit": edit(),
        "ticks": {"type": "integer", "minimum": 1, "maximum": 120,
            "description": "How long a hold or steer lasts. Default 1."},
    }}})
}

/// What `experiment` and `takes` read beside each picture.
pub(crate) fn read(about: &str) -> Value {
    object(
        about,
        &json!({
            "resource": text("A resource name. Give this or `entity`."),
            "entity": text("A stable entity ID from `entities`."),
            "components": texts("With `entity`, the components to read."),
            "field": texts(PATH),
        }),
        &[],
    )
}

/// As `read`, for one thing or a list of them.
pub(crate) fn reads(about: &str) -> Value {
    let mut shape = read(about);
    shape["type"] = json!(["object", "array"]);
    shape["items"] = read("One thing to read.");
    shape["maxItems"] = 8.into();
    shape
}

fn edit() -> Value {
    object(
        "The change to the action.",
        &json!({
            "kind": choice("Buttons press, hold and release. Axes, sticks, headings and aims steer and release.",
                &["press", "hold", "release", "steer"]),
            "x": {"type": "number", "description": "With steer, the axis from -1 to 1, or a heading or an aim's yaw in turns."},
            "y": {"type": "number", "description": "With steer, a stick's second axis, or an aim's pitch in turns."},
        }),
        &["kind"],
    )
}

const MAP: &str = "An action map from `catalog`.";
const ACTION: &str = "An action of that map.";
const PATH: &str = "Field names from the outside in, such as [\"position\", \"x\"].";
const COMPONENTS: &str = "Component names to read. Default: none for `entities`, all for `entity`.";
const ENTITY: &str = "A stable entity ID from `entities`.";
const GPU: &str = "Time the GPU passes too. Default true.";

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
    let schema = json!({"type": "object", "properties": properties, "required": required,
        "additionalProperties": false});
    (name, McpEntry::builtin(about, schema).with_needs(needs))
}

/// Every built-in tool, in the order `tools/list` gives them.
pub(crate) fn builtin_tools() -> Vec<(&'static str, McpEntry)> {
    let mut tools = session_tools();
    tools.extend(world_tools());
    tools.extend(change_tools());
    tools.extend(measure_tools());
    tools
}

fn session_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "start",
            "Start this folder's game or engine scene, paused. Then read a game's `catalog` for its names, or a scene's `settings`.",
            vec![
                (
                    "target",
                    choice(
                        "Where it runs. offscreen (default) opens no window. attach joins a `thrum run` that is already open and keeps its pause.",
                        &["offscreen", "mac-metal", "chrome-webgpu", "attach"],
                    ),
                    false,
                ),
                (
                    "scene",
                    text(
                        "A scene to start in, as the game's Rust writes it: `Room` or `Room(number: 3)`.",
                    ),
                    false,
                ),
                (
                    "folder",
                    text(
                        "An engine scene of this workspace, as `scenes` lists it, such as examples/water. Default: this folder.",
                    ),
                    false,
                ),
                (
                    "options",
                    json!({"type": "object", "additionalProperties": true, "description": "An engine scene's launch options, by the THRUM_ names in its README, such as {\"THRUM_WATER_WALK\": \"reef\"}. What it can change while it runs is in `settings`."}),
                    false,
                ),
                (
                    "record",
                    text("A file to record the session to. Mac targets only."),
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
                (
                    "tools_url",
                    text(
                        "With attach, the tools address that `thrum run` printed. Default: find this folder's game.",
                    ),
                    false,
                ),
                (
                    "wait_ms",
                    whole(
                        "With attach, how long to wait for the game to appear.",
                        0,
                        Some(120_000),
                    ),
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
            "Bring saved Rust, content, shader and art edits into the running solo game. Reports what was kept, the tick and each step's time.",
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
            "Bring in saved edits, play timed input from the paused tick, picture it, then return to where it began. Send {} after each save to repeat the last one and compare. Solo games only.",
            vec![
                (
                    "frames",
                    json!({"type": "array", "minItems": 1, "maxItems": 12, "uniqueItems": true,
                    "items": {"type": "integer", "minimum": 0, "maximum": 120},
                    "description": "Tick offsets to picture, in order. [0] pictures the paused tick."}),
                    false,
                ),
                ("actions", actions("Input to play on the way."), false),
                (
                    "read",
                    read("One resource or entity to read beside each picture."),
                    false,
                ),
                (
                    "label",
                    text("A name for this result, up to 128 bytes."),
                    false,
                ),
                (
                    "pairs",
                    flag("Return the compared result's pictures too."),
                    false,
                ),
                ("pin", flag("Compare later results with this one."), false),
            ],
            &[],
        ),
        tool(
            "check",
            "Check the game's rules without running it. A failure lists findings with files, lines and fixes.",
            vec![],
            &[],
        ),
        tool(
            "inspect",
            "Report on one model, animation rig or instance list, or on the file kinds the cooker reads.",
            vec![(
                "path",
                text(
                    "A file, relative to the game folder. Without it, the kinds the cooker reads.",
                ),
                false,
            )],
            &[],
        ),
        tool(
            "docs",
            "Look up a chapter, SDK item, error code, command or tool by name, or search for words. Answers stay under 4 KB.",
            vec![
                (
                    "name",
                    text(
                        "Such as `rules`, `Query`, `Sprite::named`, `T0305`, `run` or `trace_input`. `chapter#section` opens one section.",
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
            "What this Thrum offers: capabilities and whether a game can reach them, commands, tools, errors and settings. Without arguments, the index.",
            vec![
                (
                    "section",
                    choice("The section to read.", crate::describe::SECTIONS),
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
    ]
}

fn world_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "status",
            "The committed tick, scene, phase, pause state, sound and what this game supports. `sound` has whether a device plays the mix, the music, the loops near and sounding, and how many plays were not heard and why.",
            vec![],
            &[],
        ),
        tool(
            "catalog",
            "The running game's own names: scenes and phases, prefabs and components with entity counts, component and resource fields with types, actions with the edits they take, and settings with ranges.",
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
            "List entities of a prefab or with a component. Each row names every component the entity has.",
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
                ("components", texts(COMPONENTS), false),
                ("limit", whole("The most rows to return.", 0, None), true),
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
                ("components", texts(COMPONENTS), false),
                (
                    "field",
                    texts("With one component, the field to read, from the outside in."),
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
            "List the game's settings with their ranges and owners, or set one. A value outside the range is moved to its end, and the reply gives what was stored.",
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

fn change_tools() -> Vec<(&'static str, McpEntry)> {
    vec![
        tool(
            "input",
            "Queue one player's input for the next tick. A map whose context is not open, such as play under a menu, ignores it.",
            vec![
                (
                    "seat",
                    whole("The player's seat. The first is 0.", 0, Some(255)),
                    true,
                ),
                ("map", text(MAP), true),
                ("field", text(ACTION), true),
                ("edit", edit(), true),
                (
                    "ticks",
                    whole(
                        "How many ticks a hold or steer lasts, or 1 for a press. Needed while the game is paused. In a running game, a hold or steer without it lasts until release.",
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
        tool(
            "time",
            "Pause, resume or step the game. In a paused solo game, mark a tick and rewind to it. A reload drops the mark.",
            vec![
                (
                    "operation",
                    choice(
                        "step needs ticks.",
                        &["pause", "resume", "step", "mark", "rewind"],
                    ),
                    true,
                ),
                (
                    "ticks",
                    whole("With step, how many ticks.", 1, Some(120)),
                    false,
                ),
                (
                    "mark",
                    text("With rewind, the mark to return to. Default: the last one."),
                    false,
                ),
            ],
            &[Need {
                field: "operation",
                value: "step",
                needs: &["ticks"],
            }],
        ),
        tool(
            "edit",
            "Change the world: a component's or resource's field, or spawn or despawn an entity.",
            vec![
                (
                    "operation",
                    choice(
                        "component needs entity, name, field and value. resource needs name, field and value. spawn needs prefab. despawn needs entity.",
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
                    anything("The new value, in the shape that `catalog` shows for the field."),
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
            "Explain one committed tick: the input that arrived, each rule that ran or why it did not, what its queries matched, what it changed, and what the screen then drew. With ticks, a range of a live game's controls and changes instead.",
            vec![
                ("tick", whole("The committed tick to explain.", 1, None), true),
                ("ticks", whole("Return this many ticks of controls, changes and digests from the live game.", 1, Some(120)), false),
                ("recording", text("A .thrum-rec file. Default: the running game."), false),
                ("input", text("Try one input at that tick: key:Space, pad:South, click:420,260 or touch:180,640."), false),
                ("pictures", flag("Add pictures from before and after the tick."), false),
                ("costs", flag("Add the frame's costs."), false),
                ("width", whole("The replay's width in pixels. Default 960.", 1, Some(16384)), false),
                ("height", whole("The replay's height in pixels. Default 540.", 1, Some(16384)), false),
                ("target", choice("Where the replay runs. Default: as the running game.",
                    &["offscreen", "mac-metal", "chrome-webgpu"]), false),
            ],
            &[],
        ),
        tool(
            "picture",
            "Picture what the game shows, with the ticks it was drawn from.",
            vec![
                ("step", whole("First step a paused solo game this many ticks.", 0, Some(120)), false),
                ("costs", flag("Add this frame's costs."), false),
                ("gpu", flag(GPU), false),
            ],
            &[],
        ),
        tool(
            "frame_costs",
            "What one pictured frame cost: rule and host times and GPU passes, then sprites and sheet memory in 2D. In 3D, time by system, what culling kept, what the renderer chose and why, and memory by owner.",
            vec![
                ("operation", choice("read (default) returns one picture's report and needs session and submission. start keeps costs for later pictures. stop ends that.",
                    &["read", "start", "stop"]).with_default("read"), false),
                ("session", whole("The picture's `session`.", 0, None), false),
                ("submission", whole("The picture's `submission`.", 0, None), false),
                ("gpu", flag(GPU), false),
                ("wait_ms", whole("With read, how long to wait for the report. Default 2000.", 0, Some(10_000)), false),
            ],
            &[Need { field: "operation", value: "read", needs: &["session", "submission"] }],
        ),
        tool(
            "pixel",
            "Why one pixel of a 3D picture looks as it does: its colour, the light behind it, exposure, depth and world position, and what it becomes without shadows, bounced light, reflections and each other part. The clock is held, and the parts can take half a minute.",
            vec![
                ("x", whole("Pixels from the left of the picture.", 0, Some(16_383)), true),
                ("y", whole("Pixels from its top.", 0, Some(16_383)), true),
                ("parts", flag("Also draw the scene without one part at a time. Default true."), false),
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
        tool("log", "Take the errors the game has reported since the last call, and every saved file that an engine scene refuses.", vec![], &[]),
    ]
}
