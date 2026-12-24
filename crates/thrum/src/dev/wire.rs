use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{ErrorKind, Read as _, Write as _},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

use serde::Deserialize;
use serde_json::{Value, json};

use super::SeatAction;

pub(crate) const VERSION: u32 = 1;

const MAX_REQUEST: usize = 64 * 1024;
const MAX_TURN_REQUESTS: usize = 64;
const MAX_IO_PER_TURN: usize = 64 * 1024;
const MAX_OUTPUT: usize = 64 * 1024 * 1024;
#[derive(Clone, Copy)]
pub(crate) struct Address(SocketAddr);

impl Address {
    pub(crate) fn loopback(address: SocketAddr) -> crate::Result<Self> {
        if address.ip().is_loopback() {
            Ok(Self(address))
        } else {
            Err(crate::Error::invalid(
                "dev link",
                "expected a loopback socket address",
            ))
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Envelope {
    pub(crate) id: u64,
    #[serde(flatten)]
    pub(crate) request: Request,
}

#[derive(Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub(crate) enum Group {
    Prefab { name: String },
    Unassigned,
    Component { name: String },
}

#[derive(Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub(crate) enum Request {
    Status,
    Picture {
        /// Ticks to step in the host call whose submission the picture captures, so the
        /// picture serves them.
        #[serde(default)]
        step: u32,
        /// Draw what the walkers have in mind over the game: the ground they walk on and their ways.
        #[serde(default)]
        minds: bool,
    },
    FrameCosts {
        #[serde(default)]
        operation: CostOperation,
        /// GPU timing for armed frames; absent means on.
        #[serde(default)]
        gpu: Option<bool>,
        #[serde(default)]
        session: Option<u64>,
        #[serde(default)]
        submission: Option<u64>,
    },
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    ReloadContent,
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    ReloadShader {
        shaders: BTreeMap<String, String>,
    },
    /// Bring the running picture up to the engine's saved shader files.
    #[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
    ReloadEngineShaders,
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    ReloadEffects {
        effects: BTreeMap<String, Value>,
    },
    #[cfg(all(
        feature = "play",
        feature = "ui",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    TraceInspect {
        tick: u64,
        #[serde(default)]
        input: Option<String>,
        viewport: [u32; 2],
    },
    #[cfg(all(
        feature = "play",
        feature = "ui",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    TraceRange {
        tick: u64,
        ticks: u64,
    },
    #[cfg(feature = "dev")]
    TraceRecording {
        tick: u64,
        offset: usize,
        /// The tick whose world the recording must also hold.
        #[serde(default)]
        from: Option<u64>,
    },
    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    TracePrepare {
        tick: u64,
        #[serde(default)]
        input: Option<String>,
        viewport: [u32; 2],
        /// Report the digest this replay computed at each tick it reached.
        #[serde(default)]
        digests: bool,
    },
    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    TraceCommit,
    Catalog,
    Census,
    Entities {
        group: Group,
        #[serde(default)]
        has: Option<String>,
        #[serde(default)]
        components: Vec<String>,
        limit: usize,
    },
    Entity {
        entity: String,
        #[serde(default)]
        components: Vec<String>,
        #[serde(default)]
        field: Vec<String>,
    },
    Resource {
        name: String,
        #[serde(default)]
        field: Vec<String>,
    },
    WatchEntity {
        entity: String,
        #[serde(default)]
        components: Vec<String>,
        #[serde(default)]
        field: Vec<String>,
    },
    WatchProfile,
    Stop {
        subscription: u64,
    },
    SetComponent {
        entity: String,
        name: String,
        field: Vec<String>,
        value: Value,
    },
    SetResource {
        name: String,
        field: Vec<String>,
        value: Value,
    },
    Spawn {
        prefab: String,
    },
    Despawn {
        entity: String,
    },
    Settings,
    SetSetting {
        key: String,
        value: Value,
    },
    Input {
        #[serde(flatten)]
        action: SeatAction,
    },
    Pause,
    Resume,
    Mark,
    Rewind {
        #[serde(default)]
        mark: Option<String>,
    },
    Step {
        ticks: u32,
    },
    Network,
    SetNetwork {
        #[serde(default)]
        delay_ms: u64,
        #[serde(default)]
        jitter_ms: u64,
        #[serde(default)]
        loss_ppm: u32,
        #[serde(default)]
        seat: Option<usize>,
    },
    TakeReloadHandoff,
    CodeReload {
        library: String,
        pass: Value,
    },
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CostOperation {
    Start,
    Stop,
    #[default]
    Read,
}

#[derive(Clone, Debug)]
#[cfg_attr(
    target_arch = "wasm32",
    expect(
        dead_code,
        reason = "in-process dylib code reload runs only on native hosts"
    )
)]
pub(crate) struct PendingCodeReload {
    pub(crate) id: u64,
    pub(crate) library: String,
    pub(crate) pass: Value,
}

