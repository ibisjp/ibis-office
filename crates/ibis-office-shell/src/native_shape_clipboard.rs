// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OS clipboard access for Office DrawingML, alongside GPUI's image/text formats.
#[cfg(target_os = "macos")]
mod platform {
    use objc::runtime::Object;
    use objc::{class, msg_send, sel, sel_impl};
    unsafe fn string(value: &str) -> *mut Object {
        unsafe {
            let s: *mut Object = msg_send![class!(NSString), alloc];
            let s: *mut Object =
                msg_send![s,initWithBytes:value.as_ptr() length:value.len() encoding:4usize];
            msg_send![s, autorelease]
        }
    }
    pub fn read() -> Option<Vec<u8>> {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let data: *mut Object =
                msg_send![board,dataForType:string("com.microsoft.Art--GVML-ClipFormat")];
            if data.is_null() {
                return None;
            }
            let len: usize = msg_send![data, length];
            let bytes: *const u8 = msg_send![data, bytes];
            if bytes.is_null() || len == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(bytes, len).to_vec())
        }
    }
    fn data_of(kind: &str) -> Option<Vec<u8>> {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let data: *mut Object = msg_send![board, dataForType: string(kind)];
            if data.is_null() {
                return None;
            }
            let len: usize = msg_send![data, length];
            let bytes: *const u8 = msg_send![data, bytes];
            if bytes.is_null() || len == 0 {
                return None;
            }
            Some(std::slice::from_raw_parts(bytes, len).to_vec())
        }
    }
    /// A vector picture on the pasteboard: SVG (`com.microsoft.image-svg-xml`, which Office for Mac puts there for a copied
    /// drawing; `public.svg-image`, which other apps use), else a PDF (`com.adobe.pdf`: Office for Mac puts one for a drawing
    /// and a picture of cells, and takes one as a vector picture).
    // limit-ok: the size is that of a block the system clipboard already holds in memory
    pub(crate) fn read_vector_picture() -> Option<(&'static str, Vec<u8>)> {
        data_of("com.microsoft.image-svg-xml")
            .or_else(|| data_of("public.svg-image"))
            .map(|bytes| ("svg", bytes))
            .or_else(|| data_of("com.adobe.pdf").map(|bytes| ("pdf", bytes)))
    }
    /// Add the SVG (and the PDF, when there is one) of a picture to the pasteboard without removing what it holds (the PNG fallback).
    pub(crate) fn write_vector(svg: &[u8], pdf: Option<&[u8]>, _emf: Option<&[u8]>) -> bool {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let put = |name: &str, bytes: &[u8]| -> bool {
                let kind = string(name);
                let types: *mut Object = msg_send![class!(NSArray), arrayWithObject: kind];
                let _: isize = msg_send![board, addTypes: types owner: std::ptr::null_mut::<Object>()];
                let data: *mut Object = msg_send![class!(NSData), dataWithBytes: bytes.as_ptr() length: bytes.len()];
                msg_send![board, setData: data forType: kind]
            };
            let svg_ok = put("public.svg-image", svg) & put("com.microsoft.image-svg-xml", svg);
            pdf.is_none_or(|pdf| put("com.adobe.pdf", pdf)) && svg_ok
        }
    }
    /// The embedded Excel worksheet of copied cells (`com.microsoft.Embed-Source`: a compound file with the workbook in it).
    pub fn read_embed_source() -> Option<Vec<u8>> {
        data_of("com.microsoft.Embed-Source")
    }
    /// Add the embedded worksheet beside the text and HTML already on the pasteboard.
    pub fn write_embed_source(bytes: &[u8]) -> bool {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let kind = string("com.microsoft.Embed-Source");
            let types: *mut Object = msg_send![class!(NSArray), arrayWithObject: kind];
            let _: isize = msg_send![board, addTypes: types owner: std::ptr::null_mut::<Object>()];
            let data: *mut Object = msg_send![class!(NSData), dataWithBytes: bytes.as_ptr() length: bytes.len()];
            msg_send![board, setData: data forType: kind]
        }
    }
    /// Not put on the Mac: Excel for Mac pastes the embedded worksheet.
    pub fn write_xml_spreadsheet(_: &[u8]) -> bool {
        false
    }
    /// The HTML table of copied cells (`public.html`, which Excel for Mac puts there).
    pub fn read_html() -> Option<Vec<u8>> {
        data_of("public.html")
    }
    /// Add HTML beside the text already on the pasteboard.
    pub fn write_html(html: &[u8]) -> bool {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let kind = string("public.html");
            let types: *mut Object = msg_send![class!(NSArray), arrayWithObject: kind];
            let _: isize = msg_send![board, addTypes: types owner: std::ptr::null_mut::<Object>()];
            let data: *mut Object = msg_send![class!(NSData), dataWithBytes: html.as_ptr() length: html.len()];
            msg_send![board, setData: data forType: kind]
        }
    }
    #[cfg(feature = "scenarios")]
    pub fn has_data(name: &str) -> bool {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let data: *mut Object = msg_send![board, dataForType:string(name)];
            !data.is_null()
        }
    }
    /// Add the native representation without removing the image/text fallbacks.
    pub fn write(bytes: &[u8], text: Option<&str>) -> bool {
        unsafe {
            let board: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
            let put = |name: &str, bytes: &[u8]| -> bool {
                let kind = string(name);
                let types: *mut Object = msg_send![class!(NSArray),arrayWithObject:kind];
                let _: isize = msg_send![board,addTypes:types owner:std::ptr::null_mut::<Object>()];
                let data: *mut Object =
                    msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
                msg_send![board,setData:data forType:kind]
            };
            let native = put("com.microsoft.Art--GVML-ClipFormat", bytes);
            native && text.is_none_or(|text| put("public.utf8-plain-text", text.as_bytes()))
        }
    }
}
#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn SetClipboardData(format: u32, handle: *mut c_void) -> *mut c_void;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetEnhMetaFileBits(emf: *mut c_void, size: u32, buffer: *mut u8) -> u32;
        fn SetEnhMetaFileBits(size: u32, buffer: *const u8) -> *mut c_void;
        fn DeleteEnhMetaFile(emf: *mut c_void) -> i32;
    }
    /// The clipboard format of an Enhanced Metafile (`CF_ENHMETAFILE`).
    const CF_ENHMETAFILE: u32 = 14;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, size: usize) -> *mut c_void;
        fn GlobalLock(handle: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(handle: *mut c_void) -> i32;
        fn GlobalSize(handle: *mut c_void) -> usize;
        fn GlobalFree(handle: *mut c_void) -> *mut c_void;
    }
    struct Close;
    impl Drop for Close {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    unsafe fn format() -> u32 {
        let name: Vec<u16> = "Art::GVML ClipFormat\0".encode_utf16().collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }
    pub fn read() -> Option<Vec<u8>> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let _close = Close;
            let handle = GetClipboardData(format());
            if handle.is_null() {
                return None;
            }
            let len = GlobalSize(handle);
            let data = GlobalLock(handle);
            if data.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), len).to_vec();
            GlobalUnlock(handle);
            Some(bytes)
        }
    }
    /// A vector picture on the clipboard: SVG (the registered format `image/svg+xml`, as GPUI names it), else an
    /// Enhanced Metafile (`CF_ENHMETAFILE`, which Office, Illustrator and Inkscape put there for a drawing).
    // limit-ok: the size is that of a block the system clipboard already holds in memory
    pub(crate) fn read_vector_picture() -> Option<(&'static str, Vec<u8>)> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let _close = Close;
            let name: Vec<u16> = "image/svg+xml\0".encode_utf16().collect();
            let svg = GetClipboardData(RegisterClipboardFormatW(name.as_ptr()));
            if !svg.is_null() {
                let len = GlobalSize(svg);
                let data = GlobalLock(svg);
                if !data.is_null() {
                    let mut bytes = std::slice::from_raw_parts(data.cast::<u8>(), len).to_vec();
                    GlobalUnlock(svg);
                    // A global block is rounded up; the text ends before the padding.
                    while bytes.last() == Some(&0) {
                        bytes.pop();
                    }
                    if !bytes.is_empty() {
                        return Some(("svg", bytes));
                    }
                }
            }
            let emf = GetClipboardData(CF_ENHMETAFILE);
            if emf.is_null() {
                return None;
            }
            let len = GetEnhMetaFileBits(emf, 0, std::ptr::null_mut());
            if len == 0 {
                return None;
            }
            let mut bytes = vec![0u8; len as usize];
            if GetEnhMetaFileBits(emf, len, bytes.as_mut_ptr()) != len {
                return None;
            }
            Some(("emf", bytes))
        }
    }
    /// Add an SVG next to the picture already on the clipboard.
    pub(crate) fn write_vector(svg: &[u8], _pdf: Option<&[u8]>, emf: Option<&[u8]>) -> bool {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let _close = Close;
            let name: Vec<u16> = "image/svg+xml\0".encode_utf16().collect();
            let format = RegisterClipboardFormatW(name.as_ptr());
            let handle = GlobalAlloc(2, svg.len());
            if handle.is_null() {
                return false;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                GlobalFree(handle);
                return false;
            }
            std::ptr::copy_nonoverlapping(svg.as_ptr(), ptr.cast::<u8>(), svg.len());
            GlobalUnlock(handle);
            if SetClipboardData(format, handle).is_null() {
                GlobalFree(handle);
                return false;
            }
            // The picture as an Enhanced Metafile: Office for Windows pastes it as a vector picture (the clipboard owns the
            // metafile once it is set).
            if let Some(emf) = emf {
                let metafile = SetEnhMetaFileBits(emf.len() as u32, emf.as_ptr());
                if !metafile.is_null() && SetClipboardData(CF_ENHMETAFILE, metafile).is_null() {
                    DeleteEnhMetaFile(metafile);
                }
            }
            true
        }
    }
    unsafe fn html_format() -> u32 {
        let name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }
    unsafe fn named_format(name: &str) -> u32 {
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }
    /// The bytes of a clipboard format held as memory (`HGLOBAL`).
    unsafe fn read_memory(format: u32) -> Option<Vec<u8>> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let _close = Close;
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return None;
            }
            let len = GlobalSize(handle);
            let data = GlobalLock(handle);
            if data.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), len).to_vec();
            GlobalUnlock(handle);
            Some(bytes)
        }
    }
    /// Add a clipboard format as memory beside what is already on the clipboard.
    unsafe fn write_memory(format: u32, bytes: &[u8]) -> bool {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let _close = Close;
            let handle = GlobalAlloc(2, bytes.len());
            if handle.is_null() {
                return false;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                GlobalFree(handle);
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
            GlobalUnlock(handle);
            if SetClipboardData(format, handle).is_null() {
                GlobalFree(handle);
                return false;
            }
            true
        }
    }
    /// Excel for Windows puts its embedded worksheet ("Embed Source") as memory: a compound file with the workbook's
    /// `Package` stream, as on the Mac (tasks/doc/excel-native-clipboard-investigation.md, 2026-11-08).
    pub fn read_embed_source() -> Option<Vec<u8>> {
        unsafe { read_memory(named_format("Embed Source")) }
    }
    /// Not put: Excel for Windows does not paste an embedded object held as memory (it wants a storage, `TYMED_ISTORAGE`,
    /// which `SetClipboardData` cannot hold); the cells go as an XML Spreadsheet ([`write_xml_spreadsheet`]) instead.
    pub fn write_embed_source(_: &[u8]) -> bool {
        false
    }
    /// Add "XML Spreadsheet" (SpreadsheetML 2003), which Excel for Windows pastes with the formulas and formats.
    pub fn write_xml_spreadsheet(xml: &[u8]) -> bool {
        // With the terminating NUL Excel's own copy has (the memory is not zeroed: a reader of a C string would run on).
        let mut bytes = xml.to_vec();
        bytes.push(0);
        unsafe { write_memory(named_format("XML Spreadsheet"), &bytes) }
    }
    /// The bytes of "HTML Format" (the header with offsets, then the HTML).
    pub fn read_html() -> Option<Vec<u8>> {
        unsafe { read_memory(html_format()) }
    }
    /// Add "HTML Format" (`bytes`: the header and the HTML) beside the text already on the clipboard.
    pub fn write_html(bytes: &[u8]) -> bool {
        unsafe { write_memory(html_format(), bytes) }
    }
    /// Put the copied cells as one set in one go, as Excel does: the clipboard is opened once, emptied, and the text
    /// (`CF_UNICODETEXT`, with its terminating NUL), "HTML Format" and "XML Spreadsheet" are set before it is closed.
    /// Adding the HTML and the XML in a second, separate opening (after the toolkit wrote the text) left the clipboard
    /// with the text alone (#187: Excel pasted what the text held, with an empty row more).
    pub fn write_cells(text: &str, html: &[u8], xml: Option<&[u8]>) -> bool {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let _close = Close;
            if EmptyClipboard() == 0 {
                return false;
            }
            let put = |format: u32, bytes: &[u8]| -> bool {
                let handle = GlobalAlloc(2, bytes.len());
                if handle.is_null() {
                    return false;
                }
                let ptr = GlobalLock(handle);
                if ptr.is_null() {
                    GlobalFree(handle);
                    return false;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
                GlobalUnlock(handle);
                if SetClipboardData(format, handle).is_null() {
                    GlobalFree(handle);
                    false
                } else {
                    true
                }
            };
            let utf16: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            if !put(13, &utf16) {
                return false;
            }
            put(html_format(), html);
            if let Some(xml) = xml {
                let mut bytes = xml.to_vec();
                bytes.push(0);
                put(named_format("XML Spreadsheet"), &bytes);
            }
            true
        }
    }
    pub fn write(bytes: &[u8], text: Option<&str>) -> bool {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            let _close = Close;
            let put = |format, bytes: &[u8]| -> bool {
                let handle = GlobalAlloc(2, bytes.len());
                if handle.is_null() {
                    return false;
                }
                let ptr = GlobalLock(handle);
                if ptr.is_null() {
                    GlobalFree(handle);
                    return false;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
                GlobalUnlock(handle);
                if SetClipboardData(format, handle).is_null() {
                    GlobalFree(handle);
                    false
                } else {
                    true
                }
            };
            let native = put(format(), bytes);
            native
                && text.is_none_or(|text| {
                    let utf16: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    put(
                        13,
                        std::slice::from_raw_parts(utf16.as_ptr().cast::<u8>(), utf16.len() * 2),
                    )
                })
        }
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    pub fn read() -> Option<Vec<u8>> {
        None
    }
    // limit-ok: the size is that of a block the system clipboard already holds in memory
    pub(crate) fn read_vector_picture() -> Option<(&'static str, Vec<u8>)> {
        None
    }
    pub(crate) fn write_vector(_: &[u8], _: Option<&[u8]>, _: Option<&[u8]>) -> bool {
        false
    }
    pub fn write(_: &[u8], _: Option<&str>) -> bool {
        false
    }
    /// Windows keeps an embedded object in a storage (`TYMED_ISTORAGE`) that `SetClipboardData` cannot hold; Linux and the Web
    /// have no such type: not done there (the HTML table and the text carry the cells).
    pub fn read_embed_source() -> Option<Vec<u8>> {
        None
    }
    pub fn write_embed_source(_: &[u8]) -> bool {
        false
    }
    /// Linux and the Web: not done yet (their clipboards take `text/html` through the toolkit, not here).
    pub fn read_html() -> Option<Vec<u8>> {
        None
    }
    pub fn write_html(_: &[u8]) -> bool {
        false
    }
    pub fn write_xml_spreadsheet(_: &[u8]) -> bool {
        false
    }
}
#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {static SIMULATED:std::cell::RefCell<Option<Option<Vec<u8>>>>=const{std::cell::RefCell::new(None)};}
#[cfg(feature = "scenarios")]
pub fn simulate(bytes: Option<Vec<u8>>) {
    SIMULATED.with(|s| *s.borrow_mut() = Some(bytes));
}
/// Whether a scenario's fake clipboard stands in for the OS's (`simulate`).
pub(crate) fn is_simulated() -> bool {
    #[cfg(feature = "scenarios")]
    {
        SIMULATED.with(|s| s.borrow().is_some())
    }
    #[cfg(not(feature = "scenarios"))]
    {
        false
    }
}
pub fn read() -> Option<Vec<u8>> {
    #[cfg(feature = "scenarios")]
    if let Some(value) = SIMULATED.with(|s| s.borrow().clone()) {
        return value;
    }
    platform::read()
}
pub(crate) fn write(bytes: &[u8], text: Option<&str>) -> bool {
    set_cell_picture(None);
    #[cfg(feature = "scenarios")]
    if SIMULATED.with(|s| s.borrow().is_some()) {
        simulate(Some(bytes.to_vec()));
        return true;
    }
    platform::write(bytes, text)
}

