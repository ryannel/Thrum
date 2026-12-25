//! `thrum serve` keeps MATCH-HOSTING's launch contract (GAME-SDK WP26.2).
//!
//! Each case starts the windowless host `thrum serve` builds and runs, as its own process with the
//! contract's values in its environment, and joins it over loopback with a player's game: the same
//! program run as a scripted peer, since a replica restores only a world of its own build. The
//! setup script `build_sdk_programs.py` finds the program outside the case timers.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::{SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use serde_json::Value;

/// The contract's bound on a host's exit after it stops.
const STOP: Duration = Duration::from_secs(5);
/// How long a started program may take to write its first line. The contract sets no bound, and macOS may hold
/// a program it has not scanned for many seconds, though the setup script starts this one once beforehand.
const START: Duration = Duration::from_secs(20);
/// The fixture game's grace, in its description.
const GRACE: Duration = Duration::from_secs(3);

fn fixture() -> &'static Path {
    static FIXTURE: OnceLock<PathBuf> = OnceLock::new();
    FIXTURE.get_or_init(|| super::sdk_programs::sdk_program("THRUM_SDK_SERVE"))
}

fn free_port() -> SocketAddr {
    UdpSocket::bind("127.0.0.1:0")
        .and_then(|socket| socket.local_addr())
        .expect("a loopback port")
}

/// A slot folder of this case's own, removed when the case ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "thrum-serve-contract-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(std::fs::remove_dir_all(&path));
        std::fs::create_dir_all(&path).expect("slot folder");
        Self(path)
    }

    /// Every file with its bytes, so a change of any kind is seen.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = std::fs::read_dir(&self.0)
            .expect("slot folder")
            .map(|entry| {
                let entry = entry.expect("slot entry");
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    std::fs::read(entry.path()).expect("slot bytes"),
                )
            })
            .collect();
        files.sort();
        files
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// The launch contract's three values.
#[derive(Clone, Copy)]
struct Contract {
    bind: SocketAddr,
    empty: u64,
    longest: u64,
}

impl Contract {
    fn on_a_free_port(empty: u64, longest: u64) -> Self {
        Self {
            bind: free_port(),
            empty,
            longest,
        }
    }
}

fn spawn(contract: Option<Contract>, folder: &Folder) -> (Child, Instant) {
    let mut command = Command::new(fixture());
    // The arguments `thrum serve` passes, with the slot folder a hand run would use.
    command
        .args(["--thrum-serve", "127.0.0.1:0", "--thrum-slot-directory"])
        .arg(&folder.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if let Some(contract) = contract {
        // `thrum serve` passes the service's three values on as these options.
        command
            .arg("--thrum-host-bind")
            .arg(contract.bind.to_string())
            .arg("--thrum-host-empty-seconds")
            .arg(contract.empty.to_string())
            .arg("--thrum-host-longest-seconds")
            .arg(contract.longest.to_string());
    }
    let spawned = Instant::now();
    (command.spawn().expect("start the windowless host"), spawned)
}

/// Read one line within a deadline, handing the reader back. None when the output closed.
fn line(
    mut output: BufReader<ChildStdout>,
    wait: Duration,
) -> (Option<String>, BufReader<ChildStdout>) {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let read = output.read_line(&mut text).ok().filter(|count| *count > 0);
        drop(send.send((read.map(|_| text), output)));
    });
    receive
        .recv_timeout(wait)
        .expect("a line or the end of output in time")
}

/// A windowless host process and what it reported.
struct Host {
    child: Child,
    input: Option<ChildStdin>,
    output: Option<BufReader<ChildStdout>>,
    spawned: Instant,
    /// When its first line arrived. What the contract bounds above is counted from here, so that a slow start
    /// is not taken for a slow end.
    reported: Instant,
    ticket: String,
    rule_set: String,
}

impl Host {
    /// Start a host under the contract and read its report, which must be its first line.
    fn contract(contract: Contract, folder: &Folder) -> Self {
        let (mut child, spawned) = spawn(Some(contract), folder);
        let output = BufReader::new(child.stdout.take().expect("piped output"));
        let (first, output) = line(output, START);
        let reported = Instant::now();
        let first = first.expect("a contract host reports before anything else");
        let report: Value =
            serde_json::from_str(first.trim_end()).expect("the report is one line of JSON");
        assert_eq!(report["event"], "host", "{first}");
        let ticket = report["ticket"].as_str().expect("ticket text").to_owned();
        let address = ticket
            .strip_prefix("thrum1@")
            .and_then(|rest| rest.rsplit_once('@'))
            .map(|(address, _)| address);
        assert_eq!(address, Some(contract.bind.to_string().as_str()), "{first}");
        let rule_set = report["rule_set"]
            .as_str()
            .expect("rule-set text")
            .to_owned();
        assert!(
            rule_set.len() == 64
                && rule_set
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "{first}"
        );
        Self {
            input: child.stdin.take(),
            child,
            output: Some(output),
            spawned,
            reported,
            ticket,
            rule_set,
        }
    }

