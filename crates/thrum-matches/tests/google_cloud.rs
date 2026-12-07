use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};
use thrum_matches::{CloudConfig, Config};

use crate::fixture::{Folder, InProcess, OTHER, RULE, wait};

const LIMIT: Duration = Duration::from_secs(3);
const BASE: &str = "/compute/v1/projects/thrum-fixture/zones";
const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[derive(Clone, Copy)]
enum Behaviour {
    Live,
    Lost,
    InsertError,
    OtherBuild,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deletion {
    Settle,
    Hold,
}

struct Model {
    behaviour: Behaviour,
    name: String,
    zone: String,
    insert_ids: Vec<String>,
    deletes: usize,
    present: bool,
    finish: bool,
    report_visible: bool,
    deletion: Deletion,
}

impl Model {
    fn new(behaviour: Behaviour) -> Self {
        Self {
            behaviour,
            name: String::new(),
            zone: String::new(),
            insert_ids: Vec::new(),
            deletes: 0,
            present: false,
            finish: !matches!(behaviour, Behaviour::Lost),
            report_visible: true,
            deletion: Deletion::Settle,
        }
    }

    fn perform(&mut self, method: &str, path: &str, body: &Value) -> Option<(u16, Value)> {
        let response = |body| Some((200, body));
        let absent = || Some((404, json!({})));
        if path.starts_with("/status/") {
            assert_eq!(method, "GET");
            assert_eq!(path, format!("/status/{}/{}", self.zone, self.name));
            if !self.report_visible {
                return response(json!({
                    "instance_id": "172", "host_id": "host-fixture", "state": "starting"
                }));
            }
            let rule = if matches!(self.behaviour, Behaviour::OtherBuild) {
                OTHER
            } else {
                RULE
            };
            return response(json!({
                "instance_id": "172", "host_id": "host-fixture", "state": "running",
                "report": {"event": "host", "rule_set": rule, "ticket": format!("thrum1@127.0.0.1:47000@{PIN}")}
            }));
        }
        let (zone, resource) = path
            .strip_prefix(&format!("{BASE}/"))
            .expect("zonal path")
            .split_once('/')
            .expect("zone and resource");
        if method == "POST" {
            let id = resource
                .strip_prefix("instances?requestId=")
                .expect("insert request");
            let parts: Vec<_> = id.split('-').collect();
            assert_eq!(
                parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
                [8, 4, 4, 4, 12]
            );
            assert!(
                parts
                    .iter()
                    .flat_map(|p| p.bytes())
                    .all(|b| b.is_ascii_hexdigit())
            );
            assert!(
                parts[2].starts_with('4')
                    && matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b')
            );
            assert_eq!(body["name"], format!("thrum-{id}"));
            assert_eq!(
                body["machineType"],
                format!("zones/{zone}/machineTypes/e2-small")
            );
            assert_eq!(
                body["disks"],
                json!([{"autoDelete": true, "boot": true,
                "initializeParams": {"sourceImage": "projects/thrum-fixture/global/images/thrum-fixture"}}])
            );
            assert_eq!(
                body["networkInterfaces"],
                json!([{"network": "global/networks/default",
                "accessConfigs": [{"name": "External NAT", "type": "ONE_TO_ONE_NAT"}]}])
            );
            assert_eq!(
                body["metadata"]["items"],
                json!([
                    {"key":"thrum-host-bind","value":"127.0.0.1:47000"},
                    {"key":"thrum-host-empty-seconds","value":"60"},
                    {"key":"thrum-host-longest-seconds","value":"14400"},
                    {"key":"thrum-host-stop-ms","value":"6000"}
                ])
            );
            if let Some(first) = self.insert_ids.first() {
                assert_eq!(id, first);
                assert_eq!(zone, self.zone);
                assert_eq!(body["name"], self.name);
            } else {
                zone.clone_into(&mut self.zone);
                body["name"]
                    .as_str()
                    .expect("name")
                    .clone_into(&mut self.name);
                self.present = !matches!(self.behaviour, Behaviour::InsertError);
            }
            self.insert_ids.push(id.to_owned());
            return if self.insert_ids.len() == 1 && matches!(self.behaviour, Behaviour::Lost) {
                None // Accepted but connection closed with no operation reply.
            } else {
                response(json!({"name":"operation-insert", "status":"PENDING"}))
            };
        }
        assert_eq!(zone, self.zone);
        match (method, resource) {
            ("GET", "operations/operation-insert") if !self.finish => {
                response(json!({"name":"operation-insert", "status":"RUNNING"}))
            }
            ("GET", "operations/operation-insert")
                if matches!(self.behaviour, Behaviour::InsertError) =>
            {
                response(json!({"name":"operation-insert", "status":"DONE",
                    "error":{"errors":[{"code":"ZONE_RESOURCE_POOL_EXHAUSTED"}]}}))
            }
            ("GET", "operations/operation-insert") => {
                response(json!({"name":"operation-insert", "status":"DONE"}))
            }
            ("GET", "operations/operation-delete") if self.deletion == Deletion::Settle => {
                self.present = false;
                response(json!({"name":"operation-delete", "status":"DONE"}))
            }
            ("GET", "operations/operation-delete") => {
                response(json!({"name":"operation-delete", "status":"RUNNING"}))
            }
            ("GET", _) => {
                assert_eq!(resource, format!("instances/{}", self.name));
                if self.present {
                    response(json!({"id":"172", "status":"RUNNING",
                        "networkInterfaces":[{"accessConfigs":[{"natIP":"127.0.0.2"}]}]}))
                } else {
                    absent()
                }
            }
            ("DELETE", _) => {
                let key = resource
                    .strip_prefix(&format!("instances/{}?requestId=", self.name))
                    .expect("delete identity");
                assert_ne!(key, self.insert_ids[0]);
                self.deletes += 1;
                if self.present {
                    response(json!({"name":"operation-delete", "status":"PENDING"}))
                } else {
                    absent()
                }
            }
            _ => panic!("unexpected Compute Engine request {method} {path}"),
        }
    }
}

struct Endpoint {
    addr: SocketAddr,
    model: Arc<Mutex<Model>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Endpoint {
    fn open(behaviour: Behaviour) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("loopback stand-in");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("local address");
        let model = Arc::new(Mutex::new(Model::new(behaviour)));
        let stop = Arc::new(AtomicBool::new(false));
        let read = Arc::clone(&model);
        let done = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((socket, _)) => answer(socket, &read),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(error) => panic!("accept: {error}"),
                }
            }
        });
        Self {
            addr,
            model,
            stop,
            worker: Some(worker),
        }
    }

    fn service(&self, folder: &Folder) -> InProcess {
        InProcess::start(Config {
            matches: 1,
            creates_per_minute: 10,
            proxies: vec!["127.0.0.1".parse().expect("trusted loopback")],
            proxy_header: Some("x-fixture-client".into()),
            google_cloud: Some(CloudConfig {
                directory: folder.0.join("launches"),
                compute: self.addr,
                supervisor: self.addr,
                project: "thrum-fixture".into(),
                default_zone: "us-west1-b".into(),
                zones: [
                    (
                        "192.0.2.1".parse().expect("address"),
                        "europe-north1-a".into(),
                    ),
                    (
                        "198.51.100.2".parse().expect("address"),
                        "asia-east1-c".into(),
                    ),
                ]
                .into(),
            }),
            ..Config::default()
        })
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker
            .take()
            .expect("stand-in worker")
            .join()
            .expect("stand-in requests");
    }
}

