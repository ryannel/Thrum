//! Live proof that changing a socket does not change the pinned identity.

#![cfg(not(target_arch = "wasm32"))]

use std::{
    collections::HashMap,
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use thrum_transport::{CloseReason, Event, Lane, Link, Profile, Ticket, native};

fn eventually<T>(phase: &str, mut sample: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(value) = sample() {
            return value;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("{phase}: did not reach the expected state");
}

fn host() -> (native::Host, Ticket, SocketAddr) {
    let host = native::Host::start(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        Profile::default(),
    )
    .expect("start");
    let ticket = eventually("host ticket", || host.ticket());
    let address = ticket.address.parse().expect("socket address");
    (host, ticket, address)
}

fn open(phase: &str, ticket: &Ticket, host: &native::Host) -> (Link, Link) {
    let client = native::connect(ticket, Profile::default()).expect("client");
    assert_eq!(eventually(phase, || client.event()), Event::Open, "{phase}");
    let link = eventually(phase, || host.accept());
    (client, link)
}

struct Forwarder {
    address: SocketAddr,
    route: mpsc::Sender<SocketAddr>,
    acknowledged: mpsc::Receiver<()>,
}

impl Forwarder {
    fn switch_host(&self, next: SocketAddr) {
        self.route.send(next).expect("replace host");
        self.acknowledged
            .recv_timeout(Duration::from_secs(2))
            .expect("publish replacement");
    }
}

fn with_forwarder(first: SocketAddr, run: impl FnOnce(Forwarder)) {
    // A loopback-only UDP forwarder represents a port published by an operator.
    let mut socket = UdpSocket::bind("[::1]:0").expect("forwarding socket");
    if socket.local_addr().expect("forward address").port() == first.port() {
        // Keep the first port bound until the second bind chooses a different one.
        socket = UdpSocket::bind("[::1]:0").expect("different forwarding port");
    }
    let address = socket.local_addr().expect("forward address");
    socket.set_nonblocking(true).expect("nonblocking ingress");
    let (route, commands) = mpsc::channel();
    let (switched, acknowledged) = mpsc::channel();
    thread::scope(|scope| {
        let worker = scope.spawn(move || forward(&socket, first, &commands, &switched));
        // Dropping the sender stops the worker, including when a test assertion panics.
        run(Forwarder {
            address,
            route,
            acknowledged,
        });
        worker.join().expect("test UDP forwarder");
    });
}

fn forward(
    socket: &UdpSocket,
    mut target: SocketAddr,
    commands: &mpsc::Receiver<SocketAddr>,
    switched: &mpsc::Sender<()>,
) {
    let mut flows = HashMap::new();
    let mut bytes = vec![0; 65_536];
    loop {
        match commands.try_recv() {
            Ok(next) => {
                target = next;
                if switched.send(()).is_err() {
                    return;
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => return,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        while let Ok((length, sender)) = socket.recv_from(&mut bytes) {
            // A switch changes only the host for new clients. Old traffic cannot take
            // another client's reply, even after its Link::close has returned.
            let upstream = flows.entry(sender).or_insert_with(|| {
                let upstream = UdpSocket::bind("127.0.0.1:0").expect("upstream socket");
                upstream.connect(target).expect("upstream host");
                upstream
                    .set_nonblocking(true)
                    .expect("nonblocking upstream");
                upstream
            });
            drop(upstream.send(&bytes[..length]));
        }
        for (&client, upstream) in &flows {
            while let Ok(length) = upstream.recv(&mut bytes) {
                drop(socket.send_to(&bytes[..length], client));
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn probe_socket(address: &str) -> UdpSocket {
    let socket = UdpSocket::bind(address).expect("probe socket");
    socket.set_nonblocking(true).expect("nonblocking probe");
    socket
}

fn packet(socket: &UdpSocket, expected: &[u8]) -> Option<SocketAddr> {
    let mut bytes = [0; 64];
    match socket.recv_from(&mut bytes) {
        Ok((length, source)) => {
            assert_eq!(&bytes[..length], expected);
            Some(source)
        }
        Err(error) if error.kind() == ErrorKind::WouldBlock => None,
        Err(error) => panic!("receive probe packet: {error}"),
    }
}

#[test]
fn late_client_packet_preserves_the_return_route() {
    let original = probe_socket("127.0.0.1:0");
    let replacement = probe_socket("127.0.0.1:0");
    let previous = probe_socket("[::1]:0");
    let new = probe_socket("[::1]:0");
    let replacement_address = replacement.local_addr().expect("replacement address");
    with_forwarder(original.local_addr().expect("original address"), |relay| {
        previous
            .send_to(b"original request", relay.address)
            .expect("original request");
        let original_route = eventually("original request forwarded", || {
            packet(&original, b"original request")
        });

        relay.switch_host(replacement_address);
        new.send_to(b"new request", relay.address)
            .expect("new request");
        let return_route = eventually("new request forwarded", || {
            packet(&replacement, b"new request")
        });

        previous
            .send_to(b"late packet", relay.address)
            .expect("late packet");
        // Observing either host receive the packet is the barrier. A last-sender
        // forwarder sends it to the replacement, but must still face the reply test.
        let (late_host, late_route) = eventually("late packet forwarded before reply", || {
            packet(&original, b"late packet")
                .map(|from| ("original", from))
                .or_else(|| packet(&replacement, b"late packet").map(|from| ("replacement", from)))
        });
        replacement
            .send_to(b"reply to new request", return_route)
            .expect("replacement reply");
        let client = eventually("replacement reply forwarded", || {
            packet(&new, b"reply to new request")
                .map(|_| "new client")
                .or_else(|| packet(&previous, b"reply to new request").map(|_| "previous client"))
        });
        assert_eq!(client, "new client", "late packet reached {late_host}");
        assert_eq!((late_host, late_route), ("original", original_route));
        assert_ne!(original_route, return_route);
    });
}

#[test]
fn same_host_at_another_address_and_port_keeps_its_pin() {
    let (one, original, first) = host();
    let (two, replacement, second) = host();
    with_forwarder(first, |relay| {
        let address = relay.address;
        assert_ne!(address.ip(), first.ip());
        assert_ne!(address.port(), first.port());
        let relocated = original.readdress(address);
        assert_eq!(relocated.hash, original.hash);
        assert_eq!(
            relocated.to_string(),
            original
                .to_string()
                .replace(&first.to_string(), &address.to_string())
        );
        assert_eq!(
            relocated
                .to_string()
                .parse::<Ticket>()
                .expect("canonical text"),
            relocated
        );
        let (original_client, peer) = open("original join", &relocated, &one);
        original_client
            .send(Lane::Reliable, b"still the original host", 0)
            .expect("message");
        assert_eq!(
            eventually("original message", || peer.receive(Lane::Reliable)),
            b"still the original host"
        );
        // Keep both valid clients bound during the proof so the OS can't recycle a
        // downstream port between attempts. The other test controls late traffic.
        relay.switch_host(second);
        assert_ne!(replacement.hash, relocated.hash);
        let (replacement_client, _) =
            open("replacement join", &replacement.readdress(address), &two);
        let impostor = native::connect(&relocated, Profile::default()).expect("client");
        assert_eq!(
            eventually("stale pin", || impostor.event()),
            Event::Closed(CloseReason::Refused),
            "stale pin"
        );
        assert!(two.accept().is_none());
        original_client.close(0);
        replacement_client.close(0);
    });
}
