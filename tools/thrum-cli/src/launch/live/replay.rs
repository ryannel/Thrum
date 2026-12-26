//! A live MCP trace can use the accepted program without starting Cargo.
//! Only the executable inputs and the publication are shared. The replay has
//! its own tools marker, process, world, submission sequence and private output.
use super::{AgentGame, GameCommand, Mode, Program, Result, native_two_part, request};
use crate::{
    launch::{Running, Session, chrome},
    tools_page,
};
use serde_json::json;
use std::time::{Duration, Instant};

impl AgentGame {
    pub(crate) fn wait_for_link(&mut self) -> Result<()> {
        let started = Instant::now();
        while !self.tools.bridge.ready() {
            if let Some(ended) = self.exited()? {
                return Err(format!("game exited before attaching: {ended}").into());
            }
            if started.elapsed() > Duration::from_secs(45) {
                return Err("no dev link from the launched game".into());
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }

    pub(crate) fn replay_accepted(&self, command: &GameCommand) -> Result<Option<Self>> {
        let (Some(live), Some(size), Some(file)) =
            (&self.live, command.trace_size, &command.replay)
        else {
            return Ok(None);
        };
        let web = self.web.is_some();
        if web != (command.mode == Mode::Web) {
            return Ok(None);
        }
        if self.code_unconfirmed {
            return Err("Confirm the running game with a successful reload before tracing a private replay.".into());
        }
        let session = Session::new(&self.session.0)?;
        let tools = tools_page::Server::start(
            &session.0,
            web,
            &tools_page::Browser {
                unattended: true,
                ..tools_page::Browser::default()
            },
        )?
        .of(&live.base);
        // Its world is a play that has been, and goes with it.
        tools.bridge.writes_source(false);
        let (server, child, program) = if let Some(current) = &self.web {
            let served = current.replay(&tools, live.assets.has_sheets(), file, size)?;
            let child = chrome(&session, &served.address)?;
            (Some(served), Some(child), None)
        } else {
            let parts = self.native.as_ref().ok_or("no accepted game library")?;
            let records = live
                .accepted
                .records
                .as_ref()
                .ok_or("missing replay content")?;
            let path = session.0.join("content.json");
            crate::fs::write(&path, serde_json::to_vec(records)?)?;
            let mut command = command.clone();
            command.game_args.extend([
                "--thrum-trace-content".into(),
                path.to_str().ok_or("non-UTF-8 trace path")?.to_owned(),
            ]);
            let launch = native_two_part(
                &live.base,
                &live.assets,
                &command,
                parts,
                (&session.0.join("entry"), None),
                tools.link.as_ref(),
            )?;
            let keep = session.0.join("kept");
            let program = Program::start(launch, &keep, false, &tools.bridge)?;
            (None, None, Some(program))
        };
        let mut replay = Self {
            program,
            child: child.map(Running),
            web: server,
            tools,
            watch: std::sync::Arc::clone(&self.watch),
            native: None,
            code_unconfirmed: false,
            session,
            slots: None,
            live: None,
        };
        replay.wait_for_link()?;
        if let Some(shaders) = &live.native_shaders {
            request(
                &replay.tools.bridge,
                json!({"request":"reload_shader","shaders":shaders}),
            )?;
        }
        if let Some(effects) = &live.native_effects {
            request(
                &replay.tools.bridge,
                json!({"request":"reload_effects","effects":effects}),
            )?;
        }
        Ok(Some(replay))
    }
}
