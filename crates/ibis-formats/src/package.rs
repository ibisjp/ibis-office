// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OPC packages: parts and the relationships between them.

use std::collections::HashMap;

use crate::Error;
use crate::zip::Archive;

const REL_TRANSITIONAL_PREFIX: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const REL_STRICT_PREFIX: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";

/// Normalise an OOXML Strict relationship URI (`http://purl.oclc.org/ooxml/officeDocument/relationships/<kind>`)
/// to its Transitional counterpart so all readers share one comparison path (#400).
pub(crate) fn normalize_rel_kind(kind: &str) -> String {
    match kind.strip_prefix(REL_STRICT_PREFIX) {
        Some(rest) => format!("{REL_TRANSITIONAL_PREFIX}{rest}"),
        None => kind.to_string(),
    }
}

/// Whether two OPC relationship types match across OOXML Transitional and Strict URIs (#400).
pub(crate) fn rel_kind_eq(actual: &str, transitional: &str) -> bool {
    if actual == transitional {
        return true;
    }
    match (actual.strip_prefix(REL_STRICT_PREFIX), transitional.strip_prefix(REL_TRANSITIONAL_PREFIX)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// WordprocessingML main namespace (Transitional or Strict, ECMA-376 / ISO 29500, #400).
pub(crate) fn is_word_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        Some(
            "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                | "http://purl.oclc.org/ooxml/wordprocessingml/main"
        )
    )
}

/// Office Document relationships attribute namespace (Transitional or Strict, #400).
pub(crate) fn is_rel_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        Some(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                | "http://purl.oclc.org/ooxml/officeDocument/relationships"
        )
    )
}

/// DrawingML main namespace (Transitional or Strict, #400).
pub(crate) fn is_drawing_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        Some(
            "http://schemas.openxmlformats.org/drawingml/2006/main"
                | "http://purl.oclc.org/ooxml/drawingml/main"
        )
    )
}

/// DrawingML chart namespace (Transitional or Strict, #400).
pub(crate) fn is_chart_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        Some(
            "http://schemas.openxmlformats.org/drawingml/2006/chart"
                | "http://purl.oclc.org/ooxml/drawingml/chart"
        )
    )
}

/// Office Math (OMML) namespace (Transitional or Strict, #400).
pub(crate) fn is_math_ns(ns: Option<&str>) -> bool {
    matches!(
        ns,
        Some(
            "http://schemas.openxmlformats.org/officeDocument/2006/math"
                | "http://purl.oclc.org/ooxml/officeDocument/math"
        )
    )
}

pub(crate) const REL_OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub(crate) const REL_SLIDE_LAYOUT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
pub(crate) const REL_SLIDE_MASTER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
pub(crate) const REL_CHART_USER_SHAPES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartUserShapes";
pub(crate) const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
pub(crate) const REL_THEME_OVERRIDE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/themeOverride";
pub(crate) const REL_NOTES_MASTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";
pub(crate) const REL_NOTES_SLIDE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
pub(crate) const REL_TABLE_STYLES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles";
pub(crate) const REL_THREADED_COMMENTS: &str = "http://schemas.microsoft.com/office/2017/10/relationships/threadedComment";
pub(crate) const REL_PERSONS: &str = "http://schemas.microsoft.com/office/2017/10/relationships/person";
pub(crate) const REL_COMMENTS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";

#[derive(Clone, Debug)]
pub(crate) struct Relationship {
    pub(crate) kind: String,
    /// Part name inside the package (no leading slash), or the URL of an
    /// external target.
    pub(crate) target: String,
    pub(crate) external: bool,
}

pub(crate) struct Package<'a> {
    archive: Archive<'a>,
}

/// The relationship id a SmartArt data part names for its drawing (`dsp:dataModelExt/@relId`), read from the parsed XML (GitHub issue #499).
pub(crate) fn diagram_drawing_id(data_xml: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(data_xml).ok()?;
    let ext = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "dataModelExt")?;
    ext.attributes().find(|a| a.name() == "relId").map(|a| a.value().to_string())
}

/// The text of the XML part `part` read as `bytes` (UTF-8 by `Package::read`): a byte order mark left out, the bytes becoming the string as they are (a copy
/// of a part of 100 MB would hold it twice).
fn text_of(part: &str, mut bytes: Vec<u8>) -> Result<String, Error> {
    if bytes.starts_with(b"\xef\xbb\xbf") {
        bytes.drain(..3);
    }
    // #499: the bytes are UTF-8 already (`ibis_ooxml::xml::utf8_bytes`, the one decoder); this only checks them without a copy.
    String::from_utf8(bytes).map_err(|_| Error::new(format!("{part} が UTF-8 ではありません")))
}

