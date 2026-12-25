// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0408: a part of a group deleted by a command while the changes are recorded took the whole group into the record, or none of it. The file has no way to say that a part is deleted, so the
//! command is refused and changes nothing; the whole group is recorded. (On the screen a member goes at once, as in Word.) Design: tasks/doc/test-design/K0408.md.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

/// "Before ", the group (offsets 7, 8 and 9: two shapes with a text, a picture), " after".
const FILES: [&str; 3] = ["floating", "inline", "nested"];
const MEMBERS: [&str; 3] = ["Alpha beta", "Gamma", "picture"];

struct Doc {
    s: Service,
    dir: PathBuf,
    d: Value,
}

/// What is in the document: the members in their order, the changes recorded (kind and text) and the first paragraph's text.
#[derive(Clone, Debug, PartialEq)]
struct State {
    members: Vec<String>,
    changes: Vec<(String, String)>,
    text: String,
}

impl Doc {
    fn new(test: &str, file: &str, track: bool) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test).join(file);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0408/{file}.docx")), dir.join("in.docx")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut t = Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir, d: Value::Null };
        t.open("in.docx");
        if track {
            t.call("docx_set_track_changes", json!({ "value": true }));
        }
        t
    }

    fn open(&mut self, name: &str) {
        self.d = self.s.call("app_open_document", &json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap()["document_id"].clone();
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = self.d.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn save(&mut self, name: &str) {
        let path = self.dir.join(name).to_string_lossy().into_owned();
        self.call("app_save_document", json!({ "path": path }));
    }

    fn try_delete(&mut self, from: usize, to: usize) -> Result<Value, String> {
        let args = json!({ "document_id": self.d, "range": { "from": { "paragraph": 0, "offset": from }, "to": { "paragraph": 0, "offset": to } }, "author": "Tester" });
        self.s.call("docx_delete_text", &args).map_err(|e| e.to_string())
    }

    fn delete(&mut self, from: usize, to: usize) {
        self.try_delete(from, to).unwrap_or_else(|e| panic!("{from}..{to}: {e}"));
    }

    fn state(&mut self) -> State {
        let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let shapes = self.call("docx_list_shapes", json!({}));
        let changes = self.call("docx_list_revisions", json!({}));
        State {
            members: shapes["shapes"].as_array().unwrap().iter().map(|s| s["text"].as_str().map_or_else(|| "picture".to_owned(), str::to_owned)).collect(),
            changes: changes["revisions"].as_array().unwrap().iter().map(|r| (word(&r["kind"]), word(&r["text"]))).collect(),
            text: word(&self.call("docx_get_paragraph", json!({ "paragraph": 0 }))["text"]),
        }
    }

    /// The document saved, opened again, and every change accepted or rejected.
    fn after(&mut self, accept: bool) -> State {
        self.save("saved.docx");
        self.open("saved.docx");
        self.call("docx_apply_revisions", json!({ "accept": accept }));
        self.state()
    }
}

fn without(gone: std::ops::Range<usize>) -> Vec<String> {
    (0..3).filter(|i| !gone.contains(i)).map(|i| MEMBERS[i].to_owned()).collect()
}

fn check(bad: &mut Vec<String>, what: String, got: &State, want: &State) {
    if got != want {
        bad.push(format!("{what}:\n  got  {got:?}\n  want {want:?}"));
    }
}

fn done(bad: Vec<String>, n: usize, count: usize) {
    assert_eq!(n, count, "the cases looked at");
    assert!(bad.is_empty(), "{} are not as in Word:\n{}", bad.len(), bad.join("\n"));
}

/// The parts of a group: each member, and the two next to each other.
const PARTS: [std::ops::Range<usize>; 5] = [0..1, 1..2, 2..3, 0..2, 1..3];

/// The ranges with a part of the group only: the parts, and letters next to the group with a part of it.
fn ranges_with_a_part() -> Vec<(usize, usize)> {
    PARTS.iter().map(|p| (7 + p.start, 7 + p.end)).chain([(5, 8), (9, 12), (0, 9)]).collect()
}

/// T01: a range with a part of the group only is refused, with nothing changed: not the letters of the range either.
#[test]
fn k0408_t01_a_part_of_a_group_is_refused() {
    let (mut n, mut bad) = (0, Vec::new());
    for file in FILES {
        for (from, to) in ranges_with_a_part() {
            n += 1;
            let mut t = Doc::new("k0408_t01", file, true);
            let before = t.state();
            assert_eq!(before.members, MEMBERS, "{file}");
            match t.try_delete(from, to) {
                Ok(_) => bad.push(format!("{file} {from}..{to}: not refused")),
                Err(e) if e.trim().is_empty() => bad.push(format!("{file} {from}..{to}: refused without a reason")),
                Err(_) => {}
            }
            check(&mut bad, format!("{file} {from}..{to}"), &t.state(), &before);
        }
    }
    done(bad, n, 24);
}

/// T02: after a refusal the document is saved, and neither accepting nor rejecting touches anything.
#[test]
fn k0408_t02_nothing_is_lost_after_a_refusal() {
    let (mut n, mut bad) = (0, Vec::new());
    for file in FILES {
        for (from, to) in ranges_with_a_part() {
            for accept in [true, false] {
                n += 1;
                let mut t = Doc::new("k0408_t02", file, true);
                let before = t.state();
                let _ = t.try_delete(from, to);
                check(&mut bad, format!("{file} {from}..{to} accept {accept}"), &t.after(accept), &before);
            }
        }
    }
    done(bad, n, 48);
}

/// T03: the whole group, alone or with letters next to it, is recorded: accepted it is gone, rejected it is all there.
#[test]
fn k0408_t03_the_whole_group_is_recorded() {
    let (mut n, mut bad) = (0, Vec::new());
    for file in FILES {
        for (from, to, letters) in [(7, 10, ["", ""]), (5, 12, ["e ", " a"])] {
            for accept in [true, false] {
                n += 1;
                let mut t = Doc::new("k0408_t03", file, true);
                let before = t.state();
                t.delete(from, to);
                let now = t.state();
                assert_eq!(now.members, MEMBERS, "{file}: the group is there, marked");
                assert!(!now.changes.is_empty() && now.changes.iter().all(|c| c.0 == "delete"), "{file}: {now:?}");
                let want = if accept {
                    // ("Before  after": the letters go where the group stood between them.)
                    State { members: Vec::new(), changes: Vec::new(), text: before.text.replacen(&letters.concat(), "", 1) }
                } else {
                    before
                };
                check(&mut bad, format!("{file} {from}..{to} accept {accept}"), &t.after(accept), &want);
            }
        }
    }
    done(bad, n, 12);
}

/// T04: with no recording a part of the group is deleted as before, and the rest is saved.
#[test]
fn k0408_t04_a_part_is_deleted_when_nothing_is_recorded() {
    let (mut n, mut bad) = (0, Vec::new());
    for file in FILES {
        for part in PARTS {
            n += 1;
            let mut t = Doc::new("k0408_t04", file, false);
            let before = t.state();
            t.delete(7 + part.start, 7 + part.end);
            let want = State { members: without(part.clone()), ..before };
            check(&mut bad, format!("{file} {part:?}"), &t.state(), &want);
            t.save("saved.docx");
            t.open("saved.docx");
            check(&mut bad, format!("{file} {part:?} read again"), &t.state(), &want);
        }
    }
    done(bad, n, 15);
}