pub(crate) struct EntityWatch {
    pub(crate) entity: crate::Entity,
    pub(crate) components: Vec<String>,
    pub(crate) field: Vec<String>,
}

#[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
pub(crate) type EngineShaders =
    Option<Result<thrum_render::live_shaders::Reloaded, thrum_render::live_shaders::ReloadError>>;

pub(crate) struct Connection {
    stream: Option<TcpStream>,
    input: Vec<u8>,
    output: VecDeque<u8>,
    pub(crate) picture: Option<u64>,
    /// Ticks to step once the outstanding picture's capture is armed.
    pub(crate) picture_steps: u32,
    /// Whether the picture shows what the walkers have in mind.
    pub(crate) picture_minds: bool,
    /// Solo sessions without a display sample the screen on each game tick.
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(crate) offscreen_extent: Option<[u32; 2]>,
    #[cfg(all(feature = "play", target_os = "macos"))]
    pub(crate) pending_screen_dt: f32,
    /// Frame costs of pictured submissions, while an agent asks for them.
    pub(crate) costs: super::costs::Recorder,
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) pending_content: Option<u64>,
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) pending_shader: Option<(u64, BTreeMap<String, String>)>,
    /// The request that waits for the engine's shaders, and where a helper thread reports them.
    #[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
    pub(crate) pending_engine_shaders: Option<(u64, std::sync::mpsc::Receiver<EngineShaders>)>,
    pub(crate) adapter: Option<Value>,
    /// What each part of a 3D game's look became on this device.
    pub(crate) look: Option<Value>,
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) cooked: Option<std::sync::Arc<std::sync::Mutex<thrum_asset_gpu::CookedStats>>>,
    pub(crate) pending_code_reload: Option<PendingCodeReload>,
    pub(crate) watches: BTreeMap<u64, EntityWatch>,
    pub(crate) profiles: BTreeSet<u64>,
    pub(crate) actions: Vec<super::LinkedAction>,
    pub(crate) pending_actions: Vec<super::LinkedAction>,
    closed: bool,
}