/// Clear any simulated Office shape payload when plain text / cells overwrite the clipboard in scenarios
/// (matching the real OS pasteboard, where writing text clears previous native formats).
pub fn clear_simulated() {
    #[cfg(feature = "scenarios")]
    SIMULATED.with(|s| {
        if s.borrow().is_some() {
            *s.borrow_mut() = Some(None);
        }
    });
}

// The HTML a scenario's fake clipboard holds (`Some(None)`: a clipboard with no HTML), and what a copy wrote.
#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {static SIMULATED_HTML:std::cell::RefCell<Option<Option<String>>>=const{std::cell::RefCell::new(None)};}
#[cfg(feature = "scenarios")]
pub fn simulate_html(html: Option<String>) {
    if html.is_none() {
        set_cell_picture(None);
    }
    SIMULATED_HTML.with(|s| *s.borrow_mut() = Some(html));
}
/// The HTML table of cells on the clipboard (Excel's `public.html` / "HTML Format").
pub fn read_html() -> Option<String> {
    #[cfg(feature = "scenarios")]
    if let Some(value) = SIMULATED_HTML.with(|s| s.borrow().clone()) {
        return value;
    }
    html_of_bytes(&platform::read_html()?)
}
/// Put an HTML table beside the text on the clipboard.
pub fn write_html(html: &str) -> bool {
    #[cfg(feature = "scenarios")]
    if SIMULATED_HTML.with(|s| s.borrow().is_some()) {
        simulate_html(Some(html.to_string()));
        return true;
    }
    #[cfg(windows)]
    return platform::write_html(&cf_html(html));
    #[cfg(not(windows))]
    platform::write_html(html.as_bytes())
}

