// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0260 `.eml` RFC 5322 / MIME import, sanitization, SSRF/fetch limits, and single-table tests (T01–T17).

use std::io::Cursor;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use ibis_doc_model::{Block, FlowDocument, FlowRunKind, Presentation};
use ibis_formats::document_types;
use ibis_formats::eml;
use ibis_formats::eml_fetch::{
    FetchLimits, HttpHopTransport, RawHopResponse, ValidatedUrl, fetch_external_image_with_transport,
    fetch_external_images_batch, validate_external_url,
};
use ibis_formats::save_format::{self, OpenPolicy, SaveFacts};

fn collect_flow_text(flow: &FlowDocument) -> String {
    let mut out = String::new();
    fn walk(blocks: &[Block], out: &mut String) {
        for block in blocks {
            match block {
                Block::Paragraph(p) => {
                    for run in &p.runs {
                        match &run.kind {
                            FlowRunKind::Text(t) => out.push_str(t),
                            FlowRunKind::Tab => out.push('\t'),
                            FlowRunKind::LineBreak => out.push('\n'),
                            _ => {}
                        }
                    }
                    out.push('\n');
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
            }
        }
    }
    walk(&flow.body, &mut out);
    out
}

fn collect_flow_hyperlinks(flow: &FlowDocument) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(blocks: &[Block], out: &mut Vec<String>) {
        for block in blocks {
            match block {
                Block::Paragraph(p) => {
                    for run in &p.runs {
                        if let Some(ibis_doc_model::Link::Url(link)) = &run.link {
                            out.push(link.clone());
                        }
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
            }
        }
    }
    walk(&flow.body, &mut out);
    out
}

fn count_flow_pictures(flow: &FlowDocument) -> usize {
    fn walk(blocks: &[Block]) -> usize {
        let mut n = 0;
        for block in blocks {
            match block {
                Block::Paragraph(p) => {
                    for run in &p.runs {
                        if matches!(run.kind, FlowRunKind::Picture { .. }) {
                            n += 1;
                        }
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            n += walk(&cell.blocks);
                        }
                    }
                }
            }
        }
        n
    }
    walk(&flow.body)
}

fn make_png_bytes(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

fn make_jpeg_bytes(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([30, 120, 200]));
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Jpeg)
        .unwrap();
    buf
}

fn open_text(raw: &[u8]) -> (Presentation, String) {
    let opened = eml::open(raw).expect("eml::open should succeed");
    let flow = opened.presentation.flow.as_deref().expect("DOCX flow document");
    let text = collect_flow_text(flow);
    (opened.presentation, text)
}

/// T01 (R1/R2): Plain UTF-8 `.eml` with Subject/From/To/Cc/Date headers and body paragraphs.
#[test]
fn eml_t01_plain_utf8_headers_and_body() {
    let raw = concat!(
        "From: Alice Tanaka <alice@example.com>\r\n",
        "To: Bob Sato <bob@example.com>\r\n",
        "Cc: Carol Suzuki <carol@example.com>\r\n",
        "Date: Mon, 14 Dec 2026 09:30:00 +0900\r\n",
        "Subject: 会議のご案内\r\n",
        "Content-Type: text/plain; charset=UTF-8\r\n\r\n",
        "お疲れ様です。\r\n\r\n明日の定例会議について共有します。\r\n",
    );
    let (pres, text) = open_text(raw.as_bytes());
    assert!(text.contains("会議のご案内"), "Subject missing: {text}");
    assert!(text.contains("Alice Tanaka <alice@example.com>"), "From missing: {text}");
    assert!(text.contains("Bob Sato <bob@example.com>"), "To missing: {text}");
    assert!(text.contains("Carol Suzuki <carol@example.com>"), "Cc missing: {text}");
    assert!(text.contains("Mon, 14 Dec 2026 09:30:00 +0900"), "Date missing: {text}");
    assert!(text.contains("お疲れ様です。"), "Body paragraph 1 missing: {text}");
    assert!(text.contains("明日の定例会議について共有します。"), "Body paragraph 2 missing: {text}");
    assert!(pres.external_resources.is_empty());
}

