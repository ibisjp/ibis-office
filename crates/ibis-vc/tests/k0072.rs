// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! K0072 stage 1: the verifiable credential crate against the specifications' examples (RFC 9901), the checks of its section 7, the keys never
//! leaving, the `direct_post` destinations, and the rules on the crate's source (tasks/doc/test-design/K0072-xlsx-vc.md).

use std::collections::BTreeMap;

use ibis_doc_model::SlideId;
use ibis_vc::{
    BindingSource, BoundClaim, ClaimValue, DirectPostUriError, Es256KeyPair, Expectation, MdocOptions, Oid4vpRequest, SdJwtOptions,
    SheetClaimBindings, VerifyFailure, base64url_decode, base64url_encode, issue_mdoc, issue_sd_jwt, parse_mdoc_bytes, parse_sd_jwt,
    present_existing_sd_jwt, sha256, validate_direct_post_uri, verify_sd_jwt,
};

/// The scalars of the tests' keys (here, not in the crate: D6-B). Marked values, so K1 can look for them in every output.
const ISSUER_SEED: &[u8] = b"ibis-vc k0072 tests: issuer";
const HOLDER_SEED: &[u8] = b"ibis-vc k0072 tests: holder";

fn issuer() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(ISSUER_SEED)).unwrap()
}

fn holder() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(HOLDER_SEED)).unwrap()
}

/// RFC 9901 section 5.1: the issued SD-JWT of the example (all ten Disclosures).
const RFC9901_SD_JWT: &str = concat!(
    "eyJhbGciOiAiRVMyNTYiLCAidHlwIjogImV4YW1wbGUrc2Qtand0In0.eyJfc2QiOiBbIkNyUWU3UzVrcUJBSHQtbk1ZWGdjNmJk",
    "dDJTSDVhVFkxc1VfTS1QZ2tqUEkiLCAiSnpZakg0c3ZsaUgwUjNQeUVNZmVadTZKdDY5dTVxZWhabzdGN0VQWWxTRSIsICJQb3JG",
    "YnBLdVZ1Nnh5bUphZ3ZrRnNGWEFiUm9jMkpHbEFVQTJCQTRvN2NJIiwgIlRHZjRvTGJnd2Q1SlFhSHlLVlFaVTlVZEdFMHc1cnRE",
    "c3JaemZVYW9tTG8iLCAiWFFfM2tQS3QxWHlYN0tBTmtxVlI2eVoyVmE1TnJQSXZQWWJ5TXZSS0JNTSIsICJYekZyendzY002R242",
    "Q0pEYzZ2Vks4QmtNbmZHOHZPU0tmcFBJWmRBZmRFIiwgImdiT3NJNEVkcTJ4Mkt3LXc1d1BFemFrb2I5aFYxY1JEMEFUTjNvUUw5",
    "Sk0iLCAianN1OXlWdWx3UVFsaEZsTV8zSmx6TWFTRnpnbGhRRzBEcGZheVF3TFVLNCJdLCAiaXNzIjogImh0dHBzOi8vaXNzdWVy",
    "LmV4YW1wbGUuY29tIiwgImlhdCI6IDE2ODMwMDAwMDAsICJleHAiOiAxODgzMDAwMDAwLCAic3ViIjogInVzZXJfNDIiLCAibmF0",
    "aW9uYWxpdGllcyI6IFt7Ii4uLiI6ICJwRm5kamtaX1ZDem15VGE2VWpsWm8zZGgta284YUlLUWM5RGxHemhhVllvIn0sIHsiLi4u",
    "IjogIjdDZjZKa1B1ZHJ5M2xjYndIZ2VaOGtoQXYxVTFPU2xlclAwVmtCSnJXWjAifV0sICJfc2RfYWxnIjogInNoYS0yNTYiLCAi",
    "Y25mIjogeyJqd2siOiB7Imt0eSI6ICJFQyIsICJjcnYiOiAiUC0yNTYiLCAieCI6ICJUQ0FFUjE5WnZ1M09IRjRqNFc0dmZTVm9I",
    "SVAxSUxpbERsczd2Q2VHZW1jIiwgInkiOiAiWnhqaVdXYlpNUUdIVldLVlE0aGJTSWlyc1ZmdWVjQ0U2dDRqVDlGMkhaUSJ9fX0.",
    "MczwjBFGtzf-6WMT-hIvYbkb11NrV1WMO-jTijpMPNbswNzZ87wY2uHz-CXo6R04b7jYrpj9mNRAvVssXou1iw~WyIyR0xDNDJzS",
    "1F2ZUNmR2ZyeU5STjl3IiwgImdpdmVuX25hbWUiLCAiSm9obiJd~WyJlbHVWNU9nM2dTTklJOEVZbnN4QV9BIiwgImZhbWlseV9u",
    "YW1lIiwgIkRvZSJd~WyI2SWo3dE0tYTVpVlBHYm9TNXRtdlZBIiwgImVtYWlsIiwgImpvaG5kb2VAZXhhbXBsZS5jb20iXQ~WyJl",
    "SThaV205UW5LUHBOUGVOZW5IZGhRIiwgInBob25lX251bWJlciIsICIrMS0yMDItNTU1LTAxMDEiXQ~WyJRZ19PNjR6cUF4ZTQxM",
    "mExMDhpcm9BIiwgInBob25lX251bWJlcl92ZXJpZmllZCIsIHRydWVd~WyJBSngtMDk1VlBycFR0TjRRTU9xUk9BIiwgImFkZHJl",
    "c3MiLCB7InN0cmVldF9hZGRyZXNzIjogIjEyMyBNYWluIFN0IiwgImxvY2FsaXR5IjogIkFueXRvd24iLCAicmVnaW9uIjogIkFu",
    "eXN0YXRlIiwgImNvdW50cnkiOiAiVVMifV0~WyJQYzMzSk0yTGNoY1VfbEhnZ3ZfdWZRIiwgImJpcnRoZGF0ZSIsICIxOTQwLTAx",
    "LTAxIl0~WyJHMDJOU3JRZmpGWFE3SW8wOXN5YWpBIiwgInVwZGF0ZWRfYXQiLCAxNTcwMDAwMDAwXQ~WyJsa2x4RjVqTVlsR1RQV",
    "W92TU5JdkNBIiwgIlVTIl0~WyJuUHVvUW5rUkZxM0JJZUFtN0FuWEZBIiwgIkRFIl0~",
);

