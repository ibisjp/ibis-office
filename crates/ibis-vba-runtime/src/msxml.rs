// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Hardened pure-Rust `MSXML2.DOMDocument.6.0` and `MSXML2.MXNamespaceManager.6.0` implementation
//! inside `ibis_vba.dll` (GitHub issue #252 T23 / R14).
//!
//! Security contract (fail-closed, zero network, zero file access):
//! - `LoadXML(xml)` parses XML up to `MAX_XML_CHARS` UTF-16 code units and unconditionally rejects
//!   `<!DOCTYPE` and `<!ENTITY` declarations (XXE / billion-laughs prevention).
//! - `Load` (file/URL) and `Save` are unconditionally blocked (Error 70 / Permission denied).
//! - `async`, `resolveExternals`, and `validateOnParse` are permanently `False`; setting any of
//!   them to `True` fails with Error 70.
//! - `SelectNodes` and `SelectSingleNode` support XPath element paths (`/root/item`, `//item`,
//!   `[@attr='val']`, `[text()='val']`, `[1]`, namespace prefixes via `SelectionNamespaces`).

use std::collections::BTreeMap;

use ibis_vba::{HostError, ObjectHandle, Value};

const MSXML_DOC_BASE: u64 = (1 << 58) | (1 << 53);
const MSXML_NODE_BASE: u64 = MSXML_DOC_BASE | (1 << 32);
const MSXML_LIST_BASE: u64 = MSXML_DOC_BASE | (1 << 33);
const MSXML_PARSE_ERR_BASE: u64 = MSXML_DOC_BASE | (1 << 34);
const MSXML_NSMGR_BASE: u64 = MSXML_DOC_BASE | (1 << 35);

const MAX_XML_CHARS: usize = 4_000_000;
const MAX_XML_DEPTH: usize = 128;
const MAX_XML_NODES: usize = 65_536;
const MAX_MSXML_OBJECTS: usize = 4096;

#[derive(Clone, Debug)]
struct XmlNode {
    tag: String,
    prefix: Option<String>,
    local_name: String,
    attrs: BTreeMap<String, String>,
    text: String,
    children: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
struct XmlDocState {
    nodes: Vec<XmlNode>,
    root: Option<usize>,
    namespaces: BTreeMap<String, String>,
    parse_error_code: i32,
    parse_error_reason: String,
    raw_xml: String,
}

#[derive(Clone, Debug)]
struct NodeRef {
    doc_idx: usize,
    node_idx: usize,
}

#[derive(Clone, Debug)]
struct NodeListRef {
    doc_idx: usize,
    nodes: Vec<usize>,
    iter_pos: usize,
}

#[derive(Clone, Debug, Default)]
struct NamespaceManagerState {
    namespaces: BTreeMap<String, String>,
}

#[derive(Default)]
pub(crate) struct MsxmlObjects {
    docs: Vec<XmlDocState>,
    node_refs: Vec<NodeRef>,
    node_lists: Vec<NodeListRef>,
    ns_managers: Vec<NamespaceManagerState>,
}

impl MsxmlObjects {
    pub(crate) fn create_dom_document(&mut self) -> Result<Value, HostError> {
        if self.docs.len() >= MAX_MSXML_OBJECTS {
            return Err(HostError::new(28, "MSXML DOMDocument limit exceeded"));
        }
        let h = ObjectHandle(MSXML_DOC_BASE + self.docs.len() as u64);
        self.docs.push(XmlDocState::default());
        Ok(Value::Object(h))
    }

    pub(crate) fn create_namespace_manager(&mut self) -> Result<Value, HostError> {
        if self.ns_managers.len() >= MAX_MSXML_OBJECTS {
            return Err(HostError::new(28, "MXNamespaceManager limit exceeded"));
        }
        let h = ObjectHandle(MSXML_NSMGR_BASE + self.ns_managers.len() as u64);
        self.ns_managers.push(NamespaceManagerState::default());
        Ok(Value::Object(h))
    }

