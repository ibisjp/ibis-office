// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0243 T1–T7 (`tasks/doc/test-design/K0243-mdoc-csprng.md`):
//! ISO/IEC 18013-5 `IssuerSignedItem.random` must come from the OS/WebCrypto CSPRNG (`sd_jwt::random_bytes::<16>()`)
//! and never from `ibis_calc::random` or a deterministic fallback seed.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use ibis_doc_model::{
    CellKind, CellValue, DefinedName, EmuRect, Presentation, Shape, ShapeId, ShapeKind, Sheet,
    SheetCell, SheetState, Slide, SlideId, Workbook, WorkbookSheet,
};
use ibis_vc::sd_jwt_mdoc::{
    P256PublicKey, issue_holder_bound_mdoc, parse_issuer_signed_mdoc, prepare_mdoc,
};
use ibis_vc::{
    BindingSource, BoundClaim, CborValue, ClaimValue, Es256KeyPair, Expectation, MdocOptions,
    SdJwtOptions, SheetClaimBindings, decode_cbor, encode_cbor, issue_mdoc, issue_sd_jwt,
    issue_sheet_mdoc, parse_mdoc_bytes, sha256, verify_cose_sign1, verify_sd_jwt,
};

static STAND_IN_LOCK: Mutex<()> = Mutex::new(());

struct StandInGuard(#[allow(dead_code)] MutexGuard<'static, ()>);

impl StandInGuard {
    fn enable() -> Self {
        let guard = STAND_IN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ibis_calc::random::use_stand_ins(true);
        Self(guard)
    }
}

impl Drop for StandInGuard {
    fn drop(&mut self) {
        ibis_calc::random::use_stand_ins(false);
    }
}

fn issuer() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc k0243: issuer")).unwrap()
}

fn holder() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc k0243: holder")).unwrap()
}

fn as_map(v: &CborValue) -> &[(CborValue, CborValue)] {
    match v {
        CborValue::Map(entries) => entries,
        other => panic!("expected CBOR Map, got {other:?}"),
    }
}

fn make_bindings(entries: &[(&str, ClaimValue, bool, bool)]) -> SheetClaimBindings {
    SheetClaimBindings {
        slide: SlideId(1),
        claims: entries
            .iter()
            .enumerate()
            .map(|(i, (path, val, selective, disclose))| BoundClaim {
                path: vec![(*path).into()],
                path_str: (*path).into(),
                selective: *selective,
                value: val.clone(),
                disclose: *disclose,
                source: BindingSource::Cell { row: i as u32, column: 1 },
            })
            .collect(),
        disclosures: BTreeMap::new(),
    }
}

fn standard_bindings() -> SheetClaimBindings {
    make_bindings(&[
        ("vct", ClaimValue::String("org.iso.18013.5.1.mDL".into()), false, true),
        ("family_name", ClaimValue::String("Yamada".into()), true, true),
        ("given_name", ClaimValue::String("Taro".into()), true, true),
        ("birth_date", ClaimValue::String("1990-01-01".into()), true, false),
        ("document_number", ClaimValue::String("123456789012".into()), true, true),
    ])
}

/// Extracts `(digestID, elementIdentifier, random_bytes, elementValue)` for every `IssuerSignedItem` in a `DeviceResponse`.
fn extract_items(device_response: &[u8]) -> Vec<(u64, String, Vec<u8>, CborValue)> {
    let root = decode_cbor(device_response).expect("decode DeviceResponse");
    let docs = root.map_get("documents").and_then(CborValue::as_array).expect("documents");
    let issuer_signed = docs[0].map_get("issuerSigned").expect("issuerSigned");
    let ns_map = as_map(issuer_signed.map_get("nameSpaces").expect("nameSpaces"));
    let mut out = Vec::new();
    for (_, items_val) in ns_map {
        let items = items_val.as_array().expect("namespace items array");
        for tagged in items {
            let inner_bytes = match tagged {
                CborValue::Tag(24, b) => b.as_bytes().expect("Tag 24 bytes"),
                other => panic!("expected Tag(24, Bytes), got {other:?}"),
            };
            let item = decode_cbor(inner_bytes).expect("decode IssuerSignedItem");
            let digest_id = match item.map_get("digestID") {
                Some(CborValue::Unsigned(n)) => *n,
                other => panic!("digestID: {other:?}"),
            };
            let id = item
                .map_get("elementIdentifier")
                .and_then(CborValue::as_text)
                .expect("elementIdentifier")
                .to_string();
            let random = match item.map_get("random") {
                Some(CborValue::Bytes(b)) => b.clone(),
                other => panic!("random must be CborValue::Bytes, got {other:?}"),
            };
            let value = item.map_get("elementValue").expect("elementValue").clone();
            out.push((digest_id, id, random, value));
        }
    }
    out
}

