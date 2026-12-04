// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `ibisOffice -h`, `--help`, `-V` and `--version`: the usage and the version, answered at the start of `run_native`, before the hooks of the windows and before the application (the
//! window system's `NSApplication`) are made. A program started by a tool that has no window server (a sandbox of a coding agent) used to abort there: `-h` was taken for the file to open.
//! The usage is written here and nowhere else (`USAGE`); the documents `publish/docs/cli-options*.md` say the same options.

/// The formats `--export` takes (the usage and the error for another say this one list).
pub(crate) const EXPORT_FORMATS: &str = "png, pdf, pdf-image, html, md, txt, row-heights, ui";

/// The usage, with the version at its head.
pub(crate) fn usage() -> String {
    format!(
        "ibisOffice {version}\n\
\n\
Usage:\n\
  ibisOffice [OPTIONS] [--] [FILE]          open FILE (the start window without one); a file name that begins with - comes after --\n\
  ibisOffice --export FORMAT [OPTIONS] FILE convert without a window; FORMAT is one of: {formats}\n\
  ibisOffice --mcp [OPTIONS]                the MCP server (ibisOffice --mcp --help for its options)\n\
  ibisOffice -h, --help                     show this usage\n\
  ibisOffice -V, --version                  show the version\n\
\n\
Options for opening:\n\
  --read-only                               open for viewing only\n\
  --slide N                                 open a presentation at slide N\n\
\n\
Options for --export (the full list: publish/docs/cli-options.md):\n\
  --out-dir DIR  --range RANGE  --dpi N  --width N  --include-layout  --text-layout reading|physical\n",
        version = ibis_office_shell::about::version(),
        formats = EXPORT_FORMATS,
    )
}

/// `-h`, `--help`, `-V`, `--version` anywhere before `--`: what to print and the exit code, or `None` for any other command line. Help wins when both are asked.
pub(crate) fn answer(arguments: impl IntoIterator<Item = String>) -> Option<i32> {
    let mut version = false;
    for arg in arguments {
        match arg.as_str() {
            "--" => break,
            "-h" | "--help" => {
                print!("{}", usage());
                return Some(0);
            }
            "-V" | "--version" => version = true,
            _ => {}
        }
    }
    if version {
        println!("ibisOffice {}", ibis_office_shell::about::version());
        return Some(0);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// H01 (the answer comes from the arguments alone: no window, no hooks) and H03.
    #[test]
    fn help_and_version_are_answered_with_exit_code_0() {
        assert_eq!(answer(args(&["-h"])), Some(0));
        assert_eq!(answer(args(&["--help"])), Some(0));
        assert_eq!(answer(args(&["-V"])), Some(0));
        assert_eq!(answer(args(&["--version"])), Some(0));
        assert_eq!(answer(args(&["file.docx", "--help"])), Some(0));
    }

    /// Other command lines are not answered here, and a name after `--` is a file name, not a request.
    #[test]
    fn other_command_lines_go_on() {
        assert_eq!(answer(args(&[])), None);
        assert_eq!(answer(args(&["file.docx"])), None);
        assert_eq!(answer(args(&["--read-only", "a.xlsx"])), None);
        assert_eq!(answer(args(&["--", "-h"])), None);
    }

    /// H02: the usage names what the program does, and its list of export formats is the one the error for another format gives.
    #[test]
    fn the_usage_names_the_commands() {
        let text = usage();
        for word in ["--export", "--mcp", "--mcp --help", "--version", "--help", "--read-only", "--slide", "FILE", "--"] {
            assert!(text.contains(word), "the usage lacks {word}");
        }
        for format in EXPORT_FORMATS.split(", ") {
            assert!(text.contains(format), "the usage lacks the format {format}");
        }
        assert!(text.starts_with(&format!("ibisOffice {}", ibis_office_shell::about::version())), "the version is at its head");
    }

    /// H02: the documents say the same: the options of the usage are in `cli-options.md` and the MCP's in `mcp-ja.md`.
    #[test]
    fn the_documents_agree_with_the_usage() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cli = std::fs::read_to_string(root.join("publish/docs/cli-options.md")).unwrap_or_default();
        for option in ["--export", "--read-only", "--slide", "--help", "--version"] {
            assert!(cli.contains(option), "publish/docs/cli-options.md does not say {option}");
        }
        let mcp = std::fs::read_to_string(root.join("publish/docs/mcp-ja.md")).unwrap_or_default();
        assert!(mcp.contains("--mcp"), "publish/docs/mcp-ja.md does not say --mcp");
    }

    /// H04: an argument that begins with `-` and is not an option is an error (exit code 2 in `run_native`), not a file name; after `--` it is one; a lone `-` and the old macOS `-psn_` are not options.
    #[test]
    fn an_unknown_dash_argument_is_an_error_and_a_name_after_double_dash_is_a_file() {
        for bad in ["-x", "-help", "-hh", "--nonsense"] {
            let error = crate::parse_args_from(args(&[bad])).err().unwrap_or_default();
            assert!(error.starts_with(&format!("unknown option: {bad}")), "{bad}: {error}");
        }
        let args_after = crate::parse_args_from(args(&["--", "-file.docx"])).expect("a file after --");
        assert_eq!(args_after.path.as_deref(), Some(std::path::Path::new("-file.docx")));
        let plain = crate::parse_args_from(args(&["-"])).expect("a lone dash is a name");
        assert_eq!(plain.path.as_deref(), Some(std::path::Path::new("-")));
        assert!(crate::parse_args_from(args(&["-psn_0_12345", "a.docx"])).expect("the old Finder argument").path.is_some());
        assert!(crate::parse_args_from(args(&["--read-only", "a.docx"])).expect("as before").read_only);
    }
}
