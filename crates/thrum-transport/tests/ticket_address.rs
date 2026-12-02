//! Live proof that changing a socket does not change the pinned identity.

#![cfg(not(target_arch = "wasm32"))]

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use thrum_transport::{CloseReason, Event, Lane, Link, Profile, Ticket, native};

fn eventually<T>(mut sample: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(value) = sample() {
            return value;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("native link did not reach the expected state");
}

fn host() -> (native::Host, Ticket, SocketAddr) {
    let host = native::Host::start(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        Profile::default(),
    )
    .expect("start");
    let ticket = eventually(|| host.ticket());
    let address = ticket.address.parse().expect("socket address");
    (host, ticket, address)
}

fn open(ticket: &Ticket, host: &native::Host) -> (Link, Link) {
    let client = native::connect(ticket, Profile::default()).expect("client");
    assert_eq!(eventually(|| client.event()), Event::Open);
    let link = eventually(|| host.accept());
    (client, link)
}

#[test]
fn same_host_at_another_address_and_port_keeps_its_pin() {
    let (one, original, first) = host();
    let (two, replacement, second) = host();
    // A loopback-only UDP forwarder represents a port published by an operator.
    let socket = UdpSocket::bind("[::1]:0").expect("forwarding socket");
    let address = socket.local_addr().expect("forward address");
    assert_ne!(address.ip(), first.ip());
    assert_ne!(address.port(), first.port());
    let upstream = UdpSocket::bind("127.0.0.1:0").expect("upstream socket");
    socket.set_nonblocking(true).expect("nonblocking ingress");
    upstream
        .set_nonblocking(true)
        .expect("nonblocking upstream");
    let (send, commands) = mpsc::channel();
    let (switched, acknowledged) = mpsc::channel();
    thread::scope(|scope| {
        let worker = scope.spawn(move || {
            let mut target = first;
            let mut remote = None;
            let mut bytes = vec![0; 65_536];
            loop {
                match commands.try_recv() {
                    Ok(Some(next)) => {
                        target = next;
                        remote = None;
                        let _result = switched.send(());
                    }
                    Ok(None) | Err(mpsc::TryRecvError::Disconnected) => return,
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                while let Ok((length, sender)) = socket.recv_from(&mut bytes) {
                    remote = Some(sender);
                    drop(upstream.send_to(&bytes[..length], target));
                }
                while let Ok((length, sender)) = upstream.recv_from(&mut bytes) {
                    if sender == target
                        && let Some(remote) = remote
                    {
                        drop(socket.send_to(&bytes[..length], remote));
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
        });
        // Disconnect the worker on an assertion failure as well as on success.
        let relay_commands = send;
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
        let (client, peer) = open(&relocated, &one);
        client
            .send(Lane::Reliable, b"still the original host", 0)
            .expect("message");
        assert_eq!(
            eventually(|| peer.receive(Lane::Reliable)),
            b"still the original host"
        );
        client.close(0);

        relay_commands.send(Some(second)).expect("replace host");
        acknowledged
            .recv_timeout(Duration::from_secs(2))
            .expect("publish replacement");
        assert_ne!(replacement.hash, relocated.hash);
        let (client, _) = open(&replacement.readdress(address), &two);
        client.close(0);
        let impostor = native::connect(&relocated, Profile::default()).expect("client");
        assert_eq!(
            eventually(|| impostor.event()),
            Event::Closed(CloseReason::Refused)
        );
        assert!(two.accept().is_none());
        relay_commands.send(None).expect("stop forwarder");
        worker.join().expect("test UDP forwarder");
    });
}
