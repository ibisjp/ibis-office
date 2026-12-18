// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Integration tests for GitHub issue #405 Step B:
//! - T17 (`issue405_pii_presets_find_candidates`): 7 PII presets (valid/invalid check digits,
//!   full-width digits, TJ-split glyphs, line-wrapped phrases) + disclosure exemption reason labels.
//! - T18 (`issue405_candidate_search_is_linear`): linear-time / ReDoS resistance on 1,000,000
//!   alternating digits & hyphens and 100,000 `@` characters (< 1 s in release).
//! - T19 (`issue405_audit_certificate_has_no_secret`): `*.audit.json` records hashes, regions,
//!   reasons, and verification result while containing ZERO secret phrases, ZERO >=2-char substrings
//!   of secrets, and ZERO hashes of secret phrases.

use std::sync::Arc;
use std::time::Instant;

use ibis_pdf::redaction::{
    AuditCertificate, CandidateKind, CandidateSearchOptions, LabelFont, PiiPreset,
    RedactionOptions, default_reason_label, find_pdf_redaction_candidates,
    is_valid_corporate_number, is_valid_my_number, redact_pdf_bytes, scan_text_for_candidates,
};
use sha2::{Digest, Sha256};

fn test_cjk_label_font() -> Option<LabelFont> {
    let candidates: &[(&str, u32)] = &[
        (r"C:\Windows\Fonts\BIZ-UDGothicR.ttc", 0),
        (r"C:\Windows\Fonts\YuGothR.ttc", 0),
        (r"C:\Windows\Fonts\msgothic.ttc", 0),
        ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ];
    for &(path, idx) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(LabelFont::new(Arc::new(bytes), idx));
        }
    }
    None
}

