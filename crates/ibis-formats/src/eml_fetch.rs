// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Safe external image validation and HTTP(S) fetching for `.eml` files (K0260 R11, R12 / D3 / T12, T13).
//!
//! Enforces strict SSRF protection (HTTP/HTTPS only, blocks loopback/private/link-local/CGNAT/local
//! domains and DNS-resolved private IPs), per-hop redirect validation with max redirect cap,
//! per-image & total byte limits, image `Content-Type` + magic verification, and timeouts.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use ibis_doc_model::MediaFormat;

/// Maximum redirects followed for a single external image fetch (K0260 R12 / T13).
pub const MAX_FETCH_REDIRECTS: usize = 5;
/// Maximum byte size of a single external image (10 MiB; K0260 R12 / T13).
pub const MAX_IMAGE_FETCH_BYTES: usize = 10 * 1024 * 1024;
/// Maximum combined byte size across all external images in one load action (32 MiB; K0260 R12 / T13).
pub const MAX_TOTAL_FETCH_BYTES: usize = 32 * 1024 * 1024;
/// Default per-request timeout in seconds (K0260 R12 / T13).
pub const DEFAULT_FETCH_TIMEOUT_SECS: u64 = 15;

/// Parsed and SSRF-checked HTTP(S) URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
    pub full: String,
}

/// Configuration limits for external resource fetching.
#[derive(Clone, Copy, Debug)]
pub struct FetchLimits {
    pub max_redirects: usize,
    pub max_single_bytes: usize,
    pub max_total_bytes: usize,
    pub timeout: Duration,
}

impl Default for FetchLimits {
    fn default() -> Self {
        Self {
            max_redirects: MAX_FETCH_REDIRECTS,
            max_single_bytes: MAX_IMAGE_FETCH_BYTES,
            max_total_bytes: MAX_TOTAL_FETCH_BYTES,
            timeout: Duration::from_secs(DEFAULT_FETCH_TIMEOUT_SECS),
        }
    }
}

/// Raw single-hop HTTP response returned by a [`HttpHopTransport`].
#[derive(Clone, Debug)]
pub struct RawHopResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// Successfully fetched and validated image payload.
#[derive(Clone, Debug)]
pub struct FetchedImage {
    pub format: MediaFormat,
    pub bytes: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
}

/// Injectable single-hop HTTP transport (production uses DNS+curl on desktop; tests inject deterministic mocks).
pub trait HttpHopTransport {
    fn get_hop(&self, url: &ValidatedUrl, limits: FetchLimits) -> Result<RawHopResponse, String>;
}

/// Check whether an IPv4 address is globally routable (rejects loopback, private, link-local, CGNAT, multicast, broadcast, unspecified).
pub fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    if ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
    {
        return false;
    }
    // 0.0.0.0/8 ("this network")
    if a == 0 {
        return false;
    }
    // 100.64.0.0/10 (Carrier-Grade NAT RFC 6598)
    if a == 100 && (64..=127).contains(&b) {
        return false;
    }
    // 192.0.0.0/24 (IETF protocol assignments), 198.18.0.0/15 (benchmarking), 240.0.0.0/4 (reserved)
    if (a == 192 && b == 0 && c == 0) || (a == 198 && (b == 18 || b == 19)) || a >= 240 {
        return false;
    }
    true
}

/// Check whether an IPv6 address is globally routable (including checking IPv4-mapped `::ffff:a.b.c.d`).
pub fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    let octets = ip.octets();
    // An IPv4 address inside: NAT64 64:ff9b::/96, 6to4 2002::/16, and the old ::a.b.c.d (never routed).
    let v4 = |at: usize| Ipv4Addr::new(octets[at], octets[at + 1], octets[at + 2], octets[at + 3]);
    if ip.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return is_public_ipv4(v4(12));
    }
    if ip.segments()[0] == 0x2002 {
        return is_public_ipv4(v4(2));
    }
    if ip.segments()[..6] == [0; 6] {
        return false;
    }
    // Site-local fec0::/10 (before fc00::/7) and the NAT64 prefix for a network's own use (64:ff9b:1::/48)
    if (octets[0] == 0xfe && (octets[1] & 0xc0) == 0xc0) || ip.segments()[..3] == [0x64, 0xff9b, 1] {
        return false;
    }
    // Unique local fc00::/7
    if (octets[0] & 0xfe) == 0xfc {
        return false;
    }
    // Link-local fe80::/10
    if octets[0] == 0xfe && (octets[1] & 0xc0) == 0x80 {
        return false;
    }
    // Documentation 2001:db8::/32
    if octets[0] == 0x20 && octets[1] == 0x01 && octets[2] == 0x0d && octets[3] == 0xb8 {
        return false;
    }
    true
}

