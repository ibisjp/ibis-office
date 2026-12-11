// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #401 U2 (test design tasks/doc/test-design/issue-401-web-scroll-memory.md T12): the browser's WebGPU does nothing when a buffer or texture is dropped
//! and keeps it until its garbage collection, so the wgpu renderer (the fork `gpui-pre-wgpu`, which draws the browser version) says, for every buffer and texture it
//! makes, where it is destroyed: a `// gpu-destroy: <where>` comment on the line before the `create_buffer` / `create_texture`, or `// gpu-destroy-ok: <why>` for one
//! kept for the renderer's life or reused from frame to frame. A new one with neither fails here, so whoever adds it decides.
//!
//! A plain search of the source, as `body_picture_rule.rs` does; the code in `#[cfg(test)]` items is left out.

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

#[test]
fn every_gpu_buffer_and_texture_of_the_renderer_says_where_it_is_destroyed() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forks/gpui-pre-wgpu/src");
    let mut seen = 0;
    let mut missing = Vec::new();
    for name in ["wgpu_renderer.rs", "wgpu_atlas.rs"] {
        let path = root.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            // The fork is a submodule: a tree without it has nothing to check.
            eprintln!("{} is not there: skipped", path.display());
            return;
        };
        let lines = production(&text);
        for (k, &(number, line)) in lines.iter().enumerate() {
            if !(line.contains(".create_buffer(") || line.contains(".create_texture(")) {
                continue;
            }
            seen += 1;
            let before = k.checked_sub(1).map(|j| lines[j].1.trim_start()).unwrap_or("");
            let said = |l: &str| l.starts_with("// gpu-destroy: ") || l.starts_with("// gpu-destroy-ok: ");
            if !(said(before) || line.contains("// gpu-destroy")) {
                missing.push(format!("{name}:{number}: {}", line.trim()));
            }
        }
    }
    assert!(seen >= 10, "the renderer's buffers and textures were found ({seen})");
    assert!(missing.is_empty(), "a buffer or texture of the wgpu renderer with no `// gpu-destroy: <where>` or `// gpu-destroy-ok: <why>` on the line before:\n{}", missing.join("\n"));
}
