//! In-app DPI bypass: zapret-style desynchronization of the TLS handshake.
//!
//! DPI middleboxes identify YouTube by inspecting the TLS ClientHello —
//! especially the SNI hostname — in the first packet(s) of a connection.
//! This module desynchronizes the first write of each new TLS connection so
//! the DPI can't match it, in the spirit of zapret2's strategies:
//!
//! * `split` — send the ClientHello as two TCP segments, so the SNI (deep
//!   inside the ClientHello) doesn't fit in the first packet, like zapret's
//!   split / multisplit.
//! * `case` — randomize the letter case of the SNI hostname, like zapret's
//!   http_domcase. SNI matching is case-insensitive, so servers don't care.
//! * `split_case` — both.
//! * `split_sni` — split inside the SNI hostname string itself, so neither
//!   TCP segment contains the full SNI hostname.
//! * `split_sni_case` — SNI-position split plus SNI case randomization.
//!
//! SNI case seed contract (global, process-wide, all threads):
//! * [`set_case_seed`]`(0)` (the default) selects **automatic** mode: every new
//!   `ClientConnection` built by a [`Tls13Connector`] with `mask_case = true`
//!   picks a fresh nonzero seed, so each physical TLS connection gets an
//!   independent SNI case pattern on any thread without caller action.
//! * [`set_case_seed`]`(n)` with `n != 0` pins that exact seed for all
//!   connections (for reproducible tests/comparisons) until `set_case_seed(0)`
//!   is called. [`next_case_seed`] returns a fresh nonzero value for callers
//!   that still want explicit per-attempt seeds.
//!
//! `case` randomizes the case of the SNI hostname that [`Tls13Connector`]
//! sets on each ClientHello, rather than editing the ClientHello's bytes:
//! TLS 1.3 derives its keys from a transcript that includes the ClientHello,
//! so editing the SNI after rustls hashed it would desynchronize the keys and
//! break the handshake. Setting a differently-cased ServerName before rustls
//! builds the ClientHello keeps the transcript and the wire identical while
//! still giving the DPI a differently-cased SNI. Masking in the connector (not
//! by rewriting the request URI) also covers connections opened for redirect
//! hops, which reuse neither the original URI nor any request middleware.
//!
//! `split` plugs into ureq as a connector between `TcpConnector` and the TLS
//! connector (see `crate::api::http`), covering all of the app's HTTPS traffic
//! — API calls and the stream proxy's upstream — without root, NFQUEUE or a
//! separate service. Only the first write of a connection is touched, and only
//! when it starts with a TLS record (`0x16 0x03`), so reused pooled connections
//! and plain HTTP pass through unchanged.
//!
//! The DPI chain also uses [`Tls13Connector`] instead of ureq's
//! `RustlsConnector`: the ISP middlebox drops ClientHellos that offer TLS 1.2
//! (as protocol version or cipher suite) to the googlevideo segment cluster,
//! while a pure TLS 1.3 ClientHello passes — see the connector's docs.
//! The middlebox additionally drops ClientHellos whose key share lacks the
//! post-quantum group, so [`Tls13Connector`]'s provider leads with the
//! composite X25519MLKEM768 group (see [`X25519_MLKEM768`]).

use std::fmt;
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ml_kem::kem::{Decapsulate, KeyExport, Kem};
use ml_kem::{Ciphertext, MlKem768};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::ClientSessionStore;
use rustls::crypto::{ActiveKeyExchange, CryptoProvider, SharedSecret, SupportedKxGroup};
use rustls::ffdhe_groups::FfdheGroup;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::version::TLS13;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as RustlsError, NamedGroup,
    PeerMisbehaved, ProtocolVersion, RootCertStore, SignatureScheme, StreamOwned,
};
use ureq::Error;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport,
    TransportAdapter,
};

/// Which desynchronization to apply to a connection's first TLS write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DpiStrategy {
    /// Split the ClientHello into two segments (SNI misses the first packet).
    Split,
    /// Randomize the case of the SNI hostname.
    #[default]
    Case,
    /// Split plus SNI case randomization.
    SplitCase,
    /// Split inside the SNI hostname string (no case masking).
    SplitSni,
    /// Split inside the SNI hostname string plus SNI case randomization.
    SplitSniCase,
}

impl DpiStrategy {
    /// Parse a stored strategy name; `None` for unknown names.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "split" => Some(DpiStrategy::Split),
            "case" => Some(DpiStrategy::Case),
            "split_case" => Some(DpiStrategy::SplitCase),
            "split_sni" => Some(DpiStrategy::SplitSni),
            "split_sni_case" => Some(DpiStrategy::SplitSniCase),
            _ => None,
        }
    }

    pub(crate) fn splits(self) -> bool {
        matches!(
            self,
            DpiStrategy::Split
                | DpiStrategy::SplitCase
                | DpiStrategy::SplitSni
                | DpiStrategy::SplitSniCase
        )
    }

    pub(crate) fn splits_at_sni(self) -> bool {
        matches!(self, DpiStrategy::SplitSni | DpiStrategy::SplitSniCase)
    }

    pub(crate) fn masks_case(self) -> bool {
        matches!(
            self,
            DpiStrategy::Case | DpiStrategy::SplitCase | DpiStrategy::SplitSniCase
        )
    }
}

/// The strategy direct connections should use, or `None` when the bypass is
/// off or a proxy is set (the proxy decides the route itself).
pub fn strategy_for(settings: &crate::store::Settings) -> Option<DpiStrategy> {
    if !settings.dpi_bypass || !settings.proxy.trim().is_empty() {
        return None;
    }
    Some(DpiStrategy::from_name(&settings.dpi_strategy).unwrap_or_default())
}

// Global SNI case seed for all threads. `0` (default) means automatic mode:
// each new ClientConnection picks a fresh nonzero seed (see module docs).
// A nonzero value pins the case pattern for every connection until reset.
static CASE_SEED: AtomicU64 = AtomicU64::new(0);

