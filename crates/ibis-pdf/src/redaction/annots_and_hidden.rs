// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Annotation removal, `/AcroForm` `/V`/`/DV` cleanup, digital signature stripping (R8, R15),
//! and hidden document structures (OCG OFF layers, `/ActualText`/`/Alt`/`/E`, `/AF`, `/AA`: R9).

use std::collections::HashSet;

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, MAX_OBJECT_DEPTH, ObjectId};
use crate::redaction::content::{ContentOp, RectF64};
use crate::scene::PageInfo;
use crate::signature::inspect_signatures;
use crate::Result;

/// Summary of annotations, form fields, and signatures cleaned during redaction.
#[derive(Clone, Debug, Default)]
pub struct CleanupSummary {
    pub removed_annotations: usize,
    pub cleared_form_fields: usize,
    pub signatures_invalidated: bool,
    pub invalidated_signature_fields: Vec<String>,
}

/// Collect the set of Optional Content Group (`ObjectId`)s that are OFF in the document's default
/// `/OCProperties /D` configuration (ISO 32000-1 §8.11.4.2).
pub fn collect_off_ocgs(container: &mut PdfContainer) -> Result<HashSet<ObjectId>> {
    let (_, catalog) = container.catalog()?;
    let Some(ocp_val) = catalog.get(b"OCProperties").cloned() else {
        return Ok(HashSet::new());
    };
    let ocp_obj = container.deref(&ocp_val)?;
    let Some(ocp_dict) = ocp_obj.as_dict() else {
        return Ok(HashSet::new());
    };

    let mut all_ocgs: HashSet<ObjectId> = HashSet::new();
    if let Some(ocgs_val) = ocp_dict.get(b"OCGs").cloned() {
        let resolved = container.deref(&ocgs_val)?;
        if let Some(arr) = resolved.as_array() {
            for item in arr {
                if let Some(id) = item.as_ref() {
                    all_ocgs.insert(id);
                }
            }
        }
    }

    let Some(d_val) = ocp_dict.get(b"D").cloned() else {
        return Ok(HashSet::new());
    };
    let d_obj = container.deref(&d_val)?;
    let Some(d_dict) = d_obj.as_dict() else {
        return Ok(HashSet::new());
    };

    let base_off = d_dict.get_name(b"BaseState") == Some(b"OFF");
    let mut off_set: HashSet<ObjectId> = if base_off { all_ocgs } else { HashSet::new() };

    if let Some(off_val) = d_dict.get(b"OFF").cloned() {
        let resolved = container.deref(&off_val)?;
        if let Some(arr) = resolved.as_array() {
            for item in arr {
                if let Some(id) = item.as_ref() {
                    off_set.insert(id);
                }
            }
        }
    }
    if base_off
        && let Some(on_val) = d_dict.get(b"ON").cloned()
    {
        let resolved = container.deref(&on_val)?;
        if let Some(arr) = resolved.as_array() {
            for item in arr {
                if let Some(id) = item.as_ref() {
                    off_set.remove(&id);
                }
            }
        }
    }

    Ok(off_set)
}

/// Check whether an `/OC` object reference (an OCG or OCMD) evaluates to hidden under `off_ocgs`.
pub fn is_oc_obj_hidden(
    container: &mut PdfContainer,
    oc_obj: &CosObj,
    off_ocgs: &HashSet<ObjectId>,
) -> Result<bool> {
    if off_ocgs.is_empty() {
        return Ok(false);
    }
    if let CosObj::Ref(id) = oc_obj
        && off_ocgs.contains(id)
    {
        return Ok(true);
    }
    let resolved = container.deref(oc_obj)?;
    let Some(dict) = resolved.as_dict() else {
        return Ok(false);
    };
    if dict.get_name(b"Type") == Some(b"OCMD") {
        let policy = dict.get_name(b"P").unwrap_or(b"AnyOn");
        let mut refs: Vec<ObjectId> = Vec::new();
        if let Some(ocgs) = dict.get(b"OCGs").cloned() {
            match ocgs {
                CosObj::Ref(id) => refs.push(id),
                CosObj::Array(arr) => {
                    for item in arr {
                        if let Some(id) = item.as_ref() {
                            refs.push(id);
                        }
                    }
                }
                _ => {}
            }
        }
        if refs.is_empty() {
            return Ok(false);
        }
        let visible = match policy {
            b"AllOn" => refs.iter().all(|id| !off_ocgs.contains(id)),
            b"AnyOff" => refs.iter().any(|id| off_ocgs.contains(id)),
            b"AllOff" => refs.iter().all(|id| off_ocgs.contains(id)),
            _ => refs.iter().any(|id| !off_ocgs.contains(id)), // AnyOn
        };
        return Ok(!visible);
    }
    Ok(false)
}

