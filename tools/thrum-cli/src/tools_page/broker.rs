use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

const LEASE: Duration = Duration::from_secs(3);
const MAX_CLIENTS: usize = 8;
pub(crate) const MAX_REQUESTS: usize = 32;
const MAX_EVENTS: usize = 256;

#[derive(Default)]
pub(super) struct Broker {
    // Read-only receipts belong to the CLI watcher. They never enter
    // the game's command stream, even during a Chrome page replacement.
    pub(super) watch: Option<BTreeMap<String, u64>>,
    clients: BTreeMap<String, Observer>,
    routes: BTreeMap<u64, Route>,
    outgoing: VecDeque<String>,
    next_id: u64,
    heard: Option<Instant>,
}

struct Observer {
    seen: Instant,
    events: VecDeque<Value>,
}

struct Route {
    client: String,
    id: u64,
    watch: bool,
}

impl Broker {
    pub(super) fn waiting(&self, client: &str) -> bool {
        self.clients
            .get(client)
            .is_some_and(|entry| entry.events.is_empty())
    }

    pub(super) fn ready(&self) -> bool {
        self.heard.is_some_and(|heard| heard.elapsed() < LEASE)
    }

    pub(super) fn heard(&mut self) {
        self.heard = Some(Instant::now());
    }

    pub(super) fn expire_game(&mut self) {
        if self.heard.is_some() && !self.ready() {
            self.disconnect();
        }
    }

    pub(super) fn disconnect(&mut self) {
        self.heard = None;
        self.outgoing.clear();
        for observer in self.clients.values_mut() {
            observer.events.clear();
            observer.events.push_back(json!({"event": "disconnected"}));
        }
        self.routes.clear();
    }

    pub(super) fn poll(&mut self, poll: &Value, internal: bool) -> Option<VecDeque<Value>> {
        let client = poll["client"].as_str().filter(|id| {
            id.len() <= 64
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })?;
        if (client == "mcp" || client == "reload") != internal {
            return None;
        }
        let messages = poll["requests"].as_array()?;
        if messages.len() > MAX_REQUESTS
            || (!self.clients.contains_key(client) && self.clients.len() >= MAX_CLIENTS)
        {
            return None;
        }
        if poll["close"] == true {
            self.close(client);
            return Some(VecDeque::new());
        }
        let observer = self
            .clients
            .entry(client.to_owned())
            .or_insert_with(|| Observer {
                seen: Instant::now(),
                events: VecDeque::new(),
            });
        observer.seen = Instant::now();
        for message in messages {
            self.submit(client, message.clone());
        }
        Some(std::mem::take(&mut self.clients.get_mut(client)?.events))
    }

    fn submit(&mut self, client: &str, mut message: Value) {
        let Some(id) = message["id"].as_u64() else {
            return;
        };
        let request = message["request"].as_str();
        if request == Some("await_edits") {
            if let Some(waiting) = &mut self.watch
                && client.starts_with("mcp-attach-")
                && !waiting.contains_key(client)
            {
                waiting.insert(client.to_owned(), id);
            } else {
                self.reject(
                    client,
                    id,
                    "Attach to a watched solo game and await one receipt at a time",
                );
            }
            return;
        }
        let watch =
            match request {
                Some("watch_entity" | "watch_profile") => true,
                Some(
                    "catalog" | "census" | "entities" | "entity" | "settings" | "set_setting"
                    | "set_component" | "status" | "resource" | "picture" | "trace_prepare"
                    | "trace_commit" | "trace_inspect" | "trace_recording" | "input" | "pause"
                    | "resume" | "step" | "mark" | "rewind" | "set_resource" | "spawn" | "despawn"
                    | "network" | "set_network",
                ) => false,
                Some(
                    "take_reload_handoff" | "code_reload" | "reload_shader" | "reload_content",
                ) if client == "reload" => false,
                Some("stop") => {
                    let key = self.routes.iter().find_map(|(&key, route)| {
                        (route.client == client
                            && route.watch
                            && Some(route.id) == message["subscription"].as_u64())
                        .then_some(key)
                    });
                    let Some(key) = key else { return };
                    message["subscription"] = key.into();
                    self.routes.remove(&key);
                    false
                }
                _ => {
                    self.reject(client, id, "Unsupported tools request");
                    return;
                }
            };
        if !self.ready()
            || self.outgoing.len() >= MAX_REQUESTS
            || self
                .routes
                .values()
                .filter(|route| route.client == client)
                .count()
                >= MAX_REQUESTS
        {
            self.reject(
                client,
                id,
                "The game is not attached or has too many requests",
            );
            return;
        }
        self.next_id += 1;
        self.routes.insert(
            self.next_id,
            Route {
                client: client.to_owned(),
                id,
                watch,
            },
        );
        message["id"] = self.next_id.into();
        self.outgoing.push_back(message.to_string());
    }

