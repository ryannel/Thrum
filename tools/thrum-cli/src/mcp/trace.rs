//! CLI and MCP share one recording query and the ordinary paused game broker.
//! A separate replay owns its display, world, save backend and submissions.
mod pixels;
use super::{Mode, ProcessEnvironment, Session, Value, json};
use crate::fs;
use crate::{Result, refusal::Refusal};
use std::{
    io::{self, Write as _},
    path::{Path, PathBuf},
};

fn refusal(code: &str, message: impl Into<String>) -> Value {
    json!({"error_code":code,"error":message.into()})
}

struct Export(PathBuf);
impl Drop for Export {
    fn drop(&mut self) {
        let _removed = fs::remove_file(&self.0);
    }
}

impl Session<'_> {
    /// Export only while the live broker owns the run. The transfer is split
    /// into bounded replies and pinned to one immutable serialized recording.
    fn export(&mut self, tick: u64) -> Result<Export> {
        let directory = self.game.join("target");
        fs::create_dir_all(&directory)?;
        let path = directory.join(format!(
            ".trace-{}-{}.thrum-rec",
            std::process::id(),
            self.serial
        ));
        let mut file = fs::open_as(&path, fs::File::options().create_new(true).write(true))?;
        let export = Export(path);
        let mut offset = 0;
        loop {
            let reply = self.wire("trace_recording", json!({"offset":offset,"tick":tick}))?;
            if reply.get("error").is_some() {
                return Err(reply.to_string().into());
            }
            let fragment = reply["result"]["fragment"]
                .as_str()
                .ok_or("missing recording fragment")?;
            file.write_all(fragment.as_bytes())?;
            offset += fragment.len();
            if offset > 128 * 1024 * 1024 {
                return Err("recording exceeds 128 MiB".into());
            }
            if reply["result"]["complete"] == true {
                break;
            }
            if fragment.is_empty() {
                return Err("incomplete recording transfer".into());
            }
        }
        Ok(export)
    }

    pub(super) fn query_trace(&mut self, query: &Value) -> Value {
        match self.trace_run(query) {
            Ok(result) => result,
            Err(error) => match crate::refusal::document(error.as_ref()) {
                told if told["error_code"] == "refused" => refusal("T0902", error.to_string()),
                told => told,
            },
        }
    }

    fn trace_range(&mut self, query: &Value, tick: u64) -> Result<Value> {
        let Some(ticks) = query["ticks"]
            .as_u64()
            .filter(|n| (1..=120).contains(n) && tick.checked_add(n.saturating_sub(1)).is_some())
        else {
            return Ok(refusal(
                "T0901",
                "Choose 1 to 120 consecutive ticks inside the retained recording.",
            ));
        };
        if [
            "input",
            "recording",
            "width",
            "height",
            "target",
            "costs",
            "x",
            "y",
        ]
        .iter()
        .any(|field| query.get(field).is_some())
            || query.get("pictures").is_some_and(|v| v != false)
        {
            return Ok(refusal(
                "T0903",
                "For a live action range send only tick and ticks. Omit ticks for a detailed trace.",
            ));
        }
        if self.running.is_none() || !self.inspect_live {
            return Ok(refusal(
                "T0902",
                "Start or attach to a solo game with recording.inspect before requesting a range.",
            ));
        }
        let mut reply = self.wire("trace_range", json!({"tick":tick,"ticks":ticks}))?;
        if let Some(plan) = super::experiment::recorded_plan(&reply["result"]) {
            reply["result"]["experiment"] = plan;
        }
        Ok(reply)
    }

    fn trace_run(&mut self, query: &Value) -> Result<Value> {
        if let Some(refused) = misfit(query) {
            return Ok(refused);
        }
        let tick = query["tick"].as_u64().unwrap_or_default();
        if query.get("ticks").is_some() {
            return self.trace_range(query, tick);
        }
        let [width, height] = viewport(query).ok_or("a viewport of 1 to 16384 pixels")?;
        if query["live"] == true && self.running.is_none() {
            let attached = self.start(json!({"target":"attach"}))?;
            if attached["status"].get("error").is_some() {
                return Ok(attached["status"].clone());
            }
        }
        let target = match query.get("target").map(Value::as_str) {
            Some(Some("chrome-webgpu")) => "chrome-webgpu",
            None if self.target == Mode::Web => "chrome-webgpu",
            _ => "offscreen",
        };
        let mut request = json!({"tick":tick,"viewport":[width,height]});
        if let Some(input) = query.get("input") {
            request["input"] = input.clone();
        }
        if self.running.is_some()
            && self.inspect_live
            && query["pictures"] != true
            && query["costs"] != true
            && pointed(query).is_none()
            && query.get("recording").is_none()
            && (target == "chrome-webgpu") == (self.target == Mode::Web)
        {
            let mut answer = self.wire("trace_inspect", request)?;
            if answer.get("error").is_none() {
                answer["tick"] = tick.into();
                answer["result"]["target"] = target.into();
            }
            return Ok(answer);
        }
        let export;
        let path = if let Some(source) = query.get("recording") {
            let Some(name) = source.as_str() else {
                return Ok(refusal("T0902", "Choose a recording file."));
            };
            crate::metadata::game_folder(self.game)?;
            self.game.join(name)
        } else {
            if self.running.is_none() {
                return Ok(refusal("T0902", "Start a game or supply a recording."));
            }
            export = self.export(tick)?;
            export.0.clone()
        };
        if !path.is_file() || fs::metadata(&path)?.len() > 128 * 1024 * 1024 {
            return Ok(refusal(
                "T0902",
                format!("{} is unavailable or exceeds 128 MiB", path.display()),
            ));
        }
        let owner = match &self.running {
            Some(super::Connection::Owned(game)) if query.get("recording").is_none() => {
                Some(game.as_ref())
            }
            _ => None,
        };
        let mut replay = Session::new(self.table, self.game, self.environment);
        let started = replay.start_game(
            &json!({"target":target,"width":width,"height":height}),
            &super::Purpose {
                replay: Some(&path),
                owner,
                ..super::Purpose::default()
            },
        )?;
        if target == "chrome-webgpu" {
            // A page fetches its models, and only then can the people of the replay walk.
            let _start = replay.wire("picture", json!({}))?;
        }
        let prepared = replay.wire("trace_prepare", request)?;
        if prepared.get("error").is_some() {
            return Ok(prepared);
        }
        let before = if query["pictures"] == true {
            Some(replay.picture_at(tick - 1)?)
        } else {
            None
        };
        let mut result = replay.wire("trace_commit", json!({}))?;
        if result.get("error").is_some() {
            return Ok(result);
        }
        let after = if query["costs"] == true {
            let picture = replay.picture(&json!({"costs": true}))?;
            if let Some(message) = picture["error"].as_str() {
                return Err(message.to_owned().into());
            }
            result["result"]["costs"] = picture["costs"].clone();
            Some(checked_picture(picture, tick)?)
        } else if before.is_some() {
            Some(replay.picture_at(tick)?)
        } else {
            None
        };
        if let Some([x, y]) = pointed(query) {
            let mut pixel = replay.wire("pixel", json!({"x": x, "y": y, "parts": false}))?;
            if let Some(message) = pixel["error"].as_str() {
                return Err(message.to_owned().into());
            }
            result["result"]["pixel"] = pixel["result"].take();
        }
        if let (Some(before), Some(after)) = (before, after) {
            result["result"]["screen"]["pixels"] = pixels::pair(before, after)?;
        }
        result["session"] = self.generation.into();
        result["result"]["target"] = target.into();
        if let Some(adapter) = started["status"]["result"].get("adapter") {
            result["result"]["adapter"] = adapter.clone();
        }
        Ok(result)
    }

    fn picture_at(&mut self, tick: u64) -> Result<Value> {
        let reply = self.wire("picture", json!({}))?;
        if let Some(message) = reply["error"].as_str() {
            return Err(message.to_owned().into());
        }
        checked_picture(reply, tick)
    }
}