/// Strip hidden OCG `BDC ... EMC` blocks and `/ActualText` / `/Alt` / `/E` properties from a content
/// stream's operators. Returns `(filtered_ops, changed)`.
pub fn strip_hidden_marked_content(
    container: &mut PdfContainer,
    ops: Vec<ContentOp>,
    properties_dict: Option<&CosDict>,
    off_ocgs: &HashSet<ObjectId>,
    strip_actual_text: bool,
) -> Result<(Vec<ContentOp>, bool)> {
    // limit-ok: bounded by ops already decoded in memory (capped by MAX_CONTENT_OPS)
    let mut out = Vec::with_capacity(ops.len());
    let mut changed = false;
    // Stack of booleans: `true` means this marked-content block is inside an OFF OCG and dropped.
    let mut mc_drop_stack: Vec<bool> = Vec::new();

    for mut op in ops {
        let dropping = mc_drop_stack.iter().any(|&d| d);
        match op.operator.as_slice() {
            b"BMC" => {
                mc_drop_stack.push(dropping);
                if !dropping {
                    out.push(op);
                } else {
                    changed = true;
                }
            }
            b"BDC" => {
                let mut drop_this = dropping;
                if !drop_this
                    && !off_ocgs.is_empty()
                    && op.operands.len() >= 2
                    && matches!(&op.operands[0], CosObj::Name(tag) if tag.as_slice() == b"OC")
                {
                    let oc_target = match &op.operands[1] {
                        CosObj::Name(prop_name) => {
                            properties_dict.and_then(|p| p.get(prop_name)).cloned()
                        }
                        other => Some(other.clone()),
                    };
                    if let Some(target) = oc_target
                        && is_oc_obj_hidden(container, &target, off_ocgs)?
                    {
                        drop_this = true;
                    }
                }
                mc_drop_stack.push(drop_this);
                if drop_this {
                    changed = true;
                    continue;
                }
                if strip_actual_text
                    && op.operands.len() >= 2
                    && let CosObj::Dict(ref mut props) = op.operands[1]
                {
                    for key in [b"ActualText".as_slice(), b"Alt".as_slice(), b"E".as_slice()] {
                        if props.remove(key).is_some() {
                            changed = true;
                        }
                    }
                }
                out.push(op);
            }
            b"EMC" => {
                let was_dropped = mc_drop_stack.pop().unwrap_or(false);
                if !was_dropped {
                    out.push(op);
                } else {
                    changed = true;
                }
            }
            _ => {
                if dropping {
                    changed = true;
                } else {
                    out.push(op);
                }
            }
        }
    }
    Ok((out, changed))
}

/// Remove `/ActualText`, `/Alt`, `/E` from a `/Resources /Properties` dictionary (cloning if indirect).
pub fn sanitize_properties_in_resources(
    container: &mut PdfContainer,
    resources: &mut CosDict,
) -> Result<bool> {
    let Some(props_val) = resources.get(b"Properties").cloned() else {
        return Ok(false);
    };
    let resolved = container.deref(&props_val)?;
    let Some(mut props_dict) = resolved.as_dict().cloned() else {
        return Ok(false);
    };
    let mut changed = false;
    let keys: Vec<Vec<u8>> = props_dict.entries().iter().map(|(k, _)| k.clone()).collect();
    for key in keys {
        if let Some(entry_val) = props_dict.get(&key).cloned() {
            let entry_resolved = container.deref(&entry_val)?;
            if let Some(mut entry_dict) = entry_resolved.as_dict().cloned() {
                let mut entry_changed = false;
                for secret_key in [b"ActualText".as_slice(), b"Alt".as_slice(), b"E".as_slice()] {
                    if entry_dict.remove(secret_key).is_some() {
                        entry_changed = true;
                    }
                }
                if entry_changed {
                    changed = true;
                    let new_entry_id = container.alloc_object(CosObj::Dict(entry_dict));
                    props_dict.set(key, CosObj::Ref(new_entry_id));
                }
            }
        }
    }
    if changed {
        let new_props_id = container.alloc_object(CosObj::Dict(props_dict));
        resources.set(b"Properties".to_vec(), CosObj::Ref(new_props_id));
    }
    Ok(changed)
}

