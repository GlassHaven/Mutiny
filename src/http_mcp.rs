//! Authenticated streamable-HTTP MCP carrier, so a peer such as Haven can drive
//! the desktop terminal from another device, with optional symmetric
//! `initialize` tap-to-pair.
//!
//! Off by default: nothing listens unless a bind address is explicitly
//! configured. A wildcard bind is refused, because the listener is meant to sit
//! on a named WireGuard, Yggdrasil, or SSH-tunneled interface, not on every
//! interface.
//!
//! Authenticated requests present `Authorization: Bearer <token>`, verified via
//! SHA-256 constant-time lookup against the live `InboundPeerTable`. When
//! tap-to-pair is enabled (the default on `--http-bind`, disabled by
//! `--no-http-pair`), an unauthenticated `POST /mcp` whose JSON-RPC method is
//! `initialize` raises at most one inline operator prompt at a time (returning
//! HTTP `429 Too Many Requests` if a prompt is already open) and, only if
//! approved within 60 seconds, mints an `mty_...` token, persists only its
//! SHA-256 hash to `peers.json`, and returns `_meta["sh.mutiny/pairingToken"]`
//! in the `initialize` result. Any other unauthenticated request fails
//! immediately with `401 Unauthorized`.
//!
//! Requests are forwarded to a per-peer relay Unix socket, never the operator
//! socket. Each relay carrier pins its own consent mode (`ask`, `paired`, or
//! `observe-only`), so a network client can never be assigned `Operator`.
//!
//! Bounded slice: `POST /mcp` with a JSON response over `47` IPC verbs and `43`
//! MCP tools. SSE streaming, session management, and `DELETE` are not
//! implemented.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::crypto;
use crate::ipc::ConsentMode;
use crate::mcp::{McpBridge, negotiate_protocol_version};
use crate::mux;
use crate::peers::{InboundPeerTable, LiveInboundPeer, unix_now_secs};

pub const MAX_BODY_BYTES: usize = 1024 * 1024;
const MAX_PAIRING_BODY_BYTES: usize = 64 * 1024;
const MAX_HEADER_LINES: usize = 64;
const MAX_HEADER_LINE_BYTES: usize = 8 * 1024;
const MAX_TOTAL_HEADER_BYTES: usize = 64 * 1024;
const MAX_CONCURRENT_CONNS: usize = 32;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
pub const PAIRING_TIMEOUT: Duration = Duration::from_secs(60);

/// One statically configured HTTP peer (used by `HttpMcpConfig` / CLI launch).
#[derive(Debug, Clone)]
pub struct HttpPeer {
    /// Display and audit label the operator assigned. Not an identity: the
    /// identity is derived from the token by the carrier.
    pub label: String,
    pub token: String,
    pub socket: PathBuf,
}

#[derive(Debug, Clone)]
pub struct HttpMcpConfig {
    pub bind: SocketAddr,
    pub peers: Vec<HttpPeer>,
}

#[derive(Debug)]
pub enum PairingOutcome {
    Approved {
        peer_id: String,
        plaintext_token: String,
    },
    Denied,
}

#[derive(Debug)]
pub struct PairingRequest {
    pub client_name: String,
    pub protocol_version: Option<String>,
    pub remote_addr: SocketAddr,
    pub reply_tx: SyncSender<PairingOutcome>,
}

/// Parsed IPv4 or IPv6 CIDR prefix for source-address filtering on `--http-bind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpPrefix {
    V4 { net: u32, mask: u32 },
    V6 { net: u128, mask: u128 },
}

