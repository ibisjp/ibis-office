// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0072 C8 M6 (`tasks/doc/test-design/k0072-c8-mdoc-interop.md`):
//! 1. Building MSO (`valueDigests`, `validityInfo`, `deviceKeyInfo`) lives in exactly one production helper function in `sd_jwt_mdoc.rs`.
//! 2. Both `pub fn issue_mdoc` and `pub fn issue_holder_bound_mdoc_with_public_key` call that single helper, and `issue_mdoc` never signs with an empty unprotected header `CborValue::Map(Vec::new())`.
//! 3. Unwrapping a COSE_Sign1 (handling CBOR Tag 18 and bare 4-element arrays) is unified in one helper (`unwrap_cose_sign1_array`) used by `verify_cose_sign1`, `parse_mdoc_document`, `decode_mso_from_issuer_auth`, and `parse_issuer_signed_mdoc`.

use std::path::Path;

fn prod_source(source: &str) -> &str {
    source.split("#[cfg(test)]").next().unwrap_or(source)
}

fn fn_body<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source.find(signature).unwrap_or_else(|| panic!("missing `{signature}`"));
    let rest = &source[start..];
    let open = rest.find('{').unwrap();
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    for (i, &b) in bytes[open..].iter().enumerate() {
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return &rest[..open + i + 1];
            }
        }
    }
    panic!("unclosed block for `{signature}`");
}

#[test]
fn k0072_c8_mdoc_mso_and_cose_sign1_are_unified() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mdoc_src = std::fs::read_to_string(root.join("src/sd_jwt_mdoc.rs")).unwrap();
    let import_src = std::fs::read_to_string(root.join("src/sd_jwt_import.rs")).unwrap();
    let mdoc_prod = prod_source(&mdoc_src);
    let import_prod = prod_source(&import_src);

    // 1. One helper constructs the MSO (`valueDigests`, `validityInfo`, `deviceKeyInfo`) and `issuerAuth` (`x5chain`).
    let helper_body = fn_body(mdoc_prod, "fn build_mso_and_issuer_auth(");
    for key in ["\"valueDigests\"", "\"validityInfo\"", "\"deviceKeyInfo\""] {
        assert!(helper_body.contains(key), "build_mso_and_issuer_auth must write {key}");
    }
    // Outside `build_mso_and_issuer_auth`, production code in `sd_jwt_mdoc.rs` must not construct a second MSO `valueDigests` map.
    // (`parse_issuer_signed_mdoc` reads `"valueDigests"` via `map_get("valueDigests")`, so count `"valueDigests"` excluding `map_get("valueDigests")`.)
    let count_vd_writes = |s: &str| {
        s.matches("\"valueDigests\"").count() - s.matches("map_get(\"valueDigests\")").count()
    };
    let total_vd_writes = count_vd_writes(mdoc_prod);
    let helper_vd_writes = count_vd_writes(helper_body);
    assert_eq!(total_vd_writes, 1, "expected exactly 1 production MSO valueDigests construction in sd_jwt_mdoc.rs, found {total_vd_writes}");
    assert_eq!(helper_vd_writes, 1, "the single MSO valueDigests construction must live inside build_mso_and_issuer_auth");

    // 2. Both `issue_mdoc` and `issue_holder_bound_mdoc_with_public_key` call `build_mso_and_issuer_auth`, and `issue_mdoc` has no empty unprotected header.
    let issue_mdoc_body = fn_body(mdoc_prod, "pub fn issue_mdoc(");
    let holder_bound_body = fn_body(mdoc_prod, "pub fn issue_holder_bound_mdoc_with_public_key(");
    assert!(issue_mdoc_body.contains("build_mso_and_issuer_auth("), "issue_mdoc must call build_mso_and_issuer_auth");
    assert!(holder_bound_body.contains("build_mso_and_issuer_auth("), "issue_holder_bound_mdoc_with_public_key must call build_mso_and_issuer_auth");
    assert!(
        !issue_mdoc_body.contains("CborValue::Map(Vec::new())"),
        "issue_mdoc must not build an empty unprotected header (missing x5chain)"
    );

    // 3. COSE_Sign1 Tag 18 unwrapping is unified in `unwrap_cose_sign1_array` and used by all 4 readers.
    let unwrap_body = fn_body(import_prod, "pub fn unwrap_cose_sign1_array(");
    assert!(unwrap_body.contains("CborValue::Tag(18,"), "unwrap_cose_sign1_array must unwrap CBOR Tag 18");
    for (name, src, sig) in [
        ("verify_cose_sign1", import_prod, "pub fn verify_cose_sign1("),
        ("parse_mdoc_document", import_prod, "fn parse_mdoc_document("),
        ("decode_mso_from_issuer_auth", mdoc_prod, "fn decode_mso_from_issuer_auth("),
        ("parse_issuer_signed_mdoc", mdoc_prod, "pub fn parse_issuer_signed_mdoc("),
    ] {
        let body = fn_body(src, sig);
        assert!(body.contains("unwrap_cose_sign1_array("), "{name} must use unwrap_cose_sign1_array");
    }
}
