//! Loopback stand-in for the operator's proxy, not part of the match service.

use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv6Addr, TcpListener, TcpStream},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use super::*;

const LIMIT: usize = 2;
const WAIT: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Slots {
    pending: HashMap<IpAddr, usize>,
    peak: HashMap<IpAddr, usize>,
}

struct Lease<'a>(&'a Mutex<Slots>, IpAddr);

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        let mut slots = self.0.lock().expect("proxy slots");
        *slots.pending.get_mut(&self.1).expect("reserved slot") -= 1;
    }
}

enum Witness {
    Forwarded(Sender<()>),
    Refused(Sender<()>, Receiver<()>),
}

struct Proxy {
    upstream: Api,
    incoming: TcpListener,
    slots: Mutex<Slots>,
}

impl Proxy {
    fn reserve(&self, address: IpAddr) -> Option<Lease<'_>> {
        let mut slots = self.slots.lock().expect("proxy slots");
        let count = slots.pending.entry(address).or_default();
        if *count == LIMIT {
            return None;
        }
        *count += 1;
        let count = *count;
        let peak = slots.peak.entry(address).or_default();
        *peak = (*peak).max(count);
        Some(Lease(&self.slots, address))
    }

    fn forward(
        &self,
        downstream: TcpStream,
        address: IpAddr,
        witness: Option<Witness>,
    ) -> io::Result<()> {
        downstream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut reader = BufReader::new(downstream);
        let mut head = String::new();
        loop {
            let previous = head.len();
            assert_ne!(reader.read_line(&mut head)?, 0, "complete proxy head");
            if &head[previous..] == "\r\n" {
                break;
            }
        }
        let length: u64 = head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .expect("request length")
            .parse()
            .expect("numeric request length");
        let Some(_lease) = self.reserve(address) else {
            if let Some(Witness::Refused(entered, release)) = witness {
                entered.send(()).expect("busy refusal pending at proxy");
                release.recv_timeout(WAIT).expect("finish local refusal");
            }
            let mut socket = reader.into_inner();
            let origin = if head.lines().any(|line| line == format!("Origin: {ORIGIN}")) {
                format!("Access-Control-Allow-Origin: {ORIGIN}\r\n")
            } else {
                String::new()
            };
            let body = r#"{"reason":"busy"}"#;
            return write!(
                socket,
                "HTTP/1.1 503 Service Unavailable\r\n{origin}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
        };

        // This stand-in serves known test requests. Appending a last field
        // places the actual connection address after anything the caller sent.
        let mut upstream = self.upstream.socket(false)?;
        head.truncate(head.len() - 2);
        // A service at capacity can answer and close before it reads anything.
        let sent = write!(upstream, "{head}X-Forwarded-For: {address}\r\n\r\n");
        if let Some(Witness::Forwarded(ready)) = witness {
            sent?;
            ready.send(()).expect("upstream head sent");
        }
        let mut downstream = reader.get_ref().try_clone()?;
        drop(io::copy(&mut reader.take(length), &mut upstream));
        io::copy(&mut upstream, &mut downstream)?;
        Ok(())
    }

    fn request<'scope>(
        &'scope self,
        scope: &'scope thread::Scope<'scope, '_>,
        v6: bool,
        head: &str,
        witness: Option<Witness>,
    ) -> TcpStream {
        let mut client = Api(self.incoming.local_addr().expect("proxy address").port())
            .socket(v6)
            .expect("client socket");
        let (downstream, peer) = self.incoming.accept().expect("incoming proxy connection");
        scope.spawn(move || {
            self.forward(downstream, peer.ip().to_canonical(), witness)
                .expect("proxy request");
        });
        client.write_all(head.as_bytes()).expect("send client head");
        client
    }
}

#[test]
#[ignore = "long: ./dev long-tests (thrum-matches it); load-only subprocess startup timeout at fixture.rs:333"]
fn shared_proxy_admission_leaves_room_for_a_friend_before_busy_replies_finish() {
    let folder = Folder::new();
    let mut cfg = fixture::config(&folder, fixture::available_ports(1));
    cfg.unfinished = 3;
    cfg.unfinished_per_ip = LIMIT;
    cfg.request_wait = Duration::from_secs(5);
    cfg.proxy_header = Some("x-forwarded-for".into());
    cfg.proxies = vec!["127.0.0.1".parse().expect("trusted peer")];
    cfg.origins = vec![ORIGIN.into()];
    let service = InProcess::start(cfg);
    let live = service.api.create();
    let body = json!({"rule_set": RULE, "code": live.body["code"]}).to_string();
    let origin = format!("Origin: {ORIGIN}\r\n");
    let allow = format!("Access-Control-Allow-Origin: {ORIGIN}");
    let head = Api::headers("/resolve", body.len(), &origin);
    let proxy = Proxy {
        upstream: service.api,
        incoming: TcpListener::bind((Ipv6Addr::UNSPECIFIED, 0)).expect("dual-stack proxy"),
        slots: Mutex::default(),
    };

    thread::scope(|scope| {
        let (forwarded, heads) = mpsc::channel();
        let mut held = [
            proxy.request(
                scope,
                false,
                &head,
                Some(Witness::Forwarded(forwarded.clone())),
            ),
            proxy.request(scope, false, &head, Some(Witness::Forwarded(forwarded))),
        ];
        // There is no probe competing for the last service slot. Both heads
        // are on their upstream connections before we send the excess requests,
        // and neither original body is released until after the friend joins.
        for _ in 0..2 {
            heads.recv_timeout(WAIT).expect("both upstream heads sent");
        }
        let (entered, pending) = mpsc::channel();
        let (release_one, one) = mpsc::channel();
        let (release_two, two) = mpsc::channel();
        let completed = head.clone() + &body;
        let excess = [
            proxy.request(
                scope,
                false,
                &completed,
                Some(Witness::Refused(entered.clone(), one)),
            ),
            proxy.request(
                scope,
                false,
                &completed,
                Some(Witness::Refused(entered, two)),
            ),
        ];
        for _ in 0..2 {
            pending
                .recv_timeout(WAIT)
                .expect("both proxy refusals held");
        }
        let friend = read_answer(proxy.request(scope, true, &completed, None));
        assert_eq!(friend.status, 200);
        assert_eq!(friend.body["ticket"], live.body["ticket"]);
        assert!(friend.head.contains(&allow));
        for (socket, release) in excess.into_iter().zip([release_one, release_two]) {
            release.send(()).expect("release local busy response");
            let busy = read_answer(socket);
            assert_eq!(busy.status, 503);
            busy.refusal("busy");
            assert!(busy.head.contains(&allow));
        }
        for socket in &mut held {
            socket
                .write_all(body.as_bytes())
                .expect("release original body");
        }
        for socket in held {
            assert_eq!(read_answer(socket).body["ticket"], live.body["ticket"]);
        }
        let slots = proxy.slots.lock().expect("proxy slots");
        assert_eq!(slots.peak[&IpAddr::from([127, 0, 0, 1])], LIMIT);
    });
}
