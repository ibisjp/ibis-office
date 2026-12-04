// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 A01: pictures and page scenes are kept by one component (`ibis_office_pdf::cache`), not by a map of each viewer. A map from a key to a picture (`RenderImage`,
//! `Image`) or to a page scene, anywhere in the crates, is either that component's or carries a `// image-cache-ok: <reason>` on its line or the line above it.
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && name != "tests" {
                rust_files(&path, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

#[test]
fn a_map_of_pictures_or_scenes_is_the_shared_cache_or_says_why_not() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut offenders = Vec::new();
    for file in files {
        if file.ends_with("ibis-office-pdf/src/cache.rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let is_map = line.contains("HashMap<") && (line.contains("RenderImage") || line.contains("Arc<Image>") || line.contains("Arc<PageScene>"));
            let excused = line.contains("image-cache-ok") || (i > 0 && lines[i - 1].contains("image-cache-ok"));
            if is_map && !excused {
                offenders.push(format!("{}:{}", file.display(), i + 1));
            }
        }
    }
    assert!(offenders.is_empty(), "maps of pictures or scenes outside the shared cache, without an `image-cache-ok` reason: {offenders:?}");
}

/// #323 B01: a picture is made (`RenderImage::new`, `Image::from_bytes`, `Image::from_shared`) in the crates of the pictures of a document (`ibis-office-render`,
/// `ibis-office-pdf`) only where the picture goes into the shared picture cache (`ibis_office_base::picture_cache`) or is not kept: each such line says which
/// with a `// picture-source-ok: <reason>` on its line or the line above it (code under `#[cfg(test)]` is not looked at).
#[test]
fn a_picture_is_made_for_the_shared_cache_or_says_why_not() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut offenders = Vec::new();
    for krate in ["ibis-office-render", "ibis-office-pdf"] {
        let mut files = Vec::new();
        rust_files(&crates.join(krate).join("src"), &mut files);
        for file in files {
            let Ok(bytes) = std::fs::read(&file) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            let end = (0..lines.len().saturating_sub(1))
                .find(|&i| {
                    let gate = lines[i].trim();
                    (gate.starts_with("#[cfg(test)]") || gate.starts_with("#[cfg(all(test")) && lines[i + 1].trim_start().starts_with("mod ")
                })
                .unwrap_or(lines.len());
            for (i, line) in lines[..end].iter().enumerate() {
                let makes = line.contains("RenderImage::new(") || line.contains("Image::from_bytes(") || line.contains("Image::from_shared(");
                let excused = line.contains("picture-source-ok") || (i > 0 && lines[i - 1].contains("picture-source-ok"));
                if makes && !excused {
                    offenders.push(format!("{}:{}", file.display(), i + 1));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "pictures made without a `picture-source-ok` reason: {offenders:?}");
}