/// Set the global SNI case seed for all threads. `0` enables automatic
/// per-connection randomization (the default); a nonzero seed pins that exact
/// pattern for all connections until `set_case_seed(0)` is called.
pub fn set_case_seed(seed: u64) {
    CASE_SEED.store(seed, Ordering::Relaxed);
}

/// A fresh nonzero seed for varying the case pattern between retries.
pub fn next_case_seed() -> u64 {
    rand() | 1
}

/// The hash the case mask uses for a host given an explicit seed (`0` selects
/// the un-mixed per-host hash).
fn case_hash(host: &str, seed: u64) -> u64 {
    let base = fnv1a(host.as_bytes());
    if seed == 0 {
        base
    } else {
        base.wrapping_mul(seed).rotate_left(17) ^ seed
    }
}

/// Randomize the case of the ASCII letters in `host` for the current global
/// seed configuration. Empty strings and IP literals are left unchanged so
/// `ServerName` construction stays valid.
#[cfg(test)]
fn mask_host_case(host: &str) -> String {
    mask_host_case_with_seed(host, CASE_SEED.load(Ordering::Relaxed))
}

/// Case-mask `host` with an explicit seed. At least one letter is uppercased
/// for DNS names, so an all-lowercase host never maps to itself.
fn mask_host_case_with_seed(host: &str, seed: u64) -> String {
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
        return host.to_owned();
    }
    let h = case_hash(host, seed);
    let mut out = String::with_capacity(host.len());
    let mut upper = 0usize;
    for (i, c) in host.char_indices() {
        if c.is_ascii_alphabetic() {
            // Per-letter splitmix64 finalizer: mixing each index independently
            // (rather than popcount of a rotated hash, whose parity does not
            // change with rotation) gives each seed a genuinely independent
            // per-letter case pattern.
            let mut x = h ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            x ^= x >> 30;
            x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x ^= x >> 27;
            x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^= x >> 31;
            let flip = x & 1 == 0;
            let nc = if flip { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() };
            if nc.is_ascii_uppercase() {
                upper += 1;
            }
            out.push(nc);
        } else {
            out.push(c);
        }
    }
    if upper == 0 {
        // Force the first letter uppercase so the result differs from the
        // all-lowercase input the DPI matches on.
        if let Some(pos) = out.bytes().position(|b| b.is_ascii_alphabetic()) {
            let ch = out[pos..].chars().next().unwrap();
            out.replace_range(pos..pos + ch.len_utf8(), &ch.to_ascii_uppercase().to_string());
        }
    }
    out
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// A connector wrapping the TCP transport in handshake desynchronization.
///
/// Sits between `TcpConnector` and the TLS connector (`Tls13Connector`) in a
/// connector chain; it only marks connections that will carry TLS.
#[derive(Debug)]
pub struct DpiConnector {
    strategy: DpiStrategy,
}

impl DpiConnector {
    pub const fn new(strategy: DpiStrategy) -> Self {
        Self { strategy }
    }
}

impl<In: Transport> Connector<In> for DpiConnector {
    type Out = DpiTransport<In>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        let Some(transport) = chained else {
            return Ok(None);
        };
        let pending = details.needs_tls() && !transport.is_tls();
        Ok(Some(DpiTransport {
            inner: transport,
            strategy: self.strategy,
            pending,
        }))
    }
}

/// A transport that desynchronizes the first TLS write it forwards.
#[derive(Debug)]
pub struct DpiTransport<In: Transport> {
    inner: In,
    strategy: DpiStrategy,
    /// Desynchronize the first write while this is set.
    pending: bool,
}

impl<In: Transport> Transport for DpiTransport<In> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        if !self.pending {
            return self.inner.transmit_output(amount, timeout);
        }
        self.pending = false;

        let is_tls_record = {
            let out = self.inner.buffers().output();
            amount >= 2 && out[0] == 0x16 && out[1] == 0x03
        };
        if !is_tls_record {
            // A reused connection sending plain HTTP: nothing to desynchronize.
            return self.inner.transmit_output(amount, timeout);
        }

        if dbg_on() {
            let out = self.inner.buffers().output();
            eprintln!("[dpi] FIRST_WRITE_BEGIN\n{}\n[dpi] FIRST_WRITE_END", hexdump(&out[..amount]));
        }

        if self.strategy.splits() && amount >= 9 {
            let cut = if self.strategy.splits_at_sni() {
                let out = self.inner.buffers().output();
                sni_split_cut(&out[..amount])
            } else {
                None
            };
            split_first_write(&mut self.inner, amount, timeout, cut)?;
        } else {
            self.inner.transmit_output(amount, timeout)?;
        }
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let ready = self.inner.await_input(timeout)?;
        if ready && dbg_on() {
            let input = self.inner.buffers().input();
            let n = input.len().min(512);
            eprintln!("[dpi] INPUT_BEGIN\n{}\n[dpi] INPUT_END", hexdump(&input[..n]));
            maybe_dump("input.bin", &input[..n]);
        }
        Ok(ready)
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

/// Send `amount` bytes as two segments with a small gap between them. With
/// `cut = None` the first segment is 4..32 bytes so SNI misses it; with
/// `Some(cut)` (from [`sni_split_cut`]) the split lands inside the SNI string.
fn split_first_write(
    inner: &mut impl Transport,
    amount: usize,
    timeout: NextTimeout,
    cut: Option<usize>,
) -> Result<(), Error> {
    // Both segments stay >= 4 bytes.
    let cut = match cut {
        Some(c) if c >= 4 && amount >= c.saturating_add(4) => c,
        _ => (4 + (rand() % 29) as usize).clamp(4, amount.saturating_sub(4).max(4)),
    };
    inner.transmit_output(cut, timeout)?;
    // A small jittered gap makes the two segments clearly distinct in time.
    std::thread::sleep(Duration::from_millis(2 + (rand() % 11) as u64));
    {
        // Move the remainder to the front of the output buffer so the second
        // transmit sends exactly the unsent tail (the buffer is write-only
        // scratch: nothing reads it again this cycle).
        let out = inner.buffers().output();
        out.copy_within(cut..amount, 0);
    }
    inner.transmit_output(amount - cut, timeout)?;
    Ok(())
}

