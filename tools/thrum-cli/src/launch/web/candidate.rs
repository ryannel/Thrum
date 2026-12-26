//! The browser validates the actual new bundle in a short-lived, hidden
//! document. Its game() and startup checks run without a canvas or device.
//! The live page is not replaced until that validation has succeeded.
use super::{Edition, Server, Session, bind, bindgen_snippet};
use crate::fs;
use crate::{
    Result,
    args::Mode,
    catalog,
    launch::{changes, game_binary, live},
    rules::Cargo,
    tools_page::Bridge,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

pub(in crate::launch) struct Bundle {
    pub(in crate::launch) units: Vec<String>,
    number: u64,
    root: PathBuf,
}

pub(super) struct Pending {
    number: u64,
    root: PathBuf,
    result: Option<Value>,
}

fn write_content(base: &Path, root: &Path) -> Result<()> {
    let mut entries = BTreeMap::new();
    for file in catalog::files(&base.join("assets/content"))?
        .into_iter()
        .filter(|file| file.extension().is_some_and(|ext| ext == "ron"))
    {
        let key = file
            .strip_prefix(base)?
            .to_str()
            .ok_or("non-UTF-8 content path")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        entries.insert(key, fs::read_to_string(file)?);
    }
    if let Ok(scenery) = fs::read(base.join(catalog::SCENERY)) {
        let mut digits = String::with_capacity(scenery.len() * 2);
        for byte in scenery {
            write!(digits, "{byte:02x}")?;
        }
        entries.insert(catalog::SCENERY.into(), digits);
    }
    fs::write(root.join("content.json"), serde_json::to_vec(&entries)?)?;
    Ok(())
}

pub(super) fn write_inputs(base: &Path, root: &Path, pass: &Value) -> Result<()> {
    write_content(base, root)?;
    fs::write(
        root.join("shaders.json"),
        serde_json::to_vec(&catalog::shaders(&base.join("assets"), true)?)?,
    )?;
    fs::write(root.join("pass.json"), serde_json::to_vec(pass)?)?;
    Ok(())
}

impl Server {
    pub(in crate::launch) fn serving(&self, number: u64) -> bool {
        self.edition.lock().expect("game server edition").generation == number
    }

    pub(in crate::launch) fn stopped(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished)
    }

    pub(in crate::launch) fn refresh_content(
        &self,
        base: &Path,
        bridge: &Bridge,
        waiting: bool,
    ) -> Result<Value> {
        let (root, previous) = {
            let edition = self.edition.lock().expect("game server edition");
            let previous = fs::read(edition.root.join("content.json"))?;
            write_content(base, &edition.root)?;
            (edition.root.clone(), previous)
        };
        if waiting {
            return Ok(Value::Null);
        }
        match live::request(bridge, json!({"request":"reload_content"})) {
            Ok(reply) => Ok(reply),
            Err(error) => {
                // A tab opened after the refusal must still get the last
                // accepted content. Avoid holding the edition during a request.
                let _guard = self.edition.lock().expect("game server edition");
                fs::write(root.join("content.json"), previous)?;
                Err(error)
            }
        }
    }

    pub(in crate::launch) fn store_shaders(&self, hooks: &BTreeMap<String, String>) -> Result<()> {
        let edition = self.edition.lock().expect("game server edition");
        fs::write(
            edition.root.join("shaders.json"),
            serde_json::to_vec(hooks)?,
        )?;
        Ok(())
    }

    pub(in crate::launch) fn compile(
        cargo: &Cargo<'_>,
        session: &Session,
        number: u64,
        compact: bool,
        edition: &changes::Edition,
    ) -> Result<Bundle> {
        let (wasm, units) =
            game_binary(cargo, "", Mode::Web, true, compact, Some(edition), session)?;
        let root = session.0.join(number.to_string());
        bind(cargo, &wasm, &root, compact, true)?;
        Ok(Bundle {
            units,
            number,
            root,
        })
    }

    fn wait_reply(&self, read: impl Fn(&mut Edition) -> Option<Value>) -> Result<Value> {
        let start = Instant::now();
        loop {
            if let Some(reply) = read(&mut self.edition.lock().expect("game server edition")) {
                if reply.get("error").is_some() {
                    return Err(reply.to_string().into());
                }
                return Ok(reply);
            }
            if start.elapsed() > Duration::from_secs(30) {
                return Err("Chrome did not acknowledge the new game bundle".into());
            }
            thread::sleep(Duration::from_millis(12));
        }
    }

    pub(in crate::launch) fn promote(
        &self,
        bridge: &Bridge,
        cargo: &Cargo<'_>,
        bundle: &Bundle,
        pass: &Value,
    ) -> Result<Value> {
        let number = bundle.number;
        let root = bundle.root.clone();
        let mut page = self
            .dev_page
            .as_ref()
            .ok_or("no development game page")?
            .clone();
        page.sound = cargo.assets.has_sound();
        let sound = crate::launch::sound_module(cargo, crate::engine::Stage::Making)?
            .map(std::sync::Arc::new);
        write_inputs(cargo.directory, &root, pass)?;
        let active = bridge.page_ready();
        let handoff = if active {
            self.edition.lock().expect("game server edition").pending = Some(Pending {
                number,
                root: root.clone(),
                result: None,
            });
            let checked = self.wait_reply(|edition| edition.pending.as_mut()?.result.take());
            self.edition.lock().expect("game server edition").pending = None;
            if let Err(why) = checked {
                let _removed = fs::remove_dir_all(&root);
                return Err(why);
            }
            let image = live::request(bridge, json!({"request":"take_reload_handoff"}))?;
            // A tools client can pause an ordinary run --web after launch.
            // A clean scene entry must honour that pause as the native host does.
            page.paused = image["paused"].as_bool().unwrap_or(page.paused);
            Some(
                image["handoff"]
                    .as_str()
                    .ok_or("the browser sent no handoff")?
                    .to_owned(),
            )
        } else {
            None
        };
        let page = page.render(number, cargo.assets.has_sheets())?;
        let old = {
            let mut edition = self.edition.lock().expect("game server edition");
            bridge.reset();
            let old = std::mem::replace(&mut edition.root, root);
            edition.generation = number;
            edition.page = page;
            edition.sound = sound;
            edition.resume = edition.latest.take().or_else(|| edition.resume.take());
            edition.handoff = handoff;
            edition.outcome = None;
            old
        };
        let _removed = fs::remove_dir_all(old);
        if !active {
            return Ok(json!({"waiting_for_tab":true}));
        }
        self.wait_reply(|edition| attached_outcome(&mut edition.outcome, bridge))
    }
}