/// Remove intersecting `/Annots` from pages, clear redacted `/AcroForm` field values (`/V`/`/DV`),
/// strip digital signature `/Sig` values (`/V`/`/Contents`), and strip Catalog `/OCProperties`,
/// `/AF`, `/Perms`, `/AA` (R8, R9, R15).
pub fn cleanup_annotations_forms_signatures_and_catalog(
    container: &mut PdfContainer,
    pages: &[PageInfo],
    page_rects: &[Vec<RectF64>],
    off_ocgs: &HashSet<ObjectId>,
    strip_hidden: bool,
) -> Result<CleanupSummary> {
    let mut summary = CleanupSummary::default();

    // 1. Inspect digital signatures before stripping so caller receives invalidation notice (R15).
    if let Ok(records) = inspect_signatures(container) {
        for rec in records {
            summary.signatures_invalidated = true;
            if !rec.field_name.is_empty()
                && !summary.invalidated_signature_fields.contains(&rec.field_name)
            {
                summary.invalidated_signature_fields.push(rec.field_name);
            }
        }
    }

    // 2. Filter `/Annots` on every page (removing intersecting annotations + hidden-OCG annotations).
    let mut removed_widget_ids: HashSet<ObjectId> = HashSet::new();
    let mut touched_parent_ids: HashSet<ObjectId> = HashSet::new();

    for (page_idx, page) in pages.iter().enumerate() {
        let rects = page_rects.get(page_idx).map(Vec::as_slice).unwrap_or(&[]);
        let page_obj = container.resolve(page.object_id)?;
        let Some(mut page_dict) = page_obj.as_dict().cloned() else {
            continue;
        };

        let mut page_changed = false;
        if strip_hidden {
            if page_dict.remove(b"AA").is_some() {
                page_changed = true;
            }
            if page_dict.remove(b"AF").is_some() {
                page_changed = true;
            }
        }

        if let Some(annots_val) = page_dict.get(b"Annots").cloned() {
            let resolved_annots = container.deref(&annots_val)?;
            if let Some(arr) = resolved_annots.as_array() {
                // limit-ok: bounded by /Annots array already parsed in memory
                let mut kept: Vec<CosObj> = Vec::with_capacity(arr.len());
                let mut annots_changed = false;

                for item in arr {
                    let annot_id = item.as_ref();
                    let annot_resolved = container.deref(item)?;
                    let Some(annot_dict) = annot_resolved.as_dict() else {
                        kept.push(item.clone());
                        continue;
                    };

                    let rect_hit = parse_annot_rect(annot_dict)
                        .is_some_and(|ar| rects.iter().any(|r| ar.intersects(*r)));
                    let oc_hidden = strip_hidden
                        && annot_dict
                            .get(b"OC")
                            .is_some_and(|oc| is_oc_obj_hidden(container, oc, off_ocgs).unwrap_or(false));
                    let is_sig_widget = annot_dict.get_name(b"FT") == Some(b"Sig");

                    if rect_hit || oc_hidden {
                        annots_changed = true;
                        summary.removed_annotations += 1;
                        if let Some(id) = annot_id {
                            removed_widget_ids.insert(id);
                        }
                        if let Some(parent_id) = annot_dict.get_ref(b"Parent") {
                            touched_parent_ids.insert(parent_id);
                        }
                        continue;
                    }

                    if is_sig_widget && annot_dict.get(b"V").is_some() {
                        // Strip signature value and appearance from non-overlapping signature widget too (R15).
                        summary.signatures_invalidated = true;
                        if let Some(CosObj::Str(t)) = annot_dict.get(b"T") {
                            let name = t.to_text_lossy();
                            if !name.is_empty() && !summary.invalidated_signature_fields.contains(&name) {
                                summary.invalidated_signature_fields.push(name);
                            }
                        }
                        let mut clean_sig = annot_dict.clone();
                        clean_sig.remove(b"V");
                        clean_sig.remove(b"AP");
                        clean_sig.remove(b"Lock");
                        if let Some(id) = annot_id {
                            container.set_object(id, CosObj::Dict(clean_sig));
                        } else {
                            kept.push(CosObj::Dict(clean_sig));
                            annots_changed = true;
                            continue;
                        }
                    }

                    kept.push(item.clone());
                }

                if annots_changed {
                    page_changed = true;
                    if kept.is_empty() {
                        page_dict.remove(b"Annots");
                    } else {
                        page_dict.set(b"Annots".to_vec(), CosObj::Array(kept));
                    }
                }
            }
        }

        if page_changed {
            container.set_object(page.object_id, CosObj::Dict(page_dict));
        }
    }

    // 3. Clean `/AcroForm` fields: remove values (`/V`, `/DV`, `/RV`, `/AP`, `/AS`) for redacted
    //    widgets/parents AND strip all `/FT /Sig` signature dictionaries (`/V`/`/Contents`) (R8, R15).
    let (catalog_id, mut catalog) = container.catalog()?;
    let mut catalog_changed = false;

    if let Some(acro_val) = catalog.get(b"AcroForm").cloned() {
        let acro_id = acro_val.as_ref();
        let acro_resolved = container.deref(&acro_val)?;
        if let Some(mut acro_dict) = acro_resolved.as_dict().cloned() {
            let mut acro_changed = false;
            if let Some(fields_val) = acro_dict.get(b"Fields").cloned() {
                let fields_resolved = container.deref(&fields_val)?;
                if let Some(fields_arr) = fields_resolved.as_array() {
                    // limit-ok: bounded by /Fields array already parsed in memory
                    let mut new_fields = Vec::with_capacity(fields_arr.len());
                    for field_item in fields_arr {
                        if let Some(cleaned) = clean_form_field(
                            container,
                            field_item,
                            &removed_widget_ids,
                            &touched_parent_ids,
                            &mut summary,
                            0,
                        )? {
                            new_fields.push(cleaned);
                        } else {
                            acro_changed = true;
                        }
                    }
                    if new_fields != fields_arr {
                        acro_changed = true;
                        acro_dict.set(b"Fields".to_vec(), CosObj::Array(new_fields));
                    }
                }
            }
            if summary.signatures_invalidated && acro_dict.remove(b"SigFlags").is_some() {
                acro_changed = true;
            }
            // Drop XFA streams if any exist when stripping hidden data, as XFA duplicates form values.
            if strip_hidden && acro_dict.remove(b"XFA").is_some() {
                acro_changed = true;
            }
            if acro_changed {
                let fields_empty = acro_dict
                    .get_array(b"Fields")
                    .is_some_and(|a| a.is_empty());
                if fields_empty {
                    catalog.remove(b"AcroForm");
                    catalog_changed = true;
                } else if let Some(id) = acro_id {
                    container.set_object(id, CosObj::Dict(acro_dict));
                } else {
                    catalog.set(b"AcroForm".to_vec(), CosObj::Dict(acro_dict));
                    catalog_changed = true;
                }
            }
        }
    }

    // 4. Strip Catalog-level hidden entries: `/OCProperties`, `/Perms`, `/AF`, `/AA`, `/Legal`.
    if strip_hidden {
        for key in [
            b"OCProperties".as_slice(),
            b"Perms".as_slice(),
            b"AF".as_slice(),
            b"AA".as_slice(),
            b"Legal".as_slice(),
        ] {
            if catalog.remove(key).is_some() {
                catalog_changed = true;
            }
        }
    } else if summary.signatures_invalidated && catalog.remove(b"Perms").is_some() {
        catalog_changed = true;
    }

    if catalog_changed {
        container.set_object(catalog_id, CosObj::Dict(catalog));
    }

    Ok(summary)
}

