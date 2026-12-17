use std::{
    fmt::Write as _,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::Value;

use super::{Edits, Session};
use crate::{Result, args::GameCommand, catalog::AssetWatch, rules::Cargo, tools_page};

mod candidate;
pub(super) mod dev_entry;

const PAGE: &str = include_str!("../../support/play.html");
const ENTRY_LIMIT: usize = 512 * 1024;
const DEV_LIMIT: usize = 64 * 1024 * 1024;

pub(crate) fn prerequisites(compiler: &std::ffi::OsStr, binding_version: &str) -> Result<()> {
    let target = Command::new(compiler)
        .args([
            "--print",
            "target-libdir",
            "--target",
            "wasm32-unknown-unknown",
        ])
        .output()?;
    let library = String::from_utf8_lossy(&target.stdout);
    if !target.status.success() || !Path::new(library.trim()).is_dir() {
        return Err("missing the wasm32-unknown-unknown Rust target. Install it with rustup target add wasm32-unknown-unknown".into());
    }
    let install = format!("cargo install wasm-bindgen-cli --version {binding_version} --locked");
    let bindgen = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .ok_or_else(|| format!("missing wasm-bindgen. Install it with {install}"))?;
    let version = String::from_utf8_lossy(&bindgen.stdout);
    if version.split_whitespace().nth(1) != Some(binding_version) {
        return Err(format!("the game resolved wasm-bindgen {binding_version}, but found {}. Install the matching tool with {install}", version.trim()).into());
    }
    Ok(())
}

struct Edition {
    pending: Option<candidate::Pending>,
    outcome: Option<Value>,
    generation: u64,
    root: PathBuf,
    page: String,
    replay: Option<Arc<[u8]>>,
    resume: Option<String>,
    handoff: Option<String>,
    latest: Option<String>,
    sound: Option<Arc<super::SoundModule>>,
}

pub(super) fn serve(
    cargo: &Cargo<'_>,
    options: &GameCommand,
    output: &Path,
    wasm: &Path,
    watch: &AssetWatch,
    dev: bool,
) -> Result<()> {
    let session = Session::new(output)?;
    let (tools, server, page) = initial(cargo, options, &session, wasm, watch, dev, false)?;
    let mut edits = Edits::new(cargo)?;
    let mut generation = 1;
    loop {
        if server
            .thread
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished)
        {
            return Err("the game server stopped unexpectedly".into());
        }
        if let Some(rebuilt) = edits.ready(cargo, output, options, watch)? {
            let next = generation + 1;
            let root = session.0.join(next.to_string());
            let rebuilt = rebuilt.and_then(|(wasm, assets)| {
                bind(&wasm, &root, dev && !options.web_debug_names)?;
                page.render(next, assets.has_sheets())
            });
            match rebuilt {
                Ok(page) => {
                    let handoff = tools
                        .as_ref()
                        .filter(|tools| tools.bridge.ready())
                        .and_then(|tools| {
                            tools
                                .bridge
                                .reload_request(
                                    serde_json::json!({"request": "take_reload_handoff"}),
                                    Duration::from_secs(5),
                                )
                                .ok()
                        })
                        .and_then(|reply| {
                            reply
                                .get("result")
                                .and_then(|r| r.get("handoff"))
                                .and_then(|h| h.as_str().map(str::to_owned))
                        });
                    let mut edition = server.edition.lock().expect("game server edition");
                    let replay = edition.replay.clone();
                    let resume = edition.latest.take().or_else(|| edition.resume.take());
                    let sound = edition.sound.clone();
                    if let Some(tools) = &tools {
                        tools.bridge.reset();
                    }
                    *edition = Edition {
                        pending: None,
                        outcome: None,
                        generation: next,
                        root,
                        page,
                        replay,
                        resume,
                        handoff,
                        latest: None,
                        sound,
                    };
                    let _removed = fs::remove_dir_all(session.0.join(generation.to_string()));
                    generation = next;
                }
                Err(error) => {
                    let _reported = writeln!(io::stderr().lock(), "{error}");
                }
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[derive(Clone)]
struct GamePage {
    origin: Option<String>,
    sound: bool,
    tools_url: String,
    scene: String,
    paused: bool,
}

impl GamePage {
    fn render(&self, generation: u64, has_sheets: bool) -> Result<String> {
        let origin = serde_json::to_string(&self.origin.as_deref().filter(|_| has_sheets))?;
        Ok(PAGE
            .replace("__THRUM_ASSET_ORIGIN__", &origin)
            .replace("__THRUM_SOUND__", if self.sound { "true" } else { "false" })
            .replace("__THRUM_TOOLS_URL__", &self.tools_url)
            .replace("__THRUM_SCENE__", &self.scene)
            .replace(
                "__THRUM_DEV_PAUSED__",
                if self.paused { "data-dev-paused" } else { "" },
            )
            .replace("__THRUM_GENERATION__", &generation.to_string()))
    }
}

fn read_replay(path: &Path) -> Result<Arc<[u8]>> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err("recording exceeds the file limit".into());
    }
    Ok(Arc::from(bytes))
}

fn initial(
    cargo: &Cargo<'_>,
    options: &GameCommand,
    session: &Session,
    wasm: &Path,
    watch: &AssetWatch,
    dev: bool,
    paused: bool,
) -> Result<(Option<tools_page::Server>, Server, GamePage)> {
    let origin = watch.origin();
    let tools = dev
        .then(|| {
            tools_page::Server::start(
                if options.trace_size.is_some() {
                    &session.0
                } else {
                    cargo.directory
                },
                true,
                &tools_page::Browser::default(),
            )
        })
        .transpose()?;
    let tools_url =
        serde_json::to_string(&tools.as_ref().map(|server| format!("{}/", server.address)))?;
    let root = session.0.join("1");
    bind(wasm, &root, dev && !options.web_debug_names)?;
    let mut scene = options.scene.as_ref().map_or_else(String::new, |scene| {
        let scene = scene
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!("data-scene=\"{scene}\"")
    });
    if let Some([width, height]) = options.trace_size {
        write!(scene, r#" style="width:{width}px;height:{height}px""#)?;
    }
    if let Some(ticket) = &options.join {
        let ticket = ticket
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        write!(scene, " data-join=\"{ticket}\"")?;
    }
    let sound = super::sound_module(cargo)?.map(Arc::new);
    let page = GamePage {
        origin,
        sound: sound.is_some(),
        tools_url,
        scene,
        paused,
    };
    let replay = options
        .replay
        .as_ref()
        .map(|path| read_replay(&cargo.directory.join(path)))
        .transpose()?;
    if dev {
        let pass = crate::rules::warm::pass(cargo, session.0.parent().expect("game output"))?;
        candidate::write_inputs(cargo.directory, &root, &pass)?;
    }
    let initial = Edition {
        pending: None,
        outcome: None,
        generation: 1,
        root,
        page: page.render(1, cargo.assets.has_sheets())?,
        replay,
        resume: None,
        handoff: None,
        latest: None,
        sound,
    };
    let server = Server::start(
        initial,
        tools.as_ref().map(|server| server.bridge.clone()),
        !paused,
    )?;
    Ok((tools, server, page))
}

pub(super) fn development(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    session: &Session,
    wasm: &Path,
    watch: &AssetWatch,
) -> Result<(tools_page::Server, Server)> {
    let (tools, mut server, page) =
        initial(cargo, command, session, wasm, watch, true, command.mcp)?;
    server.dev_page = Some(page);
    Ok((tools.expect("MCP uses the dev link"), server))
}

fn bind(wasm: &Path, root: &Path, compact: bool) -> Result<()> {
    fs::create_dir_all(root)?;
    let mut command = Command::new("wasm-bindgen");
    // The validation document and the live tab both load this module.
    // In a debug build the symbol names alone can exceed the code size.
    if compact {
        command.args(["--no-typescript", "--no-demangle", "--remove-name-section"]);
    }
    let status = command
        .args(["--target", "web", "--out-name", "game", "--out-dir"])
        .arg(root)
        .arg(wasm)
        .status()?;
    if !status.success() {
        return Err("wasm-bindgen refused the game. See its error above".into());
    }
    Ok(())
}

pub(super) struct Server {
    dev_page: Option<GamePage>,
    pub(super) address: String,
    edition: Arc<Mutex<Edition>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<io::Result<()>>>,
}

impl Server {
    /// Serve the active, validated bytes on an independent origin. MCP
    /// serializes requests, so promotion cannot retire this edition while
    /// the private browser is using it. Never inherit a restart or handoff.
    pub(in crate::launch) fn replay(
        &self,
        tools: &tools_page::Server,
        has_sheets: bool,
        file: &Path,
        [width, height]: [u32; 2],
    ) -> Result<Self> {
        let replay = Some(read_replay(file)?);
        let mut page = self.dev_page.clone().ok_or("no development game page")?;
        page.tools_url = serde_json::to_string(&format!("{}/", tools.address))?;
        page.paused = true;
        page.scene = format!(r#" style="width:{width}px;height:{height}px""#);
        let (root, sound) = {
            let active = self.edition.lock().expect("game server edition");
            (active.root.clone(), active.sound.clone())
        };
        page.sound = sound.is_some();
        let initial = Edition {
            pending: None,
            outcome: None,
            generation: 1,
            root,
            page: page.render(1, has_sheets)?,
            replay,
            resume: None,
            handoff: None,
            latest: None,
            sound,
        };
        Self::start(initial, Some(tools.bridge.clone()), false)
    }

    fn start(edition: Edition, tools: Option<tools_page::Bridge>, announce: bool) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let address = format!("http://{}", listener.local_addr()?);
        if announce {
            writeln!(io::stdout().lock(), "THRUM_GAME_URL={address}/")?;
        }
        let url = address.clone();
        let edition = Arc::new(Mutex::new(edition));
        let current = Arc::clone(&edition);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("game web server".into())
            .spawn(move || {
                while !stopping.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            if let Err(error) = respond(socket, &current, &address, tools.as_ref())
                                && !matches!(
                                    error.kind(),
                                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                                )
                            {
                                let _reported = writeln!(io::stderr().lock(), "game HTTP: {error}");
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => return Err(error),
                    }
                }
                Ok(())
            })?;
        Ok(Self {
            dev_page: None,
            address: url,
            edition,
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.thread.take() {
            let _joined = worker.join();
        }
    }
}

fn respond(
    mut socket: TcpStream,
    edition: &Mutex<Edition>,
    address: &str,
    tools: Option<&tools_page::Bridge>,
) -> io::Result<()> {
    // Darwin can carry nonblocking mode from the listener to an accepted socket.
    // Wasm does not fit in the send buffer, so it needs blocking writes.
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(&mut socket);
    let mut request = String::new();
    (&mut reader).take(8192).read_line(&mut request)?;
    let mut parts = request.split_ascii_whitespace();
    let method = parts.next();
    let url = parts.next();
    let (path, generation) = url.map_or(("", None), |url| {
        url.split_once('?').map_or((url, None), |(path, query)| {
            (
                path,
                query
                    .strip_prefix("generation=")
                    .and_then(|value| value.parse::<u64>().ok()),
            )
        })
    });
    let headers = read_headers(
        &mut reader,
        address,
        if path == "/dev" {
            DEV_LIMIT
        } else {
            ENTRY_LIMIT
        },
    )?;
    if method == Some("POST") && matches!(path, "/__thrum/validated" | "/__thrum/outcome") {
        let Some(length) = headers.length.filter(|_| headers.local_origin) else {
            return response(
                reader.get_mut(),
                "400 Bad Request",
                "text/plain",
                b"Invalid game request",
            );
        };
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes)?;
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            edition.lock().expect("game server edition").report(
                path == "/__thrum/validated",
                generation,
                value,
            );
            return response(reader.get_mut(), "204 No Content", "text/plain", b"");
        }
        return response(
            reader.get_mut(),
            "400 Bad Request",
            "text/plain",
            b"Invalid report",
        );
    }
    if method == Some("POST") && path == "/entry" {
        return receive_entry(reader, edition, &headers, generation);
    }
    if method == Some("POST")
        && path == "/dev"
        && let Some(tools) = tools
    {
        let Some(length) = headers.length.filter(|_| headers.local_origin) else {
            return response(
                reader.get_mut(),
                "400 Bad Request",
                "text/plain",
                b"Invalid game request",
            );
        };
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes)?;
        // Compare and exchange under the same lock as reset. An old tab's
        // final exchange cannot attach the next generation or steal its poll.
        let current = edition.lock().expect("game server edition");
        if generation != Some(current.generation) {
            drop(current);
            return response(
                reader.get_mut(),
                "409 Conflict",
                "text/plain",
                b"Game was replaced",
            );
        }
        let result = tools.exchange(&bytes);
        drop(current);
        return response(reader.get_mut(), "200 OK", "text/plain", result.as_bytes());
    }
    drop(reader);
    let edition = edition.lock().expect("game server edition");
    let (mime, body) = match (method, path) {
        (Some("GET"), "/" | "/index.html") => ("text/html", edition.page.as_bytes().to_vec()),
        (Some("GET"), "/generation") => ("text/plain", edition.generation_message().into_bytes()),
        (Some("GET"), "/__thrum/pass.json") => (
            "application/json",
            fs::read(edition.root.join("pass.json"))?,
        ),
        (Some("GET"), "/__thrum/shaders.json") => (
            "application/json",
            fs::read(edition.root.join("shaders.json"))?,
        ),
        (Some("GET"), "/__thrum/content.json") => (
            "application/json",
            fs::read(edition.root.join("content.json"))?,
        ),
        (Some("GET"), file) if file.starts_with("/__thrum/candidate/") => {
            let Some(data) = edition.serve_candidate(file)? else {
                return response(
                    &mut socket,
                    "404 Not Found",
                    "text/plain",
                    b"No pending build",
                );
            };
            data
        }
        (Some("GET"), "/resume") if generation == Some(edition.generation) => (
            "text/plain",
            edition.resume.as_deref().unwrap_or("").as_bytes().to_vec(),
        ),
        (Some("GET"), "/handoff") if generation == Some(edition.generation) => {
            if let Some(handoff) = &edition.handoff {
                ("application/json", handoff.as_bytes().to_vec())
            } else {
                return response(&mut socket, "204 No Content", "application/json", b"");
            }
        }
        (Some("GET"), "/replay") if generation == Some(edition.generation) => {
            if let Some(replay) = &edition.replay {
                ("application/octet-stream", replay.to_vec())
            } else {
                return response(
                    &mut socket,
                    "204 No Content",
                    "application/octet-stream",
                    b"",
                );
            }
        }
        (Some("GET"), "/game.js") => ("text/javascript", fs::read(edition.root.join("game.js"))?),
        (Some("GET"), script) if bindgen_snippet(script) => (
            "text/javascript",
            fs::read(edition.root.join(&script[1..]))?,
        ),
        (Some("GET"), "/sound/mix.wasm") if edition.sound.is_some() => (
            "application/wasm",
            fs::read(&edition.sound.as_ref().expect("sound").mix)?,
        ),
        (Some("GET"), script @ ("/sound/audio.mjs" | "/sound/port.mjs" | "/sound/worklet.mjs"))
            if edition.sound.is_some() =>
        {
            (
                "text/javascript",
                fs::read(
                    edition
                        .sound
                        .as_ref()
                        .expect("sound")
                        .scripts
                        .join(&script["/sound/".len()..]),
                )?,
            )
        }
        (Some("GET"), "/game_bg.wasm") => (
            "application/wasm",
            fs::read(edition.root.join("game_bg.wasm"))?,
        ),
        _ => return response(&mut socket, "404 Not Found", "text/plain", b"Not found"),
    };
    drop(edition);
    response(&mut socket, "200 OK", mime, &body)
}

struct Headers {
    local_origin: bool,
    length: Option<usize>,
}

fn read_headers(
    reader: &mut BufReader<&mut TcpStream>,
    address: &str,
    limit: usize,
) -> io::Result<Headers> {
    let mut headers = Headers {
        local_origin: false,
        length: None,
    };
    let mut line = String::new();
    for _ in 0..96 {
        line.clear();
        if (&mut *reader).take(8192).read_line(&mut line)? == 0 || line == "\r\n" {
            return Ok(headers);
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("origin") {
                headers.local_origin = value.trim() == address;
            } else if name.eq_ignore_ascii_case("content-length") {
                headers.length = value
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|len| *len <= limit);
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "too many HTTP request headers",
    ))
}

fn receive_entry(
    mut reader: BufReader<&mut TcpStream>,
    edition: &Mutex<Edition>,
    headers: &Headers,
    generation: Option<u64>,
) -> io::Result<()> {
    let Some(length) = headers.length.filter(|_| headers.local_origin) else {
        return response(
            reader.get_mut(),
            "400 Bad Request",
            "text/plain",
            b"Invalid scene entry",
        );
    };
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    if let Ok(value) = serde_json::from_slice::<Value>(&body)
        && let Some(record) = value["record"].as_str()
    {
        let mut edition = edition.lock().expect("game server edition");
        if generation == Some(edition.generation) {
            edition.latest = Some(record.to_owned());
            if let Some(warning) = value["warning"]
                .as_str()
                .filter(|text| !text.contains(['\n', '\r']))
            {
                let _reported = writeln!(io::stderr().lock(), "{warning}");
            }
        }
    }
    response(reader.get_mut(), "204 No Content", "text/plain", b"")
}

fn bindgen_snippet(path: &str) -> bool {
    path.strip_prefix("/snippets/").is_some_and(|script| {
        Path::new(script).extension().is_some_and(|ext| ext == "js")
            && !script.contains('%')
            && !script.contains('\\')
            && script
                .split('/')
                .all(|segment| !matches!(segment, "" | "." | ".."))
    })
}

fn response(socket: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> io::Result<()> {
    write!(
        socket,
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    socket.write_all(body)?;
    socket.shutdown(Shutdown::Write)
}
