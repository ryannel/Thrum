use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    ops::RangeInclusive,
    path::PathBuf,
    time::Duration,
};

/// Network allowed to supply a client's forwarding header.
#[derive(Clone, Copy, Debug)]
pub struct ProxyNetwork {
    address: IpAddr,
    bits: u32,
}

impl std::str::FromStr for ProxyNetwork {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, ConfigError> {
        let (address, prefix) = value
            .split_once('/')
            .map_or((value, None), |(a, b)| (a, Some(b)));
        let address: IpAddr = address
            .parse()
            .map_err(|_| ConfigError("invalid proxy address"))?;
        let width = if address.is_ipv4() { 32 } else { 128 };
        let bits = prefix
            .map_or(Ok(width), str::parse)
            .map_err(|_| ConfigError("invalid proxy prefix"))?;
        if bits > width {
            return Err(ConfigError("invalid proxy prefix"));
        }
        Ok(Self { address, bits })
    }
}

impl ProxyNetwork {
    pub(crate) fn contains(self, address: IpAddr) -> bool {
        match (self.address, address) {
            (IpAddr::V4(a), IpAddr::V4(b)) => {
                (u32::from(a) ^ u32::from(b)).leading_zeros() >= self.bits
            }
            (IpAddr::V6(a), IpAddr::V6(b)) => {
                (u128::from(a) ^ u128::from(b)).leading_zeros() >= self.bits
            }
            _ => false,
        }
    }
}

/// Invalid match service configuration.
#[derive(Debug)]
pub struct ConfigError(pub(crate) &'static str);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Operator settings for the match service.
#[derive(Clone, Debug)]
pub struct Config {
    /// Use the loopback Google Cloud launcher instead of local child processes.
    pub google_cloud: Option<crate::CloudConfig>,
    /// The HTTP listening socket.
    pub listen: SocketAddr,
    /// The IP address to bind each host to.
    pub bind_ip: IpAddr,
    /// The IP address clients use to reach their host.
    pub public_ip: IpAddr,
    /// The port range for host UDP sockets, inclusive.
    pub ports: RangeInclusive<u16>,
    /// Program implementing the launch contract.
    pub host: PathBuf,
    /// Fixed arguments to the host program.
    pub host_args: Vec<std::ffi::OsString>,
    /// Maximum host processes and externally occupied ports.
    pub matches: usize,
    /// Creates allowed per client per minute.
    pub creates_per_minute: usize,
    /// Wrong-code answers allowed per client per minute.
    pub misses_per_minute: usize,
    /// Maximum combined bytes of the request head and body.
    pub request_bytes: usize,
    /// How long the whole request may take to arrive.
    pub request_wait: Duration,
    /// Global unfinished-request limit.
    pub unfinished: usize,
    /// Unfinished-request limit per client address.
    pub unfinished_per_ip: usize,
    /// Host empty time.
    pub empty: Duration,
    /// Maximum time the host may run after reporting.
    pub longest: Duration,
    /// How long a host may take to report.
    pub report_wait: Duration,
    /// How long a host may stay after its input is closed.
    pub stop_wait: Duration,
    /// Whether to forward host output after the report.
    pub host_logs: bool,
    /// Whether to log unfinished-request counts for diagnosis.
    pub request_logs: bool,
    /// Exact permitted browser origins.
    pub origins: Vec<String>,
    /// Trusted forwarding networks.
    pub proxies: Vec<ProxyNetwork>,
    /// Field the trusted proxy appends its client's IP address to.
    pub proxy_header: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            google_cloud: None,
            listen: SocketAddr::from((Ipv4Addr::LOCALHOST, 8080)),
            bind_ip: Ipv4Addr::LOCALHOST.into(),
            public_ip: Ipv4Addr::LOCALHOST.into(),
            ports: 47000..=47031,
            host: "host/host".into(),
            host_args: Vec::new(),
            matches: 8,
            creates_per_minute: 3,
            misses_per_minute: 10,
            request_bytes: 4096,
            request_wait: Duration::from_secs(3),
            unfinished: 64,
            unfinished_per_ip: 8,
            empty: Duration::from_secs(60),
            longest: Duration::from_secs(14_400),
            report_wait: Duration::from_secs(3),
            stop_wait: Duration::from_secs(6),
            host_logs: true,
            request_logs: false,
            origins: Vec::new(),
            proxies: Vec::new(),
            proxy_header: None,
        }
    }
}

impl Config {
    /// Check that the operator settings form a usable configuration.
    ///
    /// # Errors
    /// The bounds, addresses, or proxy settings contradict the service contract.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if let Some(cloud) = &self.google_cloud {
            cloud.validate()?;
        }
        if self.proxy_header.is_some() == self.proxies.is_empty() {
            return Err(ConfigError(
                "a proxy header and trusted proxy addresses must be configured together",
            ));
        }
        if self
            .proxy_header
            .as_ref()
            .is_some_and(|s| !crate::http::field_name(s))
            || self
                .origins
                .iter()
                .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err(ConfigError("invalid proxy header or origin"));
        }
        if self.ports.is_empty()
            || *self.ports.start() == 0
            || self.public_ip.is_unspecified()
            || self.matches == 0
            || self.creates_per_minute == 0
            || self.misses_per_minute == 0
            || self.request_bytes == 0
            || self.unfinished_per_ip == 0
            || self.unfinished_per_ip >= self.unfinished
            || [
                self.request_wait,
                self.report_wait,
                self.stop_wait,
                self.empty,
                self.longest,
            ]
            .iter()
            .any(|span| span.is_zero() || span.as_secs() > 365 * 86_400)
            || self.empty.as_secs() == 0
            || self.longest.as_secs() == 0
        {
            return Err(ConfigError("invalid match service limit or address"));
        }
        Ok(())
    }
}