impl IpPrefix {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(String::from("IP/CIDR entry must not be empty"));
        }
        let (addr_part, prefix_opt) = match s.split_once('/') {
            Some((a, p)) => (a.trim(), Some(p.trim())),
            None => (s, None),
        };
        let addr_part = addr_part
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .unwrap_or(addr_part);
        let ip: IpAddr = addr_part
            .parse()
            .map_err(|_| format!("invalid IP address in allowlist entry {raw:?}"))?;
        match ip {
            IpAddr::V4(v4) => {
                let bits: u8 = match prefix_opt {
                    Some(p) => p
                        .parse()
                        .map_err(|_| format!("invalid IPv4 prefix length in {raw:?}"))?,
                    None => 32,
                };
                if bits > 32 {
                    return Err(format!("IPv4 prefix length /{bits} exceeds /32 in {raw:?}"));
                }
                let mask = if bits == 0 {
                    0
                } else {
                    u32::MAX << (32 - bits)
                };
                Ok(Self::V4 {
                    net: u32::from(v4) & mask,
                    mask,
                })
            }
            IpAddr::V6(v6) => {
                let bits: u8 = match prefix_opt {
                    Some(p) => p
                        .parse()
                        .map_err(|_| format!("invalid IPv6 prefix length in {raw:?}"))?,
                    None => 128,
                };
                if bits > 128 {
                    return Err(format!(
                        "IPv6 prefix length /{bits} exceeds /128 in {raw:?}"
                    ));
                }
                let mask = if bits == 0 {
                    0
                } else {
                    u128::MAX << (128 - bits)
                };
                Ok(Self::V6 {
                    net: u128::from(v6) & mask,
                    mask,
                })
            }
        }
    }

    pub fn contains(self, ip: IpAddr) -> bool {
        let canonical = match ip {
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => IpAddr::V4(v4),
                None => IpAddr::V6(v6),
            },
            v4 => v4,
        };
        match (self, canonical) {
            (Self::V4 { net, mask }, IpAddr::V4(v4)) => (u32::from(v4) & mask) == net,
            (Self::V6 { net, mask }, IpAddr::V6(v6)) => (u128::from(v6) & mask) == net,
            _ => false,
        }
    }
}

/// Optional inbound IP/CIDR allowlist. An empty allowlist allows any peer on the
/// bound interface; a non-empty allowlist requires at least one matching prefix.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpAllowlist {
    prefixes: Vec<IpPrefix>,
}

impl IpAllowlist {
    pub fn allow_all() -> Self {
        Self {
            prefixes: Vec::new(),
        }
    }

    pub fn deny_all() -> Self {
        // Deliberately unsatisfiable: IPv4-mapped and native addresses can never
        // match this prefix. Used when a configured filter is invalid.
        Self {
            prefixes: vec![IpPrefix::V4 { net: 1, mask: 0 }],
        }
    }

    pub fn parse_many<S: AsRef<str>>(items: &[S]) -> Result<Self, String> {
        if items.is_empty() {
            return Ok(Self::allow_all());
        }
        let mut prefixes = Vec::new();
        for item in items {
            let trimmed = item.as_ref().trim();
            if trimmed.is_empty() {
                return Err(String::from("allowlist entry must not be blank"));
            }
            prefixes.push(IpPrefix::parse(trimmed)?);
        }
        Ok(Self { prefixes })
    }

    pub fn is_empty(&self) -> bool {
        self.prefixes.is_empty()
    }

    pub fn allows(&self, ip: IpAddr) -> bool {
        if self.prefixes.is_empty() {
            return true;
        }
        self.prefixes.iter().any(|p| p.contains(ip))
    }
}

/// Hot-updatable inbound connection policy checked on `TcpListener::accept()`
/// before reading any HTTP bytes.
#[derive(Clone, Default)]
pub struct InboundAccessPolicy {
    allowlist: Arc<RwLock<IpAllowlist>>,
}

impl InboundAccessPolicy {
    pub fn new(allowlist: IpAllowlist) -> Self {
        Self {
            allowlist: Arc::new(RwLock::new(allowlist)),
        }
    }

    pub fn allow_all() -> Self {
        Self::new(IpAllowlist::allow_all())
    }

    pub fn set_allowlist(&self, allowlist: IpAllowlist) {
        if let Ok(mut guard) = self.allowlist.write() {
            *guard = allowlist;
        }
    }

    pub fn allows(&self, ip: IpAddr) -> bool {
        self.allowlist
            .read()
            .map(|list| list.allows(ip))
            .unwrap_or(false)
    }
}

#[derive(Debug)]
struct PairingGateState {
    enabled: bool,
    in_flight: bool,
}

/// Shared single-slot gate enforcing at most one pending tap-to-pair prompt at
/// a time across all HTTP connections, plus an atomic live operator lock toggle.
#[derive(Clone)]
pub struct PairingGate {
    state: Arc<Mutex<PairingGateState>>,
    tx: SyncSender<PairingRequest>,
}

enum PairingAcquire {
    Locked,
    Busy,
    Acquired(InFlightGuard),
}

