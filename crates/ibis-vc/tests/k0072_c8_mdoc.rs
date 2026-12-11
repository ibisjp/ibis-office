// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0072 C8 M1-M5 (`tasks/doc/test-design/k0072-c8-mdoc-interop.md`):
//! ISO/IEC 18013-5 mDOC MSO completeness (`validityInfo`, `deviceKeyInfo`, `x5chain`) and CBOR Tag 18 `COSE_Sign1` interop.

use std::collections::BTreeMap;

use ibis_doc_model::SlideId;
use ibis_vc::sd_jwt_mdoc::{P256PublicKey, parse_issuer_signed_mdoc};
use ibis_vc::{
    BindingSource, BoundClaim, ClaimValue, CborValue, Es256KeyPair, MdocOptions, SheetClaimBindings,
    base64url_encode, decode_cbor, encode_cbor, issue_mdoc, parse_mdoc_bytes, sha256, verify_cose_sign1,
};

fn issuer() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc k0072 c8: issuer")).unwrap()
}

fn holder() -> Es256KeyPair {
    Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc k0072 c8: holder")).unwrap()
}

fn mdl_bindings() -> SheetClaimBindings {
    let entries: &[(&str, ClaimValue, bool)] = &[
        ("vct", ClaimValue::String("org.iso.18013.5.1.mDL".into()), false),
        ("family_name", ClaimValue::String("Yamada".into()), true),
        ("given_name", ClaimValue::String("Taro".into()), true),
        ("birth_date", ClaimValue::String("1990-01-01".into()), true),
        ("issue_date", ClaimValue::String("2025-01-01".into()), true),
        ("expiry_date", ClaimValue::String("2030-01-01".into()), true),
        ("issuing_country", ClaimValue::String("JP".into()), true),
        ("issuing_authority", ClaimValue::String("Tokyo Metropolitan Police".into()), true),
        ("document_number", ClaimValue::String("123456789012".into()), true),
        ("driving_privileges", ClaimValue::String("B".into()), true),
        ("age_over_21", ClaimValue::Bool(true), true),
    ];
    SheetClaimBindings {
        slide: SlideId(1),
        claims: entries
            .iter()
            .enumerate()
            .map(|(i, (path, val, sel))| BoundClaim {
                path: vec![(*path).into()],
                path_str: (*path).into(),
                selective: *sel,
                value: val.clone(),
                disclose: true,
                source: BindingSource::Cell { row: i as u32, column: 1 },
            })
            .collect(),
        disclosures: BTreeMap::new(),
    }
}

fn extract_issuer_signed_bytes(device_response: &[u8]) -> (Vec<u8>, CborValue) {
    let root = decode_cbor(device_response).expect("decode DeviceResponse");
    let doc = &root.map_get("documents").and_then(CborValue::as_array).expect("documents")[0];
    let issuer_signed = doc.map_get("issuerSigned").expect("issuerSigned").clone();
    (encode_cbor(&issuer_signed), issuer_signed)
}

fn wrap_issuer_auth_with_tag18(device_response: &[u8]) -> Vec<u8> {
    let root = decode_cbor(device_response).expect("decode");
    let CborValue::Map(mut root_entries) = root else { panic!("root map") };
    for (k, v) in &mut root_entries {
        if k.as_text() == Some("documents") {
            let CborValue::Array(docs) = v else { panic!("docs array") };
            let CborValue::Map(doc_entries) = &mut docs[0] else { panic!("doc map") };
            for (dk, dv) in doc_entries {
                if dk.as_text() == Some("issuerSigned") {
                    let CborValue::Map(is_entries) = dv else { panic!("issuerSigned map") };
                    for (ik, iv) in is_entries {
                        if ik.as_text() == Some("issuerAuth") {
                            let inner = iv.clone();
                            *iv = CborValue::Tag(18, Box::new(inner));
                        }
                    }
                }
            }
        }
    }
    encode_cbor(&CborValue::Map(root_entries))
}