/// Bounds-checked cursor over a byte slice `[pos, end)`; `pos` is an absolute
/// index into `buf`. All reads return `None` instead of panicking on overrun.
struct ByteCursor<'a> {
    buf: &'a [u8],
    pos: usize,
    end: usize,
}

impl<'a> ByteCursor<'a> {
    fn new(buf: &'a [u8], start: usize, end: usize) -> Option<Self> {
        if start <= end && end <= buf.len() {
            Some(Self { buf, pos: start, end })
        } else {
            None
        }
    }

    fn remaining(&self) -> usize {
        self.end.saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let next = self.pos.checked_add(n)?;
        if next > self.end {
            return None;
        }
        let slice = &self.buf[self.pos..next];
        self.pos = next;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<usize> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]) as usize)
    }

    fn u24(&mut self) -> Option<usize> {
        let b = self.take(3)?;
        Some(((b[0] as usize) << 16) | ((b[1] as usize) << 8) | b[2] as usize)
    }
}

/// Locate the hostname string bytes `(start, end)` inside the `server_name`
/// extension of a TLS ClientHello record. Works purely by extension structure,
/// so mixed-case SNI bytes are located identically to lowercase ones.
fn sni_host_range(ch: &[u8]) -> Option<(usize, usize)> {
    let mut c = ByteCursor::new(ch, 0, ch.len())?;
    // TLS record header: content type 22 (handshake), legacy version, length.
    if c.u8()? != 0x16 {
        return None;
    }
    c.take(2)?;
    let rec_len = c.u16()?;
    let rec_end = c.pos.checked_add(rec_len)?;
    if rec_end > c.end {
        return None;
    }
    c.end = rec_end;

    // Handshake header: type 1 (ClientHello), 3-byte body length.
    if c.u8()? != 0x01 {
        return None;
    }
    let hs_len = c.u24()?;
    let hs_end = c.pos.checked_add(hs_len)?;
    if hs_end > rec_end {
        return None;
    }
    c.end = hs_end;

    c.take(2)?; // client_version
    c.take(32)?; // random
    let sid_len = c.u8()? as usize;
    c.take(sid_len)?;
    let cs_len = c.u16()?;
    c.take(cs_len)?;
    let cm_len = c.u8()? as usize;
    c.take(cm_len)?;
    let ext_total = c.u16()?;
    let ext_end = c.pos.checked_add(ext_total)?;
    if ext_end > c.end {
        return None;
    }
    let mut exts = ByteCursor::new(ch, c.pos, ext_end)?;
    while exts.remaining() > 0 {
        let ext_type = exts.u16()?;
        let ext_len = exts.u16()?;
        let data_start = exts.pos;
        let data_end = data_start.checked_add(ext_len)?;
        if data_end > exts.end {
            return None;
        }
        if ext_type == 0x0000 {
            let mut sni = ByteCursor::new(ch, data_start, data_end)?;
            let list_len = sni.u16()?;
            let list_end = sni.pos.checked_add(list_len)?;
            if list_end > data_end {
                return None;
            }
            sni.end = list_end;
            while sni.remaining() > 0 {
                let name_type = sni.u8()?;
                let name_len = sni.u16()?;
                let name_start = sni.pos;
                sni.take(name_len)?;
                if name_type == 0 {
                    return if name_len > 0 {
                        Some((name_start, name_start + name_len))
                    } else {
                        None
                    };
                }
            }
            return None;
        }
        exts.take(ext_len)?;
    }
    None
}

/// Pick a split offset strictly inside the SNI hostname string so neither
/// segment contains the full hostname, keeping >= 4 bytes in each segment.
/// Returns `None` (caller falls back to the short 4..32-byte split) on any
/// malformed or too-short ClientHello.
fn sni_split_cut(ch: &[u8]) -> Option<usize> {
    let (start, end) = sni_host_range(ch)?;
    let len = end.checked_sub(start)?;
    if len < 2 {
        return None;
    }
    let lo = (start + (len / 3).max(1)).max(start + 1).min(end - 1);
    let hi = (start + (2 * len / 3).max(1)).max(lo).min(end - 1);
    if lo > hi || lo < 4 || hi >= ch.len() {
        return None;
    }
    let cut = if lo == hi {
        lo
    } else {
        lo + (rand() % (hi - lo + 1) as u64) as usize
    };
    // Leave at least 4 bytes in the trailing segment as well.
    let cut = cut.min(ch.len().saturating_sub(4));
    if cut > start && cut < end && cut >= 4 && ch.len() - cut >= 4 {
        Some(cut)
    } else {
        None
    }
}

/// Cheap per-call randomness (xorshift over an atomic counter) for jitter,
/// split points and case flips. Only needs to decorrelate consecutive
/// connections, not be cryptographic.
fn rand() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0x243F_6A88_85A3_0843);
    let mut x = COUNTER.fetch_add(1, Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// True when `ST_DPI_DEBUG` is set (verbose wire dumps for troubleshooting).
fn dbg_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ST_DPI_DEBUG").is_some())
}

/// Lowercase hex, 16 bytes per line, for readable wire dumps.
fn hexdump(bytes: &[u8]) -> String {
    let mut s = String::new();
    for (i, chunk) in bytes.chunks(16).enumerate() {
        s.push_str(&format!("{:04x}  ", i * 16));
        for b in chunk {
            s.push_str(&format!("{:02x} ", b));
        }
        s.push('\n');
    }
    s
}

/// If `ST_DPI_DUMP` names a directory, write the first ClientHello and first
/// inbound chunk there as raw files for offline analysis.
fn maybe_dump(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ST_DPI_DUMP") {
        let path = std::path::Path::new(&dir).join(name);
        let _ = std::fs::write(path, bytes);
    }
}

// ---------------------------------------------------------------------------
// TLS 1.3-only connector
// ---------------------------------------------------------------------------

