//! One admission and promotion path for an explicitly reloaded MCP game
//! and the automatic watcher in thrum run.
mod replay;

use super::{AgentGame, GameCommand, Mode, Program, Result, changes, mac_reload, native_two_part};
use crate::{
    catalog::{self, Assets},
    metadata,
    rules::{Cargo, CheckedBy, warm},
    tools_page::Bridge,
};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

pub(super) struct Live {
    base: PathBuf,
    /// The checkout whose own example this is.
    legacy: Option<PathBuf>,
    command: GameCommand,
    compiler: OsString,
    web: Option<crate::web_tool::Tool>,
    path: Option<OsString>,
    engine: crate::engine::Settings,
    output: PathBuf,
    changes: changes::Changes,
    pub(super) accepted: changes::Edition,
    assets: Assets,
    drawn: u64,
    attempted: u64,
    generation: u64,
    // A Mac library embeds the shader inventory from its build. A later
    // WGSL-only promotion is installed separately on a replay device.
    native_shaders: Option<Value>,
    native_effects: Option<Value>,
    /// How often the program had started again when it was last given those.
    started: usize,
}

fn elapsed(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

impl Live {
    pub(super) fn new(
        cargo: &Cargo<'_>,
        command: &GameCommand,
        output: &std::path::Path,
    ) -> Result<Self> {
        let mut changes = changes::Changes::new(cargo)?;
        let accepted = changes.read(command.mcp && cargo.web.is_none())?;
        let drawn = cargo.assets.head()?.map_or(0, |head| head.generation);
        Ok(Self {
            base: cargo.directory.into(),
            legacy: cargo.legacy.map(Into::into),
            command: command.clone(),
            compiler: cargo.compiler.clone(),
            web: cargo.web.clone(),
            path: cargo.path.clone(),
            engine: cargo.engine.clone(),
            output: output.into(),
            changes,
            accepted,
            assets: cargo.assets.clone(),
            drawn,
            attempted: drawn,
            generation: 1,
            native_shaders: None,
            native_effects: None,
            started: 0,
        })
    }

    pub(super) fn verify_start(&self) -> Result<()> {
        self.changes.verify(&self.accepted, changes::Check::Startup)
    }

    /// A program that was started again has the shaders of its build. Give it those saved since.
    fn give_again(&mut self, host: &mut AgentGame) -> Result<()> {
        // Whatever was saved, a rule that hangs would keep it out.
        if let Some(program) = &host.program {
            program.free()?;
        }
        let started = host.program.as_ref().map_or(0, Program::started_again);
        if started == self.started {
            return Ok(());
        }
        self.started = started;
        // It waits for a correction, which may be the code that it has.
        host.code_unconfirmed = true;
        if let Some(program) = &host.program {
            program.connected()?;
        }
        if let Some(shaders) = &self.native_shaders {
            request(
                &host.tools.bridge,
                json!({"request":"reload_shader","shaders":shaders}),
            )?;
        }
        if let Some(effects) = &self.native_effects {
            request(
                &host.tools.bridge,
                json!({"request":"reload_effects","effects":effects}),
            )?;
        }
        Ok(())
    }

    fn promote(&mut self, host: &mut AgentGame) -> Result<Value> {
        let started = Instant::now();
        self.give_again(host)?;
        let watch = &host.watch;
        let legacy = self.legacy.clone();
        let graph = {
            let _gate = watch.admission();
            metadata::matched(&self.base, legacy.as_deref())?
        };
        let project = Cargo {
            directory: &self.base,
            game: metadata::package(&graph, &self.base)?,
            metadata: &graph,
            assets: &self.assets,
            legacy: legacy.as_deref(),
            structured_findings: true,
            agent: self.command.mcp,
            launch_jobs: None,
            web: self.web.clone(),
            compiler: self.compiler.clone(),
            path: self.path.clone(),
            engine: self.engine.clone(),
        };
        self.changes.retarget(&project)?;
        let keep_records = self.accepted.records.is_some();
        let mut next = self.changes.read(keep_records)?;
        let mut plan = next.since(&self.accepted);
        // A late reply can leave the host on a different program even
        // when a revert exactly matches the last confirmed source.
        plan.code |= host.code_unconfirmed;
        let scenery = self.base.join(catalog::SCENERY);
        let held = plan.world.then(|| crate::fs::read(&scenery).ok()).flatten();
        let assets = if plan.code {
            let _gate = watch.admission();
            let assets = self.assets.refresh(&self.base, true)?;
            next = self.changes.read(keep_records)?;
            Some(assets)
        } else if plan.world {
            // The running game reads what stands where. Its names in Rust wait for the next build.
            let _gate = watch.admission();
            let assets = self.assets.refresh(&self.base, true)?;
            next = self.changes.read(keep_records)?;
            Some(assets)
        } else {
            None
        };
        let cargo = Cargo {
            assets: assets.as_ref().unwrap_or(&self.assets),
            ..project
        };
        let cook = Instant::now();
        let head = cargo.assets.synchronized(watch)?;
        let generation = head.map_or(0, |h| h.generation);
        self.attempted = generation;
        let art = generation > self.drawn;
        let cook_ms = elapsed(cook);
        let promotion = if plan.code {
            self.generation += 1;
            host.tools.bridge.source_built(false);
            let promotion = match promote_code(host, &cargo, self, &next) {
                Err(why) if mac_reload::link_again(&*why) => {
                    self.generation += 1;
                    promote_code(host, &cargo, self, &next)?
                }
                result => result?,
            };
            host.tools.bridge.source_built(true);
            self.native_shaders = None;
            self.native_effects = None;
            promotion
        } else {
            let promoted = promote_data(
                host,
                &self.base,
                &plan,
                &mut self.native_shaders,
                &mut self.native_effects,
            );
            if let (Err(_), Some(held)) = (&promoted, &held) {
                // The game goes on with what it had, and so does a replay beside it.
                crate::fs::write(&scenery, held)?;
            }
            promoted?
        };
        let status = if promotion.reply["waiting_for_tab"] == true {
            Value::Null
        } else {
            drawn(
                &host.tools.bridge,
                if cargo.assets.has_sheets() {
                    head
                } else {
                    None
                },
            )?
        };
        let reloaded = [
            ("assets", art),
            ("shaders", plan.shaders),
            ("effects", plan.effects),
            ("content", plan.content),
            ("code", plan.code),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect::<Vec<_>>();
        let reply = promotion.result(&status, started, cook_ms, &reloaded);
        if let Some(assets) = assets {
            self.assets = assets;
        }
        self.drawn = generation;
        self.accepted = next;
        host.code_unconfirmed = false;
        Ok(reply)
    }
}

/// Only Rust saves enter this branch. Start the isolated lint and the game
/// compilation together; the successful library or wasm is the startup check.
fn promote_code(
    host: &mut AgentGame,
    cargo: &Cargo<'_>,
    live: &Live,
    edition: &changes::Edition,
) -> Result<Promotion> {
    let command = &live.command;
    let number = live.generation;
    if let Some(server) = &host.web {
        let built = warm::build(cargo, &live.output, || {
            super::web::Server::compile(
                cargo,
                &host.session,
                number,
                !command.web_debug_names,
                edition,
            )
        })?;
        live.changes.verify(edition, changes::Check::Candidate)?;
        let handoff = Instant::now();
        let outcome = server.promote(&host.tools.bridge, cargo, &built.built, &built.pass);
        // Hidden validation can refuse the bundle before a switch. Once it
        // is served, a lost reply can leave the tab running this generation.
        host.code_unconfirmed |= server.serving(number);
        let reply = outcome?;
        super::web::tell_prints(cargo, &host.tools.bridge)?;
        built.accepted(cargo)?;
        return Ok(Promotion::compiled(
            &built,
            handoff,
            reply,
            built.built.units.clone(),
        ));
    }
    let built = warm::build(cargo, &live.output, || {
        mac_reload::build_parts(cargo, &host.session, number, edition)
    })?;
    live.changes.verify(edition, changes::Check::Candidate)?;
    let handoff = Instant::now();
    let library = host
        .native
        .as_ref()
        .filter(|active| active.host == built.built.host)
        .and(built.built.game_dylib.as_ref());
    let reply = if let Some(library) = library {
        // dyld can take seconds on a busy Mac. Keep the same request
        // pending, leaving time in the watcher wait for the build.
        let ask = || {
            host.tools.bridge.reload_request(
                json!({"request":"code_reload","library":library,"pass":built.pass}),
                Duration::from_secs(90),
            )
        };
        let program = host.program.as_ref().expect("a Mac game has a program");
        // A program whose rule hangs hears nothing, and one may have begun to hang just now.
        program.free()?;
        let mut answer = ask();
        // Nothing but the saved code calls `game`, so asking again would hang again.
        let makes = |hang: Value| hang["fault"]["function"].is_string();
        let makes = host.tools.bridge.hanging().is_some_and(makes);
        if program.free()? && !makes {
            answer = ask();
            // The saved code itself hangs as it starts, so the game stays with what it had.
            program.free()?;
        }
        if let Ok(refused) = &answer
            && refused.get("error").is_some()
        {
            // A definite refusal leaves the previous program in place.
            return Err(refused.to_string().into());
        }
        host.code_unconfirmed = true;
        let reply = answer?["result"].clone();
        program.runs(library);
        reply
    } else {
        // A changed engine cannot be installed into this process. Validate
        // its entry before closing the current window or offscreen host.
        mac_reload::preflight(cargo, &host.session, &built.built, &built.pass)?;
        built.accepted(cargo)?;
        host.code_unconfirmed = true;
        host.native = None;
        drop(host.program.take());
        let entry = host.session.0.join("entry");
        let resume = host.session.0.join("resume");
        let whole = mac_reload::is_whole(cargo);
        let resumes = whole && crate::fs::copy(&entry, &resume).is_ok();
        let launch = native_two_part(
            cargo.directory,
            cargo.assets,
            command,
            &built.built,
            (&entry, resumes.then_some(resume.as_path())),
            host.tools.link.as_ref(),
        )?;
        let keep = host.session.0.join("kept");
        // The run of the program before is not this one's.
        let _gone = crate::fs::remove_dir_all(&keep);
        let program = Program::start(launch, &keep, true, &host.tools.bridge)?;
        host.program.insert(program).connected()?;
        let why = if whole {
            "an example of the repository compiles the engine with itself"
        } else {
            "the engine, Cargo features or toolchain changed"
        };
        {
            use std::io::Write as _;
            let _reported = writeln!(
                std::io::stderr().lock(),
                "code reload: {why}; the game opens again"
            );
        }
        json!({"restart":true,"diagnostic":why})
    };
    if reply["restart"] != true {
        built.accepted(cargo)?;
    }
    let mut result = Promotion::compiled(&built, handoff, reply, built.built.units.clone());
    result.direct = built.built.direct;
    host.native = Some(built.built);
    Ok(result)
}

fn promote_data(
    host: &AgentGame,
    base: &std::path::Path,
    plan: &changes::Plan,
    native_shaders: &mut Option<Value>,
    native_effects: &mut Option<Value>,
) -> Result<Promotion> {
    let check = Instant::now();
    let shaders = plan
        .shaders
        .then(|| catalog::shaders(&base.join("assets"), true))
        .transpose()?;
    let effects = plan
        .effects
        .then(|| catalog::effects(&base.join("assets"), true))
        .transpose()?;
    let check_ms = elapsed(check);
    let handoff = Instant::now();
    let bridge = &host.tools.bridge;
    let waiting = host.web.is_some() && !bridge.page_ready();
    let mut reply = Value::Null;
    if plan.content {
        if let Some(server) = &host.web {
            reply = server.refresh_content(base, bridge, waiting)?;
        } else {
            reply = request(bridge, json!({"request":"reload_content"}))?;
        }
    }
    if let Some(shaders) = shaders {
        if !waiting {
            request(bridge, json!({"request":"reload_shader","shaders":shaders}))?;
        }
        if let Some(server) = &host.web {
            server.store_shaders(&shaders)?;
        } else {
            *native_shaders = Some(serde_json::to_value(shaders)?);
        }
    }
    if let Some(effects) = effects {
        if !waiting {
            reply = request(
                bridge,
                json!({"request":"reload_effects","effects":effects}),
            )?;
        }
        if host.web.is_none() {
            *native_effects = Some(serde_json::to_value(effects)?);
        }
    }
    if waiting {
        reply = json!({"waiting_for_tab":true});
    }
    Ok(Promotion {
        reply,
        check_ms,
        handoff,
        compile_ms: 0.,
        checked_by: None,
        units: Vec::new(),
        direct: None,
    })
}

struct Promotion {
    reply: Value,
    units: Vec<String>,
    /// The compiler's and linker's times, when a Mac save did not need Cargo.
    direct: Option<[f64; 2]>,
    check_ms: f64,
    compile_ms: f64,
    checked_by: Option<CheckedBy>,
    handoff: Instant,
}

impl Promotion {
    fn compiled<T>(
        build: &warm::Candidate<T>,
        handoff: Instant,
        reply: Value,
        units: Vec<String>,
    ) -> Self {
        Self {
            reply,
            units,
            check_ms: build.check_ms,
            compile_ms: build.compile_ms,
            checked_by: build.checked_by,
            handoff,
            direct: None,
        }
    }

    fn result(&self, status: &Value, started: Instant, cook_ms: f64, reloaded: &[&str]) -> Value {
        let outcome = &self.reply;
        let world = if outcome["waiting_for_tab"] == true {
            "waiting_for_tab"
        } else if outcome["restart"] == true {
            "restarted_host"
        } else if outcome["kept_world"] == false {
            "reentered_scene"
        } else {
            "kept"
        };
        let mut reply = json!({"reloaded":reloaded,"world":world,"tick":status["tick"],"digest":status["result"]["digest"],
            "compiled_units":self.units.len(),"rules_clippy_runs":u32::from(self.checked_by.is_some()),
            "step_ms":{"cook_ms":cook_ms,"check_ms":self.check_ms,"compile_ms":self.compile_ms,
            "handoff_ms":elapsed(self.handoff),"total_ms":elapsed(started)}});
        if reloaded.contains(&"assets") {
            reply["assets"] = status["result"]["assets"].clone();
        }
        if !self.units.is_empty() {
            reply["compiled_by"] = if self.direct.is_some() {
                "rustc"
            } else {
                "cargo"
            }
            .into();
        }
        if let Some(checked_by) = self.checked_by {
            reply["rules_checked_by"] = checked_by.name().into();
        }
        if let Some([rustc, link]) = self.direct {
            reply["step_ms"]["rustc_ms"] = rustc.into();
            reply["step_ms"]["link_ms"] = link.into();
        }
        let said = [&outcome["diagnostic"], &outcome["restart_warning"]];
        if let Some(message) = said.into_iter().find_map(Value::as_str) {
            reply["reason"] = message.into();
        }
        // The rest of what the game said is in the fields above, or in `status`.
        for (name, usual) in [
            ("loaded_by", json!("memory")),
            ("setting_clamps", json!([])),
        ] {
            let said = &outcome[name];
            let way = said.get("way").unwrap_or(said);
            if !said.is_null() && *way != usual {
                reply["handoff"][name] = said.clone();
            }
        }
        for time in reply["step_ms"].as_object_mut().into_iter().flatten() {
            // A tenth of a millisecond is as well as anybody can compare two saves.
            if let Some(ms) = time.1.as_f64() {
                *time.1 = ((ms * 10.).round() / 10.).into();
            }
        }
        reply
    }
}

pub(super) fn request(bridge: &Bridge, query: Value) -> Result<Value> {
    let reply = bridge.reload_request(query, Duration::from_secs(20))?;
    if reply.get("error").is_some() {
        return Err(reply.to_string().into());
    }
    Ok(reply["result"].clone())
}

fn drawn(bridge: &Bridge, head: Option<thrum_asset::Head>) -> Result<Value> {
    let start = Instant::now();
    loop {
        let reply = bridge.reload_request(json!({"request":"status"}), Duration::from_secs(10))?;
        if reply.get("error").is_some() {
            return Err(reply.to_string().into());
        }
        let stats = &reply["result"]["assets"];
        if head.is_none_or(|head| {
            stats["generation"].as_u64().is_some_and(|value| {
                value > head.generation
                    || value == head.generation && stats["manifest"] == head.manifest.to_string()
            })
        }) {
            return Ok(reply);
        }
        if start.elapsed() > Duration::from_secs(10) {
            return Err(
                format!("the game has not drawn the published assets yet ({stats})").into(),
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn refusal(message: &str) -> Value {
    crate::refusal::from_text(message, "reload-refused")
}

impl AgentGame {
    /// MCP owns promotion of code and data in this game. The independent
    /// cook must also stay on this drawn generation while we sample.
    pub(crate) fn experiment_art(&self) -> Option<(std::sync::Arc<catalog::AssetWatch>, u64)> {
        self.live
            .as_ref()
            .map(|live| (std::sync::Arc::clone(&self.watch), live.drawn))
    }

    /// Whether a save waits that a reload would bring in. Pictures and models show by themselves.
    pub(crate) fn save_waits(&self) -> bool {
        self.live.as_ref().is_some_and(|live| {
            let published = changes::Check::Published;
            live.changes.verify(&live.accepted, published).is_err()
        })
    }

    pub(crate) fn reload(&mut self) -> Value {
        let Some(mut live) = self.live.take() else {
            return refusal("this session cannot reload a solo game");
        };
        let was_unconfirmed = self.code_unconfirmed;
        let result = live
            .promote(self)
            .and_then(|reply| self.reload_engine_shaders(reply));
        self.live = Some(live);
        result.unwrap_or_else(|error| {
            let mut item = refusal(&error.to_string());
            if self.code_unconfirmed {
                if !was_unconfirmed {
                    item["error_code"] = "reload-unconfirmed".into();
                }
                item["unconfirmed"] = true.into();
            }
            item
        })
    }

    /// Bring a Mac game up to the engine's own saved shaders, after everything else. Code that
    /// opened the game again was built from them.
    fn reload_engine_shaders(&self, mut reply: Value) -> Result<Value> {
        if self.native.is_none() || reply["world"] == "restarted_host" {
            return Ok(reply);
        }
        let engine = request(
            &self.tools.bridge,
            json!({"request":"reload_engine_shaders"}),
        )?;
        if let Some(files) = engine["files"].as_array().filter(|files| !files.is_empty()) {
            reply["engine_shaders"] = json!({"files":files,"outcome":engine["outcome"]});
            if let Some(reloaded) = reply["reloaded"].as_array_mut() {
                reloaded.push("engine_shaders".into());
            }
        }
        Ok(reply)
    }

    pub(super) fn run_edits(mut self) -> Result<()> {
        use std::io::Write;
        self.tools.bridge.watching();
        let mut revision = 0_u64;
        let mut latest = Value::Null;
        loop {
            if let Some(ended) = self.exited()? {
                self.tools.bridge.tell_what_is_left();
                return if ended.status.success() {
                    Ok(())
                } else {
                    Err(format!("the game stopped: {ended}").into())
                };
            }
            if self.web.as_ref().is_some_and(super::web::Server::stopped) {
                return Err("the game server stopped unexpectedly".into());
            }
            // Only acknowledge clients present before this scan. The
            // automatic watcher's promotion decision remains independent.
            let waiting = self.tools.bridge.waiters();
            let live = self.live.as_mut().expect("watching a development game");
            let changed = live.changes.ready()?;
            if changed || (!live.changes.settling() && self.watch.published() > live.attempted) {
                live.attempted = self.watch.published();
                latest = self.reload();
                revision += 1;
                // In one piece, because what the game prints is written beside it.
                let line = format!("THRUM_RELOAD={latest}\n");
                let _reported = std::io::stderr().lock().write_all(line.as_bytes());
                // A second save might have arrived during the build.
                continue;
            }
            if !waiting.is_empty() && !live.changes.settling() {
                // The cooker's filesystem notification may trail the save.
                // Its ordinary publication will be seen on the next pass.
                let settled = live.assets.synchronized(&self.watch).and_then(|_| {
                    if latest.get("error").is_some() {
                        Ok(())
                    } else {
                        live.changes
                            .verify(&live.accepted, changes::Check::Published)
                    }
                });
                // Keep both the watcher and the independent cook on one
                // version through the attached client's last picture and rewind.
                let _art = self.watch.admission();
                if self.watch.published() > live.attempted {
                    continue;
                }
                let receipt = match settled {
                    Ok(()) => &latest,
                    Err(why) => &refusal(&why.to_string()),
                };
                self.tools
                    .bridge
                    .publish(waiting, &json!({"revision":revision,"receipt":receipt}));
                continue;
            }
            let scan = Duration::from_millis(45);
            if let Some(quiet) = live.changes.quiet_remaining() {
                thread::sleep(scan.min(quiet));
            } else {
                self.tools.bridge.wait_for_scan(scan);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Promotion, refusal};
    use serde_json::json;
    use std::time::Instant;

    #[test]
    fn a_kept_world_says_what_of_the_save_was_refused() {
        let warning = "the level stands as it was: T0607";
        let promotion = Promotion {
            reply: json!({"kept_world": true, "diagnostic": null, "restart_warning": warning}),
            units: Vec::new(),
            direct: None,
            check_ms: 0.0,
            compile_ms: 0.0,
            checked_by: None,
            handoff: Instant::now(),
        };
        let said = promotion.result(&json!({}), Instant::now(), 0.0, &["code"]);
        assert_eq!(
            (&said["world"], &said["reason"]),
            (&json!("kept"), &json!(warning))
        );
    }

    #[test]
    fn reload_keeps_compiler_findings_addressable() {
        let checked = json!({"success": false, "findings": [
            {"code":"E0425","message":"unknown brake","span":{"file":"rules.rs","line":68}},
            {"code":"E0282","message":"type needed"}
        ]});
        let result = refusal(&checked.to_string());
        assert_eq!(result["error"], "unknown brake (and 1 more in `findings`)");
        assert_eq!(result["error_code"], "E0425");
        assert_eq!(result["findings"], checked["findings"]);
        let other = refusal("other failure");
        assert_eq!(other["error"], "other failure");
        assert_eq!(other["error_code"], "reload-refused");
    }
}