    /// Start a host by hand, as `thrum serve` runs with no contract, and read its ticket. A
    /// hand-run host prints no identity: it is the one a contract host of this program reports.
    fn by_hand(folder: &Folder, rule_set: &str) -> Self {
        let (mut child, spawned) = spawn(None, folder);
        let mut output = BufReader::new(child.stdout.take().expect("piped output"));
        let ticket = loop {
            let (next, reader) = line(output, START);
            output = reader;
            let next = next.expect("a hand-run host prints its ticket");
            if let Some(ticket) = next.trim_end().strip_prefix("Match ticket serve/") {
                break ticket.to_owned();
            }
        };
        Self {
            input: child.stdin.take(),
            child,
            output: Some(output),
            spawned,
            reported: Instant::now(),
            ticket,
            rule_set: rule_set.to_owned(),
        }
    }

    fn running(&mut self) -> bool {
        self.child.try_wait().expect("host status").is_none()
    }

    /// Wait for the host to exit, returning its status and when, from its start.
    fn exit(&mut self, wait: Duration) -> (ExitStatus, Duration) {
        let status = thrum_test_support::wait::until("the host exits", wait, || {
            self.child.try_wait().expect("host status")
        });
        (status, self.spawned.elapsed())
    }

    /// Close the host's input, as the service does to stop it.
    fn close_input(&mut self) -> Instant {
        drop(self.input.take());
        Instant::now()
    }

