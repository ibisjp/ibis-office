// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! An OFD whose `Document.xml` names more than 100 000 pages is refused, and a page part named again is read once (#343).
use ibis_ooxml::zip::{EntryMeta, Writer};

fn package(pages: usize) -> Vec<u8> {
    let mut zip = Writer::new();
    let add = |zip: &mut Writer, name: &str, text: String| zip.add(name, EntryMeta::default(), text.as_bytes()).unwrap();
    add(&mut zip, "OFD.xml", r#"<ofd:OFD xmlns:ofd="http://www.ofdspec.org/2016"><ofd:DocBody><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>"#.to_string());
    add(
        &mut zip,
        "Doc_0/Document.xml",
        format!(
            r#"<ofd:Document xmlns:ofd="http://www.ofdspec.org/2016"><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 297</ofd:PhysicalBox></ofd:PageArea></ofd:CommonData><ofd:Pages>{}</ofd:Pages></ofd:Document>"#,
            r#"<ofd:Page ID="1" BaseLoc="Pages/Page_0/Content.xml"/>"#.repeat(pages)
        ),
    );
    add(&mut zip, "Doc_0/Pages/Page_0/Content.xml", r#"<ofd:Page xmlns:ofd="http://www.ofdspec.org/2016"><ofd:Area><ofd:PhysicalBox>0 0 100 50</ofd:PhysicalBox></ofd:Area></ofd:Page>"#.to_string());
    zip.finish().unwrap()
}

#[test]
fn a_document_that_names_millions_of_pages_is_refused() {
    let data = package(200_000);
    let error = ibis_ofd::OfdContainer::from_bytes(data).err().expect("refused").to_string();
    assert!(error.contains("100000"), "{error}");
}

#[test]
fn a_page_part_named_again_is_read_as_it_was() {
    let container = ibis_ofd::OfdContainer::from_bytes(package(5)).expect("a package");
    assert_eq!(container.page_count(), 5);
    assert!(container.page_infos().iter().all(|p| (p.media_box.x1 - 100.0 * 72.0 / 25.4).abs() < 0.01), "each page has the area its part says");
}
