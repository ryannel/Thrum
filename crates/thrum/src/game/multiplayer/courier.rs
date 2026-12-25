//! Carries one request to the match service off the frame loop: a thread on the Mac
//! and the simulator, the page's `fetch` in a browser.

use std::sync::{Arc, Mutex};

use super::service::{Asking, Unanswered};

/// What came back: the status and body, or why there was nothing to read.
type Reply = Result<(u16, Vec<u8>), Unanswered>;

pub(in crate::game) struct Courier {
    pub(in crate::game) asking: Asking,
    reply: Arc<Mutex<Option<Reply>>>,
}

/// The longest a request to the service may take before it counts as unanswered.
#[cfg(not(target_arch = "wasm32"))]
const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// How often a waiting request asks whether anybody still wants its answer.
#[cfg(not(target_arch = "wasm32"))]
const LOOK_UP: std::time::Duration = std::time::Duration::from_millis(100);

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
                    // The courier holds the other handle, until its player asks for something else.
                    let answer = post(&url, &body, || Arc::strong_count(&slot) > 1);
                    *slot.lock().expect("service reply") = Some(answer);
                });
            if spawned.is_err() {
                *reply.lock().expect("service reply") = Some(Err(Unanswered::Unreachable));
            }
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            let answer = fetch(&url, &body).await.ok_or(Unanswered::Unreachable);
            *slot.lock().expect("service reply") = Some(answer);
        });
        Self { asking, reply }
    }

    /// The reply, once the request has finished.
    pub(in crate::game) fn poll(&self) -> Option<Reply> {
        self.reply.lock().expect("service reply").take()
    }
}

/// One HTTP/1.1 POST, as the service speaks it: plain to an `http` address, and
/// through TLS to an `https` one, whose certificate the system's trust settings
/// must accept (the operator's proxy in front of the service holds it).
#[cfg(not(target_arch = "wasm32"))]
fn post(url: &str, body: &str, wanted: impl Fn() -> bool) -> Reply {
    exchange(url, body, platform_trust, wanted)
}

/// The system's certificate checks, built once per process.
#[cfg(not(target_arch = "wasm32"))]
fn platform_trust() -> Option<Arc<rustls::ClientConfig>> {
    use rustls_platform_verifier::BuilderVerifierExt as _;
    static TRUST: std::sync::OnceLock<Option<Arc<rustls::ClientConfig>>> =
        std::sync::OnceLock::new();
    TRUST
        .get_or_init(|| {
            let config = rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .ok()?
            .with_platform_verifier()
            .ok()?
            .with_no_client_auth();
            Some(Arc::new(config))
        })
        .clone()
}

#[cfg(not(target_arch = "wasm32"))]
fn exchange(
    url: &str,
    body: &str,
    trust: impl FnOnce() -> Option<Arc<rustls::ClientConfig>>,
    wanted: impl Fn() -> bool,
) -> Reply {
    use std::io::Write as _;
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else {
        (
            false,
            url.strip_prefix("http://").ok_or(Unanswered::Unreachable)?,
        )
    };
    let (authority, path) = rest
        .find('/')
        .map_or((rest, "/"), |index| (&rest[..index], &rest[index..]));
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    let has_port = authority
        .rsplit_once(':')
        .is_some_and(|(before, _)| !authority.starts_with('[') || before.ends_with(']'));
    let address = if has_port {
        authority.to_owned()
    } else {
        format!("{authority}:{}", if secure { 443 } else { 80 })
    };
    let deadline = std::time::Instant::now() + WAIT;
    // Each address the name resolves to in turn: `localhost` is often `::1` first.
    let socket = std::net::ToSocketAddrs::to_socket_addrs(&address)
        .map_err(unreachable)?
        .find_map(|target| {
            let left = deadline.checked_duration_since(std::time::Instant::now())?;
            std::net::TcpStream::connect_timeout(&target, left).ok()
        })
        .ok_or(Unanswered::Unreachable)?;
    socket.set_write_timeout(Some(WAIT)).map_err(unreachable)?;
    socket.set_read_timeout(Some(WAIT)).map_err(unreachable)?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let bytes = if secure {
        let config = trust().ok_or(Unanswered::Untrusted)?;
        let name = rustls::pki_types::ServerName::try_from(host.to_owned())
            .map_err(|_| Unanswered::Unreachable)?;
        let connection =
            rustls::ClientConnection::new(config, name).map_err(|_| Unanswered::Unreachable)?;
        let mut stream = rustls::StreamOwned::new(connection, socket);
        stream
            .write_all(request.as_bytes())
            .map_err(|error| failure(&error))?;
        read_all(
            &mut stream,
            deadline,
            |stream, left| stream.sock.set_read_timeout(Some(left)),
            wanted,
        )?
    } else {
        let mut stream = socket;
        stream.write_all(request.as_bytes()).map_err(unreachable)?;
        read_all(
            &mut stream,
            deadline,
            |stream, left| stream.set_read_timeout(Some(left)),
            wanted,
        )?
    };
    let split = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or(Unanswered::Unreachable)?;
    let head = std::str::from_utf8(&bytes[..split]).map_err(unreachable)?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|status| status.parse::<u16>().ok())
        .ok_or(Unanswered::Unreachable)?;
    let mut body = bytes[split + 4..].to_vec();
    if let Some(length) = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    }) {
        if body.len() < length {
            return Err(Unanswered::Unreachable);
        }
        body.truncate(length);
    }
    Ok((status, body))
}