/// Windows: put the cells' text, HTML table and XML Spreadsheet on the clipboard together, in one opening, with the text as given
/// (`false`: not done, the caller writes them one by one; always `false` off Windows and for a scenario's fake clipboard).
pub fn write_cells(text: &str, html: &str, xml: Option<&str>) -> bool {
    #[cfg(feature = "scenarios")]
    if SIMULATED_HTML.with(|s| s.borrow().is_some()) {
        return false;
    }
    #[cfg(windows)]
    return platform::write_cells(text, &cf_html(html), xml.map(str::as_bytes));
    #[cfg(not(windows))]
    {
        let _ = (text, html, xml);
        false
    }
}

/// Put the cells as an XML Spreadsheet beside the text (Windows: Excel pastes it with formulas and formats; elsewhere nothing).
pub fn write_xml_spreadsheet(xml: &str) -> bool {
    #[cfg(feature = "scenarios")]
    if SIMULATED_HTML.with(|s| s.borrow().is_some()) {
        return true;
    }
    platform::write_xml_spreadsheet(xml.as_bytes())
}

// The embedded worksheet a scenario's fake clipboard holds (`Some(None)`: none), and what a copy wrote.
#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {static SIMULATED_EMBED:std::cell::RefCell<Option<Option<Vec<u8>>>>=const{std::cell::RefCell::new(None)};}
#[cfg(feature = "scenarios")]
pub fn simulate_embed_source(bytes: Option<Vec<u8>>) {
    SIMULATED_EMBED.with(|s| *s.borrow_mut() = Some(bytes));
}
/// The embedded Excel worksheet of cells on the clipboard (a compound file with the workbook in it).
pub fn read_embed_source() -> Option<Vec<u8>> {
    #[cfg(feature = "scenarios")]
    if let Some(value) = SIMULATED_EMBED.with(|s| s.borrow().clone()) {
        return value;
    }
    platform::read_embed_source()
}
/// Put an embedded Excel worksheet beside the text on the clipboard.
pub fn write_embed_source(bytes: &[u8]) -> bool {
    #[cfg(feature = "scenarios")]
    if SIMULATED_EMBED.with(|s| s.borrow().is_some()) {
        simulate_embed_source(Some(bytes.to_vec()));
        return true;
    }
    platform::write_embed_source(bytes)
}

