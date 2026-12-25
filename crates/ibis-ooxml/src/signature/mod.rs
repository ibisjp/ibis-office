// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Looking at the digital signatures of an OPC package (`.docx`, `.xlsx`, `.pptx`): ECMA-376 Part 2, "Digital Signatures"
//! (XML-DSig, W3C xmldsig-core, with the package's own reference rules).
//!
//! What it tells: whether the package has signatures (the `digital-signature/origin` relationship, the signature parts under it),
//! and for each signature whether its structure is well formed, whether the digest of each thing it covers (the parts it lists, in
//! its Manifest) is what the signature says, and whether the signature value is a valid signature of `SignedInfo` by the key of the
//! certificate the signature carries.
//!
//! What it tells of the signature's reach (GitHub issue #232, `tasks/doc/test-design/issue-232-signature-range.md`): the parts of the package the signature does not list (what Office
//! lists is every part but the document properties `docProps/`, `[Content_Types].xml`, the signature's own parts and the entries of the file that are not parts, such as Word's
//! `[trash]/`: measured on Office's own signatures of the three formats), and the parts whose content type is not the one the signature was made with (`?ContentType=` of the reference).
//! The parts the signature does not list and the changed content types are reported beside the checks and do not change [`Status`]: Office says "valid" of a file with a part more, a reordered ZIP and (Word and Excel) a
//! changed content type (Office 365 COM, `Signature.IsValid` of Word, Excel and PowerPoint files signed and then changed, 2026-11-30, T-O2, T-O7, T-O8; PowerPoint says invalid of the changed content type, not explained).
//! A relationship added to a signed relationships part (not the package's root) makes Office say "invalid" in all three (T-O3), so it is a [`Status::Mismatch`] here.
//!
//! What it does not tell: whether the certificate can be trusted (it hands the certificates to the caller; the operating system judges the chain), whether
//! there is a time stamp, whether the relationships a signature does not list were added after it, and so whether the signature is "valid" in the sense of a signing law. A result of [`Status::Consistent`] means only that the
//! numbers in the signature agree with the file. Nothing is fetched: a reference to anything outside the package is reported as
//! not inspectable.
//!
//! Done from the specifications; not yet compared with signatures made by Office itself (see the tests for what was made by hand).

mod c14n;
mod timestamp;
mod x509;

pub use timestamp::TimestampReport;
pub use x509::{ParsedCrl, parse_crl};

use crate::package::{Package, resolve};
use crate::xml::{Document, NodeId};

pub const ORIGIN_RELATIONSHIP: &str = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin";
pub const SIGNATURE_RELATIONSHIP: &str = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/signature";
const NS_DSIG: &str = "http://www.w3.org/2000/09/xmldsig#";
const RELATIONSHIP_TRANSFORM: &str = "http://schemas.openxmlformats.org/package/2006/RelationshipTransform";
const RELATIONSHIPS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const SIGNATURE_DIRECTORY: &str = "_xmlsignatures/";

/// What a package's signatures are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inspection {
    /// No signature.
    Unsigned,
    /// The package says it has signatures but the way they are kept is broken.
    Malformed(Malformed),
    /// One report per signature part.
    Signed(Vec<SignatureReport>),
}

/// How a signature's (or the package's) structure is broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Malformed {
    /// The relationships of the package or of the origin part cannot be read.
    Relationships,
    /// Signature parts are there but nothing in the package points to them.
    OriginMissing,
    /// The origin relationship points at a part that is not in the file.
    OriginPartMissing,
    /// A signature relationship points at a part that is not in the file.
    SignaturePartMissing,
    /// The signature part cannot be read.
    Unreadable,
    /// The signature part is not well-formed XML.
    Xml,
    /// The root is not an XML-DSig `Signature`.
    NotSignature,
    NoSignedInfo,
    NoSignatureValue,
    /// `SignedInfo` has no `Reference`.
    NoReference,
    /// A `Reference` without its `DigestMethod` or `DigestValue`.
    BadReference,
    /// A `DigestValue` or the `SignatureValue` is not base64.
    BadBase64,
}

/// The result of one comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// The value computed from the file is what the signature says.
    Match,
    /// It is not.
    Mismatch,
    /// A part the signature covers is not in the file.
    PartMissing,
    /// An algorithm, transform or key type this does not handle (its identifier).
    Unsupported(String),
    /// It could not be done.
    Uninspectable(Reason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The reference points outside the package (a URL); it is not fetched.
    External,
    /// The signature carries no certificate or key.
    NoKey,
    /// The certificate cannot be read.
    BadKey,
    /// A same-document reference (`#id`) names nothing.
    TargetMissing,
    /// A transform needs XML and the part is not.
    NotXml,
    /// A time-stamp token cannot be parsed.
    BadToken,
}