/// Check whether an [`IpAddr`] is publicly routable (SSRF guard, K0260 R12 / D3).
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

/// Parse and strictly validate an external resource URL against SSRF and disallowed schemes (K0260 R12 / D3 / T12).
pub fn validate_external_url(raw: &str) -> Result<ValidatedUrl, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err("external URL is empty or too long".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("external URL contains whitespace or control characters".to_string());
    }
    let normalized = if let Some(rest) = trimmed.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    };
    let Some((scheme_raw, after_scheme)) = normalized.split_once("://") else {
        return Err("external URL must use http:// or https://".to_string());
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!("disallowed URL scheme: {scheme}"));
    }
    let (authority, path_and_query) = match after_scheme.find(['/', '?', '#']) {
        Some(idx) => {
            let auth = &after_scheme[..idx];
            // Strip URL fragment `#...`
            let rest = &after_scheme[idx..];
            let no_frag = rest.split('#').next().unwrap_or(rest);
            let pq = if no_frag.is_empty() || no_frag.starts_with('/') {
                no_frag.to_string()
            } else {
                format!("/{no_frag}")
            };
            (auth, pq)
        }
        None => (after_scheme, "/".to_string()),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("invalid URL authority (empty or contains credentials)".to_string());
    }

    let default_port = if scheme == "https" { 443 } else { 80 };
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((ipv6_host, after_bracket)) = rest.split_once(']') else {
            return Err("unclosed IPv6 literal in URL".to_string());
        };
        let port = if let Some(p_str) = after_bracket.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .ok()
                .filter(|&p| p > 0)
                .ok_or_else(|| "invalid port in URL".to_string())?
        } else if after_bracket.is_empty() {
            default_port
        } else {
            return Err("invalid characters after IPv6 literal".to_string());
        };
        (ipv6_host.to_ascii_lowercase(), port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let port = p_str
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0)
            .ok_or_else(|| "invalid port in URL".to_string())?;
        (h.to_ascii_lowercase(), port)
    } else {
        (authority.to_ascii_lowercase(), default_port)
    };

    let host_no_dot = host.trim_end_matches('.');
    if host_no_dot.is_empty() {
        return Err("empty host in URL".to_string());
    }
    // Reject localhost and local network domains unconditionally.
    if host_no_dot == "localhost"
        || host_no_dot.ends_with(".localhost")
        || host_no_dot.ends_with(".local")
        || host_no_dot.ends_with(".internal")
        || host_no_dot.ends_with(".home.arpa")
    {
        return Err(format!("blocked local host: {host_no_dot}"));
    }

    // Check literal IPv4 / IPv6 / decimal or hex IPv4 encodings.
    if let Ok(ip) = host_no_dot.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(format!("blocked non-public IP address: {ip}"));
        }
    } else if let Some(v4) = parse_numeric_ipv4(host_no_dot) {
        if !is_public_ipv4(v4) {
            return Err(format!("blocked non-public numeric IPv4 address: {v4}"));
        }
    }

    let full = if host.contains(':') {
        format!("{scheme}://[{host}]:{port}{path_and_query}")
    } else if port == default_port {
        format!("{scheme}://{host}{path_and_query}")
    } else {
        format!("{scheme}://{host}:{port}{path_and_query}")
    };

    Ok(ValidatedUrl {
        scheme,
        host: host_no_dot.to_string(),
        port,
        path_and_query,
        full,
    })
}