/// RFC 9901 section 5.2: the SD-JWT+KB the holder sends (given_name, family_name, address, one nationality).
const RFC9901_SD_JWT_KB: &str = concat!(
    "eyJhbGciOiAiRVMyNTYiLCAidHlwIjogImV4YW1wbGUrc2Qtand0In0.eyJfc2QiOiBbIkNyUWU3UzVrcUJBSHQtbk1ZWGdjNmJk",
    "dDJTSDVhVFkxc1VfTS1QZ2tqUEkiLCAiSnpZakg0c3ZsaUgwUjNQeUVNZmVadTZKdDY5dTVxZWhabzdGN0VQWWxTRSIsICJQb3JG",
    "YnBLdVZ1Nnh5bUphZ3ZrRnNGWEFiUm9jMkpHbEFVQTJCQTRvN2NJIiwgIlRHZjRvTGJnd2Q1SlFhSHlLVlFaVTlVZEdFMHc1cnRE",
    "c3JaemZVYW9tTG8iLCAiWFFfM2tQS3QxWHlYN0tBTmtxVlI2eVoyVmE1TnJQSXZQWWJ5TXZSS0JNTSIsICJYekZyendzY002R242",
    "Q0pEYzZ2Vks4QmtNbmZHOHZPU0tmcFBJWmRBZmRFIiwgImdiT3NJNEVkcTJ4Mkt3LXc1d1BFemFrb2I5aFYxY1JEMEFUTjNvUUw5",
    "Sk0iLCAianN1OXlWdWx3UVFsaEZsTV8zSmx6TWFTRnpnbGhRRzBEcGZheVF3TFVLNCJdLCAiaXNzIjogImh0dHBzOi8vaXNzdWVy",
    "LmV4YW1wbGUuY29tIiwgImlhdCI6IDE2ODMwMDAwMDAsICJleHAiOiAxODgzMDAwMDAwLCAic3ViIjogInVzZXJfNDIiLCAibmF0",
    "aW9uYWxpdGllcyI6IFt7Ii4uLiI6ICJwRm5kamtaX1ZDem15VGE2VWpsWm8zZGgta284YUlLUWM5RGxHemhhVllvIn0sIHsiLi4u",
    "IjogIjdDZjZKa1B1ZHJ5M2xjYndIZ2VaOGtoQXYxVTFPU2xlclAwVmtCSnJXWjAifV0sICJfc2RfYWxnIjogInNoYS0yNTYiLCAi",
    "Y25mIjogeyJqd2siOiB7Imt0eSI6ICJFQyIsICJjcnYiOiAiUC0yNTYiLCAieCI6ICJUQ0FFUjE5WnZ1M09IRjRqNFc0dmZTVm9I",
    "SVAxSUxpbERsczd2Q2VHZW1jIiwgInkiOiAiWnhqaVdXYlpNUUdIVldLVlE0aGJTSWlyc1ZmdWVjQ0U2dDRqVDlGMkhaUSJ9fX0.",
    "MczwjBFGtzf-6WMT-hIvYbkb11NrV1WMO-jTijpMPNbswNzZ87wY2uHz-CXo6R04b7jYrpj9mNRAvVssXou1iw~WyJlbHVWNU9nM",
    "2dTTklJOEVZbnN4QV9BIiwgImZhbWlseV9uYW1lIiwgIkRvZSJd~WyJBSngtMDk1VlBycFR0TjRRTU9xUk9BIiwgImFkZHJlc3Mi",
    "LCB7InN0cmVldF9hZGRyZXNzIjogIjEyMyBNYWluIFN0IiwgImxvY2FsaXR5IjogIkFueXRvd24iLCAicmVnaW9uIjogIkFueXN0",
    "YXRlIiwgImNvdW50cnkiOiAiVVMifV0~WyIyR0xDNDJzS1F2ZUNmR2ZyeU5STjl3IiwgImdpdmVuX25hbWUiLCAiSm9obiJd~WyJ",
    "sa2x4RjVqTVlsR1RQVW92TU5JdkNBIiwgIlVTIl0~eyJhbGciOiAiRVMyNTYiLCAidHlwIjogImtiK2p3dCJ9.eyJub25jZSI6IC",
    "IxMjM0NTY3ODkwIiwgImF1ZCI6ICJodHRwczovL3ZlcmlmaWVyLmV4YW1wbGUub3JnIiwgImlhdCI6IDE3NDg1MzcyNDQsICJzZF",
    "9oYXNoIjogIjBfQWYtMkItRWhMV1g1eWRoX3cyeHp3bU82aU02NkJfMlFDRWFuSTRmVVkifQ.T3SIus2OidNl41nmVkTZVCKKhOA",
    "X97aOldMyHFiYjHm261eLiJ1YiuONFiMN8QlCmYzDlBLAdPvrXh52KaLgUQ",
);

/// RFC 9901 appendix A.5: the issuer's public key of the examples.
const RFC9901_ISSUER_JWK: &str =
    r#"{"kty":"EC","crv":"P-256","x":"b28d4MwZMjw8-00CG4xfnn9SLMVMM19SlqZpVb_uNtQ","y":"Xv5zWwuoaTgdS6hV43yI6gBwTnjukmFQQnJ_kCxzqk8"}"#;

/// The example's verifier, nonce and the time of its Key Binding JWT (RFC 9901 section 5.2).
const RFC9901_AUD: &str = "https://verifier.example.org";
const RFC9901_NONCE: &str = "1234567890";
const RFC9901_NOW: i64 = 1_748_537_244;

