use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_link::pulse::{Busy, HANGS};

use super::voice::Voice;

use super::changes::{Changes, Reading, What};

const LEASE: Duration = Duration::from_secs(3);
const MAX_OBSERVATION: Duration = Duration::from_secs(15);
const MAX_CLIENTS: usize = 8;
pub(crate) const MAX_REQUESTS: usize = 32;
const MAX_EVENTS: usize = 256;
const AWAY: &str = "The game is not attached or has too many requests";

#[derive(Default)]
pub(super) struct Broker {
    // Read-only receipts belong to the CLI watcher. They never enter
    // the game's command stream, even during a Chrome page replacement.
    pub(super) watch: Option<BTreeMap<String, u64>>,
    observation: Option<Observation>,
    clients: BTreeMap<String, Observer>,
    routes: BTreeMap<u64, Route>,
    outgoing: VecDeque<String>,
    next_id: u64,
    heard: Option<Instant>,
    /// Where the files of the game's assets are, for what somebody points at.
    pub(super) sources: Option<crate::pointed::Sources>,
    /// Whether the person pressed the key that keeps what they just played.
    pub(super) keep: bool,
    /// What somebody changed by hand, for everybody.
    pub(super) changes: Changes,
    pub(super) voice: Voice,
    /// The rule that has not come back, so that the game answers nothing.
    hang: Option<Hang>,
    /// Somebody watches the game's program, and will say what became of it.
    pub(super) watched: bool,
    /// Since when that program answers nothing more.
    lost: Option<Instant>,
}

/// How long to wait for what became of a program that closed its link.
const BECOMES: Duration = Duration::from_secs(1);

/// A rule that does not come back, and since when.
struct Hang {
    busy: Busy,
    since: Instant,
}

impl Hang {
    fn answer(&self) -> Value {
        json!({
            "error": self.busy.hangs(self.since.elapsed()),
            "error_code": HANGS,
            "fault": self.busy.fault(),
        })
    }
}

struct Observer {
    seen: Instant,
    events: VecDeque<Value>,
    observe: bool,
    /// How much of what the game says it has asked for.
    logged: u64,
}

// Only an experiment on an attached client needs the watcher's receipt
// to stay current across several requests. A plain read never holds it.
struct Observation {
    client: String,
    receipt: u64,
    started: Instant,
}

struct Route {
    client: String,
    id: u64,
    watch: bool,
    /// Whether the game has been given it.
    sent: bool,
    /// What the changes made of the answer, before the client has it.
    reading: Option<Reading>,
}

impl Broker {
    /// A page that has just started exchanges for the first time. The page before it may have taken
    /// requests along as it went, and nobody will answer those.
    pub(super) fn joined(&mut self) {
        self.abandon(|route| route.sent);
    }

    /// Tell each agent about its requests that no game will answer now. One the game never had can
    /// be asked again. One it had may have been acted on, so only the agent can judge that.
    fn abandon(&mut self, lost: impl Fn(&Route) -> bool) {
        let gone: Vec<_> = self
            .routes
            .extract_if(.., |_, route| !route.watch && lost(route))
            .collect();
        for (_, route) in gone {
            let agent = route.client == "mcp" || route.client.starts_with("mcp-attach-");
            if agent && route.sent {
                self.reject(
                    &route.client,
                    route.id,
                    "no-answer",
                    "the game was closed or replaced before it answered, or its page is busy with something that does not end. Read status before asking again for something that changes the game",
                );
            } else if agent {
                self.reject(&route.client, route.id, "not-attached", AWAY);
            }
        }
    }

    pub(super) fn observing(&self) -> bool {
        self.observation.is_some()
    }

    pub(super) fn observation_remaining(&mut self) -> Option<Duration> {
        let current = self.observation.as_ref()?;
        let idle = self
            .clients
            .get(&current.client)
            .map_or(LEASE, |c| c.seen.elapsed());
        let left = LEASE
            .saturating_sub(idle)
            .min(MAX_OBSERVATION.saturating_sub(current.started.elapsed()));
        if left.is_zero() {
            self.observation = None;
            return None;
        }
        Some(left)
    }

    pub(super) fn waiting(&self, client: &str) -> bool {
        self.clients
            .get(client)
            .is_some_and(|entry| entry.events.is_empty())
    }

