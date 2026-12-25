//! Browser WebTransport, with mandatory certificate hash pinning and bounded game queues.
use crate::{
    CloseReason, HELLO, Lane, Link, LinkError, Profile, Ticket,
    link::Change,
    wire::{Decoder, Frame},
};
use js_sys::{Object, Promise, Reflect, Uint8Array};
use std::{pin::pin, task::Poll};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = WebTransport)]
    type Transport;
    #[wasm_bindgen(constructor, js_class = WebTransport, catch)]
    fn new(url: &str, options: &JsValue) -> Result<Transport, JsValue>;
    #[wasm_bindgen(method, getter)]
    fn ready(this: &Transport) -> Promise;
    #[wasm_bindgen(method, getter)]
    fn closed(this: &Transport) -> Promise;
    #[wasm_bindgen(method, getter)]
    fn datagrams(this: &Transport) -> JsValue;
    #[wasm_bindgen(method, js_name = createBidirectionalStream)]
    fn create_stream(this: &Transport) -> Promise;
    #[wasm_bindgen(method, js_name = close)]
    fn close_transport(this: &Transport, info: &JsValue);
    #[wasm_bindgen(js_name = WritableStream)]
    type Writable;
    #[wasm_bindgen(method, js_name = getWriter)]
    fn writer(this: &Writable) -> Writer;
    #[wasm_bindgen(js_name = WritableStreamDefaultWriter)]
    type Writer;
    #[wasm_bindgen(method, getter, js_name = ready)]
    fn writer_ready(this: &Writer) -> Promise;
    #[wasm_bindgen(method)]
    fn write(this: &Writer, bytes: &JsValue) -> Promise;
    #[wasm_bindgen(js_name = ReadableStream)]
    type Readable;
    #[wasm_bindgen(method, js_name = getReader)]
    fn reader(this: &Readable) -> Reader;
    #[wasm_bindgen(js_name = ReadableStreamDefaultReader)]
    type Reader;
    #[wasm_bindgen(method)]
    fn read(this: &Reader) -> Promise;
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;
    #[wasm_bindgen(js_name = setTimeout)]
    fn set_timeout(callback: &js_sys::Function, ms: i32);
}
fn field(value: &JsValue, name: &str) -> Result<JsValue, JsValue> {
    Reflect::get(value, &name.into())
}
fn set(value: &JsValue, name: &str, data: &JsValue) -> Result<(), JsValue> {
    Reflect::set(value, &name.into(), data).map(|_| ())
}
/// Browser monotonic milliseconds. Pass this to sends and counter snapshots.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "performance.now is nonnegative milliseconds within u64 range"
)]
pub fn now() -> u64 {
    performance_now() as u64
}
/// Wait until the link closes, for `ms` at most.
async fn closed_within(link: &Link, ms: u64) {
    let ms = i32::try_from(ms).unwrap_or(i32::MAX);
    let mut closed = pin!(link.closed());
    let mut timer = pin!(JsFuture::from(Promise::new(&mut |resolve, _| {
        set_timeout(&resolve, ms);
    })));
    std::future::poll_fn(|context| {
        if closed.as_mut().poll(context).is_ready() || timer.as_mut().poll(context).is_ready() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}
/// Open a pinned WebTransport link. Startup and all I/O are detached from the game.
/// # Errors
/// Returns an invalid profile or local browser constructor failure; network errors are events.
/// # Panics
/// Detached tasks panic if link state has been poisoned by an earlier panic.
pub fn connect(ticket: &Ticket, profile: Profile) -> Result<Link, LinkError> {
    profile.validate()?;
    let options = Object::new();
    let hash = Object::new();
    let hashes = js_sys::Array::new();
    let configure = || -> Result<Transport, JsValue> {
        set(&hash, "algorithm", &"sha-256".into())?;
        set(
            &hash,
            "value",
            &Uint8Array::from(ticket.hash.as_slice()).into(),
        )?;
        hashes.push(&hash);
        set(&options, "serverCertificateHashes", &hashes)?;
        set(&options, "requireUnreliable", &true.into())?;
        set(&options, "allowPooling", &false.into())?;
        set(&options, "congestionControl", &"low-latency".into())?;
        Transport::new(&format!("https://{}/thrum/1", ticket.address), &options)
    };
    let transport = configure().map_err(|_| LinkError::StartFailed)?;
    let startup_ms = profile.startup_ms;
    let link = Link::new(profile);
    link.state.lock().expect("link state poisoned").clock_fn = Some(now);
    let io = link.io();
    let transport = std::rc::Rc::new(transport);
    let control = std::rc::Rc::clone(&transport);
    let started = now();
    let timer = link.io();
    spawn_local(async move {
        closed_within(&timer, startup_ms).await;
        let mut state = timer.state.lock().expect("link state poisoned");
        if !state.open {
            state.close(CloseReason::TimedOut);
        }
    });
    let game = link.io();
    spawn_local(async move {
        let reason = game.closed().await;
        let info = Object::new();
        let code = if let CloseReason::Local(code) = reason {
            code
        } else {
            0
        };
        drop(set(&info, "closeCode", &code.into()));
        control.close_transport(&info);
    });
    let closed = link.io();
    let closing = std::rc::Rc::clone(&transport);
    spawn_local(async move {
        let reason = match JsFuture::from(closing.closed()).await {
            Ok(info) => CloseReason::Peer(
                field(&info, "closeCode")
                    .ok()
                    .and_then(|v| v.as_f64())
                    .map_or(0, close_code),
            ),
            Err(_) => {
                if closed.is_open() {
                    CloseReason::Transport
                } else {
                    unopened(started, startup_ms)
                }
            }
        };
        closed
            .state
            .lock()
            .expect("link state poisoned")
            .close(reason);
    });
    spawn_local(async move {
        if setup(io.clone(), &transport).await.is_err() {
            io.state
                .lock()
                .expect("link state poisoned")
                .close(unopened(started, startup_ms));
        }
    });
    Ok(link)
}
/// How close to the startup deadline a failed opening counts as that deadline.
const STARTUP_SLACK_MS: u64 = 250;
/// Why a session that never opened failed. Chrome reports a refusal and a handshake that got no answer with the
/// same opaque error, and gives up on an unanswered handshake at about four seconds, racing the startup timeout.
/// A refusal answers within a round trip, so a failure that arrives at the startup deadline is that timeout.
fn unopened(started: u64, startup_ms: u64) -> CloseReason {
    if now().saturating_sub(started) >= startup_ms.saturating_sub(STARTUP_SLACK_MS) {
        CloseReason::TimedOut
    } else {
        CloseReason::Refused
    }
}
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "WebTransport closeCode is a WebIDL unsigned long"
)]
fn close_code(value: f64) -> u32 {
    value as u32
}
async fn read_chunk(reader: &Reader) -> Result<Vec<u8>, JsValue> {
    let result = JsFuture::from(reader.read()).await?;
    if field(&result, "done")?.as_bool() == Some(true) {
        return Err("stream ended".into());
    }
    Ok(Uint8Array::new(&field(&result, "value")?).to_vec())
}
async fn failed(link: &Link, reason: CloseReason) {
    // Stream failures can arrive before the CONNECT close capsule. Let `closed` own the
    // peer's code; a broken stream on an otherwise live session still terminates the link.
    if reason == CloseReason::Transport {
        closed_within(link, 1_000).await;
    }
    link.state
        .lock()
        .expect("link state poisoned")
        .close(reason);
}
async fn setup(link: Link, transport: &Transport) -> Result<(), JsValue> {
    JsFuture::from(transport.ready()).await?;
    let datagrams = transport.datagrams();
    let profile = link
        .state
        .lock()
        .expect("link state poisoned")
        .profile
        .clone();
    set(
        &datagrams,
        "outgoingMaxAge",
        &(profile.age_ms as f64).into(),
    )?;
    set(
        &datagrams,
        "outgoingHighWaterMark",
        &((profile.stack_bytes / crate::DATAGRAM_LIMIT) as f64).into(),
    )?;
    set(
        &datagrams,
        "incomingHighWaterMark",
        &((profile.datagram_bytes / crate::DATAGRAM_LIMIT) as f64).into(),
    )?;
    let stream = JsFuture::from(transport.create_stream()).await?;
    let writer: Writer = field(&stream, "writable")?
        .unchecked_into::<Writable>()
        .writer();
    let reader: Reader = field(&stream, "readable")?
        .unchecked_into::<Readable>()
        .reader();
    JsFuture::from(writer.write(&Uint8Array::from(HELLO.as_slice()))).await?;
    let mut stream = Stream {
        decoder: Decoder::new(),
        chunk: Vec::new(),
        offset: 0,
    };
    if stream.frame(&reader).await.map_err(|_| "invalid hello")? != Frame::Hello {
        return Err("invalid hello".into());
    }
    link.state.lock().expect("link state poisoned").opened();
    let outbound = link.io();
    spawn_local(async move {
        if reliable_out(&outbound, &writer).await.is_err() {
            failed(&outbound, CloseReason::Transport).await;
        }
    });
    let inbound = link.io();
    spawn_local(async move {
        if let Err(reason) = reliable_in(&inbound, &reader, stream).await {
            failed(&inbound, reason).await;
        }
    });
    let writer = field(&datagrams, "writable")?
        .unchecked_into::<Writable>()
        .writer();
    let reader = field(&datagrams, "readable")?
        .unchecked_into::<Readable>()
        .reader();
    let outbound = link.io();
    spawn_local(async move {
        let result = async {
            while outbound.is_open() {
                JsFuture::from(writer.writer_ready()).await?;
                let Some(bytes) = next(&outbound, Lane::Datagram).await else {
                    break;
                };
                JsFuture::from(writer.write(&Uint8Array::from(bytes.as_slice()))).await?;
            }
            Ok::<(), JsValue>(())
        }
        .await;
        if result.is_err() {
            failed(&outbound, CloseReason::Transport).await;
        }
    });
    spawn_local(async move {
        let result = async {
            while link.is_open() {
                let bytes = read_chunk(&reader)
                    .await
                    .map_err(|_| CloseReason::Transport)?;
                if bytes.is_empty() || bytes.len() > crate::DATAGRAM_LIMIT {
                    return Err(CloseReason::Protocol);
                }
                link.state
                    .lock()
                    .expect("link state poisoned")
                    .receive(Lane::Datagram, bytes);
            }
            Ok::<(), CloseReason>(())
        }
        .await;
        if let Err(reason) = result {
            failed(&link, reason).await;
        }
    });
    Ok(())
}
/// The next message the game queues, or nothing once the link has closed.
async fn next(link: &Link, lane: Lane) -> Option<Vec<u8>> {
    link.when(Change::Sent, |state| {
        state.expire(now());
        if state.closed.is_some() {
            return Some(None);
        }
        state.pop(lane).map(Some)
    })
    .await
}
async fn reliable_out(link: &Link, writer: &Writer) -> Result<(), JsValue> {
    while link.is_open() {
        JsFuture::from(writer.writer_ready()).await?;
        let Some(bytes) = next(link, Lane::Reliable).await else {
            break;
        };
        let mut frame = Vec::with_capacity(crate::wire::PREFIX_BYTES + bytes.len());
        frame.extend_from_slice(&crate::wire::encode_prefix(bytes.len()));
        frame.extend(bytes);
        JsFuture::from(writer.write(&Uint8Array::from(frame.as_slice()))).await?;
    }
    Ok(())
}
/// The reliable stream's reader: the page's chunks through the link's own decoder.
struct Stream {
    decoder: Decoder,
    chunk: Vec<u8>,
    offset: usize,
}
impl Stream {
    /// The next whole frame, reading no further than it.
    async fn frame(&mut self, reader: &Reader) -> Result<Frame, CloseReason> {
        loop {
            if self.offset == self.chunk.len() {
                self.chunk = read_chunk(reader)
                    .await
                    .map_err(|_| CloseReason::Transport)?;
                self.offset = 0;
            }
            let (used, frame) = self
                .decoder
                .decode(&self.chunk[self.offset..])
                .map_err(|_| CloseReason::Protocol)?;
            self.offset += used;
            if let Some(frame) = frame {
                return Ok(frame);
            }
        }
    }
}
async fn reliable_in(link: &Link, reader: &Reader, mut stream: Stream) -> Result<(), CloseReason> {
    while link.is_open() {
        let Frame::Message(bytes) = stream.frame(reader).await? else {
            return Err(CloseReason::Protocol);
        };
        link.when(Change::Room, |state| {
            (state.closed.is_some()
                || state.inbound_bytes[0] + bytes.len() <= state.profile.reliable_bytes)
                .then_some(())
        })
        .await;
        link.state
            .lock()
            .expect("link state poisoned")
            .receive(Lane::Reliable, bytes);
    }
    Ok(())
}