/// Detect obfuscated single-integer / hex / octal IPv4 addresses (e.g. `2130706433` = `127.0.0.1`, `0x7f000001`).
fn parse_numeric_ipv4(host: &str) -> Option<Ipv4Addr> {
    if let Some(hex) = host.strip_prefix("0x").or_else(|| host.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok().map(Ipv4Addr::from);
    }
    if host.bytes().all(|b| b.is_ascii_digit()) {
        return host.parse::<u32>().ok().map(Ipv4Addr::from);
    }
    None
}

/// Resolve a `Location` redirect header against the current [`ValidatedUrl`].
pub fn resolve_redirect_url(base: &ValidatedUrl, location: &str) -> Result<ValidatedUrl, String> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") || loc.starts_with("//") {
        validate_external_url(loc)
    } else if loc.starts_with('/') {
        let host_part = if base.host.contains(':') {
            format!("[{}]", base.host)
        } else {
            base.host.clone()
        };
        validate_external_url(&format!("{}://{}:{}{loc}", base.scheme, host_part, base.port))
    } else {
        Err("unsupported relative redirect URL".to_string())
    }
}

/// Validate a downloaded image payload's `Content-Type`, byte size, magic header, and dimensions.
pub fn validate_fetched_image(
    content_type: Option<&str>,
    bytes: &[u8],
    max_bytes: usize,
) -> Result<FetchedImage, String> {
    if bytes.is_empty() {
        return Err("empty external image response".to_string());
    }
    if bytes.len() > max_bytes {
        return Err(format!(
            "external image exceeds size limit ({} > {max_bytes} bytes)",
            bytes.len()
        ));
    }
    if let Some(ct) = content_type {
        let mime = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        if !mime.is_empty() && !mime.starts_with("image/") {
            return Err(format!("disallowed Content-Type for image: {mime}"));
        }
        if mime == "image/svg+xml" {
            return Err("SVG external images are disallowed for security".to_string());
        }
    }
    let format = sniff_raster_media_format(bytes)
        .ok_or_else(|| "response payload is not a supported raster image".to_string())?;
    let (w, h) = crate::image_limit::declared_size(bytes)
        .ok_or_else(|| "could not read image dimensions".to_string())?;
    if !crate::image_limit::within(w, h) {
        return Err(format!("external image dimensions exceed safety limit ({w}x{h})"));
    }
    Ok(FetchedImage {
        format,
        bytes: bytes.to_vec(),
        width_px: w,
        height_px: h,
    })
}

/// Identify supported raster image format from magic bytes (PNG, JPEG, GIF, BMP, WebP).
pub fn sniff_raster_media_format(bytes: &[u8]) -> Option<MediaFormat> {
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        Some(MediaFormat::Png)
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some(MediaFormat::Jpeg)
    } else if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        Some(MediaFormat::Gif)
    } else if bytes.len() >= 2 && &bytes[..2] == b"BM" {
        Some(MediaFormat::Bmp)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(MediaFormat::Webp)
    } else {
        None
    }
}

/// Fetch one external image with per-hop SSRF validation, redirect cap, size cap, and MIME validation (T12, T13).
pub fn fetch_external_image_with_transport(
    url: &str,
    limits: FetchLimits,
    transport: &dyn HttpHopTransport,
) -> Result<FetchedImage, String> {
    let mut current = validate_external_url(url)?;
    for _hop in 0..=limits.max_redirects {
        let resp = transport.get_hop(&current, limits)?;
        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            let loc = resp
                .location
                .as_deref()
                .ok_or_else(|| "redirect response missing Location header".to_string())?;
            current = resolve_redirect_url(&current, loc)?;
            continue;
        }
        if !(200..300).contains(&resp.status) {
            return Err(format!("HTTP error status {}", resp.status));
        }
        return validate_fetched_image(
            resp.content_type.as_deref(),
            &resp.body,
            limits.max_single_bytes,
        );
    }
    Err(format!(
        "too many redirects (exceeded limit of {})",
        limits.max_redirects
    ))
}