fn checked_picture(mut reply: Value, tick: u64) -> Result<Value> {
    let image = reply["result"].take();
    if image["newer_tick"] != tick || image["fraction"].as_f64() != Some(1.0) {
        return Err(format!(
            "T2 submitted tick {} at fraction {}, expected {tick} at 1.0",
            image["newer_tick"], image["fraction"]
        )
        .into());
    }
    Ok(image)
}

fn viewport(query: &Value) -> Option<[u32; 2]> {
    let side = |axis: &str, default| {
        query
            .get(axis)
            .map_or(Some(default), Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (1..=16384).contains(n))
    };
    Some([side("width", 960)?, side("height", 540)?])
}

/// Why a query cannot be asked of any recording, read before anything runs.
fn misfit(query: &Value) -> Option<Value> {
    if query["tick"].as_u64().is_none_or(|tick| tick == 0) {
        return Some(refusal(
            "T0901",
            "Choose a positive committed tick after the recording root.",
        ));
    }
    if query.get("ticks").is_some() {
        // A range takes no viewport, input or picture, and says so itself.
        return None;
    }
    let Some(extent) = viewport(query) else {
        return Some(refusal(
            "T0903",
            "Use a viewport of 1 to 16384 pixels per side.",
        ));
    };
    if query
        .get("input")
        .is_some_and(|s| !s.as_str().is_some_and(|s| valid_shape(s, extent)))
    {
        return Some(refusal(
            "T0903",
            "Use key:Space, pad:South, click:420,260 or touch:180,640 and positive viewport dimensions.",
        ));
    }
    if query.get("target").is_some_and(|target| {
        !matches!(
            target.as_str(),
            Some("chrome-webgpu" | "mac-metal" | "offscreen")
        )
    }) {
        return Some(refusal("T0903", "Choose chrome-webgpu or offscreen."));
    }
    let axes = [query.get("x"), query.get("y")];
    if axes != [None, None]
        && pointed(query).is_none_or(|at| at[0] >= extent[0] || at[1] >= extent[1])
    {
        return Some(refusal(
            "T0903",
            "Give both x and y, inside the replay's width and height.",
        ));
    }
    ["pictures", "costs"]
        .into_iter()
        .find(|field| query.get(field).is_some_and(|v| !v.is_boolean()))
        .map(|field| refusal("T0903", format!("{field} must be a boolean.")))
}