/// Any failure that is not a refused certificate.
#[cfg(not(target_arch = "wasm32"))]
fn unreachable<E>(_: E) -> Unanswered {
    Unanswered::Unreachable
}

/// Read the answer until the far end closes, within the request's time.
#[cfg(not(target_arch = "wasm32"))]
fn read_all<S: std::io::Read>(
    stream: &mut S,
    deadline: std::time::Instant,
    timeout: impl Fn(&mut S, std::time::Duration) -> std::io::Result<()>,
    wanted: impl Fn() -> bool,
) -> Result<Vec<u8>, Unanswered> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let left = deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|_| wanted())
            .ok_or(Unanswered::Unreachable)?
            .min(LOOK_UP);
        timeout(stream, left).map_err(|_| Unanswered::Unreachable)?;
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                bytes.extend_from_slice(&chunk[..read]);
                if bytes.len() as u64 > ANSWER_BYTES {
                    return Err(Unanswered::Unreachable);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                ) => {}
            // A proxy that closes without TLS's closing notice; the length check
            // still refuses an answer cut short.
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(bytes),
            Err(error) => return Err(failure(&error)),
        }
    }
}

/// A certificate the device refuses is its own failure; anything else is unreachable.
#[cfg(not(target_arch = "wasm32"))]
fn failure(error: &std::io::Error) -> Unanswered {
    match error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
    {
        Some(rustls::Error::InvalidCertificate(_)) => Unanswered::Untrusted,
        _ => Unanswered::Unreachable,
    }
}