fn extract_issuer_auth(device_response: &[u8]) -> CborValue {
    let root = decode_cbor(device_response).expect("decode DeviceResponse");
    let doc = &root.map_get("documents").and_then(CborValue::as_array).expect("documents")[0];
    doc.map_get("issuerSigned")
        .expect("issuerSigned")
        .map_get("issuerAuth")
        .expect("issuerAuth")
        .clone()
}

/// Extracts `valueDigests` (digestID -> digest bytes) from the MSO inside a `DeviceResponse`.
fn extract_value_digests(device_response: &[u8]) -> BTreeMap<u64, Vec<u8>> {
    let issuer_auth = extract_issuer_auth(device_response);
    let arr = match &issuer_auth {
        CborValue::Tag(18, inner) => inner.as_array().expect("Tag 18 array"),
        CborValue::Array(a) => a,
        other => panic!("issuerAuth: {other:?}"),
    };
    let payload_bytes = arr[2].as_bytes().expect("COSE_Sign1 payload");
    let mso_raw = match decode_cbor(payload_bytes).expect("decode payload") {
        CborValue::Tag(24, b) => decode_cbor(b.as_bytes().expect("MSO bytes")).expect("decode MSO"),
        other => other,
    };
    let vd_map = as_map(mso_raw.map_get("valueDigests").expect("valueDigests"));
    let mut out = BTreeMap::new();
    for (_, ns_digests) in vd_map {
        for (k, v) in as_map(ns_digests) {
            let CborValue::Unsigned(id) = *k else { panic!("digestID key: {k:?}") };
            let bytes = v.as_bytes().expect("digest bytes").to_vec();
            out.insert(id, bytes);
        }
    }
    out
}

fn legacy_fallback_random(path_str: &str, digest_id: u64) -> Vec<u8> {
    let mut seed = Vec::from(path_str.as_bytes());
    seed.extend_from_slice(&digest_id.to_be_bytes());
    for i in 0..2u32 {
        let r = 0.123456789 * (i as f64 + 1.0);
        seed.extend_from_slice(&r.to_bits().to_le_bytes());
    }
    sha256(&seed)[..16].to_vec()
}

fn put_text_cell(cells: &mut Vec<SheetCell>, row: u32, column: u32, text: &str) {
    let value = CellValue::Text(text.to_string());
    cells.push(SheetCell {
        row,
        column,
        kind: CellKind::of(&value),
        value,
        text: text.to_string(),
        formula: None,
        style: 0,
        runs: None,
        phonetic: None,
    });
}

/// T1: Under `ibis_calc::random::use_stand_ins(true)`, two consecutive `issue_mdoc` calls produce
/// distinct 16-byte randoms for every claim and both verify cleanly.
#[test]
fn k0243_mdoc_item_random_ignores_calc_stand_in_rng() {
    let _guard = StandInGuard::enable();
    let iss = issuer();
    let iss_jwk = iss.to_public_jwk_json();
    let bindings = standard_bindings();
    let opts = MdocOptions { issued_at: Some(1_796_860_800), ..MdocOptions::default() };

    let out1 = issue_mdoc(&bindings, &opts, &iss);
    let out2 = issue_mdoc(&bindings, &opts, &iss);

    let items1 = extract_items(&out1.device_response_all);
    let items2 = extract_items(&out2.device_response_all);
    assert_eq!(items1.len(), 4);
    assert_eq!(items2.len(), 4);

    for ((d1, id1, r1, _), (d2, id2, r2, _)) in items1.iter().zip(items2.iter()) {
        assert_eq!(d1, d2);
        assert_eq!(id1, id2);
        assert_eq!(r1.len(), 16, "{id1}: random must be 16 bytes");
        assert_eq!(r2.len(), 16, "{id2}: random must be 16 bytes");
        assert_ne!(r1, r2, "T1: {id1} random repeated across two issuances under calc stand-in RNG");
    }

    for bytes in [&out1.device_response_all, &out2.device_response_all] {
        let parsed = parse_mdoc_bytes(bytes, Some(&iss_jwk)).expect("parse_mdoc_bytes");
        assert_eq!(parsed.claims.len(), 4);
        assert_eq!(parsed.signature_valid, Some(true));
        let auth = extract_issuer_auth(bytes);
        assert_eq!(verify_cose_sign1(&auth, &[], &iss_jwk), Some(true));
    }
}

