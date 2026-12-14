//! Small controllable process that keeps (or deliberately ignores) the launch contract.

use std::{
    io::{self, Read, Write},
    net::UdpSocket,
    path::PathBuf,
    thread,
    time::Duration,
};

fn ticket_report(bind: &str, mode: &str) -> String {
    let rule_set = if mode == "wrong" { "f" } else { "1" }.repeat(64);
    serde_json::json!({"event": "host", "rule_set": rule_set, "ticket": format!("thrum1@{bind}@{}", "a".repeat(64))}).to_string()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let folder = PathBuf::from(args.next().ok_or("state folder is required")?);
    if let Some(port) = args.next() {
        return clocked_service(&folder, port.to_string_lossy().parse()?);
    }
    let mode = std::fs::read_to_string(folder.join("mode")).unwrap_or_default();
    let bind = std::env::var("THRUM_HOST_BIND")?;
    let empty = std::env::var("THRUM_HOST_EMPTY_SECONDS")?;
    let longest = std::env::var("THRUM_HOST_LONGEST_SECONDS")?;
    let socket = UdpSocket::bind(&bind)?;
    let port = socket.local_addr()?.port();
    std::fs::write(
        folder.join(format!("{port}.start")),
        format!("{bind} {empty} {longest} {}", std::process::id()),
    )?;
    let (send, stop) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _read = io::stdin().read(&mut [0]);
        let _result = send.send(());
    });
    if mode == "held" {
        while !folder.join("report").exists() {
            if stop.try_recv().is_ok() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    if mode != "silent" {
        let report = ticket_report(&bind, &mode);
        let mut out = io::stdout().lock();
        write!(out, "{report}")?;
        if mode == "partial" {
            out.flush()?;
            std::fs::write(
                folder.join(format!("{port}.partial")),
                b"report has no newline",
            )?;
            if stop.recv().is_ok() {
                writeln!(out)?;
                out.flush()?;
                std::fs::write(
                    folder.join(format!("{port}.stop")),
                    b"stdin closed; late newline written",
                )?;
            }
            return Ok(());
        }
        writeln!(out)?;
        out.flush()?;
        if mode == "noisy" {
            let mut err = io::stderr().lock();
            for index in 0..10_000 {
                writeln!(out, "stdout {index}")?;
                writeln!(err, "stderr {index}")?;
            }
            writeln!(out, "long {}  ", "x".repeat(24_000))?;
            writeln!(err, "long {}  ", "y".repeat(24_000))?;
            let sinks: [&mut dyn Write; 2] = [&mut out, &mut err];
            for sink in sinks {
                writeln!(sink, "Ticket format is thrum1@<address>@<hash>")?;
                writeln!(sink, "{report}")?;
                writeln!(sink, "wide {}  ", "z".repeat(128 * 1024))?;
                writeln!(sink, "larger {}  ", "aB7!".repeat(288 * 1024))?;
                writeln!(sink, "{} {report}", "hidden".repeat(12 * 1024))?;
                writeln!(sink, "after large diagnostics")?;
            }
            std::fs::write(folder.join(format!("{port}.noisy")), b"all lines written")?;
        }
        if mode == "saturating" {
            let payload = "s".repeat(48 * 1024);
            for _ in 0..192 {
                writeln!(out, "{payload}")?;
            }
            std::fs::write(
                folder.join(format!("{port}.saturating")),
                b"all lines written",
            )?;
        }
    }
    loop {
        if folder.join(format!("{port}.exit")).exists() {
            std::fs::remove_file(folder.join(format!("{port}.exit")))?;
            break;
        }
        if stop.try_recv().is_ok() {
            std::fs::write(folder.join(format!("{port}.stop")), b"stdin closed")?;
            if mode != "ignore" {
                break;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

// Run the real service with a manual clock and a separate trace pipe. Only
// the serving thread sees the stop edge and then waits for log completion.
fn clocked_service(folder: &std::path::Path, port: u16) -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    let config = thrum_matches::Config {
        host: std::env::current_exe()?,
        host_args: vec![folder.as_os_str().to_owned()],
        ports: port..=port,
        host_logs: true,
        ..thrum_matches::Config::default()
    };
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let owner = thread::current().id();
    let phase = Arc::new(AtomicU64::new(0));
    let watch = Arc::clone(&phase);
    thrum_matches::serve(
        listener,
        config,
        || {
            let stopping = folder.join("shutdown").exists();
            if stopping {
                watch.store(1, Ordering::SeqCst);
            }
            stopping
        },
        move || {
            if thread::current().id() == owner && phase.load(Ordering::SeqCst) != 0 {
                match phase.fetch_add(1, Ordering::SeqCst) {
                    1 => writeln!(io::stderr(), "stop at 0 ms").expect("stop trace"),
                    2 => writeln!(io::stderr(), "draining at 0 ms").expect("clock trace"),
                    3 => writeln!(io::stderr(), "draining at 900 ms").expect("clock trace"),
                    4 => writeln!(io::stderr(), "still draining at 900 ms").expect("clock trace"),
                    _ => {}
                }
            }
            if phase.load(Ordering::SeqCst) >= 4 {
                Duration::from_millis(900)
            } else {
                Duration::ZERO
            }
        },
    )?;
    Ok(())
}