fn rfc_expectation() -> Expectation<'static> {
    Expectation {
        issuer_jwk_json: Some(RFC9901_ISSUER_JWK),
        audience: Some(RFC9901_AUD),
        nonce: Some(RFC9901_NONCE),
        now: RFC9901_NOW,
        require_key_binding: true,
    }
}

/// Changes one character of `text` at `at` (to `B`, or to `A` when it is `B` already).
fn change_one(text: &str, at: usize) -> String {
    let mut out = text.to_string();
    let to = if &text[at..at + 1] == "B" { "A" } else { "B" };
    out.replace_range(at..at + 1, to);
    out
}

#[test]
fn k0072_rfc9901_disclosure_digests_match_the_spec() {
    // (Disclosure, its SHA-256 hash) from RFC 9901 sections 4.2.1 and 5.1 (the last two are array elements).
    let cases = [
        ("WyJfMjZiYzRMVC1hYzZxMktJNmNCVzVlcyIsICJmYW1pbHlfbmFtZSIsICJNw7ZiaXVzIl0", "X9yH0Ajrdm1Oij4tWso9UzzKJvPoDxwmuEcO3XAdRC0"),
        ("WyIyR0xDNDJzS1F2ZUNmR2ZyeU5STjl3IiwgImdpdmVuX25hbWUiLCAiSm9obiJd", "jsu9yVulwQQlhFlM_3JlzMaSFzglhQG0DpfayQwLUK4"),
        ("WyJlbHVWNU9nM2dTTklJOEVZbnN4QV9BIiwgImZhbWlseV9uYW1lIiwgIkRvZSJd", "TGf4oLbgwd5JQaHyKVQZU9UdGE0w5rtDsrZzfUaomLo"),
        ("WyJsa2x4RjVqTVlsR1RQVW92TU5JdkNBIiwgIlVTIl0", "pFndjkZ_VCzmyTa6UjlZo3dh-ko8aIKQc9DlGzhaVYo"),
        ("WyJuUHVvUW5rUkZxM0JJZUFtN0FuWEZBIiwgIkRFIl0", "7Cf6JkPudry3lcbwHgeZ8khAv1U1OSlerP0VkBJrWZ0"),
    ];
    for (disclosure, digest) in cases {
        assert_eq!(base64url_encode(&sha256(disclosure.as_bytes())), digest, "{disclosure}");
    }
    // The first one decodes to the example's array, with the umlaut in UTF-8.
    let json = String::from_utf8(base64url_decode(cases[0].0).unwrap()).unwrap();
    assert_eq!(json, r#"["_26bc4LT-ac6q2KI6cBW5es", "family_name", "Möbius"]"#);
    // The crate's own Disclosures follow the same rule: the digest in `_sd` is the hash of the encoded Disclosure, and the salt is 128 bits.
    let out = issue_sd_jwt(&bindings(&[("given_name", ClaimValue::String("太郎".into()), true)]), &SdJwtOptions::default(), &issuer());
    let d = &out.disclosures[0];
    assert_eq!(d.digest, base64url_encode(&sha256(d.encoded.as_bytes())));
    assert_eq!(base64url_decode(&d.salt).unwrap().len(), 16);
    assert!(out.payload_json.contains(&d.digest));
    // Two issues of the same claim get different salts (from the system's random source).
    let again = issue_sd_jwt(&bindings(&[("given_name", ClaimValue::String("太郎".into()), true)]), &SdJwtOptions::default(), &issuer());
    assert_ne!(again.disclosures[0].salt, d.salt);
}

#[test]
fn k0072_rfc9901_example_verifies_and_tampering_fails() {
    let ok = verify_sd_jwt(RFC9901_SD_JWT_KB, &rfc_expectation()).unwrap();
    assert_eq!(ok.failures, vec![], "the RFC's own example verifies");
    assert_eq!(ok.credential.issuer.as_deref(), Some("https://issuer.example.com"));
    let paths: Vec<&str> = ok.credential.claims.iter().map(|c| c.path.as_str()).collect();
    for disclosed in ["given_name", "family_name", "nationalities"] {
        assert!(paths.contains(&disclosed), "{disclosed} in {paths:?}");
    }
    assert!(paths.iter().any(|p| p.starts_with("address")), "address in {paths:?}");
    for withheld in ["email", "phone_number", "birthdate", "updated_at"] {
        assert!(!paths.iter().any(|p| p.starts_with(withheld)), "{withheld} was not disclosed: {paths:?}");
    }
    let nationalities = ok.credential.claims.iter().find(|c| c.path == "nationalities").unwrap();
    assert_eq!(nationalities.value, ClaimValue::Array(vec![ClaimValue::String("US".into())]));

    // The issued SD-JWT (no Key Binding) verifies when none is required, and is refused when one is.
    let issued = Expectation { audience: None, nonce: None, require_key_binding: false, ..rfc_expectation() };
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT, &issued).unwrap().failures, vec![]);
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT, &rfc_expectation()).unwrap().failures, vec![VerifyFailure::KeyBindingMissing]);

    // One character of a Disclosure changed: no digest refers to it (or it no longer reads, which is a refusal too).
    let parts: Vec<&str> = RFC9901_SD_JWT_KB.split('~').collect();
    let tampered = RFC9901_SD_JWT_KB.replacen(parts[1], &change_one(parts[1], 10), 1);
    match verify_sd_jwt(&tampered, &rfc_expectation()) {
        Ok(v) => assert!(v.failures.contains(&VerifyFailure::UnreferencedDisclosure), "{:?}", v.failures),
        Err(_) => {}
    }

    // One character of the issuer's signature changed.
    let jwt = parts[0];
    let sig_at = jwt.rfind('.').unwrap() + 5;
    let tampered = RFC9901_SD_JWT_KB.replacen(jwt, &change_one(jwt, sig_at), 1);
    assert!(verify_sd_jwt(&tampered, &rfc_expectation()).unwrap().failures.contains(&VerifyFailure::IssuerSignature));

    // Another verifier, another nonce, an expired credential, no issuer key, a key that did not sign it.
    let other_aud = Expectation { audience: Some("https://other.example.org"), ..rfc_expectation() };
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT_KB, &other_aud).unwrap().failures, vec![VerifyFailure::Audience]);
    let other_nonce = Expectation { nonce: Some("0987654321"), ..rfc_expectation() };
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT_KB, &other_nonce).unwrap().failures, vec![VerifyFailure::Nonce]);
    let later = Expectation { now: 1_883_000_000, ..rfc_expectation() };
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT_KB, &later).unwrap().failures, vec![VerifyFailure::Expired]);
    let no_key = Expectation { issuer_jwk_json: None, ..rfc_expectation() };
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT_KB, &no_key).unwrap().failures, vec![VerifyFailure::NoIssuerKey]);
    let wrong_key = issuer().to_public_jwk_json();
    let wrong = Expectation { issuer_jwk_json: Some(&wrong_key), ..rfc_expectation() };
    assert_eq!(verify_sd_jwt(RFC9901_SD_JWT_KB, &wrong).unwrap().failures, vec![VerifyFailure::IssuerSignature]);

    // A Disclosure sent twice.
    let twice = RFC9901_SD_JWT_KB.replacen(&format!("~{}~", parts[1]), &format!("~{}~{}~", parts[1], parts[1]), 1);
    assert!(verify_sd_jwt(&twice, &rfc_expectation()).unwrap().failures.contains(&VerifyFailure::RepeatedDisclosure));
}