/// T02 (R2): ISO-2022-JP, Shift_JIS (CP932), EUC-JP, and Windows-1252 bodies decode without mojibake.
#[test]
fn eml_t02_charsets_iso2022jp_sjis_eucjp_win1252() {
    // ISO-2022-JP: "日本語テスト" -> ESC $ B F|K\8l%F%9%H ESC ( B
    let iso_body: &[u8] = b"\x1b$BF|K\\8l%F%9%H\x1b(B";
    let mut iso_raw = b"Subject: ISO\r\nContent-Type: text/plain; charset=ISO-2022-JP\r\n\r\n".to_vec();
    iso_raw.extend_from_slice(iso_body);
    let (_, iso_text) = open_text(&iso_raw);
    assert!(iso_text.contains("日本語テスト"), "ISO-2022-JP decoded wrong: {iso_text}");

    // Shift_JIS / CP932: encode with encoding_rs::SHIFT_JIS
    let (sjis_bytes, _, _) = encoding_rs::SHIFT_JIS.encode("株式会社アイビス・東京本社");
    let mut sjis_raw = b"Subject: SJIS\r\nContent-Type: text/plain; charset=Shift_JIS\r\n\r\n".to_vec();
    sjis_raw.extend_from_slice(&sjis_bytes);
    let (_, sjis_text) = open_text(&sjis_raw);
    assert!(sjis_text.contains("株式会社アイビス・東京本社"), "Shift_JIS decoded wrong: {sjis_text}");

    // EUC-JP
    let (euc_bytes, _, _) = encoding_rs::EUC_JP.encode("電子メール読み込み検証");
    let mut euc_raw = b"Subject: EUC\r\nContent-Type: text/plain; charset=EUC-JP\r\n\r\n".to_vec();
    euc_raw.extend_from_slice(&euc_bytes);
    let (_, euc_text) = open_text(&euc_raw);
    assert!(euc_text.contains("電子メール読み込み検証"), "EUC-JP decoded wrong: {euc_text}");

    // Windows-1252: Euro sign 0x80 + "Café résumé" (é = 0xE9)
    let mut win_raw = b"Subject: Win1252\r\nContent-Type: text/plain; charset=windows-1252\r\n\r\n".to_vec();
    win_raw.extend_from_slice(b"\x80100 Caf\xe9 r\xe9sum\xe9");
    let (_, win_text) = open_text(&win_raw);
    assert!(win_text.contains("€100 Café résumé"), "Windows-1252 decoded wrong: {win_text}");
}

/// T03 (R3): Quoted-Printable soft line breaks + multi-byte UTF-8 across lines, and Base64 76-col wrap + missing padding.
#[test]
fn eml_t03_transfer_encoding_qp_and_base64() {
    // "こんにちは世界" in UTF-8 QP split right across a soft line break in the middle of a 3-byte UTF-8 sequence.
    let target_qp = "こんにちは世界・ソフト改行テスト";
    let hex_all: String = target_qp.as_bytes().iter().map(|b| format!("={b:02X}")).collect();
    // Split between byte 1 and byte 2 of the second 3-byte UTF-8 character (`ん`: =E3 / =82=93).
    let split = 12;
    let qp_body = format!("{}=\r\n{}", &hex_all[..split], &hex_all[split..]);
    let qp_eml = format!(
        "Subject: QP\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n{qp_body}"
    );
    let (_, qp_text) = open_text(qp_eml.as_bytes());
    assert!(qp_text.contains(target_qp), "QP failed: {qp_text}");

    // Base64 wrapped at 76 columns and stripped of trailing '=' padding.
    let target_b64 = "ベース64エンコード本文の折り返しおよびパディング欠損テスト文字列です。ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let b64_raw = base64::engine::general_purpose::STANDARD.encode(target_b64.as_bytes());
    let b64_no_pad = b64_raw.trim_end_matches('=');
    let mut wrapped = String::new();
    for chunk in b64_no_pad.as_bytes().chunks(76) {
        wrapped.push_str(std::str::from_utf8(chunk).unwrap());
        wrapped.push_str("\r\n");
    }
    let b64_eml = format!(
        "Subject: B64\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{wrapped}"
    );
    let (_, b64_text) = open_text(b64_eml.as_bytes());
    assert!(b64_text.contains(target_b64), "Base64 failed: {b64_text}");
}

