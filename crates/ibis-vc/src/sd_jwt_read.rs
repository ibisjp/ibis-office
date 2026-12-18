// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one reader of a compact SD-JWT (RFC 9901), for the verifier's side (`parse_sd_jwt`, `verify_sd_jwt`) and the holder's (`present_existing_sd_jwt`): the form with its `~`, what a
//! Disclosure may be, and the walk that puts each Disclosure where its digest is (section 7.1, steps 3 and 4). What breaks a rule of section 7.1 is refused here, so both sides refuse the
//! same credentials (#444).

use std::collections::{BTreeMap, BTreeSet};

use crate::sd_jwt::{base64url_decode, base64url_encode, sha256};
use crate::sd_jwt_binding::ClaimValue;
use crate::sd_jwt_import::ParsedClaim;

/// The depth where the walk stops: a Disclosure can hold the digest of another, so the depth of one JSON text (64, `ClaimValue::parse_json`) does not bound it.
const MAX_DEPTH: usize = 64;

/// One Disclosure as it was sent.
pub(crate) struct Disclosure<'a> {
    pub encoded: &'a str,
    digest: String,
    /// The claim's name (three elements); `None` for an element of an array (two elements).
    name: Option<String>,
    pub value: ClaimValue,
}

/// `<JWT>~<Disclosure>~…~[<KB-JWT>]`, read.
pub(crate) struct CompactSdJwt<'a> {
    pub issuer_jwt: &'a str,
    /// `<header>.<payload>` and the signature, still in Base64url.
    pub signing_input: &'a str,
    pub signature: &'a str,
    /// [`jws_algorithm`] of the header.
    pub alg: Option<String>,
    pub payload: BTreeMap<String, ClaimValue>,
    pub disclosures: Vec<Disclosure<'a>>,
    /// All of it up to the last `~`: what the `sd_hash` of the Key Binding JWT is made from.
    pub without_key_binding: &'a str,
    pub key_binding: Option<&'a str>,
}

/// The JSON of a Base64url part.
pub(crate) fn json_part(part: &str) -> Result<ClaimValue, String> {
    let bytes = base64url_decode(part).ok_or_else(|| "invalid base64url".to_string())?;
    ClaimValue::parse_json(std::str::from_utf8(&bytes).map_err(|_| "not UTF-8".to_string())?)
}

/// The three parts of a compact JWS.
pub(crate) fn jws_segments(jws: &str) -> Option<[&str; 3]> {
    let mut parts = jws.split('.');
    let segments = [parts.next()?, parts.next()?, parts.next()?];
    parts.next().is_none().then_some(segments)
}

/// The `alg` a JWS is checked with: none when the header has a `crit`, in its form or not. It names what must be understood for the signature to mean anything (RFC 7515 section 4.1.11),
/// and no extension is understood here (#444).
pub(crate) fn jws_algorithm(header: &BTreeMap<String, ClaimValue>) -> Option<&str> {
    if header.contains_key("crit") { None } else { header.get("alg")?.as_str() }
}

/// Reads the compact form (RFC 9901 section 4): every part there, no blank inside, the last `~` there. Blanks around what was pasted do not matter.
pub(crate) fn read_compact(compact: &str) -> Result<CompactSdJwt<'_>, String> {
    let compact = compact.trim();
    if compact.contains(char::is_whitespace) {
        return Err("a blank inside the SD-JWT".into());
    }
    let last = compact.rfind('~').ok_or("the SD-JWT has no `~`")?;
    let (without_key_binding, key_binding) = compact.split_at(last + 1);
    let key_binding = (!key_binding.is_empty()).then_some(key_binding);
    if key_binding.is_some_and(|kb| !kb.contains('.')) {
        return Err("the last `~` is missing".into());
    }
    let mut parts = without_key_binding[..last].split('~');
    let issuer_jwt = parts.next().unwrap_or_default();
    let [header, payload, signature] = jws_segments(issuer_jwt).ok_or("the issuer's JWT must have 3 segments")?;
    let header = json_part(header).map_err(|e| format!("the issuer's JWT header: {e}"))?;
    let alg = jws_algorithm(header.as_object().ok_or("the issuer's JWT header must be a JSON object")?).map(str::to_string);
    let ClaimValue::Object(payload_members) = json_part(payload).map_err(|e| format!("the issuer's JWT payload: {e}"))? else {
        return Err("the issuer's JWT payload must be a JSON object".into());
    };
    let disclosures = parts.enumerate().map(|(n, part)| read_disclosure(part).map_err(|e| format!("disclosure #{n}: {e}"))).collect::<Result<_, _>>()?;
    Ok(CompactSdJwt {
        issuer_jwt,
        signing_input: &issuer_jwt[..issuer_jwt.len() - signature.len() - 1],
        signature,
        alg,
        payload: payload_members,
        disclosures,
        without_key_binding,
        key_binding,
    })
}

