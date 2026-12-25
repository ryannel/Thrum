//! What links cost a process while nothing is said on them, and how long one message takes over loopback.
//! Run with `cargo run --release -p thrum-transport --features native --example idle [links] [seconds]`.

use std::{
    io::Write,
    process::Command,
    time::{Duration, Instant},
};
use thrum_transport::{Lane, Profile, native};

/// Processor time this process has used, as `ps` counts it: minutes, seconds and hundredths.
fn processor() -> Result<f64, Box<dyn std::error::Error>> {
    let id = std::process::id().to_string();
    let output = Command::new("ps")
        .args(["-o", "time=", "-p", &id])
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    text.trim()
        .split(':')
        .try_fold(0.0, |total, part| Ok(total * 60.0 + part.parse::<f64>()?))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let links: usize = args.next().map_or(Ok(3), |text| text.parse())?;
    let seconds: u64 = args.next().map_or(Ok(10), |text| text.parse())?;
    let profile = Profile {
        links: links.max(1),
        ..Profile::default()
    };
    let host = native::Host::start("127.0.0.1:0".parse()?, profile.clone())?;
    let ticket = loop {
        if let Some(ticket) = host.ticket() {
            break ticket;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let clients = (0..links)
        .map(|_| native::connect(&ticket, profile.clone()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut accepted = Vec::new();
    while accepted.len() < links || !clients.iter().all(thrum_transport::Link::is_open) {
        accepted.extend(host.accept());
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_secs(1));

    let (before, started) = (processor()?, Instant::now());
    std::thread::sleep(Duration::from_secs(seconds));
    let used = (processor()? - before) / started.elapsed().as_secs_f64();
    writeln!(
        std::io::stdout(),
        "{links} idle links, both ends in one process: {:.2}% of one processor over {seconds} s",
        used * 100.0
    )?;

    for lane in [Lane::Reliable, Lane::Datagram] {
        let mut delays = Vec::new();
        for index in 0..400_u64 {
            // Off the beat of any timer.
            std::thread::sleep(Duration::from_micros(2_000 + index * 37 % 1_000));
            let sent = Instant::now();
            clients[0].send(lane, &index.to_le_bytes(), 0)?;
            while accepted.iter().all(|link| link.receive(lane).is_none()) {
                if sent.elapsed() > Duration::from_millis(500) {
                    break;
                }
                std::hint::spin_loop();
            }
            delays.push(sent.elapsed());
        }
        delays.sort_unstable();
        writeln!(
            std::io::stdout(),
            "{lane:?}: from send to arrival, middle {:?}, one in twenty over {:?}",
            delays[delays.len() / 2],
            delays[delays.len() * 19 / 20]
        )?;
    }
    Ok(())
}