/// T2: Item randoms never match the legacy `0.123456789` fallback hash, all-zeroes, or constant bytes.
#[test]
fn k0243_mdoc_item_random_never_uses_fixed_fallback_seed() {
    let _guard = StandInGuard::enable();
    let iss = issuer();
    let bindings = standard_bindings();
    let opts = MdocOptions::default();

    let out = issue_mdoc(&bindings, &opts, &iss);
    let items = extract_items(&out.device_response_all);
    assert!(!items.is_empty());
    for (digest_id, id, r, _) in items {
        assert_eq!(r.len(), 16);
        assert_ne!(r, legacy_fallback_random(&id, digest_id), "T2: {id} matched legacy fallback seed");
        assert_ne!(r, vec![0u8; 16], "T2: {id} random is all zeroes");
        assert!(!r.iter().all(|&b| b == r[0]), "T2: {id} random is a single repeated byte");
    }
}

/// T3: All issuance entries (`issue_mdoc`, `issue_sheet_mdoc`, `prepare_mdoc`) emit unique 16-byte randoms,
/// and `prepare_mdoc`'s `disclosed_items` match `all_items` byte-for-byte.
#[test]
fn k0243_all_mdoc_issuance_entries_produce_unique_16byte_randoms() {
    let _guard = StandInGuard::enable();
    let iss = issuer();
    let iss_pub = P256PublicKey::from_keypair(&iss);
    let opts = MdocOptions { issued_at: Some(1_796_860_800), ..MdocOptions::default() };

    // 1. issue_mdoc
    let m1 = issue_mdoc(&standard_bindings(), &opts, &iss);
    let m2 = issue_mdoc(&standard_bindings(), &opts, &iss);
    let r_m1: Vec<_> = extract_items(&m1.device_response_all).into_iter().map(|(_, _, r, _)| r).collect();
    let r_m2: Vec<_> = extract_items(&m2.device_response_all).into_iter().map(|(_, _, r, _)| r).collect();
    assert_eq!(r_m1.len(), 4);
    assert!(r_m1.iter().all(|r| r.len() >= 16));
    assert_ne!(r_m1, r_m2);

    // 2. issue_sheet_mdoc (defined-name claim bindings on Sheet1)
    let mut cells = Vec::new();
    put_text_cell(&mut cells, 0, 1, "org.iso.18013.5.1.mDL");
    put_text_cell(&mut cells, 1, 1, "Sato");
    put_text_cell(&mut cells, 2, 1, "Hanako");
    let mut sheet = Sheet::default();
    sheet.cells = cells.into();
    let mut slide = Slide::new(SlideId(1));
    slide.name = Some("Sheet1".into());
    slide.shapes.push(Shape::new(
        ShapeId(1),
        EmuRect::new(0, 0, 1_000_000, 1_000_000),
        ShapeKind::Sheet(Arc::new(sheet)),
    ));
    let mut wb = Workbook::default();
    wb.sheets.push(WorkbookSheet {
        name: "Sheet1".into(),
        state: SheetState::Visible,
        slide: Some(SlideId(1)),
        hidden: None,
        other: false, hidden_shapes: Vec::new(),
    });
    wb.names = vec![
        DefinedName { name: "claim.vct".into(), sheet: None, formula: "Sheet1!$B$1".into(), hidden: false },
        DefinedName { name: "sd.family_name".into(), sheet: None, formula: "Sheet1!$B$2".into(), hidden: false },
        DefinedName { name: "sd.given_name".into(), sheet: None, formula: "Sheet1!$B$3".into(), hidden: false },
    ];
    let mut pres = Presentation::new();
    pres.slides = vec![slide];
    pres.workbook = Some(Arc::new(wb));
    let s1 = issue_sheet_mdoc(&pres, SlideId(1), &opts, &iss).expect("issue_sheet_mdoc 1");
    let s2 = issue_sheet_mdoc(&pres, SlideId(1), &opts, &iss).expect("issue_sheet_mdoc 2");
    let r_s1: Vec<_> = extract_items(&s1.device_response_all).into_iter().map(|(_, _, r, _)| r).collect();
    let r_s2: Vec<_> = extract_items(&s2.device_response_all).into_iter().map(|(_, _, r, _)| r).collect();
    assert_eq!(r_s1.len(), 2);
    assert!(r_s1.iter().all(|r| r.len() == 16));
    assert_ne!(r_s1, r_s2);

    // 3. prepare_mdoc (external signing path used by WebCrypto)
    let p1 = prepare_mdoc(&standard_bindings(), &opts, &iss_pub);
    let p2 = prepare_mdoc(&standard_bindings(), &opts, &iss_pub);
    let ds1 = p1.ds_cert_tbs().map(|t| iss.sign_es256(t));
    let ds2 = p2.ds_cert_tbs().map(|t| iss.sign_es256(t));
    let sig1 = iss.sign_es256(p1.mso_signing_input());
    let sig2 = iss.sign_es256(p2.mso_signing_input());
    let po1 = p1.finish(ds1.as_ref(), &sig1);
    let po2 = p2.finish(ds2.as_ref(), &sig2);

    let all1 = extract_items(&po1.device_response_all);
    let disc1 = extract_items(&po1.device_response_presentation);
    let all2 = extract_items(&po2.device_response_all);
    assert_eq!(all1.len(), 4);
    assert_eq!(disc1.len(), 3, "birth_date has disclose=false");
    for d_item in &disc1 {
        assert!(all1.contains(d_item), "disclosed item must match all_items byte-for-byte");
    }
    let set1: HashSet<_> = all1.iter().map(|(_, _, r, _)| r.clone()).collect();
    let set2: HashSet<_> = all2.iter().map(|(_, _, r, _)| r.clone()).collect();
    assert_eq!(set1.len(), 4);
    assert!(set1.is_disjoint(&set2), "prepare_mdoc must generate fresh randoms on every call");
}