// What a scenario's copy as a picture put on its fake clipboard: the SVG and the PDF beside the picture.
#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {static WRITTEN_VECTOR:std::cell::RefCell<Option<(String,Option<Vec<u8>>)>>=const{std::cell::RefCell::new(None)};}
// The vector picture a scenario's fake clipboard holds for a paste (the formats a real clipboard names `svg` or `pdf`).
#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {static SIMULATED_VECTOR:std::cell::RefCell<Option<(&'static str,Vec<u8>)>>=const{std::cell::RefCell::new(None)};}
#[cfg(feature = "scenarios")]
pub fn simulate_vector(picture: Option<(&'static str, Vec<u8>)>) {
    SIMULATED_VECTOR.with(|s| *s.borrow_mut() = picture);
}
#[cfg(feature = "scenarios")]
pub fn written_vector() -> Option<(String, Option<Vec<u8>>)> {
    WRITTEN_VECTOR.with(|w| w.borrow().clone())
}

/// The SVG of a picture put on the clipboard beside its PNG (a copy as a picture: vector where the receiver reads it), and,
/// where the receiver takes one, its PDF (Office for Mac pastes the PDF of the pasteboard as a vector picture).
pub fn write_svg(svg: &str) -> bool {
    // The PDF only goes where it is taken (macOS).
    #[cfg(all(headless_export, target_os = "macos"))]
    let pdf = crate::svg_pdf::svg_to_pdf(svg);
    #[cfg(not(all(headless_export, target_os = "macos")))]
    let pdf: Option<Vec<u8>> = None;
    // The metafile only goes where it is taken (Windows).
    #[cfg(all(headless_export, windows))]
    let emf = crate::svg_emf::svg_to_emf(svg);
    #[cfg(not(all(headless_export, windows)))]
    let emf: Option<Vec<u8>> = None;
    #[cfg(feature = "scenarios")]
    if SIMULATED.with(|s| s.borrow().is_some()) {
        WRITTEN_VECTOR.with(|w| *w.borrow_mut() = Some((svg.to_string(), pdf)));
        return true;
    }
    platform::write_vector(svg.as_bytes(), pdf.as_deref(), emf.as_deref())
}

/// What the clipboard holds as a picture: the file name (with the extension of its real format) and the bytes.
/// A drawing (SVG, and on Windows an Enhanced Metafile) comes before the bitmap beside it; a bitmap is named by what
/// its bytes are, not by the format the clipboard said (a TIFF from the Mac pasteboard is not a PNG).
pub fn clipboard_picture(item: Option<&ClipboardItem>) -> Option<(String, Vec<u8>)> {
    // Cells copied from a worksheet come with a drawing of them as well as their text: the text is what is pasted.
    let has_text = item.is_some_and(|i| i.text().is_some_and(|t| !t.is_empty()));
    #[cfg(feature = "scenarios")]
    let native = if has_text { None } else if let Some(picture) = SIMULATED_VECTOR.with(|s| s.borrow().clone()) { Some(picture) } else if SIMULATED.with(|s| s.borrow().is_some()) { None } else { platform::read_vector_picture() };
    #[cfg(not(feature = "scenarios"))]
    let native = if has_text { None } else { platform::read_vector_picture() };
    if let Some((ext, bytes)) = native
        && let Some((ext, bytes)) = sniff_picture(&bytes, ext)
    {
        return Some((format!("clipboard.{ext}"), bytes));
    }
    item?.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => {
            let hint = match image.format {
                ImageFormat::Jpeg => "jpg",
                ImageFormat::Gif => "gif",
                ImageFormat::Svg => "svg",
                ImageFormat::Bmp => "bmp",
                ImageFormat::Tiff => "tiff",
                ImageFormat::Webp => "webp",
                _ => "png",
            };
            sniff_picture(&image.bytes, hint).map(|(ext, bytes)| (format!("clipboard.{ext}"), bytes))
        }
        _ => None,
    })
}

