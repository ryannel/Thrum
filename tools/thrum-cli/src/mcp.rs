//! MCP stdio front end for the same broker as the tools page.

use std::{
    collections::VecDeque,
    io::{self, BufRead, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    ProcessEnvironment, Result,
    args::{GameCommand, Mode},
    command_table::{CommandTable, McpContext, McpRun},
    launch::{self, AgentGame},
    prepared_game, source,
    tools_page::Bridge,
};

mod experiment;
pub(crate) use experiment::motion;
pub(crate) mod schemas;
pub(super) mod trace;

const PROTOCOL: &str = "2025-11-25";
const POLL: Duration = Duration::from_millis(12);
const DEADLINE: Duration = Duration::from_secs(15);
/// How long a trace's replay may commit no tick before the tool gives up on it. A replay of any
/// length succeeds while it keeps committing ticks.
const TRACE_SILENCE: Duration = Duration::from_secs(15);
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
    let failed = result.get("error").is_some();
    let png = match name {
        "picture" => result.get_mut("result"),
        "experiment" if failed => result.pointer_mut("/running/frame"),
        _ => None,
    }
    .and_then(Value::as_object_mut)
    .and_then(|picture| picture.remove("png"));
    let mut pictures = Vec::new();
    pictures.extend(png);
    if name == "experiment"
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
            "tools/list" => json!({"tools": self.table.mcp_tool_schemas()}),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let Some(tool) = self.table.find_mcp(name) else {
                    return Some(rpc_error(id, -32602, "Unknown Thrum tool"));
                };
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let outcome = match tool.run {
                    McpRun::Builtin => self.call(name, arguments),
                    McpRun::Module(handler) => {
                        if arguments.is_object() {
                            let context = McpContext {
                                directory: self.game,
                                environment: self.environment,
                            };
                            handler(&context, &arguments).map_err(Into::into)
                        } else {
                            Err("expected tool arguments as an object".into())
                        }
                    }
                };
                match outcome {
                    Ok(result) => tool_result(name, result),
                    Err(error) => json!({"isError": true,
                        "content": [{"type": "text", "text": error.to_string()}]}),
                }
            }
            _ => return Some(rpc_error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn call(&mut self, name: &str, input: Value) -> Result<Value> {
        if !input.is_object() {
            return Err("expected tool arguments as an object".into());
        }
        let automatic = self.auto_reload
            && (name == "picture" || name == "time" && input["operation"] == "step");
        if name == "reload" || automatic {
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
                    || input.get("gpu").is_some() =>
            {
                return self.picture(&input);
            }
            "start" => return self.start(&input),
            "experiment" => return Ok(self.experiment(&input)),
            "trace_input" => return Ok(self.query_trace(&input)),
            "stop" => {
                let stopped = self.close_running();
                self.events.clear();
                return Ok(json!({"stopped": stopped}));
            }
            "check" => return Ok(self.check()),
            "inspect" => return Ok(crate::inspect::run_mcp(self.game, &input)),
            "log" => return Ok(json!({"errors": std::mem::take(&mut self.errors)})),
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
                "status" | "entities" | "entity" | "resource" | "input" | "picture"
                | "watch_entity",
                _,
            ) => name,
            ("settings", "list" | "") => "settings",
            ("settings", "set") => "set_setting",
            ("time", "pause") => "pause",
            ("time", "resume") => "resume",
            ("time", "step") => "step",
            ("time", "mark") => "mark",
            ("time", "rewind") => "rewind",
            ("profile", "start") => "watch_profile",
            ("profile", "stop") | ("unsubscribe", _) => "stop",
            ("edit", "component") => "set_component",
            ("edit", "resource") => "set_resource",
            ("edit", "spawn") => "spawn",
            ("edit", "despawn") => "despawn",
            ("network", "get" | "") => "network",
            ("network", "set") => "set_network",
            _ => return Err(format!("unknown operation for {name}").into()),
        };
        self.wire(request, input)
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
        let mut pending = Vec::new();
        if costs {
            let gpu = input["gpu"].as_bool().unwrap_or(true);
            pending.push(json!({"request":"frame_costs","operation":"start","gpu":gpu}));
        }
        pending.push(json!({"request":"picture","step":step}));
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
    fn batch(&mut self, pending: Vec<Value>) -> Result<Vec<Value>> {
        let timeout = if pending.len() == 1 && pending[0]["request"] == "await_edits" {
            WATCH_WAIT
        } else if pending.len() == 1 && pending[0]["request"] == "trace_prepare" {
            self.environment.trace_silence.unwrap_or(TRACE_SILENCE)
        } else {
            DEADLINE
        };
        self.collect_replies(pending, timeout)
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
                if message["event"] == "disconnected" && requests == "status" {
                    self.remember(message);
                    return Err("the game disconnected before answering status".into());
                }
                if message.get("error_code").is_some() {
                    if self.errors.len() == MAX_EVENTS {
                        self.errors.pop_front();
                    }
                    self.errors.push_back(message.clone());
                }
                if message.get("event").is_none()
                    && let Some(id) = message["id"].as_u64()
                    && let Some(index) = id.checked_sub(first).and_then(|i| usize::try_from(i).ok())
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
                    return Err("timed out waiting for the thrum run watcher to finish its source scan and cooked publication".into());
                }
                if requests == "status" {
                    return Err("the game did not answer status. A Mac window needs an active display to draw. For a watched window, restore the display and attach to the same thrum run again.".into());
                }
                if let Some(asked) = asked {
                    let reached = reached.map_or_else(
                        || "reported no tick".to_owned(),
                        |tick| format!("reached tick {tick}"),
                    );
                    return Err(format!(
                        "the replay {reached} of the tick {asked} asked for, and committed no tick for {:.1} s",
                        deadline.as_secs_f64()
                    )
                    .into());
                }
                return Err(format!("the game did not answer {requests}").into());
            }
            match &self.running {
                Some(Connection::Owned(game)) => game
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

    fn check(&self) -> Value {
        let command = GameCommand {
            mode: Mode::Check,
            mcp: true,
            json: true,
            ..GameCommand::default()
        };
        match prepared_game(
            self.game,
            &command,
            None,
            self.environment,
            |cargo, output, _| {
                let digest = crate::rules::check(cargo, output)?;
                Ok(json!({
                    "success": true,
                    "digest": digest,
                    "findings": [],
                    "sheet_slots": cargo.assets.sheet_slots_json(),
                }))
            },
        ) {
            Ok(result) => result,
            Err(error) => serde_json::from_str(&error.to_string()).unwrap_or_else(|_| {
                json!({"success": false, "findings": [{
                    "code": "startup-refused", "message": error.to_string()
                }]})
            }),
        }
    }

    fn start(&mut self, input: &Value) -> Result<Value> {
        self.start_game(input, None, None)
    }

    fn start_game(
        &mut self,
        input: &Value,
        replay: Option<&Path>,
        owner: Option<&AgentGame>,
    ) -> Result<Value> {
        if self.running.is_some() {
            return Err("stop the current game before starting another".into());
        }
        self.experiments = experiment::History::default();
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
        if target == "attach" {
            let (address, timeout) = attachment(self.game, input)?;
            let socket: std::net::SocketAddr = address
                .trim_end_matches('/')
                .strip_prefix("http://")
                .and_then(|host| host.parse().ok())
                .filter(|socket: &std::net::SocketAddr| socket.ip().is_loopback())
                .ok_or("tools_url must be a loopback http:// address")?;
            self.generation += 1;
            let client = format!("mcp-attach-{}-{}", std::process::id(), self.generation);
            self.running = Some(Connection::Attached { socket, client });
            return match self.first_status(timeout) {
                Ok(status) => {
                    self.inspect_live = status["result"]["recording"]["inspect"] == true;
                    self.target = if status["result"]["adapter"]["backend"] == "BrowserWebGpu" {
                        Mode::Web
                    } else {
                        Mode::Offscreen
                    };
                    Ok(json!({
                        "session": self.generation,
                        "target": target,
                        "tools": address,
                        "status": status,
                    }))
                }
                Err(error) => {
                    self.close_running();
                    Err(error)
                }
            };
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
            command
                .game_args
                .extend(["--thrum-dev-session".into(), target.into()]);
            if let Some(slots) = &self.slots {
                command
                    .game_args
                    .extend(["--thrum-slot-directory".into(), slots.display().to_string()]);
            }
        }
        if let Some(path) = replay {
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
        let retained = owner
            .map(|live| live.replay_accepted(&command))
            .transpose()?
            .flatten();
        let game = if let Some(retained) = retained {
            retained
        } else {
            let mut game = prepared_game(
                self.game,
                &command,
                None,
                self.environment,
                |cargo, path, _| launch::agent_game(cargo, &command, path),
            )?;
            game.wait_for_link()?;
            game
        };
        self.generation += 1;
        let tools = game.tools.address.clone();
        self.running = Some(Connection::Owned(Box::new(game)));
        let first = crate::stages::time("open_ms", || {
            self.first_status(if mode == Mode::Mac {
                Duration::from_secs(45)
            } else {
                DEADLINE
            })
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

    fn close_running(&mut self) -> bool {
        self.experiments = experiment::History::default();
        match self.running.take() {
            None => false,
            Some(Connection::Owned(_)) => true,
            Some(Connection::Attached { socket, client }) => {
                drop(poll_attached(socket, &client, &[], true, false));
                true
            }
        }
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
        match self.running.as_mut().ok_or("start a game first")? {
            Connection::Owned(game) => {
                if let Some(status) = game.exited()? {
                    self.running.take();
                    return Err(format!("the game exited: {status}").into());
                }
                let bridge: &Bridge = &game.tools.bridge;
                bridge
                    .poll(&json!({"client": "mcp", "requests": pending}))
                    .map(|events| (events, false))
                    .ok_or_else(|| "cannot open a dev link client".into())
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
    use super::tool_result;
    use serde_json::json;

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
}