// The replacement page can report its kept tick before its first /dev
// exchange. Do not lose that report or poll status on a disconnected link.
// A failed start may never connect, so forward that diagnostic immediately.
fn attached_outcome(outcome: &mut Option<Value>, bridge: &Bridge) -> Option<Value> {
    if outcome.as_ref()?.get("error").is_some() || bridge.ready() {
        outcome.take()
    } else {
        None
    }
}

impl Edition {
    pub(super) fn generation_message(&self) -> String {
        self.pending.as_ref().map_or_else(
            || self.generation.to_string(),
            |pending| format!("check-{}", pending.number),
        )
    }
    pub(super) fn report(&mut self, validation: bool, generation: Option<u64>, value: Value) {
        if validation {
            if let Some(pending) = self.pending.as_mut()
                && generation == Some(pending.number)
            {
                pending.result = Some(value);
            }
        } else if generation == Some(self.generation) {
            self.outcome = Some(value);
        }
    }
    pub(super) fn serve_candidate(
        &self,
        path: &str,
    ) -> io::Result<Option<(&'static str, Vec<u8>)>> {
        let Some(pending) = self.pending.as_ref() else {
            return Ok(None);
        };
        let Some(file) = path.strip_prefix("/__thrum/candidate") else {
            return Ok(None);
        };
        let mime = match file {
            "/" => {
                return Ok(Some((
                    "text/html",
                    include_bytes!("../../../support/validate.html").to_vec(),
                )));
            }
            "/game.js" => "text/javascript",
            "/game_bg.wasm" => "application/wasm",
            "/pass.json" | "/content.json" => "application/json",
            snippet if bindgen_snippet(snippet) => "text/javascript",
            _ => return Ok(None),
        };
        Ok(Some((mime, fs::read(pending.root.join(&file[1..]))?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_browser_can_join_validation() -> Result<()> {
        use std::{
            io::{Read as _, Write as _},
            net::TcpStream,
        };
        let current = Edition {
            pending: Some(Pending {
                number: 8,
                root: PathBuf::new(),
                result: None,
            }),
            outcome: None,
            generation: 7,
            root: PathBuf::new(),
            page: String::new(),
            replay: None,
            resume: None,
            handoff: None,
            latest: None,
            sound: None,
        };
        let bridge = Bridge::default();
        let server = Server::start(current, Some(bridge.clone()), false)?;
        let ask = |request: String| -> io::Result<String> {
            let address = &server.address;
            let mut socket = TcpStream::connect(address.trim_start_matches("http://"))?;
            socket.set_read_timeout(Some(Duration::from_secs(5)))?;
            socket.write_all(request.as_bytes())?;
            let mut reply = String::new();
            socket.read_to_string(&mut reply)?;
            Ok(reply)
        };
        let address = server.address.clone();
        let poll = |generation: u64| {
            ask(format!(
                "POST /dev?generation={generation} HTTP/1.1\r\nOrigin: {address}\r\nContent-Length: 0\r\n\r\n"
            ))
        };
        // The page's empty poll is a GET with its own header; a GET without it is refused.
        let get = |generation: u64, header: &str| {
            ask(format!(
                "GET /dev?generation={generation} HTTP/1.1\r\n{header}\r\n"
            ))
        };
        assert!(get(6, "")?.starts_with("HTTP/1.1 400 Bad Request"));
        assert!(!bridge.ready());
        let stale = get(6, "X-Thrum-Dev: poll\r\n")?;
        assert!(stale.starts_with("HTTP/1.1 409 Conflict"), "{stale}");
        assert!(!bridge.ready());
        let stale = poll(6)?;
        assert!(stale.starts_with("HTTP/1.1 409 Conflict"));
        assert!(stale.contains("\r\nX-Thrum-Generation: 7\r\n"));
        assert!(!bridge.ready());
        let active = poll(7)?;
        assert!(active.starts_with("HTTP/1.1 200 OK"));
        assert!(active.ends_with("\r\nX-Thrum-Generation: check-8\r\n\r\n"));
        assert!(bridge.ready());
        assert!(server.serving(7));
        assert!(!server.serving(8));
        server.edition.lock().expect("game server edition").pending = None;
        assert!(poll(7)?.contains("\r\nX-Thrum-Generation: 7\r\n"));
        assert!(!server.serving(8));
        server
            .edition
            .lock()
            .expect("game server edition")
            .generation = 8;
        assert!(server.serving(8));
        assert!(!server.serving(7));
        Ok(())
    }

    #[test]
    fn a_tab_handoff_waits_for_the_replacement_to_attach() {
        let bridge = Bridge::default();
        assert_eq!(bridge.exchange(&[]), "");
        bridge.reset();
        let receipt = json!({"tick": 19, "kept_world": true});
        let mut outcome = Some(receipt.clone());
        assert_eq!(attached_outcome(&mut outcome, &bridge), None);
        assert_eq!(bridge.exchange(&[]), "");
        assert_eq!(attached_outcome(&mut outcome, &bridge), Some(receipt));
        assert_eq!(attached_outcome(&mut outcome, &bridge), None);
        bridge.reset();
        let failure = json!({"error":"startup refused"});
        let mut outcome = Some(failure.clone());
        assert_eq!(attached_outcome(&mut outcome, &bridge), Some(failure));
    }
}