/// Fetch a batch of external image URLs while enforcing the combined `max_total_bytes` budget (T13).
pub fn fetch_external_images_batch(
    urls: &[String],
    limits: FetchLimits,
    transport: &dyn HttpHopTransport,
) -> Vec<Result<FetchedImage, String>> {
    let mut remaining = limits.max_total_bytes;
    let mut out = Vec::with_capacity(urls.len().min(256));
    for url in urls {
        if remaining == 0 {
            out.push(Err("total external resource size limit exceeded".to_string()));
            continue;
        }
        let hop_limits = FetchLimits {
            max_single_bytes: limits.max_single_bytes.min(remaining),
            ..limits
        };
        let res = fetch_external_image_with_transport(url, hop_limits, transport);
        if let Ok(ref img) = res {
            remaining = remaining.saturating_sub(img.bytes.len());
        }
        out.push(res);
    }
    out
}

/// curl for one hop to `url`, connecting to `pinned` whatever its host means.
///
/// `--connect-to` with no name before it holds for whatever host the URL has; a curl that does not know it ends without asking anything.
///
/// A proxy looks the name up itself, so through one the pinned address is not the one reached: none is used, whatever the environment (`https_proxy`, `ALL_PROXY`) says, and
/// the user's `.curlrc`, where one can stand too (or a `location`), is not read (`-q`, which must be the first argument) (#501).
#[cfg(not(target_family = "wasm"))]
fn curl_to(url: &str, pinned: std::net::SocketAddr, limits: FetchLimits) -> std::process::Command {
    let mut cmd = std::process::Command::new("curl");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args(["-q", "--noproxy", "*", "--silent", "--show-error", "--globoff", "--include", "--max-redirs", "0", "--proto", "=http,https", "--connect-timeout", "10"]);
    cmd.args(["--max-time", &limits.timeout.as_secs().max(1).to_string(), "--max-filesize", &limits.max_single_bytes.to_string(), "--connect-to", &format!("::{pinned}"), "--", url]);
    cmd
}

/// The one of the addresses `host` has that is asked. All of them have to be public: none is, when one is not.
#[cfg(not(target_family = "wasm"))]
fn address_to_ask(host: &str, addrs: &[IpAddr]) -> Result<IpAddr, String> {
    if let Some(ip) = addrs.iter().find(|&&ip| !is_public_ip(ip)) {
        return Err(format!("DNS resolved to non-public IP {ip} (SSRF blocked)"));
    }
    addrs.first().copied().ok_or_else(|| format!("no DNS records for {host}"))
}

/// Desktop SSRF-safe HTTP(S) transport: resolves DNS, verifies every IP is public, and pins the resolved
/// IP via `curl --connect-to` with `--max-redirs 0` so every redirect hop is re-validated in Rust (R12 / D3).
#[cfg(not(target_family = "wasm"))]
pub struct DesktopSafeTransport;

#[cfg(not(target_family = "wasm"))]
impl HttpHopTransport for DesktopSafeTransport {
    fn get_hop(&self, url: &ValidatedUrl, limits: FetchLimits) -> Result<RawHopResponse, String> {
        use std::net::ToSocketAddrs;
        let addrs: Vec<IpAddr> = (url.host.as_str(), url.port)
            .to_socket_addrs()
            .map_err(|e| format!("DNS resolution failed for {}: {e}", url.host))?
            .map(|sa| sa.ip())
            .collect();
        let output = curl_to(&url.full, std::net::SocketAddr::new(address_to_ask(&url.host, &addrs)?, url.port), limits)
            .output()
            .map_err(|e| format!("failed to run curl: {e}"))?;

        if !output.status.success() && output.stdout.is_empty() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("curl failed with {}", output.status)
            } else {
                err
            });
        }
        parse_http_response_bytes(&output.stdout)
    }
}

