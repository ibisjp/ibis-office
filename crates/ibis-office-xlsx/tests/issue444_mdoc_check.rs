// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! #444: what an mdoc must be before the credentials pane says "verified" (tasks/doc/test-design/issue-444.md, M01 to M08). Everything goes through
//! `check_credential`, what the pane calls. Every mdoc here is signed by the test's own issuer after it was changed, so only the rule under test can
//! refuse it. Each test lists every form that got through.

use ibis_office_xlsx::verifiable_credentials::check_credential;
use ibis_vc::CborValue::{Array, Bytes, Map, Negative, Tag, Text, Unsigned};
use ibis_vc::{CborValue, ClaimValue, Es256KeyPair, base64url_encode, cose_sign1_to_be_signed, encode_cbor, sha256};

/// 2027-01-15T08:00:00Z.
const NOW: i64 = 1_800_000_000;
const DOC_TYPE: &str = "org.example.member.1";
const NAME_SPACE: &str = "org.example.member";

const EXPIRED: &str = "xlsx.verifiable-credential.failure.expired";
const NOT_YET: &str = "xlsx.verifiable-credential.failure.not-yet-valid";
const KEY_BINDING: &str = "xlsx.verifiable-credential.failure.key-binding-missing";
const NO_KEY: &str = "xlsx.verifiable-credential.failure.no-issuer-key";
const SIGNATURE: &str = "xlsx.verifiable-credential.failure.issuer-signature";

type Entries = Vec<(CborValue, CborValue)>;

fn issuer() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc issue444: issuer")).unwrap()
}

fn text(s: &str) -> CborValue {
    Text(s.to_string())
}

fn entries(list: &[(&str, CborValue)]) -> Entries {
    list.iter().map(|(k, v)| (text(k), v.clone())).collect()
}

fn set(map: &mut Entries, key: &str, value: CborValue) {
    match map.iter_mut().find(|(k, _)| k.as_text() == Some(key)) {
        Some(entry) => entry.1 = value,
        None => map.push((text(key), value)),
    }
}

fn remove(map: &mut Entries, key: &str) {
    map.retain(|(k, _)| k.as_text() != Some(key));
}

/// `24(bstr)`.
fn embedded(bytes: Vec<u8>) -> CborValue {
    Tag(24, Box::new(Bytes(bytes)))
}

fn item(id: CborValue, name: &str, value: &str) -> Entries {
    entries(&[("digestID", id), ("random", Bytes(vec![7; 16])), ("elementIdentifier", text(name)), ("elementValue", text(value))])
}

fn digest_of(item: &CborValue) -> CborValue {
    Bytes(sha256(&encode_cbor(item)).to_vec())
}

/// An mdoc before it is signed: two items shown (family_name, given_name) and the digest of a third that is withheld.
struct Draft {
    doc: Entries,
    name_spaces: Vec<(&'static str, Vec<CborValue>)>,
    mso: Entries,
    /// The digests of `NAME_SPACE` in the MSO.
    digests: Entries,
    protected: CborValue,
    unprotected: CborValue,
    /// How many times the document is in the DeviceResponse.
    documents: usize,
    after_mso: Vec<u8>,
    mso_tagged: bool,
    after_response: Vec<u8>,
}

fn validity(from: &str, until: &str) -> CborValue {
    let date = |s: &str| Tag(0, Box::new(text(s)));
    Map(entries(&[("signed", date(from)), ("validFrom", date(from)), ("validUntil", date(until))]))
}

fn draft() -> Draft {
    let items: Vec<CborValue> = [(0, "family_name", "Yamada"), (1, "given_name", "Taro")]
        .map(|(id, name, value)| embedded(encode_cbor(&Map(item(Unsigned(id), name, value)))))
        .to_vec();
    let mut digests: Entries = items.iter().enumerate().map(|(id, i)| (Unsigned(id as u64), digest_of(i))).collect();
    digests.push((Unsigned(2), Bytes(sha256(b"withheld").to_vec())));
    Draft {
        doc: entries(&[("docType", text(DOC_TYPE))]),
        name_spaces: vec![(NAME_SPACE, items)],
        mso: entries(&[
            ("version", text("1.0")),
            ("digestAlgorithm", text("SHA-256")),
            ("docType", text(DOC_TYPE)),
            ("validityInfo", validity("2026-01-01T00:00:00Z", "2028-01-01T00:00:00Z")),
        ]),
        digests,
        protected: Map(vec![(Unsigned(1), Negative(-7))]),
        unprotected: Map(vec![]),
        documents: 1,
        after_mso: Vec::new(),
        mso_tagged: true,
        after_response: Vec::new(),
    }
}

impl Draft {
    fn items(&mut self) -> &mut Vec<CborValue> {
        &mut self.name_spaces[0].1
    }