/// The extension and bytes of a picture, by what the bytes are. A TIFF is turned into a PNG (documents hold no TIFF
/// that is drawn); a metafile is kept only if it draws something. `hint` is what the source called it, for bytes that
/// show nothing (an SVG without its `<svg` in the first KiB).
pub fn sniff_picture(bytes: &[u8], hint: &'static str) -> Option<(&'static str, Vec<u8>)> {
    let ext = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else if bytes.starts_with(b"BM") {
        "bmp"
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        "tiff"
    } else if bytes.len() >= 44 && bytes[..4] == [1, 0, 0, 0] && bytes[40..44] == *b" EMF" {
        "emf"
    } else if bytes.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) || bytes.starts_with(&[1, 0, 9, 0]) || bytes.starts_with(&[2, 0, 9, 0]) {
        "wmf"
    } else if bytes.starts_with(b"%PDF") {
        "pdf"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && bytes[8..12] == *b"WEBP" {
        "webp"
    } else {
        hint
    };
    match ext {
        "tiff" => tiff_as_png(bytes).map(|png| ("png", png)),
        // A screenshot is a DIB, which documents and the renderers read differently (bit fields, alpha, top-down):
        // it is kept as a PNG of its pixels. A bitmap that is not decoded here stays as it is.
        "bmp" => Some(bmp_as_png(bytes).map_or(("bmp", bytes.to_vec()), |png| ("png", png))),
        // A PDF (what Office for Mac puts on the pasteboard for a drawing) is read into the SVG of its first page; one that shows
        // nothing here is left for the bitmap beside it.
        #[cfg(headless_export)]
        "pdf" => crate::pdf_picture::pdf_to_svg(bytes).map(|svg| ("svg", svg.into_bytes())),
        "emf" | "wmf" => {
            let format = if ext == "emf" { ibis_doc_model::MediaFormat::Emf } else { ibis_doc_model::MediaFormat::Wmf };
            crate::shape_items::validated_picture_size(format, bytes).map(|_| (ext, bytes.to_vec()))
        }
        _ => Some((ext, bytes.to_vec())),
    }
}

