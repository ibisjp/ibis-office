// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! #444: what an SD-JWT, its keys and its JSON must be before the screen says "verified" (tasks/doc/test-design/issue-444.md, S01 to S12).
//! Every credential here is signed by the test's own issuer, so only the rule under test can refuse it. Each test lists every form that got through.

use ibis_vc::{
    ClaimValue, Es256KeyPair, Expectation, VerifyFailure, base64url_encode, parse_sd_jwt, present_existing_sd_jwt, sha256, verify_sd_jwt,
};

const NOW: i64 = 1_800_000_000;
const AUD: &str = "https://verifier.example.org";
const NONCE: &str = "n-444";

fn issuer() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc issue444: issuer")).unwrap()
}

fn holder() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc issue444: holder")).unwrap()
}

/// A Disclosure as it is sent, and its digest.
fn disclosure(json: &str) -> (String, String) {
    let encoded = base64url_encode(json.as_bytes());
    let digest = base64url_encode(&sha256(encoded.as_bytes()));
    (encoded, digest)
}

const HEADER: &str = r#"{"alg":"ES256","typ":"dc+sd-jwt"}"#;

/// The issuer's JWT over `{"iss":…,"_sd_alg":"sha-256",<rest>}` and the Disclosures, with the last `~`.
fn sd_jwt(rest: &str, disclosures: &[&str]) -> String {
    sd_jwt_with_header(HEADER, rest, disclosures)
}