/// T04 (R4): RFC 2047 headers (UTF-8 B/Q, ISO-2022-JP B, adjacent encoded-word whitespace removal)
/// and RFC 2231 attachment filenames (`filename*=` and split `filename*0*=`/`filename*1*=`).
#[test]
fn eml_t04_rfc2047_and_rfc2231_decoding() {
    let b1 = base64::engine::general_purpose::STANDARD.encode("決算報告".as_bytes());
    let b2 = base64::engine::general_purpose::STANDARD.encode("資料".as_bytes());
    // ISO-2022-JP for "山田太郎": 0x1b $ B ;3EDB@O: 0x1b ( B -> let's use exact "日本語": ESC $ B F|K\8l ESC ( B
    let iso_b64 = base64::engine::general_purpose::STANDARD.encode(b"\x1b$BF|K\\8l\x1b(B");
    let eml_str = format!(
        "From: =?ISO-2022-JP?B?{iso_b64}?= <jp@example.com>\r\n\
         Subject: =?UTF-8?B?{b1}?=   =?UTF-8?B?{b2}?= =?UTF-8?Q?2026_Q4?=\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"bnd2231\"\r\n\r\n\
         --bnd2231\r\n\
         Content-Type: text/plain; charset=UTF-8\r\n\r\n\
         添付確認\r\n\
         --bnd2231\r\n\
         Content-Type: application/pdf\r\n\
         Content-Disposition: attachment; filename*=UTF-8''%E8%AB%8B%E6%B1%82%E6%9B%B8.pdf\r\n\r\n\
         %PDF-1.4\r\n\
         --bnd2231\r\n\
         Content-Type: text/plain\r\n\
         Content-Disposition: attachment;\r\n\
         \tfilename*0*=UTF-8''%E8%AD%B0%E4%BA%8B;\r\n\
         \tfilename*1*=%E9%8C%B22026.txt\r\n\r\n\
         notes\r\n\
         --bnd2231--\r\n"
    );
    let parsed = eml::parse_eml(eml_str.as_bytes());
    assert_eq!(parsed.from.as_deref(), Some("日本語 <jp@example.com>"));
    assert_eq!(parsed.subject.as_deref(), Some("決算報告資料2026 Q4"));
    let names: Vec<&str> = parsed.attachments.iter().map(|a| a.filename.as_str()).collect();
    assert_eq!(names, vec!["請求書.pdf", "議事録2026.txt"]);
}

/// T05 (R5): `multipart/alternative` prefers HTML when non-empty and falls back to `text/plain` when HTML is empty.
#[test]
fn eml_t05_multipart_alternative_html_priority_and_fallback() {
    let html_wins = concat!(
        "Subject: Alt1\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/alternative; boundary=\"alt1\"\r\n\r\n",
        "--alt1\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n\r\n",
        "PLAIN_ONLY_MARKER\r\n",
        "--alt1\r\n",
        "Content-Type: text/html; charset=utf-8\r\n\r\n",
        "<html><body><h1>HTML_PRIORITY_MARKER</h1><p>Rich text</p></body></html>\r\n",
        "--alt1--\r\n",
    );
    let (_, text1) = open_text(html_wins.as_bytes());
    assert!(text1.contains("HTML_PRIORITY_MARKER"), "HTML should win: {text1}");
    assert!(!text1.contains("PLAIN_ONLY_MARKER"), "Plain should not duplicate when HTML present: {text1}");

    let empty_html = concat!(
        "Subject: Alt2\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/alternative; boundary=\"alt2\"\r\n\r\n",
        "--alt2\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n\r\n",
        "FALLBACK_PLAIN_MARKER\r\n",
        "--alt2\r\n",
        "Content-Type: text/html; charset=utf-8\r\n\r\n",
        "<html><body>   </body></html>\r\n",
        "--alt2--\r\n",
    );
    let (_, text2) = open_text(empty_html.as_bytes());
    assert!(text2.contains("FALLBACK_PLAIN_MARKER"), "Empty HTML should fall back to plain: {text2}");
}