/// The PNG of a BMP's pixels (see `dib_picture`).
#[cfg(headless_export)]
pub(crate) fn bmp_as_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let (width, height, rgba) = crate::dib_picture::bmp_to_rgba(bytes)?;
    let pixels = image::RgbaImage::from_raw(width, height, rgba)?;
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(not(headless_export))]
pub(crate) fn bmp_as_png(_: &[u8]) -> Option<Vec<u8>> {
    None
}

#[cfg(headless_export)]
fn tiff_as_png(bytes: &[u8]) -> Option<Vec<u8>> {
    if !ibis_formats::image_limit::bytes_within(bytes) {
        return None;
    }
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Tiff).ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    decoded.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(not(headless_export))]
fn tiff_as_png(_: &[u8]) -> Option<Vec<u8>> {
    None
}

use gpui_kit::*;

/// The PNG of an SVG drawn at `scale` pixels per SVG unit by GPUI's SVG renderer (the drawing of the screen), on a transparent
/// background (what the SVG does not paint stays clear, as in Excel's copy as picture): the bitmap that goes on the clipboard
/// beside the SVG of a copy as a picture.
#[cfg(headless_export)]
pub fn svg_as_png(svg: &str, width: f32, height: f32, scale: f32) -> Option<Image> {
    let scale = scale.min(8192. / width.max(height).max(1.));
    let renderer = SvgRenderer::new(std::sync::Arc::new(()));
    let parsed = renderer.parse_svg(svg.as_bytes()).ok()?;
    let (w, h) = ((width * scale).round().max(1.) as i32, (height * scale).round().max(1.) as i32);
    let raster = renderer.render_parsed(&parsed, SvgSize::ExactSize(gpui_kit::size(DevicePixels(w), DevicePixels(h)))).ok()?;
    let mut pixels = raster.pixels(0)?.to_vec();
    // BGRA with premultiplied alpha to straight RGBA.
    for p in pixels.chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        let un = |v: u8| if a == 0 { 0 } else { ((u32::from(v) * 255 + a / 2) / a).min(255) as u8 };
        let (b, g, r) = (un(p[0]), un(p[1]), un(p[2]));
        p[0] = r;
        p[1] = g;
        p[2] = b;
    }
    let size = raster.size(0);
    let rgba = image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels)?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    rgba.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(Image::from_bytes(ImageFormat::Png, bytes.into_inner()))
}