/// Claims bound as if from a sheet: `(path, value, selective)`.
fn bindings(claims: &[(&str, ClaimValue, bool)]) -> SheetClaimBindings {
    SheetClaimBindings {
        slide: SlideId(1),
        claims: claims
            .iter()
            .enumerate()
            .map(|(row, (path, value, selective))| BoundClaim {
                path: path.split('.').map(str::to_string).collect(),
                path_str: path.to_string(),
                selective: *selective,
                value: value.clone(),
                disclose: true,
                source: BindingSource::Cell { row: row as u32, column: 1 },
            })
            .collect(),
        disclosures: BTreeMap::new(),
    }
}

fn vc_options() -> SdJwtOptions {
    SdJwtOptions {
        default_iss: Some("https://issuer.example.jp".into()),
        default_vct: Some("https://issuer.example.jp/vc/member".into()),
        default_iat: Some(1_800_000_000),
        default_exp: Some(1_900_000_000),
        holder_public_jwk: Some(holder().to_public_jwk()),
        ..SdJwtOptions::default()
    }
}

#[test]
fn k0072_sd_jwt_vc_example_reads_vct_and_cnf() {
    let out = issue_sd_jwt(&bindings(&[("family_name", ClaimValue::String("山田".into()), true)]), &vc_options(), &issuer());
    let header = ClaimValue::parse_json(&out.header_json).unwrap();
    assert_eq!(header.as_object().unwrap().get("typ").and_then(ClaimValue::as_str), Some("dc+sd-jwt"));
    assert_eq!(header.as_object().unwrap().get("alg").and_then(ClaimValue::as_str), Some("ES256"));
    let payload = out.payload.as_object().unwrap();
    assert_eq!(payload.get("vct").and_then(ClaimValue::as_str), Some("https://issuer.example.jp/vc/member"));
    assert_eq!(payload.get("iss").and_then(ClaimValue::as_str), Some("https://issuer.example.jp"));
    assert_eq!(payload.get("iat").and_then(ClaimValue::as_i64), Some(1_800_000_000));
    let cnf = payload.get("cnf").and_then(ClaimValue::as_object).and_then(|c| c.get("jwk")).unwrap();
    assert_eq!(cnf, &holder().to_public_jwk());
    let parsed = parse_sd_jwt(&out.sd_jwt_all, Some(&issuer().to_public_jwk_json())).unwrap();
    assert_eq!(parsed.vct_or_doctype, "https://issuer.example.jp/vc/member");
    assert_eq!(parsed.issuer.as_deref(), Some("https://issuer.example.jp"));
}

#[test]
fn k0072_kb_jwt_sd_hash_aud_nonce() {
    let out = issue_sd_jwt(&bindings(&[("family_name", ClaimValue::String("山田".into()), true)]), &vc_options(), &issuer());
    let kb = out.attach_key_binding("https://verifier.example.jp", "n-42", 1_800_000_100, &holder());
    // sd_hash is the hash of everything up to and including the last `~`.
    let prefix = &kb.vp_token[..=kb.vp_token.rfind('~').unwrap()];
    assert_eq!(kb.sd_hash, base64url_encode(&sha256(prefix.as_bytes())));
    let issuer_jwk = issuer().to_public_jwk_json();
    let expect = Expectation {
        issuer_jwk_json: Some(&issuer_jwk),
        audience: Some("https://verifier.example.jp"),
        nonce: Some("n-42"),
        now: 1_800_000_200,
        require_key_binding: true,
    };
    assert_eq!(verify_sd_jwt(&kb.vp_token, &expect).unwrap().failures, vec![]);
    let other_aud = Expectation { audience: Some("https://evil.example"), ..expect.clone() };
    assert_eq!(verify_sd_jwt(&kb.vp_token, &other_aud).unwrap().failures, vec![VerifyFailure::Audience]);
    let other_nonce = Expectation { nonce: Some("n-43"), ..expect.clone() };
    assert_eq!(verify_sd_jwt(&kb.vp_token, &other_nonce).unwrap().failures, vec![VerifyFailure::Nonce]);
    // Signed by a key other than the one in cnf.jwk.
    let stranger = Es256KeyPair::generate();
    let forged = out.attach_key_binding("https://verifier.example.jp", "n-42", 1_800_000_100, &stranger);
    assert_eq!(verify_sd_jwt(&forged.vp_token, &expect).unwrap().failures, vec![VerifyFailure::KeyBindingSignature]);
    // A Disclosure dropped after the Key Binding JWT was made: sd_hash no longer matches.
    let parts: Vec<&str> = kb.vp_token.split('~').collect();
    let dropped = format!("{}~{}", parts[0], parts.last().unwrap());
    assert!(verify_sd_jwt(&dropped, &expect).unwrap().failures.contains(&VerifyFailure::KeyBindingHash));
}