/// Reads one ASN.1 DER TLV at `bytes[0..]` returning `(tag, value_slice, total_bytes_consumed)`.
fn read_der_tlv(bytes: &[u8]) -> Option<(u8, &[u8], usize)> {
    let &tag = bytes.first()?;
    let &first_len = bytes.get(1)?;
    let (len, header_len) = if first_len < 0x80 {
        (first_len as usize, 2usize)
    } else {
        let num_octets = (first_len & 0x7F) as usize;
        if num_octets == 0 || num_octets > 4 || bytes.len() < 2 + num_octets {
            return None;
        }
        let mut len = 0usize;
        for &b in &bytes[2..2 + num_octets] {
            len = (len << 8) | (b as usize);
        }
        (len, 2 + num_octets)
    };
    let end = header_len.checked_add(len)?;
    let value = bytes.get(header_len..end)?;
    Some((tag, value, end))
}

/// Verifies a self-signed DER X.509 certificate's ASN.1 ECDSA-SHA256 signature using `ring`.
fn verify_x509_der_self_signature(cert_der: &[u8], issuer: &Es256KeyPair) {
    let (outer_tag, cert_body, consumed) = read_der_tlv(cert_der).expect("outer DER SEQUENCE");
    assert_eq!(outer_tag, 0x30, "Certificate must start with SEQUENCE");
    assert_eq!(consumed, cert_der.len(), "no trailing bytes after DER Certificate");

    // 1. tbsCertificate (exact DER slice to be verified)
    let (tbs_tag, _, tbs_total) = read_der_tlv(cert_body).expect("tbsCertificate");
    assert_eq!(tbs_tag, 0x30, "tbsCertificate must be SEQUENCE");
    let tbs_der = &cert_body[..tbs_total];
    let rest = &cert_body[tbs_total..];

    // 2. signatureAlgorithm
    let (alg_tag, _, alg_total) = read_der_tlv(rest).expect("signatureAlgorithm");
    assert_eq!(alg_tag, 0x30, "signatureAlgorithm must be SEQUENCE");
    let rest = &rest[alg_total..];

    // 3. signatureValue (BIT STRING: 1 unused-bits byte 0x00 + ASN.1 DER ECDSA signature)
    let (sig_tag, sig_bits, sig_total) = read_der_tlv(rest).expect("signatureValue");
    assert_eq!(sig_tag, 0x03, "signatureValue must be BIT STRING");
    assert_eq!(sig_total, rest.len(), "no trailing fields in Certificate");
    assert_eq!(sig_bits[0], 0x00, "signatureValue unused bits must be 0");
    let sig_der = &sig_bits[1..];

    let pub_sec1 = P256PublicKey::from_keypair(issuer).to_uncompressed_sec1();
    assert!(
        tbs_der.windows(pub_sec1.len()).any(|w| w == pub_sec1),
        "certificate tbs must embed issuer's uncompressed P-256 public key"
    );
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_ASN1, pub_sec1)
        .verify(tbs_der, sig_der)
        .expect("X.509 ASN.1 DER ECDSA-SHA256 self-signature must verify");
}

