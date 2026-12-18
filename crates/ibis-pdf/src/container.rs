// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/235)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Lossless PDF container supporting lazy object resolution, revision snapshots,
//! and non-destructive incremental updates.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::cos::{CosDict, CosObj, Lexer, ObjectId, StreamData, Token, parse_indirect_object, write_cos};
use crate::crypt::{Decryptor, decrypt_strings};
use crate::xref::{Revision, XrefEntry, decode_stream_bytes, parse_revisions};
use crate::{Error, Result};

/// How [`PdfContainer::save`] writes changes back to bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveMode {
    /// Append modified/new objects and a new xref/trailer after the original bytes.
    /// Required to preserve existing digital signatures.
    Incremental,
    /// Rewrite the entire PDF from scratch (drops revision history and invalidates signatures).
    FullRewrite,
}

/// Hidden metadata and document-level structures to remove during a full rewrite (#405 Step A1 / R9).
///
/// All fields default to `false` so standard [`SaveMode::FullRewrite`] preserves existing metadata verbatim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StripMetadataOptions {
    /// Omit trailer `/Info` (and drop unreferenced `/Info` objects during GC).
    pub strip_info: bool,
    /// Remove `/Metadata` (XMP streams) from Catalog, pages, XObjects, and reachable dictionaries/streams.
    pub strip_xmp_metadata: bool,
    /// Remove `/StructTreeRoot` and `/MarkInfo` from Catalog, and `/StructParents`/`/StructParent` from dicts.
    pub strip_struct_tree: bool,
    /// Remove `/Outlines` (bookmarks) from Catalog.
    pub strip_outlines: bool,
    /// Remove `/PieceInfo` (application-private metadata) from Catalog, pages, XObjects, and reachable dicts.
    pub strip_piece_info: bool,
    /// Remove `/Thumb` (page thumbnail images) from page dictionaries.
    pub strip_thumbnails: bool,
    /// Remove `/PageLabels` from Catalog.
    pub strip_page_labels: bool,
    /// Remove `/EmbeddedFiles` and `/JavaScript` from Catalog `/Names` (and JavaScript `/OpenAction`).
    pub strip_embedded_files_and_js: bool,
}

impl StripMetadataOptions {
    /// Strip all supported hidden metadata and document structures for irreversible redaction (#405 R9).
    pub const fn all() -> Self {
        Self {
            strip_info: true,
            strip_xmp_metadata: true,
            strip_struct_tree: true,
            strip_outlines: true,
            strip_piece_info: true,
            strip_thumbnails: true,
            strip_page_labels: true,
            strip_embedded_files_and_js: true,
        }
    }

    /// Whether any stripping rule is enabled.
    pub const fn is_any(&self) -> bool {
        self.strip_info
            || self.strip_xmp_metadata
            || self.strip_struct_tree
            || self.strip_outlines
            || self.strip_piece_info
            || self.strip_thumbnails
            || self.strip_page_labels
            || self.strip_embedded_files_and_js
    }
}

/// Options controlling [`PdfContainer::save_full_rewrite_with_options`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RewriteOptions {
    /// Keep only indirect objects reachable from trailer `/Root` (and `/Info` unless stripped),
    /// renumbering them sequentially starting at `1 0 obj` so orphaned / old-revision objects
    /// cannot survive in the output bytes (#405 R11).
    pub garbage_collect: bool,
    /// Hidden metadata / document-level structures to remove prior to GC and serialization (#405 R9).
    pub strip: StripMetadataOptions,
}

impl RewriteOptions {
    /// Full rewrite with reachability GC, sequential renumbering, and all hidden metadata stripped (#405 Step A1).
    pub const fn sanitized() -> Self {
        Self {
            garbage_collect: true,
            strip: StripMetadataOptions::all(),
        }
    }
}

/// Lossless PDF container keeping original bytes, revision history, and pending edits.
pub struct PdfContainer {
    raw: Arc<[u8]>,
    revisions: Vec<Revision>,
    dirty: BTreeMap<ObjectId, CosObj>,
    cache: HashMap<(usize, ObjectId), CosObj>,
    next_obj_num: u32,
    /// The decryption of an encrypted file (opened with the empty user password), and its `/Encrypt` object, which
    /// stays as it is.
    decryptor: Option<Decryptor>,
    encrypt_id: Option<ObjectId>,
    /// The `/Encrypt` dictionary and the trailer's `/ID`, kept to write the file encrypted again.
    encryption: Option<Encryption>,
}

