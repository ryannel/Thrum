use serde_json::json;

// Keep the argument shapes close to the actions that interpret them.
type Field = (&'static str, &'static str, bool);
type Tool = (&'static str, &'static str, &'static [Field]);

const TOOLS: &[Tool] = &[
    (
        "start",
        "Start paused. Default target is offscreen. Other targets are mac-metal, chrome-webgpu and attach. Attach preserves pause state. It finds this folder's game (wait_ms up to 120000, remaining time extends the first status wait) or accepts a tools_url.",
        &[
            ("target", "string", false),
            ("scene", "string", false),
            ("record", "string", false),
            ("auto_reload", "boolean", false),
            ("host", "boolean", false),
            ("join", "string", false),
            ("tools_url", "string", false),
            ("wait_ms", "integer", false),
        ],
    ),
    (
        "reload",
        "Promote saved Rust, content, shader and art edits in a solo game. Reports the world, committed tick, compiled units and step times. With auto_reload on start, step and picture wait for pending saves.",
        &[],
    ),
    ("stop", "Stop the game and retire its dev link.", &[]),
    (
        "experiment",
        "Check saves and repeat a paused solo approach. Supply frames in order (tick offsets 0 to 120, repeat one to picture that paused tick again), timed input actions (at 0 before the first tick) and optionally read a resource or entity per frame. The game steps visibly and rewinds its committed world. Screen effects stay live. Send {} after each save to repeat. Use [0] for a still. Pairs adds the previous images. Pin holds this result for later comparisons.",
        &[
            ("frames", "offsets", false),
            ("actions", "actions", false),
            ("read", "read", false),
            ("label", "string", false),
            ("pairs", "boolean", false),
            ("pin", "boolean", false),
        ],
    ),
    (
        "check",
        "Check the rules and report findings with source spans and suggested fixes.",
        &[],
    ),
    (
        "inspect",
        "Report what the installed cooker can cook and inspect, or inspect one local model, animation rig or instance list file without modifying the project.",
        &[("path", "string", false)],
    ),
    (
        "status",
        "Read the current committed tick, game tick and pause state.",
        &[],
    ),
    (
        "entities",
        "Read a bounded group. Use group.by prefab, component or unassigned, and group.name for a named group.",
        &[
            ("group", "object", true),
            ("has", "string", false),
            ("components", "array", false),
            ("limit", "integer", true),
        ],
    ),
    (
        "entity",
        "Read one stable entity ID and selected registered components.",
        &[
            ("entity", "string", true),
            ("components", "array", false),
            ("field", "array", false),
        ],
    ),
    (
        "resource",
        "Read a registered resource, optionally at a field path.",
        &[("name", "string", true), ("field", "array", false)],
    ),
    (
        "settings",
        "List registered settings and their owners, or set a setting by key.",
        &[
            ("operation", "string", false),
            ("key", "string", false),
            ("value", "", false),
        ],
    ),
    (
        "input",
        "Queue a seat action. edit.kind is hold, release, press or steer. Steering takes x and, for sticks, y. A heading takes x in turns; an aim takes yaw as x and pitch as y, in turns. Specify ticks to queue a timed action while paused.",
        &[
            ("seat", "integer", true),
            ("map", "string", true),
            ("field", "string", true),
            ("edit", "object", true),
            ("ticks", "integer", false),
        ],
    ),
    (
        "time",
        "Pause, resume or step up to 120 ticks. In a paused solo game, mark the committed world, then rewind to it within the reported limit. A reload retires the mark. Screen effects stay live.",
        &[
            ("operation", "string", true),
            ("ticks", "integer", false),
            ("mark", "string", false),
        ],
    ),
    (
        "trace_input",
        "Trace a committed tick in a recording or live game. Optional input selects a recorded press or probes key:Space, pad:South, click:420,260 or touch:180,640. Pictures return before and after submissions. For a live turn, pass just tick and ticks (1–120). Read initial controls, changes and verified digests. Simple holds and digital steering can include result.experiment to use after rewinding to result.start.",
        &[
            ("tick", "integer", true),
            ("ticks", "integer", false),
            ("recording", "string", false),
            ("input", "string", false),
            ("pictures", "boolean", false),
            ("costs", "boolean", false),
            ("width", "integer", false),
            ("height", "integer", false),
            ("target", "string", false),
        ],
    ),
    (
        "picture",
        "Capture the next submitted image with its capture session, submission, two committed ticks and fraction. step (0 to 120) steps a paused solo game in the frame the picture captures, so the picture serves those ticks. costs adds that submission's frame cost report (frame_costs), and gpu false leaves GPU timing off.",
        &[
            ("step", "integer", false),
            ("costs", "boolean", false),
            ("gpu", "boolean", false),
        ],
    ),
    (
        "frame_costs",
        "What one pictured 2D frame cost: rule and host times, GPU passes, sprite work and sheet memory. operation start keeps costs for later pictures (gpu false leaves GPU timing off), stop ends it, and read (the default) returns the report for a picture's session and submission, waiting up to wait_ms (default 2000) while it is pending.",
        &[
            ("operation", "string", false),
            ("session", "integer", false),
            ("submission", "integer", false),
            ("gpu", "boolean", false),
            ("wait_ms", "integer", false),
        ],
    ),
    (
        "profile",
        "Start a profile subscription for rule and frame pass timings, or stop it by subscription ID. Read rows with events.",
        &[
            ("operation", "string", true),
            ("subscription", "integer", false),
        ],
    ),
    (
        "watch_entity",
        "Subscribe to committed reads of one entity. Read them with events.",
        &[
            ("entity", "string", true),
            ("components", "array", false),
            ("field", "array", false),
        ],
    ),
    (
        "unsubscribe",
        "End a subscription by ID.",
        &[("subscription", "integer", true)],
    ),
    (
        "events",
        "Drain pending subscription events. Optionally wait up to 3000 ms.",
        &[("wait_ms", "integer", false)],
    ),
    (
        "edit",
        "Admit a dev edit. operation is component, resource, spawn or despawn.",
        &[
            ("operation", "string", true),
            ("entity", "string", false),
            ("prefab", "string", false),
            ("name", "string", false),
            ("field", "array", false),
            ("value", "", false),
        ],
    ),
    (
        "network",
        "Read or set match network conditions (delay_ms, jitter_ms, loss_ppm) and live link figures (rtt_ms, loss_rate, ticks_ahead, corrections). operation is get (default) or set.",
        &[
            ("operation", "string", false),
            ("delay_ms", "integer", false),
            ("jitter_ms", "integer", false),
            ("loss_ppm", "integer", false),
            ("seat", "integer", false),
        ],
    ),
    (
        "log",
        "Drain errors reported by the dev link since the last log read.",
        &[],
    ),
];

pub(crate) fn builtin_tools() -> Vec<(&'static str, crate::command_table::McpEntry)> {
    TOOLS
        .iter()
        .map(|&(name, description, fields)| {
            let properties: serde_json::Map<_, _> = fields
                .iter()
                .map(|&(field, kind, _)| {
                    let property = match kind {
                        "" => json!({}),
                        "offsets" => json!({"type":"array","minItems":1,"maxItems":12,"uniqueItems":true,
                            "items":{"type":"integer","minimum":0,"maximum":120}}),
                        "actions" => json!({"type":"array","maxItems":32,"items":{"type":"object",
                            "required":["map","field","edit"],"additionalProperties":false,
                            "properties":{
                                "at":{"type":"integer","minimum":0,"maximum":119,"default":0},
                                "seat":{"type":"integer","minimum":0,"default":0},
                                "map":{"type":"string"},"field":{"type":"string"},
                                "ticks":{"type":"integer","minimum":1,"maximum":120},
                                "edit":{"type":"object","required":["kind"],"additionalProperties":false,
                                    "properties":{"kind":{"enum":["press","steer","hold","release"]},
                                        "x":{"type":"number"},"y":{"type":"number"}}}
                            }}}),
                        "read" => json!({"type":"object","additionalProperties":false,
                            "properties":{"resource":{"type":"string"},"entity":{"type":"string"},
                                "components":{"type":"array","items":{"type":"string"}},
                                "field":{"type":"array","items":{"type":"string"}}}}),
                        "array" => json!({"type":"array","items":{"type":"string"}}),
                        _ => json!({"type":kind}),
                    };
                    (field.to_owned(), property)
                })
                .collect();
            let required: Vec<_> = fields
                .iter()
                .filter_map(|&(field, _, required)| required.then_some(field))
                .collect();
            let input_schema = json!({
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            });
            (
                name,
                crate::command_table::McpEntry::builtin(description, input_schema),
            )
        })
        .collect()
}