/// A TLS connector restricted to TLS 1.3, used in place of ureq's
/// `RustlsConnector` in the DPI chain (see `crate::api::http`).
///
/// A strict ISP middlebox drops the ClientHello of TLS
/// connections that offer TLS 1.2 — as a protocol version or as cipher
/// suites — to the googlevideo segment cluster (95.167.58.236-.243), while a
/// pure TLS 1.3 ClientHello passes. ureq's `RustlsConnector` hardcodes
/// `ALL_VERSIONS` (TLS 1.2 + 1.3), so this connector builds the same
/// configuration with `with_protocol_versions(&[TLS13])` and a provider
/// offering only TLS 1.3 cipher suites. Root certificates, verification, SNI
/// and the rest mirror ureq's connector (its `build_config`).
///
/// When `mask_case` is set, the connector also randomizes the case of the SNI
/// hostname on every ClientHello it builds (see module docs for the global
/// [`set_case_seed`] contract: seed `0` = a fresh pattern per connection on
/// every thread; nonzero = one pinned pattern). Doing it here, per connection,
/// masks redirect-hop connections too — they open a fresh connection whose
/// request URI (and thus a URI-derived SNI) is lowercase.
#[derive(Debug)]
pub struct Tls13Connector {
    /// Agent-level ClientConfig, built on first connect (see `config`).
    config: OnceLock<Arc<ClientConfig>>,
    /// Randomize the case of the SNI hostname on each ClientHello.
    mask_case: bool,
}

impl Tls13Connector {
    pub fn new(mask_case: bool) -> Self {
        Self {
            config: OnceLock::new(),
            mask_case,
        }
    }

    /// The ClientConfig for a connection: agent-level configs are built once
    /// and cached; request-level configs may differ per request, so they are
    /// built fresh each time.
    fn config(
        &self,
        details: &ConnectionDetails,
        tls_config: &TlsConfig,
    ) -> Result<Arc<ClientConfig>, Error> {
        if details.request_level {
            return build_tls13_config(tls_config);
        }
        if let Some(config) = self.config.get() {
            return Ok(config.clone());
        }
        let config = build_tls13_config(tls_config)?;
        let _ = self.config.set(config.clone());
        Ok(config)
    }
}

impl<In: Transport> Connector<In> for Tls13Connector {
    type Out = Either<In, Tls13Transport>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        let Some(transport) = chained else {
            return Err(Error::Tls("Tls13Connector requires a chained transport"));
        };

        // Only add TLS for HTTPS connections that aren't TLS already.
        if !details.needs_tls() || transport.is_tls() {
            return Ok(Some(Either::A(transport)));
        }

        if details.config.tls_config().provider() != TlsProvider::Rustls {
            return Err(Error::Tls("DpiConnector requires rustls TlsProvider"));
        }

        let config = self.config(details, details.config.tls_config())?;

        // Randomize the case of the SNI hostname so the DPI sees a differently-
        // cased SNI than the lowercase form it matches on (see module docs).
        // This runs per connection, so connections opened for redirect hops are
        // masked too. The request URI itself stays lowercase, which also keeps
        // the Host header lowercase for servers (GVS) that match it case-
        // sensitively and answer 400 otherwise.
        let host = details
            .uri
            .host()
            .unwrap_or_default()
            .trim_matches(|c| c == '[' || c == ']');
        let sni: String = if self.mask_case {
            let configured = CASE_SEED.load(Ordering::Relaxed);
            let seed = if configured == 0 { next_case_seed() } else { configured };
            mask_host_case_with_seed(host, seed)
        } else {
            host.to_owned()
        };
        let name: ServerName<'_> = sni
            .as_str()
            .try_into()
            .map_err(|_| Error::Tls("Tls13Connector invalid dns name"))?;
        let name = name.to_owned();

        let dbg = dbg_on();
        let t0 = std::time::Instant::now();
        if dbg {
            eprintln!("[dpi] tls13 connect host={host} sni={sni}");
        }
        let mut conn = ClientConnection::new(config, name)?;
        let mut sock = TransportAdapter::new(transport.boxed(), details.current_time.clone());
        sock.set_timeout(details.timeout);
        let handshake = conn.complete_io(&mut sock);
        if dbg {
            match &handshake {
                Ok(_) => eprintln!("[dpi] tls13 ok host={host} in {:?}", t0.elapsed()),
                Err(e) => eprintln!("[dpi] tls13 ERR host={host} after {:?}: {e:?}", t0.elapsed()),
            }
        }
        handshake?;
        let stream = StreamOwned { conn, sock };

        let buffers = LazyBuffers::new(
            details.config.input_buffer_size(),
            details.config.output_buffer_size(),
        );

        Ok(Some(Either::B(Tls13Transport { buffers, stream })))
    }
}

/// A TLS transport over a completed TLS 1.3 handshake (see `Tls13Connector`).
pub struct Tls13Transport {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl Transport for Tls13Transport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        self.stream.get_mut().set_timeout(timeout);
        let output = &self.buffers.output()[..amount];
        self.stream.write_all(output)?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        self.stream.get_mut().set_timeout(timeout);
        let input = self.buffers.input_append_buf();
        let amount = self.stream.read(input)?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

impl fmt::Debug for Tls13Transport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tls13Transport")
            .field("chained", &self.stream.sock.inner())
            .finish()
    }
}

