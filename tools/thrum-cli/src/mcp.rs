//! MCP stdio front end for the same broker as the tools page.

use std::{
    collections::VecDeque,
    io::{self, BufRead, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::{
    ProcessEnvironment, Result,
    args::{Cook, GameCommand, Mode},
    command_table::{CommandTable, McpContext, McpRun},
    launch::{self, AgentGame},
    prepared_game,
    refusal::{self, Refusal, nearest},
    source,
    tools_page::Bridge,
};

pub(crate) mod arguments;
mod beside;
mod brief;
mod experiment;
use experiment::small;
pub(crate) use experiment::{moment, motion, retain};
mod log;
pub(crate) mod schemas;
pub(super) mod trace;
pub(crate) use beside::Stage;

const PROTOCOL: &str = "2025-11-25";
const POLL: Duration = Duration::from_millis(12);
const DEADLINE: Duration = Duration::from_secs(15);
/// How long to go on asking a game that is away. A page in Chrome is, from its reload until the new
/// one has started.
const REJOIN: Duration = Duration::from_secs(10);
/// How long a trace's replay may commit no tick before the tool gives up on it. A replay of any
/// length succeeds while it keeps committing ticks.
const TRACE_SILENCE: Duration = Duration::from_secs(15);
/// How long a game without a window may take to answer: its first picture is drawn before it does, and
/// a program that is new to the computer compiles its shaders for that. Clouds and water took a minute
/// beside other builds.
const FIRST_ANSWER: Duration = Duration::from_secs(120);
/// How long the light at a pixel may take: many pictures are drawn until it has settled.
const SETTLED: Duration = Duration::from_secs(120);
/// How long a game may take to go to another tick: it plays up to a minute of a large world again.
const GONE: Duration = Duration::from_secs(120);
/// How long a started scene may take to answer: its first content draws before it does.
const SCENE_START: Duration = Duration::from_secs(60);
const WATCH_WAIT: Duration = Duration::from_secs(120);
const MAX_EVENTS: usize = 256;
const MAX_REQUEST: usize = 256 * 1024;

/// The loopback server can answer a health check before the window has
/// serviced its first request. Keep the remaining wait for that same link.
fn attachment(game: &Path, input: &Value) -> Result<(String, Duration)> {
    if let Some(url) = input.get("tools_url") {
        if input.get("wait_ms").is_some() {
            return Err("wait_ms is for finding this folder's game. Omit tools_url".into());
        }
        let address = url.as_str().ok_or("tools_url must be a string")?;
        return Ok((address.to_owned(), DEADLINE));
    }
    let ms = input
        .get("wait_ms")
        .map_or(Some(0), Value::as_u64)
        .filter(|ms| Duration::from_millis(*ms) <= WATCH_WAIT)
        .ok_or("choose wait_ms from 0 to 120000")?;
    let until = Instant::now() + Duration::from_millis(ms);
    loop {
        let address = crate::tools_page::running_address(game);
        let left = until.saturating_duration_since(Instant::now());
        if address.is_ok() || ms == 0 {
            return Ok((address?, left.max(DEADLINE)));
        }
        if left.is_zero() {
            return Err(format!(
                "timed out waiting for thrum run in {} to connect to its tools server",
                game.display()
            )
            .into());
        }
        thread::sleep(left.min(Duration::from_millis(50)));
    }
}

pub(super) fn serve(
    table: &CommandTable,
    game: &Path,
    environment: &ProcessEnvironment,
) -> Result<()> {
    serve_io(
        table,
        game,
        environment,
        io::stdin().lock(),
        io::stdout().lock(),
    )
}

pub(crate) fn serve_io(
    table: &CommandTable,
    game: &Path,
    environment: &ProcessEnvironment,
    mut input: impl BufRead,
    mut output: impl Write,
) -> Result<()> {
    let mut session = Session::new(table, game, environment);
    loop {
        use io::Read as _;
        let mut data = Vec::new();
        if (&mut input)
            .take(MAX_REQUEST as u64)
            .read_until(b'\n', &mut data)?
            == 0
        {
            return Ok(());
        }
        if data.len() == MAX_REQUEST && !data.ends_with(b"\n") {
            loop {
                let part = input.fill_buf()?;
                if part.is_empty() {
                    break;
                }
                let newline = part.iter().position(|byte| *byte == b'\n');
                let length = newline.map_or(part.len(), |position| position + 1);
                input.consume(length);
                if newline.is_some() {
                    break;
                }
            }
        }
        let response = match serde_json::from_slice::<Value>(&data) {
            Ok(request) => session.dispatch(&request),
            Err(_) => Some(rpc_error(&Value::Null, -32700, "Invalid JSON")),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}

fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tool_result(name: &str, mut result: Value) -> Value {
    let failed = result.get("error").is_some() || result["success"] == false;
    if failed {
        result = refusal::shaped(result);
        brief::refusal(name, &mut result);
    } else {
        brief::answer(name, &mut result);
    }
    let png = match name {
        "picture" => result.get_mut("result"),
        "screen" => result.get_mut("picture"),
        "experiment" if failed => result.pointer_mut("/running/frame"),
        _ => None,
    }
    .and_then(Value::as_object_mut)
    .and_then(|picture| picture.remove("png"));
    let mut pictures = Vec::new();
    pictures.extend(png);
    if matches!(name, "experiment" | "inspect" | "listen")
        && !failed
        && let Some(Value::Array(images)) =
            result.as_object_mut().and_then(|row| row.remove("images"))
    {
        pictures.extend(images);
    }
    if name == "trace_input"
        && !failed
        && let Some(pixels) = result.pointer_mut("/result/screen/pixels")
    {
        for side in ["before", "after"] {
            pictures.extend(
                pixels[side]
                    .as_object_mut()
                    .and_then(|image| image.remove("png")),
            );
        }
    }
    let mut content = vec![json!({"type": "text", "text": result.to_string()})];
    for png in pictures {
        content.push(json!({"type": "image", "mimeType": "image/png", "data": png}));
    }
    json!({"isError": failed, "structuredContent": result, "content": content})
}

enum Connection {
    Owned(Box<AgentGame>),
    /// An engine scene, which has no rules, entities or saves of its own.
    Scene(Box<crate::scene::Scene>),
    Attached {
        socket: std::net::SocketAddr,
        client: String,
    },
}

struct Session<'a> {
    table: &'a CommandTable,
    game: &'a Path,
    environment: &'a ProcessEnvironment,
    running: Option<Connection>,
    target: Mode,
    serial: u64,
    generation: u64,
    events: VecDeque<Value>,
    turn_events: Option<experiment::TurnEvents>,
    errors: VecDeque<Value>,
    inspect_live: bool,
    auto_reload: bool,
    experiments: experiment::History,
    /// Where a Mac game this session starts keeps its saves and local settings, when that is not
    /// the player's own folder.
    slots: Option<std::path::PathBuf>,
    /// The files this session's game was built from, when they are not the ones in the folder.
    copy: Option<crate::edition::Copy>,
    /// Another version of the game, which goes wherever this one goes.
    beside: Option<Box<beside::Beside<'a>>>,
    /// The folder of its own that this session's game keeps its files in, unless it is the only one
    /// that runs.
    apart: Option<&'static str>,
    /// The file that `listen` writes to.
    heard: Option<crate::listen::Own>,
}

/// What `start` says of the slots of a game that was given none.
const OWN_SLOTS: &str = "saves of this game's own, begun empty and removed when it stops. To keep them give `start` a folder as `slots`, or `player` for the player's own";

/// Whether `start` asks for the saves, settings and controls of the person who plays this game.
fn plays_with_the_players(input: &Value) -> bool {
    input["slots"] == "player"
}

/// What a game is started for, beyond what a call can ask.
#[derive(Default)]
struct Purpose<'b> {
    /// A recording to trace, and the running game whose build it may use.
    replay: Option<&'b Path>,
    owner: Option<&'b AgentGame>,
    /// A recorded turn to go on from.
    turn: Option<&'b Path>,
}

impl<'a> Session<'a> {
    fn new(table: &'a CommandTable, game: &'a Path, environment: &'a ProcessEnvironment) -> Self {
        Self {
            table,
            game,
            environment,
            running: None,
            target: Mode::Offscreen,
            serial: 0,
            generation: 0,
            events: VecDeque::new(),
            turn_events: None,
            errors: VecDeque::new(),
            inspect_live: false,
            auto_reload: false,
            experiments: experiment::History::default(),
            slots: None,
            copy: None,
            beside: None,
            apart: None,
            heard: None,
        }
    }
    fn dispatch(&mut self, message: &Value) -> Option<Value> {
        let id = &message["id"];
        let method = message["method"].as_str();
        if message["jsonrpc"] != "2.0" || method.is_none() {
            return Some(rpc_error(id, -32600, "Invalid request"));
        }
        message.get("id")?;
        let params = &message["params"];
        let result = match method? {
            "initialize" => {
                let version = params["protocolVersion"].as_str().unwrap_or(PROTOCOL);
                let version = match version {
                    "2025-03-26" | "2025-06-18" | PROTOCOL => version,
                    _ => PROTOCOL,
                };
                json!({"protocolVersion": version, "serverInfo": {"name": "thrum", "version": source::VERSION},
                       "capabilities": {"tools": {}}})
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": self.table.listed_tools()}),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                // An answer that came through `more` is the answer of the tool it called.
                let through =
                    (name == "more").then(|| arguments["tool"].as_str().map(str::to_owned));
                let through = through.flatten();
                let result = self.guarded_call(name, arguments);
                tool_result(through.as_deref().unwrap_or(name), result)
            }
            _ => return Some(rpc_error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// Run a tool and answer with its result or its refusal. A fault inside the tool is a refusal
    /// too: the session and the game in it are worth more than one answer.
    fn guarded_call(&mut self, name: &str, arguments: Value) -> Value {
        let call = std::panic::AssertUnwindSafe(|| {
            self.checked_call(name, arguments)
                .unwrap_or_else(|error| refusal::document(error.as_ref()))
        });
        std::panic::catch_unwind(call).unwrap_or_else(|fault| {
            let why = fault
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| fault.downcast_ref::<&str>().copied())
                .unwrap_or("no message");
            let running = if self.running.is_some() {
                "The session and its game go on: `status` shows where it stands"
            } else {
                "The session goes on"
            };
            let told = format!(
                "`{name}` failed inside the tool: {why}. {running}. This is a fault in thrum, not in your game: the same call will fail again, so use other arguments or another tool, and report it with this message"
            );
            refusal::document(&Refusal::new("tool-fault", told).with("tool", name))
        })
    }

    /// Run a tool whose arguments fit its schema. Everything else is refused here, at once.
    fn checked_call(&mut self, name: &str, mut arguments: Value) -> Result<Value> {
        let Some(tool) = self.table.find_mcp(name) else {
            let known: Vec<_> = self
                .table
                .entries()
                .iter()
                .filter(|entry| entry.mcp.is_some())
                .map(|entry| entry.name)
                .collect();
            let near = nearest(name, known.iter().copied(), 3);
            let (told, near) = if near.is_empty() {
                ("The tools are", known)
            } else {
                ("The nearest are", near)
            };
            return Err(Refusal::new(
                "unknown-tool",
                format!("there is no tool `{name}`. {told} {}", near.join(", ")),
            )
            .with("nearest", near)
            .into());
        };
        if arguments.is_null() {
            arguments = json!({});
        }
        if name == "more"
            && let Some(inner) = arguments["arguments"].as_str()
            && let Ok(inner @ Value::Object(_)) = serde_json::from_str(inner)
        {
            // Some clients write an object of any shape as text.
            arguments["arguments"] = inner;
        }
        arguments::settle(&tool.input_schema, &mut arguments);
        arguments::check(name, tool, &arguments)?;
        let game = matches!(
            self.running,
            Some(Connection::Owned(_) | Connection::Attached { .. })
        );
        if game && name == "takes" && arguments["operation"] == "keep" {
            // The game that this session has, and not the one a person plays in the same folder.
            return self.keep_moment(&moment::Moment::of(&arguments));
        }
        if name == "more" {
            let name = arguments["tool"].take();
            let name = name.as_str().unwrap_or_default();
            if arguments["arguments"].is_object() {
                return self.checked_call(name, arguments["arguments"].take());
            }
            let about = crate::describe::document(self.table, Some("tools"), Some(name))?;
            return Ok(about["tools"][0].clone());
        }
        match tool.run {
            McpRun::Builtin => self.call_sides(name, arguments),
            McpRun::Module(handler) => {
                let context = McpContext {
                    directory: self.game,
                    environment: self.environment,
                };
                handler(&context, &arguments)
            }
        }
    }

    /// The running game's catalog, one section of it, or one entry of a section.
    fn catalog(&mut self, input: &Value) -> Result<Value> {
        let mut reply = self
            .batch(vec![json!({"request": "catalog"})])?
            .pop()
            .expect("one reply");
        let name = input["name"].as_str();
        let Some(section) = input["section"].as_str() else {
            if name.is_some() {
                return Err(Refusal::new(
                    "invalid-arguments",
                    "catalog: `section` is needed with `name`",
                )
                .with("field", "section")
                .into());
            }
            return Ok(reply);
        };
        if reply.get("error").is_some() {
            return Ok(reply);
        }
        let mut rows = reply["result"][section].take();
        if let Some(name) = name {
            let list = rows.as_array().map_or_default(Vec::as_slice);
            let key = |row: &'_ Value| -> Option<String> {
                let name = ["name", "key", "map"]
                    .into_iter()
                    .find_map(|key| row[key].as_str())?;
                Some(name.to_owned())
            };
            let kept: Vec<_> = list
                .iter()
                .filter(|row| {
                    key(row).is_some_and(|known| {
                        known == name || known.rsplit("::").next() == Some(name)
                    })
                })
                .cloned()
                .collect();
            if kept.is_empty() {
                let known: Vec<_> = list.iter().filter_map(key).collect();
                let near = nearest(name, known.iter().map(String::as_str), 5);
                let near = if near.is_empty() {
                    known.iter().map(String::as_str).take(5).collect()
                } else {
                    near
                };
                let told = if near.is_empty() {
                    format!("this game has no {section}")
                } else {
                    format!(
                        "this game has no `{name}` among its {section}. The nearest are {}",
                        near.join(", ")
                    )
                };
                return Err(Refusal::new("unknown-name", told)
                    .with("nearest", near)
                    .into());
            }
            rows = kept.into();
        }
        reply["result"] = json!({section: rows});
        Ok(reply)
    }

    /// Look something up in the book that this tool was built with.
    fn docs(&self, input: &Value) -> Result<Value> {
        if let Some(words) = input["search"].as_str() {
            return Ok(crate::search_document(
                words,
                &crate::book::search(self.table, words),
            ));
        }
        let full = input["full"] == true;
        let name = input["name"].as_str();
        let found = crate::book::find(self.table, name, full && name.is_some())?;
        Ok(crate::found_document(&found))
    }

    fn call(&mut self, name: &str, input: Value) -> Result<Value> {
        let automatic = self.auto_reload
            && (matches!(name, "picture" | "screen")
                || name == "time" && input["operation"] == "step");
        if name == "reload" || automatic {
            if let Some(Connection::Scene(_)) = &self.running {
                return Err(Refusal::new(
                    "reload-unavailable",
                    "a scene shows a saved shader, material or asset in its next picture. After a change to its Rust, stop it and start it again",
                )
                .into());
            }
            let Some(Connection::Owned(game)) = &mut self.running else {
                return Ok(
                    json!({"error":"reload needs a solo game started by this server","error_code":"reload-unavailable"}),
                );
            };
            let mut receipt = game.reload();
            receipt["session"] = self.generation.into();
            if name == "reload" || receipt.get("error").is_some() {
                return Ok(receipt);
            }
        }
        match name {
            "frame_costs" => return self.frame_costs(&input),
            "picture"
                if input.get("costs").is_some_and(|v| v != false)
                    || input.get("step").is_some_and(|v| v != 0)
                    || input.get("gpu").is_some()
                    || input["small"] == true =>
            {
                return self.picture(&input);
            }
            "screen" => return self.screen(input),
            "start" => return self.start(input),
            "experiment" => return Ok(self.experiment(&input)),
            "trace_input" => return Ok(self.query_trace(&input)),
            "stop" => {
                let stopped = self.close_running();
                self.events.clear();
                return Ok(json!({"stopped": stopped}));
            }
            "check" => return Ok(self.check(input["cook"] == true)),
            "scenes" => return self.scenes(),
            "settings" if input["operation"] == "set" => return self.set_setting(input),
            "settings" => return self.settings(input),
            "catalog" => return self.catalog(&input),
            "docs" => return self.docs(&input),
            "describe" => {
                return Ok(crate::describe::document(
                    self.table,
                    input["section"].as_str(),
                    input["name"].as_str(),
                )?);
            }
            "listen" => return self.listen(&input),
            "inspect" => {
                if let Some(ask) = crate::inspect::pose::Ask::told(&input)? {
                    return crate::inspect::mcp_pose(self.game, &input, &ask);
                }
                if input["picture"] != true {
                    return Ok(crate::inspect::run_mcp(self.game, &input));
                }
                let here = crate::view::Here {
                    directory: self.game,
                    environment: self.environment,
                    json: true,
                };
                let file = input["path"].as_str().ok_or_else(|| {
                    Refusal::new("invalid-argument", "a picture needs the path of a model")
                })?;
                return crate::view::document(here, file);
            }
            "log" => return self.log(&input),
            "events" => {
                let until = Instant::now()
                    + Duration::from_millis(
                        input["wait_ms"].as_u64().unwrap_or_default().min(3000),
                    );
                loop {
                    for mut event in self.poll(&[])? {
                        event["session"] = self.generation.into();
                        self.remember(event);
                    }
                    if !self.events.is_empty() || Instant::now() >= until {
                        return Ok(json!({"events": std::mem::take(&mut self.events)}));
                    }
                    thread::sleep(POLL);
                }
            }
            _ => {}
        }
        let action = input["operation"].as_str().unwrap_or_default();
        let request = match (name, action) {
            (
                "status" | "entities" | "entity" | "minds" | "figure" | "resource" | "input"
                | "picture" | "watch_entity" | "pixel",
                _,
            ) => name,
            ("time", "pause") => "pause",
            ("time", "resume") => "resume",
            ("time", "step") => "step",
            ("time", "mark") => "mark",
            ("time", "rewind") => "rewind",
            ("time", "go") => "go",
            ("time", "take_over") => "take_over",
            ("profile", "start") => "watch_profile",
            ("profile", "stop") | ("unsubscribe", _) => "stop",
            ("edit", "component") => "set_component",
            ("edit", "resource") => "set_resource",
            ("edit", "spawn") => "spawn",
            ("edit", "despawn") => "despawn",
            ("changes", "list" | "") => "changes",
            ("changes", "undo") => "undo_change",
            ("changes", "keep") => "keep_change",
            ("network", "get" | "") => "network",
            ("network", "set") => "set_network",
            _ => return Err(format!("unknown operation for {name}").into()),
        };
        self.wire(request, input)
    }

    /// The game's settings, with the numbers of a 3D scene's sky, camera and look under `scene`.
    fn settings(&mut self, input: Value) -> Result<Value> {
        let mut reply = self.wire("settings", input)?;
        if reply["result"].is_object() && !matches!(self.running, Some(Connection::Scene(_))) {
            let scene = self.wire("scene_values", json!({}))?;
            if scene["result"]["controls"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
            {
                reply["result"]["scene"] = scene["result"].clone();
            }
        }
        Ok(reply)
    }

    /// Set a setting and answer with the value it then holds, which its range may have changed.
    fn set_setting(&mut self, mut input: Value) -> Result<Value> {
        let key = input["key"].clone();
        let of_the_scene = ["sky.", "look.", "camera."];
        if of_the_scene
            .iter()
            .any(|group| key.as_str().is_some_and(|key| key.starts_with(group)))
        {
            // A game may have a setting of its own by that name, which comes first.
            let listed = self.settings(json!({}))?;
            let has = |rows: &Value| {
                rows.as_array()
                    .into_iter()
                    .flatten()
                    .any(|row| row["key"] == key)
            };
            if !has(&listed["result"]["controls"]) && has(&listed["result"]["scene"]["controls"]) {
                input["scene"] = listed["result"]["scene"]["scene"].clone();
                return self.wire("set_scene_value", input);
            }
        }
        let mut reply = self.wire("set_setting", input)?;
        // One that waits for a recorded turn's next tick is not in the world to be read yet.
        if reply.get("error").is_none() && reply["result"].is_null() {
            let settings = self.wire("settings", json!({}))?;
            let mut rows = settings["result"]["controls"]
                .as_array()
                .into_iter()
                .flatten();
            let value = rows.find(|row| row["key"] == key).map(|row| &row["value"]);
            reply["result"] = json!({"key": key, "value": value});
        }
        Ok(reply)
    }

    /// Start, stop or read frame costs.
    fn frame_costs(&mut self, input: &Value) -> Result<Value> {
        let wait = input["wait_ms"].as_u64().unwrap_or(2000).min(10_000);
        match input["operation"].as_str().unwrap_or("read") {
            operation @ ("start" | "stop") => {
                let gpu = input["gpu"].as_bool().unwrap_or(true);
                let request = json!({"request":"frame_costs","operation":operation,"gpu":gpu});
                Ok(self.batch(vec![request])?.pop().expect("one reply"))
            }
            "read" => {
                let (Some(session), Some(submission)) =
                    (input["session"].as_u64(), input["submission"].as_u64())
                else {
                    return Err("read names a picture's session and submission".into());
                };
                self.read_costs(session, submission, Duration::from_millis(wait))
            }
            _ => Err("operation must be start, stop or read".into()),
        }
    }

    /// Read a report, waiting while its frame sample has not completed.
    fn read_costs(&mut self, session: u64, submission: u64, wait: Duration) -> Result<Value> {
        let start = Instant::now();
        loop {
            let request = json!({"request":"frame_costs","operation":"read",
                "session":session,"submission":submission});
            let reply = self.batch(vec![request])?.pop().expect("one reply");
            if reply["result"]["state"] != "pending" || start.elapsed() >= wait {
                return Ok(reply);
            }
            thread::sleep(POLL);
        }
    }

    /// Work the screen, and add a picture of what came of it.
    fn screen(&mut self, mut input: Value) -> Result<Value> {
        let picture = input
            .as_object_mut()
            .and_then(|input| input.remove("picture"));
        let mut reply = self.wire("screen", input)?;
        if picture == Some(Value::Bool(true)) && reply.get("error").is_none() {
            let shown = self.wire("picture", json!({}))?;
            if shown.get("error").is_some() {
                return Ok(shown);
            }
            reply["picture"] = shown["result"].clone();
        }
        Ok(reply)
    }

    /// What a player would have heard of the running game.
    fn listen(&mut self, input: &Value) -> Result<Value> {
        let all = input["all"] == true;
        let ticks = input["ticks"].as_u64().unwrap_or(0);
        let only = input["only"].as_str();
        if let Some(sound) = only {
            let reply = self.wire("listen_to", json!({ "sound": sound }))?;
            if reply.get("error").is_some() {
                return Ok(reply);
            }
        }
        let mut left = ticks;
        while left > 0 {
            let some = left.min(120);
            let reply = self.wire("step", json!({ "ticks": some }))?;
            if reply.get("error").is_some() {
                return Ok(reply);
            }
            left -= some;
        }
        let mut request = json!({"ticks": ticks, "only": only.is_some()});
        if let Some(seconds) = input["seconds"].as_f64() {
            request["seconds"] = seconds.into();
        }
        let reply = self.wire("listen", request)?;
        let Some(sound) = reply["result"]["wav"].as_str() else {
            return Ok(reply);
        };
        let sound = STANDARD
            .decode(sound)
            .map_err(|error| format!("the game's sound arrived broken: {error}"))?;
        // Held for the session, so that no other's answer takes its place.
        let own = match self.heard.take() {
            Some(own) => own,
            None => crate::listen::Own::take(self.game, "running")?,
        };
        let file = self.heard.insert(own).file("wav");
        crate::fs::write(&file, &sound)?;
        let mut told = crate::listen::tell(&file, &sound, all, None)?;
        told.document["file"] = json!(file);
        told.answer()
    }

    /// A picture that may step the ticks it serves and carry its frame cost report.
    fn picture(&mut self, input: &Value) -> Result<Value> {
        let Some(step) = input
            .get("step")
            .map_or(Some(0), Value::as_u64)
            .filter(|step| *step <= 120)
        else {
            return Err("step must be an integer from 0 to 120".into());
        };
        let costs = input["costs"] == true;
        let size = input.get("size");
        if size.is_some() && matches!(self.running, Some(Connection::Scene(_))) {
            return Err("an engine scene keeps the size it was started at".into());
        }
        let mut pending = Vec::new();
        if costs {
            let gpu = input["gpu"].as_bool().unwrap_or(true);
            if size.is_some() {
                // The first frame at another size builds up what every later one has already.
                let built = self.wire("picture", json!({"size":size}))?;
                if built.get("error").is_some() {
                    return Ok(built);
                }
            }
            pending.push(json!({"request":"frame_costs","operation":"start","gpu":gpu}));
        }
        let show = input.get("show").cloned().unwrap_or_else(|| json!([]));
        let mut request = json!({"request":"picture","step":step,"show":show});
        if let Some(size) = size {
            request["size"] = size.clone();
        }
        pending.push(request);
        let mut replies = self.batch(pending)?;
        let mut picture = replies.pop().expect("a picture reply");
        if let Some(started) = replies.pop()
            && started.get("error").is_some()
        {
            return Ok(started);
        }
        if costs && picture.get("error").is_none() {
            let frame = &picture["result"];
            let (Some(session), Some(submission)) =
                (frame["session"].as_u64(), frame["submission"].as_u64())
            else {
                return Err("the picture named no session and submission".into());
            };
            let report = self.read_costs(session, submission, Duration::from_secs(2))?;
            picture["costs"] = report.get("result").cloned().unwrap_or(report);
        }
        if input["small"] == true
            && let Some(png) = picture["result"]["png"].as_str()
        {
            picture["result"]["png"] = small(png)?.into();
        }
        Ok(picture)
    }

    fn wire(&mut self, request: &str, mut input: Value) -> Result<Value> {
        input
            .as_object_mut()
            .expect("input object")
            .remove("operation");
        input["request"] = request.into();
        Ok(self.batch(vec![input])?.pop().expect("one reply"))
    }

    /// The broker accepts an ordered list. A picture completes on a later
    /// submission, so collect every reply by ID and keep subscriptions live.
    fn batch(&mut self, mut pending: Vec<Value>) -> Result<Vec<Value>> {
        let timeout = if pending.len() == 1 && pending[0]["request"] == "await_edits" {
            WATCH_WAIT
        } else if pending.len() == 1 && pending[0]["request"] == "trace_prepare" {
            self.environment.trace_silence.unwrap_or(TRACE_SILENCE)
        } else if pending.iter().any(|request| request["request"] == "go") {
            GONE
        } else if pending.iter().any(|request| request["parts"].is_boolean()) {
            SETTLED
        } else {
            DEADLINE
        };
        let Some(Connection::Scene(scene)) = &mut self.running else {
            return self.collect_replies(pending, timeout);
        };
        let refused = scene.cook_saves(&mut pending);
        let shows: Vec<_> = pending.iter().map(crate::scene::shows_saves).collect();
        let mut replies = self.collect_replies(pending, timeout)?;
        for (reply, _) in replies.iter_mut().zip(shows).filter(|(_, shows)| *shows) {
            if let Some(result) = reply["result"].as_object_mut()
                && !refused.is_empty()
            {
                let rows = result.entry("refused_saves").or_insert_with(|| json!([]));
                if let Some(rows) = rows.as_array_mut() {
                    rows.extend(refused.iter().map(|why| json!(why)));
                }
            }
        }
        Ok(replies)
    }

    fn first_status(&mut self, timeout: Duration) -> Result<Value> {
        let reply = self
            .collect_replies(vec![json!({"request":"status"})], timeout)?
            .pop()
            .expect("one status");
        if let Some(error) = reply.get("error") {
            return Err(format!("the game refused the first status request: {error}").into());
        }
        Ok(reply)
    }

    /// The first status of a game that answers once its first picture is drawn, for as long as its
    /// program runs and up to `timeout`.
    fn first_picture(&mut self, timeout: Duration) -> Result<Value> {
        let start = Instant::now();
        loop {
            let answer = self.first_status(DEADLINE);
            let running = match &mut self.running {
                Some(Connection::Owned(game)) => game.exited()?.is_none(),
                _ => false,
            };
            if answer.is_ok() || !running || start.elapsed() >= timeout {
                return answer;
            }
            // A scene that takes long to make is told at once, and may still come.
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn collect_replies(
        &mut self,
        mut pending: Vec<Value>,
        deadline: Duration,
    ) -> Result<Vec<Value>> {
        let first = self.serial + 1;
        for request in &mut pending {
            self.serial += 1;
            request["id"] = self.serial.into();
        }
        let asked_for = pending.clone();
        let mut answers = vec![Value::Null; pending.len()];
        let requests = pending
            .iter()
            .filter_map(|row| row["request"].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let asked = pending
            .iter()
            .find(|row| row["request"] == "trace_prepare")
            .and_then(|row| row["tick"].as_u64());
        let mut reached = None;
        // The deadline is a silence: a replay's report of the tick it reached starts it again.
        let mut start = Instant::now();
        loop {
            let (messages, waited) = self.poll_link(&pending, true)?;
            pending.clear();
            for mut message in messages {
                if let Some(tick) = message["progress"]["tick"].as_u64()
                    && message["id"]
                        .as_u64()
                        .is_some_and(|id| id >= first && id <= self.serial)
                {
                    reached = Some(tick);
                    start = Instant::now();
                    continue;
                }
                message["session"] = self.generation.into();
                let index = message["id"]
                    .as_u64()
                    .filter(|_| message.get("event").is_none())
                    .and_then(|id| id.checked_sub(first))
                    .and_then(|index| usize::try_from(index).ok());
                let missed = message["error_code"] == "not-attached"
                    || message["error_code"] == "no-answer" && requests == "status";
                if missed
                    && start.elapsed() < REJOIN.min(deadline)
                    && let Some(request) = index.and_then(|index| asked_for.get(index))
                {
                    pending.push(request.clone());
                    continue;
                }
                if message.get("error_code").is_some() {
                    if self.errors.len() == MAX_EVENTS {
                        self.errors.pop_front();
                    }
                    self.errors.push_back(message.clone());
                }
                if let Some(index) = index
                    && let Some(slot) = answers.get_mut(index)
                {
                    *slot = message;
                } else {
                    self.remember(message);
                }
            }
            if answers.iter().all(|answer| !answer.is_null()) {
                return Ok(answers);
            }
            if start.elapsed() >= deadline {
                if requests == "await_edits" {
                    return Err(Refusal::new("no-answer", "timed out waiting for the thrum run watcher to finish its source scan and cooked publication").into());
                }
                if requests == "status" {
                    return Err(Refusal::new("no-answer", format!(
                        "the game did not answer status in {:.0} s, and neither `game()` nor a rule of it hangs. A Mac window draws, and so answers, only while its display is awake. One that draws off-screen may be compiling its shaders. Ask again.",
                        deadline.as_secs_f64()
                    )).into());
                }
                if let Some(asked) = asked {
                    let reached = reached.map_or_else(
                        || "reported no tick".to_owned(),
                        |tick| format!("reached tick {tick}"),
                    );
                    return Err(Refusal::new("no-answer", format!(
                        "the replay {reached} of the tick {asked} asked for, and committed no tick for {:.1} s",
                        deadline.as_secs_f64()
                    ))
                    .into());
                }
                return Err(Refusal::new(
                    "no-answer",
                    format!(
                        "the game did not answer {requests} in {:.0} s",
                        deadline.as_secs_f64()
                    ),
                )
                .into());
            }
            match &self.running {
                _ if !pending.is_empty() => thread::sleep(POLL * 4),
                Some(Connection::Owned(game)) => game
                    .tools
                    .bridge
                    .wait_for_reply("mcp", deadline.saturating_sub(start.elapsed())),
                Some(Connection::Scene(scene)) => scene
                    .tools
                    .bridge
                    .wait_for_reply("mcp", deadline.saturating_sub(start.elapsed())),
                _ if waited => {}
                // While a watched build runs, avoid opening one HTTP
                // connection per 12 ms for minutes on a busy machine.
                _ if requests == "await_edits" && start.elapsed() > Duration::from_millis(300) => {
                    thread::sleep(Duration::from_millis(45));
                }
                _ => thread::sleep(POLL),
            }
        }
    }

    /// The engine scenes that `start` can open from here, and the one that is running.
    fn scenes(&self) -> Result<Value> {
        let running = match &self.running {
            Some(Connection::Scene(scene)) => json!({"scene": scene.name, "folder": scene.folder}),
            _ => Value::Null,
        };
        let scenes = crate::scene::all(self.game)?;
        let listed: Vec<_> = scenes.iter().map(crate::scene::Package::listed).collect();
        Ok(json!({"scenes": listed, "running": running}))
    }

    /// Start an engine scene, which draws off-screen and stands at tick 0.
    fn start_scene(&mut self, scene: &crate::scene::Package, input: &Value) -> Result<Value> {
        let game_only = [
            "scene",
            "record",
            "host",
            "join",
            "auto_reload",
            "slots",
            "sound",
        ]
        .into_iter()
        .find(|name| input.get(name).is_some_and(|value| *value != false));
        if let Some(name) = game_only {
            return Err(Refusal::new(
                "invalid-arguments",
                format!(
                    "start: `{name}` is for a game made with the SDK, and {} is an engine scene",
                    scene.name
                ),
            )
            .with("field", name)
            .into());
        }
        if input["target"].as_str().unwrap_or("offscreen") != "offscreen" {
            return Err(Refusal::new(
                "invalid-arguments",
                "start: an engine scene answers only with `target` offscreen. `./dev scene` opens its window",
            )
            .with("field", "target")
            .into());
        }
        crate::stages::taken();
        let started = scene.start(input.get("options"), self.environment)?;
        self.target = Mode::Offscreen;
        self.generation += 1;
        let mut reply = json!({
            "session": self.generation,
            "target": "offscreen",
            "scene": started.name,
            "folder": started.folder,
            "tools": started.tools.address,
        });
        self.running = Some(Connection::Scene(Box::new(started)));
        // Its shaders compile and its first content draws before it answers.
        match self.first_status(SCENE_START) {
            Ok(status) => {
                reply["status"] = status;
                reply["step_ms"] = crate::stages::taken();
                Ok(reply)
            }
            Err(error) => {
                self.close_running();
                Err(error)
            }
        }
    }

    /// Point a call that found no game to the workspace's scenes, where it has some.
    fn or_a_scene(&self, error: Box<dyn std::error::Error>) -> Box<dyn std::error::Error> {
        if refusal::document(error.as_ref())["error_code"] == "no-game"
            && crate::scene::all(self.game).is_ok_and(|scenes| !scenes.is_empty())
        {
            let told = "there is no game in this folder. `scenes` lists the engine scenes of this workspace, and `start` opens the one its `folder` names";
            return Refusal::new("no-game", told)
                .with("folder", self.game.display().to_string())
                .into();
        }
        error
    }

    fn check(&self, cook: bool) -> Value {
        let running = match &self.running {
            Some(Connection::Scene(scene)) => Some(scene.folder.as_str()),
            _ => None,
        };
        match crate::scene::chosen(self.game, running) {
            Ok(None) => {}
            Ok(Some(scene)) => {
                return scene
                    .check(self.environment)
                    .unwrap_or_else(|error| refusal::document(error.as_ref()));
            }
            Err(error) => return refusal::document(error.as_ref()),
        }
        let command = GameCommand {
            mode: Mode::Check,
            mcp: true,
            json: true,
            cook: match (cook, self.running.is_some()) {
                (false, _) => Cook::Refuse,
                (true, true) => Cook::Names,
                (true, false) => Cook::All,
            },
            ..GameCommand::default()
        };
        match prepared_game(
            self.game,
            &command,
            None,
            self.environment,
            |cargo, output| {
                let mut checked = crate::rules::check_saved_identities(cargo, output, None)?;
                checked.notes.extend(cargo.assets.stand_ins());
                Ok(json!({
                    "success": true,
                    "digest": checked.digest,
                    "findings": [],
                    "notes": checked.notes,
                    "sheet_slots": cargo.assets.sheet_slots_json(),
                }))
            },
        ) {
            Ok(result) => result,
            Err(error) => refusal::document(self.or_a_scene(error).as_ref()),
        }
    }

    /// What a game on this machine is told about its session, its saves and its sound.
    fn native_arguments(&self, command: &mut GameCommand, target: &str, input: &Value) {
        command
            .game_args
            .extend(["--thrum-dev-session".into(), target.into()]);
        command
            .game_args
            .extend(self.environment.sound_tap.iter().cloned());
        if plays_with_the_players(input) {
            command.saves = crate::args::Saves::Player;
        }
        command.game_args.extend(self.players_things(input));
    }

    fn start_game(&mut self, input: &Value, purpose: &Purpose<'_>) -> Result<Value> {
        if self.running.is_some() {
            return Err(Refusal::new(
                "already-running",
                "stop the current game before starting another",
            )
            .into());
        }
        self.experiments = experiment::History::default();
        if purpose.replay.is_none()
            && self.copy.is_none()
            && let Some(scene) = crate::scene::chosen(self.game, input["folder"].as_str())?
        {
            return self.start_scene(&scene, input);
        }
        if input.get("options").is_some() {
            return Err(Refusal::new(
                "invalid-arguments",
                "start: `options` are an engine scene's launch options. A game's are its `settings`",
            )
            .with("field", "options")
            .into());
        }
        let target = input["target"].as_str().unwrap_or("offscreen");
        self.auto_reload = input["auto_reload"].as_bool().unwrap_or(false);
        if self.auto_reload
            && (target == "attach"
                || input["host"] == true
                || input.get("join").is_some()
                || input.get("record").is_some())
        {
            return Err(
                "auto_reload requires an owned solo session without an explicit recording".into(),
            );
        }
        let of_a_new_run = ["slots", "sound"]
            .into_iter()
            .find(|name| input.get(name).is_some());
        if let Some(name) = of_a_new_run
            && matches!(target, "attach" | "chrome-webgpu")
        {
            return Err(Refusal::new(
                "invalid-arguments",
                format!("start: `{name}` is for the targets offscreen and mac-metal"),
            )
            .with("field", name)
            .into());
        }
        if target == "attach" {
            return self.attach(input);
        }
        let mode = match target {
            "offscreen" => Mode::Offscreen,
            "mac-metal" => Mode::Mac,
            "chrome-webgpu" => Mode::Web,
            _ => return Err("target must be offscreen, mac-metal, chrome-webgpu or attach".into()),
        };
        let mut command = GameCommand {
            mode,
            web_debug_names: self.environment.web_debug_names,
            mcp: true,
            json: true,
            scene: input["scene"].as_str().map(str::to_owned),
            ..GameCommand::default()
        };
        if let Some(scene) = &command.scene {
            command
                .game_args
                .extend(["--thrum-scene".into(), scene.clone()]);
        }
        let hosting = input["host"].as_bool() == Some(true);
        let joining = input["join"].as_str();
        if hosting && joining.is_some() {
            return Err("pass either host or join, not both".into());
        }
        if hosting && command.mode == Mode::Web {
            return Err(
                "hosting a match requires offscreen or mac-metal; chrome-webgpu can join with join"
                    .into(),
            );
        }
        if hosting {
            command.bind = Some("127.0.0.1:0".into());
        }
        if let Some(ticket) = joining {
            command.join = Some(ticket.to_owned());
        }
        if let Some(file) = input["record"].as_str() {
            if command.mode == Mode::Web {
                return Err("recording a dev session requires a Mac target".into());
            }
            command.record = Some(file.into());
            command
                .game_args
                .extend(["--thrum-record".into(), file.into()]);
        }
        if command.mode != Mode::Web {
            self.native_arguments(&mut command, target, input);
        }
        if let Some(turn) = purpose.turn {
            command
                .game_args
                .extend(["--thrum-turn".into(), turn.display().to_string()]);
        }
        command.apart = self.apart;
        if let Some(path) = purpose.replay {
            let dimension = |axis: &str| {
                input[axis]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or("missing trace viewport")
            };
            let (width, height) = (dimension("width")?, dimension("height")?);
            command.trace_size = Some([width, height]);
            command.replay = Some(path.to_owned());
            command.game_args.extend([
                "--thrum-replay".into(),
                path.display().to_string(),
                "--thrum-shot-size".into(),
                format!("{width}x{height}"),
            ]);
        }
        self.target = mode;
        crate::stages::taken();
        let retained = purpose
            .owner
            .map(|live| live.replay_accepted(&command))
            .transpose()?
            .flatten();
        let game = if let Some(retained) = retained {
            retained
        } else {
            let folder = self.copy.as_ref().map_or(self.game, |copy| copy.game());
            let mut game =
                prepared_game(folder, &command, None, self.environment, |cargo, path| {
                    launch::agent_game(cargo, &command, path, &self.environment.browser)
                })
                .map_err(|error| self.or_a_scene(error))?;
            game.wait_for_link()?;
            game
        };
        self.generation += 1;
        let tools = game.tools.address.clone();
        game.tools.bridge.writes_source(self.copy.is_none());
        let slots = game.slots().map(|(folder, own)| {
            let mut slots = json!({"folder": folder});
            if own {
                slots["note"] = OWN_SLOTS.into();
            }
            slots
        });
        self.running = Some(Connection::Owned(Box::new(game)));
        let first = crate::stages::time("open_ms", || {
            if mode == Mode::Mac {
                self.first_status(Duration::from_secs(45))
            } else {
                self.first_picture(FIRST_ANSWER)
            }
        });
        let status = if hosting {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut next = first;
            loop {
                match next {
                    Ok(status) => {
                        if status["result"]["ticket"].is_string() || Instant::now() >= deadline {
                            break Ok(status);
                        }
                        thread::sleep(POLL);
                        next = self.call("status", json!({}));
                    }
                    Err(error) => break Err(error),
                }
            }
        } else {
            first
        };
        match status {
            Ok(status) => {
                self.inspect_live = status["result"]["recording"]["inspect"] == true;
                let mut out = json!({
                    "session": self.generation,
                    "target": target,
                    "tools": tools,
                    "status": status,
                    "step_ms": crate::stages::taken(),
                });
                if let Some(slots) = slots {
                    out["slots"] = slots;
                }
                if let Some(ticket) = out["status"]["result"]["ticket"].as_str() {
                    out["ticket"] = Value::from(ticket);
                }
                Ok(out)
            }
            Err(error) => {
                self.close_running();
                Err(error)
            }
        }
    }

    /// Where a Mac run keeps its slots and whether it is heard, when `start` or the session says.
    fn players_things(&self, input: &Value) -> Vec<String> {
        let mut arguments = Vec::new();
        let asked = input["slots"].as_str().map(|folder| self.game.join(folder));
        let named = asked.as_ref().or(self.slots.as_ref());
        if let Some(slots) = named.filter(|_| !plays_with_the_players(input)) {
            arguments.extend(["--thrum-slot-directory".into(), slots.display().to_string()]);
        }
        if let Some(sound) = input["sound"].as_bool() {
            let sound = if sound { "on" } else { "off" };
            arguments.extend(["--thrum-sound".into(), sound.into()]);
        }
        arguments
    }

    /// Watch the game a `thrum run` already holds.
    fn attach(&mut self, input: &Value) -> Result<Value> {
        // One process can have several: a person's key, the page's button and an agent.
        static JOINED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (address, timeout) = attachment(self.game, input)?;
        let socket: std::net::SocketAddr = address
            .trim_end_matches('/')
            .strip_prefix("http://")
            .and_then(|host| host.parse().ok())
            .filter(|socket: &std::net::SocketAddr| socket.ip().is_loopback())
            .ok_or("tools_url must be a loopback http:// address")?;
        self.generation += 1;
        let nth = JOINED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let client = format!("mcp-attach-{}-{nth}", std::process::id());
        self.running = Some(Connection::Attached { socket, client });
        match self.first_status(timeout) {
            Ok(status) => {
                self.inspect_live = status["result"]["recording"]["inspect"] == true;
                self.target = if status["result"]["adapter"]["backend"] == "BrowserWebGpu" {
                    Mode::Web
                } else {
                    Mode::Offscreen
                };
                Ok(json!({
                    "session": self.generation,
                    "target": "attach",
                    "tools": address,
                    "status": status,
                }))
            }
            Err(error) => {
                self.close_running();
                Err(error)
            }
        }
    }

    fn close_running(&mut self) -> bool {
        self.experiments = experiment::History::default();
        self.beside = None;
        let closed = match self.running.take() {
            None => false,
            Some(Connection::Owned(_) | Connection::Scene(_)) => true,
            Some(Connection::Attached { socket, client }) => {
                drop(poll_attached(socket, &client, &[], true, false));
                true
            }
        };
        // Its files go after the game that was built from them.
        self.copy = None;
        closed
    }

    fn remember(&mut self, message: Value) {
        if let Some(turn) = &mut self.turn_events {
            turn.keep(&message);
        }
        if self.events.len() == MAX_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(message);
    }

    fn poll(&mut self, pending: &[Value]) -> Result<VecDeque<Value>> {
        self.poll_link(pending, false).map(|(events, _)| events)
    }

    fn poll_link(&mut self, pending: &[Value], wait: bool) -> Result<(VecDeque<Value>, bool)> {
        let running = self.running.as_mut().ok_or_else(|| {
            Refusal::new("no-running-game", "start a game first, with the start tool")
        })?;
        match running {
            Connection::Owned(game) => {
                if let Some(ended) = game.exited()? {
                    self.running.take();
                    return Err(
                        Refusal::new("no-answer", format!("the game exited: {ended}")).into(),
                    );
                }
                poll_owned(&game.tools.bridge, pending)
            }
            Connection::Scene(scene) => {
                if let Some(why) = scene.ended()? {
                    self.running.take();
                    return Err(why.into());
                }
                poll_owned(&scene.tools.bridge, pending)
            }
            Connection::Attached { socket, client } => {
                poll_attached(*socket, client, pending, false, wait)
            }
        }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.close_running();
    }
}

fn poll_owned(bridge: &Bridge, pending: &[Value]) -> Result<(VecDeque<Value>, bool)> {
    bridge
        .poll(&json!({"client": "mcp", "requests": pending}))
        .map(|events| (events, false))
        .ok_or_else(|| "cannot open a dev link client".into())
}

fn poll_attached(
    socket: std::net::SocketAddr,
    client: &str,
    pending: &[Value],
    close: bool,
    wait: bool,
) -> Result<(VecDeque<Value>, bool)> {
    use std::io::Read as _;
    let body =
        json!({"client": client, "requests": pending, "close": close, "wait": wait}).to_string();
    let mut stream = std::net::TcpStream::connect_timeout(&socket, Duration::from_secs(2))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    write!(
        stream,
        "POST /poll HTTP/1.1\r\nHost: {socket}\r\nOrigin: http://{socket}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("malformed tools poll response")?;
    let mut parsed: Value = serde_json::from_slice(&response[split + 4..])?;
    let events = match parsed["events"].take() {
        Value::Array(events) => events.into(),
        _ => VecDeque::new(),
    };
    // Older owners do not park the request. Keep their client-side backoff.
    Ok((events, parsed["waited"] == true))
}

#[cfg(test)]
mod tests {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use serde_json::Value;

    use super::{CommandTable, Path, ProcessEnvironment, Session, json, tool_result};
    use crate::tools_page;

    /// A page in Chrome is away while it reloads. The agent's next request waits for it, and an
    /// agent that asks for the status hears it although the old page took the question along.
    #[test]
    fn the_first_request_after_a_reload_reaches_the_new_page() -> crate::Result<()> {
        let folder = std::env::temp_dir().join(format!("thrum-mcp-reload-{}", std::process::id()));
        let tools = tools_page::Server::start(&folder, true, &tools_page::Browser::default())?;
        let table = CommandTable::builtin_table()?;
        let environment = ProcessEnvironment::default();
        let mut session = Session::new(&table, &folder, &environment);
        let bridge = tools.bridge.clone();
        // One page's life: once `begins` has come it says hello, answers so many requests by its name, and is gone.
        let page = move |name: &'static str, begins: Box<dyn FnOnce() + Send>, answers: usize| {
            let bridge = bridge.clone();
            thread::spawn(move || {
                begins();
                bridge.joined();
                let mut told = String::new();
                for _ in 0..answers {
                    let asked = loop {
                        let asked = bridge.exchange(told.as_bytes());
                        told.clear();
                        if !asked.is_empty() {
                            break asked;
                        }
                        thread::sleep(Duration::from_millis(5));
                    };
                    let asked: Value = serde_json::from_str(&asked).expect("one request");
                    told =
                        json!({"id":asked["id"],"result":{"page":name,"asked":asked["request"]}})
                            .to_string();
                }
                bridge.exchange(told.as_bytes())
            })
        };
        let first = page("first", Box::new(|| ()), 1);
        first_exchange(&tools.bridge);
        let attached = session.attach(&json!({"tools_url": tools.address}))?;
        assert_eq!(attached["status"]["result"]["page"], "first");
        first.join().expect("the first page");

        // `thrum run` replaced the page, and the next one starts once the agent has asked.
        tools.bridge.reset();
        let (bridge, away) = (tools.bridge.clone(), Instant::now());
        let asked = move || {
            while !bridge.asked_since(away) {
                thread::sleep(Duration::from_millis(1));
            }
        };
        let second = page("second", Box::new(asked), 1);
        let answer = session.wire("status", json!({}))?;
        assert_eq!(answer["result"]["page"], "second", "{answer}");
        second.join().expect("the second page");

        // The player reloaded it by hand, and the page that went took a question along.
        let bridge = tools.bridge.clone();
        let taken = move || {
            while bridge.exchange(&[]).is_empty() {
                thread::sleep(Duration::from_millis(1));
            }
        };
        let third = page("third", Box::new(taken), 2);
        let answer = session.wire("status", json!({}))?;
        assert_eq!(answer["result"]["page"], "third", "{answer}");
        let answer = session.wire("census", json!({}))?;
        assert_eq!(answer["result"]["asked"], "census", "{answer}");
        third.join().expect("the third page");
        drop(session);
        drop(tools);
        crate::fs::remove_dir_all(folder)?;
        Ok(())
    }

    fn first_exchange(bridge: &tools_page::Bridge) {
        while !bridge.ready() {
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn only_a_picture_moves_png_bytes_to_image_content() {
        let reply = json!({"result":{"png":"value","submission":12}});
        let resource = tool_result("resource", reply.clone());
        assert_eq!(resource["structuredContent"], reply);
        assert!(resource["content"].get(1).is_none());
        let picture = tool_result("picture", reply);
        assert_eq!(
            picture["structuredContent"]["result"],
            json!({"submission":12})
        );
        assert_eq!(picture["content"][1]["type"], "image");
        assert_eq!(picture["content"][1]["data"], "value");
    }

    #[test]
    fn a_run_keeps_its_slots_and_is_heard_as_start_says() {
        let table = CommandTable::default_table().unwrap();
        let environment = ProcessEnvironment::default();
        let mut session = Session::new(&table, Path::new("/games/marble"), &environment);
        assert_eq!(session.players_things(&json!({})), [""; 0]);
        let asked = session.players_things(&json!({"slots": "fresh", "sound": true}));
        let folder = ["--thrum-slot-directory", "/games/marble/fresh"];
        assert_eq!(asked, [folder[0], folder[1], "--thrum-sound", "on"]);
        // A session with a folder of its own uses it until `start` names another.
        session.slots = Some("/session".into());
        let kept = session.players_things(&json!({"sound": false}));
        assert_eq!(kept, [folder[0], "/session", "--thrum-sound", "off"]);
        assert_eq!(session.players_things(&json!({"slots": "fresh"})), folder);
        // The player's own folder is for the launch to find.
        assert_eq!(session.players_things(&json!({"slots": "player"})), [""; 0]);
    }
}
