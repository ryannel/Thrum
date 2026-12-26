//! The framing of the development link: one JSON object a line over a loopback socket.
//!
//! The tools listen and the program connects. This crate reads requests and writes replies without
//! blocking the program's frame, and leaves what a request means to the caller: the game SDK and an
//! engine scene each bring their own request type.

use std::{
    collections::VecDeque,
    io::{self, ErrorKind, Read as _, Write as _},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub mod costs;
#[cfg(feature = "picture")]
pub mod picture;
pub mod pulse;
pub mod said;

/// The protocol both ends speak. A program reports it in its answer to `status`.
pub const VERSION: u32 = 1;

/// The environment variable that names the tools' socket to an engine scene they launch. A scene
/// that finds it draws off-screen and opens no window. An SDK game is given its address as an
/// argument, and may have one.
pub const ADDRESS_VARIABLE: &str = "THRUM_DEV_LINK";

const MAX_REQUEST: usize = 64 * 1024;
const MAX_TURN_REQUESTS: usize = 64;
const MAX_IO_PER_TURN: usize = 64 * 1024;
/// A turn writes at most this much, which is a picture. The socket takes what it has room for, so a
/// smaller bound would only make the reader wait for more turns.
const MAX_OUTPUT_PER_TURN: usize = 4 * 1024 * 1024;
const MAX_OUTPUT: usize = 64 * 1024 * 1024;

/// One request, under the id its answer repeats.
#[derive(Debug, Deserialize)]
pub struct Envelope<R> {
    /// The caller's name for this request.
    pub id: u64,
    /// What is asked.
    #[serde(flatten)]
    pub request: R,
}

/// One end of the link: framed input and output, bounded per turn.
#[derive(Debug, Default)]
pub struct Link {
    stream: Option<TcpStream>,
    input: Vec<u8>,
    output: VecDeque<u8>,
    closed: bool,
}

impl Link {
    /// Connect to the tools that listen at `address`.
    ///
    /// # Errors
    /// Returns an address that is not this machine's own, or the connection's failure.
    pub fn open(address: SocketAddr) -> io::Result<Self> {
        if !address.ip().is_loopback() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "the development link connects only to this machine",
            ));
        }
        Self::over(TcpStream::connect_timeout(
            &address,
            Duration::from_secs(2),
        )?)
    }

    /// Frame a socket that is already connected.
    ///
    /// # Errors
    /// Returns the socket's refusal of nonblocking use.
    pub fn over(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream: Some(stream),
            ..Self::default()
        })
    }

    /// Frame text that a page carries, through [`Self::push_input`] and [`Self::take_output`].
    #[must_use]
    pub fn in_page() -> Self {
        Self::default()
    }

    /// Whether the other end is gone, or broke a bound.
    #[must_use]
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// Wait at most `interval` for something to read, and say whether there is.
    ///
    /// Only a paused program with no frame to pace it calls this. A nonblocking peek cannot sleep
    /// until the next request, so it is a blocking peek bounded by the interval; only
    /// [`Self::receive`] consumes or parses bytes. The end of the stream is something to read too.
    ///
    /// # Errors
    /// Returns the socket's refusal to change its blocking mode.
    pub fn wait_for_input(&self, interval: Duration) -> io::Result<bool> {
        let Some(stream) = &self.stream else {
            return Ok(false);
        };
        if self.closed || self.input.contains(&b'\n') {
            return Ok(true);
        }
        // The socket takes no timeout of zero.
        stream.set_read_timeout(Some(interval.max(Duration::from_micros(100))))?;
        stream.set_nonblocking(false)?;
        // The normal receive path handles EOF, partial frames and errors.
        let ready = stream.peek(&mut [0]);
        stream.set_nonblocking(true)?;
        Ok(!matches!(&ready, Err(error) if matches!(
            error.kind(),
            ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
        )))
    }

    /// Take the whole requests that have arrived. A malformed one is answered here.
    pub fn receive<R: DeserializeOwned>(&mut self) -> Vec<Envelope<R>> {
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

    /// Queue one message. [`Self::flush`] writes it.
    pub fn send(&mut self, message: &Value) {
        if self.closed {
            return;
        }
        let bytes = message.to_string();
        if self.output.len() + bytes.len() + 1 > MAX_OUTPUT {
            self.closed = true;
        } else {
            self.output.extend(bytes.as_bytes());
            self.output.push_back(b'\n');
        }
    }

    /// Add text a page received.
    pub fn push_input(&mut self, input: &str) {
        if self.input.len() + input.len() <= MAX_REQUEST {
            self.input.extend_from_slice(input.as_bytes());
        } else {
            self.closed = true;
        }
    }

    /// Take the queued lines for a page to send.
    pub fn take_output(&mut self) -> String {
        let bytes: Vec<u8> = self.output.drain(..).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Whether queued output is still to be written.
    #[must_use]
    pub fn has_output(&self) -> bool {
        !self.output.is_empty()
    }

    /// Write everything that is queued, for at most `limit`.
    ///
    /// Only a program with no display to keep up calls this: its reader waits for the reply, and
    /// what is left over would wait for the program's next frame.
    pub fn flush_all(&mut self, limit: Duration) {
        let started = Instant::now();
        self.flush();
        while !self.closed && !self.output.is_empty() && started.elapsed() < limit {
            // The reader empties the socket on a thread of its own, within microseconds.
            std::thread::sleep(Duration::from_micros(100));
            self.flush();
        }
    }

    /// Write what the socket takes without waiting, within one turn's bound.
    pub fn flush(&mut self) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        let mut quota = MAX_OUTPUT_PER_TURN;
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
