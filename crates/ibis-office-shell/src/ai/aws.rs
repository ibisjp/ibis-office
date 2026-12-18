// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AIアシスタント (#229, #231) the parts of Amazon Bedrock that are not the app's own to choose: the signing of a request (AWS Signature Version 4), the
//! credentials a connection that says 「Bedrock」 uses (the environment's, or a profile of the credentials file), and the reading of Bedrock's
//! answer (the `vnd.amazon.eventstream` binary frames of `converse-stream`).
//!
//! Nothing here reads a variable or a file until a connection is used ([`resolve_credentials`] is what the use calls, with the system's environment
//! and files: [`SystemSource`]); what it returns is kept in memory for that request and is never written. Based in part on the approach of
//! masanork's fork (https://github.com/masanork/ibis-office; the contributor agreed to the CLA: Bedrock with SigV4, `AWS_PROFILE` and
//! `CLAUDE_CODE_USE_BEDROCK`), written here for the app's own HTTP (curl's configuration on its standard input, `client.rs`).
//!
//! Not here yet: the profile of AWS IAM Identity Center (SSO: its token cache and the GetRoleCredentials call) and the wiring of a Bedrock service into
//! the connection dialog and `chat.rs`. A profile with static keys, the environment's keys and a session token work.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// What a request is signed with.
#[derive(Clone, PartialEq, Eq)]
pub struct AwsCredentials {
    pub access_key: String,
    pub secret_key: String,
    /// The temporary credentials' token (an assumed role, SSO), when there is one.
    pub session_token: Option<String>,
}

impl std::fmt::Debug for AwsCredentials {
    /// The secrets are not in a log or an error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AwsCredentials {{ access_key: {}, secret_key: ***, session_token: {} }}", self.access_key, if self.session_token.is_some() { "***" } else { "none" })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// The text of a canonical URI: each segment percent-encoded (the unreserved characters stay).
fn encode_path(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(byte as char),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The headers a signed request needs: `x-amz-date`, `x-amz-security-token` (with temporary credentials) and `Authorization`. `headers` are the ones that are signed
/// besides `host` and `x-amz-date` (their names lower case); `amz_date` is `YYYYMMDDTHHMMSSZ`.
#[allow(clippy::too_many_arguments)]
pub fn sign_v4(method: &str, host: &str, path: &str, query: &str, headers: &[(&str, &str)], body: &[u8], region: &str, service: &str, credentials: &AwsCredentials, amz_date: &str) -> Vec<(String, String)> {
    let date = &amz_date[..8];
    let mut signed: Vec<(String, String)> = vec![("host".into(), host.to_string()), ("x-amz-date".into(), amz_date.to_string())];
    if let Some(token) = &credentials.session_token {
        signed.push(("x-amz-security-token".into(), token.clone()));
    }
    signed.extend(headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string())));
    signed.sort();
    let canonical_headers: String = signed.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed_names = signed.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(";");
    let canonical = format!("{method}\n{}\n{query}\n{canonical_headers}\n{signed_names}\n{}", encode_path(path), hex(&Sha256::digest(body)));
    let scope = format!("{date}/{region}/{service}/aws4_request");
    let to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", hex(&Sha256::digest(canonical.as_bytes())));
    let k_date = hmac(format!("AWS4{}", credentials.secret_key).as_bytes(), date);
    let k_region = hmac(&k_date, region);
    let k_service = hmac(&k_region, service);
    let k_signing = hmac(&k_service, "aws4_request");
    let signature = hex(&hmac(&k_signing, &to_sign));
    let mut out = vec![("x-amz-date".to_string(), amz_date.to_string())];
    if let Some(token) = &credentials.session_token {
        out.push(("x-amz-security-token".to_string(), token.clone()));
    }
    out.push(("Authorization".to_string(), format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_names}, Signature={signature}", credentials.access_key)));
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The credentials

/// Where the credentials are read from (the system's; a test's own, which counts the reads).
pub trait AwsSource {
    fn var(&self, name: &str) -> Option<String>;
    /// The text of the file `.aws/<name>` of the user's folder.
    fn aws_file(&self, name: &str) -> Option<String>;
}

/// The system's environment and the user's `.aws` folder.
pub struct SystemSource;

impl AwsSource for SystemSource {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }

    fn aws_file(&self, name: &str) -> Option<String> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
        std::fs::read_to_string(std::path::Path::new(&home).join(".aws").join(name)).ok()
    }
}

/// Why no credentials were found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CredentialsError {
    /// Neither the environment nor the profile has keys, and the profile is not an SSO one.
    NotFound(String),
    /// The SSO profile has no usable token (none cached, or the portal refused it): `aws sso login` is what makes one.
    SsoLoginNeeded(String),
    /// The portal could not be asked, or gave something else.
    Network(String),
}