/// T06 (R5/R6): `multipart/related` with `cid:` (case-insensitive, PNG/JPEG) and `data:image/png;base64,...` inline images.
#[test]
fn eml_t06_multipart_related_cid_and_data_uri_images() {
    let png = make_png_bytes(16, 12, [255, 0, 0, 255]);
    let jpeg = make_jpeg_bytes(20, 14);
    let png_b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let jpeg_b64 = base64::engine::general_purpose::STANDARD.encode(&jpeg);
    let raw = format!(
        "Subject: Inline Images\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=\"rel1\"\r\n\r\n\
         --rel1\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body>\
         <p>CID PNG:</p><img src=\"cid:IMG01@EX\"/>\
         <p>CID JPEG:</p><img src=\"cid:img02@ex\"/>\
         <p>Data URI:</p><img src=\"data:image/png;base64,{png_b64}\"/>\
         </body></html>\r\n\
         --rel1\r\n\
         Content-Type: image/png\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-ID: <img01@ex>\r\n\r\n\
         {png_b64}\r\n\
         --rel1\r\n\
         Content-Type: image/jpeg\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-ID: <IMG02@EX>\r\n\r\n\
         {jpeg_b64}\r\n\
         --rel1--\r\n"
    );
    let (pres, _text) = open_text(raw.as_bytes());
    assert!(pres.external_resources.is_empty(), "cid and data URIs are not external resources");
    assert_eq!(pres.media.len(), 3, "expected 3 embedded media items (2 cid + 1 data URI)");
    let flow = pres.flow.as_deref().unwrap();
    assert_eq!(count_flow_pictures(flow), 3, "expected 3 FlowRunKind::Picture runs");
}

/// T07 (R5/R7): Nested `multipart/mixed > multipart/related > multipart/alternative` with 3 attachments.
#[test]
fn eml_t07_multipart_mixed_nested_and_attachments() {
    let png = make_png_bytes(10, 10, [0, 128, 255, 255]);
    let png_b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let raw = format!(
        "Subject: Nested Mixed\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"mix\"\r\n\r\n\
         --mix\r\n\
         Content-Type: multipart/related; boundary=\"rel\"\r\n\r\n\
         --rel\r\n\
         Content-Type: multipart/alternative; boundary=\"alt\"\r\n\r\n\
         --alt\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n\
         Plain version\r\n\
         --alt\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body><p>ネスト本文</p><img src=\"cid:logo@ex\"/></body></html>\r\n\
         --alt--\r\n\
         --rel\r\n\
         Content-Type: image/png\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-ID: <logo@ex>\r\n\r\n\
         {png_b64}\r\n\
         --rel--\r\n\
         --mix\r\n\
         Content-Type: application/pdf; name=\"report.pdf\"\r\n\
         Content-Disposition: attachment; filename=\"report.pdf\"\r\n\r\n\
         PDFDATA12345\r\n\
         --mix\r\n\
         Content-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\
         Content-Disposition: attachment; filename=\"budget.xlsx\"\r\n\r\n\
         XLSXDATA\r\n\
         --mix\r\n\
         Content-Type: text/plain\r\n\
         Content-Disposition: attachment; filename*=UTF-8''%E3%83%A1%E3%83%A2.txt\r\n\r\n\
         hello memo\r\n\
         --mix--\r\n"
    );
    let (pres, text) = open_text(raw.as_bytes());
    assert!(text.contains("ネスト本文"), "nested HTML body missing: {text}");
    assert!(text.contains("report.pdf"), "PDF attachment missing: {text}");
    assert!(text.contains("budget.xlsx"), "XLSX attachment missing: {text}");
    assert!(text.contains("メモ.txt"), "Japanese attachment missing: {text}");
    assert_eq!(count_flow_pictures(pres.flow.as_deref().unwrap()), 1);
}

