// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Where an OpenID4VP `direct_post` may send a vp_token (K0072 R10): `https://` with a host and no user information, or `http://` to the loopback
//! address only (a verifier on this computer, for testing). Moved from masanork's `vc_transport.rs`; the errors are codes, and the screen words
//! them in the user's language (R15).

/// A `response_uri` that may be sent to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedDirectPostUri {
    pub uri: String,
    /// `http://` to this computer (127.0.0.1, localhost or [::1]).
    pub is_loopback: bool,
}

/// Why a `response_uri` is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectPostUriError {
    Empty,
    TooLong,
    /// A control character, a space, a quote or a backslash.
    BadCharacter,
    /// No host, a user name or password (`user:pass@`), or a port without a host.
    BadHost,
    /// `http://` to a computer other than this one.
    NotEncrypted,
    /// Neither `https://` nor `http://`.
    NotHttp,
}

/// The longest `response_uri` accepted.
const MAX_LENGTH: usize = 2048;

/// Checks `raw` before anything is sent to it.
pub fn validate_direct_post_uri(raw: &str) -> Result<ValidatedDirectPostUri, DirectPostUriError> {
    let uri = raw.trim();
    if uri.is_empty() {
        return Err(DirectPostUriError::Empty);
    }
    if uri.len() > MAX_LENGTH {
        return Err(DirectPostUriError::TooLong);
    }
    if uri.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '\'' || c == '\\') {
        return Err(DirectPostUriError::BadCharacter);
    }
    let authority_of = |rest: &str| rest.split(['/', '?', '#']).next().unwrap_or("").to_string();
    if let Some(rest) = uri.strip_prefix("https://") {
        let authority = authority_of(rest);
        if authority.is_empty() || authority.contains('@') || authority.starts_with(':') {
            return Err(DirectPostUriError::BadHost);
        }
        return Ok(ValidatedDirectPostUri { uri: uri.to_string(), is_loopback: false });
    }
    if let Some(rest) = uri.strip_prefix("http://") {
        let authority = authority_of(rest);
        if authority.is_empty() || authority.contains('@') {
            return Err(DirectPostUriError::BadHost);
        }
        if is_loopback_authority(&authority) {
            return Ok(ValidatedDirectPostUri { uri: uri.to_string(), is_loopback: true });
        }
        return Err(DirectPostUriError::NotEncrypted);
    }
    Err(DirectPostUriError::NotHttp)
}

fn is_loopback_authority(authority: &str) -> bool {
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        authority == *host
            || authority
                .strip_prefix(host)
                .and_then(|rest| rest.strip_prefix(':'))
                .is_some_and(|port| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok())
    })
}
