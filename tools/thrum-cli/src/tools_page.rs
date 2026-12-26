//! Loopback tools page and routing between browser clients and the launched game.

mod broker;
mod changes;
mod keep;
mod polls;
mod voice;
pub(crate) use broker::MAX_REQUESTS;
use keep::Keeper;

use crate::fs::{self, Run as _};
use std::{
    ffi::OsString,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_link::pulse::Busy;

use crate::{
    Result,
    dev_link::{Client, Listener},
    mcp::Stage,
    refusal::Refusal,
};
use broker::Broker;

const PAGE: &str = include_str!("../support/tools.html");
const SCRIPT: &str = include_str!("../support/tools.js");
const TIME: &str = include_str!("../support/time.js");
const CHANGES: &str = include_str!("../support/changes.js");
const STYLE: &str = include_str!("../support/tools.css");
const TICK: Duration = Duration::from_millis(12);
/// The longest wait for a page whose rule hangs. It stops the rule after five seconds.
const STOPPED: Duration = Duration::from_secs(10);
const MARKER: &str = "target/.thrum-tools";
const HEALTH: &str = "Thrum tools ready";

/// The owner's opener is interactive. An unattended run has a URL-only route
/// unless its caller explicitly provides an owned browser driver.
#[derive(Clone, Default)]
pub(super) struct Browser {
    pub(super) program: Option<OsString>,
    pub(super) unattended: bool,
    /// Whether it is for an agent's own game, which is not the one that this folder's commands mean
    /// while a person plays there.
    pub(super) beside: bool,
    /// What the tool was started with, for the games that its page starts.
    pub(super) vars: Arc<[(OsString, OsString)]>,
}

impl Browser {
    /// For a game that an agent started: nothing opens by itself, and the games that its page
    /// starts are built as this one was.
    pub(super) fn for_agent(&self) -> Self {
        Self {
            program: None,
            unattended: true,
            beside: true,
            vars: Arc::clone(&self.vars),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Bridge(Arc<Mutex<Broker>>, Arc<Condvar>);

impl Bridge {
    pub(crate) fn watching(&self) {
        self.0.lock().expect("tools broker").watch = Some(std::collections::BTreeMap::new());
    }

    // A reader arriving just after the scan needn't wait for another
    // periodic wake. The watcher still observes both snapshots itself.
    pub(crate) fn wait_for_scan(&self, period: Duration) {
        let broker = self.0.lock().expect("tools broker");
        drop(
            self.1
                .wait_timeout_while(broker, period, |broker| {
                    broker
                        .watch
                        .as_ref()
                        .is_none_or(std::collections::BTreeMap::is_empty)
                })
                .expect("tools broker"),
        );
    }

    pub(crate) fn waiters(&self) -> std::collections::BTreeMap<String, u64> {
        self.0
            .lock()
            .expect("tools broker")
            .watch
            .clone()
            .unwrap_or_default()
    }

    pub(crate) fn publish(&self, waiting: std::collections::BTreeMap<String, u64>, result: &Value) {
        let mut broker = self.0.lock().expect("tools broker");
        for (client, id) in waiting {
            broker.receipt(&client, id, result);
        }
        self.1.notify_all();
        // Leave the broker free for inputs, pictures and the final rewind.
        // A stopped client costs at most one lease after its last poll.
        while let Some(left) = broker.observation_remaining() {
            broker = self.1.wait_timeout(broker, left).expect("tools broker").0;
        }
    }

    /// Whether somebody watches the game's program, and says with [`Bridge::failed`] what ended it.
    pub(super) fn watch_program(&self, watched: bool) {
        self.0.lock().expect("tools broker").watched = watched;
    }

    /// The game's program closed its link.
    fn lose(&self) {
        self.0.lock().expect("tools broker").lose();
        self.1.notify_all();
    }

    pub(super) fn give_up(&self) {
        if self.0.lock().expect("tools broker").give_up() {
            self.1.notify_all();
        }
    }

    pub(super) fn reset(&self) {
        self.0.lock().expect("tools broker").disconnect();
        self.1.notify_all();
    }

    /// A step, read and picture can complete separately. Sleep until a reply
    /// arrives instead of adding a polling interval to each round trip.
    pub(super) fn wait_for_reply(&self, client: &str, remaining: Duration) {
        let broker = self.0.lock().expect("tools broker");
        drop(
            self.1
                .wait_timeout_while(
                    broker,
                    remaining.min(Duration::from_millis(100)),
                    |broker| broker.waiting(client),
                )
                .expect("tools broker"),
        );
    }

    /// Whether what somebody keeps goes into the files that the game was made from. A copy of them is
    /// thrown away.
    pub(super) fn writes_source(&self, writes: bool) {
        if !writes {
            self.0.lock().expect("tools broker").changes.game = None;
        }
    }

    /// Say in the terminal which changes go with the game, since nobody kept them.
    pub(super) fn tell_what_is_left(&self) {
        let left = self.0.lock().expect("tools broker").changes.left();
        if !left.is_empty() {
            let left = left.join("\n  ");
            let _told = writeln!(
                io::stderr().lock(),
                "changed by hand, and not in your source:\n  {left}"
            );
        }
    }

    /// The source goes to the compiler, or what went there runs now. An entity says which line made it
    /// by the code that ran then.
    pub(super) fn source_built(&self, runs: bool) {
        let mut broker = self.0.lock().expect("tools broker");
        let errand = if runs {
            changes::Errand::Running
        } else {
            changes::Errand::Building
        };
        broker.changes.errands.push_back(errand);
        drop(broker);
        self.1.notify_all();
    }

    pub(super) fn ready(&self) -> bool {
        self.0.lock().expect("tools broker").ready()
    }

    /// Whether a page is there to take a new build. One whose rule hangs comes back when that rule is
    /// stopped, so this waits for it: a page that is replaced meanwhile would lose its world.
    pub(super) fn page_ready(&self) -> bool {
        let start = Instant::now();
        while self.hanging().is_some() && start.elapsed() < STOPPED {
            thread::sleep(Duration::from_millis(12));
        }
        self.ready()
    }

    /// Show in the terminal what the game says, besides keeping it for the tools.
    pub(super) fn show_said(&self) {
        self.0.lock().expect("tools broker").voice.shows = true;
    }

    /// Hear a line that the game's program wrote, to its standard output or its standard error.
    pub(super) fn hear(&self, line: &str, output: bool) {
        self.0
            .lock()
            .expect("tools broker")
            .voice
            .line(line, output);
    }

    /// Tell the maker something, here and for whoever asks later.
    pub(super) fn notice(&self, notice: String) {
        self.0.lock().expect("tools broker").voice.notice(notice);
    }

    /// Once in a while, show what the game said last, although it says nothing more.
    pub(super) fn show_waiting(&self) {
        self.0.lock().expect("tools broker").voice.show_waiting();
    }

    /// The game answers nothing because of this rule since then, or it answers again.
    pub(super) fn hangs(&self, hang: Option<(Busy, Instant)>) {
        self.0.lock().expect("tools broker").hangs(hang);
        self.1.notify_all();
    }

    /// The rule that hangs now, in the fields of every answer about it.
    pub(super) fn hanging(&self) -> Option<Value> {
        self.0.lock().expect("tools broker").hanging()
    }

    /// The game's program ended because of this fault. Tell it to everybody.
    pub(super) fn failed(&self, fault: &Value) {
        let mut broker = self.0.lock().expect("tools broker");
        broker.fail(fault);
        broker.fault(&json!({"event": "fault", "result": fault}));
        self.1.notify_all();
    }

    /// A page says, while a rule in it runs on, which one it is.
    pub(super) fn told(&self, line: &[u8]) {
        let Ok(told) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if let Some(busy) = Busy::told(&told["result"]["fault"]) {
            let taking = Duration::from_secs(1);
            if self.hanging().is_none() {
                let _shown = writeln!(io::stderr().lock(), "{}", busy.hangs(taking));
            }
            self.hangs(
                Instant::now()
                    .checked_sub(taking)
                    .map(|since| (busy, since)),
            );
        }
    }

    pub(super) fn poll(&self, input: &Value) -> Option<std::collections::VecDeque<Value>> {
        let mut broker = self.0.lock().expect("tools broker");
        broker.expire_game();
        let events = broker.poll(input, true);
        if broker.has_outgoing() {
            self.1.notify_all();
        }
        events
    }

    pub(super) fn reload_request(&self, mut request: Value, timeout: Duration) -> Result<Value> {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        request["id"] = json!(id);
        let name = request["request"].as_str().unwrap_or("reload");
        let initial = self.poll(&json!({
            "client": "reload",
            "requests": [request],
        }));
        if let Some(events) = initial
            && let Some(reply) = events.into_iter().find(|event| event["id"] == id)
        {
            return Ok(reply);
        }
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.wait_for_reply("reload", deadline.saturating_duration_since(Instant::now()));
            if let Some(events) = self.poll(&json!({
                "client": "reload",
                "requests": [],
            })) {
                for event in events {
                    if event["id"] == id {
                        return Ok(event);
                    }
                    if event["event"] == "disconnected" {
                        return Err(
                            format!("the game disconnected before confirming {name}").into()
                        );
                    }
                }
            }
        }
        Err(format!("timed out waiting for the running game to confirm {name}. The active revision is unconfirmed. Check status and the submitted picture before continuing.").into())
    }

    /// The first exchange of a page that has just started, after the page before it was reloaded.
    pub(super) fn joined(&self) {
        self.0.lock().expect("tools broker").joined();
        self.1.notify_all();
    }

    pub(super) fn exchange(&self, input: &[u8]) -> String {
        let mut broker = self.0.lock().expect("tools broker");
        broker.expire_game();
        broker.heard();
        // A page that exchanges has a rule that came back, or was stopped.
        broker.hangs(None);
        for message in input.split(|byte| *byte == b'\n') {
            if let Ok(value) = serde_json::from_slice(message) {
                broker.deliver(value);
            }
        }
        if !input.is_empty() {
            self.1.notify_all();
        }
        as_lines(broker.outgoing())
    }
}

pub(super) struct Server {
    pub(super) address: String,
    pub(super) bridge: Bridge,
    pub(super) link: Option<Listener>,
    marker: PathBuf,
    /// The address that the marker had when this server started, of a game still open then.
    before: Option<String>,
    stop: Arc<AtomicBool>,
    workers: Vec<thread::JoinHandle<io::Result<()>>>,
}

impl Server {
    /// Name the files of a game whose tools keep their marker elsewhere, such as a replay's.
    pub(super) fn of(self, game: &Path) -> Self {
        let mut broker = self.bridge.0.lock().expect("tools broker");
        broker.sources = Some(crate::pointed::Sources::new(game));
        broker.changes.game = Some(game.to_owned());
        drop(broker);
        self
    }

    pub(super) fn start(game: &Path, web: bool, browser: &Browser) -> Result<Self> {
        let http = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let socket = http.local_addr()?;
        let address = format!("http://{socket}");
        http.set_nonblocking(true)?;
        let bridge = Bridge::default();
        {
            let mut broker = bridge.0.lock().expect("tools broker");
            broker.sources = Some(crate::pointed::Sources::new(game));
            broker.changes.game = Some(game.to_owned());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let marker = game.join(MARKER);
        let before = marked(&marker).map(|(socket, _)| format!("http://{socket}"));
        let named = !browser.beside || before.is_none();
        let mut server = Self {
            address,
            bridge,
            link: None,
            marker,
            before,
            stop,
            workers: Vec::new(),
        };
        if !web {
            let link = Listener::bind()?;
            server.workers.push(
                thread::Builder::new()
                    .name("tools game link".into())
                    .spawn({
                        let link = link.clone_listener()?;
                        let bridge = server.bridge.clone();
                        let stop = Arc::clone(&server.stop);
                        let address = server.address.clone();
                        let browser = browser.clone();
                        move || native(&link, &bridge, &address, &stop, &browser)
                    })?,
            );
            server.link = Some(link);
        }
        server
            .workers
            .push(thread::Builder::new().name("tools HTTP".into()).spawn({
                let bridge = server.bridge.clone();
                let stop = Arc::clone(&server.stop);
                let stage = Stage::new(game, &browser.vars);
                let keeper = Keeper::new(game, &server.address, browser);
                move || serve(&http, socket, &bridge, &stop, stage, &keeper)
            })?);
        server
            .workers
            .push(thread::Builder::new().name("tools source".into()).spawn({
                let Bridge(broker, told) = server.bridge.clone();
                let stop = Arc::clone(&server.stop);
                move || {
                    changes::keep_on(&broker, &told, &stop);
                    Ok(())
                }
            })?);
        if named {
            fs::create_dir_all(game.join("target"))?;
            let staged = server
                .marker
                .with_extension(format!("tools-{}", std::process::id()));
            fs::write(&staged, &server.address)?;
            fs::rename(staged, &server.marker)?;
        }
        Ok(server)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for worker in self.workers.drain(..) {
            drop(worker.join());
        }
        if fs::read_to_string(&self.marker)
            .as_deref()
            .is_ok_and(|value| value == self.address)
        {
            drop(fs::remove_file(&self.marker));
            // The game that was meant before this one may still be open.
            if let Some(before) = &self.before
                && fs::write(&self.marker, before).is_ok()
                && marked(&self.marker).is_none()
            {
                drop(fs::remove_file(&self.marker));
            }
        }
    }
}

pub(super) fn open_running(game: &Path, browser: &Browser) -> Result<String> {
    let address = running_address(game)?;
    open(&format!("{address}/"), browser)?;
    Ok(address)
}

/// The tools server that a marker names, if one listens there.
fn marked(marker: &Path) -> Option<(SocketAddr, TcpStream)> {
    let address = fs::read_to_string(marker).ok()?;
    let socket = address
        .strip_prefix("http://")
        .and_then(|host| host.parse::<SocketAddr>().ok())
        .filter(|socket| socket.ip() == Ipv4Addr::LOCALHOST)?;
    let stream = TcpStream::connect_timeout(&socket, Duration::from_millis(300)).ok()?;
    Some((socket, stream))
}

/// Only attach to a loopback server that identifies itself as this game's tools.
pub(super) fn running_address(game: &Path) -> Result<String> {
    let absent = || {
        Refusal::new(
            "no-running-game",
            "no game running here; start one with thrum run",
        )
    };
    let (socket, mut stream) = marked(&game.join(MARKER)).ok_or_else(absent)?;
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    write!(
        stream,
        "GET /health HTTP/1.1\r\nHost: {socket}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream
        .take(4096)
        .read_to_string(&mut response)
        .map_err(|_| absent())?;
    if !response.ends_with(HEALTH) {
        return Err(absent().into());
    }
    Ok(format!("http://{socket}"))
}

fn open(address: &str, browser: &Browser) -> Result<()> {
    if browser.unattended && browser.program.is_none() {
        writeln!(io::stderr().lock(), "THRUM_TOOLS_URL={address}")?;
        return Ok(());
    }
    let mut command = if let Some(program) = &browser.program {
        Command::new(program)
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(target_os = "windows") {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    let status = command.arg(address).stdin(Stdio::null()).run()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("browser opener exited with {status}").into())
    }
}

fn native(
    listener: &Listener,
    bridge: &Bridge,
    address: &str,
    stop: &AtomicBool,
    browser: &Browser,
) -> io::Result<()> {
    while !stop.load(Ordering::Relaxed) {
        let Some(mut client) = listener.try_accept()? else {
            thread::sleep(TICK);
            continue;
        };
        if let Err(error) = native_session(&mut client, bridge, address, stop, browser) {
            let _reported = writeln!(io::stderr().lock(), "tools game link: {error}");
        }
        bridge.lose();
    }
    Ok(())
}

fn native_session(
    client: &mut Client,
    bridge: &Bridge,
    address: &str,
    stop: &AtomicBool,
    browser: &Browser,
) -> io::Result<()> {
    // A picture, step or read can arrive while we wait for unrelated
    // traffic in the other direction. Give this connection one writer
    // that sleeps on the broker and never holds its lock over socket I/O.
    client.set_timeouts(Duration::from_millis(100))?;
    let mut stream = client.request_stream()?;
    let finished = AtomicBool::new(false);
    thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let result = forward(&mut stream, bridge, &finished, stop);
            if result.is_err() {
                let _closed = stream.shutdown(std::net::Shutdown::Both);
            }
            result
        });
        let result = read_game(client, bridge, address, stop, browser);
        finished.store(true, Ordering::Release);
        bridge.1.notify_all();
        writer.join().expect("tools writer")?;
        result
    })
}

fn forward(
    stream: &mut TcpStream,
    bridge: &Bridge,
    finished: &AtomicBool,
    stop: &AtomicBool,
) -> io::Result<()> {
    let active = || !finished.load(Ordering::Acquire) && !stop.load(Ordering::Relaxed);
    while active() {
        let outgoing = {
            let broker = bridge.0.lock().expect("tools broker");
            let (mut broker, _) = bridge
                .1
                .wait_timeout_while(broker, Duration::from_millis(100), |broker| {
                    active() && !broker.has_outgoing()
                })
                .expect("tools broker");
            if !active() {
                break;
            }
            broker.outgoing()
        };
        // One write, so that the game sees a trip's requests together and acts on them in one turn.
        stream.write_all(as_lines(outgoing).as_bytes())?;
    }
    Ok(())
}

fn read_game(
    client: &mut Client,
    bridge: &Bridge,
    address: &str,
    stop: &AtomicBool,
    browser: &Browser,
) -> io::Result<()> {
    let mut line = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        bridge.0.lock().expect("tools broker").heard();
        match client.read_line(&mut line) {
            Ok(Some(message)) if message["event"] == "open_tools" => {
                if let Err(error) = open(&format!("{address}/"), browser) {
                    let _reported = writeln!(io::stderr().lock(), "tools browser: {error}");
                }
            }
            Ok(Some(message)) => {
                bridge.0.lock().expect("tools broker").deliver(message);
                bridge.1.notify_all();
            }
            Ok(None) => break,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn as_lines(lines: impl IntoIterator<Item = String>) -> String {
    lines.into_iter().fold(String::new(), |mut output, line| {
        output.push_str(&line);
        output.push('\n');
        output
    })
}

fn serve(
    http: &TcpListener,
    address: SocketAddr,
    bridge: &Bridge,
    stop: &AtomicBool,
    mut stage: Stage,
    keeper: &Keeper,
) -> io::Result<()> {
    let mut pending = polls::Pending::default();
    while !stop.load(Ordering::Relaxed) {
        let keep = {
            let mut broker = bridge.0.lock().expect("tools broker");
            broker.expire();
            broker.expire_game();
            std::mem::take(&mut broker.keep)
        };
        if keep {
            keeper.by_key();
        }
        pending.respond(bridge);
        match http.accept() {
            Ok((socket, _)) => {
                drop(respond(
                    socket,
                    address,
                    bridge,
                    &mut pending,
                    &mut stage,
                    keeper,
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => pending.wait(bridge),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn respond(
    mut socket: TcpStream,
    address: SocketAddr,
    bridge: &Bridge,
    pending: &mut polls::Pending,
    stage: &mut Stage,
    keeper: &Keeper,
) -> io::Result<()> {
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&mut socket);
    let mut line = String::new();
    (&mut reader).take(8192).read_line(&mut line)?;
    let mut request = line.split_ascii_whitespace();
    let method = request.next().unwrap_or("").to_owned();
    let path = request.next().unwrap_or("").to_owned();
    let mut length = 0;
    let mut host = false;
    let mut local = false;
    let authority = address.to_string();
    let origin = format!("http://{address}");
    for _ in 0..96 {
        line.clear();
        (&mut reader).take(8192).read_line(&mut line)?;
        if line == "\r\n" {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Ok(());
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("host") {
            host = value == authority;
        }
        if name.eq_ignore_ascii_case("origin") {
            local = value == origin;
        }
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse::<usize>().unwrap_or(usize::MAX);
        }
    }
    if !host {
        return reply(
            &mut socket,
            "403 Forbidden",
            "text/plain",
            "Unexpected host",
        );
    }
    if (&*method, &*path) == ("POST", "/poll") && local && length <= 64 * 1024 {
        let mut payload = vec![0; length];
        reader.read_exact(&mut payload)?;
        return pending.poll(socket, bridge, &payload);
    }
    if (&*method, &*path) == ("POST", "/review/beside") && local && length <= 1024 {
        let mut payload = vec![0; length];
        reader.read_exact(&mut payload)?;
        stage.ask(serde_json::from_slice(&payload)?);
        return reply(&mut socket, "200 OK", "application/json", "{}");
    }
    if (&*method, &*path) == ("POST", "/review/keep") && local && length <= 1024 {
        let mut payload = vec![0; length];
        reader.read_exact(&mut payload)?;
        keeper.for_the_page(socket, &serde_json::from_slice(&payload)?);
        return Ok(());
    }
    if method == "GET"
        && let Some((mime, body)) = stage
            .get(&path)
            .or_else(|| crate::review::page::get(stage.game(), &path))
    {
        return reply_bytes(&mut socket, "200 OK", mime, &body);
    }
    let (mime, body) = match (&*method, &*path) {
        ("GET", "/") => ("text/html; charset=utf-8", PAGE),
        ("GET", "/tools.js") => ("text/javascript", SCRIPT),
        ("GET", "/time.js") => ("text/javascript", TIME),
        ("GET", "/changes.js") => ("text/javascript", CHANGES),
        ("GET", "/tools.css") => ("text/css", STYLE),
        ("GET", "/health") if bridge.0.lock().expect("tools broker").ready() => {
            ("text/plain", HEALTH)
        }
        _ => return reply(&mut socket, "404 Not Found", "text/plain", "Not found"),
    };
    reply(&mut socket, "200 OK", mime, body)
}

fn reply(socket: &mut TcpStream, status: &str, mime: &str, body: &str) -> io::Result<()> {
    reply_bytes(socket, status, mime, body.as_bytes())
}

fn reply_bytes(socket: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> io::Result<()> {
    write!(
        socket,
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: {mime}\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'self'; frame-ancestors 'none'\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    socket.write_all(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Bridge {
        /// Whether a tool outside this program has asked anything since then.
        pub(crate) fn asked_since(&self, then: Instant) -> bool {
            self.0.lock().expect("tools broker").asked_since(then)
        }
    }

    #[test]
    fn a_new_build_waits_for_a_page_whose_rule_hangs() {
        let bridge = Bridge::default();
        assert!(!bridge.page_ready());
        let fault = json!({"rule": "marsh::rules::sink", "tick": 7});
        let line = json!({"event": "hangs", "result": {"fault": fault}});
        bridge.told(line.to_string().as_bytes());
        assert_eq!(bridge.hanging().unwrap()["fault"]["tick"], 7);
        thread::scope(|scope| {
            let build = scope.spawn(|| bridge.page_ready());
            thread::sleep(Duration::from_millis(50));
            assert!(!build.is_finished());
            // The page stopped the rule, and asks again.
            assert_eq!(bridge.exchange(&[]), "");
            assert!(build.join().unwrap());
        });
    }

    #[test]
    fn the_page_of_an_agents_game_builds_with_what_the_tool_was_started_with() {
        let owner = Browser {
            program: Some("a browser".into()),
            unattended: false,
            beside: false,
            vars: [("PATH".into(), "/usr/bin".into())].into(),
        };
        let agent = owner.for_agent();
        assert_eq!(agent.vars, owner.vars);
        assert!(agent.unattended && agent.program.is_none());
    }

    /// `attach` and `thrum tools` read the marker, and mean the game that a person plays.
    #[test]
    fn an_agents_game_leaves_the_marker_to_the_game_a_person_plays() {
        let game = std::env::temp_dir().join(format!("thrum-marker-{}", std::process::id()));
        let person = Browser::default();
        let start = |browser: &Browser| Server::start(&game, false, browser).unwrap();
        let meant = || marked(&game.join(MARKER)).map(|(socket, _)| format!("http://{socket}"));
        fs::create_dir_all(&game).unwrap();

        let agent = start(&person.for_agent());
        assert_eq!(meant().unwrap(), agent.address);
        let played = start(&person);
        let second = start(&person.for_agent());
        assert_eq!(meant().unwrap(), played.address);
        drop(second);
        assert_eq!(meant().unwrap(), played.address);
        drop(played);
        assert_eq!(meant().unwrap(), agent.address);
        drop(agent);
        assert!(meant().is_none());
        fs::remove_dir_all(&game).unwrap();
    }

    #[test]
    fn native_requests_do_not_wait_for_an_unfinished_reply() -> io::Result<()> {
        let listener = Listener::bind()?;
        let stream = TcpStream::connect(listener.address()?)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut client = listener.accept()?;
        let bridge = Bridge::default();
        let stop = AtomicBool::new(false);
        assert_eq!(bridge.exchange(&[]), "");
        thread::scope(|scope| {
            let mut game = BufReader::new(stream);
            let worker = scope
                .spawn(|| native_session(&mut client, &bridge, "", &stop, &Browser::default()));
            let poll = |requests: Value| {
                bridge
                    .poll(&json!({"client":"mcp", "requests":requests}))
                    .unwrap()
            };
            let mut line = String::new();
            for id in [42, 43] {
                let _received = poll(json!([{"id":id, "request":"status"}]));
                line.clear();
                game.read_line(&mut line)?;
                let request: Value = serde_json::from_str(&line)?;
                assert_eq!(request["request"], "status");
                if id == 42 {
                    write!(game.get_mut(), "{{\"id\":{},", request["id"])?;
                } else {
                    writeln!(game.get_mut(), "\"result\":\"first\"}}")?;
                    writeln!(
                        game.get_mut(),
                        "{}",
                        json!({"id":request["id"], "result":"second"})
                    )?;
                }
            }
            drop(game);
            worker.join().expect("native tools")?;
            let events = poll(json!([]));
            assert_eq!(events[0], json!({"id":42,"result":"first"}));
            assert_eq!(events[1], json!({"id":43,"result":"second"}));
            Ok(())
        })
    }
}