/// T08 (R5): Forwarded `message/rfc822` attachment renders safely with outer + inner content.
#[test]
fn eml_t08_message_rfc822_forwarded_mail() {
    let raw = concat!(
        "From: fwd@example.com\r\n",
        "Subject: Fwd: Quarterly Review\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/mixed; boundary=\"fwd\"\r\n\r\n",
        "--fwd\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n\r\n",
        "転送します。\r\n",
        "--fwd\r\n",
        "Content-Type: message/rfc822\r\n\r\n",
        "From: original@example.com\r\n",
        "Subject: Inner Original Subject\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n\r\n",
        "内部メールの本文です。\r\n",
        "--fwd--\r\n",
    );
    let (_, text) = open_text(raw.as_bytes());
    assert!(text.contains("転送します。"), "outer body missing: {text}");
    assert!(text.contains("Inner Original Subject"), "forwarded subject missing: {text}");
    assert!(text.contains("内部メールの本文です。"), "forwarded body missing: {text}");
}

/// T09 (R8): HTML sanitization removes `<script>`, `<iframe>`, `<object>`, `onload=`, `javascript:`, `<meta http-equiv="refresh">`.
#[test]
fn eml_t09_html_sanitization_blocks_active_content() {
    let raw = concat!(
        "Subject: Security\r\n",
        "Content-Type: text/html; charset=utf-8\r\n\r\n",
        "<html><head>\r\n",
        "<meta http-equiv=\"refresh\" content=\"0;url=https://evil.example/\">\r\n",
        "<script>alert(1); window.location='https://evil.example/';</script>\r\n",
        "</head><body onload=\"evilOnload()\">\r\n",
        "<p>安全な本文</p>\r\n",
        "<iframe src=\"https://evil.example/frame\">IFRAME_TEXT</iframe>\r\n",
        "<object data=\"https://evil.example/obj\">OBJECT_TEXT</object>\r\n",
        "<a href=\"javascript:alert(1)\" onclick=\"steal()\">危険リンク</a>\r\n",
        "<a href=\"https://safe.example.com/doc\">安全リンク</a>\r\n",
        "</body></html>\r\n",
    );
    let (pres, text) = open_text(raw.as_bytes());
    let flow = pres.flow.as_deref().unwrap();
    let links = collect_flow_hyperlinks(flow);
    assert!(text.contains("安全な本文"));
    assert!(!text.contains("alert(1)"), "script body leaked: {text}");
    assert!(!text.contains("IFRAME_TEXT"), "iframe body leaked: {text}");
    assert!(!text.contains("OBJECT_TEXT"), "object body leaked: {text}");
    assert!(!links.iter().any(|l| l.to_ascii_lowercase().starts_with("javascript:")), "javascript: hyperlink leaked: {links:?}");
    assert!(links.iter().any(|l| l == "https://safe.example.com/doc"), "safe https link should survive: {links:?}");
}

