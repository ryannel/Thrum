#[cfg(unix)]
use std::{
    fs::File,
    process::{Child, Stdio},
};

use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_matches::Config;

pub(super) const RULE: &str = "1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const OTHER: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
pub(super) const ORIGIN: &str = "http://127.0.0.1:9555";

pub(super) struct Folder(pub(super) PathBuf);
impl Folder {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self::new_in(&std::env::temp_dir(), &NEXT)
    }

    fn candidate(parent: &Path, index: u64) -> PathBuf {
        parent.join(format!("thrum-matches-{}-{index}", std::process::id()))
    }

    fn new_in(parent: &Path, next: &AtomicU64) -> Self {
        loop {
            let path = Self::candidate(parent, next.fetch_add(1, Ordering::Relaxed));
            // Claim an empty directory without taking ownership of a prior run's files.
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create run folder {}: {error}", path.display()),
            }
        }
    }

    pub(super) fn mode(&self, mode: &str) {
        fs::write(self.0.join("mode"), mode).expect("set mode");
    }

    pub(super) fn mark(&self, port: u16, event: &str) -> PathBuf {
        self.0.join(format!("{port}.{event}"))
    }

    pub(super) fn end(&self, port: u16) {
        fs::write(self.mark(port, "exit"), "").expect("end stand-in");
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

#[test]
fn run_folders_survive_a_stale_candidate() {
    let parent = Folder::new();
    let stale = Folder::candidate(&parent.0, 0);
    fs::create_dir(&stale).expect("prior run folder");
    let marker = stale.join("marker");
    fs::write(&marker, "prior run").expect("prior run marker");

    let next = AtomicU64::new(0);
    let first = Folder::new_in(&parent.0, &next);
    let second = Folder::new_in(&parent.0, &next);
    assert_ne!(first.0, second.0);
    for folder in [&first, &second] {
        assert_ne!(folder.0, stale);
        assert!(
            fs::read_dir(&folder.0)
                .expect("new run folder")
                .next()
                .is_none()
        );
    }

    let first_path = first.0.clone();
    let second_path = second.0.clone();
    first.mode("first run");
    second.mode("second run");
    drop(first);
    assert!(!first_path.exists());
    assert_eq!(
        fs::read_to_string(second_path.join("mode")).expect("second run file"),
        "second run"
    );
    drop(second);
    assert!(!second_path.exists());
    assert_eq!(
        fs::read_to_string(marker).expect("prior run file"),
        "prior run"
    );
}

pub(super) fn available_ports(count: u16) -> std::ops::RangeInclusive<u16> {
    // Nobody in this test binary reuses a range. Nextest runs each test in its
    // own process, with randomized ephemeral starts from the kernel.
    static USED: std::sync::Mutex<Vec<std::ops::RangeInclusive<u16>>> =
        std::sync::Mutex::new(Vec::new());
    let mut used = USED.lock().expect("allocated test port ranges");
    loop {
        let first = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("ephemeral UDP socket");
        let low = first.local_addr().expect("socket address").port();
        let Some(high) = low.checked_add(count - 1) else {
            continue;
        };
        let ports = low..=high;
        if used
            .iter()
            .any(|range| range.contains(&low) || ports.contains(range.start()))
        {
            continue;
        }
        if (low + 1..=high)
            .map(|p| UdpSocket::bind((Ipv4Addr::LOCALHOST, p)))
            .collect::<std::io::Result<Vec<_>>>()
            .is_ok()
        {
            used.push(ports.clone());
            return ports;
        }
    }
}

pub(super) fn config(folder: &Folder, ports: std::ops::RangeInclusive<u16>) -> Config {
    // Separate the executable's first launch (including OS verification on the
    // Mac) from the short, intentional report/stop window exercised in a test.
    static LOADED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    LOADED.get_or_init(|| {
        let probe = Command::new(env!("CARGO_BIN_EXE_match-stand-in"))
            .output()
            .expect("launch the stand-in");
        assert!(
            !probe.status.success()
                && String::from_utf8_lossy(&probe.stderr).contains("state folder is required"),
            "stand-in must reach argument validation",
        );
    });
    Config {
        ports,
        host: env!("CARGO_BIN_EXE_match-stand-in").into(),
        host_args: vec![folder.0.clone().into_os_string()],
        matches: 4,
        creates_per_minute: 30,
        stop_wait: Duration::from_millis(200),
        report_wait: Duration::from_secs(5),
        host_logs: false,
        ..Config::default()
    }
}

pub(super) struct InProcess {
    pub(super) api: Api,
    stop: Arc<AtomicBool>,
    clock: Arc<AtomicU64>,
    server: Option<thread::JoinHandle<std::io::Result<()>>>,
}

impl InProcess {
    pub(super) fn start(config: Config) -> Self {
        let listener = TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).expect("dual-stack TCP");
        let stop = Arc::new(AtomicBool::new(false));
        let clock = Arc::new(AtomicU64::new(0));
        let watch = Arc::clone(&stop);
        let now = Arc::clone(&clock);
        let api = Api(listener.local_addr().expect("listen address").port());
        let server = thread::spawn(move || {
            thrum_matches::serve(
                listener,
                config,
                || watch.load(Ordering::Relaxed),
                move || Duration::from_secs(now.load(Ordering::Relaxed)),
            )
        });
        Self {
            api,
            stop,
            clock,
            server: Some(server),
        }
    }

    pub(super) fn set_seconds(&self, seconds: u64) {
        self.clock.store(seconds, Ordering::Relaxed);
    }
}

