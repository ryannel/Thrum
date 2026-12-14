//! One bounded HTTP/1.x request per connection. The match service terminates no TLS.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refusal {
    Full,
    TooManyRequests,
    HostDidNotStart,
    OtherBuild,
    NoSuchMatch,
    TooLarge,
    TooSlow,
    NotUnderstood,
    Busy,
}

impl Refusal {
    fn status_and_word(self) -> (&'static str, &'static str) {
        match self {
            Self::Full => ("503 Service Unavailable", "full"),
            Self::TooManyRequests => ("429 Too Many Requests", "too_many_requests"),
            Self::HostDidNotStart => ("503 Service Unavailable", "host_did_not_start"),
            Self::OtherBuild => ("409 Conflict", "other_build"),
            Self::NoSuchMatch => ("404 Not Found", "no_such_match"),
            Self::TooLarge => ("413 Content Too Large", "too_large"),
            Self::TooSlow => ("408 Request Timeout", "too_slow"),
            Self::NotUnderstood => ("400 Bad Request", "not_understood"),
            Self::Busy => ("503 Service Unavailable", "busy"),
        }
    }

    pub(crate) fn reply(self) -> Reply {
        let (status, reason) = self.status_and_word();
        Reply {
            status,
            body: json!({"reason": reason}).to_string(),
        }
    }
}

pub(crate) struct Reply {
    status: &'static str,
    body: String,
}

impl Reply {
    pub(crate) fn json(value: &Value) -> Self {
        Self {
            status: "200 OK",
            body: value.to_string(),
        }
    }

    pub(crate) fn preflight() -> Self {
        Self {
            status: "204 No Content",
            body: String::new(),
        }
    }

    fn cors(&self, origin: Option<&str>, writer: &mut Vec<u8>) -> io::Result<()> {
        if let Some(origin) = origin {
            write!(writer, "Access-Control-Allow-Origin: {origin}\r\n")?;
            if self.status == "204 No Content" {
                write!(
                    writer,
                    "Access-Control-Allow-Methods: POST, GET\r\nAccess-Control-Allow-Headers: Content-Type\r\n"
                )?;
            }
        }
        Ok(())
    }

    pub(crate) fn write(self, socket: &mut TcpStream, origin: Option<&str>) -> io::Result<()> {
        socket.set_write_timeout(Some(Duration::from_millis(100)))?;
        let mut bytes = Vec::new();
        write!(
            bytes,
            "HTTP/1.1 {}\r\nConnection: close\r\nCache-Control: no-store\r\nVary: Origin\r\n",
            self.status,
        )?;
        if self.status != "204 No Content" {
            write!(
                bytes,
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                self.body.len()
            )?;
        }
        self.cors(origin, &mut bytes)?;
        write!(bytes, "\r\n{}", self.body)?;
        socket.write_all(&bytes)?;
        socket.shutdown(std::net::Shutdown::Write)
    }
}

pub(crate) struct Head {
    pub(crate) method: String,
    pub(crate) path: String,
    bytes_left: usize,
    fields: Vec<(String, String)>,
}

pub(crate) fn field_name(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^`_|~".contains(&b))
}

impl Head {
    pub(crate) fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .rev()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn length(&self) -> Result<usize, Refusal> {
        if self.field("transfer-encoding").is_some() || self.field("expect").is_some() {
            return Err(Refusal::NotUnderstood);
        }
        let mut lengths = self
            .fields
            .iter()
            .filter(|(key, _)| key == "content-length");
        let Some((_, value)) = lengths.next() else {
            return Ok(0);
        };
        if lengths.next().is_some()
            || value.is_empty()
            || !value.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(Refusal::NotUnderstood);
        }
        let size = value.parse::<usize>().map_err(|_| Refusal::TooLarge)?;
        if size > self.bytes_left {
            return Err(Refusal::TooLarge);
        }
        Ok(size)
    }
}

pub(crate) struct Request<'a> {
    clock: &'a dyn Fn() -> Duration,
    reader: BufReader<TcpStream>,
    deadline: Duration,
    limit: usize,
}

fn io_refusal(error: &io::Error) -> Refusal {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Refusal::TooSlow,
        _ => Refusal::NotUnderstood,
    }
}

impl<'a> Request<'a> {
    pub(crate) fn new(
        socket: TcpStream,
        clock: &'a dyn Fn() -> Duration,
        accepted: Duration,
        wait: Duration,
        limit: usize,
    ) -> Self {
        Self {
            reader: BufReader::with_capacity(4096, socket),
            clock,
            deadline: accepted.saturating_add(wait),
            limit,
        }
    }

    fn apply_deadline(&self) -> Result<(), Refusal> {
        let left = self.deadline.saturating_sub((self.clock)());
        if left.is_zero() {
            return Err(Refusal::TooSlow);
        }
        self.reader
            .get_ref()
            .set_read_timeout(Some(left))
            .map_err(|e| io_refusal(&e))
    }

    fn line(&mut self, remaining: &mut usize) -> Result<String, Refusal> {
        let mut line = Vec::new();
        loop {
            self.apply_deadline()?;
            // Socket timeouts wake the reader. Only the service clock decides expiry.
            let buffer = match self.reader.fill_buf() {
                Err(e) if io_refusal(&e) == Refusal::TooSlow => continue,
                result => result.map_err(|e| io_refusal(&e))?,
            };
            if buffer.is_empty() {
                return Err(Refusal::NotUnderstood);
            }
            let newline = buffer.iter().position(|byte| *byte == b'\n');
            let take = newline.map_or(buffer.len(), |index| index + 1);
            *remaining = remaining.checked_sub(take).ok_or(Refusal::TooLarge)?;
            line.extend_from_slice(&buffer[..take]);
            self.reader.consume(take);
            if newline.is_some() {
                let content = line.strip_suffix(b"\r\n").ok_or(Refusal::NotUnderstood)?;
                if !content
                    .iter()
                    .all(|byte| byte.is_ascii_graphic() || matches!(byte, b' ' | b'\t'))
                {
                    return Err(Refusal::NotUnderstood);
                }
                return String::from_utf8(content.to_vec()).map_err(|_| Refusal::NotUnderstood);
            }
        }
    }

    pub(crate) fn head(&mut self) -> Result<Head, Refusal> {
        let mut left = self.limit;
        let line = self.line(&mut left)?;
        let mut parts = line.split(' ');
        let (Some(method), Some(path), Some("HTTP/1.0" | "HTTP/1.1"), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(Refusal::NotUnderstood);
        };
        let mut fields = Vec::new();
        loop {
            let line = self.line(&mut left)?;
            if line.is_empty() {
                break;
            }
            let (name, value) = line
                .split_once(':')
                .filter(|(name, _)| field_name(name))
                .ok_or(Refusal::NotUnderstood)?;
            fields.push((name.to_ascii_lowercase(), value.trim().to_owned()));
        }
        Ok(Head {
            method: method.into(),
            path: path.into(),
            bytes_left: left,
            fields,
        })
    }

    pub(crate) fn body(&mut self, size: usize) -> Result<Vec<u8>, Refusal> {
        let mut body = vec![0; size];
        let mut offset = 0;
        while offset < size {
            self.apply_deadline()?;
            let read = match self.reader.read(&mut body[offset..]) {
                Err(e) if io_refusal(&e) == Refusal::TooSlow => continue,
                result => result.map_err(|e| io_refusal(&e))?,
            };
            if read == 0 {
                return Err(Refusal::NotUnderstood);
            }
            offset += read;
        }
        Ok(body)
    }

    pub(crate) fn socket(&mut self) -> &mut TcpStream {
        self.reader.get_mut()
    }
}