/// T10 (R9/R10): All 5 external URL patterns are detected and zero network connections occur on open.
#[test]
fn eml_t10_external_url_detection_and_zero_network_on_open() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hits_bg = Arc::clone(&hits);
    let stop_bg = Arc::clone(&stop);
    let th = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            if listener.accept().is_ok() {
                hits_bg.fetch_add(1, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });

    let raw = format!(
        "Subject: External Refs\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><head>\
         <link rel=\"stylesheet\" href=\"https://cdn.example.com/mail.css\">\
         </head><body style=\"background-image:url(https://cdn.example.com/bg.png)\">\
         <img src=\"https://cdn.example.com/a.png\" alt=\"Logo A\"/>\
         <img src=\"http://{addr}/pixel.png\" alt=\"Tracker\"/>\
         <img src=\"//cdn.example.com/proto-rel.jpg\" alt=\"ProtoRel\"/>\
         </body></html>"
    );
    let (pres, _text) = open_text(raw.as_bytes());
    stop.store(true, Ordering::Relaxed);
    let _ = th.join();

    assert_eq!(hits.load(Ordering::SeqCst), 0, "open must never make network connections");
    let urls: Vec<&str> = pres.external_resources.iter().map(|r| r.url.as_str()).collect();
    assert!(urls.contains(&"https://cdn.example.com/mail.css"), "stylesheet missing: {urls:?}");
    assert!(urls.contains(&"https://cdn.example.com/bg.png"), "CSS url() missing: {urls:?}");
    assert!(urls.contains(&"https://cdn.example.com/a.png"), "https img missing: {urls:?}");
    assert!(urls.iter().any(|u| u.contains("/pixel.png")), "http img missing: {urls:?}");
    assert!(urls.contains(&"https://cdn.example.com/proto-rel.jpg"), "protocol-relative // img missing: {urls:?}");
    assert!(pres.external_resources.iter().all(|r| !r.loaded));
    // All 3 <img> tags must have placeholder MediaIds attached so they can be replaced in place.
    let placeholder_count = pres.external_resources.iter().filter(|r| r.placeholder_media.is_some()).count();
    assert_eq!(placeholder_count, 3, "all 3 external <img> tags must map to placeholder media");
}

/// T11 (R9/R10): Plain text URLs, `<a href="https://...">`, `cid:`, and `data:` do NOT trigger external_resources.
#[test]
fn eml_t11_no_external_resources_for_plain_cid_or_links_only() {
    let plain = b"Subject: Links\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSee https://example.com/info for details.\r\n";
    let (pres1, _) = open_text(plain);
    assert!(pres1.external_resources.is_empty());

    let png_b64 = base64::engine::general_purpose::STANDARD.encode(make_png_bytes(4, 4, [1, 2, 3, 255]));
    let html = format!(
        "Subject: Links Only\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body>\
         <p>Visit <a href=\"https://example.com/page\">Example</a></p>\
         <img src=\"data:image/png;base64,{png_b64}\"/>\
         </body></html>"
    );
    let (pres2, _) = open_text(html.as_bytes());
    assert!(pres2.external_resources.is_empty(), "links and data: URIs must not populate external_resources");
}

/// T12 (R12): SSRF and non-HTTP(S) schemes are all rejected before any transport call.
#[test]
fn eml_t12_external_fetch_blocks_ssrf_and_non_http_schemes() {
    struct PanicTransport;
    impl HttpHopTransport for PanicTransport {
        fn get_hop(&self, _url: &ValidatedUrl, _limits: FetchLimits) -> Result<RawHopResponse, String> {
            panic!("transport must not be called for rejected URLs");
        }
    }

    let blocked = [
        "file:///etc/passwd",
        "file:///C:/Windows/win.ini",
        "ftp://example.com/a.png",
        "javascript:alert(1)",
        "http://127.0.0.1/a.png",
        "http://[::1]/a.png",
        "http://169.254.169.254/latest/meta-data/",
        "http://10.0.0.1/internal.png",
        "http://192.168.1.1/router.png",
        "http://172.16.0.1/corp.png",
        "http://localhost/secret.png",
        "https://user:pass@example.com/a.png",
        "http://2130706433/loopback.png",
    ];
    for url in blocked {
        assert!(validate_external_url(url).is_err(), "URL must be blocked: {url}");
        assert!(
            fetch_external_image_with_transport(url, FetchLimits::default(), &PanicTransport).is_err(),
            "fetch must block: {url}"
        );
    }
}