    fn stop(&mut self) {
        self.close_input();
        let (status, _) = self.exit(STOP);
        assert!(status.success(), "{status}");
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// A player's game: the host's program run as a scripted peer.
struct Peer {
    child: Child,
    commands: ChildStdin,
    answers: BufReader<ChildStdout>,
}

impl Peer {
    fn join(host: &Host, token: Option<&str>) -> Self {
        Self::join_as(host, &host.rule_set, token)
    }

    fn join_as(host: &Host, rule_set: &str, token: Option<&str>) -> Self {
        let mut child = Command::new(fixture())
            .arg("peer")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the player's game");
        let mut peer = Self {
            commands: child.stdin.take().expect("piped input"),
            answers: BufReader::new(child.stdout.take().expect("piped output")),
            child,
        };
        let token = token.map_or_default(|token| format!(" {token}"));
        peer.ask(&format!("join {} {rule_set}{token}", host.ticket));
        peer
    }

    fn ask(&mut self, command: &str) -> Value {
        writeln!(self.commands, "{command}").expect("send a peer command");
        self.commands.flush().expect("send a peer command");
        let mut answer = String::new();
        self.answers
            .read_line(&mut answer)
            .expect("read the peer's answer");
        let answer: Value = serde_json::from_str(&answer).expect("one line of JSON");
        assert!(answer.get("error").is_none(), "{command}: {answer}");
        answer
    }

    /// Wait for a seat, synchronized with the match. Returns the seat.
    fn seated(&mut self) -> u64 {
        self.ask("seated")["seat"].as_u64().expect("a seat")
    }

    /// Whether the lobby offers Continue beside Start.
    fn offers_continue(&mut self) -> bool {
        self.ask("offers")["continue"]
            .as_bool()
            .expect("an offer reading")
    }

    /// Press Start, returning the run's progress and saved tally after the first scene's entry.
    /// A new run's are one and one; continuing a checkpoint or reading a saved tally raises them.
    fn start(&mut self) -> (u32, u32) {
        let probe = self.ask("start")["probe"]
            .as_str()
            .expect("a probe")
            .to_owned();
        let mut values = probe
            .split(' ')
            .map(|value| value.parse().expect("a number"));
        (
            values.next().expect("progress"),
            values.next().expect("tally"),
        )
    }

    /// Wait for the match's end and return how the player was told it ended.
    fn ended(&mut self, wait: Duration) -> String {
        self.ask(&format!("stopped {}", wait.as_millis()))["ended"]
            .as_str()
            .expect("an end")
            .to_owned()
    }

    /// Close the link without giving up the seat, as a lost connection does, and return the
    /// seat's token. The game keeps running, so its transport sends the close.
    fn drop_link(&mut self) -> Option<String> {
        self.ask("drop")["token"].as_str().map(str::to_owned)
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn stopped(end: &str) -> bool {
    end.starts_with("Ended(Stopped,")
}

#[test]
fn binds_its_port_reports_first_and_ends_after_the_empty_time() {
    let folder = Folder::new();
    // A host that cannot bind its assigned port fails and reports nothing.
    let holder = UdpSocket::bind("127.0.0.1:0").expect("a loopback port");
    let held = Contract {
        bind: holder.local_addr().expect("port"),
        empty: 1,
        longest: 30,
    };
    let (mut child, _) = spawn(Some(held), &folder);
    let output = BufReader::new(child.stdout.take().expect("piped output"));
    let (first, _output) = line(output, START);
    assert_eq!(first, None, "a host that could not bind reported");
    assert!(!child.wait().expect("host status").success());
    drop(holder);

    // Given a free port it binds it and reports first, and ends itself when nobody joins.
    let contract = Contract::on_a_free_port(1, 30);
    let mut host = Host::contract(contract, &folder);
    let reported = host.reported - host.spawned;
    // SESSION refuses a game of another identity, which holds no seat. A game of the reported
    // identity is admitted in every other case.
    let mut other = host.rule_set.clone().into_bytes();
    other[0] = if other[0] == b'0' { b'1' } else { b'0' };
    let mut refused = Peer::join_as(&host, &String::from_utf8(other).expect("hex"), None);
    let refusal = refused.ask("refused")["refused"].clone();
    assert_eq!(refusal, "Refused(RuleSet)");
    let (status, ended) = host.exit(Duration::from_secs(contract.empty) + STOP);
    assert!(status.success(), "{status}");
    let empty = Duration::from_secs(contract.empty);
    assert!(
        ended >= empty && ended < reported + empty + STOP,
        "an empty host ended at {ended:?}"
    );
    assert!(folder.files().is_empty(), "a contract host wrote a file");
    println!(
        "Refused a held port without a report; reported in {reported:?}, refused another \
         identity, and ended empty at {ended:?}"
    );
}

/// Join, drop for longer than the empty time inside the grace, return to the same seat, then
/// stop the match by closing the host's input, with or without anything reading its output.
#[expect(
    clippy::print_stdout,
    reason = "nextest records the case's measured evidence"
)]
fn away_and_back_then_closed_input(output_closed_first: bool) {
    let folder = Folder::new();
    let mut host = Host::contract(Contract::on_a_free_port(1, 60), &folder);
    let mut first = Peer::join(&host, None);
    let seat = first.seated();
    let token = first.drop_link().expect("the seat's token");
    // Away past the empty time and inside the grace: the seat is still held.
    let away = Instant::now();
    let held_for = Duration::from_secs(2);
    while away.elapsed() < held_for {
        assert!(host.running(), "the host ended inside its player's grace");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut peer = Peer::join(&host, Some(&token));
    assert_eq!(peer.seated(), seat, "the returning player is reseated");
    assert!(away.elapsed() < GRACE, "returned after the grace");
    assert!(host.running());
    if output_closed_first {
        drop(host.output.take());
    }
    let closed = host.close_input();
    let end = peer.ended(STOP);
    assert!(stopped(&end), "{end}");
    let (status, _) = host.exit(STOP);
    let exited = closed.elapsed();
    assert!(status.success(), "{status}");
    assert!(exited < STOP, "exited {exited:?} after its input closed");
    println!(
        "Away {held_for:?} with a 1 s empty time, reseated in seat {seat}; closed input \
         (output closed first: {output_closed_first}) told the player {end} and exited in \
         {exited:?}"
    );
}

#[test]
fn an_away_player_holds_the_match_and_closed_input_stops_it() {
    away_and_back_then_closed_input(false);
}

#[test]
fn closed_input_stops_the_match_after_its_output_closed() {
    away_and_back_then_closed_input(true);
}

#[test]
fn the_longest_time_stops_the_match_with_input_open_and_a_player_seated() {
    let folder = Folder::new();
    let contract = Contract::on_a_free_port(1, 2);
    let longest = Duration::from_secs(contract.longest);
    let mut host = Host::contract(contract, &folder);
    let mut peer = Peer::join(&host, None);
    peer.seated();
    let end = peer.ended(longest + STOP);
    let told = host.spawned.elapsed();
    assert!(stopped(&end), "{end}");
    assert!(
        told >= longest,
        "stopped at {told:?}, before the longest time"
    );
    assert!(host.input.is_some(), "the input stays open throughout");
    let (status, ended) = host.exit(longest + STOP);
    assert!(status.success(), "{status}");
    let reported = host.reported - host.spawned;
    assert!(
        ended < reported + longest + STOP,
        "exited at {ended:?}, reported at {reported:?}"
    );
    println!("The longest time told the seated player {end} at {told:?}; exited at {ended:?}");
}

#[test]
fn a_hand_run_host_that_is_asked_to_end_tells_its_players_first() {
    // Ctrl-C, and what a host hears when its terminal is closed.
    for signal in ["-INT", "-HUP"] {
        tells_its_players_before_it_ends_on(signal);
    }
}

fn tells_its_players_before_it_ends_on(signal: &str) {
    let folder = Folder::new();
    let mut probe = Host::contract(Contract::on_a_free_port(1, 60), &folder);
    let rule_set = probe.rule_set.clone();
    probe.stop();
    let mut host = Host::by_hand(&folder, &rule_set);
    let mut peer = Peer::join(&host, None);
    peer.seated();
    let asked = Command::new("kill")
        .args([signal, &host.child.id().to_string()])
        .status()
        .expect("ask the host to end");
    assert!(asked.success());
    let end = peer.ended(STOP);
    assert!(stopped(&end), "{end}");
    let (status, _) = host.exit(STOP);
    assert!(status.success(), "{status}");
}

#[test]
fn contract_hosts_keep_saves_in_memory_beside_a_hand_run_folder() {
    let folder = Folder::new();
    // A hand-run host's identity is the one a contract host of the program reports.
    let mut probe = Host::contract(Contract::on_a_free_port(1, 60), &folder);
    let rule_set = probe.rule_set.clone();
    probe.stop();

    // A hand-run host saves its run's checkpoint and tally to the folder.
    let by_hand = Host::by_hand(&folder, &rule_set);
    let mut peer = Peer::join(&by_hand, None);
    peer.seated();
    assert!(!peer.offers_continue(), "an empty folder has no checkpoint");
    assert_eq!(peer.start(), (1, 1));
    // A save is written beside its name and then given it.
    let names = |files: &[(String, _)]| files.iter().map(|(name, _)| name.clone()).collect();
    thrum_test_support::wait::until("the hand-run host saves", STOP, || {
        let names: Vec<_> = names(&folder.files());
        (names == ["auto.save", "tally.save"]).then_some(())
    });
    drop(peer);
    drop(by_hand);
    let saved = folder.files();
    let names: Vec<_> = names(&saved);
    assert_eq!(names, ["auto.save", "tally.save"]);

    // Two contract hosts at once, then a third on the port the first held. Each offers Start
    // alone and begins a new run with a new tally: from the folder it would continue at two.
    let first = Contract::on_a_free_port(5, 60);
    let mut a = Host::contract(first, &folder);
    let mut b = Host::contract(Contract::on_a_free_port(5, 60), &folder);
    let mut on_a = Peer::join(&a, None);
    let mut on_b = Peer::join(&b, None);
    for peer in [&mut on_a, &mut on_b] {
        peer.seated();
        assert!(
            !peer.offers_continue(),
            "a contract host read the folder's checkpoint"
        );
        assert_eq!(peer.start(), (1, 1), "a contract host read a slot");
    }
    // Both saved their checkpoint and tally, in memory.
    std::thread::sleep(Duration::from_millis(200));
    a.close_input();
    assert!(stopped(&on_a.ended(STOP)));
    assert!(a.exit(STOP).0.success());
    let mut c = Host::contract(first, &folder);
    let mut on_c = Peer::join(&c, None);
    on_c.seated();
    assert!(
        !on_c.offers_continue(),
        "the port's last host left a checkpoint"
    );
    assert_eq!(
        on_c.start(),
        (1, 1),
        "a later host found an earlier one's save"
    );
    for (host, peer) in [(&mut b, &mut on_b), (&mut c, &mut on_c)] {
        host.close_input();
        assert!(stopped(&peer.ended(STOP)));
        assert!(host.exit(STOP).0.success());
    }
    assert_eq!(folder.files(), saved, "a contract host changed the folder");

    // A hand-run host still offers Continue from the folder.
    let by_hand = Host::by_hand(&folder, &rule_set);
    let mut peer = Peer::join(&by_hand, None);
    peer.seated();
    assert!(peer.offers_continue(), "the hand-run save was lost");
    println!(
        "Three contract hosts, two at once and one on a reused port, offered Start alone beside \
         a hand-run save, which stayed byte-for-byte and still offers Continue"
    );
}
