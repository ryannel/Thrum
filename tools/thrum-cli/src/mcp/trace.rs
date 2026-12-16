//! CLI and MCP share one recording query and the ordinary paused game broker.
//! A separate replay owns its display, world, save backend and submissions.
mod pixels;
use super::{Mode, ProcessEnvironment, Session, Value, json};
use crate::Result;
use std::{
    fs,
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
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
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
            Err(error) => serde_json::from_str::<Value>(&error.to_string())
                .ok()
                .filter(|v| v.get("error_code").is_some())
                .unwrap_or_else(|| refusal("T0902", error.to_string())),
        }
    }

    fn trace_run(&mut self, query: &Value) -> Result<Value> {
        let Some(tick) = query["tick"].as_u64().filter(|n| *n > 0) else {
            return Ok(refusal(
                "T0901",
                "Choose a positive committed tick after the recording root.",
            ));
        };
        let width = query.get("width").map_or(Some(960), Value::as_u64);
        let height = query.get("height").map_or(Some(540), Value::as_u64);
        if !matches!((width, height), (Some(1..=16384), Some(1..=16384)))
            || query
                .get("input")
                .is_some_and(|s| !s.as_str().is_some_and(valid_shape))
        {
            return Ok(refusal(
                "T0903",
                "Use key:Space, pad:South, click:420,260 or touch:180,640 and positive viewport dimensions.",
            ));
        }
        if query.get("pictures").is_some_and(|v| !v.is_boolean()) {
            return Ok(refusal("T0903", "pictures must be a boolean."));
        }
        let export;
        let path = if let Some(source) = query.get("recording") {
            let Some(name) = source.as_str() else {
                return Ok(refusal("T0902", "Choose a recording file."));
            };
            self.game.join(name)
        } else {
            if self.running.is_none() {
                return Ok(refusal("T0902", "Start a game or supply a recording."));
            }
            export = self.export(tick)?;
            export.0.clone()
        };
        if !path.is_file() || path.metadata()?.len() > 128 * 1024 * 1024 {
            return Ok(refusal(
                "T0902",
                format!("{} is unavailable or exceeds 128 MiB", path.display()),
            ));
        }
        let target = match query["target"].as_str() {
            Some("chrome-webgpu") => "chrome-webgpu",
            None if self.target == Mode::Web => "chrome-webgpu",
            None | Some("mac-metal" | "offscreen") => "offscreen",
            _ => return Ok(refusal("T0903", "Choose chrome-webgpu or offscreen.")),
        };
        let mut replay = Session::new(self.game, self.environment);
        let started = replay.start_game(
            &json!({"target":target,"width":width,"height":height}),
            Some(&path),
        )?;
        let mut request = json!({"tick":tick,"viewport":[width,height]});
        if let Some(input) = query.get("input") {
            request["input"] = input.clone();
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
        if let Some(before) = before {
            let after = replay.picture_at(tick)?;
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
        let mut reply = self.wire("picture", json!({}))?;
        if let Some(message) = reply["error"].as_str() {
            return Err(message.to_owned().into());
        }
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
}

fn valid_shape(s: &str) -> bool {
    match s.split_once(':') {
        Some(("key" | "pad", name)) => {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        Some(("click" | "touch", point)) => point.split_once(',').is_some_and(|(x, y)| {
            [x, y]
                .into_iter()
                .all(|v| v.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0))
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
            "--message-format=json" | "--message-format=text" => {}
            "--message-format" => {
                if !matches!(args.next().map(String::as_str), Some("json" | "text")) {
                    return Err(refusal("T0903", "Use --message-format json or text."));
                }
            }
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
    if query.get("recording").is_none() {
        return Err(refusal("T0902", "Choose a saved .thrum-rec recording."));
    }
    Ok((query, pictures))
}

pub(crate) fn cli(
    game: &Path,
    env: &ProcessEnvironment,
    args: &[String],
    as_json: bool,
) -> Result<()> {
    let (result, pictures) = match options(args) {
        Ok((query, pictures)) => (Session::new(game, env).query_trace(&query), pictures),
        Err(error) => (error, None),
    };
    if result.get("error").is_some() {
        return Err(if as_json {
            result.to_string()
        } else {
            format!(
                "{} {}",
                result["error_code"].as_str().unwrap_or_default(),
                result["error"].as_str().unwrap_or_default()
            )
        }
        .into());
    }
    let mut report = result["result"].clone();
    if let Some(directory) = pictures {
        pixels::write(&mut report["screen"]["pixels"], &directory)?;
    }
    let mut out = io::stdout().lock();
    if as_json {
        writeln!(out, "{report}")?;
    } else {
        writeln!(
            out,
            "Tick {}  {}  {}",
            report["tick"],
            report["routing"]["source"].as_str().unwrap_or_default(),
            report["digest"].as_str().unwrap_or_default()
        )?;
        for route in report["routing"]["events"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "  {} {} {}",
                route["disposition"].as_str().unwrap_or_default(),
                route["label"]
                    .as_str()
                    .or(route["modal"].as_str())
                    .unwrap_or_default(),
                route["sampling"].as_str().unwrap_or_default()
            )?;
        }
        for rule in report["rules"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "  {}  {}  {} writes",
                rule["rule"].as_str().unwrap_or_default(),
                rule["skip"].as_str().unwrap_or("ran"),
                rule["changes"].as_array().map_or(0, Vec::len)
            )?;
        }
        for change in report["screen"]["changes"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "  Changed {}",
                change["path"].as_str().unwrap_or_default()
            )?;
        }
        if let Some(pixels) = report["screen"].get("pixels") {
            writeln!(
                out,
                "  {} changed pixels  {}",
                pixels["changed_pixels"], pixels["bounds"]
            )?;
        }
    }
    Ok(())
}
