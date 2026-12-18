//! Carries one request to the match service off the frame loop: a thread on the Mac
//! and the simulator, the page's `fetch` in a browser.

use std::sync::{Arc, Mutex};

use super::service::Asking;

/// What came back: the status and body, or `None` for a request with nothing to read.
type Reply = Option<(u16, Vec<u8>)>;

pub(in crate::game) struct Courier {
    pub(in crate::game) asking: Asking,
    reply: Arc<Mutex<Option<Reply>>>,
}

/// The longest a request to the service may take before it counts as unanswered.
#[cfg(not(target_arch = "wasm32"))]
const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The most of an answer the game reads; the service's answers are far smaller.
#[cfg(not(target_arch = "wasm32"))]
const ANSWER_BYTES: u64 = 64 * 1024;

impl Courier {
    pub(in crate::game) fn send(asking: Asking) -> Self {
        let reply = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&reply);
        let (url, body) = (asking.url.clone(), asking.body.clone());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let spawned = std::thread::Builder::new()
                .name("thrum-match-service".into())
                .spawn(move || {
                    let answer = post(&url, &body);
                    *slot.lock().expect("service reply") = Some(answer);
                });
            if spawned.is_err() {
                *reply.lock().expect("service reply") = Some(None);
            }
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            let answer = fetch(&url, &body).await;
            *slot.lock().expect("service reply") = Some(answer);
        });
        Self { asking, reply }
    }

    /// The reply, once the request has finished.
    pub(in crate::game) fn poll(&self) -> Option<Reply> {
        self.reply.lock().expect("service reply").take()
    }
}

/// One HTTP/1.1 POST over a plain connection, as the service speaks it. The service
/// terminates no TLS; an `https` address is the operator's proxy, which a native
/// game does not reach yet, so it is a request with nothing to read.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::game) fn post(url: &str, body: &str) -> Reply {
    use std::io::{Read as _, Write as _};
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = rest
        .find('/')
        .map_or((rest, "/"), |index| (&rest[..index], &rest[index..]));
    let address = if authority.contains(':') {
        authority.to_owned()
    } else {
        format!("{authority}:80")
    };
    let deadline = std::time::Instant::now() + WAIT;
    let target = std::net::ToSocketAddrs::to_socket_addrs(&address)
        .ok()?
        .next()?;
    let mut socket = std::net::TcpStream::connect_timeout(&target, WAIT).ok()?;
    socket.set_write_timeout(Some(WAIT)).ok()?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(request.as_bytes()).ok()?;
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let left = deadline.checked_duration_since(std::time::Instant::now())?;
        socket.set_read_timeout(Some(left)).ok()?;
        match socket.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                bytes.extend_from_slice(&chunk[..read]);
                if bytes.len() as u64 > ANSWER_BYTES {
                    return None;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    let split = bytes.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&bytes[..split]).ok()?;
    let status = head
        .lines()
        .next()?
        .split(' ')
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    let mut body = bytes[split + 4..].to_vec();
    if let Some(length) = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    }) {
        if body.len() < length {
            return None;
        }
        body.truncate(length);
    }
    Some((status, body))
}

/// The page's `fetch`. A refused preflight, a refused connection and a reply the page
/// may not read all come back as a failed request with nothing to read.
#[cfg(target_arch = "wasm32")]
async fn fetch(url: &str, body: &str) -> Reply {
    use wasm_bindgen::JsCast as _;
    let window = web_sys::window()?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_body(&wasm_bindgen::JsValue::from_str(body));
    let headers = js_sys::Object::new();
    js_sys::Reflect::set(&headers, &"Content-Type".into(), &"application/json".into()).ok()?;
    init.set_headers(&headers);
    let response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str_and_init(url, &init))
        .await
        .ok()?
        .dyn_into::<web_sys::Response>()
        .ok()?;
    let status = response.status();
    let buffer = wasm_bindgen_futures::JsFuture::from(response.array_buffer().ok()?)
        .await
        .ok()?;
    Some((status, js_sys::Uint8Array::new(&buffer).to_vec()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::{
        io::{Read as _, Write as _},
        net::TcpListener,
    };

    #[test]
    fn a_post_reads_the_status_and_body_and_a_closed_port_reads_nothing() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let read = socket.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]).into_owned();
            let body = "{\"reason\":\"busy\"}";
            write!(
                socket,
                "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            request
        });
        let reply = super::post(&format!("http://{address}/create"), "{\"rule_set\":\"x\"}");
        assert_eq!(reply, Some((503, b"{\"reason\":\"busy\"}".to_vec())));
        let request = server.join().unwrap();
        assert!(
            request.starts_with("POST /create HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(request.ends_with("{\"rule_set\":\"x\"}"), "{request}");
        assert_eq!(super::post(&format!("http://{address}/create"), "{}"), None);
        assert_eq!(
            super::post("https://matches.example.org/create", "{}"),
            None
        );
    }
}
