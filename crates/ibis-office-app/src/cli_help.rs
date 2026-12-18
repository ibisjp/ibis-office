// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `ibisOffice -h`, `--help`, `-V` and `--version`: the usage and the version, answered at the start of `run_native`, before the hooks of the windows and before the application (the
//! window system's `NSApplication`) are made. A program started by a tool that has no window server (a sandbox of a coding agent) used to abort there: `-h` was taken for the file to open.
//! The usage is written here and nowhere else (`USAGE`); the documents `publish/docs/cli-options*.md` say the same options.

/// The formats `--export` takes (the usage and the error for another say this one list; defined in `document_types`, K0189).
pub(crate) const EXPORT_FORMATS: &str = ibis_formats::document_types::CLI_EXPORT_FORMATS_HELP;

/// Error message for an unknown `--export` format, built from [`EXPORT_FORMATS`] alone.
#[cfg(headless_export)]
pub(crate) fn unknown_export_format_error(other: &str) -> String {
    format!("--export takes {EXPORT_FORMATS}: {other}")
}

/// The usage, with the version at its head.
pub(crate) fn usage() -> String {
    format!(
        "ibisOffice {version}\n\
\n\
Usage:\n\
  ibisOffice [OPTIONS] [--] [FILE]          open FILE (the start window without one); a file name that begins with - comes after --\n\
  ibisOffice --export FORMAT [OPTIONS] FILE convert without a window; FORMAT is one of: {formats}\n\
  ibisOffice --check TARGET FILE            inspect without a window (exit 0 when all checks pass); TARGET is one of: {checks}\n\
  ibisOffice --mcp [OPTIONS]                the MCP server (ibisOffice --mcp --help for its options)\n\
  ibisOffice -h, --help                     show this usage\n\
  ibisOffice -V, --version                  show the version\n\
\n\
Options for opening:\n\
  --read-only                               open for viewing only\n\
  --background                              open the windows behind: do not bring the app to the front or take the keyboard focus\n\
  --no-font-prompt                          do not show the one-time font setup dialog at startup\n\
  --slide N                                 open a presentation at slide N\n\
\n\
Options for --export (the full list: publish/docs/cli-options.md):\n\
  --out-dir DIR  --range RANGE  --dpi N  --width N  --include-layout  --text-layout reading|physical\n",
        version = ibis_office_shell::about::version(),
        formats = EXPORT_FORMATS,
        checks = crate::CHECK_TARGETS,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Help,
    Version,
}

fn classify(arguments: impl IntoIterator<Item = String>) -> Option<Request> {
    let mut version = false;
    for arg in arguments {
        match arg.as_str() {
            "--" => break,
            "-h" | "--help" => return Some(Request::Help),
            "-V" | "--version" => version = true,
            _ => {}
        }
    }
    version.then_some(Request::Version)
}

/// Whether `arguments` ask for `-h`, `--help`, `-V` or `--version` before `--` (K0114: never an ordinary start that registers file associations).
pub(crate) fn is_help_or_version(arguments: impl IntoIterator<Item = String>) -> bool {
    classify(arguments).is_some()
}

/// `-h`, `--help`, `-V`, `--version` anywhere before `--`: what to print and the exit code, or `None` for any other command line. Help wins when both are asked.
pub(crate) fn answer(arguments: impl IntoIterator<Item = String>) -> Option<i32> {
    match classify(arguments)? {
        Request::Help => {
            print!("{}", usage());
            Some(0)
        }
        Request::Version => {
            println!("ibisOffice {}", ibis_office_shell::about::version());
            Some(0)
        }
    }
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
        for word in ["--export", "--check", "pdf-ua", "--mcp", "--mcp --help", "--version", "--help", "--read-only", "--background", "--no-font-prompt", "--slide", "FILE", "--"] {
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
        for option in ["--export", "--check", "--read-only", "--background", "--no-font-prompt", "--slide", "--help", "--version"] {
            assert!(cli.contains(option), "publish/docs/cli-options.md does not say {option}");
        }
        let cli_ja = std::fs::read_to_string(root.join("publish/docs/cli-options-ja.md")).unwrap_or_default();
        for option in ["--check", "--background", "--no-font-prompt"] {
            assert!(cli_ja.contains(option), "publish/docs/cli-options-ja.md does not say {option}");
        }
        let naming = std::fs::read_to_string(root.join("docs/rule/commandNamingRule.md")).unwrap_or_default();
        assert!(naming.contains("--no-font-prompt"), "docs/rule/commandNamingRule.md does not say --no-font-prompt");
        assert!(naming.contains("--check pdf-ua"), "docs/rule/commandNamingRule.md does not say --check pdf-ua");
        let mcp = std::fs::read_to_string(root.join("publish/docs/mcp-ja.md")).unwrap_or_default();
        assert!(mcp.contains("--mcp"), "publish/docs/mcp-ja.md does not say --mcp");
    }

    /// #378 T04, T91: the PDF/A formats the export takes are in the one list (the usage and the error), and both documents of the options say them.
    #[test]
    fn t04_the_pdfa_formats_are_in_the_list_and_the_documents() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let listed: Vec<&str> = EXPORT_FORMATS.split(", ").collect();
        // What the MCP server's app_export_document offers is the program's own formats (it runs `--export` with them).
        for name in ibis_doc_service::tools_app::EXPORT_FORMATS {
            assert!(listed.contains(&name), "the MCP export format {name} is not one --export takes");
        }
        for (name, _) in crate::pdf_vector::PdfAPart::FORMATS {
            assert!(listed.contains(&name), "EXPORT_FORMATS lacks {name}");
            assert!(ibis_doc_service::tools_app::EXPORT_FORMATS.contains(&name), "the MCP export lacks {name}");
            for doc in ["publish/docs/cli-options.md", "publish/docs/cli-options-ja.md"] {
                let text = std::fs::read_to_string(root.join(doc)).unwrap_or_default();
                assert!(text.contains(&format!("`{name}`")), "{doc} does not say {name}");
            }
        }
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

    /// B01: `--background` is read, with or without a file; without it the flag is off; with `--export` it is no error.
    #[test]
    fn b01_background_is_an_option() {
        let with = crate::parse_args_from(args(&["--background", "a.docx"])).expect("--background and a file");
        assert!(with.background);
        assert_eq!(with.path.as_deref(), Some(std::path::Path::new("a.docx")));
        assert!(!crate::parse_args_from(args(&["a.docx"])).expect("plain").background);
        assert!(crate::parse_args_from(args(&["--background"])).expect("alone").background);
        let export = crate::parse_args_from(args(&["--export", "docx", "--background", "a.docx"])).expect("--export takes it without an error");
        assert_eq!(export.export.as_deref(), Some("docx"));
    }

    /// K0220 T13: `--no-font-prompt` is parsed, and `font_setup_dialog::should_prompt_at_startup` suppresses
    /// automatic startup prompts for `--no-font-prompt`, `--slide`, `--background`, `--quit-after-first-frame`,
    /// or `embed_allowed == false`, while keeping ordinary launches enabled.
    #[test]
    fn k0220_t13_no_font_prompt_option_and_startup_suppression_gate() {
        use ibis_office_shell::font_setup_dialog::{should_prompt_at_startup, StartupPromptOptions};

        let with = crate::parse_args_from(args(&["--no-font-prompt", "deck.pptx"])).expect("--no-font-prompt with file");
        assert!(with.no_font_prompt);
        assert_eq!(with.path.as_deref(), Some(std::path::Path::new("deck.pptx")));
        assert!(!crate::parse_args_from(args(&["deck.pptx"])).expect("plain").no_font_prompt);
        assert!(crate::parse_args_from(args(&["--no-font-prompt"])).expect("alone").no_font_prompt);

        assert!(should_prompt_at_startup(true, StartupPromptOptions::default()), "ordinary launch prompts");
        assert!(!should_prompt_at_startup(false, StartupPromptOptions::default()), "embed off suppresses");
        assert!(!should_prompt_at_startup(true, StartupPromptOptions { no_font_prompt: true, ..Default::default() }), "--no-font-prompt suppresses");
        assert!(!should_prompt_at_startup(true, StartupPromptOptions { has_slide: true, ..Default::default() }), "--slide suppresses");
        assert!(!should_prompt_at_startup(true, StartupPromptOptions { background: true, ..Default::default() }), "--background suppresses");
        assert!(!should_prompt_at_startup(true, StartupPromptOptions { quit_after_first_frame: true, ..Default::default() }), "--quit-after-first-frame suppresses");
    }

    /// B12: the help and the version answer the same with the flag; the flag alone is not answered (it goes on to the window).
    #[test]
    fn b12_background_does_not_change_the_answers() {
        assert_eq!(answer(args(&["--background", "--help"])), Some(0));
        assert_eq!(answer(args(&["--version", "--background"])), Some(0));
        assert_eq!(answer(args(&["--background", "a.xlsx"])), None);
    }

    /// K0175 T01/T02/T07/T08: `EXPORT_FORMATS`, `usage()`, unknown-format error, MCP 5-format invariance, and boundary flags.
    #[test]
    fn k0175_export_formats_usage_and_boundaries() {
        let listed: Vec<&str> = EXPORT_FORMATS.split(", ").collect();
        let unique: std::collections::BTreeSet<&str> = listed.iter().copied().collect();
        assert_eq!(listed.len(), unique.len(), "EXPORT_FORMATS contains duplicate entries: {listed:?}");
        let usage_text = usage();
        for required in ["lawxml", "lawtext", "sbom-review", "sbom-table"] {
            assert!(listed.contains(&required), "EXPORT_FORMATS lacks {required}");
            assert!(usage_text.contains(required), "usage() lacks {required}");
        }
        #[cfg(headless_export)]
        {
            let err = unknown_export_format_error("bogus");
            assert_eq!(err, format!("--export takes {EXPORT_FORMATS}: bogus"));
            for required in ["lawxml", "lawtext", "sbom-review", "sbom-table"] {
                assert!(err.contains(required), "unknown format error lacks {required}");
            }
        }
        // T07 / #417 T32: MCP app_export_document matches the canonical 7 formats and stays a subset of EXPORT_FORMATS.
        assert_eq!(ibis_doc_service::tools_app::EXPORT_FORMATS, ["pdf", "png", "pdf-ua-1", "pdfa-2a", "pdfa-2b", "pdfa-3b", "pptx"]);
        for name in ibis_doc_service::tools_app::EXPORT_FORMATS {
            assert!(listed.contains(&name), "MCP format {name} missing from EXPORT_FORMATS");
        }
        // T08: Help wins over version when both are passed.
        assert_eq!(classify(args(&["-h", "-V"])), Some(Request::Help));
        assert_eq!(classify(args(&["-V", "--help"])), Some(Request::Help));
        assert_eq!(classify(args(&["--", "-h"])), None);
        assert_eq!(classify(args(&[])), None);
    }

    /// K0175 T03/T06: three-way agreement among `lib.rs` `--export`, `cli_help::EXPORT_FORMATS`, and the 6 published docs.
    #[test]
    fn k0175_docs_and_export_branches_agree() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lib_rs = std::fs::read_to_string(root.join("crates/ibis-office-app/src/lib.rs")).expect("read lib.rs");
        // Every canonical format listed in EXPORT_FORMATS must be handled by run_export (except pdfa-* matched via PdfAPart::of_format).
        let listed: Vec<&str> = EXPORT_FORMATS.split(", ").collect();
        for fmt in &listed {
            if fmt.starts_with("pdfa-") || fmt.starts_with("pdf-ua-") {
                assert!(crate::pdf_vector::PdfAPart::of_format(fmt).is_some(), "PdfAPart::of_format must accept {fmt}");
            } else if *fmt == "md" {
                assert!(
                    lib_rs.contains("ibis_formats::document_types::is_markdown(format)"),
                    "lib.rs run_export must handle \"md\" via document_types::is_markdown"
                );
            } else {
                assert!(lib_rs.contains(&format!("\"{fmt}\"")), "lib.rs run_export must handle \"{fmt}\"");
            }
        }
        // T03: all 15 formats appear backticked in both cli-options docs, and sbom-table requires .xlsx (not Markdown).
        for doc in ["publish/docs/cli-options.md", "publish/docs/cli-options-ja.md"] {
            let text = std::fs::read_to_string(root.join(doc)).unwrap_or_else(|e| panic!("read {doc}: {e}"));
            for fmt in &listed {
                assert!(text.contains(&format!("`{fmt}`")), "{doc} lacks `{fmt}`");
            }
            for item in ["--dpi", "row-heights", "--mcp", "lawxml", "lawtext", "sbom-review", "sbom-table"] {
                assert!(text.contains(item), "{doc} lacks {item}");
            }
            let out_file_line = text.lines().find(|l| l.contains("| `--out-file` |")).unwrap_or_else(|| panic!("{doc} lacks --out-file row"));
            assert!(out_file_line.contains("`sbom-table`") && out_file_line.contains(".xlsx"), "{doc} --out-file row must state sbom-table requires .xlsx");
        }
        // T06: MCP and web-embedding docs retain all B102 items in both English and Japanese.
        for doc in ["publish/docs/mcp.md", "publish/docs/mcp-ja.md"] {
            let text = std::fs::read_to_string(root.join(doc)).unwrap_or_else(|e| panic!("read {doc}: {e}"));
            for item in [
                "app_get_assistant_status",
                "app_add_assistant_prompt",
                "app_get_assistant_result",
                "xlsx_list_sql_queries",
                "xlsx_add_sql_query",
                "xlsx_refresh_sql_query",
                "--running-app",
                "--tool-categories",
            ] {
                assert!(text.contains(item), "{doc} lacks {item}");
            }
        }
        let lang_count = ibis_office_base::i18n::Language::ALL.len().to_string();
        for doc in ["publish/docs/web-embedding.md", "publish/docs/web-embedding-ja.md"] {
            let text = std::fs::read_to_string(root.join(doc)).unwrap_or_else(|e| panic!("read {doc}: {e}"));
            for item in ["openFailed", "`open=<url>`", "`local=1`"] {
                assert!(text.contains(item), "{doc} lacks {item}");
            }
            let locale_line = text
                .lines()
                .find(|l| l.contains("| `locale` |"))
                .unwrap_or_else(|| panic!("{doc} lacks locale row"));
            assert!(
                locale_line.contains(&lang_count),
                "{doc} locale row lacks language count {lang_count}"
            );
            for lang in ibis_office_base::i18n::Language::ALL {
                let token = format!("`'{}'`", lang.code());
                assert!(locale_line.contains(&token), "{doc} locale row lacks {token}");
            }
        }
    }

    /// #417 D10 / T28: `--check pdf-ua <file>` parses cleanly, rejects unknown targets, missing file, and `--export` combinations.
    #[test]
    fn issue417_t28_check_pdf_ua_cli_option() {
        let parsed = crate::parse_args_from(args(&["--check", "pdf-ua", "sample.pdf"])).expect("--check pdf-ua");
        assert_eq!(parsed.check.as_deref(), Some("pdf-ua"));
        assert_eq!(parsed.path.as_deref(), Some(std::path::Path::new("sample.pdf")));

        let bad_target = crate::parse_args_from(args(&["--check", "unknown", "sample.pdf"])).err().unwrap_or_default();
        assert!(bad_target.contains("pdf-ua"), "error names allowed target: {bad_target}");

        let missing_file = crate::parse_args_from(args(&["--check", "pdf-ua"])).err().unwrap_or_default();
        assert!(missing_file.contains("PDF"), "error explains missing file: {missing_file}");

        let conflict = crate::parse_args_from(args(&["--check", "pdf-ua", "--export", "pdf", "sample.pdf"])).err().unwrap_or_default();
        assert!(conflict.contains("--export"), "error explains conflict: {conflict}");
    }
}