/// The overall result of one signature, the most serious of its checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// The signature value and every digest agree with the file (and nothing more is known: see the module).
    Consistent,
    /// Something could not be checked.
    Uninspectable,
    /// Something is not handled.
    Unsupported,
    /// A digest or the signature value does not agree with the file, or a covered part is gone.
    Mismatch,
    /// The signature's structure is broken.
    Malformed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceReport {
    /// The URI as written (for a part, `/word/document.xml?ContentType=…`).
    pub uri: String,
    /// Listed in the signature's Manifest (what the package's parts are) rather than directly in `SignedInfo`.
    pub in_manifest: bool,
    pub check: Check,
    /// For a relationships part signed through the relationship transform: which relationships it lists (`mdssi:RelationshipReference/@SourceId`, `RelationshipsGroupReference/@SourceType`).
    /// `None` when the reference does not select relationships (the whole part is signed).
    pub selected_relationships: Option<SelectedRelationships>,
}

/// The relationships a relationship transform selects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedRelationships {
    pub ids: Vec<String>,
    pub types: Vec<String>,
}

/// A signed part whose content type is no longer the one the signature's reference gives (`?ContentType=`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentTypeChange {
    /// The part's name as the package has it.
    pub part: String,
    /// The type the reference was made with.
    pub signed: String,
    /// The type the package gives the part now (`None`: none).
    pub now: Option<String>,
}

/// A relationship of a package that a signature does not list: the signature selects the relationships of a relationships part by their ids (or types) and this one is not among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnlistedRelationship {
    /// The relationships part it is in.
    pub rels_part: String,
    pub id: String,
    pub kind: String,
    /// As written, and whether it is external (a URL).
    pub target: String,
    pub external: bool,
}

/// What a signature reaches in the package (see the module): the parts it does not list and the parts whose content type changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// The parts of the package that a signature of Office would have listed and this one does not (sorted by name). Empty with `unchecked`.
    pub uncovered_parts: Vec<String>,
    /// Signed parts whose content type is not the signed one.
    pub content_type_changes: Vec<ContentTypeChange>,
    /// The relationships of the signed relationships parts that the signature's selection does not include (what Office leaves out of its own selection, the relationships to the document properties and
    /// the signature's origin, is not asked about).
    pub unlisted_relationships: Vec<UnlistedRelationship>,
    /// Two parts of the package have names that differ only in case (not valid in a package): which of them the signature covers cannot be said, so none is reported as uncovered.
    pub unchecked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureReport {
    /// The signature part's name.
    pub part: String,
    pub status: Status,
    /// Set when `status` is `Malformed`.
    pub malformed: Option<Malformed>,
    /// The subject name of the certificate, as it is written there (not checked to be anybody).
    pub signer: Option<String>,
    /// The DER of every certificate the signature carries (`X509Certificate`), in the order of the file; the first is the signer's.
    /// Whether they can be trusted is for the operating system to say (see the shell's `signature_trust`); nothing here judges it.
    pub certificates: Vec<Vec<u8>>,
    /// The signing time the signature states (`mdssi:SignatureTime`), as written. Shown only; no check uses it.
    pub signing_time: Option<String>,
    /// The signature value against `SignedInfo` (None when malformed).
    pub signature_value: Option<Check>,
    pub references: Vec<ReferenceReport>,
    /// What the signature reaches in the package (None when the signature is malformed).
    pub scope: Option<Scope>,
    /// XAdES RFC 3161 signature time-stamps (`SignatureTimeStamp`), in the order written.
    pub timestamps: Vec<TimestampReport>,
}

/// Whether a DER X.509 certificate carries the `id-kp-timeStamping` (`1.3.6.1.5.5.7.3.8`) extended key usage.
/// Returns `None` if `der` is not a readable X.509 certificate.
pub fn certificate_has_time_stamping_eku(der: &[u8]) -> Option<bool> {
    x509::parse_certificate(der).map(|c| c.has_time_stamping_eku)
}

/// All URIs listed in a DER X.509 certificate's `cRLDistributionPoints` (`2.5.29.31`) extension.
pub fn certificate_crl_urls(der: &[u8]) -> Vec<String> {
    x509::parse_certificate(der).map_or_default(|c| c.crl_distribution_points)
}

/// Raw DER of `(issuer, subject)` from a DER X.509 certificate (for chain walking and self-signed detection).
pub fn certificate_issuer_and_subject(der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    x509::parse_certificate(der).map(|c| (c.issuer_der, c.subject_der))
}

