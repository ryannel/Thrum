//! How a link on real sockets is given up: by leaving, by dropping, and by being one too many.

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    time::Duration,
};

use thrum_test_support::wait::until;
use thrum_transport::{CloseReason, Event, Link, Profile, Ticket, native};

const LONG: Duration = Duration::from_secs(5);

fn host(profile: Profile) -> (native::Host, Ticket) {
    let host =
        native::Host::start(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), profile).expect("host");
    let ticket = until("a ticket", LONG, || host.ticket());
    (host, ticket)
}

fn pair(host: &native::Host, ticket: &Ticket) -> (Link, Link) {
    let client = native::connect(ticket, Profile::default()).expect("client");
    let served = until("a link", LONG, || host.accept());
    until("both ends open", LONG, || {
        (client.is_open() && served.is_open()).then_some(())
    });
    (client, served)
}

fn end(link: &Link) -> CloseReason {
    until("the close", LONG, || match link.event() {
        Some(Event::Closed(reason)) => Some(reason),
        _ => None,
    })
}

#[test]
fn a_link_nobody_holds_closes_for_the_other_end() {
    let (host, ticket) = host(Profile::default());
    let (client, served) = pair(&host, &ticket);
    let copy = client.clone();
    drop(client);
    assert!(copy.is_open());
    drop(copy);
    assert_eq!(end(&served), CloseReason::Peer(0));
    until("the host forgets it", LONG, || {
        (host.counters().active == 0).then_some(())
    });
}

#[test]
fn a_link_beyond_the_hosts_cap_hears_that_it_is_full() {
    let (host, ticket) = host(Profile {
        links: 1,
        ..Profile::default()
    });
    let _seated = pair(&host, &ticket);
    let late = native::connect(&ticket, Profile::default()).unwrap();
    assert_eq!(end(&late), CloseReason::Full);
    assert_eq!(host.counters().refused_full, 1);
}

#[test]
fn a_cancelled_connection_gives_its_socket_back_at_once() {
    // A host that never answers: a socket nobody reads.
    let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
    silent.set_read_timeout(Some(LONG)).unwrap();
    let ticket = Ticket {
        address: silent.local_addr().unwrap().to_string(),
        hash: [7; 32],
    };
    let link = native::connect(&ticket, Profile::default()).unwrap();
    let (_, client) = silent.recv_from(&mut [0; 2_048]).unwrap();
    link.close(0);
    // The client's own port is free once its thread has let the socket go.
    let port = SocketAddr::from((Ipv4Addr::UNSPECIFIED, client.port()));
    until("the client's socket", Duration::from_secs(2), || {
        UdpSocket::bind(port).ok()
    });
}

#[test]
fn a_process_that_quits_closes_its_links_first() {
    const TICKET: &str = "THRUM_TEST_QUITTING_CLIENT";
    if let Ok(ticket) = std::env::var(TICKET) {
        // The process below: it holds an open link when it quits, and quitting drops nothing.
        let link = native::connect(&ticket.parse().expect("ticket"), Profile::default());
        let link = link.expect("client");
        until("the link opens", LONG, || link.is_open().then_some(()));
        std::process::exit(0);
    }
    let (host, ticket) = host(Profile::default());
    let mut quitting = std::process::Command::new(std::env::current_exe().expect("this program"))
        .args([
            "--exact",
            "link_life::a_process_that_quits_closes_its_links_first",
        ])
        .env(TICKET, ticket.to_string())
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("a second process");
    let served = until("a link", LONG, || host.accept());
    assert_eq!(end(&served), CloseReason::Peer(0));
    assert!(quitting.wait().expect("its end").success());
}