/// The pixel that a query asks about.
fn pointed(query: &Value) -> Option<[u32; 2]> {
    let axis = |name: &str| u32::try_from(query.get(name)?.as_u64()?).ok();
    Some([axis("x")?, axis("y")?])
}

fn valid_shape(s: &str, extent: [u32; 2]) -> bool {
    match s.split_once(':') {
        Some(("key" | "pad", name)) => {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        Some(("click" | "touch", point)) => point.split_once(',').is_some_and(|(x, y)| {
            [x, y].into_iter().zip(extent).all(|(v, max)| {
                v.parse::<f64>()
                    .is_ok_and(|n| (0.0..f64::from(max)).contains(&n))
            })
        }),
        _ => false,
    }
}

fn options(args: &[String]) -> std::result::Result<(Value, Option<PathBuf>), Value> {
    let mut args = args.iter();
    let mut query = json!({});
    let mut pictures = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--web" => query["target"] = json!("chrome-webgpu"),
            "--live" if query.get("live").is_none() => query["live"] = true.into(),
            "--costs" => query["costs"] = json!(true),
            "--pictures" | "--tick" | "--input" | "--width" | "--height" => {
                let code = if arg == "--tick" { "T0901" } else { "T0903" };
                let Some(value) = args.next().filter(|s| !s.starts_with("--")) else {
                    return Err(refusal(code, format!("{arg} needs a value")));
                };
                match arg.as_str() {
                    "--pictures" => {
                        query["pictures"] = json!(true);
                        pictures = Some(PathBuf::from(value));
                    }
                    "--input" => query["input"] = json!(value),
                    number => {
                        query[&number[2..]] =
                            value.parse::<u64>().map(Value::from).map_err(|_| {
                                refusal(code, format!("{arg} requires a positive integer"))
                            })?;
                    }
                }
            }
            file if !file.starts_with('-') && query.get("recording").is_none() => {
                query["recording"] = json!(file);
            }
            _ => return Err(refusal("T0903", format!("unexpected trace argument {arg}"))),
        }
    }
    if query.get("recording").is_some() == query.get("live").is_some() {
        return Err(refusal(
            "T0902",
            "Choose one saved .thrum-rec recording or --live.",
        ));
    }
    Ok((query, pictures))
}