    pub(super) fn ready(&self) -> bool {
        self.heard.is_some_and(|heard| heard.elapsed() < LEASE)
    }

    pub(super) fn heard(&mut self) {
        self.lost = None;
        self.heard = Some(Instant::now());
    }

    pub(super) fn expire_game(&mut self) {
        if self.heard.is_some() && !self.ready() && self.hang.is_none() {
            self.disconnect();
        }
    }

    /// The game answers nothing, because of this rule, or it answers again.
    pub(super) fn hangs(&mut self, hang: Option<(Busy, Instant)>) {
        self.hang = hang.map(|(busy, since)| Hang { busy, since });
        if let Some(hang) = &self.hang {
            let answer = hang.answer();
            self.fail(&answer);
        }
    }

    /// The rule that hangs now, in the fields of every answer about it.
    pub(super) fn hanging(&self) -> Option<Value> {
        self.hang.as_ref().map(Hang::answer)
    }

    /// The game will answer nothing that it was asked, because of this fault. Tell everybody who asked.
    pub(super) fn fail(&mut self, fault: &Value) {
        let asked: Vec<_> = self
            .routes
            .extract_if(.., |_, route| !route.watch)
            .collect();
        for (_, route) in asked {
            self.answer(&route.client, route.id, fault);
        }
        self.changes.lost();
        self.outgoing.clear();
    }

    /// The game's own code failed. Those who asked for nothing are told as well.
    pub(super) fn fault(&mut self, event: &Value) {
        self.voice.fault(event["result"].clone());
        for (client, observer) in &mut self.clients {
            if client != "reload" && observer.events.len() < MAX_EVENTS {
                observer.events.push_back(event.clone());
            }
        }
    }

    fn answer(&mut self, client: &str, id: u64, fields: &Value) {
        if let Some(observer) = self.clients.get_mut(client) {
            let mut answer = fields.clone();
            answer["id"] = id.into();
            observer.events.push_back(answer);
        }
    }

    /// The game's program closed its link. What ended it is known a moment later, and answers those
    /// who asked for something.
    pub(super) fn lose(&mut self) {
        if self.watched {
            self.heard = None;
            self.lost = Some(Instant::now());
        } else {
            self.disconnect();
        }
    }

    /// Nobody said what became of the program, so those who asked hear that it is gone.
    pub(super) fn give_up(&mut self) -> bool {
        let gone = self.lost.is_some_and(|lost| lost.elapsed() > BECOMES);
        if gone {
            self.disconnect();
        }
        gone
    }

    pub(super) fn disconnect(&mut self) {
        self.lost = None;
        self.hang = None;
        self.observation = None;
        self.heard = None;
        self.outgoing.clear();
        for observer in self.clients.values_mut() {
            // An answer that waits to be read still answers. The rest was about that game.
            observer.events.retain(|event| event["id"].is_number());
            observer.events.push_back(json!({"event": "disconnected"}));
        }
        self.abandon(|_| true);
        self.routes.clear();
        self.changes.lost();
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
        // An expired reader cannot renew by polling or acknowledging late.
        let _remaining = self.observation_remaining();
        let observer = self
            .clients
            .entry(client.to_owned())
            .or_insert_with(|| Observer {
                seen: Instant::now(),
                events: VecDeque::new(),
                observe: false,
                logged: 0,
            });
        observer.seen = Instant::now();
        for message in messages {
            self.submit(client, message.clone());
        }
        self.take_events(client)
    }