fn build_single_page_pdf(stream: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut offsets = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// Compute a valid 12-digit MyNumber from its first 11 digits (synthetic test data only).
fn make_my_number(first11: [u8; 11]) -> String {
    let mut sum: u32 = 0;
    for n in 1..=11usize {
        let p = u32::from(first11[11 - n]);
        let q = if n <= 6 { (n + 1) as u32 } else { (n - 5) as u32 };
        sum += p * q;
    }
    let rem = sum % 11;
    let check = if rem <= 1 { 0 } else { (11 - rem) as u8 };
    let mut s = String::with_capacity(12);
    for d in first11 {
        s.push((b'0' + d) as char);
    }
    s.push((b'0' + check) as char);
    s
}

#[test]
fn issue405_pii_presets_find_candidates() {
    // 1. Check-digit validation unit checks
    let valid_my = make_my_number([1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1]);
    let invalid_my_digits: Vec<u8> = {
        let mut d: Vec<u8> = valid_my.bytes().map(|b| b - b'0').collect();
        d[11] = (d[11] + 1) % 10;
        d
    };
    let valid_my_digits: Vec<u8> = valid_my.bytes().map(|b| b - b'0').collect();
    assert!(is_valid_my_number(&valid_my_digits));
    assert!(!is_valid_my_number(&invalid_my_digits));
    assert!(!is_valid_my_number(&[0; 12]));

    // Synthetic valid 13-digit corporate number: 7000012050002 (check digit 7)
    let valid_corp_digits = [7, 0, 0, 0, 0, 1, 2, 0, 5, 0, 0, 0, 2];
    let invalid_corp_digits = [6, 0, 0, 0, 0, 1, 2, 0, 5, 0, 0, 0, 2];
    assert!(is_valid_corporate_number(&valid_corp_digits));
    assert!(!is_valid_corporate_number(&invalid_corp_digits));

    let invalid_my: String = invalid_my_digits.iter().map(|d| (b'0' + *d) as char).collect();
    // Full-width variant of valid MyNumber
    let fullwidth_my: String = valid_my
        .chars()
        .map(|c| char::from_u32(c as u32 - '0' as u32 + '０' as u32).unwrap())
        .collect();

    // 2. All 7 presets on plain text (valid, invalid, full-width)
    let sample = format!(
        "マイナンバー: {valid_my}\n\
         誤マイナンバー: {invalid_my}\n\
         全角マイナンバー: {fullwidth_my}\n\
         法人番号: 7000012050002 / 誤法人番号: 6000012050002\n\
         電話: 090-1234-5678 / 全角電話: ０３－５５５５－０１００\n\
         メール: hanako.sample@example.jp\n\
         郵便番号: 〒100-0001 / １５０－０００２\n\
         口座番号：普通 1234567\n\
         氏名：架空太郎\n\
         住所：東京都千代田区霞が関1-1-1\n"
    );
    let hits = scan_text_for_candidates(&sample, PiiPreset::ALL, &[]);
    let kinds_and_text: Vec<(CandidateKind, &str)> =
        hits.iter().map(|m| (m.kind, m.matched_text.as_str())).collect();

    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::MyNumber), valid_my.as_str())),
        "valid MyNumber detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::MyNumber), fullwidth_my.as_str())),
        "full-width MyNumber detected: {kinds_and_text:?}"
    );
    assert!(
        !hits.iter().any(|m| m.matched_text == invalid_my),
        "invalid check-digit MyNumber must NOT be detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::CorporateNumber), "7000012050002")),
        "valid CorporateNumber detected: {kinds_and_text:?}"
    );
    assert!(
        !hits.iter().any(|m| m.matched_text == "6000012050002"),
        "invalid CorporateNumber must NOT be detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::Phone), "090-1234-5678")),
        "mobile phone detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::Phone), "０３－５５５５－０１００")),
        "full-width phone detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::Email), "hanako.sample@example.jp")),
        "email detected: {kinds_and_text:?}"
    );
    assert!(
        hits.iter().any(|m| m.kind == CandidateKind::Preset(PiiPreset::PostalCode) && m.matched_text.contains("100-0001")),
        "postal code with mark detected: {kinds_and_text:?}"
    );
    assert!(
        hits.iter().any(|m| m.kind == CandidateKind::Preset(PiiPreset::PostalCode) && m.matched_text.contains("１５０－０００２")),
        "full-width postal code detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::BankAccount), "1234567")),
        "bank account detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::NameAddressField), "架空太郎")),
        "name field detected: {kinds_and_text:?}"
    );
    assert!(
        kinds_and_text.contains(&(CandidateKind::Preset(PiiPreset::NameAddressField), "東京都千代田区霞が関1-1-1")),
        "address field detected: {kinds_and_text:?}"
    );

    // 3. Default disclosure exemption labels (ja vs en, D2)
    assert_eq!(default_reason_label(CandidateKind::Preset(PiiPreset::MyNumber), "ja"), "5条1号");
    assert_eq!(default_reason_label(CandidateKind::Preset(PiiPreset::CorporateNumber), "ja"), "5条2号イ");
    assert_eq!(default_reason_label(CandidateKind::Preset(PiiPreset::MyNumber), "en"), "Personal Info");
    assert_eq!(default_reason_label(CandidateKind::Preset(PiiPreset::CorporateNumber), "en"), "Corporate Info");

    // 4. PDF content stream with TJ per-character split AND line-wrapped phrase + end-to-end redaction
    let split_pdf = build_single_page_pdf(
        "BT /F1 12 Tf 72 720 Td [(0) -10 (9) -10 (0) -10 (-) -10 (1) -10 (2) -10 (3) -10 (4) -10 (-) -10 (5) -10 (6) -10 (7) -10 (8)] TJ ET\n\
         BT /F1 12 Tf 72 690 Td (SECRET-) Tj ET\n\
         BT /F1 12 Tf 72 672 Td (TOKEN42) Tj ET\n\
         BT /F1 12 Tf 72 640 Td (PUBLIC-KEEP) Tj ET",
    );
    let opts = CandidateSearchOptions {
        presets: vec![PiiPreset::Phone],
        custom_phrases: vec!["SECRET-TOKEN42".to_string()],
        password: None,
        locale: "ja".to_string(),
    };
    let candidates = find_pdf_redaction_candidates(&split_pdf, &opts).expect("candidate scan");
    let phone_cand = candidates
        .iter()
        .find(|c| c.kind == CandidateKind::Preset(PiiPreset::Phone))
        .expect("TJ-split phone candidate found");
    assert_eq!(phone_cand.matched_text, "090-1234-5678");
    assert_eq!(phone_cand.rects.len(), 1);
    assert_eq!(phone_cand.reason_label, "5条1号");

    let wrapped_cand = candidates
        .iter()
        .find(|c| c.kind == CandidateKind::CustomPhrase)
        .expect("line-wrapped custom phrase found");
    assert_eq!(wrapped_cand.matched_text, "SECRET-TOKEN42");
    assert_eq!(
        wrapped_cand.rects.len(),
        2,
        "line-wrapped match splits into 2 per-line rects: {:?}",
        wrapped_cand.rects
    );

    // Apply those candidates to redact_pdf_bytes and confirm leak-0 + PUBLIC-KEEP survives.
    let label_font = test_cjk_label_font();
    let mut regions: Vec<_> = candidates.iter().flat_map(|c| c.to_regions()).collect();
    if label_font.is_none() {
        for r in &mut regions {
            r.reason_label = Some("Art.5-1".to_string());
        }
    }
    let redacted = redact_pdf_bytes(
        &split_pdf,
        &RedactionOptions {
            regions,
            forbidden_phrases: vec!["090-1234-5678".into(), "SECRET-".into(), "TOKEN42".into()],
            label_font,
            ..RedactionOptions::default()
        },
    )
    .expect("redaction from detected candidates must succeed with leak 0");
    assert!(redacted.report.leak_check.is_clean());
    assert!(
        String::from_utf8_lossy(&redacted.bytes).contains("PUBLIC-KEEP")
            || ibis_pdf::redaction::find_pdf_redaction_candidates(
                &redacted.bytes,
                &CandidateSearchOptions {
                    presets: vec![],
                    custom_phrases: vec!["PUBLIC-KEEP".into()],
                    password: None,
                    locale: "en".into(),
                },
            )
            .unwrap()
            .len()
                == 1,
        "unredacted text outside candidate rects must survive"
    );
}