/// The query a command line asks, once it can be asked of some recording.
fn asked(args: &[String]) -> std::result::Result<(Value, Option<PathBuf>), Value> {
    let (query, pictures) = options(args)?;
    misfit(&query).map_or(Ok((query, pictures)), Err)
}

/// Why `thrum trace` refuses these options, read without a game.
pub(crate) fn option_refusal(args: &[String]) -> Option<String> {
    asked(args).err().map(|error| error.to_string())
}

pub(crate) fn cli(
    table: &crate::command_table::CommandTable,
    game: &Path,
    env: &ProcessEnvironment,
    args: &[String],
    as_json: bool,
    out: &mut dyn io::Write,
) -> Result<()> {
    let refused = |mut document: Value| {
        // In text, the book's code leads, since nothing else shows it.
        if !as_json
            && let (Some(code), Some(message)) =
                (document["error_code"].as_str(), document["error"].as_str())
            && code.starts_with('T')
            && !message.starts_with(code)
        {
            document["error"] = format!("{code} {message}").into();
        }
        Refusal::told(document)
    };
    let (query, pictures) = asked(args).map_err(|document| refused(document).misread())?;
    let result = Session::new(table, game, env).query_trace(&query);
    if result.get("error").is_some() {
        return Err(refused(result).into());
    }
    let mut report = result["result"].clone();
    if let Some(directory) = pictures {
        pixels::write(&mut report["screen"]["pixels"], &directory)?;
    }
    if as_json {
        report["success"] = true.into();
        writeln!(out, "{report}")?;
    } else {
        explain(out, &report)?;
    }
    Ok(())
}

