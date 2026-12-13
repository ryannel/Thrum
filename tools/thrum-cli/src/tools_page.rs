//! Loopback tools page and routing between browser clients and the launched game.

mod broker;

use std::{
    ffi::OsString,
    fs,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use crate::{
    Result,
    dev_link::{Client, Listener},
};
use broker::Broker;

const PAGE: &str = include_str!("../support/tools.html");
const SCRIPT: &str = include_str!("../support/tools.js");
const STYLE: &str = include_str!("../support/tools.css");
const TICK: Duration = Duration::from_millis(12);
const MARKER: &str = "target/.thrum-tools";
const HEALTH: &str = "Thrum tools ready";

/// The owner's opener is interactive. An unattended run has a URL-only route
/// unless its caller explicitly provides an owned browser driver.
#[derive(Clone, Default)]
pub(super) struct Browser {
    pub(super) program: Option<OsString>,
    pub(super) unattended: bool,
    pub(super) sitting: Option<String>,
    pub(super) needs_sitting: bool,
}

impl Browser {
    pub(super) fn select(&mut self, background: Option<&str>, role: bool, built_in: bool) {
        self.needs_sitting =
            cfg!(target_os = "macos") && role && (built_in || background == Some("0"));
        self.unattended = if cfg!(target_os = "macos") && role {
            !self.needs_sitting
        } else {
            background.map_or(role, |value| value == "1")
        };
    }

    #[cfg(any(target_os = "macos", test))]
    fn admitted(&self, live: impl FnOnce(Option<&str>) -> bool) -> bool {
        !self.needs_sitting || live(self.sitting.as_deref())
    }
}

#[derive(Clone, Default)]
pub(super) struct Bridge(Arc<Mutex<Broker>>);

impl Bridge {
    pub(super) fn reset(&self) {
        self.0.lock().expect("tools broker").disconnect();
    }

    pub(super) fn ready(&self) -> bool {
        self.0.lock().expect("tools broker").ready()
    }

    pub(super) fn poll(&self, input: &Value) -> Option<std::collections::VecDeque<Value>> {
        let mut broker = self.0.lock().expect("tools broker");
        broker.expire_game();
        broker.poll(input, true)
    }

    pub(super) fn exchange(&self, input: &[u8]) -> String {
        let mut broker = self.0.lock().expect("tools broker");
        broker.expire_game();
        broker.heard();
        for message in input.split(|byte| *byte == b'\n') {
            if let Ok(value) = serde_json::from_slice(message) {
                broker.deliver(value);
            }
        }
        as_lines(broker.outgoing())
    }
}

pub(super) struct Server {
    pub(super) address: String,
    pub(super) bridge: Bridge,
    pub(super) link: Option<Listener>,
    marker: PathBuf,
    stop: Arc<AtomicBool>,
    workers: Vec<thread::JoinHandle<io::Result<()>>>,
}

impl Server {
    pub(super) fn start(game: &Path, web: bool, browser: &Browser) -> Result<Self> {
        let http = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let socket = http.local_addr()?;
        let address = format!("http://{socket}");
        http.set_nonblocking(true)?;
        let bridge = Bridge::default();
        let stop = Arc::new(AtomicBool::new(false));
        let marker = game.join(MARKER);
        let mut server = Self {
            address,
            bridge,
            link: None,
            marker,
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
                move || serve(&http, socket, &bridge, &stop)
            })?);
        fs::create_dir_all(game.join("target"))?;
        let staged = server
            .marker
            .with_extension(format!("tools-{}", std::process::id()));
        fs::write(&staged, &server.address)?;
        fs::rename(staged, &server.marker)?;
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
        }
    }
}

pub(super) fn open_running(game: &Path, browser: &Browser) -> Result<()> {
    let absent = || "no game running here; start one with thrum run";
    let address = fs::read_to_string(game.join(MARKER)).map_err(|_| absent())?;
    let socket = address
        .strip_prefix("http://")
        .and_then(|host| host.parse::<SocketAddr>().ok())
        .filter(|socket| socket.ip() == Ipv4Addr::LOCALHOST)
        .ok_or_else(absent)?;
    let mut stream =
        TcpStream::connect_timeout(&socket, Duration::from_millis(300)).map_err(|_| absent())?;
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
    open(&format!("{address}/"), browser)
}