#[test]
fn issue405_candidate_search_is_linear() {
    // Pathological input 1: 1,000,000 alternating digits and hyphens ("0-1-2-3-...")
    let mut alt_digits = String::with_capacity(1_000_000);
    for i in 0..500_000usize {
        alt_digits.push((b'0' + (i % 10) as u8) as char);
        alt_digits.push('-');
    }
    // Pathological input 2: 100,000 consecutive '@' signs and local-like prefixes
    let at_storm: String = "@".repeat(100_000);
    let email_storm: String = "a@".repeat(50_000);
    // Pathological input 3: KMP worst-case for naive search
    let a_storm = format!("{}b", "a".repeat(200_000));

    let t0 = Instant::now();
    let r1 = scan_text_for_candidates(&alt_digits, PiiPreset::ALL, &[]);
    let r2 = scan_text_for_candidates(&at_storm, PiiPreset::ALL, &[]);
    let r3 = scan_text_for_candidates(&email_storm, PiiPreset::ALL, &[]);
    let r4 = scan_text_for_candidates(&a_storm, &[], &[format!("{}b", "a".repeat(100))]);
    let elapsed = t0.elapsed();

    assert!(r1.is_empty(), "1M alternating digit-hyphen run produces no false hits");
    assert!(r2.is_empty(), "100k '@' produces no false hits");
    assert!(r3.is_empty(), "50k 'a@' produces no false hits");
    assert_eq!(r4.len(), 1, "KMP matches the tail once");
    assert!(
        elapsed.as_secs_f64() < 1.0,
        "T18 linear-time guarantee violated: took {:.3}s (limit < 1.0s)",
        elapsed.as_secs_f64()
    );
}

#[test]
fn issue405_audit_certificate_has_no_secret() {
    let secret = "CONFIDENTIAL-XYZQWK";
    let pdf = build_single_page_pdf(&format!(
        "BT /F1 12 Tf 72 720 Td ({secret}) Tj ET\n\
         BT /F1 12 Tf 72 690 Td (PUBLIC-LINE) Tj ET"
    ));
    let candidates = find_pdf_redaction_candidates(
        &pdf,
        &CandidateSearchOptions {
            presets: vec![],
            custom_phrases: vec![secret.to_string()],
            password: None,
            locale: "ja".to_string(),
        },
    )
    .expect("scan");
    assert_eq!(candidates.len(), 1);
    let label_font = test_cjk_label_font();
    let expected_reason = if label_font.is_some() { "5条1号" } else { "Art.5-1" };
    let mut regions = candidates[0].to_regions();
    regions[0].reason_label = Some(expected_reason.to_string());

    let opts = RedactionOptions {
        regions,
        forbidden_phrases: vec![secret.to_string()],
        label_font,
        ..RedactionOptions::default()
    };
    let redacted = redact_pdf_bytes(&pdf, &opts).expect("redact");
    let cert = AuditCertificate::from_redaction(&opts, &redacted.report);
    let json = cert.to_json_string();

    // Must record both file SHA-256 hashes, page/rect, reason, and verification passed.
    let expected_in_sha = format!("{:x}", Sha256::digest(&pdf));
    let expected_out_sha = format!("{:x}", Sha256::digest(&redacted.bytes));
    assert!(json.contains(&expected_in_sha), "input SHA-256 present");
    assert!(json.contains(&expected_out_sha), "output SHA-256 present");
    assert_ne!(expected_in_sha, expected_out_sha);
    assert!(json.contains("\"page\": 1"), "page number present");
    assert!(json.contains("\"rect\": ["), "rect coordinates present");
    assert!(
        json.contains(&format!("\"reason\": \"{expected_reason}\"")),
        "reason label present"
    );
    assert!(json.contains("\"passed\": true"), "verification passed present");

    // Security invariant R19 / T19:
    // 1. Secret phrase itself must NOT appear.
    assert!(!json.contains(secret), "audit JSON must not contain secret phrase");
    // 2. NO substring of length >= 2 of the secret phrase (excluding generic JSON syntax chars)
    //    may appear in the audit JSON.
    let secret_chars: Vec<char> = secret.chars().collect();
    for len in 2..=secret_chars.len() {
        for start in 0..=secret_chars.len() - len {
            let sub: String = secret_chars[start..start + len].iter().collect();
            // Skip 2-char lowercase hex pairs that can coincide with random SHA-256 hex digits;
            // check case-sensitively (secret is uppercase/mixed) AND any >= 4-char lowercase substring.
            if sub.len() >= 2 {
                assert!(
                    !json.contains(&sub),
                    "audit JSON leaked substring `{sub}` of secret phrase"
                );
            }
        }
    }
    // 3. NO SHA-256 hash (full or 8-char prefix) of the secret phrase may appear.
    let secret_sha = format!("{:x}", Sha256::digest(secret.as_bytes()));
    assert!(!json.contains(&secret_sha), "audit JSON must not contain SHA-256 of secret");
    assert!(
        !json.contains(&secret_sha[..12]),
        "audit JSON must not contain truncated SHA-256 of secret"
    );
}