impl PairingGate {
    pub fn is_enabled(&self) -> bool {
        self.state.lock().map(|s| s.enabled).unwrap_or(false)
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.enabled = enabled;
        }
    }

    fn try_acquire(&self) -> PairingAcquire {
        let Ok(mut s) = self.state.lock() else {
            return PairingAcquire::Locked;
        };
        if !s.enabled {
            return PairingAcquire::Locked;
        }
        if s.in_flight {
            return PairingAcquire::Busy;
        }
        s.in_flight = true;
        PairingAcquire::Acquired(InFlightGuard(Arc::clone(&self.state)))
    }
}

pub fn new_pairing_gate() -> (PairingGate, Receiver<PairingRequest>) {
    let (tx, rx) = mpsc::sync_channel(1);
    (
        PairingGate {
            state: Arc::new(Mutex::new(PairingGateState {
                enabled: true,
                in_flight: false,
            })),
            tx,
        },
        rx,
    )
}

struct InFlightGuard(Arc<Mutex<PairingGateState>>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if let Ok(mut s) = self.0.lock() {
            s.in_flight = false;
        }
    }
}

/// Refuses a wildcard bind. The listener must name an explicit interface.
pub fn validate_bind(addr: &SocketAddr) -> Result<(), String> {
    if addr.ip().is_unspecified() {
        return Err(format!(
            "refusing to bind {addr}: name an explicit interface address (for example a WireGuard IP), not a wildcard"
        ));
    }
    Ok(())
}

/// A random pairing token (`mty_` + base64url-no-pad) generated via
/// `libc::getrandom`.
pub fn generate_token() -> io::Result<String> {
    crypto::generate_pairing_token()
}