fn from_hex(hex: &str) -> Vec<u8> {
    let hex: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn k0072_rfc9052_cose_sign1_example() {
    // RFC 9052 appendix C.2.1 (Single ECDSA Signature, 98 bytes): protected {1: -7}, unprotected {4: '11'}, payload 'This is the content.'.
    let signature = from_hex(
        "8eb33e4ca31d1c465ab05aac34cc6b23d58fef5c083106c4d25a91aef0b0117e2af9a291aa32e14ab834dc56ed2a223444547e01f11d3b0916e5a4c345cacb36",
    );
    let mut bytes = vec![0xd2, 0x84, 0x43, 0xa1, 0x01, 0x26, 0xa1, 0x04, 0x42, b'1', b'1', 0x54];
    bytes.extend_from_slice(b"This is the content.");
    bytes.extend_from_slice(&[0x58, 0x40]);
    bytes.extend_from_slice(&signature);
    assert_eq!(bytes.len(), 98, "the size the RFC gives");
    // RFC 9052 appendix C.7.1: the public key with kid '11'.
    let jwk = format!(
        r#"{{"kty":"EC","crv":"P-256","x":"{}","y":"{}"}}"#,
        base64url_encode(&from_hex("bac5b11cad8f99f9c72b05cf4b9e26d244dc189f745228255a219a86d6a09eff")),
        base64url_encode(&from_hex("20138bf82dc1b6d562be0fa54ab7804a3a64b6d72ccfed6b6fb6ed28bbfc117e")),
    );
    let cose = ibis_vc::decode_cbor(&bytes).unwrap();
    assert_eq!(ibis_vc::verify_cose_sign1(&cose, &[], &jwk), Some(true));
    // The Sig_structure the crate builds is the one the RFC signs, so the crate's own encoding of it round-trips.
    let tbs = ibis_vc::cose_sign1_to_be_signed(&[0xa1, 0x01, 0x26], &[], b"This is the content.");
    assert_eq!(&tbs[..12], &[0x84, 0x6a, b'S', b'i', b'g', b'n', b'a', b't', b'u', b'r', b'e', b'1']);
    // Another payload, another external_aad, another key: no.
    let mut changed = bytes.clone();
    changed[12] = b't';
    assert_eq!(ibis_vc::verify_cose_sign1(&ibis_vc::decode_cbor(&changed).unwrap(), &[], &jwk), Some(false));
    assert_eq!(ibis_vc::verify_cose_sign1(&cose, b"aad", &jwk), Some(false));
    assert_eq!(ibis_vc::verify_cose_sign1(&cose, &[], &issuer().to_public_jwk_json()), Some(false));
}

#[test]
fn k0072_wycheproof_ecdsa_p256() {
    // The bundled Wycheproof vectors (tests/wycheproof/README.md): every "valid" passes, every "invalid" fails.
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/wycheproof/ecdsa_secp256r1_sha256_p1363_test.json")).unwrap();
    let data: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut counted = (0, 0);
    for group in data["testGroups"].as_array().unwrap() {
        let point = from_hex(group["publicKey"]["uncompressed"].as_str().unwrap());
        assert_eq!((point.len(), point[0]), (65, 4));
        let x: [u8; 32] = point[1..33].try_into().unwrap();
        let y: [u8; 32] = point[33..].try_into().unwrap();
        for test in group["tests"].as_array().unwrap() {
            let id = test["tcId"].as_u64().unwrap();
            let msg = from_hex(test["msg"].as_str().unwrap());
            let sig = from_hex(test["sig"].as_str().unwrap());
            // A signature that is not 64 bytes cannot be an ES256 signature: the JWS and COSE readers refuse it before verifying.
            let accepted = <[u8; 64]>::try_from(sig.as_slice()).is_ok_and(|sig| ibis_vc::verify_es256(&x, &y, &msg, &sig));
            match test["result"].as_str().unwrap() {
                "valid" => {
                    assert!(accepted, "tcId {id} ({}) is valid", test["comment"]);
                    counted.0 += 1;
                }
                "invalid" => {
                    assert!(!accepted, "tcId {id} ({}) is invalid", test["comment"]);
                    counted.1 += 1;
                }
                other => panic!("tcId {id}: result {other}"),
            }
        }
    }
    assert_eq!(counted, (173, 89), "every test of the file was run");
}

#[test]
fn k0072_vc_signs_with_the_library() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/sd_jwt.rs")).unwrap();
    for own_arithmetic in ["struct U256", "fn mul_mod", "fn inv_mod", "fn pow_mod", "fn scalar_mul", "SHA256_K"] {
        assert!(!src.contains(own_arithmetic), "the crate has its own {own_arithmetic}");
    }
    assert!(src.contains("p256::ecdsa"), "signing is p256's");
    assert!(src.contains("ring::signature::ECDSA_P256_SHA256_FIXED"), "verifying is ring's");
    assert!(src.contains("ring::digest::SHA256"), "hashing is ring's");
}

fn roundtrip_claims() -> Vec<(&'static str, ClaimValue)> {
    let mut nested = BTreeMap::new();
    nested.insert("locality".to_string(), ClaimValue::String("千代田区".into()));
    nested.insert("postal_code".to_string(), ClaimValue::String("100-0001".into()));
    vec![
        ("text", ClaimValue::String("山田 太郎".into())),
        ("number", ClaimValue::Int(42)),
        ("fraction", ClaimValue::Float(3.25)),
        ("flag", ClaimValue::Bool(true)),
        ("date", ClaimValue::String("2026-12-08".into())),
        ("address", ClaimValue::Object(nested)),
        ("list", ClaimValue::Array(vec![ClaimValue::String("JP".into()), ClaimValue::String("US".into())])),
        ("empty", ClaimValue::String(String::new())),
        ("emoji", ClaimValue::String("合格🎉".into())),
    ]
}