/// The picture of `shapes` for the clipboard. It is drawn in a headless app of its own, whose start (`app_init`) follows that
/// app's window appearance (light) and so would turn the process-wide appearance of the chrome light under a window that is
/// dark (#200): the appearance is kept as it was. It draws with the text system of `cx` (the window's app): the same fonts, those a
/// document embeds or the user has downloaded included, under the same numbers. With a text system for each copy the next one took the lines
/// shaped for the last from the cache (a panic, or the letters of another font), and every copy loaded the fonts anew.
#[cfg(headless_export)]
pub fn image_fallback(
    presentation: &ibis_doc_model::Presentation,
    shapes: &[ibis_doc_model::Shape],
    cx: &App,
) -> Option<Image> {
    let text_system = cx.text_system().platform_text_system().clone();
    crate::palette::keep_appearance(|| draw_image_fallback(presentation, shapes, text_system))
}

#[cfg(headless_export)]
fn draw_image_fallback(
    presentation: &ibis_doc_model::Presentation,
    shapes: &[ibis_doc_model::Shape],
    text_system: std::sync::Arc<dyn PlatformTextSystem>,
) -> Option<Image> {
    use crate::render::shape_view::{Resources, shape_element};
    use std::{rc::Rc, sync::Arc};
    struct Drawing {
        shapes: Vec<ibis_doc_model::Shape>,
        resources: Rc<Resources>,
        scale: f32,
        background: Hsla,
    }
    impl Render for Drawing {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().relative().size_full().bg(self.background).children(
                self.shapes
                    .iter()
                    .map(|s| shape_element(s, s.frame, self.scale, &self.resources, None)),
            )
        }
    }
    let mut shapes = shapes.to_vec();
    let bounds = ibis_formats::shape_clipboard::drawing_bounds(&shapes)?;
    let (x, y, w, h) = (bounds.x, bounds.y, bounds.width, bounds.height);
    for shape in &mut shapes {
        shape.frame.x -= x;
        shape.frame.y -= y;
    }
    // 96 dpi in the model, 2x for an image fallback on high-density displays.
    let scale = (2.0f32 / 9525.).min(8192. / w.max(h) as f32);
    let mut app = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(crate::icons::Assets::new("")),
        crate::headless::headless_renderer,
    );
    app.allow_parking();
    app.update(crate::app_hooks::app_init);
    let resources = Rc::new(app.update(|cx| Resources::new(presentation, cx)));
    let _drawing = crate::render::drawn_once::begin();
    resources.preload.wait_every_picture();
    let window = app
        .open_window(
            size(px(w as f32 * scale), px(h as f32 * scale)),
            move |_, cx| {
                cx.new(|_| Drawing {
                    shapes,
                    resources,
                    scale,
                    background: white(),
                })
            },
        )
        .ok()?;
    // The drawing has no background of its own: what the shapes do not cover, and the transparent parts of a picture, are transparent for the
    // programs it is pasted into (as Office puts it: GitHub issue #493). The renderers draw on an opaque target, so it is drawn on white and on
    // black, and each pixel's alpha and colour come from the two (`over_white_and_black`).
    let mut capture = |background: Hsla| -> Option<image::RgbaImage> {
        app.update_window(window.into(), |view, _, cx| {
            if let Ok(view) = view.downcast::<Drawing>() {
                view.update(cx, |d, cx| {
                    d.background = background;
                    cx.notify();
                });
            }
        })
        .ok()?;
        for _ in 0..3 {
            app.run_until_parked();
            app.update_window(window.into(), |_, window, _| window.refresh())
                .ok()?;
        }
        app.capture_screenshot(window.into()).ok()
    };
    let on_white = capture(white())?;
    let on_black = capture(black())?;
    let rgba = over_white_and_black(&on_white, &on_black)?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    rgba.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(Image::from_bytes(ImageFormat::Png, bytes.into_inner()))
}
/// The picture with its transparency from the same drawing on white (`white`) and on black (`black`): a pixel of colour `c` and alpha `a` is
/// `c * a + 255 * (1 - a)` on white and `c * a` on black, so `a = 1 - (white - black) / 255` and `c = black / a` (each channel; the alpha is the
/// mean of the three). `None` when the two are not the same size.
#[cfg(not(target_family = "wasm"))]
pub fn over_white_and_black(white: &image::RgbaImage, black: &image::RgbaImage) -> Option<image::RgbaImage> {
    if white.dimensions() != black.dimensions() {
        return None;
    }
    let mut out = image::RgbaImage::new(white.width(), white.height());
    for ((o, w), b) in out.pixels_mut().zip(white.pixels()).zip(black.pixels()) {
        let gap: i32 = (0..3).map(|i| i32::from(w[i]) - i32::from(b[i])).sum();
        let alpha = (255 - (gap + 1) / 3).clamp(0, 255) as u32;
        *o = if alpha == 0 {
            image::Rgba([0, 0, 0, 0])
        } else {
            let colour = |v: u8| ((u32::from(v) * 255 + alpha / 2) / alpha).min(255) as u8;
            image::Rgba([colour(b[0]), colour(b[1]), colour(b[2]), alpha as u8])
        };
    }
    Some(out)
}