fn answer(mut socket: TcpStream, model: &Mutex<Model>) {
    // Darwin may inherit O_NONBLOCK from the listener on accept.
    socket.set_nonblocking(false).expect("blocking request");
    socket
        .set_read_timeout(Some(Duration::from_millis(150)))
        .expect("bounded request");
    let mut reader = BufReader::new(&mut socket);
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) => return,
        Ok(_) => {}
        // A caller can abandon a connect before handing over a request. Do not
        // tie up the fixture's single acceptor or treat this as an insert.
        Err(err)
            if line.is_empty()
                && matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::ConnectionReset
                ) =>
        {
            return;
        }
        Err(err) => panic!("read request line: {err}"),
    }
    let request = std::mem::take(&mut line);
    let mut words = request.split_ascii_whitespace();
    let method = words.next().expect("method");
    let path = words.next().expect("path");
    let mut len = 0;
    loop {
        assert_ne!(reader.read_line(&mut line).expect("header"), 0);
        if line == "\r\n" {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            len = value.trim().parse().expect("request length");
        }
        line.clear();
    }
    let mut data = vec![0; len];
    reader.read_exact(&mut data).expect("request body");
    let body = if data.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&data).expect("JSON")
    };
    if let Some((code, body)) = model.lock().expect("model").perform(method, path, &body) {
        let body = body.to_string();
        let reply = format!(
            "HTTP/1.1 {code} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len(),
        );
        if let Err(error) = socket.write_all(reply.as_bytes()) {
            assert!(
                matches!(
                    error.kind(),
                    std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
                ),
                "{error}"
            );
        }
    }
}

fn reserved_code(folder: &Folder) -> String {
    // Read the same private directory recovery uses. Create has not published
    // this code, and resolve must not release a ticket for it.
    let state = folder.0.join("launches/directory.json");
    wait(LIMIT, || {
        let bytes = std::fs::read(&state).ok()?;
        let directory: Value = serde_json::from_slice(&bytes).expect("complete atomic record");
        let code: Vec<u8> =
            serde_json::from_value(directory["launches"][0]["code"].clone()).ok()?;
        String::from_utf8(code).ok()
    })
}