/// The value read back for `path`: the claim itself, or for an object the fields read back one by one.
fn read_back(claims: &[ibis_vc::ParsedClaim], path: &str, value: &ClaimValue) {
    match value {
        ClaimValue::Object(fields) if !claims.iter().any(|c| c.path == path) => {
            for (name, field) in fields {
                let full = format!("{path}.{name}");
                let hit = claims.iter().find(|c| c.path == full || c.path.ends_with(&format!(".{full}"))).unwrap_or_else(|| panic!("{full} in {claims:?}"));
                assert_eq!(&hit.value, field, "{full}");
            }
        }
        _ => {
            let hit = claims
                .iter()
                .find(|c| c.path == path || c.path.ends_with(&format!(".{path}")))
                .unwrap_or_else(|| panic!("{path} in {claims:?}"));
            assert_eq!(&hit.value, value, "{path}");
        }
    }
}

#[test]
fn k0072_issue_import_roundtrip_sd_jwt() {
    let claims = roundtrip_claims();
    let bound: Vec<(&str, ClaimValue, bool)> = claims.iter().map(|(p, v)| (*p, v.clone(), true)).collect();
    let out = issue_sd_jwt(&bindings(&bound), &vc_options(), &issuer());
    let issuer_jwk = issuer().to_public_jwk_json();
    let expect = Expectation { issuer_jwk_json: Some(&issuer_jwk), now: 1_800_000_200, ..Expectation::default() };
    let verified = verify_sd_jwt(&out.sd_jwt_all, &expect).unwrap();
    assert_eq!(verified.failures, vec![]);
    for (path, value) in &claims {
        read_back(&verified.credential.claims, path, value);
    }
}

#[test]
fn k0072_issue_import_roundtrip_mdoc() {
    let claims = roundtrip_claims();
    let bound: Vec<(&str, ClaimValue, bool)> = claims.iter().map(|(p, v)| (*p, v.clone(), true)).collect();
    let options = MdocOptions { doc_type: "org.example.member.1".into(), name_space: "org.example.member.1".into(), ..MdocOptions::default() };
    let out = issue_mdoc(&bindings(&bound), &options, &issuer());
    let parsed = parse_mdoc_bytes(&out.device_response_all, Some(&issuer().to_public_jwk_json())).unwrap();
    assert_eq!(parsed.signature_valid, Some(true));
    assert_eq!(parsed.digests_verified, parsed.digests_total);
    for (path, value) in &claims {
        read_back(&parsed.claims, path, value);
    }
}

#[test]
fn k0072_mdoc_digest_and_validity() {
    let bound = vec![("family_name", ClaimValue::String("山田".into()), true), ("given_name", ClaimValue::String("太郎".into()), true)];
    let options = MdocOptions { doc_type: "org.example.member.1".into(), name_space: "org.example.member.1".into(), ..MdocOptions::default() };
    let out = issue_mdoc(&bindings(&bound), &options, &issuer());
    let key = issuer().to_public_jwk_json();
    let parsed = parse_mdoc_bytes(&out.device_response_all, Some(&key)).unwrap();
    assert_eq!((parsed.signature_valid, parsed.digests_verified, parsed.digests_total), (Some(true), 2, 2));
    // The value of one IssuerSignedItem changed inside its tag-24 bytes: its digest no longer matches (山田 to 山口: the same length in UTF-8).
    let from = "山田".as_bytes();
    let to = "山口".as_bytes();
    let mut bytes = out.device_response_all.clone();
    let at = bytes.windows(from.len()).position(|w| w == from).expect("the value is in the bytes");
    bytes[at..at + from.len()].copy_from_slice(to);
    let tampered = parse_mdoc_bytes(&bytes, Some(&key)).unwrap();
    assert_eq!(tampered.signature_valid, Some(true), "the MSO is untouched");
    assert_eq!(tampered.digests_verified, 1, "the changed element fails its digest");
    let changed = tampered.claims.iter().find(|c| c.value == ClaimValue::String("山口".into())).unwrap();
    assert_eq!(changed.digest_verified, Some(false));
    // Another issuer's key: the MSO's signature fails.
    let other = holder().to_public_jwk_json();
    assert_eq!(parse_mdoc_bytes(&out.device_response_all, Some(&other)).unwrap().signature_valid, Some(false));
}

/// The private scalar of a test key: Base64url and hex.
fn private_forms(seed: &[u8]) -> [String; 3] {
    let d = sha256(seed);
    let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
    [base64url_encode(&d), hex.clone(), hex.to_uppercase()]
}