/// T4: Many claims (>= 32, including duplicate values) have 0 colliding randoms and distinct valueDigests across two issuances.
#[test]
fn k0243_mdoc_many_claims_have_distinct_randoms_and_digests() {
    let _guard = StandInGuard::enable();
    let iss = issuer();
    let mut entries: Vec<(String, ClaimValue, bool, bool)> = vec![
        ("vct".into(), ClaimValue::String("org.iso.18013.5.1.mDL".into()), false, true),
    ];
    for i in 0..36 {
        let val = if i % 2 == 0 {
            ClaimValue::String("SAME_VALUE".into())
        } else {
            ClaimValue::Int(i as i64)
        };
        entries.push((format!("claim_{i:02}"), val, true, i % 3 != 0));
    }
    let refs: Vec<(&str, ClaimValue, bool, bool)> = entries.iter().map(|(k, v, s, d)| (k.as_str(), v.clone(), *s, *d)).collect();
    let bindings = make_bindings(&refs);
    let opts = MdocOptions { issued_at: Some(1_796_860_800), ..MdocOptions::default() };

    let out1 = issue_mdoc(&bindings, &opts, &iss);
    let out2 = issue_mdoc(&bindings, &opts, &iss);

    let items1 = extract_items(&out1.device_response_all);
    let items2 = extract_items(&out2.device_response_all);
    assert_eq!(items1.len(), 36);
    assert_eq!(items2.len(), 36);

    let mut all_randoms = HashSet::new();
    for (_, id, r, _) in items1.iter().chain(items2.iter()) {
        assert_eq!(r.len(), 16, "{id}: 16 bytes");
        assert!(all_randoms.insert(r.clone()), "T4: duplicate random across 72 items");
    }
    assert_eq!(all_randoms.len(), 72);

    let vd1 = extract_value_digests(&out1.device_response_all);
    let vd2 = extract_value_digests(&out2.device_response_all);
    let mut all_digests = HashSet::new();
    for d in vd1.values().chain(vd2.values()) {
        assert!(all_digests.insert(d.clone()), "T4: duplicate valueDigest across identical-value items or re-issuance");
    }
    assert_eq!(all_digests.len(), 72);
}