// Opt-in OS integration check; the caller saves/restores the user's pasteboard.
#[cfg(all(target_os = "macos", feature = "scenarios"))]
pub fn verify_system_formats(image: &Image, native: &[u8]) {
    let system = gpui_kit::platform::current_platform(false); // text-system-ok: only its pasteboard is used (a test on macOS)
    system.write_to_clipboard(ClipboardItem::new_image(image));
    assert!(platform::write(native, Some("Office vector text")));
    for kind in [
        "public.png",
        "public.utf8-plain-text",
        "com.microsoft.Art--GVML-ClipFormat",
    ] {
        assert!(
            platform::has_data(kind),
            "missing pasteboard format: {kind}"
        );
    }
    assert_eq!(platform::read().as_deref(), Some(native));
}

/// The bytes of Windows' "HTML Format" around `html` (`Version:0.9` and the byte offsets of the fragment).
pub fn cf_html(html: &str) -> Vec<u8> {
    const HEAD: &str = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let start_html = HEAD.len();
    let mut body = html.to_string();
    // The fragment is what lies between the markers Excel's HTML carries.
    let (frag_start, frag_end) = match (body.find("<!--StartFragment-->"), body.find("<!--EndFragment-->")) {
        (Some(s), Some(e)) => (s + "<!--StartFragment-->".len(), e),
        _ => {
            body = format!("<html><body><!--StartFragment-->{body}<!--EndFragment--></body></html>");
            let s = body.find("<!--StartFragment-->").unwrap_or(0) + "<!--StartFragment-->".len();
            (s, body.find("<!--EndFragment-->").unwrap_or(body.len()))
        }
    };
    let head = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        start_html,
        start_html + body.len(),
        start_html + frag_start,
        start_html + frag_end
    );
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body.as_bytes());
    bytes.push(0);
    bytes
}

/// The HTML in the bytes of "HTML Format" (or of any other HTML clipboard format: UTF-8, or UTF-16 with a byte order mark).
pub fn html_of_bytes(bytes: &[u8]) -> Option<String> {
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)).into_owned()
    };
    let text = text.trim_end_matches('\0');
    // "HTML Format": the offsets are byte offsets in the original bytes.
    if text.starts_with("Version:") {
        let number = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)).and_then(|n| n.trim().parse::<usize>().ok());
        let (start, end) = (number("StartHTML:")?, number("EndHTML:")?);
        let raw = text.as_bytes();
        let end = end.min(raw.len());
        if start < end {
            return Some(String::from_utf8_lossy(&raw[start..end]).into_owned());
        }
    }
    Some(text.to_string())
}

/// Picture snapshot of spreadsheet cells copied on the spreadsheet screen, held alongside the clipboard's plain text
/// so the presentation screen can paste the copied cells as a non-editable picture (#480) even after the workbook closes.
#[derive(Clone, Debug)]
pub struct CopiedCellPicture {
    pub text: String,
    pub data: Vec<u8>,
    pub format: ibis_doc_model::MediaFormat,
    pub width_emu: i64,
    pub height_emu: i64,
}

ibis_tls::thread_local! {
    static CELL_PICTURE: std::cell::RefCell<Option<CopiedCellPicture>> = const { std::cell::RefCell::new(None) };
}

/// Compare two clipboard strings ignoring `\r` vs `\n` line-ending normalization.
fn normalized_clipboard_text_eq(a: &str, b: &str) -> bool {
    a.bytes().filter(|&b| b != b'\r').eq(b.bytes().filter(|&b| b != b'\r'))
}

/// Store or clear the picture snapshot for the cells most recently copied on the spreadsheet screen.
pub fn set_cell_picture(picture: Option<CopiedCellPicture>) {
    CELL_PICTURE.with(|cell| *cell.borrow_mut() = picture);
}

/// Whether a copied-cells picture snapshot is currently held.
pub fn has_cell_picture() -> bool {
    CELL_PICTURE.with(|cell| cell.borrow().is_some())
}

/// Clear the stored cell picture snapshot if the current clipboard text no longer matches what was copied.
pub fn sync_cell_picture_clipboard(clipboard_text: Option<&str>) {
    CELL_PICTURE.with(|cell| {
        let stale = cell
            .borrow()
            .as_ref()
            .is_some_and(|pic| clipboard_text.is_none_or(|t| !normalized_clipboard_text_eq(&pic.text, t)));
        if stale {
            *cell.borrow_mut() = None;
        }
    });
}

/// Return the stored cell picture snapshot if the current clipboard text matches what was copied; clear it otherwise.
pub fn cell_picture_for_text(clipboard_text: Option<&str>) -> Option<CopiedCellPicture> {
    sync_cell_picture_clipboard(clipboard_text);
    CELL_PICTURE.with(|cell| cell.borrow().clone())
}