/// T13 (R12): Fetch enforces redirect limit, single-image byte limit, total byte limit, non-image MIME rejection, and timeout errors.
#[test]
fn eml_t13_external_fetch_enforces_size_redirect_mime_timeout() {
    let valid_png = make_png_bytes(8, 8, [0, 200, 0, 255]);

    struct MockTransport {
        png: Vec<u8>,
    }
    impl HttpHopTransport for MockTransport {
        fn get_hop(&self, parsed: &ValidatedUrl, _limits: FetchLimits) -> Result<RawHopResponse, String> {
            let url = parsed.full.as_str();
            if parsed.host == "rebind.example.com" {
                return Err("resolved IP 127.0.0.1 is non-public".into());
            }
            if url.contains("/loop") {
                Ok(RawHopResponse {
                    status: 302,
                    content_type: None,
                    location: Some("https://cdn.example.com/loop".into()),
                    body: Vec::new(),
                })
            } else if url.contains("/to-private") {
                Ok(RawHopResponse {
                    status: 302,
                    content_type: None,
                    location: Some("http://127.0.0.1/secret.png".into()),
                    body: Vec::new(),
                })
            } else if url.contains("/html") {
                Ok(RawHopResponse {
                    status: 200,
                    content_type: Some("text/html; charset=utf-8".into()),
                    location: None,
                    body: b"<html>not an image</html>".to_vec(),
                })
            } else if url.contains("/svg") {
                Ok(RawHopResponse {
                    status: 200,
                    content_type: Some("image/svg+xml".into()),
                    location: None,
                    body: b"<svg><script>alert(1)</script></svg>".to_vec(),
                })
            } else if url.contains("/timeout") {
                Err("connection timed out".into())
            } else if url.contains("/big") {
                let mut body = self.png.clone();
                body.resize(4096, 0);
                Ok(RawHopResponse {
                    status: 200,
                    content_type: Some("image/png".into()),
                    location: None,
                    body,
                })
            } else {
                Ok(RawHopResponse {
                    status: 200,
                    content_type: Some("image/png".into()),
                    location: None,
                    body: self.png.clone(),
                })
            }
        }
    }

    let transport = MockTransport { png: valid_png.clone() };
    let tight = FetchLimits {
        max_single_bytes: 2048,
        max_total_bytes: valid_png.len() + 10,
        max_redirects: 3,
        timeout: Duration::from_secs(5),
    };

    // Redirect loop > max_redirects
    assert!(fetch_external_image_with_transport("https://cdn.example.com/loop", tight, &transport).is_err());
    // Redirect to private IP blocked
    assert!(fetch_external_image_with_transport("https://cdn.example.com/to-private", tight, &transport).is_err());
    // DNS rebinding to 127.0.0.1 blocked
    assert!(fetch_external_image_with_transport("https://rebind.example.com/ok.png", tight, &transport).is_err());
    // Non-image MIME blocked
    assert!(fetch_external_image_with_transport("https://cdn.example.com/html", tight, &transport).is_err());
    // SVG blocked
    assert!(fetch_external_image_with_transport("https://cdn.example.com/svg", tight, &transport).is_err());
    // Timeout returns clean Err
    assert!(fetch_external_image_with_transport("https://cdn.example.com/timeout", tight, &transport).is_err());
    // Single image > max_single_bytes blocked
    assert!(fetch_external_image_with_transport("https://cdn.example.com/big", tight, &transport).is_err());
    // Batch total byte limit: first succeeds, second exceeds total budget
    let batch = fetch_external_images_batch(
        &["https://cdn.example.com/1.png".into(), "https://cdn.example.com/2.png".into()],
        tight,
        &transport,
    );
    assert!(batch[0].is_ok(), "first image should succeed: {:?}", batch[0]);
    assert!(batch[1].is_err(), "second image should exceed max_total_bytes");
}