/// The page's `fetch`. A refused preflight, a refused connection and a reply the page
/// may not read all come back as a failed request with nothing to read.
#[cfg(target_arch = "wasm32")]
async fn fetch(url: &str, body: &str) -> Option<(u16, Vec<u8>)> {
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
        sync::Arc,
    };

    use super::Unanswered;

    const ANSWER: &str = "{\"reason\":\"busy\"}";

    /// Answer one request on `stream` with the service's busy refusal, returning the request.
    fn answer(mut stream: impl std::io::Read + std::io::Write) -> String {
        let mut request = Vec::new();
        let mut chunk = [0; 1024];
        while !request.ends_with(b"}") {
            let read = stream.read(&mut chunk).expect("test service");
            assert_ne!(read, 0, "the request ended early");
            request.extend_from_slice(&chunk[..read]);
        }
        write!(
            stream,
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ANSWER}",
            ANSWER.len()
        )
        .expect("test service");
        stream.flush().expect("test service");
        String::from_utf8(request).expect("test service")
    }

    #[test]
    fn a_request_nobody_waits_for_ends_before_the_service_answers() {
        // It accepts, as a listener's queue does, and never says a word.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/create", silent.local_addr().unwrap());
        let started = std::time::Instant::now();
        assert_eq!(
            super::post(&url, "{}", || false),
            Err(Unanswered::Unreachable)
        );
        assert!(started.elapsed() < super::WAIT / 2);
    }

    #[test]
    fn a_post_reads_the_status_and_body_and_a_closed_port_reads_nothing() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || answer(listener.accept().unwrap().0));
        let reply = super::post(
            &format!("http://{address}/create"),
            "{\"rule_set\":\"x\"}",
            || true,
        );
        assert_eq!(reply, Ok((503, ANSWER.as_bytes().to_vec())));
        let request = server.join().unwrap();
        assert!(
            request.starts_with("POST /create HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(request.ends_with("{\"rule_set\":\"x\"}"), "{request}");
        assert_eq!(
            super::post(&format!("http://{address}/create"), "{}", || true),
            Err(Unanswered::Unreachable)
        );
    }

    /// A local `https` service under a certificate for `localhost`, signed by `issuer`.
    fn https_service(
        issuer: Option<(&rcgen::Issuer<'_, rcgen::KeyPair>, &rcgen::Certificate)>,
    ) -> (u16, std::thread::JoinHandle<Option<String>>) {
        let key = rcgen::KeyPair::generate().expect("test service");
        let params =
            rcgen::CertificateParams::new(vec!["localhost".to_owned()]).expect("test service");
        let chain = match issuer {
            Some((issuer, root)) => {
                let leaf = params.signed_by(&key, issuer).expect("test service");
                vec![leaf.der().clone(), root.der().clone()]
            }
            None => vec![
                params
                    .self_signed(&key)
                    .expect("test service")
                    .der()
                    .clone(),
            ],
        };
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .expect("test service")
        .with_no_client_auth()
        .with_single_cert(
            chain,
            rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
        )
        .expect("test service");
        let listener = TcpListener::bind("127.0.0.1:0").expect("test service");
        let port = listener.local_addr().expect("test service").port();
        let server = std::thread::spawn(move || {
            let (socket, _) = listener.accept().expect("test service");
            let connection = rustls::ServerConnection::new(Arc::new(config)).expect("test service");
            let mut stream = rustls::StreamOwned::new(connection, socket);
            // A client that refuses the certificate ends the handshake.
            let mut probe = [0; 1];
            if stream.read(&mut probe).is_err() {
                return None;
            }
            let mut request = String::from_utf8_lossy(&probe).into_owned();
            request.push_str(&answer(&mut stream));
            stream.conn.send_close_notify();
            stream.flush().ok();
            Some(request)
        });
        (port, server)
    }

    #[test]
    fn an_https_post_reads_the_answer_through_a_trusted_certificate() {
        let root_key = rcgen::KeyPair::generate().unwrap();
        let mut root_params = rcgen::CertificateParams::new(Vec::new()).unwrap();
        root_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        root_params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "Thrum courier test root");
        let root = root_params.self_signed(&root_key).unwrap();
        let issuer = rcgen::Issuer::new(root_params, root_key);
        let (port, server) = https_service(Some((&issuer, &root)));
        // The platform verifier with the test root added beside the system's.
        let verifier = rustls_platform_verifier::Verifier::new_with_extra_roots(
            [root.der().clone()],
            Arc::new(rustls::crypto::ring::default_provider()),
        )
        .unwrap();
        let trust = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
        let reply = super::exchange(
            &format!("https://localhost:{port}/create"),
            "{\"rule_set\":\"x\"}",
            || Some(Arc::new(trust)),
            || true,
        );
        assert_eq!(reply, Ok((503, ANSWER.as_bytes().to_vec())));
        let request = server.join().unwrap().expect("the service read a request");
        assert!(
            request.starts_with("POST /create HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(
            request.contains(&format!("Host: localhost:{port}\r\n")),
            "{request}"
        );
    }

    #[test]
    fn an_https_service_this_device_does_not_trust_reads_as_untrusted() {
        let (port, server) = https_service(None);
        let reply = super::post(&format!("https://localhost:{port}/create"), "{}", || true);
        assert_eq!(reply, Err(Unanswered::Untrusted));
        assert_eq!(server.join().unwrap(), None);
    }
}