/// Parse an HTTP response (headers + body, handling `100 Continue` or proxy `200 Connection established` headers).
pub fn parse_http_response_bytes(raw: &[u8]) -> Result<RawHopResponse, String> {
    let mut slice = raw;
    loop {
        let Some((hdr_end, sep_len)) = find_header_end(slice) else {
            return Err("malformed HTTP response (missing header terminator)".to_string());
        };
        let hdr_text = String::from_utf8_lossy(&slice[..hdr_end]);
        let body = &slice[hdr_end + sep_len..];
        let mut lines = hdr_text.lines();
        let status_line = lines
            .next()
            .ok_or_else(|| "missing HTTP status line".to_string())?;
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("invalid HTTP status line: {status_line}"))?;
        // Skip intermediate 1xx responses (e.g. 100 Continue).
        if (100..200).contains(&status) && !body.is_empty() {
            slice = body;
            continue;
        }
        let mut content_type = None;
        let mut location = None;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim().to_string();
                if key == "content-type" {
                    content_type = Some(val);
                } else if key == "location" {
                    location = Some(val);
                }
            }
        }
        return Ok(RawHopResponse {
            status,
            content_type,
            location,
            body: body.to_vec(),
        });
    }
}

fn find_header_end(bytes: &[u8]) -> Option<(usize, usize)> {
    for i in 0..bytes.len() {
        if i + 3 < bytes.len() && &bytes[i..i + 4] == b"\r\n\r\n" {
            return Some((i, 4));
        }
        if i + 1 < bytes.len() && &bytes[i..i + 2] == b"\n\n" {
            return Some((i, 2));
        }
    }
    None
}

#[cfg(all(test, not(target_family = "wasm")))]
mod pinned_address_tests {
    use super::*;
    use std::io::{Read as _, Write as _};