/// Leading-zero-stripped serial number of a DER X.509 certificate.
pub fn certificate_serial_number(der: &[u8]) -> Option<Vec<u8>> {
    x509::parse_certificate(der).map(|c| c.serial_number)
}

/// The parts that no signature of the package lists: those every signature's report calls uncovered (sorted). Empty when a signature's reach could not be checked (`Scope::unchecked`, or a malformed signature),
/// since which part it covers cannot be said (GitHub issue #232, R9).
pub fn uncovered_by_every_signature(reports: &[SignatureReport]) -> Vec<String> {
    let mut common: Option<Vec<String>> = None;
    for report in reports {
        let Some(scope) = report.scope.as_ref().filter(|s| !s.unchecked) else { return Vec::new() };
        common = Some(match common {
            None => scope.uncovered_parts.clone(),
            Some(c) => c.into_iter().filter(|p| scope.uncovered_parts.contains(p)).collect(),
        });
    }
    common.unwrap_or_default()
}

/// Whether the package has at least one signature part (cheap: the two relationship parts are read).
pub fn has_signature(package: &Package) -> bool {
    // A broken way of keeping signatures counts: the file is not one that can be edited and saved without notice.
    signature_parts(package).map_or(true, |parts| !parts.is_empty())
}

fn signature_parts(package: &Package) -> Result<Vec<String>, Malformed> {
    let rels = package.relationships("").map_err(|_| Malformed::Relationships)?;
    let Some(origin) = rels.iter().find(|r| r.kind == ORIGIN_RELATIONSHIP && !r.external) else {
        // Parts under `_xmlsignatures/` that no relationship leads to.
        return if package.names().any(|n| n.starts_with(SIGNATURE_DIRECTORY) && !n.ends_with('/')) { Err(Malformed::OriginMissing) } else { Ok(Vec::new()) };
    };
    let origin_part = resolve("", &origin.target);
    if !package.contains(&origin_part) {
        return Err(Malformed::OriginPartMissing);
    }
    let dir = origin_part.rfind('/').map_or("", |i| &origin_part[..i]);
    let rels = package.relationships(&origin_part).map_err(|_| Malformed::Relationships)?;
    let mut parts = Vec::new();
    for r in rels.iter().filter(|r| r.kind == SIGNATURE_RELATIONSHIP && !r.external) {
        let part = resolve(dir, &r.target);
        if !package.contains(&part) {
            return Err(Malformed::SignaturePartMissing);
        }
        parts.push(part);
    }
    Ok(parts)
}

/// Take every digital signature out of `package` (what Office does when a signed file is edited and saved): the parts under
/// `_xmlsignatures/`, the origin part and the signature parts the relationships lead to (with their relationship parts), the
/// package's `digital-signature/origin` relationship, and their entries in `[Content_Types].xml` (an `Override` of each part, and
/// the `Default` of an extension no remaining part has). Everything else is untouched. Returns whether there was anything to take out.
pub fn strip(package: &mut Package) -> Result<bool, crate::Error> {
    let mut doomed: Vec<String> = package.names().filter(|n| n.starts_with(SIGNATURE_DIRECTORY)).map(str::to_string).collect();
    let root_rels = package.relationships("")?;
    let origins: Vec<_> = root_rels.iter().filter(|r| r.kind == ORIGIN_RELATIONSHIP).collect();
    for origin in &origins {
        if origin.external {
            continue;
        }
        let origin_part = resolve("", &origin.target);
        if package.contains(&origin_part) {
            let dir = origin_part.rfind('/').map_or("", |i| &origin_part[..i]);
            for r in package.relationships(&origin_part)?.iter().filter(|r| r.kind == SIGNATURE_RELATIONSHIP && !r.external) {
                doomed.push(resolve(dir, &r.target));
            }
            doomed.push(crate::package::relationships_part(&origin_part));
            doomed.push(origin_part);
        }
    }
    doomed.sort();
    doomed.dedup();
    doomed.retain(|n| package.contains(n));
    if doomed.is_empty() && origins.is_empty() {
        return Ok(false);
    }
    for origin in &origins {
        package.remove_relationship("", &origin.id)?;
    }
    let mut extensions: Vec<String> = Vec::new();
    for name in &doomed {
        package.remove_override(name)?;
        if let Some((_, e)) = name.rsplit_once('.') {
            extensions.push(e.to_ascii_lowercase());
        }
        package.remove(name);
    }
    extensions.sort();
    extensions.dedup();
    for e in extensions {
        // A `Default` only for an extension no part is left with (an `.xml` or `.rels` default stays: the other parts use it).
        if !package.names().any(|n| n.rsplit_once('.').is_some_and(|(_, x)| x.eq_ignore_ascii_case(&e))) {
            package.remove_default(&e)?;
        }
    }
    Ok(true)
}

