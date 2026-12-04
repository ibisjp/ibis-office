// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Paragraphs that name master pages that do not exist share the first master page's header (#342): the header is expanded once, not once per name.
use ibis_ooxml::zip::{EntryMeta, STORED, Writer, crc32};

const MIME: &[u8] = b"application/vnd.oasis.opendocument.text";
const NAMES: usize = 40;

fn odt() -> Vec<u8> {
    let styles = r#"<o:document-styles xmlns:o="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
            xmlns:s="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
            xmlns:t="urn:oasis:names:tc:opendocument:xmlns:text:1.0" o:version="1.3">
        <o:master-styles><s:master-page s:name="Standard"><s:header><t:p>a<t:s t:c="100000"/>b<t:s t:c="100000"/>c</t:p></s:header></s:master-page></o:master-styles>
    </o:document-styles>"#;
    let mut automatic = String::new();
    let mut body = String::new();
    for i in 0..NAMES {
        automatic.push_str(&format!(r#"<s:style s:name="P{i}" s:family="paragraph" s:master-page-name="Missing{i}"/>"#));
        body.push_str(&format!(r#"<t:p t:style-name="P{i}">paragraph {i}</t:p>"#));
    }
    let content = format!(
        r#"<o:document-content xmlns:o="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
            xmlns:s="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
            xmlns:t="urn:oasis:names:tc:opendocument:xmlns:text:1.0" o:version="1.3">
            <o:automatic-styles>{automatic}</o:automatic-styles>
            <o:body><o:text>{body}</o:text></o:body>
        </o:document-content>"#
    );
    let mut zip = Writer::new();
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(MIME), MIME.len(), MIME).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add("styles.xml", EntryMeta::new(), styles.as_bytes()).unwrap();
    zip.finish().unwrap()
}

#[test]
fn names_of_master_pages_that_do_not_exist_share_the_first_header() {
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt()).expect("read");
    let archive = ibis_ooxml::zip::Archive::new(docx.into()).expect("a package");
    let headers = archive.entries().iter().filter(|e| e.name.starts_with("word/header")).count();
    assert_eq!(headers, 1, "the header is one part, not one for each of the {NAMES} names");
}