fn clean_form_field(
    container: &mut PdfContainer,
    field_obj: &CosObj,
    removed_widgets: &HashSet<ObjectId>,
    touched_parents: &HashSet<ObjectId>,
    summary: &mut CleanupSummary,
    depth: usize,
) -> Result<Option<CosObj>> {
    if depth > MAX_OBJECT_DEPTH {
        return Ok(Some(field_obj.clone()));
    }
    let field_id = field_obj.as_ref();
    if let Some(id) = field_id
        && removed_widgets.contains(&id)
    {
        // Widget was redacted: strip its `/V`/`/DV` before dropping the reference so GC drops everything cleanly.
        if let Ok(resolved) = container.resolve(id)
            && let Some(mut d) = resolved.as_dict().cloned()
        {
            d.remove(b"V");
            d.remove(b"DV");
            d.remove(b"RV");
            d.remove(b"AP");
            d.remove(b"AS");
            container.set_object(id, CosObj::Dict(d));
        }
        summary.cleared_form_fields += 1;
        return Ok(None);
    }

    let resolved = container.deref(field_obj)?;
    let Some(mut dict) = resolved.as_dict().cloned() else {
        return Ok(Some(field_obj.clone()));
    };

    let mut changed = false;

    // Strip any signature field `/FT /Sig` value (`/V` & `/Contents`) unconditionally (R15).
    if dict.get_name(b"FT") == Some(b"Sig") {
        let had_sig = dict.get(b"V").is_some();
        if had_sig {
            summary.signatures_invalidated = true;
            if let Some(CosObj::Str(t)) = dict.get(b"T") {
                let name = t.to_text_lossy();
                if !name.is_empty() && !summary.invalidated_signature_fields.contains(&name) {
                    summary.invalidated_signature_fields.push(name);
                }
            }
        }
        for k in [b"V".as_slice(), b"DV".as_slice(), b"AP".as_slice(), b"Lock".as_slice()] {
            if dict.remove(k).is_some() {
                changed = true;
            }
        }
    }

    // Recursively clean `/Kids`.
    let mut had_kids = false;
    let mut any_kid_removed = false;
    let mut remaining_kids = Vec::new();
    if let Some(kids_val) = dict.get(b"Kids").cloned() {
        let kids_resolved = container.deref(&kids_val)?;
        if let Some(kids_arr) = kids_resolved.as_array() {
            had_kids = true;
            for kid in kids_arr {
                if let Some(kept_kid) = clean_form_field(
                    container,
                    kid,
                    removed_widgets,
                    touched_parents,
                    summary,
                    depth + 1,
                )? {
                    remaining_kids.push(kept_kid);
                } else {
                    any_kid_removed = true;
                    changed = true;
                }
            }
            if any_kid_removed {
                dict.set(b"Kids".to_vec(), CosObj::Array(remaining_kids.clone()));
            }
        }
    }

    let is_touched_parent =
        field_id.is_some_and(|id| touched_parents.contains(&id)) || any_kid_removed;
    if is_touched_parent {
        let mut cleared_any = false;
        for k in [
            b"V".as_slice(),
            b"DV".as_slice(),
            b"RV".as_slice(),
            b"AP".as_slice(),
            b"AS".as_slice(),
        ] {
            if dict.remove(k).is_some() {
                cleared_any = true;
                changed = true;
            }
        }
        if cleared_any {
            summary.cleared_form_fields += 1;
        }
    }

    if had_kids && remaining_kids.is_empty() {
        if let Some(id) = field_id {
            container.set_object(id, CosObj::Dict(dict));
        }
        return Ok(None);
    }

    if changed {
        if let Some(id) = field_id {
            container.set_object(id, CosObj::Dict(dict));
            Ok(Some(CosObj::Ref(id)))
        } else {
            Ok(Some(CosObj::Dict(dict)))
        }
    } else {
        Ok(Some(field_obj.clone()))
    }
}

fn parse_annot_rect(dict: &CosDict) -> Option<RectF64> {
    let arr = dict.get_array(b"Rect")?;
    if arr.len() != 4 {
        return None;
    }
    Some(RectF64::normalized(
        arr[0].as_f64()?,
        arr[1].as_f64()?,
        arr[2].as_f64()?,
        arr[3].as_f64()?,
    ))
}
