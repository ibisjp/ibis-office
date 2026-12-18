// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0268 T18 structural rules (`tasks/doc/test-design/K0268-shellext-async-preview.md`):
//! Enforces permanently that:
//! 1. `Preview_Impl::DoPreview()` never performs synchronous `render_first_page` on the STA thread.
//! 2. `Unload()`, `Initialize()`, `DoPreview()`, and `Drop` all call the single shared cancellation path (`cancel_active`).
//! 3. `DllCanUnloadNow()` accounts for running background workers (`ACTIVE_WORKERS`).
//! 4. Both `preview_proc` (WNDPROC) and the background worker (`spawn_preview_worker`) are wrapped in `catch_unwind`.
#![cfg(windows)]

use std::path::Path;

fn extract_fn_body<'a>(src: &'a str, signature_prefix: &str) -> &'a str {
    let start = src
        .find(signature_prefix)
        .unwrap_or_else(|| panic!("missing function `{signature_prefix}`"));
    let brace_start = src[start..].find('{').expect("opening brace") + start;
    let mut depth = 0usize;
    let bytes = src.as_bytes();
    let mut i = brace_start;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &src[brace_start..=i];
                }
            }
            _ => {}
        }
        i += 1;
    }
    panic!("unclosed function `{signature_prefix}`");
}

#[test]
fn k0268_t18_shellext_async_preview_structural_rules() {
    let com_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/com.rs");
    let com_src = std::fs::read_to_string(&com_path).expect("read src/com.rs");

    // Rule 1: DoPreview() must not call synchronous render_first_page on the STA thread.
    let do_preview = extract_fn_body(&com_src, "fn DoPreview(&self)");
    assert!(
        !do_preview.contains("render_first_page"),
        "K0268 T18: DoPreview() must not call render_first_page synchronously on STA thread"
    );
    assert!(
        do_preview.contains("spawn_preview_worker"),
        "K0268 T18: DoPreview() must delegate rendering to spawn_preview_worker"
    );

    // Rule 2: Unload(), Initialize() (Preview_Impl), DoPreview(), and Drop (Preview) all share `cancel_active`.
    let preview_init_block = com_src
        .find("impl IInitializeWithStream_Impl for Preview_Impl")
        .expect("Preview_Impl Initialize block");
    let preview_initialize = extract_fn_body(&com_src[preview_init_block..], "fn Initialize(&self");
    let preview_unload = extract_fn_body(&com_src, "fn Unload(&self)");
    let preview_drop_block = com_src.find("impl Drop for Preview").expect("Drop for Preview");
    let preview_drop = extract_fn_body(&com_src[preview_drop_block..], "fn drop(&mut self)");

    for (name, body) in [
        ("Preview_Impl::Initialize", preview_initialize),
        ("Preview_Impl::DoPreview", do_preview),
        ("Preview_Impl::Unload", preview_unload),
        ("Drop for Preview", preview_drop),
    ] {
        assert!(
            body.contains("cancel_active("),
            "K0268 T18: `{name}` must call the single shared `cancel_active(...)` path"
        );
    }

    // Rule 3: DllCanUnloadNow() must check both COM object count and active background workers.
    let can_unload = extract_fn_body(&com_src, "pub extern \"system\" fn DllCanUnloadNow()");
    assert!(
        can_unload.contains("OBJECTS") && can_unload.contains("ACTIVE_WORKERS"),
        "K0268 T18: DllCanUnloadNow() must check both OBJECTS and ACTIVE_WORKERS"
    );

    // Rule 4: preview_proc and spawn_preview_worker must be wrapped in catch_unwind.
    let preview_proc = extract_fn_body(&com_src, "unsafe extern \"system\" fn preview_proc(");
    let worker = extract_fn_body(&com_src, "fn spawn_preview_worker(");
    assert!(
        preview_proc.contains("catch_unwind"),
        "K0268 T18: preview_proc must guard the WNDPROC FFI boundary with catch_unwind"
    );
    assert!(
        worker.contains("catch_unwind"),
        "K0268 T18: spawn_preview_worker must guard background rendering with catch_unwind"
    );
}