/// Build a rustls `ClientConfig` from ureq's `TlsConfig`, restricted to
/// TLS 1.3; mirrors ureq's own rustls connector otherwise.
fn build_tls13_config(tls_config: &TlsConfig) -> Result<Arc<ClientConfig>, Error> {
    let builder = ClientConfig::builder_with_provider(tls13_crypto_provider())
        .with_protocol_versions(&[&TLS13])
        .map_err(|_| Error::Tls("Tls13Connector failed to configure TLS 1.3 only"))?;
    let builder = if tls_config.disable_verification() {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(DisabledVerifier))
    } else {
        match tls_config.root_certs() {
            RootCerts::Specific(certs) => {
                let root_certs = certs.iter().map(|c| CertificateDer::from(c.der()));
                let mut root_store = RootCertStore::empty();
                root_store.add_parsable_certificates(root_certs);
                builder.with_root_certificates(root_store)
            }
            RootCerts::PlatformVerifier => {
                return Err(Error::Tls(
                    "Tls13Connector + PlatformVerifier requires ureq feature: platform-verifier",
                ));
            }
            RootCerts::WebPki => {
                let root_store = RootCertStore {
                    roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
                };
                builder.with_root_certificates(root_store)
            }
            // RootCerts is non-exhaustive; all current variants are covered.
            _ => return Err(Error::Tls("Tls13Connector unsupported RootCerts variant")),
        }
    };

    if tls_config.client_cert().is_some() {
        return Err(Error::Tls("Tls13Connector does not support client certificates"));
    }

    let mut config = builder.with_no_client_auth();
    config.enable_sni = tls_config.use_sni();
    // Disable kx_hint: the ISP middlebox drops ClientHellos whose key share
    // lacks the post-quantum group, so every connection must lead with the
    // composite group. The hint mechanism would store the server's choice
    // (often X25519 via HRR) and reuse it on subsequent connections, causing
    // them to send X25519-only and get dropped.
    config.resumption = rustls::client::Resumption::store(Arc::new(NoKxHintStore::default()));

    Ok(Arc::new(config))
}

/// A [`ClientSessionStore`] wrapper that disables the kx_hint mechanism while
/// preserving all other session data (TLS 1.2 sessions, TLS 1.3 tickets).
///
/// The hint tells rustls to reuse the group the server chose on a previous
/// connection (see [`rustls::client::initial_key_share`]). For DPI bypass,
/// we want every new connection to lead with the composite X25519MLKEM768
/// group, because the ISP middlebox drops ClientHellos whose key share lacks
/// the post-quantum component. If the server's hint (often X25519 after an
/// HRR) is reused, subsequent connections send X25519-only and get dropped.
///
/// This wrapper delegates everything to the inner store except `kx_hint` and
/// `set_kx_hint`, which are no-ops. The inner store keeps resumption working
/// (PSK resumption still sends a key share, so the composite group still leads).
#[derive(Debug)]
struct NoKxHintStore {
    inner: rustls::client::ClientSessionMemoryCache,
}

impl Default for NoKxHintStore {
    fn default() -> Self {
        Self {
            inner: rustls::client::ClientSessionMemoryCache::new(256),
        }
    }
}

impl ClientSessionStore for NoKxHintStore {
    fn set_kx_hint(&self, _server_name: ServerName<'static>, _group: NamedGroup) {
        // No-op: don't store the hint.
    }

    fn kx_hint(&self, _server_name: &ServerName<'_>) -> Option<NamedGroup> {
        // No-op: always return None, so the caller falls back to the first
        // configured group (our composite X25519MLKEM768).
        None
    }

    fn set_tls12_session(
        &self,
        server_name: ServerName<'static>,
        value: rustls::client::Tls12ClientSessionValue,
    ) {
        self.inner.set_tls12_session(server_name, value);
    }

    fn tls12_session(
        &self,
        server_name: &ServerName<'_>,
    ) -> Option<rustls::client::Tls12ClientSessionValue> {
        self.inner.tls12_session(server_name)
    }

    fn remove_tls12_session(&self, server_name: &ServerName<'static>) {
        self.inner.remove_tls12_session(server_name);
    }

    fn insert_tls13_ticket(
        &self,
        server_name: ServerName<'static>,
        value: rustls::client::Tls13ClientSessionValue,
    ) {
        self.inner.insert_tls13_ticket(server_name, value);
    }

    fn take_tls13_ticket(
        &self,
        server_name: &ServerName<'static>,
    ) -> Option<rustls::client::Tls13ClientSessionValue> {
        self.inner.take_tls13_ticket(server_name)
    }
}

/// A crypto provider offering only TLS 1.3 cipher suites: the ClientHello the
/// ISP middlebox lets through (offering TLS 1.2 suites is what it drops).
/// Also offers the composite X25519MLKEM768 group first, because the
/// middlebox additionally drops ClientHellos whose key share lacks the
/// post-quantum group (see [`X25519_MLKEM768`]).
fn tls13_crypto_provider() -> Arc<CryptoProvider> {
    let mut provider = rustls::crypto::ring::default_provider();
    provider.cipher_suites.retain(|suite| suite.version() == &TLS13);
    // rustls sends the key share for the first configured group
    // (`initial_key_share`), so the PQ group must come first; X25519 stays
    // behind it as the classical fallback.
    provider.kx_groups.insert(0, X25519_MLKEM768);
    Arc::new(provider)
}

/// Lengths of the X25519MLKEM768 wire formats (see [`X25519_MLKEM768`]).
const MLKEM768_ENCAP_LEN: usize = 1184;
const MLKEM768_CIPHERTEXT_LEN: usize = 1088;
const X25519_LEN: usize = 32;

/// ML-KEM-768 key encapsulation (FIPS 203) on the pure-Rust `ml-kem` crate.
///
/// Client role in TLS: send the encapsulation key (1184 bytes) as the key
/// share and decapsulate the server's ciphertext (1088 bytes) into the
/// 32-byte shared secret. Used only as the post-quantum half of
/// [`X25519_MLKEM768`]; rustls's ring provider has no ML-KEM (only the
/// aws-lc-rs provider does, which needs a C toolchain).
#[derive(Debug)]
struct MlKemKx;

impl SupportedKxGroup for MlKemKx {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, RustlsError> {
        let (dk, ek) = MlKem768::generate_keypair();
        let ek_key = ek.to_bytes();
        let ek_bytes: &[u8] = ek_key.as_ref();
        Ok(Box::new(ActiveMlKem {
            dk,
            pub_key: ek_bytes.to_vec(),
        }))
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::MLKEM768
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }
}

/// An in-progress ML-KEM-768 key exchange (see [`MlKemKx`]).
struct ActiveMlKem {
    dk: <MlKem768 as Kem>::DecapsulationKey,
    pub_key: Vec<u8>,
}

