use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{CloudConfig, Reservation};

const WAIT: Duration = Duration::from_millis(250);
const RESPONSE_LIMIT: usize = 64 * 1024;

// This transport speaks to the WP7 local endpoints only. No DNS, redirects,
// service credentials, or public network route exist in this adapter.
pub(super) fn request<T: for<'a> Deserialize<'a>>(
    endpoint: SocketAddr,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> io::Result<Option<T>> {
    let stage = |step, error| io::Error::other(format!("{method} {step}: {error}"));
    let bad = || io::Error::other("invalid local launcher response");
    let deadline = Instant::now() + WAIT;
    let mut socket =
        TcpStream::connect_timeout(&endpoint, WAIT).map_err(|error| stage("connect", error))?;
    socket
        .set_write_timeout(Some(WAIT))
        .map_err(|error| stage("write timeout", error))?;
    let body = body.map_or_else(String::new, |value| value.to_string());
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {endpoint}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    socket
        .write_all(request.as_bytes())
        .map_err(|error| stage("write", error))?;
    let mut bytes = Vec::new();
    let mut block = [0; 4096];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        socket
            .set_read_timeout(Some(remaining))
            .map_err(|error| stage("read timeout", error))?;
        let read = socket
            .read(&mut block)
            .map_err(|error| stage("read", error))?;
        if read == 0 {
            break;
        }
        if bytes.len() + read > RESPONSE_LIMIT {
            return Err(bad());
        }
        bytes.extend_from_slice(&block[..read]);
    }
    let head_end = bytes
        .windows(4)
        .position(|s| s == b"\r\n\r\n")
        .ok_or_else(bad)?;
    let head = std::str::from_utf8(&bytes[..head_end]).map_err(io::Error::other)?;
    let data = &bytes[head_end + 4..];
    let mut lines = head.split("\r\n");
    let mut status = lines.next().ok_or_else(bad)?.split_ascii_whitespace();
    if !matches!(status.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
        return Err(bad());
    }
    let code = status.next().ok_or_else(bad)?;
    let mut lengths = lines.filter_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case("content-length")
            .then_some(value.trim())
    });
    if lengths.next().and_then(|s| s.parse().ok()) != Some(data.len()) || lengths.next().is_some() {
        return Err(bad());
    }
    match code {
        "200" => serde_json::from_slice(data)
            .map(Some)
            .map_err(io::Error::other),
        "404" => Ok(None),
        _ => Err(io::Error::other(format!("local launcher HTTP {code}"))),
    }
}

pub(super) fn segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Deserialize)]
pub(super) struct Operation {
    pub name: String,
    pub status: OperationStatus,
    pub error: Option<Value>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub(super) enum OperationStatus {
    Pending,
    Running,
    Done,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Instance {
    pub id: String,
    pub status: String,
    #[serde(default)]
    network_interfaces: Vec<NetworkInterface>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NetworkInterface {
    #[serde(default)]
    access_configs: Vec<AccessConfig>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccessConfig {
    #[serde(rename = "natIP")]
    nat_ip: Option<std::net::IpAddr>,
}

impl Instance {
    pub(super) fn address(&self, port: u16) -> Option<SocketAddr> {
        self.network_interfaces
            .iter()
            .flat_map(|nic| &nic.access_configs)
            .filter_map(|config| config.nat_ip)
            .find(std::net::IpAddr::is_loopback)
            .map(|ip| SocketAddr::new(ip, port))
    }
}

impl CloudConfig {
    fn zonal(&self, launch: &Reservation) -> String {
        format!(
            "/compute/v1/projects/{}/zones/{}",
            self.project, launch.zone
        )
    }

    pub(super) fn insert(&self, launch: &Reservation) -> io::Result<Option<Operation>> {
        let base = self.zonal(launch);
        let zone = &launch.zone;
        request(
            self.compute,
            "POST",
            &format!("{base}/instances?requestId={}", launch.insert_id),
            Some(json!({
                "name": launch.name,
                "machineType": format!("zones/{zone}/machineTypes/e2-small"),
                "disks": [{
                    "boot": true, "autoDelete": true,
                    "initializeParams": {"sourceImage": format!("projects/{}/global/images/thrum-fixture", self.project)}
                }],
                "networkInterfaces": [{
                    "network": "global/networks/default",
                    "accessConfigs": [{"name": "External NAT", "type": "ONE_TO_ONE_NAT"}]
                }],
                "metadata": {"items": [
                    {"key": "thrum-host-bind", "value": launch.bind.to_string()},
                    {"key": "thrum-host-empty-seconds", "value": launch.empty_seconds.to_string()},
                    {"key": "thrum-host-longest-seconds", "value": launch.longest_seconds.to_string()},
                    {"key": "thrum-host-stop-ms", "value": launch.stop_ms.to_string()}
                ]}
            })),
        )
    }

    pub(super) fn operation(
        &self,
        launch: &Reservation,
        name: &str,
    ) -> io::Result<Option<Operation>> {
        request(
            self.compute,
            "GET",
            &format!("{}/operations/{name}", self.zonal(launch)),
            None,
        )
    }

    pub(super) fn instance(&self, launch: &Reservation) -> io::Result<Option<Instance>> {
        request(
            self.compute,
            "GET",
            &format!("{}/instances/{}", self.zonal(launch), launch.name),
            None,
        )
    }

    pub(super) fn delete(
        &self,
        launch: &Reservation,
        request_id: &str,
    ) -> io::Result<Option<Operation>> {
        request(
            self.compute,
            "DELETE",
            &format!(
                "{}/instances/{}?requestId={request_id}",
                self.zonal(launch),
                launch.name
            ),
            None,
        )
    }
}