    /// Signs the draft and writes the DeviceResponse as Base64url text.
    fn sign(mut self) -> String {
        if !self.mso.iter().any(|(k, _)| k.as_text() == Some("valueDigests")) {
            let digests = Map(vec![(text(NAME_SPACE), Map(self.digests.clone()))]);
            self.mso.push((text("valueDigests"), digests));
        }
        let mut mso = encode_cbor(&Map(self.mso));
        mso.extend_from_slice(&self.after_mso);
        let payload = if self.mso_tagged { encode_cbor(&embedded(mso)) } else { mso };
        let protected = encode_cbor(&self.protected);
        let signature = issuer().sign_es256(&cose_sign1_to_be_signed(&protected, &[], &payload));
        let auth = Array(vec![Bytes(protected), self.unprotected, Bytes(payload), Bytes(signature.to_vec())]);
        let spaces = self.name_spaces.into_iter().map(|(name, items)| (text(name), Array(items))).collect();
        self.doc.push((text("issuerSigned"), Map(entries(&[("nameSpaces", Map(spaces)), ("issuerAuth", auth)]))));
        let response = Map(entries(&[("version", text("1.0")), ("documents", Array(vec![Map(self.doc); self.documents])), ("status", Unsigned(0))]));
        let mut bytes = encode_cbor(&response);
        bytes.extend_from_slice(&self.after_response);
        base64url_encode(&bytes)
    }
}

fn made(change: impl FnOnce(&mut Draft)) -> String {
    let mut d = draft();
    change(&mut d);
    d.sign()
}

/// The ids of what failed (or the error), with the right issuer's key. Every id must have its words.
fn check(mdoc: &str) -> Result<Vec<String>, String> {
    let key = issuer().to_public_jwk_json();
    let failures = check_credential(mdoc, Some(&key), None, None, NOW)?.failures;
    let table = include_str!("../../ibis-office-base/i18n/en/xlsx.tsv");
    for id in &failures {
        assert!(table.lines().any(|line| line.split('\t').next() == Some(id)), "{id} has no words");
    }
    Ok(failures)
}

fn taken<'a>(cases: &'a [(&'a str, String)]) -> Vec<&'a str> {
    cases.iter().filter(|(_, mdoc)| check(mdoc).is_ok_and(|failures| failures.is_empty())).map(|(name, _)| *name).collect()
}

fn with_validity(from: &str, until: &str) -> String {
    made(|d| set(&mut d.mso, "validityInfo", validity(from, until)))
}

/// M01: what was right stays right, with the same claims: a withheld digest, a second name space that is withheld whole, the ids not in order.
#[test]
fn issue444_m01_right_mdocs_stay_verified() {
    let key = issuer().to_public_jwk_json();
    let plain = made(|_| {});
    let checked = check_credential(&plain, Some(&key), None, None, NOW).unwrap();
    assert_eq!(checked.failures, Vec::<String>::new());
    let claims: Vec<(&str, &ClaimValue)> = checked.credential.claims.iter().map(|c| (c.path.as_str(), &c.value)).collect();
    assert_eq!(claims, [("family_name", &ClaimValue::String("Yamada".into())), ("given_name", &ClaimValue::String("Taro".into()))]);
    assert_eq!(checked.credential.vct_or_doctype, DOC_TYPE);
    let cases = [
        ("one item of the two", made(|d| drop(d.items().pop()))),
        ("the items in the other order", made(|d| d.items().reverse())),
        (
            "another name space, withheld",
            made(|d| {
                let spaces = Map(vec![(text(NAME_SPACE), Map(d.digests.clone())), (text("org.example.other"), Map(d.digests.clone()))]);
                set(&mut d.mso, "valueDigests", spaces);
            }),
        ),
        ("a member of the MSO nobody knows", made(|d| set(&mut d.mso, "status", Map(vec![])))),
        ("blanks around what was pasted", format!(" {plain}\r\n")),
        ("in time by a minute", with_validity("2027-01-15T07:59:00Z", "2027-01-15T08:01:00Z")),
    ];
    for (case, mdoc) in &cases {
        assert_eq!(check(mdoc), Ok(vec![]), "{case}");
    }
}

/// M02: `validFrom` and `validUntil` are compared with now, and the reason says which (ISO/IEC 18013-5, 9.1.2.4 and 9.3.1).
#[test]
fn issue444_m02_the_validity() {
    let cases = [
        ("expired long ago", with_validity("2020-01-01T00:00:00Z", "2021-01-01T00:00:00Z"), vec![EXPIRED]),
        ("expired a minute ago", with_validity("2026-01-01T00:00:00Z", "2027-01-15T07:59:00Z"), vec![EXPIRED]),
        ("valid in a minute", with_validity("2027-01-15T08:01:00Z", "2028-01-01T00:00:00Z"), vec![NOT_YET]),
        // With an offset the written hour and the hour in UTC are on different sides of now.
        ("expired, +09:00", with_validity("2026-01-01T00:00:00Z", "2027-01-15T16:59:00+09:00"), vec![EXPIRED]),
        ("to come, -01:00", with_validity("2027-01-15T07:59:00-01:00", "2028-01-01T00:00:00Z"), vec![NOT_YET]),
        ("in time, +09:00", with_validity("2027-01-15T16:59:00+09:00", "2027-01-15T17:01:00+09:00"), vec![]),
        ("in time, -05:30", with_validity("2026-01-01T00:00:00Z", "2027-01-15T02:31:00-05:30"), vec![]),
    ];
    let mut wrong = Vec::new();
    for (case, mdoc, expected) in &cases {
        let found = check(mdoc);
        if found.as_ref().ok().map(|f| f.iter().map(String::as_str).collect::<Vec<_>>()) != Some(expected.clone()) {
            wrong.push(format!("{case}: {found:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// M03: a time that is not there, is no date, or is not written as RFC 3339 is refused, never passed over.
#[test]
fn issue444_m03_times_that_cannot_be_read() {
    let mut cases: Vec<(&str, String)> = vec![
        ("no validityInfo", made(|d| remove(&mut d.mso, "validityInfo"))),
        ("validityInfo is no map", made(|d| set(&mut d.mso, "validityInfo", text("2028-01-01T00:00:00Z")))),
    ];
    for (name, member) in [("no validFrom", "validFrom"), ("no validUntil", "validUntil")] {
        let Map(mut times) = validity("2026-01-01T00:00:00Z", "2028-01-01T00:00:00Z") else { unreachable!() };
        remove(&mut times, member);
        cases.push((name, made(|d| set(&mut d.mso, "validityInfo", Map(times)))));
        let Map(mut times) = validity("2026-01-01T00:00:00Z", "2028-01-01T00:00:00Z") else { unreachable!() };
        set(&mut times, member, Unsigned(1_900_000_000));
        cases.push((if member == "validFrom" { "validFrom is a number" } else { "validUntil is a number" }, made(|d| set(&mut d.mso, "validityInfo", Map(times)))));
    }
    for until in [
        "",
        "2028-01-01",
        "2028-01-01T00:00:00",
        "2028-02-30T00:00:00Z",
        "2029-02-29T00:00:00Z",
        "2028-13-01T00:00:00Z",
        "2028-00-01T00:00:00Z",
        "2028-01-01T24:00:00Z",
        "2028-01-01T00:60:00Z",
        "2028-1-1T0:0:0Z",
        "+2028-01-01T00:00:00Z",
        "2028-01-01T+0:00:00Z",
        "2028-01-01T00:00:00+24:00",
        "2028-01-01T00:00:00+09",
        "2028-01-01T00:00:00+0900",
        "2028-01-01T00:00:00Z junk",
        " 2028-01-01T00:00:00Z",
        "2028-01-01T00:00:00.Z",
        "2028-01-01T00:00:00.5x7Z",
        "2028/01/01 00:00:00Z",
    ] {
        cases.push((until, with_validity("2026-01-01T00:00:00Z", until)));
    }
    // A leap day that is there reads.
    assert_eq!(check(&with_validity("2024-02-29T00:00:00Z", "2028-02-29T00:00:00Z")), Ok(vec![]));
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified although a time cannot be read");
}

/// M04: the pane cannot check an mdoc's device signature against an audience and a nonce, so when either is asked for it says so.
#[test]
fn issue444_m04_an_audience_or_a_nonce_asked_for() {
    let key = issuer().to_public_jwk_json();
    let mdoc = made(|_| {});
    for (audience, nonce) in [(Some("https://verifier.example.org"), None), (None, Some("n-444")), (Some("https://verifier.example.org"), Some("n-444"))] {
        let checked = check_credential(&mdoc, Some(&key), audience, nonce, NOW).unwrap();
        assert_eq!(checked.failures, vec![KEY_BINDING.to_string()], "audience {audience:?}, nonce {nonce:?}");
    }
    assert_eq!(check(&mdoc), Ok(vec![]), "nothing asked for");
}

/// M05: every item shown has its own digest in the MSO. A right item beside it does not make up for one that has none.
#[test]
fn issue444_m05_every_item_has_its_digest() {
    let with_item = |fields: Entries| made(move |d| d.items().push(embedded(encode_cbor(&Map(fields)))));
    let mut no_id = item(Unsigned(0), "age_over_21", "yes");
    remove(&mut no_id, "digestID");
    let cases = [
        ("a digestID the MSO does not have", with_item(item(Unsigned(99), "age_over_21", "yes"))),
        ("a digestID below zero", with_item(item(Negative(-1), "age_over_21", "yes"))),
        ("a digestID that is text", with_item(item(text("0"), "age_over_21", "yes"))),
        ("no digestID", with_item(no_id)),
        ("another item's digestID", with_item(item(Unsigned(0), "age_over_21", "yes"))),
        ("the withheld item's digestID", with_item(item(Unsigned(2), "age_over_21", "yes"))),
        (
            "a name space the MSO does not have",
            made(|d| d.name_spaces.push(("org.example.other", vec![embedded(encode_cbor(&Map(item(Unsigned(0), "age_over_21", "yes"))))]))),
        ),
        (
            "the same item twice",
            made(|d| {
                let first = d.items()[0].clone();
                d.items().push(first);
            }),
        ),
        (
            "a digestID twice in the MSO, the wrong digest first",
            made(|d| d.digests.insert(0, (Unsigned(0), Bytes(vec![0; 32])))),
        ),
        (
            "a digestID twice in the MSO, the wrong digest last",
            made(|d| d.digests.push((Unsigned(0), Bytes(vec![0; 32])))),
        ),
        (
            "a digest that is text",
            made(|d| {
                let withheld = d.digests.len() - 2;
                d.digests[withheld].1 = text("digest");
            }),
        ),
        ("no valueDigests for the name space", made(|d| set(&mut d.mso, "valueDigests", Map(vec![])))),
        ("no item at all", made(|d| d.items().clear())),
        ("no name space at all", made(|d| d.name_spaces.clear())),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified although an item has no digest of its own");
}

/// M06: the digests are checked with SHA-256 only, so an MSO that names another algorithm, or none, is refused.
#[test]
fn issue444_m06_the_digest_algorithm() {
    let with = |value: CborValue| made(move |d| set(&mut d.mso, "digestAlgorithm", value));
    let cases = [
        ("SHA-512", with(text("SHA-512"))),
        ("SHA-384", with(text("SHA-384"))),
        ("MD5", with(text("MD5"))),
        ("sha-256 in small letters", with(text("sha-256"))),
        ("a number", with(Negative(-16))),
        ("not there", made(|d| remove(&mut d.mso, "digestAlgorithm"))),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified with an algorithm that was not checked");
}

/// M07: the document's `docType` is the signed one (ISO/IEC 18013-5, 9.3.1), so the type the pane shows cannot be changed or left out.
#[test]
fn issue444_m07_the_document_type() {
    let cases = [
        ("another docType outside", made(|d| set(&mut d.doc, "docType", text("org.iso.18013.5.1.mDL")))),
        ("no docType outside", made(|d| remove(&mut d.doc, "docType"))),
        ("a docType outside that is no text", made(|d| set(&mut d.doc, "docType", Unsigned(1)))),
        ("another docType in the MSO", made(|d| set(&mut d.mso, "docType", text("org.iso.18013.5.1.mDL")))),
        ("no docType in the MSO", made(|d| remove(&mut d.mso, "docType"))),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified with a type the issuer did not sign");
}

/// M08: the CBOR: nothing after the item that was read, every key once in a map, the items and the MSO in tag 24 around bytes.
#[test]
fn issue444_m08_the_cbor() {
    // Puts `raw` in place of the first item, with its own digest signed.
    let first_item = |raw: CborValue| {
        made(move |d| {
            d.digests[0].1 = digest_of(&raw);
            d.items()[0] = raw;
        })
    };
    let fields = item(Unsigned(0), "family_name", "Yamada");
    let mut trailing = encode_cbor(&Map(fields.clone()));
    trailing.push(0);
    let mut twice = fields.clone();
    twice.insert(0, (text("elementValue"), text("Tanaka")));
    let cases = [
        ("a byte after the response", made(|d| d.after_response = vec![0])),
        ("a byte after the MSO", made(|d| d.after_mso = vec![0])),
        ("a byte after an item", first_item(embedded(trailing))),
        ("docType twice in the document", made(|d| d.doc.push((text("docType"), text("org.iso.18013.5.1.mDL"))))),
        ("docType twice in the MSO", made(|d| d.mso.push((text("docType"), text("org.iso.18013.5.1.mDL"))))),
        ("validityInfo twice in the MSO", made(|d| d.mso.push((text("validityInfo"), validity("2020-01-01T00:00:00Z", "2021-01-01T00:00:00Z"))))),
        ("elementValue twice in an item", first_item(embedded(encode_cbor(&Map(twice))))),
        ("alg twice in the protected header", made(|d| d.protected = Map(vec![(Unsigned(1), Negative(-7)), (Unsigned(1), Negative(-8))]))),
        ("an item with no tag 24", first_item(Map(fields.clone()))),
        ("an item in tag 25", first_item(Tag(25, Box::new(Bytes(encode_cbor(&Map(fields.clone()))))))),
        ("an item that is bytes with no tag", first_item(Bytes(encode_cbor(&Map(fields))))),
        ("an MSO with no tag 24", made(|d| d.mso_tagged = false)),
    ];
    assert_eq!(taken(&cases), Vec::<&str>::new(), "verified although the CBOR is not in its form");
}

/// The other side: no key is no check, another's key or no `issuerAuth` is a failed signature.
#[test]
fn issue444_the_key_still_decides() {
    let mdoc = made(|_| {});
    assert_eq!(check_credential(&mdoc, None, None, None, NOW).unwrap().failures, vec![NO_KEY.to_string()]);
    let other = Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc issue444: other")).unwrap().to_public_jwk_json();
    assert_eq!(check_credential(&mdoc, Some(&other), None, None, NOW).unwrap().failures, vec![SIGNATURE.to_string()]);
    let items = draft().name_spaces.remove(0).1;
    let signed = Map(entries(&[("nameSpaces", Map(vec![(text(NAME_SPACE), Array(items))]))]));
    let document = Map(entries(&[("docType", text(DOC_TYPE)), ("issuerSigned", signed)]));
    let no_auth = base64url_encode(&encode_cbor(&Map(entries(&[("documents", Array(vec![document]))]))));
    assert!(!check(&no_auth).is_ok_and(|failures| failures.is_empty()), "verified with no issuerAuth");
    let es384 = made(|d| d.protected = Map(vec![(Unsigned(1), Negative(-35))]));
    assert!(!check(&es384).is_ok_and(|failures| failures.is_empty()), "verified with ES384 in the header");
}

/// M10: `crit` (label 2, RFC 9052 section 3.1) names what a reader must understand, and nothing is understood here; it must be in the protected header. The signature is right in every one.
#[test]
fn issue444_m10_what_must_be_understood() {
    let alg = || (Unsigned(1), Negative(-7));
    let crit = |value: CborValue| (Unsigned(2), value);
    let cases = [
        ("a label nobody knows", made(|d| d.protected = Map(vec![alg(), crit(Array(vec![Unsigned(99)])), (Unsigned(99), Unsigned(1))]))),
        ("alg itself", made(|d| d.protected = Map(vec![alg(), crit(Array(vec![Unsigned(1)]))]))),
        ("empty", made(|d| d.protected = Map(vec![alg(), crit(Array(vec![]))]))),
        ("no array", made(|d| d.protected = Map(vec![alg(), crit(Unsigned(1))]))),
        ("not in the protected header", made(|d| d.unprotected = Map(vec![crit(Array(vec![Unsigned(99)])), (Unsigned(99), Unsigned(1))]))),
    ];
    let mut wrong = Vec::new();
    for (case, mdoc) in &cases {
        let found = check(mdoc);
        if found != Ok(vec![SIGNATURE.to_string()]) {
            wrong.push(format!("{case}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Another label that is not protected (the issuer's certificates are there) is no reason.
    assert_eq!(check(&made(|d| d.unprotected = Map(vec![(Unsigned(33), Bytes(vec![1]))]))), Ok(vec![]));
}

/// M11: the pane shows one document, so a DeviceResponse with more is not read: nothing is left out without a word.
#[test]
fn issue444_m11_one_document() {
    assert_eq!(check(&made(|_| {})), Ok(vec![]));
    for count in [0, 2, 3] {
        let found = check(&made(|d| d.documents = count));
        assert!(found.is_err(), "{count} documents: {found:?}");
    }
}

/// For the check on a screen (iOS, Windows: tasks/doc/test-design/issue-444.md 4): an mdoc in time today, one expired long ago and the issuer's public key, written to
/// the folder `IBIS_444_OUT` names (pasted into the pane by hand). Not a test of its own: run with `--ignored` where the texts are needed.
#[test]
#[ignore = "writes the texts of the screen check"]
fn issue444_texts_for_the_screen() {
    let out = std::path::PathBuf::from(std::env::var("IBIS_444_OUT").expect("IBIS_444_OUT: the folder to write to"));
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("mdoc-in-time.txt"), with_validity("2026-01-01T00:00:00Z", "2030-01-01T00:00:00Z")).unwrap();
    std::fs::write(out.join("mdoc-expired.txt"), with_validity("2020-01-01T00:00:00Z", "2021-01-01T00:00:00Z")).unwrap();
    std::fs::write(out.join("issuer-key.json"), issuer().to_public_jwk_json()).unwrap();
}