impl Drop for InProcess {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.server
            .take()
            .expect("worker")
            .join()
            .expect("server thread")
            .expect("service");
    }
}

#[cfg(unix)]
pub(super) struct Process {
    pub(super) api: Api,
    pub(super) child: Child,
    pub(super) log: PathBuf,
}

#[cfg(unix)]
impl Process {
    pub(super) fn start(folder: &Folder, cfg: &Config, name: &str) -> Self {
        Self::start_with_stdout(folder, cfg, name, None)
    }

    pub(super) fn start_with_stdout(
        folder: &Folder,
        cfg: &Config,
        name: &str,
        stdout: Option<Stdio>,
    ) -> Self {
        let log = folder.0.join(format!("{name}.out"));
        let stdout = stdout.unwrap_or_else(|| File::create(&log).expect("stdout log file").into());
        let started = Instant::now();
        let child = Command::new(env!("CARGO_BIN_EXE_thrum-matches"))
            .args(&cfg.host_args)
            .env("THRUM_MATCH_LISTEN", "127.0.0.1:0")
            .env("THRUM_MATCH_HOST", &cfg.host)
            .env(
                "THRUM_MATCH_PORTS",
                format!("{}-{}", cfg.ports.start(), cfg.ports.end()),
            )
            .env("THRUM_MATCH_MAX_MATCHES", cfg.matches.to_string())
            .env(
                "THRUM_MATCH_CREATES_PER_MINUTE",
                cfg.creates_per_minute.to_string(),
            )
            .env(
                "THRUM_MATCH_REPORT_MS",
                cfg.report_wait.as_millis().to_string(),
            )
            .env("THRUM_MATCH_STOP_MS", cfg.stop_wait.as_millis().to_string())
            .env(
                "THRUM_MATCH_REQUEST_MS",
                cfg.request_wait.as_millis().to_string(),
            )
            .env("THRUM_MATCH_HOST_LOGS", cfg.host_logs.to_string())
            .env("THRUM_MATCH_REQUEST_LOGS", cfg.request_logs.to_string())
            .env("THRUM_MATCH_EMPTY_SECONDS", cfg.empty.as_secs().to_string())
            .env(
                "THRUM_MATCH_LONGEST_SECONDS",
                cfg.longest.as_secs().to_string(),
            )
            .stdin(Stdio::null())
            .stdout(stdout)
            .spawn()
            .expect("service process");
        let mut server = Self {
            api: Api(0),
            child,
            log,
        };
        let result = server.announcement(started);
        let status = server.child.try_wait().expect("service status");
        let line = match (result, status) {
            (Ok(line), None) => line,
            (result, status) => panic!(
                "service {} waiting for listening line: {result:?}, status {}",
                server.child.id(),
                status.map_or_else(|| "running".to_owned(), |exit| exit.to_string())
            ),
        };
        let Some(port) = line
            .strip_prefix("listening 127.0.0.1:")
            .and_then(|tail| tail.strip_suffix('\n'))
            .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u16>().ok())
            .filter(|port| *port != 0)
        else {
            panic!(
                "service {} invalid listening line {line:?}, status running",
                server.child.id()
            );
        };
        server.api = Api(port);
        writeln!(
            std::io::stdout().lock(),
            "ready {name} pid={} 127.0.0.1:{port} in {:?}",
            server.child.id(),
            started.elapsed()
        )
        .expect("startup trace");
        server
    }

    fn announcement(&mut self, started: Instant) -> std::io::Result<String> {
        use std::io::Error;
        let limit = Duration::from_secs(60);
        let timeout = || Error::new(ErrorKind::TimedOut, "no listening line within 60s");
        if let Some(mut pipe) = self.child.stdout.take() {
            // Return the original pipe without reading ahead into host traffic.
            let (send, receive) = std::sync::mpsc::channel();
            thread::spawn(move || {
                let mut line = String::new();
                let result = BufReader::with_capacity(1, (&mut pipe).take(64)).read_line(&mut line);
                drop(send.send((pipe, result, line)));
            });
            let (pipe, result, line) = receive
                .recv_timeout(limit.saturating_sub(started.elapsed()))
                .or_else(|_| receive.try_recv())
                .map_err(|_| timeout())?;
            self.child.stdout = Some(pipe);
            if result? == 0 {
                return Err(Error::new(
                    ErrorKind::UnexpectedEof,
                    "service stdout closed",
                ));
            }
            return Ok(line);
        }

        // A regular file can reach temporary EOF between writes. Read through
        // a separate offset, sampling once more after the watchdog expires.
        let mut file = BufReader::new(File::open(&self.log)?.take(64));
        let mut line = String::new();
        loop {
            let expired = started.elapsed() >= limit;
            file.read_line(&mut line)?;
            if line.ends_with('\n') || line.len() == 64 {
                return Ok(line);
            }
            if self.child.try_wait()?.is_some() {
                return Err(Error::new(
                    ErrorKind::UnexpectedEof,
                    format!("service exited after {line:?}"),
                ));
            }
            if expired {
                return Err(timeout());
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    pub(super) fn stop(&mut self) {
        self.signal_stop();
        self.wait_stopped();
    }

    pub(super) fn signal_stop(&self) {
        let status = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .expect("signal service");
        assert!(status.success());
    }

    pub(super) fn wait_stopped(&mut self) {
        assert!(
            wait(Duration::from_secs(4), || self
                .child
                .try_wait()
                .expect("service status"))
            .success()
        );
    }
}

#[cfg(unix)]
impl Drop for Process {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            drop(
                Command::new("kill")
                    .args(["-TERM", &self.child.id().to_string()])
                    .status(),
            );
            for _ in 0..200 {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

pub(super) fn wait<T>(limit: Duration, mut sample: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if let Some(value) = sample() {
            return value;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("expected state did not arrive within {limit:?}");
}

#[derive(Clone, Copy)]
pub(super) struct Api(pub(super) u16);

pub(super) struct Answer {
    pub(super) head: String,
    pub(super) status: u16,
    pub(super) body: Value,
}
impl Answer {
    pub(super) fn refusal(&self, reason: &str) {
        assert_eq!(self.body, json!({"reason": reason}), "HTTP {}", self.status);
    }
}

impl Api {
    pub(super) fn socket(self, v6: bool) -> std::io::Result<TcpStream> {
        let ip = if v6 {
            Ipv6Addr::LOCALHOST.into()
        } else {
            Ipv4Addr::LOCALHOST.into()
        };
        let socket =
            TcpStream::connect_timeout(&SocketAddr::new(ip, self.0), Duration::from_secs(1))?;
        socket.set_read_timeout(Some(Duration::from_secs(7)))?;
        Ok(socket)
    }

    pub(super) fn headers(path: &str, body_len: usize, headers: &str) -> String {
        format!(
            "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {body_len}\r\n{headers}\r\n"
        )
    }

    pub(super) fn post(self, v6: bool, path: &str, body: &Value, extras: &str) -> Answer {
        let body = body.to_string();
        let bytes = Self::headers(path, body.len(), extras) + &body;
        self.send(v6, &bytes)
    }

    pub(super) fn send(self, v6: bool, request: &str) -> Answer {
        let mut socket = self.socket(v6).expect("HTTP socket");
        // A pre-head refusal may arrive before the test has written its request.
        drop(socket.write_all(request.as_bytes()));
        read_answer(socket)
    }

    pub(super) fn create(self) -> Answer {
        self.post(false, "/create", &json!({"rule_set": RULE}), "")
    }

    pub(super) fn resolve(self, code: &str) -> Answer {
        self.post(
            false,
            "/resolve",
            &json!({"rule_set": RULE, "code": code}),
            "",
        )
    }

    pub(super) fn health(self) -> Answer {
        self.send(false, "GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
    }
}

pub(super) fn read_answer(socket: TcpStream) -> Answer {
    let mut reader = BufReader::new(socket);
    let mut head = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(
            reader.read_line(&mut line).expect("response header"),
            0,
            "missing response: {head}"
        );
        head.push_str(&line);
        if line == "\r\n" {
            break;
        }
    }
    let status = head
        .split_ascii_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("numeric status");
    let len = if status == 204 {
        assert!(!head.contains("Content-Length:"));
        0
    } else {
        head.lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .expect("framing")
            .parse()
            .expect("body length")
    };
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes).expect("whole response body");
    let body = if len == 0 {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("JSON response")
    };
    Answer { head, status, body }
}

pub(super) fn port(value: &Value) -> u16 {
    value["ticket"]
        .as_str()
        .expect("ticket")
        .parse::<thrum_transport::Ticket>()
        .expect("valid ticket")
        .address
        .parse::<SocketAddr>()
        .expect("address")
        .port()
}

pub(super) fn unused(port: u16) -> bool {
    UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}
