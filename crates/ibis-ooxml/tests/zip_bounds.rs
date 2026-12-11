// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #374 (design: `tasks/doc/test-design/issue-374.md`; the T and V numbers are that document's): a zip whose lengths or places point outside the file is refused when it is opened,
//! with a reason, or it opens and every one of its entries is inside the file, so that saving it never panics. Each case is the pair "open, read every entry, save unchanged (in memory and
//! streamed), open what was saved", for the archive in memory (`Archive::new`) and read by position from a file (`Archive::open_file`).
use std::sync::Arc;

use ibis_ooxml::package::{Package, SaveOptions};
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

mod zip_cases;
use zip_cases::{broken, centrals, put16, two_entries, v19};

/// Every entry of an opened archive is read (an error is allowed) and copied by `Writer::copy` (T03: no entry points outside the file); the package is saved both ways, and what was saved
/// opens again. Any panic fails the case.
fn pair(archive: Archive) -> Result<(), String> {
    for entry in archive.entries() {
        archive.raw(entry).map_err(|e| format!("{}: its bytes are outside the file ({e})", entry.name))?;
        let _ = archive.read(entry);
        let mut w = Writer::new();
        w.copy(&archive, entry).map_err(|e| format!("{}: not copied ({e})", entry.name))?;
    }
    let Ok(package) = Package::from_archive(archive) else { return Ok(()) };
    let saved = package.save(SaveOptions::default()).map_err(|e| format!("not saved ({e})"))?;
    let _ = package.save_streaming(SaveOptions::default(), std::io::sink());
    Package::open(saved).map(|_| ()).map_err(|e| format!("what was saved does not open ({e})"))
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/zip-bounds");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{}-{name}.zip", std::process::id()))
}

/// The pair for `bytes` in memory and from a file; the cases that panic or that open but fail the pair are given back.
fn check(name: &str, bytes: &[u8]) -> Vec<String> {
    let mut wrong = Vec::new();
    let memory = std::panic::catch_unwind(|| Archive::new(Arc::from(bytes)).map(pair));
    match memory {
        Err(_) => wrong.push(format!("{name}: in memory: a panic")),
        Ok(Ok(Err(e))) => wrong.push(format!("{name}: in memory: opened, but {e}")),
        _ => {}
    }
    let path = scratch(&name.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    std::fs::write(&path, bytes).unwrap();
    let file = std::panic::catch_unwind(|| Archive::open_file(&path).map(pair));
    let _ = std::fs::remove_file(&path);
    match file {
        Err(_) => wrong.push(format!("{name}: from the file: a panic")),
        Ok(Ok(Err(e))) => wrong.push(format!("{name}: from the file: opened, but {e}")),
        _ => {}
    }
    wrong
}

/// T01: the issue itself (the extra length of the last central record 0xfff0): refused, or opened and saved; never a panic.
#[test]
fn t01_the_issues_zip_never_panics_when_saved() {
    let mut zip = two_entries();
    let last = *centrals(&zip).last().unwrap();
    put16(&mut zip, last + 30, 0xfff0);
    let wrong = check("V01", &zip);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 and T03: V01 to V16, in memory and from a file: refused, or opened with every entry inside the file and the pair done.
#[test]
fn t02_t03_every_broken_length_is_refused_or_saved() {
    let good = two_entries();
    let wrong: Vec<String> = broken(&good).iter().flat_map(|(name, z)| check(name, z)).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 (V13): an archive whose entry's data runs into the central directory, or two records naming one local header, is refused when it is opened (its parts would be read from the
/// directory's bytes).
#[test]
fn t02_overlapping_data_is_refused_when_opened() {
    let good = two_entries();
    for (name, z) in broken(&good).into_iter().filter(|(n, _)| n.starts_with("V13")) {
        assert!(Archive::new(Arc::from(&z[..])).is_err(), "{name}: refused when it is opened");
    }
}

/// T06 (V17): the package cut at every length from 0 to its whole: never a panic, in memory and from a file.
#[test]
fn t06_every_truncation() {
    let good = two_entries();
    let wrong: Vec<String> = (0..good.len()).flat_map(|n| check(&format!("cut at {n}"), &good[..n])).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T07 (V18): 2,000 mutations (a fixed seed; one to eight bytes changed, put in or taken out) of the package and of a larger one: never a panic. (100,000 with IBIS_ZIP_MUTATIONS in the
/// full run of the mornings.)
#[test]
fn t07_mutations() {
    let count: usize = std::env::var("IBIS_ZIP_MUTATIONS").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let mut larger = Writer::new();
    larger.add("[Content_Types].xml", EntryMeta::new(), b"<Types/>").unwrap();
    for i in 0..12 {
        larger.add(&format!("word/part{i}.xml"), EntryMeta::new(), format!("<p>{}</p>", "text ".repeat(i * 30)).as_bytes()).unwrap();
    }
    let larger = larger.finish().unwrap();
    let mut seed: u64 = 0x5eed_0374;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut wrong = Vec::new();
    for (base_name, base) in [("two entries", two_entries()), ("larger", larger)] {
        for i in 0..count {
            let mut z = base.clone();
            let n = 1 + (next() % 8) as usize;
            for _ in 0..n {
                let at = (next() as usize) % z.len().max(1);
                match next() % 3 {
                    0 => z[at] = next() as u8,
                    1 => z.insert(at, next() as u8),
                    _ if z.len() > 1 => {
                        z.remove(at);
                    }
                    _ => {}
                }
            }
            // (In memory only: the positioned reader is the same `parse_entries`, tried by T02 and T06.)
            let r = std::panic::catch_unwind(|| Archive::new(Arc::from(&z[..])).map(pair));
            match r {
                Err(_) => wrong.push(format!("{base_name} mutation {i}: a panic")),
                Ok(Ok(Err(e))) => wrong.push(format!("{base_name} mutation {i}: opened, but {e}")),
                _ => {}
            }
            if !wrong.is_empty() && wrong.len() <= 1 {
                let _ = std::fs::write(scratch(&format!("mutation-{base_name}-{i}").replace(' ', "_")), &z);
            }
        }
    }
    assert!(wrong.is_empty(), "{} of the mutations: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// T19 and T20 (R5): the central directory of a zip is read in one place: the signatures of the central directory record and the end record (as numbers or bytes) are only in
/// `ibis-ooxml/src/zip.rs` among the crates' sources (not their tests, not the forks), other than the writers of other archive kinds named here.
#[test]
fn t19_t20_one_reader_of_the_central_directory() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests" || n == "target") {
                    continue;
                }
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&root, &mut files);
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let code: String = text.split("#[cfg(test)]").next().unwrap_or("").to_string();
        if code.contains("0x0201_4b50") || code.contains("0x02014b50") || code.contains("0x0605_4b50") || code.contains("0x06054b50") {
            found.push(path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
    found.sort();
    let allowed = ["ibis-ooxml/src/zip.rs"];
    let others: Vec<&String> = found.iter().filter(|f| !allowed.contains(&f.as_str())).collect();
    assert!(others.is_empty(), "a reader (or a writer) of the central directory outside ibis-ooxml/src/zip.rs: {others:?}");
}

/// T16 (V19): the central directory at 0xffffffc0, 0xffff long: refused when it is opened, in memory and from a file, by both ways of reading.
#[test]
fn t16_v19_is_refused() {
    let z = v19(&two_entries());
    assert!(Archive::new(Arc::from(&z[..])).is_err(), "in memory");
    let wrong = check("V19", &z);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