    /// #501: with a proxy in the environment and one in the user's `.curlrc`, the server asked is the one at the pinned address.
    #[test]
    fn no_proxy_stands_between_curl_and_the_pinned_address() {
        let server = |answer: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let _ = stream.read(&mut [0; 4096]);
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
                }
            });
            port
        };
        let (pinned, proxy) = (server("pinned"), format!("http://127.0.0.1:{}", server("proxy")));
        let home = std::env::temp_dir().join(format!("ibis-501-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        for name in [".curlrc", "_curlrc"] {
            std::fs::write(home.join(name), format!("proxy = \"{proxy}\"\n")).unwrap();
        }
        let ask = |mut curl: std::process::Command, environment: bool| {
            for name in ["http_proxy", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY"] {
                curl.env_remove(name);
            }
            for name in ["HOME", "CURL_HOME", "XDG_CONFIG_HOME", "USERPROFILE", "APPDATA"] {
                curl.env(name, &home);
            }
            if environment {
                curl.env("http_proxy", &proxy).env("ALL_PROXY", &proxy);
            }
            let out = curl.output().expect("curl runs");
            String::from_utf8(parse_http_response_bytes(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr))).body).unwrap()
        };
        let here = std::net::SocketAddr::from(([127, 0, 0, 1], pinned));
        let (url, resolve) = (format!("http://pinned.invalid:{pinned}/a.png"), format!("pinned.invalid:{pinned}:127.0.0.1"));
        // What the environment and the file do to a curl that is not told otherwise: the test sees the proxy.
        for environment in [true, false] {
            let mut plain = std::process::Command::new("curl");
            plain.args(["--silent", "--include", "--resolve", &resolve, &url]);
            assert_eq!(ask(plain, environment), "proxy");
            assert_eq!(ask(curl_to(&url, here, FetchLimits::default()), environment), "pinned", "the environment: {environment}");
        }
        for name in ["pinned.invalid.", "PINNED.Invalid", "%70inned.invalid", "\u{65e5}\u{672c}.invalid", "\u{65e5}\u{672c}\u{3002}invalid", "pinned\u{ff0e}invalid", "192.0.2.1", "[2001:db8::1]"] {
            let asked = |locale: &str| {
                let mut curl = curl_to(&format!("http://{name}:{pinned}/a.png"), here, FetchLimits::default());
                curl.env("LC_ALL", locale);
                curl
            };
            assert_eq!(ask(asked("C.UTF-8"), true), "pinned", "{name}");
            // Where the system's letters are not UTF-8, curl may refuse a name of others: no answer then, and never another server's.
            let out = asked("C").output().expect("curl runs");
            let refused = !out.status.success() && out.stdout.is_empty();
            assert!(refused && !name.is_ascii() || out.stdout.ends_with(b"pinned"), "{name}: {out:?}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A pinned address where nobody listens is a failure: the server the URL names is not asked instead.
    #[test]
    fn no_other_address_is_tried() {
        let named = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        named.set_nonblocking(true).unwrap();
        let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        for host in ["127.0.0.1", "localhost", "localhost."] {
            let out = curl_to(&format!("http://{host}:{}/a.png", named.local_addr().unwrap().port()), nobody, FetchLimits::default()).output().expect("curl runs");
            assert!(!out.status.success() && out.stdout.is_empty(), "{host}: {out:?}");
        }
        assert!(named.accept().is_err(), "the server the URL names was asked");
    }

    /// The addresses of a name: one that is not public among them, in any place, and none is asked; no address at all is a failure.
    #[test]
    fn every_address_of_a_name_has_to_be_public() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let (public, public6) = (ip("93.184.216.34"), ip("2606:2800:220:1::1"));
        assert_eq!(address_to_ask("x", &[public, public6]), Ok(public));
        assert_eq!(address_to_ask("x", &[public6]), Ok(public6));
        assert!(address_to_ask("x", &[]).is_err());
        for inner in [
            "10.0.0.1", "127.0.0.1", "169.254.169.254", "192.168.1.1", "100.64.0.1", "0.0.0.0", "::1", "::", "fc00::1", "fd12:3456::1", "fe80::1", "fec0::1", "::ffff:10.0.0.1", "::10.0.0.1", "64:ff9b::a00:1",
            "64:ff9b:1::a00:1", "2002:a00:1::1", "2002:7f00:1::1",
        ] {
            for all in [vec![ip(inner)], vec![public, ip(inner)], vec![ip(inner), public], vec![public6, public, ip(inner)]] {
                assert!(address_to_ask("x", &all).is_err(), "{all:?}");
            }
        }
        assert!(is_public_ip(ip("64:ff9b::5db8:d822")) && is_public_ip(ip("2002:5db8:d822::1")), "a public address inside");
    }

    /// An address of this computer written in another way is refused, by the URL or by what the system makes of it, and the server there is not asked.
    #[test]
    fn this_computer_under_another_writing_is_refused() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let port = server.local_addr().unwrap().port();
        for host in ["127.0.0.1", "127.0.0.1.", "127.1", "2130706433", "0x7f000001", "0x7f.0.0.1", "0177.0.0.1", "[::1]", "[::ffff:127.0.0.1]", "localhost", "LOCALHOST."] {
            let asked = fetch_external_image_with_transport(&format!("http://{host}:{port}/a.png"), FetchLimits::default(), &DesktopSafeTransport);
            assert!(asked.is_err(), "{host}: {asked:?}");
        }
        assert!(server.accept().is_err(), "the server was asked");
    }

    /// A redirect is a new URL: it is checked as the first one is, whatever writing it has.
    #[test]
    fn a_redirect_is_checked_again() {
        struct Leads(&'static str, std::cell::Cell<u32>);
        impl HttpHopTransport for Leads {
            fn get_hop(&self, url: &ValidatedUrl, limits: FetchLimits) -> Result<RawHopResponse, String> {
                self.1.set(self.1.get() + 1);
                if url.host == "first.example" {
                    return Ok(RawHopResponse { status: 302, content_type: None, location: Some(self.0.into()), body: Vec::new() });
                }
                DesktopSafeTransport.get_hop(url, limits)
            }
        }
        for to in ["http://127.0.0.1:1/", "http://localhost.:1/", "http://127.1:1/", "http://0x7f.1:1/", "http://[64:ff9b::a00:1]:1/", "file:///etc/hosts"] {
            let leads = Leads(to, std::cell::Cell::new(0));
            let error = fetch_external_image_with_transport("http://first.example/a.png", FetchLimits::default(), &leads).unwrap_err();
            // (Windows does not take `127.1` for an address: a name nobody has, and nothing is asked.)
            assert!(["blocked", "non-public", "disallowed", "unsupported", "DNS resolution failed"].iter().any(|w| error.contains(w)), "{to}: {error}");
        }
    }
}