#[test]
fn k0072_private_key_absent_from_every_output() {
    let claims = vec![("family_name", ClaimValue::String("山田".into()), true), ("member_id", ClaimValue::String("A-1".into()), false)];
    let sd = issue_sd_jwt(&bindings(&claims), &vc_options(), &issuer());
    let kb = sd.attach_key_binding("https://verifier.example.jp", "n-1", 1_800_000_100, &holder());
    let presented = present_existing_sd_jwt(&sd.sd_jwt_all, None, "https://verifier.example.jp", "n-2", 1_800_000_100, &holder()).unwrap();
    let request = Oid4vpRequest::parse(
        "openid4vp://?client_id=https%3A%2F%2Fverifier.example.jp&nonce=n-1&response_mode=direct_post&response_uri=https%3A%2F%2Fverifier.example.jp%2Fpost&state=s1&dcql_query=%7B%22credentials%22%3A%5B%7B%22id%22%3A%22c%22%7D%5D%7D",
    )
    .unwrap();
    let body = request.build_direct_post_body(&kb.vp_token);
    let options = MdocOptions { doc_type: "org.example.member.1".into(), name_space: "org.example.member.1".into(), ..MdocOptions::default() };
    let mdoc = issue_mdoc(&bindings(&claims), &options, &issuer());
    let outputs = [
        ("SD-JWT", sd.sd_jwt_all.clone()),
        ("payload", sd.payload_json.clone()),
        ("KB-JWT", kb.kb_jwt.clone()),
        ("vp_token", kb.vp_token.clone()),
        ("presented again", presented.kb.vp_token.clone()),
        ("direct_post body", body),
        ("mdoc", mdoc.base64url_all.clone()),
        ("mdoc hex", mdoc.hex_presentation.clone()),
        ("mdoc bytes", String::from_utf8_lossy(&mdoc.device_response_all).to_string()),
        ("public JWK", issuer().to_public_jwk_json()),
        ("debug", format!("{:?} {:?}", issuer(), holder())),
    ];
    for seed in [ISSUER_SEED, HOLDER_SEED] {
        let raw = sha256(seed);
        assert!(!mdoc.device_response_all.windows(32).any(|w| w == raw), "the raw scalar is not in the mdoc");
        for form in private_forms(seed) {
            for (name, text) in &outputs {
                assert!(!text.contains(&form), "{name} contains the private key");
                for part in text.split(['~', '.', '&', '=']) {
                    if let Some(bytes) = base64url_decode(part) {
                        assert!(!String::from_utf8_lossy(&bytes).contains(&form), "{name} contains the private key inside a part");
                    }
                }
            }
        }
    }
}