    pub(super) fn take_events(&mut self, client: &str) -> Option<VecDeque<Value>> {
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
                && let Some(reader) = self.clients.get_mut(client)
            {
                waiting.insert(client.to_owned(), id);
                reader.observe = message["observe"] == true;
            } else {
                self.reject(
                    client,
                    id,
                    "watch-unavailable",
                    "Attach to a watched solo game and await one receipt at a time",
                );
            }
            return;
        }
        if request == Some("log") {
            if let Some(observer) = self.clients.get_mut(client) {
                let log = self.voice.answer(&message, &mut observer.logged);
                observer.events.push_back(json!({"id": id, "result": log}));
            }
            return;
        }
        if request == Some("observed_edits") {
            if let Some(active) = &self.observation
                && active.client == client
                && message["receipt"] == active.receipt
                && let Some(reader) = self.clients.get_mut(client)
            {
                self.observation = None;
                reader.events.push_back(json!({"id":id,"result":true}));
            } else {
                self.reject(client, id, "watch-unavailable", "The thrum run watcher receipt expired or belongs to another turn. Check status and retry the experiment.");
            }
            return;
        }
        if let Some("changes" | "undo_change" | "keep_change") = request {
            self.about_changes(client, id, &message);
            return;
        }
        let watch = match request {
            Some("watch_entity" | "watch_profile" | "watch_minds" | "watch_pointing") => true,
            Some(
                "catalog" | "census" | "entities" | "entity" | "minds" | "figure" | "settings"
                | "set_setting" | "set_component" | "status" | "resource" | "picture"
                | "trace_prepare" | "trace_commit" | "trace_inspect" | "trace_range"
                | "trace_recording" | "input" | "pause" | "resume" | "step" | "mark" | "rewind"
                | "moment" | "go" | "take_over" | "say" | "set_resource" | "spawn" | "despawn"
                | "network" | "set_network" | "frame_costs" | "pixel" | "saves" | "screen" | "show"
                | "world" | "listen" | "listen_to" | "scene_values" | "set_scene_value",
            ) => false,
            // An experiment keeps the world its turn starts from. Reading it changes nothing.
            Some("take_reload_handoff")
                if client == "reload" || client == "mcp" || client.starts_with("mcp-attach-") =>
            {
                false
            }
            Some(
                "code_reload"
                | "reload_shader"
                | "reload_engine_shaders"
                | "reload_effects"
                | "reload_content",
            ) if client == "reload" => false,
            Some("stop") => {
                let key = self.routes.iter().find_map(|(&key, route)| {
                    (route.client == client
                        && route.watch
                        && Some(route.id) == message["subscription"].as_u64())
                    .then_some(key)
                });
                let Some(key) = key else {
                    self.reject(
                        client,
                        id,
                        "no-subscription",
                        &format!(
                            "No subscription of yours has ID {}. Use the `id` that starting it replied with",
                            message["subscription"]
                        ),
                    );
                    return;
                };
                message["subscription"] = key.into();
                self.routes.remove(&key);
                false
            }
            other => {
                let named = other.unwrap_or("without a name");
                self.reject(
                    client,
                    id,
                    "unknown-request",
                    &format!("Unsupported tools request {named}"),
                );
                return;
            }
        };
        if let Some(hang) = &self.hang {
            let answer = hang.answer();
            self.answer(client, id, &answer);
            return;
        }
        if !self.ready()
            || self.outgoing.len() >= MAX_REQUESTS
            || self
                .routes
                .values()
                .filter(|route| route.client == client)
                .count()
                >= MAX_REQUESTS
        {
            self.reject(client, id, "not-attached", AWAY);
            return;
        }
        let reading = What::of(&message).map(|what| {
            let (before, set) = self
                .changes
                .take(client, what, message["value"].clone(), false);
            for (request, reading) in before {
                self.ask(request, reading);
            }
            set
        });
        self.send(client, id, watch, message, reading);
    }

    fn send(
        &mut self,
        client: &str,
        id: u64,
        watch: bool,
        mut message: Value,
        reading: Option<Reading>,
    ) {
        self.next_id += 1;
        self.routes.insert(
            self.next_id,
            Route {
                client: client.to_owned(),
                id,
                watch,
                sent: false,
                reading,
            },
        );
        message["id"] = self.next_id.into();
        self.outgoing.push_back(message.to_string());
    }

    /// Ask the game something that no client waits for.
    pub(super) fn ask(&mut self, request: Value, reading: Reading) {
        if self.ready() {
            self.send("", 0, false, request, Some(reading));
        }
    }

    /// The requests about what was changed by hand, which the tool answers.
    fn about_changes(&mut self, client: &str, id: u64, message: &Value) {
        let change = message["change"].as_u64().unwrap_or_default();
        let refused = match message["request"].as_str() {
            Some("changes") => {
                let ready = self.ready() && self.hang.is_none();
                for (request, reading) in self.changes.list(client, id, ready) {
                    self.ask(request, reading);
                }
                return;
            }
            Some("keep_change") => self.changes.keep(client, id, change),
            _ if !self.ready() => {
                self.reject(client, id, "not-attached", AWAY);
                return;
            }
            _ => self.changes.undo(change).map(|(what, request, to)| {
                let (_, set) = self.changes.take(client, what, to, true);
                self.send(client, id, false, request, Some(set));
            }),
        };
        if let Err(why) = refused {
            self.reject(client, id, "changed-since", &why);
        }
    }

    /// Tell everybody but whoever did it that a value was changed, undone or kept. The steps of a slider
    /// that is dragged are one event for as long as nobody has read it, with where it is now.
    pub(super) fn changed(&mut self, by: &str, mut event: Value) {
        for (client, observer) in &mut self.clients {
            if client == by || client == "reload" {
                continue;
            }
            event["by"] = super::changes::who(by, client).into();
            let told = json!({"event": "changed", "result": event});
            let what = |event: &Value| {
                let result = &event["result"];
                let parts = [
                    "setting",
                    "scene_value",
                    "scene",
                    "entity",
                    "component",
                    "resource",
                    "field",
                    "kept",
                ];
                parts.map(|part| result[part].clone())
            };
            let last = observer.events.back_mut();
            if let Some(last) =
                last.filter(|last| last["event"] == "changed" && what(last) == what(&told))
            {
                let from = last["result"]["from"].clone();
                *last = told;
                last["result"]["from"] = from;
            } else if observer.events.len() < MAX_EVENTS {
                observer.events.push_back(told);
            }
        }
    }

    /// Answer a client's request here, in place of the game.
    pub(super) fn reply(&mut self, client: &str, id: u64, answer: &Value) {
        if let Some(observer) = self.clients.get_mut(client) {
            let mut answer = answer.clone();
            answer["id"] = id.into();
            observer.events.push_back(answer);
        }
    }

    fn reject(&mut self, client: &str, id: u64, code: &str, message: &str) {
        if let Some(observer) = self.clients.get_mut(client) {
            observer
                .events
                .push_back(json!({"id": id, "error": message, "error_code": code}));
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
            let reply = if !observer.observe {
                json!({"id":id,"result":result})
            } else if self.observation.is_some() {
                json!({"id":id,"error":"Use one experiment at a time on this game","error_code":"watch-unavailable"})
            } else {
                self.observation = Some(Observation {
                    client: client.to_owned(),
                    receipt: id,
                    started: Instant::now(),
                });
                json!({"id":id,"result":result,"observing":true})
            };
            observer.events.push_back(reply);
        }
    }

    pub(super) fn deliver(&mut self, mut message: Value) {
        match message["event"].as_str() {
            Some("said") => {
                let rows = message["rows"].as_array_mut().into_iter().flatten();
                for row in rows {
                    if let Ok(said) = serde_json::from_value(row.take()) {
                        self.voice.said(said);
                    }
                }
                return;
            }
            Some("fault") => return self.fault(&message),
            _ => {}
        }
        let Some(id) = message["id"].as_u64() else {
            self.keep |= super::keep::asks(&message);
            return;
        };
        let Some(route) = self.routes.get(&id) else {
            return;
        };
        // A replay's report of the tick it has reached comes before its answer.
        let retire =
            message.get("error").is_some() || !route.watch && message.get("progress").is_none();
        let reading = route.reading.filter(|_| retire);
        let changed = reading.and_then(|reading| self.changes.answered(reading, &mut message));
        message["id"] = route.id.into();
        if let Some(sources) = &mut self.sources {
            sources.fill(&mut message);
        }
        if let Some(observer) = self.clients.get_mut(&route.client) {
            if observer.events.len() >= MAX_EVENTS {
                observer.events.pop_front();
            }
            observer.events.push_back(message);
        }
        if retire {
            self.routes.remove(&id);
        }
        if let Some((by, event)) = changed {
            self.changed(&by, event);
        }
    }

    pub(super) fn outgoing(&mut self) -> VecDeque<String> {
        if !self.outgoing.is_empty() {
            for route in self.routes.values_mut() {
                route.sent = true;
            }
        }
        std::mem::take(&mut self.outgoing)
    }

    pub(super) fn has_outgoing(&self) -> bool {
        !self.outgoing.is_empty()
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
        if self
            .observation
            .as_ref()
            .is_some_and(|active| active.client == client)
        {
            self.observation = None;
        }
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

    impl Broker {
        pub(crate) fn asked_since(&self, then: Instant) -> bool {
            let mut outside = self.clients.iter().filter(|(name, _)| *name != "mcp");
            outside.any(|(_, client)| client.seen > then)
        }
    }

    #[test]
    fn whoever_asked_a_program_that_a_rule_ended_hears_of_the_rule() {
        let ask = json!({"client": "mcp", "requests": [{"id": 7, "request": "step"}]});
        let fault = json!({"error": "T0307: rule walk", "error_code": "T0307"});
        let mut broker = Broker {
            watched: true,
            ..Broker::default()
        };
        broker.heard();
        broker.poll(&ask, true).unwrap();
        broker.lose();
        assert!(!broker.give_up(), "what ended it may still be said");
        assert_eq!(broker.take_events("mcp").unwrap().len(), 0);
        // The program starts again before anybody read the answer.
        broker.fail(&fault);
        broker.disconnect();
        let told = broker.take_events("mcp").unwrap();
        assert_eq!(
            (&told[0]["id"], &told[0]["error"]),
            (&json!(7), &fault["error"])
        );

        // The program that starts next is not the one that was lost.
        broker.lose();
        broker.heard();
        assert!(broker.lost.is_none());
        broker.poll(&ask, true).unwrap();
        assert_eq!(broker.outgoing().len(), 1);
        broker.lose();
        broker.lost = Instant::now().checked_sub(BECOMES * 2);
        assert!(broker.give_up());
        let told = broker.take_events("mcp").unwrap();
        assert_eq!(told.back().unwrap()["error_code"], "no-answer");
    }

    #[test]
    fn watcher_observation_cannot_outlive_the_reader_or_the_deadline() {
        let client = "mcp-attach-42-1";
        let ask = |who: &str| json!({"client":who,"requests":[{"id":7,"request":"await_edits","observe":true}]});
        let open = || {
            let mut broker = Broker {
                watch: Some(BTreeMap::new()),
                ..Broker::default()
            };
            assert!(broker.poll(&ask(client), false).unwrap().is_empty());
            broker.receipt(client, 7, &json!({"revision":3}));
            assert!(broker.observation_remaining().is_some());
            broker
        };
        let mut broker = open();
        let other = "mcp-attach-42-2";
        assert!(broker.poll(&ask(other), false).unwrap().is_empty());
        broker.receipt(other, 7, &json!({"revision":3}));
        assert!(broker.clients[other].events[0].get("error").is_some());
        broker.close(other);
        assert!(broker.observing());
        broker.close(client);
        assert!(!broker.observing());
        let mut broker = open();
        broker.disconnect();
        assert!(!broker.observing());
        let mut broker = open();
        broker.clients.get_mut(client).unwrap().seen = Instant::now().checked_sub(LEASE).unwrap();
        let ack =
            json!({"client":client,"requests":[{"id":8,"request":"observed_edits","receipt":7}]});
        assert!(
            broker
                .poll(&ack, false)
                .unwrap()
                .back()
                .unwrap()
                .get("error")
                .is_some()
        );
        assert!(!broker.observing());
        let mut broker = open();
        broker.observation.as_mut().unwrap().started =
            Instant::now().checked_sub(MAX_OBSERVATION).unwrap();
        assert!(broker.observation_remaining().is_none());
        assert!(!broker.observing());
    }

    #[test]
    fn watcher_observation_ends_only_on_its_own_receipt() {
        let client = "mcp-attach-18-1";
        let ask =
            json!({"client":client,"requests":[{"id":7,"request":"await_edits","observe":true}]});
        let ack = |who: &str, receipt: u64| json!({"client":who,"requests":[{"id":8,"request":"observed_edits","receipt":receipt}]});
        let mut broker = Broker {
            watch: Some(BTreeMap::new()),
            ..Broker::default()
        };
        assert!(broker.poll(&ask, false).unwrap().is_empty());
        broker.receipt(client, 7, &json!({"revision":3}));
        let reply = broker
            .poll(&json!({"client":client,"requests":[]}), false)
            .unwrap();
        assert_eq!(reply[0]["observing"], true);
        for request in [ack("mcp-attach-18-2", 7), ack(client, 6)] {
            assert!(
                broker.poll(&request, false).unwrap()[0]
                    .get("error")
                    .is_some()
            );
        }
        assert_eq!(
            broker.poll(&ack(client, 7), false).unwrap()[0]["result"],
            true
        );
        assert!(
            broker.poll(&ack(client, 7), false).unwrap()[0]
                .get("error")
                .is_some()
        );
        assert!(broker.outgoing().is_empty());
    }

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

    /// A page that reloads takes along what it was given and answers none of it. What it was not
    /// given yet waits for the page that comes, or is said never to have reached a game.
    #[test]
    fn a_reloaded_page_leaves_no_request_without_an_answer() {
        let ask = |id: u64, request: &str| json!({"client":"mcp","requests":[{"id":id,"request":request}]});
        let codes = |events: VecDeque<Value>| -> Vec<(u64, String)> {
            events
                .iter()
                .filter_map(|event| {
                    Some((
                        event["id"].as_u64()?,
                        event["error_code"].as_str()?.to_owned(),
                    ))
                })
                .collect()
        };
        let mut broker = Broker::default();
        broker.heard();
        assert!(broker.poll(&ask(1, "step"), true).unwrap().is_empty());
        assert_eq!(broker.outgoing().len(), 1);
        assert!(broker.poll(&ask(2, "status"), true).unwrap().is_empty());
        broker.joined();
        let told = codes(broker.take_events("mcp").unwrap());
        assert_eq!(told, [(1, "no-answer".to_owned())]);
        let waits = broker.outgoing();
        assert!(waits.len() == 1 && waits[0].contains("status"));

        // The next page takes longer than the lease, so the game is away meanwhile.
        assert!(broker.poll(&ask(3, "picture"), true).unwrap().is_empty());
        broker.disconnect();
        let told = codes(broker.take_events("mcp").unwrap());
        assert_eq!(
            told,
            [(2, "no-answer".to_owned()), (3, "not-attached".to_owned())]
        );
    }

    #[test]
    fn the_key_that_keeps_a_play_reaches_the_tool_and_no_client() {
        let mut broker = Broker::default();
        broker.heard();
        let hello = json!({"client":"page","requests":[]});
        broker.poll(&hello, false).unwrap();
        broker.deliver(json!({"event":"entity","tick":4}));
        assert!(!broker.keep);
        broker.deliver(json!({"event":"keep_moment","tick":4}));
        assert!(std::mem::take(&mut broker.keep));
        assert!(broker.poll(&hello, false).unwrap().is_empty());
    }

    #[test]
    fn whatever_the_page_and_the_tools_ask_is_let_through() {
        let page = concat!(
            include_str!("../../support/tools.js"),
            include_str!("../../support/time.js")
        );
        let asked: Vec<_> = page
            .split("send(\"")
            .skip(1)
            .filter_map(|rest| rest.split_once('"').map(|(request, _)| request))
            .collect();
        assert!(
            asked.contains(&"show")
                && asked.contains(&"take_over")
                && asked.contains(&"watch_minds")
        );
        let tools = include_str!("../mcp.rs")
            .split("self.wire(\"")
            .skip(1)
            .filter_map(|rest| rest.split_once('"').map(|(request, _)| request));
        for request in asked.into_iter().chain(tools) {
            let mut broker = Broker::default();
            broker.heard();
            let poll = json!({"client":"page","requests":[{"id":1,"request":request}]});
            for event in broker.poll(&poll, false).unwrap() {
                assert_ne!(event["error_code"], "unknown-request", "{request}");
            }
        }
    }

    #[test]
    fn a_page_that_closes_or_goes_silent_takes_its_drawing_with_it() {
        let watch = json!({"client":"page","requests":[{"id":1,"request":"watch_minds"}]});
        let stops = |broker: &mut Broker| {
            let said = broker.outgoing();
            said.len() == 1 && said[0].contains("\"stop\"")
        };
        let mut broker = Broker::default();
        broker.heard();
        broker.poll(&watch, false).unwrap();
        broker.outgoing();
        broker
            .poll(&json!({"client":"page","requests":[],"close":true}), false)
            .unwrap();
        assert!(stops(&mut broker));

        broker.poll(&watch, false).unwrap();
        broker.outgoing();
        broker.expire();
        assert!(broker.outgoing().is_empty(), "it is still there");
        broker.clients.get_mut("page").unwrap().seen = Instant::now().checked_sub(LEASE).unwrap();
        broker.expire();
        assert!(stops(&mut broker));
    }
}