#[test]
fn placement_uses_admitted_client_or_default_and_preserves_pin() {
    for (client, zone) in [
        ("192.0.2.1", "europe-north1-a"),
        ("198.51.100.2", "asia-east1-c"),
        ("203.0.113.3", "us-west1-b"),
    ] {
        let folder = Folder::new();
        let cloud = Endpoint::open(Behaviour::Live);
        let service = cloud.service(&folder);
        let answer = service.api.post(
            false,
            "/create",
            &json!({"rule_set": RULE}),
            &format!("X-Fixture-Client: {client}\r\n"),
        );
        assert_eq!(answer.status, 200);
        assert_eq!(
            answer.body["ticket"],
            format!("thrum1@127.0.0.2:47000@{PIN}")
        );
        assert_eq!(cloud.model.lock().expect("model").zone, zone);
    }
}

#[test]
fn lost_reply_reuses_request_and_pending_operation_has_no_ticket() {
    let folder = Folder::new();
    let cloud = Endpoint::open(Behaviour::Lost);
    let service = cloud.service(&folder);
    let api = service.api;
    let (send, receive) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(move || send.send(api.create()).expect("create receipt"));
        wait(LIMIT, || {
            (cloud.model.lock().expect("model").insert_ids.len() >= 2).then_some(())
        });
        assert!(
            receive.try_recv().is_err(),
            "pending operation returned a ticket"
        );
        api.resolve(&reserved_code(&folder))
            .refusal("no_such_match");
        assert_eq!(api.health().body["in_use"], 1);
        api.create().refusal("full");
        cloud.model.lock().expect("model").finish = true;
        assert_eq!(
            receive.recv_timeout(LIMIT).expect("settled create").status,
            200
        );
    });
    let stand_in = cloud.model.lock().expect("model");
    assert_eq!(stand_in.insert_ids.len(), 2);
    assert_eq!(stand_in.insert_ids[0], stand_in.insert_ids[1]);
}

#[test]
fn operation_error_and_wrong_build_retire_only_after_cleanup() {
    for (mode, status, reason) in [
        (Behaviour::InsertError, 503, "host_did_not_start"),
        (Behaviour::OtherBuild, 409, "other_build"),
    ] {
        let folder = Folder::new();
        let cloud = Endpoint::open(mode);
        let service = cloud.service(&folder);
        let api = service.api;
        let mut socket = api.socket(false).expect("create socket");
        let body = json!({"rule_set": RULE}).to_string();
        socket
            .write_all((crate::fixture::Api::headers("/create", body.len(), "") + &body).as_bytes())
            .expect("create request");
        let code = reserved_code(&folder);
        let answer = crate::fixture::read_answer(socket);
        assert_eq!(answer.status, status);
        answer.refusal(reason);
        api.resolve(&code).refusal("no_such_match");
        wait(LIMIT, || (api.health().body["in_use"] == 0).then_some(()));
        let model = cloud.model.lock().expect("model");
        assert_eq!(model.deletes, 1);
        assert!(!model.present);
    }
}

#[test]
fn restart_retires_unpublished_creates_even_before_their_deadline() {
    for phase in [json!({"Insert": "operation-insert"}), json!("Starting")] {
        let folder = Folder::new();
        let cloud = Endpoint::open(Behaviour::Live);
        {
            let mut model = cloud.model.lock().expect("model");
            model.finish = phase == "Starting";
            model.report_visible = false;
            model.deletion = Deletion::Hold;
        }
        let service = cloud.service(&folder);
        let mut pending = service.api.socket(false).expect("pending create");
        let body = json!({"rule_set": RULE}).to_string();
        pending
            .write_all((crate::fixture::Api::headers("/create", body.len(), "") + &body).as_bytes())
            .expect("create request");
        let state = folder.0.join("launches/directory.json");
        let row = wait(LIMIT, || {
            let directory: Value =
                serde_json::from_slice(&std::fs::read(&state).ok()?).expect("atomic directory");
            let row = &directory["launches"][0];
            (row["phase"] == phase).then(|| row.clone())
        });
        let code = reserved_code(&folder);
        service.api.resolve(&code).refusal("no_such_match");
        drop(service);
        drop(pending);

        let recovered = cloud.service(&folder);
        let api = recovered.api;
        api.create().refusal("full");
        {
            let mut model = cloud.model.lock().expect("model");
            model.finish = true;
            model.report_visible = true;
        }
        wait(LIMIT, || {
            (cloud.model.lock().expect("model").deletes > 0).then_some(())
        });
        let deadline = row["deadline_ms"].as_u64().expect("original deadline");
        assert!(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("wall clock")
                .as_millis()
                < u128::from(deadline),
            "recovery must retire before the deadline, not because of it"
        );
        let resolve = api.resolve(&code);
        assert_eq!(resolve.status, 404);
        resolve.refusal("no_such_match");
        api.create().refusal("full");
        {
            let mut model = cloud.model.lock().expect("model");
            assert_eq!(model.insert_ids.len(), 1);
            model.deletion = Deletion::Settle;
        }
        wait(LIMIT, || (api.health().body["in_use"] == 0).then_some(()));
        assert!(!cloud.model.lock().expect("model").present);
    }
}