#[test]
fn k0072_c8_issue_mdoc_includes_validity_device_key_and_x5chain() {
    let iss = issuer();
    let hld = holder();
    let holder_pub = P256PublicKey::from_keypair(&hld);
    let opts = MdocOptions {
        holder_public_key: Some(holder_pub),
        issued_at: Some(1_796_860_800), // 2026-12-10T00:00:00Z
        ..MdocOptions::default()
    };
    let out = issue_mdoc(&mdl_bindings(), &opts, &iss);
    let (is_bytes, is_cbor) = extract_issuer_signed_bytes(&out.device_response_all);
    let parsed = parse_issuer_signed_mdoc(&is_bytes).expect("parse_issuer_signed_mdoc");
    assert_eq!(parsed.doc_type, "org.iso.18013.5.1.mDL");
    assert_eq!(parsed.signed_at.as_deref(), Some("2026-12-10T00:00:00Z"));
    assert_eq!(parsed.valid_from.as_deref(), Some("2026-12-10T00:00:00Z"));
    assert_eq!(parsed.valid_until.as_deref(), Some("2027-12-10T00:00:00Z"));
    assert!(parsed.valid_from <= parsed.signed_at && parsed.signed_at < parsed.valid_until);
    assert_eq!(parsed.device_key, Some(holder_pub), "MSO.deviceKeyInfo.deviceKey must match holder key");
    assert_eq!(parsed.x5chain.len(), 1, "issuerAuth x5chain must contain DS cert");
    assert_eq!(parsed.x5chain[0][0], 0x30, "x5chain[0] must be a DER SEQUENCE");

    // Verify CBOR Tag 0 (`tdate`) on validityInfo fields directly.
    let issuer_auth = is_cbor.map_get("issuerAuth").expect("issuerAuth");
    let auth_arr = ibis_vc::unwrap_cose_sign1_array(issuer_auth).expect("COSE_Sign1 array");
    let CborValue::Tag(24, mso_bstr) = decode_cbor(auth_arr[2].as_bytes().unwrap()).unwrap() else {
        panic!("MSO must be wrapped in CBOR Tag 24");
    };
    let mso = decode_cbor(mso_bstr.as_bytes().unwrap()).unwrap();
    let validity = mso.map_get("validityInfo").expect("validityInfo");
    for field in ["signed", "validFrom", "validUntil"] {
        assert!(
            matches!(validity.map_get(field), Some(CborValue::Tag(0, inner)) if inner.as_text().is_some()),
            "MSO.validityInfo.{field} must be CBOR Tag 0 RFC 3339 string"
        );
    }

    // Verify DS certificate DER signature, embedded issuer public key, and Subject DN C=JP.
    verify_x509_der_self_signature(&parsed.x5chain[0], &iss);
    let country_jp_der: &[u8] = &[0x06, 0x03, 0x55, 0x04, 0x06, 0x13, 0x02, b'J', b'P'];
    assert!(
        parsed.x5chain[0].windows(country_jp_der.len()).any(|w| w == country_jp_der),
        "DS certificate Subject DN must include C=JP"
    );

    assert_eq!(parsed.digests_total, 10);
    assert_eq!(parsed.digests_verified, 10);
    assert_eq!(verify_cose_sign1(issuer_auth, &[], &iss.to_public_jwk_json()), Some(true));
}

#[test]
fn k0072_c8_issue_mdoc_respects_caller_chain_and_validity() {
    let iss = issuer();
    let custom_cert = vec![0x30, 0x82, 0x00, 0x10, 0x01, 0x02, 0x03, 0x04];
    let opts = MdocOptions {
        certificate_chain: vec![custom_cert.clone()],
        validity: Some([
            "2026-06-01T12:00:00Z".to_string(),
            "2028-06-01T12:00:00Z".to_string(),
        ]),
        ..MdocOptions::default()
    };
    let out = issue_mdoc(&mdl_bindings(), &opts, &iss);
    let (is_bytes, _) = extract_issuer_signed_bytes(&out.device_response_all);
    let parsed = parse_issuer_signed_mdoc(&is_bytes).expect("parse custom");
    assert_eq!(parsed.x5chain, vec![custom_cert]);
    assert_eq!(parsed.signed_at.as_deref(), Some("2026-06-01T12:00:00Z"));
    assert_eq!(parsed.valid_from.as_deref(), Some("2026-06-01T12:00:00Z"));
    assert_eq!(parsed.valid_until.as_deref(), Some("2028-06-01T12:00:00Z"));

    // Default options produce a valid self-signed DS certificate and valid non-empty period.
    let default_out = issue_mdoc(&mdl_bindings(), &MdocOptions::default(), &iss);
    let (def_bytes, _) = extract_issuer_signed_bytes(&default_out.device_response_all);
    let def_parsed = parse_issuer_signed_mdoc(&def_bytes).expect("parse default");
    assert_eq!(def_parsed.x5chain.len(), 1);
    verify_x509_der_self_signature(&def_parsed.x5chain[0], &iss);
    assert!(def_parsed.valid_from < def_parsed.valid_until);
}