fn open(address: &str, browser: &Browser) -> Result<()> {
    #[cfg(target_os = "macos")]
    if !browser.admitted(thrum_panel_policy::live) {
        return Err(thrum_panel_policy::SITTING_REQUIRED.into());
    }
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
    let status = command.arg(address).stdin(Stdio::null()).status()?;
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
        bridge.0.lock().expect("tools broker").disconnect();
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
    client.set_timeouts(TICK)?;
    let mut line = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let outgoing = {
            let mut broker = bridge.0.lock().expect("tools broker");
            broker.heard();
            broker.outgoing()
        };
        for request in outgoing {
            client.send_line(&request)?;
        }
        match client.read_line(&mut line) {
            Ok(Some(message)) if message["event"] == "open_tools" => {
                if let Err(error) = open(&format!("{address}/"), browser) {
                    let _reported = writeln!(io::stderr().lock(), "tools browser: {error}");
                }
            }
            Ok(Some(message)) => bridge.0.lock().expect("tools broker").deliver(message),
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
) -> io::Result<()> {
    while !stop.load(Ordering::Relaxed) {
        {
            let mut broker = bridge.0.lock().expect("tools broker");
            broker.expire();
            broker.expire_game();
        }
        match http.accept() {
            Ok((socket, _)) => {
                drop(respond(socket, address, bridge));
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => thread::sleep(TICK),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn respond(mut socket: TcpStream, address: SocketAddr, bridge: &Bridge) -> io::Result<()> {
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
        let events = serde_json::from_slice::<Value>(&payload)
            .ok()
            .and_then(|request| {
                let mut broker = bridge.0.lock().expect("tools broker");
                let events = broker.poll(&request, false)?;
                Some(json!({"ready": broker.ready(), "events": events}).to_string())
            });
        return if let Some(events) = events {
            reply(&mut socket, "200 OK", "application/json", &events)
        } else {
            reply(
                &mut socket,
                "400 Bad Request",
                "text/plain",
                "Invalid tools request",
            )
        };
    }
    let (mime, body) = match (&*method, &*path) {
        ("GET", "/") => ("text/html; charset=utf-8", PAGE),
        ("GET", "/tools.js") => ("text/javascript", SCRIPT),
        ("GET", "/tools.css") => ("text/css", STYLE),
        ("GET", "/health") if bridge.0.lock().expect("tools broker").ready() => {
            ("text/plain", HEALTH)
        }
        _ => return reply(&mut socket, "404 Not Found", "text/plain", "Not found"),
    };
    reply(&mut socket, "200 OK", mime, body)
}

fn reply(socket: &mut TcpStream, status: &str, mime: &str, body: &str) -> io::Result<()> {
    write!(
        socket,
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: {mime}\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'self'; frame-ancestors 'none'\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod panel_tests {
    use super::*;

    #[test]
    fn panel_decision_checks_an_attended_browser_only_in_role_runs() {
        let mut browser = Browser::default();
        for (background, role, built_in, unattended, required) in [
            (None, false, false, false, false),
            (Some("0"), false, false, false, false),
            (None, true, false, true, false),
            (Some("0"), true, false, false, true),
            (None, true, true, false, true),
        ] {
            browser.select(background, role, built_in);
            let required = cfg!(target_os = "macos") && required;
            let unattended = unattended || (!cfg!(target_os = "macos") && role && built_in);
            assert_eq!(browser.unattended, unattended);
            for reference in [
                None,
                Some("ended"),
                Some("made-up"),
                Some("owner-gone"),
                Some("live"),
            ] {
                browser.sitting = reference.map(str::to_owned);
                let result = browser.admitted(|candidate| {
                    assert!(required, "unexpected sitting lookup");
                    candidate == Some("live")
                });
                assert_eq!(result, !required || reference == Some("live"));
            }
        }
    }
}