/// [`strip`] on a package's bytes: `Ok(None)` when the file is not a package or has no signature (nothing to change).
pub fn strip_bytes(bytes: &[u8]) -> Result<Option<Vec<u8>>, crate::Error> {
    let Ok(mut package) = Package::open(bytes.to_vec()) else { return Ok(None) };
    if !strip(&mut package)? {
        return Ok(None);
    }
    Ok(Some(package.save(Default::default())?))
}

/// Inspect every signature of `package`.
pub fn inspect(package: &Package) -> Inspection {
    match signature_parts(package) {
        Err(m) => Inspection::Malformed(m),
        Ok(parts) if parts.is_empty() => Inspection::Unsigned,
        Ok(parts) => Inspection::Signed(parts.into_iter().map(|p| inspect_signature(package, &p)).collect()),
    }
}

pub(crate) fn check_status(check: &Check) -> Status {
    match check {
        Check::Match => Status::Consistent,
        Check::Uninspectable(_) => Status::Uninspectable,
        Check::Unsupported(_) => Status::Unsupported,
        Check::Mismatch | Check::PartMissing => Status::Mismatch,
    }
}

fn inspect_signature(package: &Package, part: &str) -> SignatureReport {
    match analyse(package, part) {
        Err(m) => SignatureReport { part: part.to_string(), status: Status::Malformed, malformed: Some(m), signer: None, certificates: Vec::new(), signing_time: None, signature_value: None, references: Vec::new(), scope: None, timestamps: Vec::new() },
        Ok((signer, value, references, certificates, signing_time, timestamps)) => {
            let mut status = Status::Consistent;
            for check in std::iter::once(&value).chain(references.iter().map(|r| &r.check)) {
                status = status.max(check_status(check));
            }
            let scope = scope_of(package, &references);
            // Office's own judgment (T-O3): a relationship added to a signed relationships part, which the signature's selection does not list, is invalid, though the digests agree.
            // PowerPoint, unlike Word and Excel, compares the content type a reference was signed with (T-O7: the content type of the theme changed: invalid in PowerPoint, valid in the other two).
            if scope.content_type_changes.iter().any(|c| c.part.trim_start_matches('/').starts_with("ppt/")) {
                status = status.max(Status::Mismatch);
            }
            if scope.unlisted_relationships.iter().any(|r| r.rels_part != "_rels/.rels") {
                status = status.max(Status::Mismatch);
            }
            let scope = Some(scope);
            SignatureReport { part: part.to_string(), status, malformed: None, signer, certificates, signing_time, signature_value: Some(value), references, scope, timestamps }
        }
    }
}

/// The name of a part as OPC compares it: without the leading `/`, in lower case.
fn part_key(name: &str) -> String {
    name.trim_start_matches('/').to_lowercase()
}

/// The `ContentType` a reference's URI says (`/word/document.xml?ContentType=application/…`), percent-decoded.
fn signed_content_type(uri: &str) -> Option<String> {
    let query = uri.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|pair| pair.strip_prefix("ContentType=")).map(percent_decode)
}

/// The names (as [`part_key`]) of the package's signature parts: the origin part, the signature parts, their relationship parts, and everything under `_xmlsignatures/`.
fn signature_part_keys(package: &Package) -> std::collections::HashSet<String> {
    let mut keys: std::collections::HashSet<String> = package.names().filter(|n| n.starts_with(SIGNATURE_DIRECTORY)).map(part_key).collect();
    if let Ok(rels) = package.relationships("") {
        for origin in rels.iter().filter(|r| r.kind == ORIGIN_RELATIONSHIP && !r.external) {
            let origin_part = resolve("", &origin.target);
            keys.insert(part_key(&origin_part));
            keys.insert(part_key(&crate::package::relationships_part(&origin_part)));
            let dir = origin_part.rfind('/').map_or("", |i| &origin_part[..i]);
            if let Ok(inner) = package.relationships(&origin_part) {
                for r in inner.iter().filter(|r| r.kind == SIGNATURE_RELATIONSHIP && !r.external) {
                    let signature = resolve(dir, &r.target);
                    keys.insert(part_key(&crate::package::relationships_part(&signature)));
                    keys.insert(part_key(&signature));
                }
            }
        }
    }
    keys
}

