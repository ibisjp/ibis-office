// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #391: the Flatpak reaches the network as installed (the update check, the fonts' download, AI and IMAGE() run `curl`; without `--share=network` the sandbox
//! had no network, and a user had to give it with Flatseal). Its permissions are a fixed list: one added or taken away shows in this test's diff
//! (`tasks/doc/test-design/issue-391-flatpak-network.md` T1, T2).
use std::path::Path;

/// The manifest's `finish-args`, in order.
fn finish_args() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("linux/jp.ne.ibis.ibisOffice.yml");
    let text = std::fs::read_to_string(path).expect("the Flatpak manifest");
    let mut lines = text.lines().skip_while(|l| l.trim_end() != "finish-args:").skip(1);
    let mut args = Vec::new();
    for line in lines.by_ref() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        match t.strip_prefix("- ") {
            Some(arg) if line.starts_with(' ') => args.push(arg.trim().to_string()),
            _ => break,
        }
    }
    args
}

/// T1: `--share=network` is there, once.
#[test]
fn issue391_flatpak_manifest_shares_network() {
    let args = finish_args();
    assert_eq!(args.iter().filter(|a| *a == "--share=network").count(), 1, "{args:?}");
}

/// T2: the permissions are these and no more (the network is the only one added for #391: no session bus, no other devices).
#[test]
fn issue391_flatpak_finish_args_are_the_allowed_list() {
    assert_eq!(
        finish_args(),
        [
            "--share=network",
            "--share=ipc",
            "--socket=wayland",
            "--socket=fallback-x11",
            "--device=dri",
            "--filesystem=host",
            "--talk-name=org.freedesktop.portal.Desktop",
            "--talk-name=org.freedesktop.portal.Documents",
            "--talk-name=org.freedesktop.portal.FileChooser",
            "--talk-name=org.freedesktop.portal.OpenURI",
        ]
    );
}
