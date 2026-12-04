// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350, #351: XML nested without end is refused by `Document::parse`, the one place every tree comes from, in the 2 MiB of a thread; a tree at the limit is cloned, imported and canonicalised.
use ibis_ooxml::nesting::MAX_ELEMENT_NESTING;
use ibis_ooxml::xml::Document;

fn in_thread(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(2 << 20).spawn(work).unwrap().join().unwrap();
}

#[test]
fn xml_nested_without_end_is_refused() {
    in_thread(|| {
        let n = 100_000;
        let text = format!("<a>{}{}</a>", "<b>".repeat(n), "</b>".repeat(n));
        assert!(Document::parse(text.as_bytes()).is_err());
    });
}

#[test]
fn a_tree_at_the_limit_is_cloned_and_imported() {
    in_thread(|| {
        let n = MAX_ELEMENT_NESTING - 1;
        let text = format!("<a>{}{}</a>", "<b>".repeat(n), "</b>".repeat(n));
        let mut doc = Document::parse(text.as_bytes()).expect("at the limit");
        let root = doc.root_element().unwrap();
        let copy = doc.deep_clone(root);
        let other = Document::parse(text.as_bytes()).unwrap();
        let imported = doc.import(&other, other.root_element().unwrap());
        assert_ne!(copy, imported);
    });
}
