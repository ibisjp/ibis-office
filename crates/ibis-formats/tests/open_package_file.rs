// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 (d): a package opened from a file by position (`open_package_file`) is the package opened from its bytes: the same model, and saving it with no edit gives the file's own bytes.
//! A file that another program changes meanwhile is an error, not a crash, and what is not an Office package is refused (the caller reads it whole).

use std::path::Path;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn a_package_opened_from_a_file_is_the_package_opened_from_its_bytes() {
    if !fixtures_present() { return; }
    let mut checked = 0;
    for (folder, wanted) in [("test/editing", ["docx", "xlsx", "pptx"]), ("test/benchmark", ["docx", "xlsx", "pptx"])] {
        let Ok(entries) = std::fs::read_dir(root().join(folder)) else { continue };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| wanted.contains(&e))).collect();
        files.sort();
        // A sample of each kind (the files of one folder are many of the same sort), and the big ones of the benchmark.
        let mut taken = std::collections::HashMap::<String, usize>::new();
        for path in files {
            let kind = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
            let n = taken.entry(kind).or_default();
            if *n >= 6 || std::fs::metadata(&path).map_or(true, |m| m.len() > 40_000_000) {
                continue;
            }
            *n += 1;
            let bytes = std::fs::read(&path).unwrap();
            let Ok(from_bytes) = ibis_formats::open(bytes.clone()) else { continue };
            let from_file = ibis_formats::open_package_file(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(from_file.presentation == from_bytes.presentation, "{}: the model from the file is not the model from the bytes", path.display());
            assert_eq!(from_file.source.kind(), from_bytes.source.kind(), "{}", path.display());
            let saved = from_file.source.save(&from_file.presentation, ibis_formats::SaveOptions::default()).unwrap();
            assert!(saved == bytes, "{}: saved with no edit it is not the file's own bytes ({} against {})", path.display(), saved.len(), bytes.len());
            checked += 1;
        }
    }
    assert!(checked >= 8, "only {checked} files were checked");
}

#[test]
fn what_is_not_an_office_package_is_refused_and_a_changed_file_is_an_error() {
    if !fixtures_present() { return; }
    let dir = std::env::temp_dir().join(format!("ibis-k0323-open-package-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = dir.join("a.docx");
    std::fs::write(&text, b"not a zip").unwrap();
    assert!(ibis_formats::open_package_file(&text).is_err());
    let mut w = ibis_ooxml::zip::Writer::new();
    w.add("hello.txt", ibis_ooxml::zip::EntryMeta::new(), b"a zip, but not Office's").unwrap();
    let plain = dir.join("b.docx");
    std::fs::write(&plain, w.finish().unwrap()).unwrap();
    assert!(ibis_formats::open_package_file(&plain).is_err(), "a zip without [Content_Types].xml");
    // A real package, changed after it is opened: the save says so.
    let source = root().join("test/editing/docx-report.docx");
    let copy = dir.join("c.docx");
    std::fs::copy(&source, &copy).unwrap();
    let opened = ibis_formats::open_package_file(&copy).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let mut bytes = std::fs::read(&copy).unwrap();
    let at = bytes.len() / 2;
    bytes[at] ^= 0xff;
    std::fs::write(&copy, &bytes).unwrap();
    assert!(opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).is_err(), "saving a file that was changed under it is an error");
}

/// A writer that gives its bytes to a shared buffer (the stream `save_streaming` takes is owned by the writer).
#[derive(Clone, Default)]
struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Shared {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// #323 (d): saving a package put on a stream as it is made is the file `save` makes, byte for byte, with no edit and with one (a part changed and the rest copied from the file), for a package
/// read from a file by position and for one read from its bytes. A theme that changed is the one save that is made in memory (`None`: the caller uses `save`).
#[test]
fn saving_on_a_stream_is_the_file_save_makes() {
    if !fixtures_present() { return; }
    use ibis_formats::SaveOptions;
    let mut checked = 0;
    for name in ["test/editing/docx-report.docx", "test/editing/pptx-plan.pptx", "test/editing/xlsx-sales.xlsx"] {
        let path = root().join(name);
        let bytes = std::fs::read(&path).unwrap();
        for by_file in [true, false] {
            let opened = if by_file { ibis_formats::open_package_file(&path).unwrap() } else { ibis_formats::open(bytes.clone()).unwrap() };
            assert_eq!(opened.source.is_file_backed(), by_file);
            let sink = Shared::default();
            let written = opened.source.save_streaming(&opened.presentation, SaveOptions::default(), sink.clone()).unwrap().expect("not a theme change");
            let streamed = sink.0.lock().unwrap().clone();
            assert_eq!(written as usize, streamed.len());
            assert!(streamed == opened.source.save(&opened.presentation, SaveOptions::default()).unwrap(), "{name} by_file={by_file}: the streamed file is not the saved one");
            assert!(streamed == bytes, "{name} by_file={by_file}: saved with no edit it is not the file's bytes");
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