#[test]
fn k0072_c8_issue_mdoc_without_holder_or_country_stays_valid() {
    let iss = issuer();
    let pid_bindings = SheetClaimBindings {
        slide: SlideId(1),
        claims: vec![
            BoundClaim {
                path: vec!["vct".into()],
                path_str: "vct".into(),
                selective: false,
                value: ClaimValue::String("eu.europa.ec.eudi.pid.1".into()),
                disclose: true,
                source: BindingSource::Cell { row: 0, column: 1 },
            },
            BoundClaim {
                path: vec!["given_name".into()],
                path_str: "given_name".into(),
                selective: true,
                value: ClaimValue::String("Hanako".into()),
                disclose: true,
                source: BindingSource::Cell { row: 1, column: 1 },
            },
        ],
        disclosures: BTreeMap::new(),
    };
    let out = issue_mdoc(&pid_bindings, &MdocOptions::default(), &iss);
    let (is_bytes, _) = extract_issuer_signed_bytes(&out.device_response_all);
    let parsed = parse_issuer_signed_mdoc(&is_bytes).expect("parse_issuer_signed_mdoc");
    assert!(parsed.device_key.is_some(), "deviceKeyInfo must exist even without holder key");
    assert!(parsed.signed_at.is_some() && parsed.valid_from.is_some() && parsed.valid_until.is_some());
    assert!(!parsed.x5chain.is_empty() && parsed.x5chain[0][0] == 0x30);
    // Secret key scalar `d` must never appear in DeviceResponse or x5chain.
    let priv_jwk = iss.to_private_jwk_json();
    let d_start = priv_jwk.find("\"d\":\"").unwrap() + 5;
    let d_b64 = &priv_jwk[d_start..d_start + priv_jwk[d_start..].find('"').unwrap()];
    let d_bytes = ibis_vc::base64url_decode(d_b64).unwrap();
    let d_hex: String = d_bytes.iter().map(|b| format!("{b:02x}")).collect();
    assert!(!out.device_response_all.windows(d_bytes.len()).any(|w| w == d_bytes.as_slice()), "raw d leaked");
    assert!(!out.base64url_all.contains(d_b64), "b64 d leaked");
    assert!(!out.hex_presentation.contains(&d_hex), "hex d leaked");
    assert!(!base64url_encode(&parsed.x5chain[0]).contains(d_b64), "d leaked in x5chain");
}

#[test]
fn k0072_c8_parse_mdoc_accepts_tag18_and_untagged_cose_sign1() {
    let iss = issuer();
    let other = holder();
    let out = issue_mdoc(&mdl_bindings(), &MdocOptions::default(), &iss);
    let untagged = out.device_response_all.clone();
    let tagged = wrap_issuer_auth_with_tag18(&untagged);

    for (label, bytes) in [("untagged", untagged), ("tag18", tagged)] {
        let ok = parse_mdoc_bytes(&bytes, Some(&iss.to_public_jwk_json())).expect(label);
        assert_eq!(ok.signature_valid, Some(true), "{label}: valid key must verify");
        assert_eq!(ok.digests_total, 10, "{label}: digests_total");
        assert_eq!(ok.digests_verified, 10, "{label}: digests_verified");
        assert_eq!(ok.claims.len(), 10, "{label}: claims");

        let wrong = parse_mdoc_bytes(&bytes, Some(&other.to_public_jwk_json())).expect(label);
        assert_eq!(wrong.signature_valid, Some(false), "{label}: wrong key must fail");

        let mut tampered = bytes.clone();
        let pos = tampered.windows(6).position(|w| w == b"Yamada").expect("Yamada in CBOR");
        tampered[pos] = b'Z';
        let bad = parse_mdoc_bytes(&tampered, Some(&iss.to_public_jwk_json())).expect(label);
        assert!(bad.signature_valid == Some(false) || bad.digests_verified < bad.digests_total, "{label}: tamper must fail");
    }
}

#[test]
fn k0072_c8_parse_issuer_signed_accepts_tag18() {
    let iss = issuer();
    let out = issue_mdoc(&mdl_bindings(), &MdocOptions::default(), &iss);
    let tagged_dr = wrap_issuer_auth_with_tag18(&out.device_response_all);
    let (untagged_is, _) = extract_issuer_signed_bytes(&out.device_response_all);
    let (tagged_is, _) = extract_issuer_signed_bytes(&tagged_dr);

    for (label, bytes) in [("untagged", untagged_is), ("tag18", tagged_is)] {
        let p = parse_issuer_signed_mdoc(&bytes).unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(p.doc_type, "org.iso.18013.5.1.mDL", "{label}");
        assert_eq!(p.digests_total, 10, "{label}");
        assert_eq!(p.digests_verified, 10, "{label}");
        assert!(p.signed_at.is_some() && p.valid_from.is_some() && p.valid_until.is_some(), "{label}: validityInfo");
        assert!(p.device_key.is_some(), "{label}: deviceKeyInfo");
        assert!(!p.x5chain.is_empty(), "{label}: x5chain");
        let _ = P256PublicKey::from_keypair(&iss);
    }
}