impl<'a> Package<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Self, Error> {
        let archive = Archive::new(data)?;
        if !archive.contains("[Content_Types].xml") {
            return Err(Error::new("Office のファイルではありません（[Content_Types].xml がありません）"));
        }
        Ok(Self { archive })
    }

    /// A package over an archive that is read by position from a file (`zip::Archive::from_ooxml`).
    #[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
    pub(crate) fn from_archive(archive: Archive<'a>) -> Result<Self, Error> {
        if !archive.contains("[Content_Types].xml") {
            return Err(Error::new("Office のファイルではありません（[Content_Types].xml がありません）"));
        }
        Ok(Self { archive })
    }

    /// The names of the parts (in no particular order).
    pub(crate) fn names(&self) -> Vec<String> {
        self.archive.names()
    }

    /// The size of the file the package is in, in bytes.
    pub(crate) fn file_len(&self) -> usize {
        self.archive.file_len()
    }

    pub(crate) fn read(&self, part: &str) -> Result<Vec<u8>, Error> {
        let bytes = self.archive.read(part)?.ok_or_else(|| Error::new(format!("{part} がありません")))?;
        // Every XML part comes through here: refuse excessive nesting, per-element attributes, or total element counts before parsing (GitHub issue #351, K0192).
        // An XML part in UTF-16 becomes UTF-8 here, once, so that every reader of the bytes takes UTF-8 (GitHub issue #499, `ibis_ooxml::xml::decode`).
        let lower = part.to_ascii_lowercase();
        if lower.ends_with(".xml") || lower.ends_with(".rels") || lower.ends_with(".vml") {
            let bytes = ibis_ooxml::xml::utf8_bytes(bytes).map_err(|e| Error::new(format!("{part}: {e}")))?;
            ibis_ooxml::nesting::check_bytes(part, &bytes).map_err(Error::new)?;
            return Ok(bytes);
        }
        Ok(bytes)
    }

    /// The first `len` bytes of `part` (less if it is shorter), unpacked no further: for what stands at the start of a big part.
    pub(crate) fn read_head(&self, part: &str, len: u64) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut reader = self.archive.open(part).ok()??;
        let mut bytes = Vec::new();
        (&mut reader).take(len).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    /// The declared uncompressed size of `part`.
    pub(crate) fn size_of(&self, part: &str) -> Option<u64> {
        self.archive.size_of(part)
    }

    pub(crate) fn read_xml(&self, part: &str) -> Result<String, Error> {
        text_of(part, self.read(part)?)
    }

    /// `read_xml`, a staged reading (`stepped`) unpacking a part a slice at a time with a stop (`yield_now`) after each, so that a part of tens
    /// of megabytes does not take the app's thread for one task (GitHub issue #418, D2).
    pub(crate) async fn read_xml_stepped(&self, part: &str, stepped: bool) -> Result<String, Error> {
        use std::io::Read;
        const SLICE: u64 = 4 << 20;
        let reader = if stepped { self.archive.open(part)? } else { None };
        let Some(mut reader) = reader else { return self.read_xml(part) };
        let mut bytes = Vec::new();
        loop {
            let before = bytes.len();
            (&mut reader).take(SLICE).read_to_end(&mut bytes).map_err(|e| Error::new(format!("{part}: {e}")))?;
            if bytes.len() == before {
                break;
            }
            crate::save::staged::yield_now().await;
        }
        drop(reader);
        let bytes = ibis_ooxml::xml::utf8_bytes(bytes).map_err(|e| Error::new(format!("{part}: {e}")))?;
        ibis_ooxml::nesting::check_bytes(part, &bytes).map_err(Error::new)?;
        text_of(part, bytes)
    }

    /// Relationships of `part` ("" for the package itself), by id.
    pub(crate) fn relationships(&self, part: &str) -> Result<HashMap<String, Relationship>, Error> {
        let (dir, file) = split_part(part);
        let rels_part = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
        if !self.archive.contains(&rels_part) {
            return Ok(HashMap::new());
        }
        // The relationships are an XML part like the others: through `read` (UTF-16 made UTF-8, the shared XML limits: GitHub issues #350, #351, #499, K0192).
        let bytes = self.read(&rels_part)?;
        let xml = ibis_ooxml::xml::decode_lossy(&bytes).into_owned();
        let doc = roxmltree::Document::parse(&xml).map_err(|e| Error::xml(&rels_part, e))?;
        let mut rels = HashMap::new();
        for node in doc.root_element().children().filter(|n| n.has_tag_name("Relationship")) {
            let (Some(id), Some(kind), Some(target)) =
                (node.attribute("Id"), node.attribute("Type"), node.attribute("Target"))
            else {
                continue;
            };
            let external = node.attribute("TargetMode") == Some("External");
            let target = if external { target.to_string() } else { resolve(dir, target) };
            rels.insert(id.to_string(), Relationship { kind: normalize_rel_kind(kind), target, external });
        }
        Ok(rels)
    }

    /// The target of the first relationship of `kind` from `part`.
    pub(crate) fn related(&self, part: &str, kind: &str) -> Result<Option<String>, Error> {
        let rels = self.relationships(part)?;
        let mut targets: Vec<_> = rels.into_iter().filter(|(_, r)| r.kind == kind && !r.external).collect();
        targets.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(targets.into_iter().next().map(|(_, r)| r.target))
    }
}