impl ActiveKeyExchange for ActiveMlKem {
    fn complete(self: Box<Self>, peer_pub_key: &[u8]) -> Result<SharedSecret, RustlsError> {
        // The server's key share for a KEM group is the ciphertext.
        if peer_pub_key.len() != MLKEM768_CIPHERTEXT_LEN {
            return Err(RustlsError::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare));
        }
        let ct: Ciphertext<MlKem768> = peer_pub_key
            .try_into()
            .map_err(|_| RustlsError::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare))?;
        let shared = self.dk.decapsulate(&ct);
        let secret: &[u8] = shared.as_ref();
        Ok(SharedSecret::from(secret.to_vec()))
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::MLKEM768
    }

    fn pub_key(&self) -> &[u8] {
        &self.pub_key
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }
}

/// X25519MLKEM768 (draft-ietf-tls-ecdhe-mlkem): the composite group the ISP
/// middlebox lets through — its ClientHello carries the post-quantum key
/// share. Mirrors rustls's own aws-lc-rs `Hybrid` layout: the client sends
/// `kem_pk (1184) || x25519_pk (32)` and the server answers with
/// `kem_ct (1088) || x25519_pk (32)`; the shared secret is
/// `kem_secret (32) || x25519_secret (32)`.
#[derive(Debug)]
struct X25519MlKem768Kx;

impl SupportedKxGroup for X25519MlKem768Kx {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, RustlsError> {
        let pq = MlKemKx.start()?;
        let cl = rustls::crypto::ring::kx_group::X25519.start()?;
        let mut pub_key = Vec::with_capacity(MLKEM768_ENCAP_LEN + X25519_LEN);
        pub_key.extend_from_slice(pq.pub_key());
        pub_key.extend_from_slice(cl.pub_key());
        Ok(Box::new(ActiveX25519MlKem768 { pq, cl, pub_key }))
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

/// An in-progress X25519MLKEM768 key exchange (see [`X25519MlKem768Kx`]).
struct ActiveX25519MlKem768 {
    pq: Box<dyn ActiveKeyExchange>,
    cl: Box<dyn ActiveKeyExchange>,
    pub_key: Vec<u8>,
}

impl ActiveKeyExchange for ActiveX25519MlKem768 {
    fn complete(self: Box<Self>, peer_pub_key: &[u8]) -> Result<SharedSecret, RustlsError> {
        if peer_pub_key.len() != MLKEM768_CIPHERTEXT_LEN + X25519_LEN {
            return Err(RustlsError::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare));
        }
        let (ct, x25519) = peer_pub_key.split_at(MLKEM768_CIPHERTEXT_LEN);
        let kem_secret = self.pq.complete(ct)?;
        let x_secret = self.cl.complete(x25519)?;
        let mut secret = Vec::with_capacity(
            kem_secret.secret_bytes().len() + x_secret.secret_bytes().len(),
        );
        secret.extend_from_slice(kem_secret.secret_bytes());
        secret.extend_from_slice(x_secret.secret_bytes());
        Ok(SharedSecret::from(secret))
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn pub_key(&self) -> &[u8] {
        &self.pub_key
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }
}

static X25519_MLKEM768_GROUP: X25519MlKem768Kx = X25519MlKem768Kx;

/// The composite X25519MLKEM768 group, configured first on the
/// [`Tls13Connector`] provider's `kx_groups` (see [`tls13_crypto_provider`]).
pub static X25519_MLKEM768: &dyn SupportedKxGroup = &X25519_MLKEM768_GROUP;

/// Certificate verifier that accepts anything (see `TlsConfig::disable_verification`).
#[derive(Debug)]
struct DisabledVerifier;

impl ServerCertVerifier for DisabledVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA1,
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ECDSA_NISTP521_SHA512,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ED25519,
            SignatureScheme::ED448,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategy_for_requires_toggle_and_no_proxy() {
        let mut s = crate::store::Settings::default();
        s.proxy.clear();
        s.dpi_bypass = false;
        s.dpi_strategy = "case".into();
        assert_eq!(strategy_for(&s), None);

        s.dpi_bypass = true;
        for (name, expected) in [
            ("split", DpiStrategy::Split),
            ("case", DpiStrategy::Case),
            ("split_case", DpiStrategy::SplitCase),
            ("split_sni", DpiStrategy::SplitSni),
            ("split_sni_case", DpiStrategy::SplitSniCase),
        ] {
            s.dpi_strategy = name.into();
            assert_eq!(strategy_for(&s), Some(expected), "strategy {name}");
        }
        s.proxy = "http://127.0.0.1:8080".into();
        assert_eq!(strategy_for(&s), None, "proxy decides route itself");
        s.dpi_strategy = "case".into();
        s.proxy = "   ".into();
        assert_eq!(strategy_for(&s), Some(DpiStrategy::Case), "whitespace-only proxy is not a proxy");
    }

    #[test]
    fn host_case_masking_is_deterministic_and_not_lowercase() {
        let masked = mask_host_case("www.youtube.com");
        // Deterministic: the same host and case seed always map to the same
        // casing.
        assert_eq!(masked, mask_host_case("www.youtube.com"));
        // Length and non-letter characters preserved.
        assert_eq!(masked.len(), "www.youtube.com".len());
        for (a, b) in masked.chars().zip("www.youtube.com".chars()) {
            assert!(
                a == b || !b.is_ascii_alphabetic() || a.to_ascii_lowercase() == b.to_ascii_lowercase()
            );
        }
        // Differs from the all-lowercase input the DPI matches on.
        assert_ne!(masked, "www.youtube.com");
        assert!(masked.chars().any(|c| c.is_ascii_uppercase()));
    }

    #[test]
    fn host_case_masking_keeps_digits_and_punctuation() {
        let masked = mask_host_case("r1.googlevideo.com");
        assert!(masked.contains('1'));
        assert!(masked.contains('.'));
        assert_eq!(masked.len(), "r1.googlevideo.com".len());
        assert_ne!(masked, "r1.googlevideo.com");
    }