/// The reach of a signature whose references are `references`: the parts it lists against the package's, and the content types it was made with against the package's now.
fn scope_of(package: &Package, references: &[ReferenceReport]) -> Scope {
    let names: Vec<&str> = package.names().collect();
    // Two names that differ only in case: not a package; nothing is said of what is covered.
    let mut seen = std::collections::HashSet::new();
    if names.iter().filter(|n| !n.ends_with('/')).any(|n| !seen.insert(part_key(n))) {
        return Scope { unchecked: true, ..Scope::default() };
    }
    let actual: std::collections::HashMap<String, &str> = names.iter().map(|n| (part_key(n), *n)).collect();
    let mut covered = std::collections::HashSet::new();
    let mut content_type_changes = Vec::new();
    for r in references.iter().filter(|r| r.in_manifest) {
        if r.uri.starts_with('#') || has_scheme(&r.uri) {
            continue;
        }
        let key = part_key(&part_name(&r.uri));
        covered.insert(key.clone());
        if let (Some(signed), Some(name)) = (signed_content_type(&r.uri), actual.get(&key)) {
            let now = package.content_type(name).ok().flatten();
            if now.as_deref().is_none_or(|n| !n.eq_ignore_ascii_case(&signed)) {
                content_type_changes.push(ContentTypeChange { part: name.to_string(), signed, now });
            }
        }
    }
    let signature_parts = signature_part_keys(package);
    let mut unlisted_relationships = Vec::new();
    for r in references.iter().filter(|r| r.in_manifest) {
        let (Some(selected), false, false) = (&r.selected_relationships, r.uri.starts_with('#'), has_scheme(&r.uri)) else { continue };
        let Some(rels_part) = actual.get(&part_key(&part_name(&r.uri))) else { continue };
        let source = if *rels_part == "_rels/.rels" { Some(String::new()) } else { rels_part.rsplit_once("/_rels/").and_then(|(dir, file)| file.strip_suffix(".rels").map(|f| if dir.is_empty() { f.to_string() } else { format!("{dir}/{f}") })) };
        let Some(source) = source else { continue };
        let Ok(rels) = package.relationships(&source) else { continue };
        for rel in rels {
            if selected.ids.contains(&rel.id) || selected.types.contains(&rel.kind) || rel.kind == ORIGIN_RELATIONSHIP {
                continue;
            }
            // The relationships to the document properties are not in Office's selection either.
            if !rel.external && part_key(&resolve(source.rfind('/').map_or("", |i| &source[..i]), &rel.target)).starts_with("docprops/") {
                continue;
            }
            unlisted_relationships.push(UnlistedRelationship { rels_part: rels_part.to_string(), id: rel.id, kind: rel.kind, target: rel.target, external: rel.external });
        }
    }
    unlisted_relationships.sort_by(|a, b| (&a.rels_part, &a.id).cmp(&(&b.rels_part, &b.id)));
    let mut uncovered_parts: Vec<String> = names
        .iter()
        .filter(|n| {
            let key = part_key(n);
            // Not a part (a folder entry, Word's `[trash]/`), the content types, the signature's own, the document properties (Office does not list them): not expected to be listed.
            !n.ends_with('/') && !n.starts_with('[') && !key.starts_with("docprops/") && !signature_parts.contains(&key) && !covered.contains(&key)
        })
        .map(|n| n.to_string())
        .collect();
    uncovered_parts.sort();
    content_type_changes.sort_by(|a, b| a.part.cmp(&b.part));
    Scope { uncovered_parts, content_type_changes, unlisted_relationships, unchecked: false }
}

fn analyse(package: &Package, part: &str) -> Result<(Option<String>, Check, Vec<ReferenceReport>, Vec<Vec<u8>>, Option<String>, Vec<TimestampReport>), Malformed> {
    let bytes = package.read(part).map_err(|_| Malformed::Unreadable)?;
    let doc = Document::parse(&bytes).map_err(|_| Malformed::Xml)?;
    let root = doc.root_element().ok_or(Malformed::NotSignature)?;
    if doc.local_name(root) != "Signature" || doc.namespace(root) != Some(NS_DSIG) {
        return Err(Malformed::NotSignature);
    }
    let signed_info = doc.child(root, "SignedInfo").ok_or(Malformed::NoSignedInfo)?;
    let value_element = doc.child(root, "SignatureValue").ok_or(Malformed::NoSignatureValue)?;
    let signature_value = crate::base64::decode(&doc.text(value_element)).ok_or(Malformed::BadBase64)?;
    let reference_elements: Vec<NodeId> = doc.children_named(signed_info, "Reference").collect();
    if reference_elements.is_empty() {
        return Err(Malformed::NoReference);
    }
    let mut references = Vec::new();
    let mut manifests: Vec<NodeId> = Vec::new();
    for &r in &reference_elements {
        references.push(check_reference(package, &doc, r, false)?);
        if let Some(target) = doc.attr(r, "URI").and_then(|u| u.strip_prefix('#')).and_then(|id| find_by_id(&doc, root, id)) {
            for m in std::iter::once(target).chain(doc.descendants(target)).filter(|&n| doc.is_element(n) && doc.local_name(n) == "Manifest") {
                if !manifests.contains(&m) {
                    manifests.push(m);
                }
            }
        }
    }
    for m in manifests {
        for r in doc.children_named(m, "Reference").collect::<Vec<_>>() {
            references.push(check_reference(package, &doc, r, true)?);
        }
    }
    let (signer, value, certificates) = check_signature_value(&doc, root, signed_info, &signature_value);
    let signing_time = doc.descendants(root).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "SignatureTime").and_then(|t| doc.child(t, "Value")).map(|v| doc.text(v).trim().to_string()).filter(|t| !t.is_empty());
    let timestamps = timestamp::inspect_timestamps(&doc, root, value_element);
    Ok((signer, value, references, certificates, signing_time, timestamps))
}

