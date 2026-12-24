//! Framing over a real loopback socket.

use std::{
    io::{self, Write as _},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use serde::Deserialize;
use serde_json::Value;
use thrum_link::{Envelope, Link};

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "request", rename_all = "snake_case")]
enum Ask {
    Status,
    Step { ticks: u32 },
}

fn pair() -> io::Result<(TcpStream, Link)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let writer = TcpStream::connect(listener.local_addr()?)?;
    let (reader, _) = listener.accept()?;
    Ok((writer, Link::over(reader)?))
}

#[test]
fn a_malformed_request_is_answered_under_its_own_id() -> io::Result<()> {
    let (mut writer, mut link) = pair()?;
    for (request, id, reason) in [
        (r#"{"id":3,"request":"step"}"#, 3, "missing field `ticks`"),
        (
            r#"{"id":5,"request":"dance"}"#,
            5,
            "unknown variant `dance`",
        ),
    ] {
        // In one write, so that the link never wakes to half a line.
        writer.write_all(format!("{request}\n").as_bytes())?;
        link.wait_for_input(Duration::from_secs(1))?;
        assert!(link.receive::<Ask>().is_empty(), "{request}");
        let reply: Value = serde_json::from_str(&link.take_output())?;
        assert_eq!(reply["id"], id);
        assert_eq!(reply["error_code"], "invalid-request");
        assert!(reply["error"].as_str().unwrap().contains(reason), "{reply}");
    }
    writer.write_all(b"not json\n")?;
    link.wait_for_input(Duration::from_secs(1))?;
    assert!(link.receive::<Ask>().is_empty());
    let reply: Value = serde_json::from_str(&link.take_output())?;
    assert!(reply.get("id").is_none(), "{reply}");
    Ok(())
}

#[test]
fn waiting_leaves_framing_and_disconnect_to_receive() -> io::Result<()> {
    let (mut writer, mut link) = pair()?;
    link.wait_for_input(Duration::from_millis(1))?;
    assert!(link.receive::<Ask>().is_empty());
    writer.write_all(br#"{"id":7,"request":"st"#)?;
    link.wait_for_input(Duration::from_secs(1))?;
    assert!(link.receive::<Ask>().is_empty());
    writer.write_all(b"ep\",\"ticks\":60}\n")?;
    link.wait_for_input(Duration::from_secs(1))?;
    let requests = link.receive();
    assert!(
        matches!(
            requests[..],
            [Envelope {
                id: 7,
                request: Ask::Step { ticks: 60 }
            }]
        ),
        "{requests:?}"
    );
    assert!(!link.closed());
    drop(writer);
    link.wait_for_input(Duration::from_secs(1))?;
    assert!(link.receive::<Ask>().is_empty());
    assert!(link.closed());
    Ok(())
}

#[test]
fn a_page_carries_the_same_lines() {
    let mut link = Link::in_page();
    link.push_input("{\"id\":1,\"request\":\"status\"}\n");
    let requests = link.receive();
    assert!(matches!(
        requests[..],
        [Envelope {
            id: 1,
            request: Ask::Status
        }]
    ));
    link.send(&serde_json::json!({"id": 1}));
    assert_eq!(link.take_output(), "{\"id\":1}\n");
}

#[test]
fn an_address_off_this_machine_is_refused() {
    let refused = Link::open("192.0.2.1:9".parse().unwrap()).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
}