    pub(crate) fn object_type(&self, handle: ObjectHandle) -> Option<&'static str> {
        if self.doc_index(handle).is_some() {
            return Some("DOMDocument60");
        }
        if self.node_ref_index(handle).is_some() {
            return Some("IXMLDOMElement");
        }
        if self.node_list_index(handle).is_some() {
            return Some("IXMLDOMNodeList");
        }
        if self.parse_err_index(handle).is_some() {
            return Some("IXMLDOMParseError");
        }
        if self.nsmgr_index(handle).is_some() {
            return Some("MXNamespaceManager");
        }
        None
    }

    fn doc_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(MSXML_DOC_BASE)?).ok()?;
        (i < self.docs.len()).then_some(i)
    }

    fn node_ref_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(MSXML_NODE_BASE)?).ok()?;
        (i < self.node_refs.len()).then_some(i)
    }

    fn node_list_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(MSXML_LIST_BASE)?).ok()?;
        (i < self.node_lists.len()).then_some(i)
    }

    fn parse_err_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(MSXML_PARSE_ERR_BASE)?).ok()?;
        (i < self.docs.len()).then_some(i)
    }

    fn nsmgr_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(MSXML_NSMGR_BASE)?).ok()?;
        (i < self.ns_managers.len()).then_some(i)
    }

    fn alloc_node_ref(&mut self, doc_idx: usize, node_idx: usize) -> Result<Value, HostError> {
        if self.node_refs.len() >= MAX_MSXML_OBJECTS {
            return Err(HostError::new(28, "MSXML node reference limit exceeded"));
        }
        let h = ObjectHandle(MSXML_NODE_BASE + self.node_refs.len() as u64);
        self.node_refs.push(NodeRef { doc_idx, node_idx });
        Ok(Value::Object(h))
    }

    fn alloc_node_list(&mut self, doc_idx: usize, nodes: Vec<usize>) -> Result<Value, HostError> {
        if self.node_lists.len() >= MAX_MSXML_OBJECTS {
            return Err(HostError::new(28, "MSXML node list limit exceeded"));
        }
        let h = ObjectHandle(MSXML_LIST_BASE + self.node_lists.len() as u64);
        self.node_lists.push(NodeListRef { doc_idx, nodes, iter_pos: 0 });
        Ok(Value::Object(h))
    }

    pub(crate) fn member(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        if let Some(doc_idx) = self.doc_index(handle) {
            return self.doc_member(doc_idx, name, args);
        }
        if let Some(nr_idx) = self.node_ref_index(handle) {
            let nr = self.node_refs[nr_idx].clone();
            return self.node_member(nr.doc_idx, nr.node_idx, name, args);
        }
        if let Some(nl_idx) = self.node_list_index(handle) {
            return self.node_list_member(nl_idx, name, args);
        }
        if let Some(doc_idx) = self.parse_err_index(handle) {
            return Ok(match name {
                "errorcode" => Some(Value::Long(self.docs[doc_idx].parse_error_code)),
                "reason" => Some(Value::Text(self.docs[doc_idx].parse_error_reason.clone())),
                _ => None,
            });
        }
        if let Some(ns_idx) = self.nsmgr_index(handle) {
            return self.nsmgr_member(ns_idx, name, args);
        }
        Ok(None)
    }

    pub(crate) fn set_member(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        value: Value,
    ) -> Result<bool, HostError> {
        if let Some(doc_idx) = self.doc_index(handle) {
            match name {
                "async" | "resolveexternals" | "validateonparse" => {
                    if is_truthy(&value) {
                        return Err(HostError::new(
                            70,
                            format!(
                                "Permission denied: MSXML2.DOMDocument.{name} cannot be set to True"
                            ),
                        ));
                    }
                    return Ok(true);
                }
                "preservewhitespace" => return Ok(true),
                _ => {
                    let _ = doc_idx;
                }
            }
        }
        Ok(false)
    }

    pub(crate) fn iterate(&self, handle: ObjectHandle) -> Result<Option<Vec<Value>>, HostError> {
        let Some(nl_idx) = self.node_list_index(handle) else {
            return Ok(None);
        };
        let list = &self.node_lists[nl_idx];
        let mut out = Vec::with_capacity(list.nodes.len().min(MAX_XML_NODES));
        for &node_idx in list.nodes.iter().take(MAX_XML_NODES) {
            // Return synthetic node text or handle; VBA For Each over node lists uses indexed Item.
            out.push(Value::Text(node_full_text(&self.docs[list.doc_idx], node_idx)));
        }
        Ok(Some(out))
    }

    fn doc_member(
        &mut self,
        doc_idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "load" => Err(HostError::new(
                70,
                "Permission denied: MSXML2.DOMDocument.Load (file/URL) is blocked for security",
            )),
            "save" => Err(HostError::new(
                70,
                "Permission denied: MSXML2.DOMDocument.Save is blocked for security",
            )),
            "async" | "resolveexternals" | "validateonparse" => Ok(Some(Value::Boolean(false))),
            "setproperty" => {
                let prop = args.first().map(Value::text).unwrap_or_default();
                let truthy = args.get(1).is_some_and(is_truthy);
                if prop.eq_ignore_ascii_case("ProhibitDTD") && !truthy {
                    return Err(HostError::new(
                        70,
                        "Permission denied: MSXML2 ProhibitDTD cannot be disabled",
                    ));
                }
                if (prop.eq_ignore_ascii_case("AllowDocumentFunction")
                    || prop.eq_ignore_ascii_case("AllowXsltScript")
                    || prop.eq_ignore_ascii_case("ResolveExternals"))
                    && truthy
                {
                    return Err(HostError::new(
                        70,
                        format!("Permission denied: MSXML2 {prop} cannot be enabled"),
                    ));
                }
                if prop.eq_ignore_ascii_case("SelectionNamespaces") {
                    let val = args.get(1).map(Value::text).unwrap_or_default();
                    parse_selection_namespaces(&val, &mut self.docs[doc_idx].namespaces);
                }
                Ok(Some(Value::Empty))
            }
            "loadxml" => {
                let xml = args.first().map(Value::text).unwrap_or_default();
                let utf16_len = xml.encode_utf16().count();
                if utf16_len > MAX_XML_CHARS {
                    self.docs[doc_idx].parse_error_code = -1;
                    self.docs[doc_idx].parse_error_reason = "XML exceeds maximum allowed length".to_owned();
                    return Err(HostError::new(7, "XML exceeds maximum allowed length"));
                }
                if contains_forbidden_dtd(&xml) {
                    self.docs[doc_idx].nodes.clear();
                    self.docs[doc_idx].root = None;
                    self.docs[doc_idx].parse_error_code = -1072897486;
                    self.docs[doc_idx].parse_error_reason =
                        "DTD and external ENTITY declarations are prohibited (XXE protection)".to_owned();
                    return Err(HostError::new(
                        70,
                        "Permission denied: DTD/ENTITY declarations are prohibited in MSXML2.LoadXML",
                    ));
                }
                match parse_xml_document(&xml) {
                    Ok((nodes, root, decl_ns)) => {
                        let doc = &mut self.docs[doc_idx];
                        doc.nodes = nodes;
                        doc.root = Some(root);
                        for (k, v) in decl_ns {
                            doc.namespaces.entry(k).or_insert(v);
                        }
                        doc.parse_error_code = 0;
                        doc.parse_error_reason.clear();
                        doc.raw_xml = xml;
                        Ok(Some(Value::Boolean(true)))
                    }
                    Err(reason) => {
                        let doc = &mut self.docs[doc_idx];
                        doc.nodes.clear();
                        doc.root = None;
                        doc.parse_error_code = -1;
                        doc.parse_error_reason = reason;
                        Ok(Some(Value::Boolean(false)))
                    }
                }
            }
            "parseerror" => Ok(Some(Value::Object(ObjectHandle(
                MSXML_PARSE_ERR_BASE + doc_idx as u64,
            )))),
            "documentelement" => {
                if let Some(root) = self.docs[doc_idx].root {
                    Ok(Some(self.alloc_node_ref(doc_idx, root)?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            "xml" => Ok(Some(Value::Text(self.docs[doc_idx].raw_xml.clone()))),
            "text" => {
                let txt = self.docs[doc_idx]
                    .root
                    .map(|r| node_full_text(&self.docs[doc_idx], r))
                    .unwrap_or_default();
                Ok(Some(Value::Text(txt)))
            }
            "selectnodes" => {
                let expr = args.first().map(Value::text).unwrap_or_default();
                let hits = eval_xpath(&self.docs[doc_idx], self.docs[doc_idx].root, &expr);
                Ok(Some(self.alloc_node_list(doc_idx, hits)?))
            }
            "selectsinglenode" => {
                let expr = args.first().map(Value::text).unwrap_or_default();
                let hits = eval_xpath(&self.docs[doc_idx], self.docs[doc_idx].root, &expr);
                if let Some(&first) = hits.first() {
                    Ok(Some(self.alloc_node_ref(doc_idx, first)?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            _ => Ok(None),
        }
    }

    fn node_member(
        &mut self,
        doc_idx: usize,
        node_idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "nodename" | "tagname" => Ok(Some(Value::Text(self.docs[doc_idx].nodes[node_idx].tag.clone()))),
            "basename" => Ok(Some(Value::Text(self.docs[doc_idx].nodes[node_idx].local_name.clone()))),
            "text" => Ok(Some(Value::Text(node_full_text(&self.docs[doc_idx], node_idx)))),
            "getattribute" => {
                let attr = args.first().map(Value::text).unwrap_or_default();
                let val = self.docs[doc_idx].nodes[node_idx]
                    .attrs
                    .get(&attr)
                    .cloned()
                    .map(Value::Text)
                    .unwrap_or(Value::Null);
                Ok(Some(val))
            }
            "selectnodes" => {
                let expr = args.first().map(Value::text).unwrap_or_default();
                let hits = eval_xpath(&self.docs[doc_idx], Some(node_idx), &expr);
                Ok(Some(self.alloc_node_list(doc_idx, hits)?))
            }
            "selectsinglenode" => {
                let expr = args.first().map(Value::text).unwrap_or_default();
                let hits = eval_xpath(&self.docs[doc_idx], Some(node_idx), &expr);
                if let Some(&first) = hits.first() {
                    Ok(Some(self.alloc_node_ref(doc_idx, first)?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            "childnodes" => {
                let children = self.docs[doc_idx].nodes[node_idx].children.clone();
                Ok(Some(self.alloc_node_list(doc_idx, children)?))
            }
            _ => Ok(None),
        }
    }

    fn node_list_member(
        &mut self,
        nl_idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "length" | "count" => Ok(Some(Value::Long(self.node_lists[nl_idx].nodes.len() as i32))),
            "item" | "" => {
                let idx = args
                    .first()
                    .and_then(|v| match v {
                        Value::Integer(n) => Some(*n as isize),
                        Value::Long(n) => Some(*n as isize),
                        Value::Double(n) => Some(*n as isize),
                        _ => None,
                    })
                    .unwrap_or(0);
                if idx < 0 {
                    return Ok(Some(Value::Nothing));
                }
                let doc_idx = self.node_lists[nl_idx].doc_idx;
                let node_opt = self.node_lists[nl_idx].nodes.get(idx as usize).copied();
                if let Some(node_idx) = node_opt {
                    Ok(Some(self.alloc_node_ref(doc_idx, node_idx)?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            "nextnode" => {
                let doc_idx = self.node_lists[nl_idx].doc_idx;
                let pos = self.node_lists[nl_idx].iter_pos;
                if let Some(&node_idx) = self.node_lists[nl_idx].nodes.get(pos) {
                    self.node_lists[nl_idx].iter_pos += 1;
                    Ok(Some(self.alloc_node_ref(doc_idx, node_idx)?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            "reset" => {
                self.node_lists[nl_idx].iter_pos = 0;
                Ok(Some(Value::Empty))
            }
            _ => Ok(None),
        }
    }

    fn nsmgr_member(
        &mut self,
        ns_idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "declareprefix" => {
                let prefix = args.first().map(Value::text).unwrap_or_default();
                let uri = args.get(1).map(Value::text).unwrap_or_default();
                self.ns_managers[ns_idx].namespaces.insert(prefix, uri);
                Ok(Some(Value::Empty))
            }
            "geturi" => {
                let prefix = args.first().map(Value::text).unwrap_or_default();
                let val = self.ns_managers[ns_idx]
                    .namespaces
                    .get(&prefix)
                    .cloned()
                    .map(Value::Text)
                    .unwrap_or(Value::Null);
                Ok(Some(val))
            }
            "reset" => {
                self.ns_managers[ns_idx].namespaces.clear();
                Ok(Some(Value::Empty))
            }
            _ => Ok(None),
        }
    }
}

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Boolean(b) => *b,
        Value::Integer(n) => *n != 0,
        Value::Long(n) => *n != 0,
        Value::Double(n) => *n != 0.0,
        Value::Text(s) => s.eq_ignore_ascii_case("true") || s == "-1" || s == "1",
        _ => false,
    }
}

fn contains_forbidden_dtd(xml: &str) -> bool {
    let lower = xml.to_ascii_lowercase();
    lower.contains("<!doctype") || lower.contains("<!entity")
}

fn parse_selection_namespaces(raw: &str, out: &mut BTreeMap<String, String>) {
    let mut rest = raw;
    while let Some(pos) = rest.find("xmlns:") {
        rest = &rest[pos + 6..];
        let Some(eq) = rest.find('=') else { break };
        let prefix = rest[..eq].trim().to_owned();
        rest = rest[eq + 1..].trim_start();
        let quote = rest.as_bytes().first().copied();
        if matches!(quote, Some(b'\'' | b'"')) {
            let q = quote.unwrap() as char;
            rest = &rest[1..];
            if let Some(end) = rest.find(q) {
                let uri = rest[..end].to_owned();
                out.insert(prefix, uri);
                rest = &rest[end + 1..];
            } else {
                break;
            }
        }
    }
}

type ParsedXmlDoc = (Vec<XmlNode>, usize, BTreeMap<String, String>);

fn parse_xml_document(xml: &str) -> Result<ParsedXmlDoc, String> {
    let bytes = xml.as_bytes();
    let mut i = 0usize;
    let mut nodes: Vec<XmlNode> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut root: Option<usize> = None;
    let mut namespaces: BTreeMap<String, String> = BTreeMap::new();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if xml[i..].starts_with("<!--") {
                let Some(end) = xml[i + 4..].find("-->") else {
                    return Err("unterminated XML comment".to_owned());
                };
                i += 4 + end + 3;
                continue;
            }
            if xml[i..].starts_with("<?") {
                let Some(end) = xml[i + 2..].find("?>") else {
                    return Err("unterminated XML processing instruction".to_owned());
                };
                i += 2 + end + 2;
                continue;
            }
            if xml[i..].starts_with("<![CDATA[") {
                let Some(end) = xml[i + 9..].find("]]>") else {
                    return Err("unterminated CDATA section".to_owned());
                };
                if let Some(&parent) = stack.last() {
                    nodes[parent].text.push_str(&xml[i + 9..i + 9 + end]);
                }
                i += 9 + end + 3;
                continue;
            }
            if xml[i..].starts_with("</") {
                let Some(gt) = xml[i + 2..].find('>') else {
                    return Err("unterminated closing tag".to_owned());
                };
                let close_tag = xml[i + 2..i + 2 + gt].trim();
                let Some(top) = stack.pop() else {
                    return Err(format!("unexpected closing tag </{close_tag}>"));
                };
                if nodes[top].tag != close_tag {
                    return Err(format!(
                        "mismatched closing tag </{close_tag}> for <{}>",
                        nodes[top].tag
                    ));
                }
                i += 2 + gt + 1;
                continue;
            }
            // Start tag
            let Some(gt) = find_tag_end(xml, i + 1) else {
                return Err("unterminated start tag".to_owned());
            };
            let inside = xml[i + 1..gt].trim();
            let self_closing = inside.ends_with('/');
            let header = inside.strip_suffix('/').unwrap_or(inside).trim();
            let (tag, attrs) = parse_tag_header(header)?;
            if nodes.len() >= MAX_XML_NODES {
                return Err("XML node limit exceeded".to_owned());
            }
            if stack.len() >= MAX_XML_DEPTH {
                return Err("XML nesting depth limit exceeded".to_owned());
            }
            for (k, v) in &attrs {
                if let Some(pref) = k.strip_prefix("xmlns:") {
                    namespaces.insert(pref.to_owned(), v.clone());
                } else if k == "xmlns" {
                    namespaces.insert(String::new(), v.clone());
                }
            }
            let (prefix, local_name) = match tag.split_once(':') {
                Some((p, l)) => (Some(p.to_owned()), l.to_owned()),
                None => (None, tag.clone()),
            };
            let idx = nodes.len();
            nodes.push(XmlNode {
                tag,
                prefix,
                local_name,
                attrs,
                text: String::new(),
                children: Vec::new(),
            });
            if let Some(&parent) = stack.last() {
                nodes[parent].children.push(idx);
            } else if root.is_none() {
                root = Some(idx);
            } else {
                return Err("multiple XML root elements".to_owned());
            }
            if !self_closing {
                stack.push(idx);
            }
            i = gt + 1;
        } else {
            let next_lt = xml[i..].find('<').map_or(bytes.len(), |off| i + off);
            let chunk = unescape_xml_entities(&xml[i..next_lt]);
            if let Some(&parent) = stack.last() {
                nodes[parent].text.push_str(&chunk);
            }
            i = next_lt;
        }
    }

    if !stack.is_empty() {
        return Err("unclosed XML element".to_owned());
    }
    let Some(root_idx) = root else {
        return Err("empty XML document".to_owned());
    };
    Ok((nodes, root_idx, namespaces))
}

fn find_tag_end(xml: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (off, &b) in xml.as_bytes()[start..].iter().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(start + off);
        }
    }
    None
}

fn parse_tag_header(header: &str) -> Result<(String, BTreeMap<String, String>), String> {
    let mut iter = header.char_indices().peekable();
    let tag_end = header
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(header.len());
    let tag = header[..tag_end].to_owned();
    if tag.is_empty() {
        return Err("empty XML tag name".to_owned());
    }
    let mut rest = header[tag_end..].trim();
    let mut attrs = BTreeMap::new();
    let _ = iter.next();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim().to_owned();
        rest = rest[eq + 1..].trim_start();
        let Some(q) = rest.chars().next().filter(|&c| c == '"' || c == '\'') else {
            return Err(format!("unquoted XML attribute `{key}`"));
        };
        rest = &rest[1..];
        let Some(end) = rest.find(q) else {
            return Err(format!("unterminated XML attribute `{key}`"));
        };
        let val = unescape_xml_entities(&rest[..end]);
        attrs.insert(key, val);
        rest = rest[end + 1..].trim_start();
    }
    Ok((tag, attrs))
}

fn unescape_xml_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn node_full_text(doc: &XmlDocState, idx: usize) -> String {
    fn collect(doc: &XmlDocState, idx: usize, depth: usize, out: &mut String) {
        if depth >= MAX_XML_DEPTH {
            return;
        }
        let node = &doc.nodes[idx];
        out.push_str(&node.text);
        for &child in &node.children {
            collect(doc, child, depth + 1, out);
        }
    }
    let mut out = String::new();
    collect(doc, idx, 0, &mut out);
    out
}

fn eval_xpath(doc: &XmlDocState, context: Option<usize>, expr: &str) -> Vec<usize> {
    let Some(root) = doc.root else {
        return Vec::new();
    };
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let (mut current, rest) = if let Some(after) = trimmed.strip_prefix("//") {
        let mut all = Vec::new();
        collect_descendants_including_self(doc, root, 0, &mut all);
        // Handle first step against all descendants directly.
        let (steps, _) = split_xpath_steps(after);
        if let Some((first, tail)) = steps.split_first() {
            let mut matched = apply_step_direct(doc, &all, first);
            for step in tail {
                matched = apply_step_children(doc, &matched, step);
            }
            return matched;
        }
        return Vec::new();
    } else if let Some(after) = trimmed.strip_prefix('/') {
        let (steps, _) = split_xpath_steps(after);
        if let Some((first, tail)) = steps.split_first() {
            let mut matched = apply_step_direct(doc, &[root], first);
            for step in tail {
                matched = apply_step_children(doc, &matched, step);
            }
            return matched;
        }
        return Vec::new();
    } else {
        (context.map_or_else(Vec::new, |c| vec![c]), trimmed)
    };

    let (steps, _) = split_xpath_steps(rest);
    for step in steps {
        current = apply_step_children(doc, &current, &step);
    }
    current
}

fn collect_descendants_including_self(
    doc: &XmlDocState,
    idx: usize,
    depth: usize,
    out: &mut Vec<usize>,
) {
    if depth >= MAX_XML_DEPTH || out.len() >= MAX_XML_NODES {
        return;
    }
    out.push(idx);
    for &child in &doc.nodes[idx].children {
        collect_descendants_including_self(doc, child, depth + 1, out);
    }
}

fn split_xpath_steps(path: &str) -> (Vec<String>, ()) {
    let mut steps = Vec::new();
    let mut start = 0usize;
    let mut bracket_depth = 0usize;
    let mut quote: Option<u8> = None;
    let bytes = path.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'/' if bracket_depth == 0 => {
                if i > start {
                    steps.push(path[start..i].to_owned());
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < path.len() {
        steps.push(path[start..].to_owned());
    }
    (steps, ())
}

fn apply_step_children(doc: &XmlDocState, parents: &[usize], step: &str) -> Vec<usize> {
    let mut candidates = Vec::new();
    for &p in parents {
        candidates.extend_from_slice(&doc.nodes[p].children);
    }
    apply_step_direct(doc, &candidates, step)
}

fn apply_step_direct(doc: &XmlDocState, candidates: &[usize], step: &str) -> Vec<usize> {
    let (name_part, pred_part) = match step.find('[') {
        Some(idx) => (step[..idx].trim(), step[idx + 1..].strip_suffix(']').map(str::trim)),
        None => (step.trim(), None),
    };

    let mut matched: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&idx| node_matches_name(doc, idx, name_part))
        .collect();

    if let Some(pred) = pred_part {
        if let Ok(one_based) = pred.parse::<usize>() {
            matched = one_based
                .checked_sub(1)
                .and_then(|i| matched.get(i).copied())
                .into_iter()
                .collect();
        } else if let Some(rest) = pred.strip_prefix('@')
            && let Some((attr, rhs)) = rest.split_once('=')
        {
            let expected = rhs.trim().trim_matches('\'').trim_matches('"');
            let attr_key = attr.trim();
            matched.retain(|&idx| {
                doc.nodes[idx]
                    .attrs
                    .get(attr_key)
                    .is_some_and(|v| v == expected)
            });
        } else if let Some((lhs, rhs)) = pred.split_once('=')
            && lhs.trim().eq_ignore_ascii_case("text()")
        {
            let expected = rhs.trim().trim_matches('\'').trim_matches('"');
            matched.retain(|&idx| node_full_text(doc, idx) == expected);
        }
    }
    matched
}

fn node_matches_name(doc: &XmlDocState, idx: usize, pattern: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    let node = &doc.nodes[idx];
    if node.tag == pattern {
        return true;
    }
    if let Some((pat_pref, pat_local)) = pattern.split_once(':') {
        if node.local_name != pat_local {
            return false;
        }
        // Match either direct prefix equality or namespace URI match.
        if node.prefix.as_deref() == Some(pat_pref) {
            return true;
        }
        if let Some(pat_uri) = doc.namespaces.get(pat_pref) {
            let node_uri = match node.prefix.as_deref() {
                Some(p) => doc.namespaces.get(p),
                None => doc.namespaces.get(""),
            };
            if node_uri == Some(pat_uri) {
                return true;
            }
        }
        false
    } else {
        node.prefix.is_none() && node.local_name == pattern
    }
}