// Keep a plain trace useful without a JSON viewer. Name the reader and show
// the old and new values at the rule barrier, before another rule can write.
fn explain(out: &mut dyn io::Write, report: &Value) -> io::Result<()> {
    let routing = &report["routing"];
    writeln!(
        out,
        "Tick {}  {}  {}",
        report["tick"],
        routing["source"].as_str().unwrap_or_default(),
        report["digest"].as_str().unwrap_or_default()
    )?;
    if routing["source"] == "probe" {
        writeln!(
            out,
            "  Simulated input. Recorded digest {}",
            report["recorded_digest"].as_str().unwrap_or_default()
        )?;
    }
    for route in routing["events"].as_array().into_iter().flatten() {
        let label = route["label"]
            .as_str()
            .or(route["modal"].as_str())
            .unwrap_or_default();
        write!(
            out,
            "  {}  {}",
            route["event"],
            route["disposition"].as_str().unwrap_or_default()
        )?;
        if !label.is_empty() {
            write!(out, "  {label}")?;
        }
        if let Some(node) = route["node"].as_u64() {
            write!(out, " (node {node})")?;
        }
        if let Some(sampling) = route["sampling"].as_str() {
            write!(out, "  {sampling}")?;
        }
        writeln!(out)?;
    }
    for action in routing["handlers"].as_array().into_iter().flatten() {
        if let Some(handler) = action["handler"].as_str() {
            writeln!(out, "  Frame  {handler}")?;
        } else {
            writeln!(out, "    {action}")?;
        }
    }
    for rule in report["rules"].as_array().into_iter().flatten() {
        writeln!(
            out,
            "  {}  {}",
            rule["rule"].as_str().unwrap_or_default(),
            rule["skip"].as_str().unwrap_or("ran")
        )?;
        for query in rule["queries"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "    {}  matched {} of {}",
                query["name"].as_str().unwrap_or_default(),
                query["matched"],
                query["of"]
            )?;
        }
        for events in rule["events"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "    {}  {} waiting",
                events["name"].as_str().unwrap_or_default(),
                events["waiting"]
            )?;
        }
        if let Some(why) = rule["why"].as_str() {
            writeln!(out, "    Changed nothing. {why}")?;
        }
        for reader in rule["reads"].as_array().into_iter().flatten() {
            let kind = reader["kind"].as_str().unwrap_or_default();
            if let Some(ty) = reader["map"].as_str().or(reader["type"].as_str()) {
                write!(out, "    Read {kind}  {ty}  seat {}", reader["seat"])?;
                if reader["bound_fields"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty())
                {
                    write!(out, "  bindings {}", reader["bound_fields"])?;
                }
                writeln!(out)?;
            } else {
                writeln!(out, "    Read {reader}")?;
            }
        }
        for change in rule["changes"].as_array().into_iter().flatten() {
            if let Some(path) = change["path"].as_str() {
                writeln!(
                    out,
                    "    {path}  {} -> {}",
                    change["before"], change["after"]
                )?;
            } else {
                writeln!(out, "    {change}")?;
            }
        }
    }
    for change in report["screen"]["changes"].as_array().into_iter().flatten() {
        writeln!(
            out,
            "  Changed {}",
            change["path"].as_str().unwrap_or_default()
        )?;
    }
    if let Some(costs) = report.get("costs") {
        writeln!(
            out,
            "  Frame costs  session {} submission {}  {}  host tick {} ns  GPU {}  {} world rows",
            costs["session"],
            costs["submission"],
            costs["state"].as_str().unwrap_or_default(),
            costs["host"]["tick"]["ns"],
            costs["gpu"]["state"].as_str().unwrap_or_default(),
            costs["sprites"]["world_rows"],
        )?;
    }
    if let Some(pixels) = report["screen"].get("pixels") {
        writeln!(
            out,
            "  {} changed pixels  {}",
            pixels["changed_pixels"], pixels["bounds"]
        )?;
        for side in ["before", "after"] {
            if let Some(path) = pixels[side]["path"].as_str() {
                writeln!(out, "    {side}  {path}")?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_trace_names_the_input_reader_and_its_isolated_write() {
        let report = serde_json::json!({"tick":12,"digest":"edited","recorded_digest":"old","routing":{"source":"probe","handlers":[{"handler":"game::port"}],
        "events":[{"event":{"Key":["Enter",true]},"disposition":"activated","label":"Set sail","node":8}]},
        "rules":[{"rule":"game::steer","skip":null,"reads":[{"kind":"Inputs","map":"game::Pilot","seat":0,"bound_fields":["dock"]}],
        "changes":[{"path":"resource/Cargo","before":{"ammo":3},"after":{"ammo":2}}]},{"rule":"game::wait","skip":"paused"},
        {"rule":"game::thaw","skip":null,"queries":[{"name":"parameter 1 (Query<&Ice>)","matched":0,"of":3}],
        "why":"`parameter 1 (Query<&Ice>)` matched none of 3 entities: 3 of 3 are without Ice."}],
        "screen":{"changes":[],"pixels":{"changed_pixels":0,"bounds":null}}});
        let mut bytes = Vec::new();
        super::explain(&mut bytes, &report).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        for part in [
            "Tick 12",
            "Recorded digest old",
            "activated  Set sail (node 8)",
            "game::port",
            "game::steer",
            "Read Inputs  game::Pilot  seat 0",
            r#"bindings ["dock"]"#,
            r#"resource/Cargo  {"ammo":3} -> {"ammo":2}"#,
            "game::wait  paused",
            "parameter 1 (Query<&Ice>)  matched 0 of 3",
            "Changed nothing. `parameter 1 (Query<&Ice>)` matched none",
            "0 changed pixels",
        ] {
            assert!(text.contains(part), "{text}");
        }
    }
}
