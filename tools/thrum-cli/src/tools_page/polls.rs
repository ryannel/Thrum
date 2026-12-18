//! A waiting attachment keeps at most one socket per admitted reader. The
//! tools thread keeps serving the page, close requests and other observers.
//! No request is resubmitted and waiting never renews an observation.
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    net::TcpStream,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{Bridge, TICK, reply};

const MAX_WAIT: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Pending(BTreeMap<String, (Instant, TcpStream)>);

impl Pending {
    pub(super) fn poll(
        &mut self,
        mut socket: TcpStream,
        bridge: &Bridge,
        payload: &[u8],
    ) -> io::Result<()> {
        let request: Value = serde_json::from_slice(payload).unwrap_or_default();
        let client = request["client"].as_str().unwrap_or_default();
        let mut broker = bridge.0.lock().expect("tools broker");
        let observing = broker.observing();
        let Some(events) = broker.poll(&request, false) else {
            drop(broker);
            return reply(
                &mut socket,
                "400 Bad Request",
                "text/plain",
                "Invalid tools request",
            );
        };
        if broker.has_outgoing()
            || (observing && !broker.observing())
            || broker
                .watch
                .as_ref()
                .is_some_and(|waiting| waiting.contains_key(client))
        {
            bridge.1.notify_all();
        }
        let ready = broker.ready();
        drop(broker);
        if request["close"] == true {
            self.0.remove(client);
        } else if request["wait"] == true
            && client.starts_with("mcp-attach-")
            && events.is_empty()
            && !self.0.contains_key(client)
        {
            self.0.insert(client.to_owned(), (Instant::now(), socket));
            return Ok(());
        }
        answer(&mut socket, events, ready, false)
    }

    pub(super) fn respond(&mut self, bridge: &Bridge) {
        self.0.retain(|client, (start, socket)| {
            let mut broker = bridge.0.lock().expect("tools broker");
            if start.elapsed() < MAX_WAIT && broker.waiting(client) {
                return true;
            }
            let ready = broker.ready();
            let events = broker.take_events(client).unwrap_or_default();
            drop(broker);
            drop(answer(socket, events, ready, true));
            false
        });
    }

    pub(super) fn wait(&self, bridge: &Bridge) {
        if self.0.is_empty() {
            std::thread::sleep(TICK);
            return;
        }
        // Keep the normal accept interval even if the build takes minutes.
        let broker = bridge.0.lock().expect("tools broker");
        drop(
            bridge
                .1
                .wait_timeout_while(broker, TICK, |broker| {
                    self.0.iter().all(|(client, (start, _))| {
                        start.elapsed() < MAX_WAIT && broker.waiting(client)
                    })
                })
                .expect("tools broker"),
        );
    }
}

fn answer(
    socket: &mut TcpStream,
    events: VecDeque<Value>,
    ready: bool,
    waited: bool,
) -> io::Result<()> {
    let mut body = json!({"ready": ready});
    body["events"] = Value::Array(events.into());
    if waited {
        body["waited"] = true.into();
    }
    reply(socket, "200 OK", "application/json", &body.to_string())
}

#[cfg(test)]
mod tests {
    use std::{io::Read as _, net::TcpListener};

    use super::*;

    fn post(pending: &mut Pending, bridge: &Bridge, request: &Value) -> TcpStream {
        let local = TcpListener::bind("127.0.0.1:0").unwrap();
        let receiver = TcpStream::connect(local.local_addr().unwrap()).unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let (sender, _) = local.accept().unwrap();
        pending
            .poll(sender, bridge, &serde_json::to_vec(request).unwrap())
            .unwrap();
        receiver
    }

    fn result(mut stream: TcpStream) -> Value {
        let mut bytes = String::new();
        stream.read_to_string(&mut bytes).unwrap();
        serde_json::from_str(bytes.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    #[test]
    fn one_wait_does_not_block_another_observer_or_resubmit_a_status() {
        let mut pending = Pending::default();
        let bridge = Bridge::default();
        assert_eq!(bridge.exchange(&[]), "");
        let reader = "mcp-attach-test";
        let stream = post(
            &mut pending,
            &bridge,
            &json!({
                "client":reader, "requests":[{"request":"status","id":13}], "wait":true
            }),
        );
        assert_eq!(pending.0.len(), 1);
        let other = post(
            &mut pending,
            &bridge,
            &json!({"client":"page","requests":[]}),
        );
        assert_eq!(result(other)["events"], json!([]));
        let request: Value = serde_json::from_str(&bridge.exchange(&[])).unwrap();
        assert_eq!(request["request"], "status");
        let answer = json!({"id":request["id"], "result":"active"});
        assert_eq!(bridge.exchange(answer.to_string().as_bytes()), "");
        pending.respond(&bridge);
        let delivered = result(stream);
        assert_eq!(delivered["waited"], true);
        assert_eq!(delivered["events"], json!([{"id":13,"result":"active"}]));
        let poll = post(
            &mut pending,
            &bridge,
            &json!({"client":reader,"requests":[]}),
        );
        assert_eq!(result(poll)["events"], json!([]));
        assert_eq!(bridge.exchange(&[]), "");
    }

    #[test]
    fn timeout_keeps_the_receipt_and_close_drops_the_parked_socket() {
        let mut pending = Pending::default();
        let bridge = Bridge::default();
        bridge.watching();
        let reader = "mcp-attach-timer";
        let poll = json!({"client":reader,"requests":[],"wait":true});
        let timed = post(
            &mut pending,
            &bridge,
            &json!({
                "client":reader,"wait":true,"requests":[{"id":12,"request":"await_edits"}]
            }),
        );
        pending.0.get_mut(reader).unwrap().0 -= MAX_WAIT;
        pending.respond(&bridge);
        assert_eq!(result(timed)["events"], json!([]));
        let waiting = bridge.waiters();
        assert_eq!(waiting[reader], 12);
        let ready = post(&mut pending, &bridge, &poll);
        bridge.publish(waiting, &json!({"revision":4}));
        pending.respond(&bridge);
        assert_eq!(result(ready)["events"][0]["result"]["revision"], 4);
        let mut abandoned = post(&mut pending, &bridge, &poll);
        let closed = post(
            &mut pending,
            &bridge,
            &json!({"client":reader,"close":true,"requests":[]}),
        );
        assert_eq!(result(closed)["events"], json!([]));
        assert_eq!(abandoned.read(&mut [0]).unwrap(), 0);
        assert!(pending.0.is_empty());
    }
}
