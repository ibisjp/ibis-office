// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #390 T18: MCP `tools/call` for `pptx_get_slide_image` returns a valid MCP
//! `{ "type": "image", "data": "<base64>", "mimeType": "image/png" }` content block.

use ibis_doc_model::{Document, Presentation, Slide, SlideId};
use ibis_doc_service::{
    Limits, LiveDocument, LiveDocuments, LiveHost, LiveInfo, LivePolicy, RemoteLink, Service, ToolError,
};
use ibis_formats::Kind;
use ibis_mcp::Server;
use serde_json::{Value, json};

/// Minimal valid 1x1 PNG (IHDR + IDAT + IEND).
const TINY_PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D', b'R',
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, b'I', b'D', b'A', b'T', 0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xdd, 0x8d, 0xb0, 0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N',
    b'D', 0xae, 0x42, 0x60, 0x82,
];

struct FakeLiveRenderer {
    doc: Option<Document>,
}

impl LiveDocuments for FakeLiveRenderer {
    fn list(&mut self) -> Vec<LiveInfo> {
        vec![LiveInfo {
            id: "w1".into(),
            name: "deck.pptx".into(),
            path: None,
            kind: Kind::Presentation,
            dirty: false,
            usable: true,
            window: "win1".into(),
            active: true,
        }]
    }
    fn take(&mut self, _id: &str) -> Result<LiveDocument, ToolError> {
        let source = ibis_formats::open(ibis_formats::new_presentation().expect("blank pptx")).expect("open").source;
        Ok(LiveDocument {
            document: self.doc.take().unwrap(),
            source,
            path: None,
            name: "deck.pptx".into(),
            kind: Kind::Presentation,
        })
    }
    fn give_back(&mut self, _id: &str, document: Document, _changed: bool) {
        self.doc = Some(document);
    }
    fn render_slide_png(&mut self, _p: &Presentation, _n: usize, _w: u32) -> Result<Option<Vec<u8>>, ToolError> {
        Ok(Some(TINY_PNG.to_vec()))
    }
}

struct InMemoryRemote {
    host: LiveHost,
    win: FakeLiveRenderer,
}

impl RemoteLink for InMemoryRemote {
    fn call(&mut self, name: &str, args: &Value) -> Result<Value, ToolError> {
        let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
        self.host.call(&mut self.win, policy, name, args)
    }
}

#[test]
fn t18_mcp_tools_call_returns_image_content_block() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.slides.push(Slide::new(SlideId(1)));
    let mut svc = Service::new(&[], false, Limits::default());
    svc.set_remote(Some(Box::new(InMemoryRemote {
        host: LiveHost::new("0.8.12", None),
        win: FakeLiveRenderer { doc: Some(Document::new(pres)) },
    })));
    let mut proto = Server::new(svc);
    let mut send = |req: Value| -> Value {
        let raw = proto.handle(&req.to_string()).expect("json-rpc response");
        serde_json::from_str(&raw).expect("valid json")
    };
    let _ = send(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25" } }));

    // Verify tools/list exposes both tools as read-only.
    let listed = send(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }));
    let tools = listed["result"]["tools"].as_array().unwrap();
    for name in ["pptx_get_slide_layout", "pptx_get_slide_image"] {
        let entry = tools.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(entry["annotations"]["readOnlyHint"], json!(true));
    }

    // Verify pptx_get_slide_layout has no untrusted-content notice (D1 returns_content: false) and no image block.
    let layout_resp = send(json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": { "name": "pptx_get_slide_layout", "arguments": { "document_id": "w1", "slide": 1 } }
    }));
    assert_eq!(layout_resp["result"]["isError"], json!(false));
    assert!(layout_resp["result"].get("_meta").is_none(), "D1: returns_content is false");
    assert_eq!(layout_resp["result"]["content"].as_array().unwrap().len(), 1);
    assert_eq!(layout_resp["result"]["content"][0]["type"], json!("text"));

    // Verify pptx_get_slide_image returns MCP image content block with PNG base64.
    let img_resp = send(json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": { "name": "pptx_get_slide_image", "arguments": { "document_id": "w1", "slide": 1, "width": 640 } }
    }));
    assert_eq!(img_resp["result"]["isError"], json!(false));
    let content = img_resp["result"]["content"].as_array().unwrap();
    let img_block = content.iter().find(|b| b["type"] == "image").expect("MCP image block present");
    assert_eq!(img_block["mimeType"], json!("image/png"));
    let data = img_block["data"].as_str().expect("base64 string");
    assert!(data.starts_with("iVBORw0KGgo"), "base64 starts with PNG signature: {data}");
    assert_eq!(img_resp["result"]["structuredContent"]["width"], json!(1));
    assert_eq!(img_resp["result"]["structuredContent"]["height"], json!(1));
}