    #[test]
    fn strategy_names_round_trip() {
        assert_eq!(DpiStrategy::from_name("split"), Some(DpiStrategy::Split));
        assert_eq!(DpiStrategy::from_name("case"), Some(DpiStrategy::Case));
        assert_eq!(DpiStrategy::from_name("split_case"), Some(DpiStrategy::SplitCase));
        assert_eq!(DpiStrategy::from_name("split_sni"), Some(DpiStrategy::SplitSni));
        assert_eq!(DpiStrategy::from_name("split_sni_case"), Some(DpiStrategy::SplitSniCase));
        assert_eq!(DpiStrategy::from_name("nonsense"), None);
        assert_eq!(DpiStrategy::default(), DpiStrategy::Case);
    }

    #[test]
    fn strategy_flags_cover_all_variants() {
        for (st, splits, at_sni, case) in [
            (DpiStrategy::Split, true, false, false),
            (DpiStrategy::Case, false, false, true),
            (DpiStrategy::SplitCase, true, false, true),
            (DpiStrategy::SplitSni, true, true, false),
            (DpiStrategy::SplitSniCase, true, true, true),
        ] {
            assert_eq!(st.splits(), splits, "{st:?} splits");
            assert_eq!(st.splits_at_sni(), at_sni, "{st:?} splits_at_sni");
            assert_eq!(st.masks_case(), case, "{st:?} masks_case");
        }
    }

    #[test]
    fn case_seed_modes_and_ip_or_empty_hosts() {
        assert_ne!(next_case_seed(), 0);
        assert_ne!(next_case_seed(), 0);
        // Explicit seeds pin the pattern; different seeds decorrelate it.
        let a1 = mask_host_case_with_seed("www.googlevideo.com", 1);
        let a2 = mask_host_case_with_seed("www.googlevideo.com", 1);
        let b = mask_host_case_with_seed("www.googlevideo.com", 0x1234_5678_9abc_def1);
        assert_eq!(a1, a2);
        assert_ne!(a1, b);
        // Default global seed is 0 (deterministic helper hash).
        assert_eq!(mask_host_case("www.googlevideo.com"), mask_host_case_with_seed("www.googlevideo.com", 0));
        // IP literals and empty strings are left untouched (valid ServerName).
        assert_eq!(mask_host_case_with_seed("95.167.58.236", 42), "95.167.58.236");
        assert_eq!(mask_host_case_with_seed("2a01:620:1:a00a::c", 42), "2a01:620:1:a00a::c");
        assert_eq!(mask_host_case_with_seed("", 42), "");
        let ip_name: Result<ServerName<'_>, _> = "95.167.58.236".try_into();
        assert!(ip_name.is_ok());
    }

    fn push_u16(out: &mut Vec<u8>, v: usize) {
        out.extend_from_slice(&(v as u16).to_be_bytes());
    }

    fn push_u24(out: &mut Vec<u8>, v: usize) {
        out.extend_from_slice(&[
            ((v >> 16) & 0xff) as u8,
            ((v >> 8) & 0xff) as u8,
            (v & 0xff) as u8,
        ]);
    }

    /// Build a structurally valid TLS 1.3 ClientHello record with SNI placed
    /// after another extension, plus a trailing padding extension.
    fn test_client_hello(host: &str, extra_sni_entries: &[u8]) -> Vec<u8> {
        let mut sni_list = Vec::new();
        sni_list.extend_from_slice(extra_sni_entries);
        sni_list.push(0); // host_name type
        push_u16(&mut sni_list, host.len());
        sni_list.extend_from_slice(host.as_bytes());
        let mut sni_ext = Vec::new();
        push_u16(&mut sni_ext, sni_list.len());
        sni_ext.extend_from_slice(&sni_list);

        let mut exts = Vec::new();
        // supported_versions (0x002b) before SNI.
        push_u16(&mut exts, 0x002b);
        push_u16(&mut exts, 3);
        exts.extend_from_slice(&[2, 0x03, 0x04]);
        // server_name (0x0000).
        push_u16(&mut exts, 0x0000);
        push_u16(&mut exts, sni_ext.len());
        exts.extend_from_slice(&sni_ext);
        // padding (0x0015) after SNI so there is tail data too.
        push_u16(&mut exts, 0x0015);
        push_u16(&mut exts, 16);
        exts.extend_from_slice(&[0u8; 16]);

        let mut body = Vec::new();
        body.extend_from_slice(&[0x03, 0x03]); // legacy_version
        body.extend_from_slice(&[0x5a; 32]); // random
        body.push(32); // session id length
        body.extend_from_slice(&[0x33; 32]);
        push_u16(&mut body, 4); // cipher_suites
        body.extend_from_slice(&[0x13, 0x01, 0x13, 0x02]);
        body.push(1); // compression_methods
        body.push(0x00);
        push_u16(&mut body, exts.len());
        body.extend_from_slice(&exts);

        let mut hs = Vec::new();
        hs.push(0x01);
        push_u24(&mut hs, body.len());
        hs.extend_from_slice(&body);

        let mut rec = Vec::new();
        rec.push(0x16);
        rec.extend_from_slice(&[0x03, 0x01]);
        push_u16(&mut rec, hs.len());
        rec.extend_from_slice(&hs);
        rec
    }

    fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn sni_parser_finds_exact_hostname_range_and_split_inside() {
        for host in [
            "rr1---sn-gvnuxaxjvh-gv8l.googlevideo.com",
            "Rr1---Sn-GvNuXaXjVh-Gv8L.GoogleVideo.com",
        ] {
            let ch = test_client_hello(host, &[]);
            let (start, end) = sni_host_range(&ch).expect("SNI range found");
            assert_eq!(&ch[start..end], host.as_bytes());
            for _ in 0..50 {
                let cut = sni_split_cut(&ch).expect("cut inside SNI");
                assert!(cut > start && cut < end, "cut={cut} range={start}..{end}");
                assert!(cut >= 4 && ch.len() - cut >= 4);
                assert!(!contains_subslice(&ch[..cut], host.as_bytes()));
                assert!(!contains_subslice(&ch[cut..], host.as_bytes()));
            }
        }

        // Non-host entry preceding host_name in the SNI list is skipped.
        let extra = vec![1u8, 0, 2, b'x', b'y']; // type=1, len=2, "xy"
        let ch2 = test_client_hello("rr1.googlevideo.com", &extra);
        let (s2, e2) = sni_host_range(&ch2).unwrap();
        assert_eq!(&ch2[s2..e2], b"rr1.googlevideo.com");
    }