/// T5: Edge cases: (a) 0 claims (meta-only), (b) 1 disclosed claim, (c) 1 hidden (non-disclosed) claim.
#[test]
fn k0243_mdoc_random_edge_zero_and_single_claim() {
    let _guard = StandInGuard::enable();
    let iss = issuer();
    let iss_jwk = iss.to_public_jwk_json();
    let opts = MdocOptions { issued_at: Some(1_796_860_800), ..MdocOptions::default() };

    // (a) 0 claims (meta only)
    let zero_bindings = make_bindings(&[("vct", ClaimValue::String("org.iso.18013.5.1.mDL".into()), false, true)]);
    let z = issue_mdoc(&zero_bindings, &opts, &iss);
    assert!(extract_items(&z.device_response_all).is_empty());
    let parsed_z = parse_mdoc_bytes(&z.device_response_all, Some(&iss_jwk)).expect("parse 0-claim mdoc");
    assert!(parsed_z.claims.is_empty());

    // (b) 1 disclosed claim
    let one_open = make_bindings(&[("given_name", ClaimValue::String("Aoi".into()), true, true)]);
    let o1 = issue_mdoc(&one_open, &opts, &iss);
    let o2 = issue_mdoc(&one_open, &opts, &iss);
    let i1 = extract_items(&o1.device_response_all);
    let i2 = extract_items(&o2.device_response_all);
    assert_eq!(i1.len(), 1);
    assert_eq!(i1[0].2.len(), 16);
    assert_ne!(i1[0].2, i2[0].2, "T5(b): single disclosed claim random must differ across issuances");

    // (c) 1 hidden (selectively non-disclosed) claim
    let one_hidden = make_bindings(&[("secret_pin", ClaimValue::String("9999".into()), true, false)]);
    let h1 = issue_mdoc(&one_hidden, &opts, &iss);
    let h2 = issue_mdoc(&one_hidden, &opts, &iss);
    assert!(extract_items(&h1.device_response_presentation).is_empty(), "disclosed_items must be empty");
    assert_eq!(extract_items(&h1.device_response_all).len(), 1);
    let d1 = extract_value_digests(&h1.device_response_presentation);
    let d2 = extract_value_digests(&h2.device_response_presentation);
    assert_eq!(d1.len(), 1);
    assert_eq!(d2.len(), 1);
    assert_ne!(d1, d2, "T5(c): non-disclosed claim digest must change across issuances");
}

/// T6: Non-random fields (`docType`, `nameSpaces`, `validityInfo`, `deviceKeyInfo`, `x5chain`, `digestID`,
/// `elementIdentifier`, `elementValue`) are preserved unchanged and verify cleanly.
#[test]
fn k0243_mdoc_non_random_fields_unchanged() {
    let iss = issuer();
    let iss_jwk = iss.to_public_jwk_json();
    let hld = holder();
    let holder_pub = P256PublicKey::from_keypair(&hld);
    let opts = MdocOptions {
        holder_public_key: Some(holder_pub),
        issued_at: Some(1_796_860_800),
        ..MdocOptions::default()
    };
    let out = issue_mdoc(&standard_bindings(), &opts, &iss);

    let root = decode_cbor(&out.device_response_all).expect("decode DeviceResponse");
    let doc = &root.map_get("documents").and_then(CborValue::as_array).expect("documents")[0];
    assert_eq!(doc.map_get("docType").and_then(CborValue::as_text), Some("org.iso.18013.5.1.mDL"));
    let issuer_signed = doc.map_get("issuerSigned").expect("issuerSigned");
    let parsed_is = parse_issuer_signed_mdoc(&encode_cbor(issuer_signed)).expect("parse_issuer_signed_mdoc");
    assert_eq!(parsed_is.doc_type, "org.iso.18013.5.1.mDL");
    assert_eq!(parsed_is.signed_at.as_deref(), Some("2026-12-10T00:00:00Z"));
    assert_eq!(parsed_is.valid_from.as_deref(), Some("2026-12-10T00:00:00Z"));
    assert_eq!(parsed_is.valid_until.as_deref(), Some("2027-12-10T00:00:00Z"));
    assert_eq!(parsed_is.device_key, Some(holder_pub));
    assert!(!parsed_is.x5chain.is_empty(), "x5chain must be present");

    let items = extract_items(&out.device_response_all);
    let summary: Vec<(u64, String, CborValue)> = items.into_iter().map(|(d, id, _, v)| (d, id, v)).collect();
    assert_eq!(
        summary,
        vec![
            (1, "family_name".into(), CborValue::Text("Yamada".into())),
            (2, "given_name".into(), CborValue::Text("Taro".into())),
            (3, "birth_date".into(), CborValue::Text("1990-01-01".into())),
            (4, "document_number".into(), CborValue::Text("123456789012".into())),
        ]
    );
    let parsed = parse_mdoc_bytes(&out.device_response_all, Some(&iss_jwk)).expect("parse_mdoc_bytes");
    assert_eq!(parsed.signature_valid, Some(true));
    let auth = extract_issuer_auth(&out.device_response_all);
    assert_eq!(verify_cose_sign1(&auth, &[], &iss_jwk), Some(true));
}

