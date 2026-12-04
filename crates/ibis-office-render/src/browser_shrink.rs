// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The web build's pictures made smaller by the browser (#323 T70): the browser decodes a JPEG or a PNG and resizes it to the size it is shown at off the page's thread
//! (`createImageBitmap` with `resizeWidth` and `resizeHeight`: `js/web_scripts.js`), so that the wasm carries no shrinking decoder and the page's one thread does not decode
//! a 12 million pixel picture. The pixels come back as BGRA, the colours straight, for `preload` to make the picture of.

use wasm_bindgen::JsValue;

#[wasm_bindgen::prelude::wasm_bindgen(module = "/js/web_scripts.js")]
extern "C" {
    #[wasm_bindgen(thread_local_v2, js_name = shrinkFn)]
    static SHRINK_FN: js_sys::Function;
}

/// The pixels of a picture made at `width` x `height`: BGRA, straight colours.
pub(crate) struct Shrunk {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Asks the browser for `bytes` (of `mime`) at `target`; `finished` is called, later, with the pixels or `None` (the browser could not: the caller decodes as before).
pub(crate) fn start(bytes: &[u8], mime: &str, target: (u32, u32), finished: impl FnOnce(Option<Shrunk>) + 'static) {
    let args = js_sys::Array::new();
    args.push(&js_sys::Uint8Array::from(bytes));
    args.push(&JsValue::from_str(mime));
    args.push(&JsValue::from_f64(f64::from(target.0)));
    args.push(&JsValue::from_f64(f64::from(target.1)));
    let promise = SHRINK_FN.with(|f| f.apply(&JsValue::NULL, &args)).ok().and_then(|v| wasm_bindgen::JsCast::dyn_into::<js_sys::Promise>(v).ok());
    wasm_bindgen_futures::spawn_local(async move {
        let made = match promise {
            Some(promise) => wasm_bindgen_futures::JsFuture::from(promise).await.ok().and_then(|result| shrunk_of(&result)),
            None => None,
        };
        finished(made);
    });
}

fn shrunk_of(result: &JsValue) -> Option<Shrunk> {
    let field = |name: &str| js_sys::Reflect::get(result, &JsValue::from_str(name)).ok();
    let width = field("width")?.as_f64()? as u32;
    let height = field("height")?.as_f64()? as u32;
    let data = js_sys::Uint8ClampedArray::new(&field("data")?).to_vec();
    // The pixels were asked for at a size no bigger than the picture's own, and are no more than the biggest picture taken (`MAX_IMAGE_PIXELS`).
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > crate::shrink_decode::MAX_IMAGE_PIXELS || data.len() != (width as usize) * (height as usize) * 4 {
        return None;
    }
    // limit-ok: as long as `data`, which the check above holds to `MAX_IMAGE_PIXELS` pixels.
    let mut bgra = Vec::with_capacity(data.len());
    for p in data.chunks_exact(4) {
        bgra.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
    }
    Some(Shrunk { width, height, bgra })
}