/// The encryption of an opened file: its key and `/Encrypt` dictionary, to write another file with the same password and
/// rights (GitHub issue #352: a PDF opened with its password is saved with it).
#[derive(Clone, Debug)]
pub struct Encryption {
    decryptor: Decryptor,
    dict: CosDict,
    id: Option<CosObj>,
}

impl Encryption {
    /// What the password the file was opened with allows.
    pub fn permissions(&self) -> crate::crypt::Permissions {
        self.decryptor.permissions()
    }
}

impl PdfContainer {
    /// Parse the PDF header/trailer/xref chain without eagerly parsing every object.
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        Self::from_bytes_with_password(bytes, "")
    }

    /// `from_bytes` for a file with an open password (the user or the owner password). The error's `kind()` says whether
    /// the file needs a password or the one given is wrong (GitHub issue #352).
    pub fn from_bytes_with_password(bytes: impl Into<Arc<[u8]>>, password: &str) -> Result<Self> {
        let raw: Arc<[u8]> = bytes.into();
        if !raw.starts_with(b"%PDF-") {
            return Err(Error::new("not a PDF file (missing %PDF- header)"));
        }
        let revisions = parse_revisions(&raw)?;
        if revisions.is_empty() {
            return Err(Error::new("PDF contains no xref revisions"));
        }
        let mut max_num = 0u32;
        for rev in &revisions {
            if let Some(size) = rev.trailer.get_int(b"Size").filter(|&s| s > 0) {
                max_num = max_num.max(size as u32);
            }
            for &num in rev.entries.keys() {
                max_num = max_num.max(num + 1);
            }
        }
        let mut container = Self {
            raw,
            revisions,
            dirty: BTreeMap::new(),
            cache: HashMap::new(),
            next_obj_num: max_num.max(1),
            decryptor: None,
            encrypt_id: None,
            encryption: None,
        };
        container.open_encryption(password)?;
        Ok(container)
    }

    /// Read the trailer's `/Encrypt` and set up the decryption of the objects that follow.
    fn open_encryption(&mut self, password: &str) -> Result<()> {
        let trailer = self.revisions[self.latest_revision_index()].trailer.clone();
        let encrypt = match trailer.get(b"Encrypt") {
            None => return Ok(()),
            Some(CosObj::Ref(id)) => {
                self.encrypt_id = Some(*id);
                self.resolve(*id)?
            }
            Some(other) => other.clone(),
        };
        let dict = encrypt.as_dict().ok_or_else(|| Error::new("/Encrypt is not a dictionary"))?;
        let id0 = match trailer.get_array(b"ID").and_then(|ids| ids.first()) {
            Some(CosObj::Str(s)) => s.as_bytes().to_vec(),
            _ => Vec::new(),
        };
        let decryptor = Decryptor::with_password(dict, &id0, password)?;
        self.encryption = Some(Encryption { decryptor: decryptor.clone(), dict: dict.clone(), id: trailer.get(b"ID").cloned() });
        self.decryptor = Some(decryptor);
        // Objects read before the decryptor (the /Encrypt dictionary) stay as read.
        Ok(())
    }

    /// The encryption the file was opened with (none for a file that is not encrypted).
    pub fn encryption(&self) -> Option<&Encryption> {
        self.encryption.as_ref()
    }

    /// What the file lets a reader do: everything for a file that is not encrypted, or opened with the owner password.
    pub fn permissions(&self) -> crate::crypt::Permissions {
        self.encryption.as_ref().map_or(crate::crypt::Permissions::ALL, Encryption::permissions)
    }

    /// The whole file written again with the encryption `encryption` (of the file it was opened from): the strings and the
    /// streams encrypted with its key, its `/Encrypt` dictionary and `/ID`. A signature does not survive, as in a full rewrite.
    pub fn save_encrypted(&mut self, encryption: &Encryption) -> Result<Vec<u8>> {
        self.save_full_rewrite_with_options(Some(encryption), RewriteOptions::default())
    }

    /// Rewrite the entire PDF from scratch with reachability GC, sequential object renumbering,
    /// and all hidden metadata stripped (#405 Step A1). Does not mutate `self`.
    pub fn save_sanitized(&mut self, encryption: Option<&Encryption>) -> Result<Vec<u8>> {
        self.save_full_rewrite_with_options(encryption, RewriteOptions::sanitized())
    }

    /// Unified full-rewrite engine supporting optional encryption, reachability GC + sequential
    /// renumbering, and selective metadata stripping (#405 Step A1). Does not mutate `self`.
    pub fn save_full_rewrite_with_options(
        &mut self,
        encryption: Option<&Encryption>,
        options: RewriteOptions,
    ) -> Result<Vec<u8>> {
        if options.garbage_collect {
            self.save_full_rewrite_gc(encryption, options.strip)
        } else {
            self.save_full_rewrite_flat(encryption, options.strip)
        }
    }

    /// Whether the file is encrypted (its objects are decrypted as they are read).
    pub fn is_encrypted(&self) -> bool {
        self.decryptor.is_some()
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw
    }

    pub fn revisions(&self) -> &[Revision] {
        &self.revisions
    }

    pub fn latest_revision_index(&self) -> usize {
        self.revisions.len() - 1
    }

    /// Resolve an object as it existed at `revision_index` (ignoring pending `dirty` edits).
    pub fn resolve_at(&mut self, id: ObjectId, revision_index: usize) -> Result<CosObj> {
        if revision_index >= self.revisions.len() {
            return Err(Error::new("revision index out of range"));
        }
        if let Some(cached) = self.cache.get(&(revision_index, id)) {
            return Ok(cached.clone());
        }

        let mut found = None;
        for rev in self.revisions[..=revision_index].iter().rev() {
            if let Some(&entry) = rev.entries.get(&id.num) {
                found = Some(entry);
                break;
            }
        }

        let obj = match found {
            None | Some(XrefEntry::Free { .. }) => CosObj::Null,
            Some(XrefEntry::InUse { offset, generation }) => {
                if generation != id.generation {
                    CosObj::Null
                } else {
                    let (parsed_id, mut parsed_obj) = parse_indirect_object(&self.raw, offset, 0)?;
                    if parsed_id != id {
                        return Err(Error::new(format!(
                            "xref offset {} pointed to {} {} obj instead of {} {} obj",
                            offset, parsed_id.num, parsed_id.generation, id.num, id.generation
                        )));
                    }
                    // An encrypted file: the strings and the stream of an object stored on its own are encrypted
                    // with the object's key (those in an object stream are plain once the stream is decrypted).
                    if let Some(decryptor) = &self.decryptor
                        && self.encrypt_id != Some(id)
                    {
                        decrypt_strings(decryptor, id, &mut parsed_obj);
                        if let CosObj::Stream { dict, data } = &mut parsed_obj
                            && decryptor.encrypts_stream(dict)
                            && let StreamData::RawSlice { range, encoded } = data
                        {
                            let bytes = decryptor.decrypt_stream(id, self.raw.get(range.clone()).unwrap_or_default());
                            *data = StreamData::Owned { bytes, encoded: *encoded };
                        }
                    }
                    parsed_obj
                }
            }
            Some(XrefEntry::Compressed { obj_stm_num, index }) => {
                if id.generation != 0 {
                    CosObj::Null
                } else {
                    self.read_from_obj_stm(obj_stm_num, id.num, index, revision_index)?
                }
            }
        };

        self.cache.insert((revision_index, id), obj.clone());
        Ok(obj)
    }

    /// Resolve an object in the current working state (`dirty` overrides latest revision).
    pub fn resolve(&mut self, id: ObjectId) -> Result<CosObj> {
        if let Some(obj) = self.dirty.get(&id) {
            return Ok(obj.clone());
        }
        self.resolve_at(id, self.latest_revision_index())
    }

    /// Dereference `obj` if it is a `CosObj::Ref`, otherwise clone it as-is.
    pub fn deref(&mut self, obj: &CosObj) -> Result<CosObj> {
        match obj {
            CosObj::Ref(id) => self.resolve(*id),
            other => Ok(other.clone()),
        }
    }

    /// Return the document `/Root` catalog `(ObjectId, CosDict)`.
    pub fn catalog(&mut self) -> Result<(ObjectId, CosDict)> {
        let rev_idx = self.latest_revision_index();
        let root_id = self.revisions[rev_idx]
            .trailer
            .get_ref(b"Root")
            .ok_or_else(|| Error::new("trailer missing /Root catalog"))?;
        let obj = self.resolve(root_id)?;
        let dict = obj
            .as_dict()
            .cloned()
            .ok_or_else(|| Error::new("/Root catalog is not a dictionary"))?;
        Ok((root_id, dict))
    }

    /// Decode a stream's payload into plain bytes.
    pub fn decode_stream(&self, dict: &CosDict, data: &StreamData) -> Result<Vec<u8>> {
        decode_stream_bytes(dict, data, &self.raw)
    }

    /// Allocate a new indirect object in the pending `dirty` map.
    pub fn alloc_object(&mut self, obj: CosObj) -> ObjectId {
        let id = ObjectId::new(self.next_obj_num, 0);
        self.next_obj_num += 1;
        self.dirty.insert(id, obj);
        id
    }

    /// Stage a modification to an existing indirect object.
    pub fn set_object(&mut self, id: ObjectId, obj: CosObj) {
        if id.num >= self.next_obj_num {
            self.next_obj_num = id.num + 1;
        }
        self.dirty.insert(id, obj);
    }

    pub fn has_pending_edits(&self) -> bool {
        !self.dirty.is_empty()
    }

    /// List object numbers added or modified in revisions strictly after `after_rev`.
    pub fn changed_objects_after(&self, after_rev: usize) -> Vec<u32> {
        let mut nums: Vec<u32> = self.revisions[after_rev.saturating_add(1)..]
            .iter()
            .flat_map(|r| r.entries.keys().copied())
            .collect();
        nums.sort_unstable();
        nums.dedup();
        nums
    }

    /// Save the PDF using the requested [`SaveMode`].
    pub fn save(&mut self, mode: SaveMode) -> Result<Vec<u8>> {
        match mode {
            SaveMode::Incremental => self.save_incremental(),
            SaveMode::FullRewrite => self.save_full_rewrite(),
        }
    }

    fn save_incremental(&self) -> Result<Vec<u8>> {
        use std::io::Write as _;
        // The appended objects would have to be encrypted with the file's key; they are not.
        if self.decryptor.is_some() && !self.dirty.is_empty() {
            return Err(Error::new("an incremental update of an encrypted PDF is not supported"));
        }
        if self.dirty.is_empty() {
            return Ok(self.raw.to_vec());
        }

        // limit-ok: the file as it is in memory and a little more
        let mut out = Vec::with_capacity(self.raw.len() + 1024);
        out.extend_from_slice(&self.raw);
        if !out.ends_with(b"\n") && !out.ends_with(b"\r") {
            out.push(b'\n');
        }

        // limit-ok: one for each object changed (in memory)
        let mut new_entries: Vec<(ObjectId, usize)> = Vec::with_capacity(self.dirty.len());
        for (&id, obj) in &self.dirty {
            let offset = out.len();
            let _ = writeln!(out, "{} {} obj", id.num, id.generation);
            write_cos(obj, &self.raw, &mut out);
            out.extend_from_slice(b"\nendobj\n");
            new_entries.push((id, offset));
        }

        let xref_offset = out.len();
        out.extend_from_slice(b"xref\n");
        // Emit contiguous subsections for dirty objects.
        let mut idx = 0;
        while idx < new_entries.len() {
            let start = idx;
            while idx + 1 < new_entries.len()
                && new_entries[idx + 1].0.num == new_entries[idx].0.num + 1
            {
                idx += 1;
            }
            let count = idx - start + 1;
            let _ = writeln!(out, "{} {}", new_entries[start].0.num, count);
            for &(id, offset) in &new_entries[start..=idx] {
                let _ = writeln!(out, "{offset:010} {:05} n ", id.generation);
            }
            idx += 1;
        }

        let latest = &self.revisions[self.latest_revision_index()];
        let mut trailer = latest.trailer.clone();
        trailer.remove(b"Length");
        trailer.remove(b"Filter");
        trailer.remove(b"DecodeParms");
        trailer.remove(b"W");
        trailer.remove(b"Index");
        trailer.remove(b"Type");
        trailer.remove(b"XRefStm");
        trailer.set(b"Size".to_vec(), CosObj::Int(self.next_obj_num as i64));
        trailer.set(b"Prev".to_vec(), CosObj::Int(latest.xref_offset as i64));

        out.extend_from_slice(b"trailer\n");
        write_cos(&CosObj::Dict(trailer), &self.raw, &mut out);
        let _ = write!(out, "\nstartxref\n{xref_offset}\n%%EOF\n");
        Ok(out)
    }

    fn save_full_rewrite(&mut self) -> Result<Vec<u8>> {
        self.save_full_rewrite_with_options(None, RewriteOptions::default())
    }

    fn save_full_rewrite_flat(
        &mut self,
        encryption: Option<&Encryption>,
        strip: StripMetadataOptions,
    ) -> Result<Vec<u8>> {
        let latest_trailer = self.revisions[self.latest_revision_index()].trailer.clone();
        let root_id = latest_trailer.get_ref(b"Root");
        let names_dict_id = if strip.strip_embedded_files_and_js
            && let Some(rid) = root_id
        {
            self.resolve(rid)?
                .as_dict()
                .and_then(|d| d.get_ref(b"Names"))
        } else {
            None
        };

        let mut all_nums: Vec<u32> = self
            .revisions
            .iter()
            .flat_map(|r| r.entries.keys().copied())
            .chain(self.dirty.keys().map(|id| id.num))
            .filter(|&n| n > 0)
            .collect();
        all_nums.sort_unstable();
        all_nums.dedup();

        let mut objects: Vec<(ObjectId, CosObj)> = Vec::new();
        for num in all_nums {
            let id = self.latest_object_id(num);
            if strip.strip_info && latest_trailer.get_ref(b"Info") == Some(id) {
                continue;
            }
            let mut obj = self.resolve(id)?;
            if matches!(obj, CosObj::Null) {
                continue;
            }
            // Skip internal XRef/ObjStm objects when writing a flat xref table.
            if is_internal_xref_or_objstm(&obj) {
                continue;
            }
            if strip.is_any() {
                self.apply_strip_rules(&mut obj, Some(id) == root_id, Some(id) == names_dict_id, strip)?;
            }
            objects.push((id, obj));
        }

        let root_ref = latest_trailer.get(b"Root").cloned();
        let info_ref = if strip.strip_info {
            None
        } else {
            latest_trailer.get(b"Info").cloned()
        };
        self.emit_rewritten_pdf(objects, root_ref, info_ref, encryption)
    }

    fn save_full_rewrite_gc(
        &mut self,
        encryption: Option<&Encryption>,
        strip: StripMetadataOptions,
    ) -> Result<Vec<u8>> {
        let latest_trailer = self.revisions[self.latest_revision_index()].trailer.clone();
        let root_id = latest_trailer
            .get_ref(b"Root")
            .ok_or_else(|| Error::new("trailer missing /Root catalog"))?;
        let info_id = if strip.strip_info {
            None
        } else {
            latest_trailer.get_ref(b"Info")
        };

        // Pre-resolve Catalog's /Names indirect dict ID if present so we can strip /EmbeddedFiles & /JavaScript.
        let root_obj_check = self.resolve(root_id)?;
        if root_obj_check.as_dict().is_none() {
            return Err(Error::new("/Root catalog is not a dictionary"));
        }
        let mut names_dict_id = if strip.strip_embedded_files_and_js {
            root_obj_check.as_dict().and_then(|d| d.get_ref(b"Names"))
        } else {
            None
        };

        // Iterative BFS reachability traversal starting strictly from /Root (and /Info if kept).
        // Metadata stripping runs on each resolved object *before* scanning its child references so
        // stripped subtrees (/Metadata, /StructTreeRoot, /Outlines, /PieceInfo, /Thumb, /EmbeddedFiles,
        // /JavaScript, etc.) are never visited and leave zero bytes in the output.
        let mut queue: VecDeque<ObjectId> = VecDeque::new();
        let mut seen: HashSet<ObjectId> = HashSet::new();
        let mut remap: HashMap<ObjectId, u32> = HashMap::new();
        let mut collected: Vec<(u32, CosObj)> = Vec::new();
        let mut child_refs: Vec<ObjectId> = Vec::new();

        seen.insert(root_id);
        queue.push_back(root_id);
        if let Some(iid) = info_id
            && seen.insert(iid)
        {
            queue.push_back(iid);
        }

        let mut next_new_num = 1u32;
        while let Some(old_id) = queue.pop_front() {
            if old_id.num == 0 {
                continue;
            }
            let mut obj = self.resolve(old_id)?;
            if matches!(obj, CosObj::Null) || is_internal_xref_or_objstm(&obj) {
                continue;
            }
            let is_root = old_id == root_id;
            let is_names_dict = names_dict_id == Some(old_id);
            if strip.is_any() {
                self.apply_strip_rules(&mut obj, is_root, is_names_dict, strip)?;
                if is_root && obj.as_dict().and_then(|d| d.get(b"Names")).is_none() {
                    names_dict_id = None;
                }
            }

            let new_num = next_new_num;
            next_new_num = next_new_num
                .checked_add(1)
                .ok_or_else(|| Error::new("PDF object count overflow during GC rewrite"))?;
            remap.insert(old_id, new_num);

            child_refs.clear();
            collect_refs(&obj, &mut child_refs);
            for &child_id in &child_refs {
                if child_id.num > 0 && seen.insert(child_id) {
                    queue.push_back(child_id);
                }
            }
            collected.push((new_num, obj));
        }

        let new_root_num = *remap
            .get(&root_id)
            .ok_or_else(|| Error::new("/Root catalog could not be collected during GC"))?;
        let root_ref = Some(CosObj::Ref(ObjectId::new(new_root_num, 0)));
        let info_ref = info_id
            .and_then(|iid| remap.get(&iid).copied())
            .map(|new_num| CosObj::Ref(ObjectId::new(new_num, 0)));

        let mut objects: Vec<(ObjectId, CosObj)> = Vec::new();
        for (new_num, mut obj) in collected {
            remap_refs(&mut obj, &remap);
            objects.push((ObjectId::new(new_num, 0), obj));
        }

        self.emit_rewritten_pdf(objects, root_ref, info_ref, encryption)
    }

    /// Apply configured metadata stripping rules to a cloned `CosObj` prior to GC / emission.
    fn apply_strip_rules(
        &mut self,
        obj: &mut CosObj,
        is_root: bool,
        is_names_dict: bool,
        strip: StripMetadataOptions,
    ) -> Result<()> {
        if is_root {
            if let Some(root_dict) = obj.as_dict_mut() {
                if strip.strip_struct_tree {
                    root_dict.remove(b"StructTreeRoot");
                    root_dict.remove(b"MarkInfo");
                }
                if strip.strip_outlines {
                    root_dict.remove(b"Outlines");
                }
                if strip.strip_page_labels {
                    root_dict.remove(b"PageLabels");
                }
                if strip.strip_embedded_files_and_js {
                    // Handle inline or indirect /Names dictionary.
                    match root_dict.get(b"Names").cloned() {
                        Some(CosObj::Dict(mut names)) => {
                            names.remove(b"EmbeddedFiles");
                            names.remove(b"JavaScript");
                            if strip.strip_xmp_metadata {
                                names.remove(b"Metadata");
                            }
                            if strip.strip_piece_info {
                                names.remove(b"PieceInfo");
                            }
                            if names.entries().is_empty() {
                                root_dict.remove(b"Names");
                            } else {
                                root_dict.set(b"Names".to_vec(), CosObj::Dict(names));
                            }
                        }
                        Some(CosObj::Ref(names_id)) => {
                            let resolved = self.resolve(names_id)?;
                            if let Some(mut names) = resolved.as_dict().cloned() {
                                names.remove(b"EmbeddedFiles");
                                names.remove(b"JavaScript");
                                if strip.strip_xmp_metadata {
                                    names.remove(b"Metadata");
                                }
                                if strip.strip_piece_info {
                                    names.remove(b"PieceInfo");
                                }
                                if names.entries().is_empty() {
                                    root_dict.remove(b"Names");
                                }
                            }
                        }
                        _ => {}
                    }
                    // Drop /OpenAction if it is a JavaScript action (preserving normal page destinations).
                    let is_js_open_action = match root_dict.get(b"OpenAction").cloned() {
                        Some(CosObj::Dict(act)) => act.get_name(b"S") == Some(b"JavaScript"),
                        Some(CosObj::Ref(act_id)) => self
                            .resolve(act_id)?
                            .as_dict()
                            .is_some_and(|d| d.get_name(b"S") == Some(b"JavaScript")),
                        _ => false,
                    };
                    if is_js_open_action {
                        root_dict.remove(b"OpenAction");
                    }
                }
            }
        }
        if is_names_dict && strip.strip_embedded_files_and_js
            && let Some(names_dict) = obj.as_dict_mut()
        {
            names_dict.remove(b"EmbeddedFiles");
            names_dict.remove(b"JavaScript");
        }

        // Iteratively strip per-dictionary keys (/Metadata, /PieceInfo, /StructParents, /StructParent, /Thumb)
        // across the object and any nested inline dictionaries/arrays (zero Rust stack recursion).
        let mut stack: Vec<&mut CosObj> = vec![obj];
        while let Some(cur) = stack.pop() {
            match cur {
                CosObj::Dict(d) | CosObj::Stream { dict: d, .. } => {
                    if strip.strip_xmp_metadata {
                        d.remove(b"Metadata");
                    }
                    if strip.strip_piece_info {
                        d.remove(b"PieceInfo");
                    }
                    if strip.strip_struct_tree {
                        d.remove(b"StructParents");
                        d.remove(b"StructParent");
                    }
                    if strip.strip_thumbnails && d.get_name(b"Type") == Some(b"Page") {
                        d.remove(b"Thumb");
                    }
                    for v in d.values_mut() {
                        if matches!(v, CosObj::Dict(_) | CosObj::Array(_) | CosObj::Stream { .. }) {
                            stack.push(v);
                        }
                    }
                }
                CosObj::Array(arr) => {
                    for v in arr.iter_mut() {
                        if matches!(v, CosObj::Dict(_) | CosObj::Array(_) | CosObj::Stream { .. }) {
                            stack.push(v);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn emit_rewritten_pdf(
        &self,
        objects: Vec<(ObjectId, CosObj)>,
        root_ref: Option<CosObj>,
        info_ref: Option<CosObj>,
        encryption: Option<&Encryption>,
    ) -> Result<Vec<u8>> {
        use std::io::Write as _;

        // limit-ok: sized by the file's own length, which the caller already holds in memory
        let mut out = Vec::with_capacity(self.raw.len());
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");

        let mut offsets: BTreeMap<u32, (u16, usize)> = BTreeMap::new();
        for (id, obj) in objects {
            let obj = match encryption {
                Some(encryption) => encrypt_object(&encryption.decryptor, id, obj, &self.raw)?,
                None => obj,
            };
            let offset = out.len();
            let _ = writeln!(out, "{} {} obj", id.num, id.generation);
            write_cos(&obj, &self.raw, &mut out);
            out.extend_from_slice(b"\nendobj\n");
            offsets.insert(id.num, (id.generation, offset));
        }

        let mut encrypt_ref = None;
        if let Some(encryption) = encryption {
            let num = offsets.keys().next_back().copied().unwrap_or(0) + 1;
            let offset = out.len();
            let _ = writeln!(out, "{num} 0 obj");
            write_cos(&CosObj::Dict(encryption.dict.clone()), &self.raw, &mut out);
            out.extend_from_slice(b"\nendobj\n");
            offsets.insert(num, (0, offset));
            encrypt_ref = Some(ObjectId::new(num, 0));
        }
        let max_num = offsets.keys().next_back().copied().unwrap_or(0) + 1;
        let xref_offset = out.len();
        let _ = writeln!(out, "xref\n0 {max_num}");
        out.extend_from_slice(b"0000000000 65535 f \n");
        for num in 1..max_num {
            if let Some(&(generation, offset)) = offsets.get(&num) {
                let _ = writeln!(out, "{offset:010} {generation:05} n ");
            } else {
                out.extend_from_slice(b"0000000000 00000 f \n");
            }
        }

        let mut trailer = CosDict::new();
        trailer.set(b"Size".to_vec(), CosObj::Int(max_num as i64));
        if let Some(root) = root_ref {
            trailer.set(b"Root".to_vec(), root);
        }
        if let Some(info) = info_ref {
            trailer.set(b"Info".to_vec(), info);
        }
        if let (Some(encryption), Some(id)) = (encryption, encrypt_ref) {
            trailer.set(b"Encrypt".to_vec(), CosObj::Ref(id));
            if let Some(file_id) = &encryption.id {
                trailer.set(b"ID".to_vec(), file_id.clone());
            }
        }
        out.extend_from_slice(b"trailer\n");
        write_cos(&CosObj::Dict(trailer), &self.raw, &mut out);
        let _ = write!(out, "\nstartxref\n{xref_offset}\n%%EOF\n");
        Ok(out)
    }

    fn latest_object_id(&self, num: u32) -> ObjectId {
        if let Some(id) = self.dirty.keys().rfind(|id| id.num == num) {
            return *id;
        }
        for rev in self.revisions.iter().rev() {
            if let Some(entry) = rev.entries.get(&num) {
                let generation = match entry {
                    XrefEntry::InUse { generation, .. } | XrefEntry::Free { generation, .. } => {
                        *generation
                    }
                    XrefEntry::Compressed { .. } => 0,
                };
                return ObjectId::new(num, generation);
            }
        }
        ObjectId::new(num, 0)
    }

    fn read_from_obj_stm(
        &mut self,
        obj_stm_num: u32,
        target_num: u32,
        _expected_index: u16,
        revision_index: usize,
    ) -> Result<CosObj> {
        let stm_obj = self.resolve_at(ObjectId::new(obj_stm_num, 0), revision_index)?;
        let CosObj::Stream { dict, data } = stm_obj else {
            return Err(Error::new("compressed object container is not a stream"));
        };
        let bytes = decode_stream_bytes(&dict, &data, &self.raw)?;
        let count = dict.get_int(b"N").unwrap_or(0).max(0) as usize;
        let first = dict.get_int(b"First").unwrap_or(0).max(0) as usize;

        let mut head = Lexer::new(&bytes, 0);
        for _ in 0..count {
            let Token::Obj(CosObj::Int(n)) = head.next_token()? else {
                break;
            };
            let Token::Obj(CosObj::Int(rel_off)) = head.next_token()? else {
                break;
            };
            if n as u32 == target_num {
                let mut body = Lexer::new(&bytes, first + rel_off.max(0) as usize);
                if let Token::Obj(obj) = body.next_token()? {
                    return Ok(obj);
                }
            }
        }
        Ok(CosObj::Null)
    }
}

/// Whether `obj` is an internal PDF cross-reference or object stream omitted from flat rewrites.
fn is_internal_xref_or_objstm(obj: &CosObj) -> bool {
    obj.as_dict()
        .is_some_and(|d| matches!(d.get_name(b"Type"), Some(b"XRef" | b"ObjStm")))
}

/// Iteratively collect every `CosObj::Ref` inside `obj` in deterministic traversal order (zero recursion).
///
/// For `CosObj::Stream`, `/Length` is skipped because `write_cos` always emits `/Length` as a direct
/// integer; traversing an indirect `/Length N 0 R` would otherwise emit an unreferenced orphan object.
fn collect_refs(obj: &CosObj, out: &mut Vec<ObjectId>) {
    let mut stack: Vec<&CosObj> = vec![obj];
    while let Some(cur) = stack.pop() {
        match cur {
            CosObj::Ref(id) => out.push(*id),
            CosObj::Array(arr) => {
                for item in arr.iter().rev() {
                    stack.push(item);
                }
            }
            CosObj::Dict(d) => {
                for (_, val) in d.entries().iter().rev() {
                    stack.push(val);
                }
            }
            CosObj::Stream { dict, .. } => {
                for (k, val) in dict.entries().iter().rev() {
                    if k.as_slice() != b"Length" {
                        stack.push(val);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Iteratively rewrite every `CosObj::Ref` inside `obj` using `remap`; unmapped refs become `CosObj::Null`.
fn remap_refs(obj: &mut CosObj, remap: &HashMap<ObjectId, u32>) {
    let mut stack: Vec<&mut CosObj> = vec![obj];
    while let Some(cur) = stack.pop() {
        match cur {
            CosObj::Ref(old) => {
                if let Some(&new_num) = remap.get(old) {
                    *old = ObjectId::new(new_num, 0);
                } else {
                    *cur = CosObj::Null;
                }
            }
            CosObj::Array(arr) => {
                for item in arr.iter_mut() {
                    stack.push(item);
                }
            }
            CosObj::Dict(d) | CosObj::Stream { dict: d, .. } => {
                for val in d.values_mut() {
                    stack.push(val);
                }
            }
            _ => {}
        }
    }
}

/// The object `obj` of `id` with its strings and its stream encrypted (the stream's bytes are the ones the file has, still filtered).
fn encrypt_object(decryptor: &Decryptor, id: ObjectId, mut obj: CosObj, raw: &[u8]) -> Result<CosObj> {
    if let CosObj::Stream { dict, data } = &mut obj {
        let encrypted_stream = decryptor.encrypts_stream(dict);
        let (bytes, encoded) = match data {
            StreamData::RawSlice { range, encoded } => (raw.get(range.clone()).unwrap_or_default().to_vec(), *encoded),
            StreamData::Owned { bytes, encoded } => (std::mem::take(bytes), *encoded),
        };
        let bytes = if encrypted_stream { decryptor.encrypt_stream(id, &bytes) } else { bytes };
        *data = StreamData::Owned { bytes, encoded };
    }
    crate::crypt::encrypt_strings(decryptor, id, &mut obj)?;
    Ok(obj)
}
