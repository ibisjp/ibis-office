// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #283 (design `tasks/doc/design/283-okf-folder.md`): the socket the Assistant's `folder_list` and `folder_read` plug into (`folder_access`). Without a port every call says
//! `folder_unavailable`; a registered port gets the calls with their arguments, and what it refuses comes back with its code.

use super::Scenario;
use ibis_office_shell::folder_access::{self, FolderPort, Refused};
use serde_json::{Value, json};
use std::rc::Rc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0283_the_folder_socket_says_unavailable_until_a_port_is_registered_then_passes_the_calls", socket)]
}

struct Stub;

impl FolderPort for Stub {
    fn list(&self, _: &mut gpui_kit::App, query: &str, offset: usize) -> Result<Value, Refused> {
        Ok(json!({ "files": [format!("q:{query}")], "next": offset + 1 }))
    }
    fn read(&self, _: &mut gpui_kit::App, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused> {
        if path == "../../x.md" {
            return Err(("not_allowed_path", "outside".into()));
        }
        Ok(json!({ "path": path, "from": from, "offset": offset, "limit": limit }))
    }
}

fn socket() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let none = s.with_app(|cx| (folder_access::list(cx, "type:Metric", 0).unwrap_err().0, folder_access::read(cx, "a.md", None, 0, 10).unwrap_err().0));
    assert_eq!(none, ("folder_unavailable", "folder_unavailable"));
    s.with_app(|cx| folder_access::register(cx, Rc::new(Stub)));
    let listed = s.with_app(|cx| folder_access::list(cx, "type:Metric", 50)).unwrap();
    assert_eq!(listed, json!({ "files": ["q:type:Metric"], "next": 51 }));
    let read = s.with_app(|cx| folder_access::read(cx, "[[method]]", Some("index.md"), 3, 20)).unwrap();
    assert_eq!(read, json!({ "path": "[[method]]", "from": "index.md", "offset": 3, "limit": 20 }));
    let refused = s.with_app(|cx| folder_access::read(cx, "../../x.md", Some("a.md"), 0, 10)).unwrap_err();
    assert_eq!(refused.0, "not_allowed_path");
}