fn find_by_id(doc: &Document, root: NodeId, id: &str) -> Option<NodeId> {
    std::iter::once(root).chain(doc.descendants(root)).find(|&n| doc.is_element(n) && ["Id", "ID", "id"].iter().any(|a| doc.attr(n, a) == Some(id)))
}

pub(crate) enum Algorithm {
    Inclusive,
    Exclusive,
}

pub(crate) fn canonicalization(algorithm: &str) -> Result<Algorithm, Check> {
    match algorithm {
        "http://www.w3.org/TR/2001/REC-xml-c14n-20010315" | "http://www.w3.org/2006/12/xml-c14n11" => Ok(Algorithm::Inclusive),
        "http://www.w3.org/2001/10/xml-exc-c14n#" => Ok(Algorithm::Exclusive),
        other => Err(Check::Unsupported(other.to_string())),
    }
}

fn digest_hash(algorithm: &str) -> Option<x509::Hash> {
    Some(match algorithm {
        "http://www.w3.org/2000/09/xmldsig#sha1" => x509::Hash::Sha1,
        "http://www.w3.org/2001/04/xmlenc#sha256" => x509::Hash::Sha256,
        "http://www.w3.org/2001/04/xmldsig-more#sha384" => x509::Hash::Sha384,
        "http://www.w3.org/2001/04/xmlenc#sha512" => x509::Hash::Sha512,
        _ => return None,
    })
}

enum Cur {
    Bytes(Vec<u8>),
    Xml(Box<Document>),
    Node(NodeId),
}

fn check_reference(package: &Package, doc: &Document, reference: NodeId, in_manifest: bool) -> Result<ReferenceReport, Malformed> {
    let uri = doc.attr(reference, "URI").unwrap_or("").to_string();
    let method = doc.child(reference, "DigestMethod").and_then(|m| doc.attr(m, "Algorithm")).ok_or(Malformed::BadReference)?.to_string();
    let value = doc.child(reference, "DigestValue").ok_or(Malformed::BadReference)?;
    let expected = crate::base64::decode(&doc.text(value)).ok_or(Malformed::BadBase64)?;
    let transforms: Vec<NodeId> = doc.child(reference, "Transforms").map(|t| doc.children_named(t, "Transform").collect()).unwrap_or_default();
    let check = (|| -> Check {
        let Some(hash) = digest_hash(&method) else { return Check::Unsupported(method.clone()) };
        let start = if let Some(id) = uri.strip_prefix('#') {
            let Some(root) = doc.root_element() else { return Check::Uninspectable(Reason::TargetMissing) };
            match find_by_id(doc, root, id) {
                Some(n) => Cur::Node(n),
                None => return Check::Uninspectable(Reason::TargetMissing),
            }
        } else if uri.is_empty() {
            return Check::Unsupported("URI=\"\"".to_string());
        } else if has_scheme(&uri) {
            return Check::Uninspectable(Reason::External);
        } else {
            let name = part_name(&uri);
            if !package.contains(&name) {
                return Check::PartMissing;
            }
            match package.read(&name) {
                Ok(b) => Cur::Bytes(b),
                Err(_) => return Check::PartMissing,
            }
        };
        match transformed(doc, &transforms, start) {
            Ok(bytes) => {
                if hash.digest(&bytes) == expected {
                    Check::Match
                } else {
                    Check::Mismatch
                }
            }
            Err(check) => check,
        }
    })();
    let mut selected: Option<SelectedRelationships> = None;
    for &tr in &transforms {
        if doc.attr(tr, "Algorithm") == Some(RELATIONSHIP_TRANSFORM) {
            let s = selected.get_or_insert_with(SelectedRelationships::default);
            for n in doc.elements(tr) {
                match doc.local_name(n) {
                    "RelationshipReference" => s.ids.extend(doc.attr(n, "SourceId").map(str::to_string)),
                    "RelationshipsGroupReference" => s.types.extend(doc.attr(n, "SourceType").map(str::to_string)),
                    _ => {}
                }
            }
        }
    }
    Ok(ReferenceReport { uri, in_manifest, check, selected_relationships: selected })
}