    #[test]
    fn sni_parser_rejects_truncated_and_corrupt_client_hellos_without_panic() {
        let host = "rr1---sn-gvnuxaxjvh-gv8l.googlevideo.com";
        let ch = test_client_hello(host, &[]);
        assert!(sni_host_range(&ch).is_some());
        for n in 0..ch.len() {
            assert_eq!(sni_host_range(&ch[..n]), None, "prefix length {n}");
            assert_eq!(sni_split_cut(&ch[..n]), None, "split for prefix length {n}");
        }

        // Wrong record type / handshake type.
        let mut bad = ch.clone();
        bad[0] = 0x17;
        assert_eq!(sni_host_range(&bad), None);
        bad = ch.clone();
        bad[5] = 0x02;
        assert_eq!(sni_host_range(&bad), None);

        // Record length beyond buffer.
        bad = ch.clone();
        bad[3] = 0xff;
        bad[4] = 0xff;
        assert_eq!(sni_host_range(&bad), None);

        // server_name name_len larger than its enclosing slices.
        let (s, _) = sni_host_range(&ch).unwrap();
        // name_len u16 sits immediately before the first hostname byte.
        bad = ch.clone();
        bad[s - 2] = 0xff;
        bad[s - 1] = 0xff;
        assert_eq!(sni_host_range(&bad), None);

        // server_name_list length exceeding its extension.
        // Extension data starts at: name_len(2) + type(1) + list_len(2) before host.
        bad = ch.clone();
        bad[s - 5] = 0xff;
        bad[s - 4] = 0xff;
        assert_eq!(sni_host_range(&bad), None);

        // Empty hostname (len = 0).
        let empty_ch = test_client_hello("", &[]);
        assert_eq!(sni_host_range(&empty_ch), None);
        assert_eq!(sni_split_cut(&empty_ch), None);

        // Tiny hostname: cannot leave >= 4 bytes cleanly? len=1 still must fall back.
        let tiny_ch = test_client_hello("a", &[]);
        let (ts, te) = sni_host_range(&tiny_ch).unwrap();
        assert_eq!(te - ts, 1);
        assert_eq!(sni_split_cut(&tiny_ch), None);

        // Truncated input never panics in sni_split_cut either.
        for n in 0..ch.len() {
            let _ = sni_split_cut(&ch[..n]);
        }
    }

    #[test]
    fn kx_groups_have_expected_names_and_wire_sizes() {
        let mlkem = MlKemKx;
        assert_eq!(mlkem.name(), NamedGroup::MLKEM768);
        let active = mlkem.start().unwrap();
        assert_eq!(active.pub_key().len(), MLKEM768_ENCAP_LEN);
        assert_eq!(active.group(), NamedGroup::MLKEM768);

        let hybrid = X25519MlKem768Kx;
        assert_eq!(hybrid.name(), NamedGroup::X25519MLKEM768);
        // TLS 1.3 only, like rustls's own hybrid groups.
        assert!(hybrid.usable_for_version(ProtocolVersion::TLSv1_3));
        assert!(!hybrid.usable_for_version(ProtocolVersion::TLSv1_2));
        let active = hybrid.start().unwrap();
        assert_eq!(active.group(), NamedGroup::X25519MLKEM768);
        assert_eq!(active.pub_key().len(), MLKEM768_ENCAP_LEN + X25519_LEN);
        // A peer key share of the wrong length is rejected, not mis-parsed.
        let result = active.complete(&[0u8; 100]);
        assert!(matches!(result, Err(RustlsError::PeerMisbehaved(_))));
    }

    #[test]
    fn mlkem_kx_completes_with_server_ciphertext() {
        use ml_kem::{Encapsulate, EncapsulationKey, Key};

        let client = MlKemKx.start().unwrap();
        // The server role: encapsulate a secret against the client's key share.
        let ek_bytes: Key<EncapsulationKey<MlKem768>> = client.pub_key().try_into().unwrap();
        let ek: EncapsulationKey<MlKem768> = EncapsulationKey::new(&ek_bytes).unwrap();
        let (ct, secret) = Encapsulate::encapsulate(&ek);
        let shared = match client.complete(&ct[..]) {
            Ok(secret) => secret,
            Err(err) => panic!("ML-KEM complete failed: {err:?}"),
        };
        assert_eq!(shared.secret_bytes(), &secret[..]);
    }

    #[test]
    fn composite_kx_completes_with_server_key_share() {
        use ml_kem::{Encapsulate, EncapsulationKey, Key};

        let client = X25519MlKem768Kx.start().unwrap();
        // The server role: encapsulate against the client's ML-KEM public key
        // half, and contribute an independent X25519 public key for the
        // classical half.
        let ek_bytes: Key<EncapsulationKey<MlKem768>> =
            client.pub_key()[..MLKEM768_ENCAP_LEN].try_into().unwrap();
        let ek: EncapsulationKey<MlKem768> = EncapsulationKey::new(&ek_bytes).unwrap();
        let (ct, _secret) = Encapsulate::encapsulate(&ek);
        let server_x = rustls::crypto::ring::kx_group::X25519.start().unwrap();
        let mut peer = Vec::with_capacity(MLKEM768_CIPHERTEXT_LEN + X25519_LEN);
        peer.extend_from_slice(&ct[..]);
        peer.extend_from_slice(server_x.pub_key());
        let shared = match client.complete(&peer) {
            Ok(secret) => secret,
            Err(err) => panic!("composite complete failed: {err:?}"),
        };
        // kem_secret (32) || x25519_secret (32).
        assert_eq!(shared.secret_bytes().len(), 64);
    }
}