/// T7: Untouched paths remain unchanged: (a) `issue_holder_bound_mdoc` honours caller-provided `salts`,
/// (b) `issue_sd_jwt` works and verifies, (c) `ibis_calc::random` works for spreadsheet `RAND()`.
#[test]
fn k0243_other_paths_and_calc_rand_unchanged() {
    let iss = issuer();
    let iss_jwk = iss.to_public_jwk_json();
    let hld = holder();
    let bindings = make_bindings(&[
        ("family_name", ClaimValue::String("Suzuki".into()), true, true),
        ("given_name", ClaimValue::String("Ichiro".into()), true, true),
    ]);
    let opts = MdocOptions::default();
    let salt_a = [0x11u8; 16];
    let salt_b = [0x22u8; 16];
    let is_bytes = issue_holder_bound_mdoc(
        &bindings,
        &opts,
        &iss,
        &hld,
        &[vec![0x30, 0x03, 0x02, 0x01, 0x00]],
        ["2026-12-10T00:00:00Z", "2027-12-10T00:00:00Z"],
        &[salt_a, salt_b],
    )
    .expect("issue_holder_bound_mdoc");
    let is_cbor = decode_cbor(&is_bytes).expect("decode IssuerSigned");
    let ns_map = as_map(is_cbor.map_get("nameSpaces").expect("nameSpaces"));
    let items = ns_map[0].1.as_array().expect("items");
    let salts_seen: Vec<Vec<u8>> = items
        .iter()
        .map(|t| {
            let CborValue::Tag(24, b) = t else { panic!("Tag 24") };
            decode_cbor(b.as_bytes().unwrap()).unwrap().map_get("random").unwrap().as_bytes().unwrap().to_vec()
        })
        .collect();
    assert_eq!(salts_seen, vec![salt_a.to_vec(), salt_b.to_vec()], "caller-provided salts must be preserved");

    // (b) SD-JWT issuance & verification unchanged
    let sd_out = issue_sd_jwt(&standard_bindings(), &SdJwtOptions::default(), &iss);
    let exp = Expectation {
        issuer_jwk_json: Some(&iss_jwk),
        require_key_binding: false,
        ..Expectation::default()
    };
    let verified = verify_sd_jwt(&sd_out.sd_jwt_presentation, &exp).expect("verify_sd_jwt");
    assert!(verified.failures.is_empty(), "SD-JWT verification failures: {:?}", verified.failures);

    // (c) ibis_calc::random still produces [0, 1) numbers and respects stand-in mode for spreadsheet RAND()
    {
        let _guard = StandInGuard::enable();
        assert!(ibis_calc::random::next().is_none(), "stand-in mode keeps returning None for spreadsheet RAND()");
    }
    let v = ibis_calc::random::next().expect("spreadsheet RAND() returns Some outside stand-in mode");
    assert!((0.0..1.0).contains(&v), "spreadsheet RAND() in [0, 1): {v}");
}