impl Connection {
    pub(crate) fn open(address: Address) -> std::io::Result<Self> {
        let stream = TcpStream::connect_timeout(&address.0, Duration::from_secs(2))?;
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self::new(Some(stream)))
    }

    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    pub(crate) fn browser() -> Self {
        Self::new(None)
    }

    fn new(stream: Option<TcpStream>) -> Self {
        Self {
            stream,
            input: Vec::new(),
            output: VecDeque::new(),
            picture: None,
            picture_steps: 0,
            picture_minds: false,
            #[cfg(all(feature = "play", target_os = "macos"))]
            offscreen_extent: None,
            #[cfg(all(feature = "play", target_os = "macos"))]
            pending_screen_dt: 0.0,
            costs: super::costs::Recorder::default(),
            #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
            pending_content: None,
            #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
            pending_shader: None,
            #[cfg(all(feature = "dev", feature = "play", target_os = "macos"))]
            pending_engine_shaders: None,
            adapter: None,
            look: None,
            #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
            cooked: None,
            pending_code_reload: None,
            watches: BTreeMap::new(),
            profiles: BTreeSet::new(),
            actions: Vec::new(),
            pending_actions: Vec::new(),
            closed: false,
        }
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    /// Only the paused offscreen loop waits here. A nonblocking peek
    /// cannot sleep until the next request, so bound a blocking peek by
    /// the usual frame interval. Only receive() consumes or parses bytes.
    #[cfg(any(test, all(feature = "play", target_os = "macos")))]
    pub(crate) fn wait_for_input(&self, interval: Duration) -> std::io::Result<()> {
        let Some(stream) = &self.stream else {
            return Ok(());
        };
        if self.closed || self.input.contains(&b'\n') {
            return Ok(());
        }
        stream.set_read_timeout(Some(interval))?;
        stream.set_nonblocking(false)?;
        // The normal receive path handles EOF, partial frames and errors.
        let _readiness = stream.peek(&mut [0]);
        stream.set_nonblocking(true)
    }

    pub(crate) fn receive(&mut self) -> Vec<Envelope> {
        let mut envelopes = Vec::new();
        let mut bytes = [0; 4096];
        let mut frames = 0;
        let mut read = 0;
        while !self.closed && frames < MAX_TURN_REQUESTS && read < MAX_IO_PER_TURN {
            if let Some(end) = self.input.iter().position(|byte| *byte == b'\n') {
                frames += 1;
                let frame = serde_json::from_slice::<Value>(&self.input[..end]);
                self.input.drain(..=end);
                match frame.map(|frame| (frame["id"].as_u64(), Envelope::deserialize(frame))) {
                    Ok((_, Ok(envelope))) => envelopes.push(envelope),
                    // The caller waits on its id, so a request that names one is answered with it.
                    Ok((id, Err(error))) => self.refuse(id, &error),
                    Err(error) => self.refuse(None, &error),
                }
                continue;
            }
            let Some(stream) = &mut self.stream else {
                break;
            };
            match stream.read(&mut bytes) {
                Ok(0) => self.closed = true,
                Ok(len) if self.input.len() + len <= MAX_REQUEST => {
                    read += len;
                    self.input.extend_from_slice(&bytes[..len]);
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Ok(_) | Err(_) => self.closed = true,
            }
        }
        envelopes
    }

    fn refuse(&mut self, id: Option<u64>, error: &serde_json::Error) {
        let mut reply = json!({
            "error": format!("invalid dev request: {error}"),
            "error_code": "invalid-request",
        });
        if let Some(id) = id {
            reply["id"] = id.into();
        }
        self.send(&reply);
    }

    pub(crate) fn send(&mut self, message: &Value) {
        if self.closed {
            return;
        }
        let bytes = message.to_string();
        if self.output.len() + bytes.len() + 1 > MAX_OUTPUT {
            self.closed = true;
        } else {
            self.output.extend(bytes.bytes());
            self.output.push_back(b'\n');
        }
    }

    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    pub(crate) fn browser_receive(&mut self, input: &str) {
        if self.input.len() + input.len() <= MAX_REQUEST {
            self.input.extend_from_slice(input.as_bytes());
        } else {
            self.closed = true;
        }
    }

    #[cfg(all(feature = "play", target_arch = "wasm32"))]
    pub(crate) fn browser_send(&mut self) -> String {
        String::from_utf8(self.output.drain(..).collect()).expect("JSON lines are UTF-8")
    }

    pub(crate) fn flush(&mut self) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        let mut quota = MAX_IO_PER_TURN;
        while !self.closed && !self.output.is_empty() && quota != 0 {
            let bytes = self.output.as_slices().0;
            match stream.write(&bytes[..bytes.len().min(quota)]) {
                Ok(0) => self.closed = true,
                Ok(len) => {
                    self.output.drain(..len);
                    quota -= len;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.closed = true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Connection, Duration, Request, TcpStream};
    use serde_json::Value;
    use std::{io::Write as _, net::TcpListener};

    #[test]
    fn a_malformed_request_is_answered_under_its_own_id() -> std::io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let mut writer = TcpStream::connect(listener.local_addr()?)?;
        let (reader, _) = listener.accept()?;
        reader.set_nonblocking(true)?;
        let mut link = Connection::new(Some(reader));
        for (request, reason) in [
            (r#"{"id":3,"request":"entities"}"#, "missing field `group`"),
            (
                r#"{"id":4,"request":"entities","group":{},"limit":1}"#,
                "`by`",
            ),
            (r#"{"id":5,"request":"dance"}"#, "unknown variant `dance`"),
            (
                r#"{"id":6,"request":"input","seat":0,"map":"M","field":"f","edit":{}}"#,
                "`kind`",
            ),
        ] {
            // In one write, so that the link never wakes to half a line.
            writer.write_all(format!("{request}\n").as_bytes())?;
            link.wait_for_input(Duration::from_secs(1))?;
            assert!(link.receive().is_empty(), "{request}");
            let sent: Vec<u8> = link.output.drain(..).collect();
            let reply: Value = serde_json::from_slice(&sent)?;
            let id: Value = serde_json::from_str::<Value>(request)?["id"].clone();
            assert_eq!(reply["id"], id);
            assert_eq!(reply["error_code"], "invalid-request");
            assert!(reply["error"].as_str().unwrap().contains(reason), "{reply}");
        }
        writer.write_all(b"not json\n")?;
        link.wait_for_input(Duration::from_secs(1))?;
        assert!(link.receive().is_empty());
        let sent: Vec<u8> = link.output.drain(..).collect();
        let reply: Value = serde_json::from_slice(&sent)?;
        assert!(reply.get("id").is_none(), "{reply}");
        Ok(())
    }

    #[test]
    fn waiting_for_input_leaves_framing_and_disconnect_to_the_pump() -> std::io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let mut writer = TcpStream::connect(listener.local_addr()?)?;
        let (reader, _) = listener.accept()?;
        reader.set_nonblocking(true)?;
        let mut link = Connection::new(Some(reader));
        link.wait_for_input(Duration::from_millis(1))?;
        assert!(link.receive().is_empty());
        writer.write_all(br#"{"id":7,"request":"sta"#)?;
        link.wait_for_input(Duration::from_secs(1))?;
        assert!(link.receive().is_empty());
        writer.write_all(b"tus\"}\n")?;
        link.wait_for_input(Duration::from_secs(1))?;
        let requests = link.receive();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].id, 7);
        assert!(matches!(requests[0].request, Request::Status));
        assert!(!link.closed());
        drop(writer);
        link.wait_for_input(Duration::from_secs(1))?;
        assert!(link.receive().is_empty());
        assert!(link.closed());
        Ok(())
    }
}