/// T14 (R15): `save_format::open_policy`, `proposed_save_name`, and `format_label` for `.eml`.
#[test]
fn eml_t14_save_format_open_policy_and_proposed_name() {
    let facts = SaveFacts { kind: ibis_formats::Kind::Document, marp: false, law: false };
    for (input, expected_name) in [("mail.eml", "mail.docx"), ("MAIL.EML", "MAIL.docx"), ("日本語.eml", "日本語.docx")] {
        assert_eq!(save_format::open_policy(facts, input), OpenPolicy::AskSaveAs("docx"), "{input}");
        assert_eq!(save_format::proposed_save_name(facts, input), expected_name, "{input}");
        assert_eq!(save_format::format_label(input), ".eml", "{input}");
    }
}

/// T15 (R16): `document_types` single-source table exposes `.eml` across every OS/Web surface.
#[test]
fn eml_t15_document_types_single_source_and_k0189_rules() {
    let ext = document_types::EXT_EML;
    assert!(ibis_formats::Kind::OPENABLE_EXTENSIONS.contains(&ext));
    assert!(document_types::web_accept().contains(".eml"));
    assert!(document_types::linux_mimes(ext).contains(&"message/rfc822"));
    assert!(document_types::draws_first_page(ext));
    assert!(document_types::windows_kinds().iter().any(|(_, exts)| exts.iter().any(|e| e == ".eml")));
    let group_matches = document_types::GROUPS.iter().filter(|g| g.entries.iter().any(|e| e.extension == ext)).count();
    assert_eq!(group_matches, 1, ".eml must belong to exactly one group");
}

/// T16 (R17): Edge inputs (0-byte, header-only, body-only, 0 attachments, whitespace subject) never panic.
#[test]
fn eml_t16_edge_empty_header_only_body_only() {
    for case in [
        b"".as_slice(),
        b"From: a@example.com\r\nSubject:   \r\n".as_slice(),
        b"Just plain body with no headers at all.".as_slice(),
        b"Subject: \t \r\n\r\n".as_slice(),
    ] {
        let res = eml::open(case);
        assert!(res.is_ok(), "edge input should open cleanly without panic: {:?}", res.err());
    }
}

/// T17 (R17): MIME bombs (deep nesting > 80, > 300 parts, huge 10 MiB header, unclosed boundary, bad Base64, NUL bytes) fail or cap safely without panic/OOM.
#[test]
fn eml_t17_limits_deep_nesting_many_parts_corrupt_mime() {
    // 1) 80-level nested multipart/mixed
    let mut nested = String::new();
    for i in 0..80 {
        nested.push_str(&format!("Content-Type: multipart/mixed; boundary=\"b{i}\"\r\n\r\n--b{i}\r\n"));
    }
    nested.push_str("Content-Type: text/plain\r\n\r\nDeep leaf\r\n");
    for i in (0..80).rev() {
        nested.push_str(&format!("--b{i}--\r\n"));
    }
    let _ = eml::open(nested.as_bytes()); // must not stack-overflow or panic

    // 2) > 300 sibling parts
    let mut many = String::from("Subject: Many\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"many\"\r\n\r\n");
    for i in 0..320 {
        many.push_str(&format!("--many\r\nContent-Type: text/plain\r\n\r\npart {i}\r\n"));
    }
    many.push_str("--many--\r\n");
    let _ = eml::open(many.as_bytes()); // must cap cleanly

    // 3) 10 MiB header rejected cleanly
    let mut huge_hdr = Vec::with_capacity(10 * 1024 * 1024 + 64);
    huge_hdr.extend_from_slice(b"Subject: ");
    huge_hdr.resize(10 * 1024 * 1024, b'A');
    huge_hdr.extend_from_slice(b"\r\n\r\nbody");
    assert!(eml::open(&huge_hdr).is_err(), "10 MiB header must be rejected");

    // 4) Unclosed boundary + invalid Base64 + NUL bytes
    let corrupt = b"Subject: Corrupt\r\nContent-Type: multipart/mixed; boundary=\"open\"\r\n\r\n--open\r\nContent-Type: text/plain\r\nContent-Transfer-Encoding: base64\r\n\r\n!!!NOT_BASE64\x00\x00\xff";
    let _ = eml::open(corrupt);
}