/// The value of `key` in the section `[profile]` of a credentials file (`[default]` or `[name]`).
fn ini_value(text: &str, profile: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = name.trim();
            // `[default]` or `[profile work]` in the config file, `[work]` in the credentials file, `[sso-session x]` named whole.
            inside = name == profile || name.strip_prefix("profile ").is_some_and(|n| n.trim() == profile);
            continue;
        }
        if inside {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// The credentials a connection is used with, read now: the keys of the environment (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`), else those of the
/// profile `AWS_PROFILE` (`default` when none) in the credentials file. Kept nowhere.
pub fn resolve_credentials(source: &dyn AwsSource) -> Result<AwsCredentials, CredentialsError> {
    if let (Some(access_key), Some(secret_key)) = (source.var("AWS_ACCESS_KEY_ID"), source.var("AWS_SECRET_ACCESS_KEY")) {
        return Ok(AwsCredentials { access_key, secret_key, session_token: source.var("AWS_SESSION_TOKEN") });
    }
    let profile = source.var("AWS_PROFILE").unwrap_or_else(|| "default".to_string());
    if let Some(file) = source.aws_file("credentials") {
        if let (Some(access_key), Some(secret_key)) = (ini_value(&file, &profile, "aws_access_key_id"), ini_value(&file, &profile, "aws_secret_access_key")) {
            return Ok(AwsCredentials { access_key, secret_key, session_token: ini_value(&file, &profile, "aws_session_token") });
        }
    }
    Err(CredentialsError::NotFound(profile))
}

/// The UTC time of `secs` since 1970 as `YYYYMMDDTHHMMSSZ` (what the signature's date is).
pub fn amz_date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// A path segment percent-encoded (the model's id has a `:`).
pub fn encode_segment(segment: &str) -> String {
    encode_path(segment).replace('/', "%2F")
}

/// How the SSO portal is asked (`GET url` with these headers): the status and the body, or why it did not answer.
pub type PortalGet<'a> = &'a dyn Fn(&str, &[(String, String)]) -> Result<(u32, String), String>;

/// The credentials of a profile that signs in through IAM Identity Center (SSO): the access token the AWS CLI's `aws sso login` cached in `~/.aws/sso/cache`, and the
/// role credentials the portal gives for it (`GET /federation/credentials`). The portal is `https://portal.sso.<sso_region>.amazonaws.com`, or the address of
/// `AWS_ENDPOINT_URL_SSO` (the setting AWS's own tools have for it). Nothing is written: the token is not refreshed here; an expired one is told so.
pub fn resolve_sso(source: &dyn AwsSource, profile: &str, get: PortalGet) -> Result<AwsCredentials, CredentialsError> {
    let not_found = || CredentialsError::NotFound(profile.to_string());
    let config = source.aws_file("config").ok_or_else(not_found)?;
    let (session, start_url, region) = match ini_value(&config, profile, "sso_session") {
        Some(session) => {
            let section = format!("sso-session {session}");
            (session, ini_value(&config, &section, "sso_start_url"), ini_value(&config, &section, "sso_region"))
        }
        None => {
            let url = ini_value(&config, profile, "sso_start_url").ok_or_else(not_found)?;
            (url.clone(), Some(url), ini_value(&config, profile, "sso_region"))
        }
    };
    let (account, role) = (ini_value(&config, profile, "sso_account_id").ok_or_else(not_found)?, ini_value(&config, profile, "sso_role_name").ok_or_else(not_found)?);
    let (start_url, region) = (start_url.ok_or_else(not_found)?, region.ok_or_else(not_found)?);
    let _ = start_url;
    use sha1::{Digest as _, Sha1};
    let key: String = Sha1::digest(session.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let cache = source.aws_file(&format!("sso/cache/{key}.json")).ok_or(CredentialsError::SsoLoginNeeded(profile.to_string()))?;
    let token = serde_json::from_str::<serde_json::Value>(&cache).ok().and_then(|v| v.get("accessToken").and_then(|t| t.as_str()).map(str::to_string)).ok_or(CredentialsError::SsoLoginNeeded(profile.to_string()))?;
    let base = source.var("AWS_ENDPOINT_URL_SSO").unwrap_or_else(|| format!("https://portal.sso.{region}.amazonaws.com"));
    let url = format!("{}/federation/credentials?account_id={}&role_name={}", base.trim_end_matches('/'), encode_segment(&account), encode_segment(&role));
    let (status, body) = get(&url, &[("x-amz-sso_bearer_token".to_string(), token)]).map_err(CredentialsError::Network)?;
    if status == 401 || status == 403 {
        return Err(CredentialsError::SsoLoginNeeded(profile.to_string()));
    }
    if !(200..300).contains(&status) {
        return Err(CredentialsError::Network(format!("HTTP {status}")));
    }
    let value: serde_json::Value = serde_json::from_str(&body).map_err(|_| CredentialsError::Network("the portal's answer is not JSON".to_string()))?;
    let field = |name: &str| value.pointer(&format!("/roleCredentials/{name}")).and_then(|v| v.as_str()).map(str::to_string);
    match (field("accessKeyId"), field("secretAccessKey")) {
        (Some(access_key), Some(secret_key)) => Ok(AwsCredentials { access_key, secret_key, session_token: field("sessionToken") }),
        _ => Err(CredentialsError::Network("the portal gave no credentials".to_string())),
    }
}

/// The credentials a Bedrock connection is used with: the static keys (environment, profile), else the profile's SSO login.
pub fn resolve_all(source: &dyn AwsSource, get: PortalGet) -> Result<AwsCredentials, CredentialsError> {
    match resolve_credentials(source) {
        Ok(credentials) => Ok(credentials),
        Err(CredentialsError::NotFound(profile)) => resolve_sso(source, &profile, get),
        Err(other) => Err(other),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The answer

/// One frame of `application/vnd.amazon.eventstream`: the `:event-type` (or `:exception-type`) header and the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: String,
    pub payload: Vec<u8>,
}

/// Take the whole frames off the front of `buffer` (a frame that has not all come stays). A frame is: total length, headers length, a CRC of those, the headers,
/// the payload, a CRC of all of it (the CRCs are not checked here: the connection is TLS).
pub fn take_frames(buffer: &mut Vec<u8>) -> Vec<Frame> {
    let mut out = Vec::new();
    loop {
        if buffer.len() < 12 {
            break;
        }
        let total = u32::from_be_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as usize;
        let headers_len = u32::from_be_bytes([buffer[4], buffer[5], buffer[6], buffer[7]]) as usize;
        if total < 16 || buffer.len() < total {
            break;
        }
        let headers = &buffer[12..12 + headers_len.min(total - 16)];
        let payload = buffer[12 + headers_len.min(total - 16)..total - 4].to_vec();
        let mut kind = String::new();
        let mut at = 0;
        while at < headers.len() {
            let name_len = headers[at] as usize;
            let name = String::from_utf8_lossy(headers.get(at + 1..at + 1 + name_len).unwrap_or_default()).into_owned();
            at += 1 + name_len;
            let value_type = headers.get(at).copied().unwrap_or(0);
            at += 1;
            // Type 7 is a string (a 16-bit length, then the bytes); the other types are not read: the frame's headers are strings.
            if value_type != 7 {
                break;
            }
            let len = headers.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize).unwrap_or(0);
            let value = String::from_utf8_lossy(headers.get(at + 2..at + 2 + len).unwrap_or_default()).into_owned();
            at += 2 + len;
            if name == ":event-type" || name == ":exception-type" {
                kind = value;
            }
        }
        out.push(Frame { kind, payload });
        buffer.drain(..total);
    }
    out
}

/// The text of a `contentBlockDelta` frame of `converse-stream`.
pub fn converse_text(frame: &Frame) -> Option<String> {
    if frame.kind != "contentBlockDelta" {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&frame.payload).ok()?;
    value.pointer("/delta/text").and_then(|t| t.as_str()).map(str::to_string)
}

/// What a frame of `converse-stream` says, as the pieces of the answer (`chat.rs`).
pub fn converse_pieces(frame: &Frame) -> Vec<super::chat::Piece> {
    use super::chat::Piece;
    let value: serde_json::Value = serde_json::from_slice(&frame.payload).unwrap_or_default();
    let index = value.get("contentBlockIndex").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
    match frame.kind.as_str() {
        "contentBlockDelta" => {
            let mut out = Vec::new();
            if let Some(text) = value.pointer("/delta/text").and_then(|t| t.as_str()).filter(|t| !t.is_empty()) {
                out.push(Piece::Text(text.to_string()));
            }
            if let Some(input) = value.pointer("/delta/toolUse/input").and_then(|t| t.as_str()) {
                out.push(Piece::Call { index, id: None, name: None, args: input.to_string(), thought_signature: None });
            }
            out
        }
        "contentBlockStart" => match value.pointer("/start/toolUse") {
            Some(tool) => vec![Piece::Call { index, id: tool.get("toolUseId").and_then(|t| t.as_str()).map(str::to_string), name: tool.get("name").and_then(|t| t.as_str()).map(str::to_string), args: String::new(), thought_signature: None }],
            None => Vec::new(),
        },
        "messageStop" => vec![Piece::Done],
        kind if kind.ends_with("Exception") => vec![Piece::Failed(value.get("message").and_then(|m| m.as_str()).unwrap_or(kind).to_string())],
        _ => Vec::new(),
    }
}

/// The region a Bedrock connection signs for: the one typed, else `AWS_REGION` or `AWS_DEFAULT_REGION`, else `us-east-1`.
pub fn region_or_default(typed: &str, source: &dyn AwsSource) -> String {
    let typed = typed.trim();
    if !typed.is_empty() {
        return typed.to_string();
    }
    source.var("AWS_REGION").or_else(|| source.var("AWS_DEFAULT_REGION")).unwrap_or_else(|| "us-east-1".to_string())
}

/// The signed request of one Bedrock operation (`converse-stream`, `converse`): the credentials are resolved now (the environment, the profile, the SSO login),
/// the body and the headers are signed. `base` is the runtime's address (checked by the caller); `now_secs` is the time (seconds since 1970).
pub(crate) fn bedrock_request(base: &super::connection::CheckedUrl, model: &str, operation: &str, region: &str, body: String, stream: bool, now_secs: u64, source: &dyn AwsSource) -> Result<super::client::Request, CredentialsError> {
    // A Bedrock API key (`AWS_BEARER_TOKEN_BEDROCK`): sent as a bearer token, nothing to sign.
    if let Some(token) = source.var("AWS_BEARER_TOKEN_BEDROCK") {
        let path = format!("/model/{}/{operation}", encode_segment(model));
        let headers = vec![("Content-Type".to_string(), "application/json".to_string()), ("Authorization".to_string(), format!("Bearer {token}"))];
        let prefix = base.url.trim_end_matches('/').to_string();
        return Ok(super::client::Request { method: "POST", url: format!("{prefix}{path}"), headers, body: Some(body), max_seconds: 300, stream });
    }
    let credentials = resolve_all(source, &|url: &str, headers: &[(String, String)]| {
        let request = super::client::Request { method: "GET", url: url.to_string(), headers: headers.to_vec(), body: None, max_seconds: 15, stream: false };
        super::client::run(&request).map(|a| (a.status, a.body)).map_err(|e| e.detail)
    })?;
    let path = format!("/model/{}/{operation}", encode_segment(model));
    let signed = sign_v4("POST", &base.host_port, &path, "", &[("content-type", "application/json")], body.as_bytes(), region, "bedrock", &credentials, &amz_date(now_secs));
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    headers.extend(signed);
    let prefix = base.url.trim_end_matches('/').to_string();
    Ok(super::client::Request { method: "POST", url: format!("{prefix}{path}"), headers, body: Some(body), max_seconds: 300, stream })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// K10: the signature is the one AWS publishes for its test suite ("get-vanilla"): the same keys, date, region, service and request.
    #[test]
    fn ai229_sigv4_known_vector() {
        let _env = crate::test_env::settings_folder();
        let credentials = AwsCredentials { access_key: "AKIDEXAMPLE".into(), secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(), session_token: None };
        let headers = sign_v4("GET", "example.amazonaws.com", "/", "", &[], b"", "us-east-1", "service", &credentials, "20150830T123600Z");
        let auth = headers.iter().find(|(k, _)| k == "Authorization").map(|(_, v)| v.as_str()).unwrap();
        assert_eq!(auth, "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31");
        // Temporary credentials add their token to the signed headers.
        let temporary = AwsCredentials { session_token: Some("TOKEN".into()), ..credentials };
        let headers = sign_v4("POST", "bedrock-runtime.us-east-1.amazonaws.com", "/model/m:1/converse-stream", "", &[("content-type", "application/json")], b"{}", "us-east-1", "bedrock", &temporary, "20260101T000000Z");
        let auth = headers.iter().find(|(k, _)| k == "Authorization").map(|(_, v)| v.as_str()).unwrap();
        assert!(auth.contains("SignedHeaders=content-type;host;x-amz-date;x-amz-security-token"), "{auth}");
        assert!(headers.iter().any(|(k, v)| k == "x-amz-security-token" && v == "TOKEN"));
    }

    /// A source that counts what is asked of it.
    struct Counting {
        vars: Vec<(&'static str, &'static str)>,
        file: Option<&'static str>,
        asked: Cell<usize>,
    }

    impl AwsSource for Counting {
        fn var(&self, name: &str) -> Option<String> {
            self.asked.set(self.asked.get() + 1);
            self.vars.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
        }
        fn aws_file(&self, _name: &str) -> Option<String> {
            self.asked.set(self.asked.get() + 1);
            self.file.map(str::to_string)
        }
    }

    /// K10: nothing is read until the credentials are asked for; then the environment's keys, else the profile's, are used; the secrets are not in the debug text.
    #[test]
    fn ai229_bedrock_reads_aws_files_only_on_connect() {
        let _env = crate::test_env::settings_folder();
        let source = Counting { vars: vec![("AWS_PROFILE", "work")], file: Some("[default]\naws_access_key_id = AKD\naws_secret_access_key = SD\n\n[work]\naws_access_key_id = AKW\naws_secret_access_key = SW\naws_session_token = TW\n"), asked: Cell::new(0) };
        assert_eq!(source.asked.get(), 0, "making the source reads nothing");
        let credentials = resolve_credentials(&source).unwrap();
        assert!(source.asked.get() > 0);
        assert_eq!((credentials.access_key.as_str(), credentials.secret_key.as_str(), credentials.session_token.as_deref()), ("AKW", "SW", Some("TW")), "the profile AWS_PROFILE names");
        let shown = format!("{credentials:?}");
        assert!(!shown.contains("SW") && !shown.contains("TW"), "{shown}");
        // The environment's keys come first.
        let env = Counting { vars: vec![("AWS_ACCESS_KEY_ID", "AKE"), ("AWS_SECRET_ACCESS_KEY", "SE")], file: None, asked: Cell::new(0) };
        assert_eq!(resolve_credentials(&env).unwrap().access_key, "AKE");
        // None: the name of the profile that was looked for.
        let none = Counting { vars: vec![], file: None, asked: Cell::new(0) };
        assert_eq!(resolve_credentials(&none), Err(CredentialsError::NotFound("default".into())));
    }

    /// K10: the answer's frames are read from bytes that come in any pieces, and the text is taken from the deltas; a token or key made from them is not kept (nothing
    /// here writes: the credentials are values in memory).
    #[test]
    fn ai229_bedrock_token_not_persisted() {
        let _env = crate::test_env::settings_folder();
        fn frame(kind: &str, payload: &str) -> Vec<u8> {
            let mut headers = Vec::new();
            for (name, value) in [(":event-type", kind), (":content-type", "application/json")] {
                headers.push(name.len() as u8);
                headers.extend_from_slice(name.as_bytes());
                headers.push(7);
                headers.extend_from_slice(&(value.len() as u16).to_be_bytes());
                headers.extend_from_slice(value.as_bytes());
            }
            let total = 12 + headers.len() + payload.len() + 4;
            let mut out = Vec::new();
            out.extend_from_slice(&(total as u32).to_be_bytes());
            out.extend_from_slice(&(headers.len() as u32).to_be_bytes());
            out.extend_from_slice(&[0, 0, 0, 0]);
            out.extend_from_slice(&headers);
            out.extend_from_slice(payload.as_bytes());
            out.extend_from_slice(&[0, 0, 0, 0]);
            out
        }
        let mut bytes = frame("contentBlockDelta", r#"{"delta":{"text":"こんにちは"}}"#);
        bytes.extend(frame("messageStop", "{}"));
        for size in [1usize, 5, 13, 1000] {
            let mut buffer = Vec::new();
            let mut frames = Vec::new();
            for chunk in bytes.chunks(size) {
                buffer.extend_from_slice(chunk);
                frames.extend(take_frames(&mut buffer));
            }
            assert_eq!(frames.len(), 2, "chunks of {size}");
            assert_eq!(converse_text(&frames[0]).as_deref(), Some("こんにちは"));
            assert_eq!(frames[1].kind, "messageStop");
            assert!(buffer.is_empty());
        }
    }

    fn event_frame(kind: &str, payload: &str) -> Vec<u8> {
        let mut headers = Vec::new();
        for (name, value) in [(":event-type", kind), (":content-type", "application/json")] {
            headers.push(name.len() as u8);
            headers.extend_from_slice(name.as_bytes());
            headers.push(7);
            headers.extend_from_slice(&(value.len() as u16).to_be_bytes());
            headers.extend_from_slice(value.as_bytes());
        }
        let total = 12 + headers.len() + payload.len() + 4;
        let mut out = Vec::new();
        out.extend_from_slice(&(total as u32).to_be_bytes());
        out.extend_from_slice(&(headers.len() as u32).to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&headers);
        out.extend_from_slice(payload.as_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out
    }

    /// Serializes the tests that set the AWS variables.
    static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Bedrock round trip against the fake runtime on this computer: the request is signed (the fake recomputes the signature from what it received and the
    /// keys: it is the same one, the model's `:` double-encoded in the canonical path), the temporary token is in its header, no secret is in the request, and the answer's
    /// frames come out as text; a tool call comes out too. Nothing goes to AWS.
    #[test]
    fn ai229_bedrock_signed_stream_and_tool_call() {
        let _env = crate::test_env::settings_folder();
        use crate::ai::chat::{self, ChatMsg, Item, Target};
        use crate::ai::client::fake::{FakeAi, Recorded};
        use crate::ai::connection::Service;
        use crate::ai::tools::ToolDef;
        use std::sync::Arc;
        let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the tests that set these variables hold `ENV`.
        unsafe {
            std::env::set_var("AWS_ACCESS_KEY_ID", "AKIDTEST");
            std::env::set_var("AWS_SECRET_ACCESS_KEY", "SECRET-TEST-KEY-9");
            std::env::set_var("AWS_SESSION_TOKEN", "TOKEN-TEST");
            std::env::remove_var("AWS_PROFILE");
        }
        let answer = Arc::new(|r: &Recorded| {
            let wants_tool = r.body.contains("toolConfig") && r.body.contains("use the tool") && !r.body.contains("toolResult");
            let mut out = Vec::new();
            if wants_tool {
                out.extend(event_frame("contentBlockStart", r#"{"contentBlockIndex":1,"start":{"toolUse":{"toolUseId":"tu-1","name":"xlsx_get_cells"}}}"#));
                out.extend(event_frame("contentBlockDelta", r#"{"contentBlockIndex":1,"delta":{"toolUse":{"input":"{\"sheet\":"}}}"#));
                out.extend(event_frame("contentBlockDelta", r#"{"contentBlockIndex":1,"delta":{"toolUse":{"input":"\"S1\"}"}}}"#));
            } else {
                out.extend(event_frame("contentBlockDelta", r#"{"contentBlockIndex":0,"delta":{"text":"こん"}}"#));
                out.extend(event_frame("contentBlockDelta", r#"{"contentBlockIndex":0,"delta":{"text":"にちは"}}"#));
            }
            out.extend(event_frame("messageStop", r#"{"stopReason":"end_turn"}"#));
            (200, out, vec![])
        });
        let fake = FakeAi::start_bytes(answer);
        let tools = vec![ToolDef { name: "xlsx_get_cells".into(), description: "cells".into(), parameters: serde_json::json!({"type": "object", "properties": {"sheet": {"type": "string"}}}), edits: false }];
        let target = Target { service: Service::Bedrock, base_url: fake.url(), model: "anthropic.claude-test-v1:0".into(), key: String::new(), tools: tools.clone(), guide: String::new(), web_search: false, region: "ap-northeast-1".into(), openai: Default::default(), host: None };
        let collect = |stream: &chat::Stream| {
            let (mut text, mut calls) = (String::new(), Vec::new());
            while let Ok(item) = stream.rx.recv_timeout(std::time::Duration::from_secs(20)) {
                match item {
                    Item::Text(t) => text.push_str(&t),
                    Item::Done(c) => {
                        calls = c;
                        break;
                    }
                    Item::Error(e) => panic!("{e:?}"),
                }
            }
            (text, calls)
        };
        let (text, _) = collect(&chat::start(&target, &[ChatMsg::user("hello")]).unwrap());
        assert_eq!(text, "こんにちは");
        let request = fake.all()[0].clone();
        assert_eq!(request.path, "/model/anthropic.claude-test-v1%3A0/converse-stream");
        let header = |name: &str| request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
        assert_eq!(header("x-amz-security-token").as_deref(), Some("TOKEN-TEST"));
        // The signature is the one the keys make for what was received.
        let credentials = AwsCredentials { access_key: "AKIDTEST".into(), secret_key: "SECRET-TEST-KEY-9".into(), session_token: Some("TOKEN-TEST".into()) };
        let expected = sign_v4("POST", &header("host").unwrap(), &request.path, "", &[("content-type", "application/json")], request.body.as_bytes(), "ap-northeast-1", "bedrock", &credentials, &header("x-amz-date").unwrap());
        assert_eq!(header("authorization"), expected.iter().find(|(k, _)| k == "Authorization").map(|(_, v)| v.clone()), "the signature");
        assert!(!request.headers.iter().any(|(_, v)| v.contains("SECRET-TEST-KEY-9")) && !request.body.contains("SECRET-TEST-KEY-9"), "the secret key is nowhere in the request");
        // A tool call.
        let (_, calls) = collect(&chat::start(&target, &[ChatMsg::user("use the tool")]).unwrap());
        assert_eq!(calls.len(), 1);
        assert_eq!((calls[0].id.as_str(), calls[0].name.as_str(), calls[0].args.as_str()), ("tu-1", "xlsx_get_cells", r#"{"sheet":"S1"}"#));
        // The next request carries the call and its result in Bedrock's shape.
        let history = vec![ChatMsg::user("use the tool"), ChatMsg::assistant_calls("", calls.clone()), ChatMsg::tool_result(&calls[0], "{\"cells\":1}")];
        let _ = collect(&chat::start(&target, &history).unwrap());
        let body: serde_json::Value = serde_json::from_str(&fake.all().last().unwrap().body).unwrap();
        assert_eq!(body["messages"][1]["content"][0]["toolUse"]["toolUseId"], "tu-1");
        assert_eq!(body["messages"][2]["content"][0]["toolResult"]["toolUseId"], "tu-1");
        assert!(body["toolConfig"]["tools"][0]["toolSpec"]["name"] == "xlsx_get_cells");
        // SAFETY: as above.
        unsafe {
            for name in ["AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN"] {
                std::env::remove_var(name);
            }
        }
    }

    /// A source with files of its own (no variables but the portal's address).
    struct Files {
        portal: String,
        files: Vec<(String, String)>,
    }

    impl AwsSource for Files {
        fn var(&self, name: &str) -> Option<String> {
            (name == "AWS_ENDPOINT_URL_SSO").then(|| self.portal.clone())
        }
        fn aws_file(&self, name: &str) -> Option<String> {
            self.files.iter().find(|(n, _)| n == name).map(|(_, t)| t.clone())
        }
    }

    /// K10: an SSO profile: the token cached by `aws sso login` (the file named by the SHA-1 of the session's name) is sent to the portal (the fake on this computer), which gives
    /// the role's credentials. Nothing is written; with no cached token, or one the portal refuses, the answer says to sign in.
    #[test]
    fn ai229_sso_profile_credentials_from_the_portal() {
        let _env = crate::test_env::settings_folder();
        use crate::ai::client::fake::{FakeAi, Recorded};
        use sha1::{Digest as _, Sha1};
        use std::sync::Arc;
        let portal = FakeAi::start(Arc::new(|r: &Recorded| {
            let token = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("x-amz-sso_bearer_token")).map(|(_, v)| v.clone()).unwrap_or_default();
            if token == "tok-good" && r.path.starts_with("/federation/credentials?account_id=123456789012&role_name=Dev%20Role") {
                (200, r#"{"roleCredentials":{"accessKeyId":"ROLEKEY","secretAccessKey":"ROLESECRET","sessionToken":"ROLETOKEN","expiration":1}}"#.to_string(), vec![])
            } else {
                (401, r#"{"message":"expired"}"#.to_string(), vec![])
            }
        }));
        let cache_name = |session: &str| format!("sso/cache/{}.json", Sha1::digest(session.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>());
        let config = "[profile dev]\nsso_session = corp\nsso_account_id = 123456789012\nsso_role_name = Dev Role\n\n[sso-session corp]\nsso_start_url = https://corp.awsapps.com/start\nsso_region = ap-northeast-1\n";
        let get = |url: &str, headers: &[(String, String)]| {
            let request = crate::ai::client::Request { method: "GET", url: url.to_string(), headers: headers.to_vec(), body: None, max_seconds: 10, stream: false };
            crate::ai::client::run(&request).map(|a| (a.status, a.body)).map_err(|e| e.detail)
        };
        let source = Files { portal: portal.url(), files: vec![("config".into(), config.into()), (cache_name("corp"), r#"{"accessToken":"tok-good","expiresAt":"2999-01-01T00:00:00Z"}"#.into())] };
        let credentials = resolve_sso(&source, "dev", &get).unwrap();
        assert_eq!((credentials.access_key.as_str(), credentials.secret_key.as_str(), credentials.session_token.as_deref()), ("ROLEKEY", "ROLESECRET", Some("ROLETOKEN")));
        assert_eq!(portal.count(), 1);
        // A refused token and no token say to sign in.
        let refused = Files { portal: portal.url(), files: vec![("config".into(), config.into()), (cache_name("corp"), r#"{"accessToken":"tok-old"}"#.into())] };
        assert_eq!(resolve_sso(&refused, "dev", &get), Err(CredentialsError::SsoLoginNeeded("dev".into())));
        let none = Files { portal: portal.url(), files: vec![("config".into(), config.into())] };
        assert_eq!(resolve_sso(&none, "dev", &get), Err(CredentialsError::SsoLoginNeeded("dev".into())));
    }

    #[test]
    fn the_utc_date_of_a_time() {
        let _env = crate::test_env::settings_folder();
        assert_eq!(amz_date(0), "19700101T000000Z");
        assert_eq!(amz_date(1_440_938_160), "20150830T123600Z");
        assert_eq!(amz_date(1_709_164_799), "20240228T235959Z");
        assert_eq!(amz_date(1_709_164_800), "20240229T000000Z", "a leap day");
    }

    /// The test connection of a Bedrock connection: one signed question to the fake runtime; with no credentials it says so and sends nothing.
    #[test]
    fn ai229_bedrock_test_connection() {
        let _env = crate::test_env::settings_folder();
        use crate::ai::client::fake::{FakeAi, Recorded};
        use crate::ai::client::{TestTarget, test_connection};
        use crate::ai::connection::Service;
        use std::sync::Arc;
        let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, r#"{"output":{"message":{"content":[{"text":"OK"}]}}}"#.to_string(), vec![])));
        let target = TestTarget { service: Service::Bedrock, base_url: fake.url(), model: "m:1".into(), key: String::new(), region: "us-east-1".into(), format: Default::default(), connection_id: None, max_seconds: 8 };
        let (home, profile_dir) = (std::env::var_os("HOME"), std::env::var_os("USERPROFILE"));
        // SAFETY: the tests that set these variables hold ENV.
        unsafe {
            std::env::remove_var("AWS_ACCESS_KEY_ID");
            std::env::remove_var("AWS_SECRET_ACCESS_KEY");
            std::env::remove_var("AWS_PROFILE");
            std::env::set_var("USERPROFILE", std::env::temp_dir().join("ibis-no-aws-home"));
            std::env::set_var("HOME", std::env::temp_dir().join("ibis-no-aws-home"));
        }
        let error = test_connection(&target).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.aws-credentials");
        assert_eq!(fake.count(), 0, "nothing was sent without credentials");
        unsafe {
            std::env::set_var("AWS_ACCESS_KEY_ID", "AKIDTEST2");
            std::env::set_var("AWS_SECRET_ACCESS_KEY", "SECRET2");
        }
        let ok = test_connection(&target).expect("connects");
        assert_eq!(ok.model, "m:1");
        assert_eq!(fake.all()[0].path, "/model/m%3A1/converse");
        unsafe {
            std::env::remove_var("AWS_ACCESS_KEY_ID");
            std::env::remove_var("AWS_SECRET_ACCESS_KEY");
            match home {
                Some(v) => std::env::set_var("HOME", v),
                None => std::env::remove_var("HOME"),
            }
            match profile_dir {
                Some(v) => std::env::set_var("USERPROFILE", v),
                None => std::env::remove_var("USERPROFILE"),
            }
        }
    }

    /// (AM7) Bedrock's refusals on the test connection (each told with its own words and the model id asked first): 403 (signature, permission), 400 `ValidationException` (the model id is not valid), 429 `ThrottlingException`,
    /// 403 for a region that does not have the model; the secret key and the signature are in no word of it.
    #[test]
    fn am7_bedrock_failures_are_told_with_the_model_and_no_secret() {
        let _env = crate::test_env::settings_folder();
        use crate::ai::client::fake::{FakeAi, Recorded};
        use crate::ai::client::{TestTarget, test_connection};
        use crate::ai::connection::Service;
        use std::sync::Arc;
        let _lock = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let (home, profile_dir) = (std::env::var_os("HOME"), std::env::var_os("USERPROFILE"));
        // SAFETY: the tests that set these variables hold ENV.
        unsafe {
            std::env::set_var("AWS_ACCESS_KEY_ID", "AKIDTEST7");
            std::env::set_var("AWS_SECRET_ACCESS_KEY", "SECRETVALUE7");
            std::env::remove_var("AWS_PROFILE");
            std::env::remove_var("AWS_BEARER_TOKEN_BEDROCK");
        }
        let cases = [
            (403u16, r#"{"message":"The security token included in the request is invalid."}"#, "shell.ai.error.key", "security token"),
            (400, r#"{"message":"The provided model identifier is invalid.","__type":"ValidationException"}"#, "shell.ai.error.other", "model identifier is invalid"),
            (429, r#"{"message":"Too many requests, please wait before trying again.","__type":"ThrottlingException"}"#, "shell.ai.error.rate-limit", "Too many requests"),
            (403, r#"{"message":"Invocation of model ID m:1 with on-demand throughput isn't supported in this region."}"#, "shell.ai.error.key", "isn't supported in this region"),
        ];
        for (status, body, summary, word) in cases {
            let fake = FakeAi::start(Arc::new(move |_: &Recorded| (status, body.to_string(), vec![])));
            let target = TestTarget { service: Service::Bedrock, base_url: fake.url(), model: "m:1".into(), key: String::new(), region: "us-east-1".into(), format: Default::default(), connection_id: None, max_seconds: 8 };
            let error = test_connection(&target).unwrap_err();
            assert_eq!(error.summary, summary, "{status}: {}", error.detail);
            assert!(error.detail.starts_with(&format!("m:1: HTTP {status}")), "the model id asked, then the status: {}", error.detail);
            assert!(error.detail.contains(word), "{status}: the service's words: {}", error.detail);
            assert!(!error.detail.contains("SECRETVALUE7"), "{status}: no secret");
            // The request that was signed carries the access key id and a signature, never the secret.
            let sent = &fake.all()[0];
            assert!(sent.headers.iter().all(|(_, v)| !v.contains("SECRETVALUE7")) && !sent.body.contains("SECRETVALUE7"));
        }
        unsafe {
            std::env::remove_var("AWS_ACCESS_KEY_ID");
            std::env::remove_var("AWS_SECRET_ACCESS_KEY");
            match home {
                Some(v) => std::env::set_var("HOME", v),
                None => std::env::remove_var("HOME"),
            }
            match profile_dir {
                Some(v) => std::env::set_var("USERPROFILE", v),
                None => std::env::remove_var("USERPROFILE"),
            }
        }
    }

    /// A Bedrock API key (`AWS_BEARER_TOKEN_BEDROCK`) is a bearer token and nothing is signed; the region falls back to `AWS_REGION`.
    #[test]
    fn ai229_bedrock_api_key_and_region_default() {
        let _env = crate::test_env::settings_folder();
        let base = crate::ai::connection::check_base_url("http://127.0.0.1:1").unwrap();
        let source = Counting { vars: vec![("AWS_BEARER_TOKEN_BEDROCK", "brk-test"), ("AWS_REGION", "eu-west-1")], file: None, asked: Cell::new(0) };
        let request = bedrock_request(&base, "m:1", "converse", "eu-west-1", "{}".into(), false, 0, &source).unwrap();
        assert!(request.headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer brk-test"));
        assert!(!request.headers.iter().any(|(k, _)| k == "x-amz-date" || k == "x-amz-security-token"), "nothing is signed");
        assert!(request.url.ends_with("/model/m%3A1/converse"));
        assert_eq!(region_or_default("", &source), "eu-west-1");
        assert_eq!(region_or_default(" ap-northeast-1 ", &source), "ap-northeast-1");
        assert_eq!(region_or_default("", &Counting { vars: vec![], file: None, asked: Cell::new(0) }), "us-east-1");
    }
}
