// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The names of the files the scenarios compare before and after (`scenario::test_files`).

use std::path::Path;

/// A path under the repository as `git ls-files` writes it, with `/` (the walk of the folder gives `\` on Windows: the two lists must name a file alike, or every file counts as changed
/// when `git` fails between the two).
pub(crate) fn slash_name(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_from_the_walk_is_named_as_git_names_it() {
        assert_eq!(slash_name(Path::new("test\\editing\\a.docx")), "test/editing/a.docx");
        assert_eq!(slash_name(Path::new("test/editing/a.docx")), "test/editing/a.docx");
    }
}