/// Every `.rs` file of the crate's `dirs`, `(path, text)`.
fn crate_files(dirs: &[&str]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for dir in dirs {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                out.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    out
}

#[test]
fn k0072_no_private_key_in_src() {
    for (path, text) in crate_files(&["src"]) {
        let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        // A private JWK written out: `"d":"` and then the 43 Base64url characters of a P-256 scalar.
        for pattern in [r#""d":""#, r#"\"d\":\""#] {
            for (at, _) in squeezed.match_indices(pattern) {
                let value: String = squeezed[at + pattern.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
                assert!(value.len() < 43, "{path} has a private JWK");
            }
        }
        for sample in ["demo_issuer_key", "demo_holder_key", "sandbox_holder", "sandbox_issuer"] {
            assert!(!text.contains(sample), "{path} has a sample key ({sample})");
        }
    }
}

#[test]
fn k0072_import_rejects_bad_jwk() {
    let key = holder();
    let private = key.to_private_jwk_json();
    assert_eq!(Es256KeyPair::from_jwk_json(&private), Some(key.clone()));
    // Public only.
    assert_eq!(Es256KeyPair::from_jwk_json(&key.to_public_jwk_json()), None);
    // Not P-256, not EC.
    assert_eq!(Es256KeyPair::from_jwk_json(&private.replace("P-256", "P-384")), None);
    assert_eq!(Es256KeyPair::from_jwk_json(&private.replace(r#""kty":"EC""#, r#""kty":"OKP""#)), None);
    // x of another key (not d's point), and an x off the curve.
    let own_x = base64url_encode(&key.x);
    let other_x = base64url_encode(&issuer().x);
    assert_eq!(Es256KeyPair::from_jwk_json(&private.replace(&own_x, &other_x)), None);
    assert_eq!(Es256KeyPair::from_jwk_json(&private.replace(&own_x, &base64url_encode(&[1u8; 32]))), None);
    // A scalar of zero, and of the wrong length.
    let zero = format!(r#"{{"kty":"EC","crv":"P-256","d":"{}"}}"#, base64url_encode(&[0u8; 32]));
    assert_eq!(Es256KeyPair::from_jwk_json(&zero), None);
    let short = format!(r#"{{"kty":"EC","crv":"P-256","d":"{}"}}"#, base64url_encode(&[7u8; 31]));
    assert_eq!(Es256KeyPair::from_jwk_json(&short), None);
    // The verifier refuses a public point off the curve.
    assert!(!ibis_vc::verify_es256(&[1u8; 32], &[2u8; 32], b"m", &[3u8; 64]));
}

#[test]
fn k0072_oid4vp_spec_examples_parse() {
    // The shape of an OpenID4VP 1.0 DCQL request: an SD-JWT VC asking for three claims, one nested.
    let sd_jwt_request = r#"{
        "client_id": "x509_san_dns:verifier.example.org",
        "nonce": "n-0S6_WzA2Mj",
        "response_type": "vp_token",
        "response_mode": "direct_post",
        "response_uri": "https://verifier.example.org/post",
        "dcql_query": {
            "credentials": [{
                "id": "my_credential",
                "format": "dc+sd-jwt",
                "meta": { "vct_values": ["https://credentials.example.com/identity_credential"] },
                "claims": [
                    { "path": ["last_name"] },
                    { "path": ["first_name"] },
                    { "path": ["address", "street_address"] }
                ]
            }]
        }
    }"#;
    let req = Oid4vpRequest::parse(sd_jwt_request).unwrap();
    assert_eq!(req.presentation_target(), Ok(("x509_san_dns:verifier.example.org", "n-0S6_WzA2Mj")));
    assert_eq!(req.dcql_credential_id.as_deref(), Some("my_credential"));
    assert_eq!(req.response_mode.as_deref(), Some("direct_post"));
    let mut requested = req.requested_claims.clone();
    requested.sort();
    assert_eq!(requested, vec!["address.street_address", "first_name", "last_name"]);

    // An mdoc (mDL) request: namespace and element.
    let mdoc_request = r#"{
        "client_id": "x509_san_dns:verifier.example.org",
        "nonce": "n-1",
        "dcql_query": {
            "credentials": [{
                "id": "my_mdl",
                "format": "mso_mdoc",
                "meta": { "doctype_value": "org.iso.18013.5.1.mDL" },
                "claims": [
                    { "path": ["org.iso.18013.5.1", "family_name"] },
                    { "path": ["org.iso.18013.5.1", "portrait"] }
                ]
            }]
        }
    }"#;
    let req = Oid4vpRequest::parse(mdoc_request).unwrap();
    assert_eq!(req.dcql_credentials.len(), 1);
    assert_eq!(req.dcql_credentials[0].format.as_deref(), Some("mso_mdoc"));
    assert_eq!(req.dcql_credentials[0].doctype_value.as_deref(), Some("org.iso.18013.5.1.mDL"));
    assert!(!req.requested_claims.is_empty());

    // A request as an `openid4vp://` URL.
    let url = "openid4vp://?client_id=https%3A%2F%2Fverifier.example.org&nonce=n-2&response_mode=direct_post&response_uri=https%3A%2F%2Fverifier.example.org%2Fpost&state=st&dcql_query=%7B%22credentials%22%3A%5B%7B%22id%22%3A%22c%22%2C%22format%22%3A%22dc%2Bsd-jwt%22%2C%22claims%22%3A%5B%7B%22path%22%3A%5B%22family_name%22%5D%7D%5D%7D%5D%7D";
    let req = Oid4vpRequest::parse(url).unwrap();
    assert_eq!(req.presentation_target(), Ok(("https://verifier.example.org", "n-2")));
    assert_eq!(req.state.as_deref(), Some("st"));
    assert_eq!(req.requested_claims, vec!["family_name"]);
}

#[test]
fn k0072_present_discloses_only_requested() {
    let claims = vec![
        ("family_name", ClaimValue::String("山田".into()), true),
        ("given_name", ClaimValue::String("太郎".into()), true),
        ("birthdate", ClaimValue::String("1990-05-15".into()), true),
    ];
    let sd = issue_sd_jwt(&bindings(&claims), &vc_options(), &issuer());
    let selected = vec!["family_name".to_string()];
    let presented =
        present_existing_sd_jwt(&sd.sd_jwt_all, Some(&selected), "https://verifier.example.jp", "n-1", 1_800_000_100, &holder()).unwrap();
    assert_eq!(presented.disclosed_paths, vec!["family_name"]);
    let issuer_jwk = issuer().to_public_jwk_json();
    let expect = Expectation {
        issuer_jwk_json: Some(&issuer_jwk),
        audience: Some("https://verifier.example.jp"),
        nonce: Some("n-1"),
        now: 1_800_000_200,
        require_key_binding: true,
    };
    let verified = verify_sd_jwt(&presented.kb.vp_token, &expect).unwrap();
    assert_eq!(verified.failures, vec![]);
    let paths: Vec<&str> = verified.credential.claims.iter().map(|c| c.path.as_str()).collect();
    assert!(paths.contains(&"family_name"));
    assert!(!paths.contains(&"given_name") && !paths.contains(&"birthdate"), "{paths:?}");
    // The withheld values are nowhere in the token.
    for withheld in ["太郎", "1990-05-15"] {
        for part in presented.kb.vp_token.split(['~', '.']) {
            let decoded = base64url_decode(part).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
            assert!(!decoded.contains(withheld), "{withheld} was sent");
        }
    }
}

#[test]
fn k0072_direct_post_uri_validation() {
    for good in [
        "https://verifier.example.org/oid4vp/post",
        "https://verifier.example.org:8443/post?x=1",
        "http://127.0.0.1:8443/post",
        "http://localhost:3000/cb",
        "http://localhost/cb",
        "http://[::1]:9000/cb",
    ] {
        assert!(validate_direct_post_uri(good).is_ok(), "{good}");
    }
    assert!(validate_direct_post_uri("http://127.0.0.1:8443/post").unwrap().is_loopback);
    assert!(!validate_direct_post_uri("https://verifier.example.org/post").unwrap().is_loopback);
    let bad = [
        ("http://example.com/post", DirectPostUriError::NotEncrypted),
        ("http://localhost.evil.example/post", DirectPostUriError::NotEncrypted),
        ("http://127.0.0.1.evil.example/post", DirectPostUriError::NotEncrypted),
        ("http://localhost:99999/post", DirectPostUriError::NotEncrypted),
        ("https://user:pass@verifier.example.org/post", DirectPostUriError::BadHost),
        ("http://user@127.0.0.1/post", DirectPostUriError::BadHost),
        ("https:///post", DirectPostUriError::BadHost),
        ("https://:443/post", DirectPostUriError::BadHost),
        ("https://verifier.example.org/post\n-o /tmp/x", DirectPostUriError::BadCharacter),
        ("https://verifier.example.org/po st", DirectPostUriError::BadCharacter),
        ("file:///etc/passwd", DirectPostUriError::NotHttp),
        ("ftp://verifier.example.org/post", DirectPostUriError::NotHttp),
        ("", DirectPostUriError::Empty),
        ("   ", DirectPostUriError::Empty),
    ];
    for (uri, why) in bad {
        assert_eq!(validate_direct_post_uri(uri), Err(why), "{uri:?}");
    }
    let long = format!("https://verifier.example.org/{}", "a".repeat(2048));
    assert_eq!(validate_direct_post_uri(&long), Err(DirectPostUriError::TooLong));
}

#[test]
fn k0072_no_fork_product_name() {
    // Built from pieces, so this file does not contain the name it looks for.
    let name = ["sor", "ane"].concat();
    for (path, text) in crate_files(&["src", "tests"]) {
        assert!(!text.to_lowercase().contains(&name), "{path} names the fork's product");
    }
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    assert!(!manifest.to_lowercase().contains(&name));
}

#[test]
fn k0072_vc_files_name_the_contributor() {
    let header = "// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)";
    for (path, text) in crate_files(&["src", "tests"]) {
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("// SPDX-License-Identifier: AGPL-3.0-only"), "{path}");
        assert_eq!(lines.next(), Some(header), "{path}");
    }
}