fn sd_jwt_with_header(header: &str, rest: &str, disclosures: &[&str]) -> String {
    let comma = if rest.is_empty() { "" } else { "," };
    let payload = format!(r#"{{"iss":"https://issuer.example.org","vct":"urn:test","_sd_alg":"sha-256"{comma}{rest}}}"#);
    let mut out = issuer().sign_jws(header, &payload);
    out.push('~');
    for part in disclosures {
        out.push_str(part);
        out.push('~');
    }
    out
}

fn with_cnf(rest: &str) -> String {
    let comma = if rest.is_empty() { "" } else { "," };
    format!(r#""cnf":{{"jwk":{}}}{comma}{rest}"#, holder().to_public_jwk_json())
}

/// `sd_jwt` with a Key Binding JWT of this header and these members (the right `sd_hash` is put in), signed by the holder.
fn key_bound(sd_jwt: &str, header: &str, members: &str) -> String {
    let comma = if members.is_empty() { "" } else { "," };
    let payload = format!(r#"{{"sd_hash":"{}"{comma}{members}}}"#, base64url_encode(&sha256(sd_jwt.as_bytes())));
    format!("{sd_jwt}{}", holder().sign_jws(header, &payload))
}

fn verify_at(compact: &str, now: i64, audience: Option<&str>, nonce: Option<&str>) -> Result<Vec<VerifyFailure>, String> {
    let key = issuer().to_public_jwk_json();
    let expect = Expectation {
        issuer_jwk_json: Some(&key),
        audience,
        nonce,
        now,
        require_key_binding: audience.is_some() || nonce.is_some(),
    };
    verify_sd_jwt(compact, &expect).map(|v| v.failures)
}

fn verify(compact: &str) -> Result<Vec<VerifyFailure>, String> {
    verify_at(compact, NOW, None, None)
}

/// The forms that were taken as verified, out of `cases` (none of which may be).
fn taken<'a>(cases: &'a [(&'a str, String)]) -> Vec<&'a str> {
    cases.iter().filter(|(_, compact)| verify(compact).is_ok_and(|failures| failures.is_empty())).map(|(name, _)| *name).collect()
}

/// S01: what was right stays right: no Disclosure, decoys and withheld digests, a claim that holds claims, an element of an array, the Key Binding.
#[test]
fn issue444_s01_right_credentials_stay_verified() {
    let (name, name_digest) = disclosure(r#"["salt-1","family_name","Yamada"]"#);
    let (_, withheld) = disclosure(r#"["salt-2","birth_date","1990-01-01"]"#);
    let decoy = base64url_encode(&sha256(b"decoy"));
    let (country, country_digest) = disclosure(r#"["salt-3","JP"]"#);
    let (street, street_digest) = disclosure(r#"["salt-4","street","1-1"]"#);
    let (address, address_digest) = disclosure(&format!(r#"["salt-5","address",{{"_sd":["{street_digest}"],"country":"JP"}}]"#));
    let (other, other_digest) = disclosure(r#"["salt-6","street","2-2"]"#);
    let bound = sd_jwt(&with_cnf(&format!(r#""_sd":["{name_digest}"]"#)), &[&name]);
    let cases = [
        ("no Disclosure at all", sd_jwt("", &[])),
        ("a decoy and a withheld digest", sd_jwt(&format!(r#""_sd":["{decoy}","{name_digest}","{withheld}"]"#), &[&name])),
        ("an array element, one of two", sd_jwt(&format!(r#""nationalities":[{{"...":"{country_digest}"}},{{"...":"{decoy}"}}]"#), &[&country])),
        ("a claim that holds a claim", sd_jwt(&format!(r#""_sd":["{address_digest}"]"#), &[&address, &street])),
        (
            "the same claim name at two levels",
            sd_jwt(&format!(r#""_sd":["{street_digest}"],"work":{{"_sd":["{other_digest}"]}}"#), &[&street, &other]),
        ),
        ("blanks around what was pasted", format!("  {}\r\n", sd_jwt(&format!(r#""_sd":["{name_digest}"]"#), &[&name]))),
        ("a Key Binding nobody asked for", key_bound(&bound, KB_HEADER, &kb_members())),
    ];
    for (case, compact) in &cases {
        assert_eq!(verify(compact), Ok(vec![]), "{case}");
    }
    assert_eq!(verify_at(&key_bound(&bound, KB_HEADER, &kb_members()), NOW, Some(AUD), Some(NONCE)), Ok(vec![]));
}

const KB_HEADER: &str = r#"{"alg":"ES256","typ":"kb+jwt"}"#;

fn kb_members() -> String {
    format!(r#""iat":{NOW},"aud":"{AUD}","nonce":"{NONCE}""#)
}

/// S02: the issuer's JWT must say ES256 itself (RFC 9901 section 7.1, RFC 8725 section 3.1): the signature is right, the header is not.
#[test]
fn issue444_s02_the_issuers_algorithm() {
    let cases = [
        ("none", sd_jwt_with_header(r#"{"alg":"none","typ":"dc+sd-jwt"}"#, "", &[])),
        ("HS256", sd_jwt_with_header(r#"{"alg":"HS256","typ":"dc+sd-jwt"}"#, "", &[])),
        ("ES384", sd_jwt_with_header(r#"{"alg":"ES384","typ":"dc+sd-jwt"}"#, "", &[])),
        ("es256 in small letters", sd_jwt_with_header(r#"{"alg":"es256","typ":"dc+sd-jwt"}"#, "", &[])),
        ("not there", sd_jwt_with_header(r#"{"typ":"dc+sd-jwt"}"#, "", &[])),
        ("not a string", sd_jwt_with_header(r#"{"alg":["ES256"],"typ":"dc+sd-jwt"}"#, "", &[])),
        ("a header that is no object", sd_jwt_with_header(r#""ES256""#, "", &[])),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified although the header does not say ES256");
}

/// S03: the form `<JWT>~<Disclosure>~…~[<KB-JWT>]` (RFC 9901 section 4): nothing empty, no blank inside, the last `~` there.
#[test]
fn issue444_s03_the_tildes() {
    let (name, digest) = disclosure(r#"["salt-1","family_name","Yamada"]"#);
    let good = sd_jwt(&format!(r#""_sd":["{digest}"]"#), &[&name]);
    assert_eq!(verify(&good), Ok(vec![]));
    let plain = sd_jwt("", &[]);
    let cases = [
        ("two ~ after the JWT", good.replacen('~', "~~", 1)),
        ("two ~ at the end", format!("{good}~")),
        ("a blank before a Disclosure", good.replacen('~', "~ ", 1)),
        ("a blank after the JWT", good.replacen('~', " ~", 1)),
        ("a line break after a Disclosure", format!("{}\n~", good.strip_suffix('~').unwrap())),
        ("a blank part", format!("{good} ~")),
        ("the last ~ missing after a Disclosure", good.strip_suffix('~').unwrap().to_string()),
        ("a JWT with no ~ at all", plain.strip_suffix('~').unwrap().to_string()),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified in a wrong form");
}

/// S04: what a Disclosure may be (RFC 9901 section 7.1, step 3): the salt a string, three elements in `_sd`, two in an array, no reserved name, no
/// name that is already there. The digests and the signature are right in every one.
#[test]
fn issue444_s04_what_a_disclosure_may_be() {
    let in_object = |json: &str, rest: &str| {
        let (d, digest) = disclosure(json);
        sd_jwt(&format!(r#""_sd":["{digest}"]{rest}"#), &[&d])
    };
    let in_array = |json: &str| {
        let (d, digest) = disclosure(json);
        sd_jwt(&format!(r#""list":["FR",{{"...":"{digest}"}}]"#), &[&d])
    };
    let (first, first_digest) = disclosure(r#"["salt-1","family_name","Yamada"]"#);
    let (second, second_digest) = disclosure(r#"["salt-2","family_name","Tanaka"]"#);
    let (element, element_digest) = disclosure(r#"["salt-3","JP"]"#);
    let cases = [
        ("a number as the salt", in_object(r#"[1,"family_name","Yamada"]"#, "")),
        ("null as the salt", in_object(r#"[null,"family_name","Yamada"]"#, "")),
        ("a number as the salt of an element", in_array(r#"[1,"JP"]"#)),
        ("the name _sd", in_object(r#"["s","_sd",["x"]]"#, "")),
        ("the name ...", in_object(r#"["s","...","x"]"#, "")),
        ("a name that is a number", in_object(r#"["s",1,"x"]"#, "")),
        ("two elements in _sd", in_object(r#"["s","Yamada"]"#, "")),
        ("three elements in an array", in_array(r#"["s","country","JP"]"#)),
        ("four elements", in_object(r#"["s","family_name","Yamada","x"]"#, "")),
        ("an object, not an array", in_object(r#"{"family_name":"Yamada"}"#, "")),
        ("a name the payload has", in_object(r#"["s","iss","https://other.example.org"]"#, "")),
        ("a name the same object has", in_object(r#"["s","family_name","Yamada"]"#, r#","family_name":"Tanaka""#)),
        ("the same name from two Disclosures", sd_jwt(&format!(r#""_sd":["{first_digest}","{second_digest}"]"#), &[&first, &second])),
        ("... beside another member", sd_jwt(&format!(r#""list":[{{"...":"{element_digest}","x":1}}]"#), &[&element])),
        ("_sd that is no array", sd_jwt(r#""_sd":"x""#, &[])),
        ("a digest that is no string", sd_jwt(r#""_sd":[1]"#, &[])),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified with a Disclosure that is not allowed");
}

/// S05: a digest is in the credential once (RFC 9901 section 7.1, step 4), withheld ones too, and a Disclosure nobody refers to is refused.
#[test]
fn issue444_s05_every_digest_once() {
    let (name, digest) = disclosure(r#"["salt-1","family_name","Yamada"]"#);
    let (element, element_digest) = disclosure(r#"["salt-2","JP"]"#);
    let (inner, inner_digest) = disclosure(&format!(r#"["salt-3","address",{{"_sd":["{digest}"]}}]"#));
    let withheld = base64url_encode(&sha256(b"withheld"));
    let cases = [
        ("twice in one _sd", sd_jwt(&format!(r#""_sd":["{digest}","{digest}"]"#), &[&name])),
        ("at two levels", sd_jwt(&format!(r#""_sd":["{digest}"],"work":{{"_sd":["{digest}"]}}"#), &[&name])),
        ("twice in an array", sd_jwt(&format!(r#""list":[{{"...":"{element_digest}"}},{{"...":"{element_digest}"}}]"#), &[&element])),
        ("in the payload and in a Disclosure", sd_jwt(&format!(r#""_sd":["{digest}","{inner_digest}"]"#), &[&name, &inner])),
        ("twice, and withheld", sd_jwt(&format!(r#""_sd":["{withheld}"],"work":{{"_sd":["{withheld}"]}}"#), &[])),
        ("referred to by nothing", sd_jwt("", &[&name])),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified with a repeated or an unreferenced digest");
}

/// Whether `_sd` or `...` is still in the value.
fn has_marker(value: &ClaimValue) -> bool {
    match value {
        ClaimValue::Object(map) => map.iter().any(|(k, v)| k == "_sd" || k == "..." || has_marker(v)),
        ClaimValue::Array(items) => items.iter().any(has_marker),
        _ => false,
    }
}

/// S06: claims inside a disclosed element, and elements inside a disclosed claim, are put in their place; what is withheld leaves no mark.
#[test]
fn issue444_s06_nested_disclosures_are_put_in_place() {
    // Two withheld digests: one digest in two places is refused (S05).
    let withheld = base64url_encode(&sha256(b"withheld"));
    let other = base64url_encode(&sha256(b"withheld too"));
    let (street, street_digest) = disclosure(r#"["salt-1","street","1-1"]"#);
    let (home, home_digest) = disclosure(&format!(r#"["salt-2",{{"kind":"home","_sd":["{street_digest}","{withheld}"]}}]"#));
    let (tag, tag_digest) = disclosure(r#"["salt-3","gold"]"#);
    let (tags, tags_digest) = disclosure(&format!(r#"["salt-4","tags",[{{"...":"{tag_digest}"}},{{"...":"{other}"}}]]"#));
    let compact = sd_jwt(
        &format!(r#""addresses":[{{"...":"{home_digest}"}}],"member":{{"_sd":["{tags_digest}"]}}"#),
        &[&home, &street, &tags, &tag],
    );
    let key = issuer().to_public_jwk_json();
    let expect = Expectation { issuer_jwk_json: Some(&key), now: NOW, ..Expectation::default() };
    let verified = verify_sd_jwt(&compact, &expect).unwrap();
    assert_eq!(verified.failures, vec![], "every Disclosure is referred to");
    for claim in &verified.credential.claims {
        assert!(!has_marker(&claim.value), "{} still has a mark: {:?}", claim.path, claim.value);
    }
    let all = format!("{:?}", verified.credential.claims);
    for shown in ["1-1", "home", "gold"] {
        assert!(all.contains(shown), "{shown} is not among the claims: {all}");
    }
    assert!(!all.contains(&withheld) && !all.contains(&other), "a withheld digest is shown: {all}");
}

/// S07: `exp` and `nbf` are numbers and are compared, also with a fraction (RFC 7519 section 2, NumericDate) and also when they came in a
/// Disclosure. What cannot be compared is refused, never passed over.
#[test]
fn issue444_s07_the_times() {
    let (late, late_digest) = disclosure(&format!(r#"["salt-1","exp",{}]"#, NOW - 1));
    let cases = [
        ("exp is now", sd_jwt(&format!(r#""exp":{NOW}"#), &[])),
        ("exp is past, with a fraction", sd_jwt(&format!(r#""exp":{}.5"#, NOW - 1), &[])),
        ("exp is past, as 1.79e9", sd_jwt(r#""exp":1.79e9"#, &[])),
        ("exp is a string", sd_jwt(&format!(r#""exp":"{}""#, NOW + 100), &[])),
        ("exp is null", sd_jwt(r#""exp":null"#, &[])),
        ("exp is an array", sd_jwt(&format!(r#""exp":[{}]"#, NOW + 100), &[])),
        ("exp is past, in a Disclosure", sd_jwt(&format!(r#""_sd":["{late_digest}"]"#), &[&late])),
        ("nbf is to come", sd_jwt(&format!(r#""nbf":{}"#, NOW + 1), &[])),
        ("nbf is to come, with a fraction", sd_jwt(&format!(r#""nbf":{NOW}.5"#), &[])),
        ("nbf is larger than 64 bits", sd_jwt(r#""nbf":99999999999999999999"#, &[])),
        ("nbf is a string", sd_jwt(r#""nbf":"0""#, &[])),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified although the time is past, to come, or cannot be read");
}

/// S07, the other side: the edges that are in time.
#[test]
fn issue444_s07_in_time() {
    let cases = [
        ("exp one second away", format!(r#""exp":{}"#, NOW + 1)),
        ("exp with a fraction, to come", format!(r#""exp":{}.5"#, NOW + 1)),
        ("nbf is now", format!(r#""nbf":{NOW}"#)),
        ("both", format!(r#""nbf":{},"exp":{}"#, NOW - 10, NOW + 10)),
    ];
    for (case, rest) in &cases {
        assert_eq!(verify(&sd_jwt(rest, &[])), Ok(vec![]), "{case}");
    }
}

/// S08: a Key Binding JWT says ES256 and has `iat`, `aud`, `nonce` (RFC 9901 section 4.3), also when the caller gave no audience and no nonce.
#[test]
fn issue444_s08_the_key_binding() {
    let sd = sd_jwt(&with_cnf(""), &[]);
    let no_key = sd_jwt("", &[]);
    let kb = |members: String| key_bound(&sd, KB_HEADER, &members);
    let cases = [
        ("alg none", key_bound(&sd, r#"{"alg":"none","typ":"kb+jwt"}"#, &kb_members())),
        ("alg missing", key_bound(&sd, r#"{"typ":"kb+jwt"}"#, &kb_members())),
        ("typ missing", key_bound(&sd, r#"{"alg":"ES256"}"#, &kb_members())),
        ("no iat", kb(format!(r#""aud":"{AUD}","nonce":"{NONCE}""#))),
        ("iat is a string", kb(format!(r#""iat":"{NOW}","aud":"{AUD}","nonce":"{NONCE}""#))),
        ("no aud", kb(format!(r#""iat":{NOW},"nonce":"{NONCE}""#))),
        ("aud is a number", kb(format!(r#""iat":{NOW},"aud":1,"nonce":"{NONCE}""#))),
        ("no nonce", kb(format!(r#""iat":{NOW},"aud":"{AUD}""#))),
        ("nonce is a number", kb(format!(r#""iat":{NOW},"aud":"{AUD}","nonce":1"#))),
        ("no cnf in the credential", key_bound(&no_key, KB_HEADER, &kb_members())),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified with a Key Binding JWT that is not whole");
    // Asked for, the missing member is refused whatever the reason given.
    for (case, compact) in &cases {
        let asked = verify_at(compact, NOW, Some(AUD), Some(NONCE));
        assert!(!asked.is_ok_and(|f| f.is_empty()), "{case}: verified with an audience and a nonce asked for");
    }
}

/// S09: the issuer's key: an EC P-256 JWK with its own `x` and `y` (RFC 7518 section 6.2). A key that was given and cannot be read is a failed
/// signature, not "no key was given".
#[test]
fn issue444_s09_the_issuers_jwk() {
    let compact = sd_jwt("", &[]);
    let (x, y) = (base64url_encode(&issuer().x), base64url_encode(&issuer().y));
    let keys = [
        ("no kty", format!(r#"{{"crv":"P-256","x":"{x}","y":"{y}"}}"#)),
        ("kty OKP", format!(r#"{{"kty":"OKP","crv":"P-256","x":"{x}","y":"{y}"}}"#)),
        ("no crv", format!(r#"{{"kty":"EC","x":"{x}","y":"{y}"}}"#)),
        ("crv P-384", format!(r#"{{"kty":"EC","crv":"P-384","x":"{x}","y":"{y}"}}"#)),
        ("no y", format!(r#"{{"kty":"EC","crv":"P-256","x":"{x}"}}"#)),
        ("x twice", format!(r#"{{"kty":"EC","crv":"P-256","x":"AAAA","x":"{x}","y":"{y}"}}"#)),
        ("inside another member", format!(r#"{{"jwk":{{"kty":"EC","crv":"P-256","x":"{x}","y":"{y}"}}}}"#)),
        ("not JSON", "not a key".to_string()),
        ("empty", String::new()),
    ];
    let mut wrong = Vec::new();
    for (case, jwk) in &keys {
        let expect = Expectation { issuer_jwk_json: Some(jwk), now: NOW, ..Expectation::default() };
        let failures = verify_sd_jwt(&compact, &expect).unwrap().failures;
        if failures != vec![VerifyFailure::IssuerSignature] || parse_sd_jwt(&compact, Some(jwk)).unwrap().signature_valid != Some(false) {
            wrong.push((*case, failures));
        }
    }
    assert_eq!(wrong, vec![], "a key that cannot be used must fail the signature");
    // With no key given the answer stays "no key".
    let none = Expectation { now: NOW, ..Expectation::default() };
    assert_eq!(verify_sd_jwt(&compact, &none).unwrap().failures, vec![VerifyFailure::NoIssuerKey]);
}

/// S10: a private JWK: its members are its own (not another object's), each once, `x` and `y` there and the public point of `d`.
#[test]
fn issue444_s10_the_private_jwk() {
    let key = holder();
    let private = key.to_private_jwk_json();
    assert_eq!(Es256KeyPair::from_jwk_json(&private), Some(key.clone()), "its own form reads");
    // Other members, blanks and another order do not matter.
    let spaced = private.replacen('{', r#"{ "kid" : "1" , "use":"sig", "#, 1);
    assert_eq!(Es256KeyPair::from_jwk_json(&spaced), Some(key.clone()));
    let (x, y) = (base64url_encode(&key.x), base64url_encode(&key.y));
    let cases = [
        ("no x", private.replace(&format!(r#","x":"{x}""#), "")),
        ("no y", private.replace(&format!(r#","y":"{y}""#), "")),
        ("y is a number", private.replace(&format!(r#""y":"{y}""#), r#""y":1"#)),
        ("inside another member", format!(r#"{{"jwk":{}}}"#, private.as_str())),
        ("kty twice", private.replacen('{', r#"{"kty":"EC","#, 1)),
        ("text after the key", format!("{} x", private.as_str())),
        ("text before the key", format!("x {}", private.as_str())),
        ("cut off", private.strip_suffix('}').unwrap().to_string()),
    ];
    for (case, jwk) in &cases {
        assert_ne!(jwk.as_str(), private.as_str(), "{case}: the case changes something");
    }
    let read: Vec<&str> = cases.iter().filter(|(_, jwk)| Es256KeyPair::from_jwk_json(jwk).is_some()).map(|(name, _)| *name).collect();
    assert_eq!(read, Vec::<&str>::new(), "read as a private key");
}

/// S11: a member name is once in an object (RFC 9901 section 7.1 wants the payload to be unambiguous; RFC 8259 section 4), in JSON read alone and
/// in every JSON of a credential.
#[test]
fn issue444_s11_a_json_name_once() {
    let json = [
        ("at the top", r#"{"a":1,"a":1}"#),
        ("inside an object", r#"{"o":{"a":1,"b":2,"a":3}}"#),
        ("inside an array", r#"[{"a":1,"a":2}]"#),
        ("written with an escape", "{\"a\":1,\"\\u0061\":2}"),
        ("the empty name", r#"{"":1,"":2}"#),
    ];
    let mut read: Vec<&str> = json.iter().filter(|(_, text)| ClaimValue::parse_json(text).is_ok()).map(|(name, _)| *name).collect();
    for right in [r#"{"a":{"a":1},"b":{"a":1}}"#, r#"[{"a":1},{"a":1}]"#, r#"{"a":1,"A":2}"#, "{}"] {
        assert!(ClaimValue::parse_json(right).is_ok(), "{right}");
    }
    let (twice, digest) = disclosure(r#"["s","address",{"city":"A","city":"B"}]"#);
    let credentials = [
        ("the header", sd_jwt_with_header(r#"{"alg":"none","alg":"ES256","typ":"dc+sd-jwt"}"#, "", &[])),
        ("the payload", sd_jwt(&format!(r#""exp":1,"exp":{}"#, NOW + 100), &[])),
        ("a Disclosure", sd_jwt(&format!(r#""_sd":["{digest}"]"#), &[&twice])),
        ("the Key Binding JWT", key_bound(&sd_jwt(&with_cnf(""), &[]), KB_HEADER, &format!(r#""nonce":"old",{}"#, kb_members()))),
    ];
    read.extend(taken(&credentials));
    assert_eq!(read, Vec::<&str>::new(), "taken with a name that is there twice");
}

/// S12: the holder's side refuses the same credentials, so a broken one is not sent on with the holder's signature (RFC 9901 section 7.2).
#[test]
fn issue444_s12_presenting_a_broken_credential() {
    let (good, good_digest) = disclosure(r#"["s","family_name","Yamada"]"#);
    let (salt, salt_digest) = disclosure(r#"[1,"family_name","Yamada"]"#);
    let (short, short_digest) = disclosure(r#"["s","Yamada"]"#);
    let (reserved, reserved_digest) = disclosure(r#"["s","_sd",["x"]]"#);
    let present = |compact: &str| present_existing_sd_jwt(compact, None, AUD, NONCE, NOW, &holder());
    let right = sd_jwt(&with_cnf(&format!(r#""_sd":["{good_digest}"]"#)), &[&good]);
    let presented = present(&right).unwrap();
    assert_eq!(presented.disclosed_paths, vec!["family_name".to_string()]);
    assert_eq!(verify_at(&presented.kb.vp_token, NOW, Some(AUD), Some(NONCE)), Ok(vec![]));
    let cases = [
        ("a number as the salt", sd_jwt(&with_cnf(&format!(r#""_sd":["{salt_digest}"]"#)), &[&salt])),
        ("two elements in _sd", sd_jwt(&with_cnf(&format!(r#""_sd":["{short_digest}"]"#)), &[&short])),
        ("the name _sd", sd_jwt(&with_cnf(&format!(r#""_sd":["{reserved_digest}"]"#)), &[&reserved])),
        ("a digest twice", sd_jwt(&with_cnf(&format!(r#""_sd":["{good_digest}","{good_digest}"]"#)), &[&good])),
        ("referred to by nothing", sd_jwt(&with_cnf(""), &[&good])),
        ("two ~", right.replacen('~', "~~", 1)),
        ("a blank part", format!("{right} ~")),
    ];
    let sent: Vec<&str> = cases.iter().filter(|(_, compact)| present(compact).is_ok()).map(|(name, _)| *name).collect();
    assert_eq!(sent, Vec::<&str>::new(), "presented with the holder's signature");
}

/// S13: `crit` names what a reader must understand (RFC 7515 section 4.1.11), and nothing beyond the RFC is understood here: with it, or with a `crit` that is not in its form, the
/// signature proves nothing, though it is right in every one of these. The holder sends no such credential on.
#[test]
fn issue444_s13_what_must_be_understood() {
    let crits = [("a name nobody knows", r#"["exp-policy"],"exp-policy":1"#), ("a name that is not there", r#"["exp-policy"]"#), ("empty", "[]"), ("no array", r#""exp-policy""#), ("null", "null")];
    let mut wrong = Vec::new();
    for (case, crit) in crits {
        let compact = sd_jwt_with_header(&format!(r#"{{"alg":"ES256","typ":"dc+sd-jwt","crit":{crit}}}"#), &with_cnf(""), &[]);
        if verify(&compact) != Ok(vec![VerifyFailure::IssuerSignature]) {
            wrong.push(format!("the issuer's JWT, {case}: {:?}", verify(&compact)));
        }
        if present_existing_sd_jwt(&compact, None, AUD, NONCE, NOW, &holder()).is_ok() {
            wrong.push(format!("the issuer's JWT, {case}: the holder sends it on"));
        }
        let bound = key_bound(&sd_jwt(&with_cnf(""), &[]), &format!(r#"{{"alg":"ES256","typ":"kb+jwt","crit":{crit}}}"#), &kb_members());
        let found = verify_at(&bound, NOW, Some(AUD), Some(NONCE));
        if found != Ok(vec![VerifyFailure::KeyBindingForm]) {
            wrong.push(format!("the Key Binding JWT, {case}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // The same two with no `crit`.
    let plain = sd_jwt(&with_cnf(""), &[]);
    assert_eq!(verify(&plain), Ok(vec![]));
    assert!(present_existing_sd_jwt(&plain, None, AUD, NONCE, NOW, &holder()).is_ok());
    assert_eq!(verify_at(&key_bound(&plain, KB_HEADER, &kb_members()), NOW, Some(AUD), Some(NONCE)), Ok(vec![]));
}