    fn reject(&mut self, client: &str, id: u64, message: &str) {
        if let Some(observer) = self.clients.get_mut(client) {
            observer
                .events
                .push_back(json!({"id": id, "error": message}));
        }
    }

    pub(super) fn receipt(&mut self, client: &str, id: u64, result: &Value) {
        if let Some(waiting) = &mut self.watch
            && waiting.get(client) == Some(&id)
            && let Some(observer) = self.clients.get_mut(client)
        {
            waiting.remove(client);
            if observer.events.len() >= MAX_EVENTS {
                observer.events.pop_front();
            }
            observer
                .events
                .push_back(json!({"id": id, "result": result}));
        }
    }

    pub(super) fn deliver(&mut self, mut message: Value) {
        let Some(id) = message["id"].as_u64() else {
            return;
        };
        let Some(route) = self.routes.get(&id) else {
            return;
        };
        let retire = message.get("error").is_some() || !route.watch;
        message["id"] = route.id.into();
        if let Some(observer) = self.clients.get_mut(&route.client) {
            if observer.events.len() >= MAX_EVENTS {
                observer.events.pop_front();
            }
            observer.events.push_back(message);
        }
        if retire {
            self.routes.remove(&id);
        }
    }

    pub(super) fn outgoing(&mut self) -> VecDeque<String> {
        std::mem::take(&mut self.outgoing)
    }

    pub(super) fn expire(&mut self) {
        let expired: Vec<_> = self
            .clients
            .iter()
            .filter(|(client, observer)| {
                client.as_str() != "mcp"
                    && !client.starts_with("mcp-attach-")
                    && observer.seen.elapsed() >= LEASE
            })
            .map(|(client, _)| client.clone())
            .collect();
        for client in expired {
            self.close(&client);
        }
    }

    fn close(&mut self, client: &str) {
        self.clients.remove(client);
        if let Some(waiting) = &mut self.watch {
            waiting.remove(client);
        }
        self.routes.retain(|&key, route| {
            if route.client != client {
                return true;
            }
            if route.watch {
                self.next_id += 1;
                self.outgoing.push_back(
                    json!({"id": self.next_id, "request": "stop", "subscription": key}).to_string(),
                );
            }
            false
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_receipts_survive_navigation_and_cannot_issue_game_commands() {
        let client = "mcp-attach-18-1";
        let ask = json!({"client":client,"requests":[{"id":7,"request":"await_edits"}]});
        let mut broker = Broker::default();
        assert!(broker.poll(&ask, false).unwrap()[0].get("error").is_some());
        broker.watch = Some(BTreeMap::new());
        assert!(broker.poll(&ask, false).unwrap().is_empty());
        assert!(broker.outgoing().is_empty());
        broker.disconnect();
        broker.receipt(client, 6, &json!({"revision": 2}));
        broker.receipt(client, 7, &json!({"revision": 3}));
        let events = broker
            .poll(&json!({"client":client,"requests":[]}), false)
            .unwrap();
        assert_eq!(events.back().unwrap()["result"]["revision"], 3);
        assert!(broker.watch.unwrap().is_empty());
    }

    #[test]
    fn expire_keeps_mcp_and_mcp_attach_watches_alive_past_lease() {
        let mut broker = Broker::default();
        broker.heard();
        drop(broker.poll(
            &json!({
                "client": "browser-tab",
                "requests": [{"id": 1, "request": "watch_entity", "entity": "e1"}]
            }),
            false,
        ));
        drop(broker.poll(
            &json!({
                "client": "mcp",
                "requests": [{"id": 1, "request": "watch_entity", "entity": "e2"}]
            }),
            true,
        ));
        drop(broker.poll(
            &json!({
                "client": "mcp-attach-42-1",
                "requests": [{"id": 1, "request": "watch_entity", "entity": "e3"}]
            }),
            false,
        ));
        drop(broker.outgoing());

        let past = Instant::now()
            .checked_sub(LEASE + Duration::from_secs(1))
            .unwrap();
        for observer in broker.clients.values_mut() {
            observer.seen = past;
        }
        broker.expire();

        assert!(!broker.clients.contains_key("browser-tab"));
        assert!(broker.clients.contains_key("mcp"));
        assert!(broker.clients.contains_key("mcp-attach-42-1"));
        let stops = broker.outgoing();
        assert_eq!(
            stops.len(),
            1,
            "only browser-tab watch should be stopped: {stops:?}"
        );
    }
}