/// A Disclosure: `[salt, name, value]` or `[salt, value]`, the salt and the name strings, the name neither `_sd` nor `...`.
fn read_disclosure(encoded: &str) -> Result<Disclosure<'_>, String> {
    let ClaimValue::Array(mut elements) = json_part(encoded)? else {
        return Err("must be a JSON array".into());
    };
    if !(2..=3).contains(&elements.len()) {
        return Err(format!("must have 2 or 3 elements, got {}", elements.len()));
    }
    let value = elements.pop().expect("2 or 3 elements");
    if elements[0].as_str().is_none() {
        return Err("the salt must be a string".into());
    }
    let name = match elements.get(1) {
        None => None,
        Some(name) => Some(name.as_str().ok_or("the claim name must be a string")?.to_string()),
    };
    if name.as_deref().is_some_and(|name| matches!(name, "_sd" | "...")) {
        return Err("a claim cannot have a reserved name".into());
    }
    Ok(Disclosure { encoded, digest: base64url_encode(&sha256(encoded.as_bytes())), name, value })
}

/// A Disclosure that a digest refers to, by a claim's path.
pub(crate) struct Placed {
    /// Its place in `CompactSdJwt::disclosures`, and those it is inside of.
    pub disclosure: usize,
    pub ancestors: Vec<usize>,
    pub path: String,
}

/// What the credential says, each Disclosure in its place.
pub(crate) struct Resolved {
    /// The members at the top, the disclosed ones too (`exp`, `nbf`, `cnf`…).
    pub members: BTreeMap<String, ClaimValue>,
    pub claims: Vec<ParsedClaim>,
    pub placed: Vec<Placed>,
    pub digests_total: usize,
    pub digests_verified: usize,
    /// Disclosures no digest refers to, and those sent more than once.
    pub unreferenced: usize,
    pub repeated: usize,
}

/// Puts every Disclosure where its digest is. `Err`: a digest is there twice (withheld ones too), a name is there twice in an object, or an `_sd` or a `...` is not in its form.
pub(crate) fn resolve(payload: &BTreeMap<String, ClaimValue>, disclosures: &[Disclosure<'_>]) -> Result<Resolved, String> {
    let mut by_digest = BTreeMap::new();
    let mut repeated = 0;
    for (n, disclosure) in disclosures.iter().enumerate() {
        if by_digest.insert(disclosure.digest.as_str(), n).is_some() {
            repeated += 1;
        }
    }
    let mut walk = Walk { disclosures, by_digest, seen: BTreeSet::new(), members: BTreeMap::new(), claims: Vec::new(), placed: Vec::new(), digests_total: 0, digests_verified: 0 };
    walk.object(payload, &[], &[], 0)?;
    Ok(Resolved {
        members: walk.members,
        claims: walk.claims,
        placed: walk.placed,
        digests_total: walk.digests_total,
        digests_verified: walk.digests_verified,
        // (What a digest refers to is taken out of `by_digest`.)
        unreferenced: walk.by_digest.len(),
        repeated,
    })
}

struct Walk<'a> {
    disclosures: &'a [Disclosure<'a>],
    by_digest: BTreeMap<&'a str, usize>,
    seen: BTreeSet<String>,
    members: BTreeMap<String, ClaimValue>,
    claims: Vec<ParsedClaim>,
    placed: Vec<Placed>,
    digests_total: usize,
    digests_verified: usize,
}

/// Whether an `_sd` or a `...` is somewhere in the value.
// limit-ok: walks one JSON text's value, which `ClaimValue::parse_json` stops at 64 levels
fn has_digests(value: &ClaimValue) -> bool {
    match value {
        ClaimValue::Object(map) => map.iter().any(|(name, v)| matches!(name.as_str(), "_sd" | "...") || has_digests(v)),
        ClaimValue::Array(items) => items.iter().any(has_digests),
        _ => false,
    }
}

fn deeper(depth: usize) -> Result<usize, String> {
    if depth >= MAX_DEPTH { Err("SD-JWT claim nesting limit exceeded".into()) } else { Ok(depth + 1) }
}

impl<'a> Walk<'a> {
    /// The Disclosure `digest` refers to, if it was sent: one with a name in an `_sd`, one without in an array.
    fn refer(&mut self, digest: &ClaimValue, named: bool) -> Result<Option<usize>, String> {
        let digest = digest.as_str().ok_or("a digest must be a string")?;
        if !self.seen.insert(digest.to_string()) {
            return Err("a digest is in the SD-JWT more than once".into());
        }
        self.digests_total += 1;
        let Some(n) = self.by_digest.remove(digest) else { return Ok(None) };
        if self.disclosures[n].name.is_some() != named {
            return Err("a disclosure is not of the kind its place asks for".into());
        }
        self.digests_verified += 1;
        Ok(Some(n))
    }