pub struct HttpHandle {
    pub local_addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl HttpHandle {
    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for HttpHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Parses `LABEL=TOKEN[:MODE]`. Without a MODE the peer inherits
/// `--agent-consent`, so existing invocations keep working.
pub fn parse_http_peer(
    raw: &str,
    default_mode: ConsentMode,
) -> Result<(String, String, ConsentMode), String> {
    let (label, rest) = raw
        .split_once('=')
        .ok_or_else(|| String::from("expected LABEL=TOKEN[:MODE]"))?;
    let label = label.trim();
    if label.is_empty() {
        return Err(String::from("label must not be empty"));
    }
    let (token, mode) = match rest.rsplit_once(':') {
        Some((head, suffix)) if !head.is_empty() => match ConsentMode::parse_peer_mode(suffix) {
            Ok(mode) => (head, mode),
            Err(err) if suffix.trim().eq_ignore_ascii_case("operator") => return Err(err),
            Err(_) => (rest, default_mode),
        },
        _ => (rest, default_mode),
    };
    if token.is_empty() {
        return Err(String::from("token must not be empty"));
    }
    Ok((label.to_owned(), token.to_owned(), mode))
}

pub fn mode_label(mode: ConsentMode) -> &'static str {
    match mode {
        ConsentMode::Operator => "operator",
        ConsentMode::Paired => "paired",
        ConsentMode::Ask => "ask",
        ConsentMode::ObserveOnly => "observe-only",
    }
}

/// Refuses an empty peer set, a blank token, or two peers sharing a label.
pub fn validate_peers(peers: &[HttpPeer]) -> Result<(), String> {
    if peers.is_empty() {
        return Err(String::from(
            "an HTTP MCP listener requires at least one paired peer token",
        ));
    }
    let mut labels = std::collections::BTreeSet::new();
    for peer in peers {
        if peer.token.trim().is_empty() {
            return Err(format!("peer {:?} has an empty token", peer.label));
        }
        if peer.label.trim().is_empty() {
            return Err(String::from("every HTTP peer needs a label"));
        }
        if !labels.insert(peer.label.as_str()) {
            return Err(format!("duplicate HTTP peer label {:?}", peer.label));
        }
    }
    Ok(())
}

/// Spawns an HTTP MCP listener from a fixed `HttpMcpConfig` with tap-to-pair
/// disabled (every token hashed into an `InboundPeerTable`).
pub fn spawn(cfg: HttpMcpConfig) -> io::Result<HttpHandle> {
    validate_bind(&cfg.bind).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    validate_peers(&cfg.peers).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut table = InboundPeerTable::new();
    let now = unix_now_secs();
    for (idx, peer) in cfg.peers.into_iter().enumerate() {
        table
            .insert(LiveInboundPeer {
                id: format!("cli-{idx}"),
                label: peer.label.clone(),
                client_name: peer.label,
                token_sha256: crypto::sha256(peer.token.as_bytes()),
                socket: peer.socket,
                consent_mode: ConsentMode::Paired,
                ephemeral: true,
                paired_at: now,
                last_seen_at: None,
            })
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    }
    spawn_pairable(cfg.bind, Arc::new(RwLock::new(table)), None)
}

/// Spawns an HTTP MCP listener backed by a hot-updatable `InboundPeerTable` and
/// an optional symmetric `initialize` tap-to-pair `PairingGate`.
pub fn spawn_pairable(
    bind: SocketAddr,
    peer_table: Arc<RwLock<InboundPeerTable>>,
    pairing: Option<PairingGate>,
) -> io::Result<HttpHandle> {
    spawn_pairable_with_policy(bind, peer_table, pairing, InboundAccessPolicy::allow_all())
}

/// Spawns an HTTP MCP listener with a hot-updatable source-IP/CIDR
/// [`InboundAccessPolicy`] checked on `accept()` before reading any HTTP bytes.
pub fn spawn_pairable_with_policy(
    bind: SocketAddr,
    peer_table: Arc<RwLock<InboundPeerTable>>,
    pairing: Option<PairingGate>,
    policy: InboundAccessPolicy,
) -> io::Result<HttpHandle> {
    validate_bind(&bind).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if pairing.is_none() && peer_table.read().unwrap().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "an HTTP MCP listener with tap-to-pair disabled requires at least one paired peer",
        ));
    }
    let listener = TcpListener::bind(bind)?;
    listener.set_nonblocking(true)?;
    let local_addr = listener.local_addr()?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&shutdown);
    let active_conns = Arc::new(AtomicUsize::new(0));

    let join = thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, remote_addr)) => {
                    if !policy.allows(remote_addr.ip()) {
                        drop(stream);
                        continue;
                    }
                    // Reserve a concurrency permit BEFORE spawning a worker thread so a
                    // pre-auth flood cannot exhaust threads or file descriptors.
                    if active_conns.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_CONNS {
                        active_conns.fetch_sub(1, Ordering::AcqRel);
                        drop(stream);
                        continue;
                    }
                    let table = Arc::clone(&peer_table);
                    let gate = pairing.clone();
                    let counter = Arc::clone(&active_conns);
                    if thread::Builder::new()
                        .name(String::from("mutiny-http-conn"))
                        .spawn(move || {
                            struct ConnPermit(Arc<AtomicUsize>);
                            impl Drop for ConnPermit {
                                fn drop(&mut self) {
                                    self.0.fetch_sub(1, Ordering::AcqRel);
                                }
                            }
                            let _permit = ConnPermit(counter);
                            let _ = handle_conn(stream, remote_addr, &table, gate.as_ref());
                        })
                        .is_err()
                    {
                        active_conns.fetch_sub(1, Ordering::AcqRel);
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::ConnectionReset
                    ) =>
                {
                    continue;
                }
                Err(err)
                    if matches!(err.raw_os_error(), Some(libc::EMFILE) | Some(libc::ENFILE)) =>
                {
                    // Transient FD exhaustion: back off briefly instead of permanently killing listener.
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => break,
            }
        }
    });

    Ok(HttpHandle {
        local_addr,
        shutdown,
        join: Some(join),
    })
}

fn respond(stream: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn respond_unpaired(stream: &mut TcpStream) -> io::Result<()> {
    respond(
        stream,
        401,
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32001,"message":"unpaired client: a valid pairing token is required"}}"#,
    )
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedRequestHead {
    method: String,
    path: String,
    content_length: usize,
    authorization: Option<String>,
}