fn has_scheme(uri: &str) -> bool {
    match uri.find(':') {
        Some(i) => i > 0 && !uri[..i].contains(['/', '?', '#']) && uri[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)),
        None => false,
    }
}

/// The part a reference URI names (`/word/document.xml?ContentType=…` is `word/document.xml`).
fn part_name(uri: &str) -> String {
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    let decoded = percent_decode(path);
    decoded.trim_start_matches('/').to_string()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    // limit-ok: the text given (in memory)
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = ((bytes[i + 1] as char).to_digit(16), (bytes[i + 2] as char).to_digit(16))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn transformed(doc: &Document, transforms: &[NodeId], start: Cur) -> Result<Vec<u8>, Check> {
    let mut cur = start;
    for &t in transforms {
        let algorithm = doc.attr(t, "Algorithm").unwrap_or("");
        match algorithm {
            RELATIONSHIP_TRANSFORM => {
                let Cur::Bytes(bytes) = &cur else { return Err(Check::Unsupported(algorithm.to_string())) };
                cur = Cur::Xml(Box::new(relationship_transform(doc, t, bytes)?));
            }
            other => {
                let exclusive = match canonicalization(other) {
                    Ok(Algorithm::Exclusive) => true,
                    Ok(Algorithm::Inclusive) => false,
                    Err(c) => return Err(c),
                };
                if doc.children_named(t, "InclusiveNamespaces").next().is_some() {
                    return Err(Check::Unsupported("InclusiveNamespaces".to_string()));
                }
                cur = Cur::Bytes(match cur {
                    Cur::Node(n) => c14n::canonicalize_subtree(doc, n, exclusive),
                    Cur::Xml(d) => c14n::canonicalize_document(&d, exclusive),
                    Cur::Bytes(b) => {
                        let d = Document::parse(&b).map_err(|_| Check::Uninspectable(Reason::NotXml))?;
                        c14n::canonicalize_document(&d, exclusive)
                    }
                });
            }
        }
    }
    Ok(match cur {
        Cur::Bytes(b) => b,
        Cur::Xml(d) => c14n::canonicalize_document(&d, false),
        Cur::Node(n) => c14n::canonicalize_subtree(doc, n, false),
    })
}

/// ECMA-376 Part 2, 13.2.4.24: the relationships the transform names (by `SourceId` or `SourceType`), in the order of their `Id`s,
/// as a Relationships part with each relationship's `TargetMode` written out.
fn relationship_transform(doc: &Document, transform: NodeId, rels: &[u8]) -> Result<Document, Check> {
    let rels_doc = Document::parse(rels).map_err(|_| Check::Uninspectable(Reason::NotXml))?;
    let Some(rels_root) = rels_doc.root_element() else { return Err(Check::Uninspectable(Reason::NotXml)) };
    let mut ids: Vec<&str> = Vec::new();
    let mut types: Vec<&str> = Vec::new();
    for n in doc.elements(transform) {
        match doc.local_name(n) {
            "RelationshipReference" => ids.extend(doc.attr(n, "SourceId")),
            "RelationshipsGroupReference" => types.extend(doc.attr(n, "SourceType")),
            _ => {}
        }
    }
    let mut chosen: Vec<(String, String, String, String)> = Vec::new();
    for r in rels_doc.children_named(rels_root, "Relationship") {
        let id = rels_doc.attr(r, "Id").unwrap_or("");
        let kind = rels_doc.attr(r, "Type").unwrap_or("");
        if ids.contains(&id) || types.contains(&kind) {
            let mode = rels_doc.attr(r, "TargetMode").unwrap_or("Internal");
            chosen.push((id.to_string(), kind.to_string(), rels_doc.attr(r, "Target").unwrap_or("").to_string(), mode.to_string()));
        }
    }
    chosen.sort_by(|a, b| a.0.cmp(&b.0));
    let mut text = format!("<Relationships xmlns=\"{RELATIONSHIPS_NS}\">");
    for (id, kind, target, mode) in chosen {
        text.push_str(&format!("<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\" TargetMode=\"{}\"/>", escape(&id), escape(&kind), escape(&target), escape(&mode)));
    }
    text.push_str("</Relationships>");
    Document::parse(text.as_bytes()).map_err(|_| Check::Uninspectable(Reason::NotXml))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// Verify `SignatureValue` over `SignedInfo`, returning `(signer_name, check, certificates)`.
///
/// Security invariant (#232 G1 / R31): `KeyInfo` is outside `SignedInfo`, so an attacker can prepend an
/// unrelated trusted certificate in front of their own. We therefore test parsed `X509Certificate`s first
/// and move the certificate whose public key actually verified the signature value to `certificates[0]`
/// (keeping the remaining `KeyInfo` certificates as intermediates). If only a bare `RSAKeyValue` verifies
/// the signature and no `X509Certificate` matches, `certificates` is returned empty so a decoy certificate
/// is never handed to the trust engine.
fn check_signature_value(doc: &Document, root: NodeId, signed_info: NodeId, signature: &[u8]) -> (Option<String>, Check, Vec<Vec<u8>>) {
    let mut cert_ders: Vec<Vec<u8>> = Vec::new();
    let mut parsed_certs: Vec<(usize, x509::Certificate)> = Vec::new();
    let mut bare_keys: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut unreadable = false;
    if let Some(key_info) = doc.child(root, "KeyInfo") {
        for n in doc.descendants(key_info) {
            if !doc.is_element(n) {
                continue;
            }
            match doc.local_name(n) {
                "X509Certificate" => match crate::base64::decode(&doc.text(n)) {
                    Some(der) => {
                        let idx = cert_ders.len();
                        let parsed = x509::parse_certificate(&der);
                        cert_ders.push(der);
                        match parsed {
                            Some(c) => parsed_certs.push((idx, c)),
                            None => unreadable = true,
                        }
                    }
                    None => unreadable = true,
                },
                "RSAKeyValue" => {
                    let part = |name: &str| doc.child(n, name).and_then(|e| crate::base64::decode(&doc.text(e)));
                    if let (Some(modulus), Some(exponent)) = (part("Modulus"), part("Exponent")) {
                        bare_keys.push((modulus, exponent));
                    } else {
                        unreadable = true;
                    }
                }
                _ => {}
            }
        }
    }
    let first_signer = parsed_certs.iter().find_map(|(_, c)| c.subject.clone());

    let method = doc.child(signed_info, "CanonicalizationMethod").and_then(|m| doc.attr(m, "Algorithm")).unwrap_or("");
    let exclusive = match canonicalization(method) {
        Ok(Algorithm::Exclusive) => true,
        Ok(Algorithm::Inclusive) => false,
        Err(c) => return (first_signer, c, cert_ders),
    };
    if doc.child(signed_info, "CanonicalizationMethod").is_some_and(|m| doc.children_named(m, "InclusiveNamespaces").next().is_some()) {
        return (first_signer, Check::Unsupported("InclusiveNamespaces".to_string()), cert_ders);
    }
    let signature_method = doc.child(signed_info, "SignatureMethod").and_then(|m| doc.attr(m, "Algorithm")).unwrap_or("");
    let hash = match signature_method {
        "http://www.w3.org/2000/09/xmldsig#rsa-sha1" => x509::Hash::Sha1,
        "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256" => x509::Hash::Sha256,
        "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384" => x509::Hash::Sha384,
        "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512" => x509::Hash::Sha512,
        other => return (first_signer, Check::Unsupported(other.to_string()), cert_ders),
    };
    if parsed_certs.is_empty() && bare_keys.is_empty() {
        return (first_signer, Check::Uninspectable(if unreadable { Reason::BadKey } else { Reason::NoKey }), cert_ders);
    }
    let message = c14n::canonicalize_subtree(doc, signed_info, exclusive);
    let mut other_key = None;
    let mut any_rsa = false;
    // Test X509Certificate keys first so Microsoft Office's leading RSAKeyValue never hides which certificate signed.
    for (idx, c) in &parsed_certs {
        match &c.key {
            x509::PublicKey::Rsa { modulus, exponent } => {
                any_rsa = true;
                if x509::rsa_pkcs1_v15_verify(modulus, exponent, hash, &message, signature) {
                    if *idx > 0 {
                        let verifying = cert_ders.remove(*idx);
                        cert_ders.insert(0, verifying);
                    }
                    return (c.subject.clone(), Check::Match, cert_ders);
                }
            }
            x509::PublicKey::Other(oid) => other_key = Some(oid.clone()),
        }
    }
    for (modulus, exponent) in &bare_keys {
        any_rsa = true;
        if x509::rsa_pkcs1_v15_verify(modulus, exponent, hash, &message, signature) {
            // Verified only by a bare RSAKeyValue that matches no X509Certificate: do not attribute it to an unrelated certificate.
            return (None, Check::Match, Vec::new());
        }
    }
    if any_rsa {
        (first_signer, Check::Mismatch, cert_ders)
    } else {
        (first_signer, Check::Unsupported(format!("public key {}", other_key.unwrap_or_default())), cert_ders)
    }
}