    /// The Disclosures of an object's `_sd`, with their names: none that the object already has.
    fn disclosed(&mut self, object: &BTreeMap<String, ClaimValue>) -> Result<Vec<(usize, &'a str, &'a ClaimValue)>, String> {
        if object.contains_key("...") {
            return Err("`...` is only for an element of an array".into());
        }
        let Some(digests) = object.get("_sd") else { return Ok(Vec::new()) };
        let mut found: Vec<(usize, &str, &ClaimValue)> = Vec::new();
        let mut names = BTreeSet::new();
        for digest in digests.as_array().ok_or("`_sd` must be an array")? {
            let Some(n) = self.refer(digest, true)? else { continue };
            let disclosure = &self.disclosures[n];
            let name = disclosure.name.as_deref().unwrap_or_default();
            if object.contains_key(name) || !names.insert(name) {
                return Err(format!("the claim `{name}` is there twice"));
            }
            found.push((n, name, &disclosure.value));
        }
        Ok(found)
    }

    /// The claims of an object at `path`, one for each member that is no object, with the Disclosures in their places.
    fn object(&mut self, object: &BTreeMap<String, ClaimValue>, path: &[String], ancestors: &[usize], depth: usize) -> Result<(), String> {
        let depth = deeper(depth)?;
        for (name, value) in object {
            if matches!(name.as_str(), "_sd" | "_sd_alg") {
                continue;
            }
            // The members of the JWT itself are not claims of the sheet.
            if path.is_empty() && matches!(name.as_str(), "cnf" | "iat" | "exp" | "nbf" | "jti") {
                let value = self.value(value, depth)?;
                self.members.insert(name.clone(), value);
                continue;
            }
            let path = joined(path, name);
            match value {
                ClaimValue::Object(child) if !child.is_empty() => self.object(child, &path, ancestors, depth)?,
                other => {
                    let value = self.value(other, depth)?;
                    self.claims.push(claim(path, value, false));
                }
            }
        }
        for (n, name, value) in self.disclosed(object)? {
            let top = path.is_empty();
            let path = joined(path, name);
            self.placed.push(Placed { disclosure: n, ancestors: ancestors.to_vec(), path: path.join(".") });
            if top {
                self.members.insert(name.to_string(), value.clone());
            }
            match value {
                ClaimValue::Object(child) if has_digests(value) => {
                    let inside: Vec<usize> = ancestors.iter().copied().chain([n]).collect();
                    self.object(child, &path, &inside, depth)?;
                }
                other => {
                    let value = self.value(other, depth)?;
                    self.claims.push(claim(path, value, true));
                }
            }
        }
        Ok(())
    }

    /// A value with the Disclosures in their places: what is withheld leaves no mark.
    fn value(&mut self, value: &ClaimValue, depth: usize) -> Result<ClaimValue, String> {
        let depth = deeper(depth)?;
        match value {
            ClaimValue::Object(object) => {
                let mut out = BTreeMap::new();
                for (name, value) in object.iter().filter(|(name, _)| name.as_str() != "_sd") {
                    out.insert(name.clone(), self.value(value, depth)?);
                }
                for (_, name, value) in self.disclosed(object)? {
                    out.insert(name.to_string(), self.value(value, depth)?);
                }
                Ok(ClaimValue::Object(out))
            }
            ClaimValue::Array(items) => {
                let mut out = Vec::new();
                for item in items {
                    match item.as_object().and_then(|object| Some((object.len(), object.get("...")?))) {
                        None => out.push(self.value(item, depth)?),
                        Some((1, digest)) => {
                            if let Some(n) = self.refer(digest, false)? {
                                let disclosures = self.disclosures;
                                out.push(self.value(&disclosures[n].value, depth)?);
                            }
                        }
                        Some(_) => return Err("`...` must be alone in its object".into()),
                    }
                }
                Ok(ClaimValue::Array(out))
            }
            other => Ok(other.clone()),
        }
    }
}

fn joined(path: &[String], name: &str) -> Vec<String> {
    path.iter().cloned().chain([name.to_string()]).collect()
}

fn claim(path: Vec<String>, value: ClaimValue, selective: bool) -> ParsedClaim {
    ParsedClaim { mdoc_element: None, path: path.join("."), sd_jwt_path: Some(path), value, selective, disclose: true, digest_verified: selective.then_some(true) }
}