fn read_bounded_line_raw<R: BufRead>(
    reader: &mut R,
    cap: usize,
) -> Result<Option<String>, (u16, &'static str)> {
    let mut raw = Vec::new();
    let n = reader
        .take((cap + 1) as u64)
        .read_until(b'\n', &mut raw)
        .map_err(|_| (400, r#"{"error":"read error"}"#))?;
    if n == 0 {
        return Ok(None);
    }
    if raw.len() > cap {
        return Err((431, r#"{"error":"header line too large"}"#));
    }
    let s = String::from_utf8(raw).map_err(|_| (400, r#"{"error":"non-utf8 header"}"#))?;
    Ok(Some(s))
}

fn parse_request_head<R: BufRead, F: FnMut() -> Result<(), (u16, &'static str)>>(
    reader: &mut R,
    mut refresh_deadline: F,
) -> Result<Option<ParsedRequestHead>, (u16, &'static str)> {
    refresh_deadline()?;
    let Some(request_line) = read_bounded_line_raw(reader, MAX_HEADER_LINE_BYTES)? else {
        return Ok(None);
    };
    let mut total_bytes = request_line.len();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let version = parts.next().unwrap_or_default();
    if method.is_empty() || path.is_empty() || !version.starts_with("HTTP/") {
        return Err((400, r#"{"error":"malformed HTTP request line"}"#));
    }

    let mut content_length: Option<usize> = None;
    let mut authorization: Option<String> = None;
    let mut saw_terminator = false;
    for _ in 0..MAX_HEADER_LINES {
        refresh_deadline()?;
        let Some(line) = read_bounded_line_raw(reader, MAX_HEADER_LINE_BYTES)? else {
            return Err((400, r#"{"error":"unexpected EOF in headers"}"#));
        };
        total_bytes = total_bytes.saturating_add(line.len());
        if total_bytes > MAX_TOTAL_HEADER_BYTES {
            return Err((431, r#"{"error":"headers too large"}"#));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            saw_terminator = true;
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err((400, r#"{"error":"malformed HTTP header"}"#));
        };
        let key_lc = key.trim().to_ascii_lowercase();
        let val = value.trim();
        match key_lc.as_str() {
            "transfer-encoding" => {
                return Err((501, r#"{"error":"Transfer-Encoding is not supported"}"#));
            }
            "content-length" => {
                if content_length.is_some() {
                    return Err((400, r#"{"error":"duplicate Content-Length header"}"#));
                }
                if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                    return Err((400, r#"{"error":"invalid Content-Length header"}"#));
                }
                let parsed = val
                    .parse::<usize>()
                    .map_err(|_| (413, r#"{"error":"request body too large"}"#))?;
                content_length = Some(parsed);
            }
            "authorization" => {
                if authorization.is_some() {
                    return Err((400, r#"{"error":"duplicate Authorization header"}"#));
                }
                authorization = Some(val.to_owned());
            }
            _ => {}
        }
    }
    if !saw_terminator {
        return Err((431, r#"{"error":"too many HTTP headers"}"#));
    }
    Ok(Some(ParsedRequestHead {
        method,
        path,
        content_length: content_length.unwrap_or(0),
        authorization,
    }))
}

fn handle_conn(
    mut stream: TcpStream,
    remote_addr: SocketAddr,
    peer_table: &RwLock<InboundPeerTable>,
    pairing: Option<&PairingGate>,
) -> io::Result<()> {
    let deadline = Instant::now() + IO_TIMEOUT;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let read_stream = stream.try_clone()?;
    let mut reader = BufReader::new(read_stream);

    let head = match parse_request_head(&mut reader, || {
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
            return Err((408, r#"{"error":"request header timeout"}"#));
        };
        if rem.is_zero() {
            return Err((408, r#"{"error":"request header timeout"}"#));
        }
        let _ = stream.set_read_timeout(Some(rem));
        Ok(())
    }) {
        Ok(Some(h)) => h,
        Ok(None) => return Ok(()),
        Err((status, body)) => return respond(&mut stream, status, body),
    };

    if head.method != "POST" || head.path != "/mcp" {
        return respond(
            &mut stream,
            404,
            r#"{"error":"only POST /mcp is served by this carrier"}"#,
        );
    }
    let content_length = head.content_length;
    let authorization = head.authorization;

    // Refresh socket read timeout to the remaining absolute deadline before reading body.
    let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
        return Ok(());
    };
    let _ = reader.get_ref().set_read_timeout(Some(rem));

    // If an Authorization header was sent, verify the Bearer token via SHA-256
    // constant-time lookup before reading any request body.
    if let Some(auth_val) = authorization.as_deref() {
        let presented = auth_val.strip_prefix("Bearer ").map(str::trim);
        let peer = presented.and_then(|tok| {
            peer_table
                .write()
                .ok()
                .and_then(|mut t| t.authenticate(tok, unix_now_secs()))
        });
        let Some(peer) = peer else {
            return respond_unpaired(&mut stream);
        };

        if content_length > MAX_BODY_BYTES {
            return respond(&mut stream, 413, r#"{"error":"request body too large"}"#);
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body)?;
        let text = String::from_utf8_lossy(&body);

        let mut bridge = McpBridge::new(peer.socket, ConsentMode::Paired, peer.label);
        return match bridge.handle_line(&text) {
            Some(reply) => respond(&mut stream, 200, &reply),
            None => respond(&mut stream, 202, ""),
        };
    }

    // Unauthenticated POST /mcp: only `initialize` can trigger tap-to-pair, and
    // only when `pairing` is present and unlocked.
    let Some(gate) = pairing else {
        return respond_unpaired(&mut stream);
    };
    if !gate.is_enabled() {
        return respond_unpaired(&mut stream);
    }
    if content_length > MAX_BODY_BYTES {
        return respond(&mut stream, 413, r#"{"error":"request body too large"}"#);
    }
    if content_length == 0 || content_length > MAX_PAIRING_BODY_BYTES {
        return respond_unpaired(&mut stream);
    }

    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body)?;
    let parsed: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return respond_unpaired(&mut stream),
    };
    if parsed.get("method").and_then(Value::as_str) != Some("initialize") {
        return respond_unpaired(&mut stream);
    }
    let Some(req_id) = parsed.get("id").filter(|id| !id.is_null()).cloned() else {
        return respond_unpaired(&mut stream);
    };

    let _guard = match gate.try_acquire() {
        PairingAcquire::Locked => return respond_unpaired(&mut stream),
        PairingAcquire::Busy => {
            let busy = json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {
                    "code": -32002,
                    "message": "pairing prompt already pending; wait for operator decision"
                }
            });
            return respond(&mut stream, 429, &busy.to_string());
        }
        PairingAcquire::Acquired(g) => g,
    };

    let params = parsed.get("params").cloned().unwrap_or_else(|| json!({}));
    let raw_client = params
        .get("clientInfo")
        .and_then(|ci| ci.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("mcp-peer");
    let clean_client = {
        let s = mux::sanitize_text(raw_client.trim(), 64);
        if s.is_empty() {
            String::from("mcp-peer")
        } else {
            s
        }
    };
    let requested_proto = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if gate
        .tx
        .try_send(PairingRequest {
            client_name: clean_client,
            protocol_version: requested_proto.clone(),
            remote_addr,
            reply_tx,
        })
        .is_err()
    {
        return respond_unpaired(&mut stream);
    }

    match reply_rx.recv_timeout(PAIRING_TIMEOUT) {
        Ok(PairingOutcome::Approved {
            peer_id,
            plaintext_token,
        }) => {
            let negotiated = negotiate_protocol_version(requested_proto.as_deref());
            let ok = json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {},
                        "resources": {}
                    },
                    "serverInfo": {
                        "name": "mutiny",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "_meta": {
                        "sh.mutiny/pairingToken": plaintext_token,
                        "sh.mutiny/peerId": peer_id
                    }
                }
            });
            respond(&mut stream, 200, &ok.to_string())
        }
        Ok(PairingOutcome::Denied) | Err(_) => respond_unpaired(&mut stream),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_binds_are_refused_and_named_addresses_allowed() {
        for wildcard in ["0.0.0.0:8730", "[::]:8730"] {
            let addr: SocketAddr = wildcard.parse().unwrap();
            assert!(validate_bind(&addr).is_err(), "{wildcard} must be refused");
        }
        for named in ["127.0.0.1:8730", "100.64.0.5:8730", "[fd00::5]:8730"] {
            let addr: SocketAddr = named.parse().unwrap();
            assert!(validate_bind(&addr).is_ok(), "{named} must be allowed");
        }
    }

    #[test]
    fn generated_tokens_are_long_random_and_distinct() {
        let a = generate_token().expect("token");
        let b = generate_token().expect("token");
        assert!(a.starts_with("mty_"));
        assert_eq!(a.len(), 47, "mty_ + 43 chars base64url");
        assert_ne!(a, b);
    }

    fn peer(label: &str, token: &str) -> HttpPeer {
        HttpPeer {
            label: label.to_owned(),
            token: token.to_owned(),
            socket: PathBuf::from(format!("/nonexistent-{label}.sock")),
        }
    }

    #[test]
    fn spawn_requires_a_peer_and_refuses_wildcards() {
        let addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let err = spawn(HttpMcpConfig {
            bind: addr,
            peers: vec![],
        })
        .err()
        .expect("no peers must be refused");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);

        let err = spawn(HttpMcpConfig {
            bind: addr,
            peers: vec![peer("phone", "")],
        })
        .err()
        .expect("empty token must be refused");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);

        let err = spawn(HttpMcpConfig {
            bind: "0.0.0.0:0".parse().unwrap(),
            peers: vec![peer("phone", "t")],
        })
        .err()
        .expect("wildcard must be refused");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn duplicate_peer_labels_are_refused() {
        assert!(validate_peers(&[peer("phone", "a"), peer("laptop", "b")]).is_ok());
        let err = validate_peers(&[peer("phone", "a"), peer("phone", "b")])
            .expect_err("duplicate labels must be refused");
        assert!(err.contains("duplicate"), "{err}");
        assert!(validate_peers(&[peer("", "a")]).is_err());
    }

    #[test]
    fn peer_mode_syntax_defaults_inherits_and_refuses_operator() {
        let (label, token, mode) = parse_http_peer("phone=abc123", ConsentMode::Ask).unwrap();
        assert_eq!((label.as_str(), token.as_str()), ("phone", "abc123"));
        assert_eq!(mode, ConsentMode::Ask);

        for (text, expected) in [
            ("ask", ConsentMode::Ask),
            ("paired", ConsentMode::Paired),
            ("observe-only", ConsentMode::ObserveOnly),
        ] {
            let (_, _, mode) =
                parse_http_peer(&format!("phone=abc123:{text}"), ConsentMode::Ask).unwrap();
            assert_eq!(mode, expected, "{text}");
        }

        let err = parse_http_peer("phone=abc123:operator", ConsentMode::Ask).unwrap_err();
        assert!(err.contains("operator"), "{err}");
        assert!(ConsentMode::parse_peer_mode("operator").is_err());
        assert!(ConsentMode::parse_peer_mode("nonsense").is_err());

        let (_, token, mode) = parse_http_peer("phone=abc:123", ConsentMode::ObserveOnly).unwrap();
        assert_eq!(token, "abc:123");
        assert_eq!(mode, ConsentMode::ObserveOnly);

        assert!(parse_http_peer("no-equals", ConsentMode::Ask).is_err());
        assert!(parse_http_peer("=abc", ConsentMode::Ask).is_err());
        assert!(parse_http_peer("phone=", ConsentMode::Ask).is_err());
    }

    #[test]
    fn each_token_selects_its_own_peer_and_nothing_else_does() {
        let mut table = InboundPeerTable::new();
        for (id, label, tok) in [("1", "phone", "token-aaa"), ("2", "laptop", "token-bbb")] {
            table
                .insert(LiveInboundPeer {
                    id: id.to_owned(),
                    label: label.to_owned(),
                    client_name: label.to_owned(),
                    token_sha256: crypto::sha256(tok.as_bytes()),
                    socket: PathBuf::from(format!("/nonexistent-{label}.sock")),
                    consent_mode: ConsentMode::Ask,
                    ephemeral: true,
                    paired_at: 1,
                    last_seen_at: None,
                })
                .unwrap();
        }
        assert_eq!(table.authenticate("token-aaa", 2).unwrap().label, "phone");
        assert_eq!(table.authenticate("token-bbb", 2).unwrap().label, "laptop");
        assert!(table.authenticate("token-ccc", 2).is_none());
        assert!(table.authenticate("token-aa", 2).is_none());
    }

    #[test]
    fn ip_allowlist_parses_v4_v6_cidr_and_mapped_addresses() {
        let list =
            IpAllowlist::parse_many(&["100.64.0.0/10", "10.77.0.5", "200::/7", "fd00:1234::/32"])
                .expect("valid allowlist");
        assert!(list.allows("100.101.2.3".parse().unwrap()));
        assert!(!list.allows("100.128.0.1".parse().unwrap()));
        assert!(list.allows("10.77.0.5".parse().unwrap()));
        assert!(!list.allows("10.77.0.6".parse().unwrap()));
        assert!(list.allows("::ffff:10.77.0.5".parse().unwrap()));
        assert!(list.allows("201:db8::1".parse().unwrap()));
        assert!(!list.allows("2001:db8::1".parse().unwrap()));
        assert!(list.allows("fd00:1234::99".parse().unwrap()));
        assert!(!list.allows("fd00:5678::1".parse().unwrap()));

        assert!(IpAllowlist::parse_many(&["10.0.0.1/33"]).is_err());
        assert!(IpAllowlist::parse_many(&["200::1/129"]).is_err());
        assert!(IpAllowlist::parse_many(&["not-an-ip"]).is_err());
    }

    #[test]
    fn inbound_policy_blocks_disallowed_source_ip_before_http_and_locks_new_pairings() {
        let mut table = InboundPeerTable::new();
        table
            .insert(LiveInboundPeer {
                id: String::from("p1"),
                label: String::from("phone"),
                client_name: String::from("haven"),
                token_sha256: crypto::sha256(b"mty_secret_ok"),
                socket: PathBuf::from("/nonexistent-policy-test.sock"),
                consent_mode: ConsentMode::Ask,
                ephemeral: true,
                paired_at: 1,
                last_seen_at: None,
            })
            .unwrap();
        let table = Arc::new(RwLock::new(table));
        let (gate, rx) = new_pairing_gate();
        let policy = InboundAccessPolicy::new(IpAllowlist::parse_many(&["100.64.0.0/10"]).unwrap());

        let mut handle = spawn_pairable_with_policy(
            "127.0.0.1:0".parse().unwrap(),
            Arc::clone(&table),
            Some(gate.clone()),
            policy.clone(),
        )
        .expect("spawn with policy");

        // 127.0.0.1 is NOT in 100.64.0.0/10 -> dropped before HTTP response!
        {
            let mut s = TcpStream::connect(handle.local_addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let _ = s
                .write_all(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n{}");
            let mut resp = String::new();
            let n = s.read_to_string(&mut resp).unwrap_or(0);
            assert_eq!(
                n, 0,
                "disallowed IP must be closed without HTTP reply, got: {resp:?}"
            );
        }

        // Hot-update allowlist to permit 127.0.0.0/8, then lock new pairings!
        policy.set_allowlist(IpAllowlist::parse_many(&["127.0.0.0/8"]).unwrap());
        gate.set_enabled(false);
        assert!(!gate.is_enabled());

        // Unauthenticated initialize must return 401 immediately without queueing PairingRequest.
        {
            let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
            let mut s = TcpStream::connect(handle.local_addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            write!(
                s,
                "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                handle.local_addr,
                init.len(),
                init
            )
            .unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            assert!(
                resp.starts_with("HTTP/1.1 401"),
                "locked pairing gate must return 401, got: {resp}"
            );
            assert!(
                rx.try_recv().is_err(),
                "no pairing prompt should be queued while locked"
            );
        }

        // Re-enable pairing gate -> unauthenticated initialize reaches rx!
        gate.set_enabled(true);
        let addr = handle.local_addr;
        let client = thread::spawn(move || {
            let init = r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"haven"}}}"#;
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(
                s,
                "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init}",
                init.len(),
            )
            .unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            resp
        });
        let req = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("pairing request queued");
        assert_eq!(req.client_name, "haven");
        req.reply_tx
            .send(PairingOutcome::Approved {
                peer_id: String::from("peer-new"),
                plaintext_token: String::from("mty_new_tok"),
            })
            .unwrap();
        let resp = client.join().unwrap();
        assert!(
            resp.starts_with("HTTP/1.1 200"),
            "unlocked gate should approve: {resp}"
        );

        handle.stop();
    }

    #[test]
    fn blank_only_allowlist_must_fail_closed_and_strict_framing_rejects_malformed_requests() {
        assert!(IpAllowlist::parse_many(&[" ", "\t"]).is_err());
        assert!(IpAllowlist::parse_many(&["10.0.0.0/8", " "]).is_err());

        let parse = |raw: &[u8]| {
            let mut r = BufReader::new(raw);
            parse_request_head(&mut r, || Ok(()))
        };
        // Non-numeric Content-Length -> 400 (never silently 0).
        assert_eq!(
            parse(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: nope\r\n\r\n")
                .unwrap_err()
                .0,
            400
        );
        // Duplicate Content-Length -> 400.
        assert_eq!(
            parse(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\n")
                .unwrap_err()
                .0,
            400
        );
        // Transfer-Encoding -> 501.
        assert_eq!(
            parse(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\n\r\n")
                .unwrap_err()
                .0,
            501
        );
        // 65 headers without blank terminator -> 431.
        let mut too_many = String::from("POST /mcp HTTP/1.1\r\n");
        for i in 0..65 {
            too_many.push_str(&format!("X-H-{i}: v\r\n"));
        }
        too_many.push_str("\r\n");
        assert_eq!(parse(too_many.as_bytes()).unwrap_err().0, 431);
        // Over-cap single header line -> 431.
        let huge = format!("POST /mcp HTTP/1.1\r\nX-Pad: {}\r\n\r\n", "a".repeat(9000));
        assert_eq!(parse(huge.as_bytes()).unwrap_err().0, 431);
    }
}