fn split_part(part: &str) -> (&str, &str) {
    match part.rfind('/') {
        Some(i) => (&part[..i], &part[i + 1..]),
        None => ("", part),
    }
}

/// Resolve a relationship target against the directory of its source part.
fn resolve(dir: &str, target: &str) -> String {
    let mut segments: Vec<&str> = if let Some(absolute) = target.strip_prefix('/') {
        return normalize(absolute.split('/'));
    } else if dir.is_empty() {
        Vec::new()
    } else {
        dir.split('/').collect()
    };
    segments.extend(target.split('/'));
    normalize(segments.into_iter())
}

fn normalize<'s>(segments: impl Iterator<Item = &'s str>) -> String {
    let mut out: Vec<&str> = Vec::new();
    for segment in segments {
        match segment {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

/// Read core and extended document properties (`docProps/core.xml`, `docProps/app.xml`).
pub(crate) fn read_doc_properties(package: &Package) -> ibis_doc_model::DocProperties {
    let mut properties = ibis_doc_model::DocProperties::default();
    let root_rels = package.relationships("").unwrap_or_default();
    let core_part = root_rels
        .values()
        .find(|r| !r.external && r.kind.ends_with("/metadata/core-properties"))
        .map(|r| r.target.clone())
        .unwrap_or_else(|| "docProps/core.xml".to_string());
    if let Ok(xml) = package.read_xml(&core_part) {
        if let Ok(doc) = roxmltree::Document::parse(&xml) {
            for node in doc.root_element().descendants().filter(|n| n.is_element()) {
                let val = node.text().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                match node.tag_name().name() {
                    "title" => properties.title = val,
                    "subject" => properties.subject = val,
                    "creator" => properties.creator = val,
                    "keywords" => properties.keywords = val,
                    "description" => properties.description = val,
                    "language" => properties.language = val,
                    "lastModifiedBy" => properties.last_modified_by = val,
                    "revision" => properties.revision = val,
                    "category" => properties.category = val,
                    "contentStatus" => properties.content_status = val,
                    "created" => properties.created = val,
                    "modified" => properties.modified = val,
                    "lastPrinted" => properties.last_printed = val,
                    _ => {}
                }
            }
        }
    }
    let app_part = root_rels
        .values()
        .find(|r| !r.external && r.kind.ends_with("/extended-properties"))
        .map(|r| r.target.clone())
        .unwrap_or_else(|| "docProps/app.xml".to_string());
    if let Ok(xml) = package.read_xml(&app_part) {
        if let Ok(doc) = roxmltree::Document::parse(&xml) {
            for node in doc.root_element().descendants().filter(|n| n.is_element()) {
                let val = node.text().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                match node.tag_name().name() {
                    "Company" => properties.company = val,
                    "Manager" => properties.manager = val,
                    _ => {}
                }
            }
        }
    }
    let custom_part = root_rels
        .values()
        .find(|r| !r.external && r.kind.ends_with("/custom-properties"))
        .map(|r| r.target.clone())
        .unwrap_or_else(|| "docProps/custom.xml".to_string());
    if let Ok(xml) = package.read_xml(&custom_part) {
        if let Ok(doc) = roxmltree::Document::parse(&xml) {
            for node in doc.root_element().children().filter(|n| n.is_element() && n.tag_name().name() == "property") {
                if let Some(name) = node.attribute("name") {
                    if let Some(val_node) = node.children().find(|n| n.is_element()) {
                        let text = val_node.text().unwrap_or("").trim().to_string();
                        let value = match val_node.tag_name().name() {
                            "bool" => ibis_doc_model::CustomPropertyValue::Bool(text == "true" || text == "1"),
                            "r8" | "i4" | "int" | "r4" | "ui4" | "i8" | "ui8" => ibis_doc_model::CustomPropertyValue::Number(text),
                            "filetime" | "date" => ibis_doc_model::CustomPropertyValue::DateTime(text),
                            _ => ibis_doc_model::CustomPropertyValue::Text(text),
                        };
                        properties.custom.push(ibis_doc_model::CustomProperty {
                            name: name.to_string(),
                            value,
                        });
                    }
                }
            }
        }
    }
    properties
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_targets() {
        assert_eq!(resolve("ppt/slides", "../media/image1.png"), "ppt/media/image1.png");
        assert_eq!(resolve("ppt", "slides/slide1.xml"), "ppt/slides/slide1.xml");
        assert_eq!(resolve("", "ppt/presentation.xml"), "ppt/presentation.xml");
        assert_eq!(resolve("ppt/slides", "/ppt/theme/theme1.xml"), "ppt/theme/theme1.xml");
    }
}
