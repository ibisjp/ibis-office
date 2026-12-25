// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0283 T35-T37 (`tasks/doc/test-design/K0283-menu-layout.md`): the reading of `menu-layout/*.tsv` that `build.rs` does
//! (`build_menu_layout.rs`), by itself: a mistake in a table is an error (the build stops), and a small table gives the Rust it says.
#[path = "../../build_menu_layout.rs"]
mod menu_layout_gen;

use menu_layout_gen::{generate, Names};

const MENUS: &[&str] = &["File", "Edit", "Insert", "Help"];
const CONTEXTS: &[&str] = &["TableDesign"];
const HEADER: &str = "# a comment\nmenu\tpath\tkind\tid\tlabel_key\tnote\n";

fn tables(files: &[(&str, &str)]) -> Result<String, String> {
    let files: Vec<(&str, &str, &str)> = files.iter().map(|(f, t)| (*f, *f, *t)).collect();
    generate(&files, &Names { menus: MENUS, contexts: CONTEXTS })
}

fn one(text: &str) -> Result<String, String> {
    tables(&[("doc", text)])
}

/// Only the Rust lines (not the comment at the head), with no blank lines.
fn code(out: &str) -> Vec<String> {
    out.lines().filter(|l| !l.starts_with("// GENERATED") && !l.trim().is_empty()).map(str::to_string).collect()
}

/// T35: a kind, a menu or a path the reading does not know is an error that names it.
#[test]
fn k0283_t35_a_mistake_in_a_table_is_an_error_that_names_it() {
    let cases = [
        ("File\t\tcmdx\thelp.about\t\t\n", "cmdx"),
        ("NoSuchMenu\t\tsep\t\t\t\n", "NoSuchMenu"),
        ("ctx:NoSuchTab\t\tsep\t\t\t\n", "NoSuchTab"),
        ("ctx:nosuchfile:TableDesign\t\tsep\t\t\t\n", "no file nosuchfile"),
        ("\t\tcmd\thelp.about\t\t\n", "no menu"),
        ("File\t\t\thelp.about\t\t\n", "kind \"\""),
        ("File\t\tcmd\t\t\t\n", "needs an id"),
        ("File\t\tsub\t\t\t\n", "a submenu needs its words"),
        ("File\tk0283-no-such-sub\tcmd\thelp.about\t\t\n", "k0283-no-such-sub"),
        ("File\t\tcmd\thelp.about\t\n", "6 columns"),
        ("File\t\tcmd\tfile.new\t\t\nEdit\t\tsep\t\t\t\nFile\t\tsep\t\t\t\n", "not together"),
        ("File\t\tdynamic\tNoSuch\t\t\n", "NoSuch"),
        ("File\t\tfrom\tsheet\t\t\n", "from \"sheet\""),
        ("bar:x\tFile\tcmd\tfile.new\t\t\n", "slot"),
        ("File\t\tslot\tFile\t\t\n", "slot"),
    ];
    for (lines, needle) in cases {
        let text = format!("{HEADER}{lines}");
        match one(&text) {
            Ok(out) => panic!("{lines:?} was read as a table:\n{out}"),
            Err(e) => assert!(e.contains(needle), "{lines:?}: the error {e:?} does not say {needle:?}"),
        }
    }
    // No header line, or another header.
    assert!(one("# only a comment\n").unwrap_err().contains("no header"));
    assert!(one("menu\tpath\tkind\tid\n").unwrap_err().contains("header"));
}

/// T36: a file with the header only gives no table; a screen of one line gives that line.
#[test]
fn k0283_t36_an_empty_file_and_a_file_of_one_line() {
    assert!(code(&one(HEADER).unwrap()).is_empty(), "the header only makes nothing");
    let out = one(&format!("{HEADER}Help\t\tcmd\thelp.about\t\tthe one line\n")).unwrap();
    assert_eq!(
        code(&out),
        [
            "const DOC_MENU_HELP: &[LayoutItem] = &[",
            "    // the one line",
            "    LayoutItem::Cmd(\"help.about\"),",
            "];",
            "pub(super) const DOC: &[MenuSpec] = &[",
            "    MenuSpec { id: MenuId::Help, items: DOC_MENU_HELP },",
            "];",
        ]
    );
}

/// T36: every kind, the submenus closed where the path says, a bar of slots, a right-click menu, `from`, and a coloured tab of a screen
/// written in another file (`ctx:doc:…` in contexts.tsv).
#[test]
fn k0283_t36_every_kind_gives_its_rust() {
    let doc = format!(
        "{HEADER}File\t\tsub\tfile.export\tfile.export\t\nFile\tfile.export\tcmd\tdocx.export.md\t\t\nFile\tfile.export\tsub\t\tmore\t\n\
         File\tfile.export/more\tcmd-as\tx.y\tz.words\t\nFile\t\tsep\t\t\t\nFile\t\tplanned\t\tmenu.planned.a\t\n\
         File\t\tcmd-or-planned\tq.r\tmenu.planned.b\t\nFile\t\tdynamic\tOpenWindows\t\t\nEdit\t\tnone\t\t\t\n"
    );
    let pdf = format!("{HEADER}File\t\tfrom\tdoc\t\t\nHelp\t\tcmd\thelp.about\t\t\n");
    let more = format!("{HEADER}bar:visio-in-pdf\t\tslot\tFile\tfile.print\t\nbar:visio-in-pdf\tFile\tcmd\tfile.page-setup\t\t\nbar:visio-in-pdf\t\tslot\tHelp\t\t\npopup:doc-body\t\tcmd\tedit.cut\t\t\nctx:doc:TableDesign\t\tcmd\tt.d\t\t\n");
    let out = tables(&[("doc", &doc), ("pdf", &pdf), ("contexts", &more)]).unwrap();
    assert_eq!(
        code(&out),
        [
            "const DOC_MENU_FILE: &[LayoutItem] = &[",
            "    LayoutItem::Sub { id: Some(\"file.export\"), label_key: \"file.export\", dynamic: false, items: &[",
            "        LayoutItem::Cmd(\"docx.export.md\"),",
            "        LayoutItem::Sub { id: None, label_key: \"more\", dynamic: false, items: &[",
            "            LayoutItem::CmdAs { id: \"x.y\", label_key: \"z.words\" },",
            "        ] },",
            "    ] },",
            "    LayoutItem::Sep,",
            "    LayoutItem::Planned { key: \"menu.planned.a\" },",
            "    LayoutItem::CmdOrPlanned { id: \"q.r\", key: \"menu.planned.b\" },",
            "    LayoutItem::Dynamic(DynamicKind::OpenWindows),",
            "];",
            "const DOC_MENU_EDIT: &[LayoutItem] = &[",
            "];",
            "pub(super) const DOC: &[MenuSpec] = &[",
            "    MenuSpec { id: MenuId::File, items: DOC_MENU_FILE },",
            "    MenuSpec { id: MenuId::Edit, items: DOC_MENU_EDIT },",
            "];",
            "const PDF_MENU_FILE: &[LayoutItem] = DOC_MENU_FILE;",
            "const PDF_MENU_HELP: &[LayoutItem] = &[",
            "    LayoutItem::Cmd(\"help.about\"),",
            "];",
            "pub(super) const PDF: &[MenuSpec] = &[",
            "    MenuSpec { id: MenuId::File, items: PDF_MENU_FILE },",
            "    MenuSpec { id: MenuId::Help, items: PDF_MENU_HELP },",
            "];",
            "pub(super) const BAR_VISIO_IN_PDF: &[BarSlot] = &[",
            "    BarSlot { id: MenuId::File, extra: &[",
            "        LayoutItem::Cmd(\"file.page-setup\"),",
            "    ], before: \"file.print\" },",
            "    BarSlot { id: MenuId::Help, extra: &[], before: \"\" },",
            "];",
            "pub(super) const POPUP_DOC_BODY: &[LayoutItem] = &[",
            "    LayoutItem::Cmd(\"edit.cut\"),",
            "];",
            "pub(super) const DOC_CONTEXT: &[ContextSpec] = &[",
            "    ContextSpec { id: ContextMenu::TableDesign, items: &[",
            "        LayoutItem::Cmd(\"t.d\"),",
            "    ] },",
            "];",
        ]
    );
}

/// T37: a file with `\r\n` line ends gives the same tables as with `\n`.
#[test]
fn k0283_t37_crlf_gives_the_same_tables() {
    let text = format!("{HEADER}File\t\tsub\tfile.export\tfile.export\tits note\nFile\tfile.export\tcmd\tdocx.export.md\t\t\nHelp\t\tcmd\thelp.about\t\t\n");
    let crlf = text.replace('\n', "\r\n");
    assert_eq!(one(&text).unwrap(), one(&crlf).unwrap());
}

/// T37: the repository's own tables are read without an error, in the order `build.rs` reads them.
#[test]
fn k0283_t37_the_repository_tables_are_read() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let menus = menu_layout_gen::enum_variants(&read("src/chrome.rs"), "MenuId");
    let contexts = menu_layout_gen::enum_variants(&read("src/menu_context.rs"), "ContextMenu");
    let menus: Vec<&str> = menus.iter().map(String::as_str).filter(|m| *m != "Commands").collect();
    let contexts: Vec<&str> = contexts.iter().map(String::as_str).collect();
    let texts: Vec<(&str, String)> = ["doc", "sheet", "slide", "pdf", "vsdx", "contexts"].iter().map(|f| (*f, read(&format!("menu-layout/{f}.tsv")))).collect();
    let files: Vec<(&str, &str, &str)> = texts.iter().map(|(f, t)| (*f, *f, t.as_str())).collect();
    let out = generate(&files, &Names { menus: &menus, contexts: &contexts }).unwrap_or_else(|e| panic!("{e}"));
    for name in ["DOC", "DOC_CONTEXT", "SHEET", "SHEET_CONTEXT", "SLIDE", "SLIDE_CONTEXT", "PDF", "VSDX", "BAR_DRAWING", "BAR_VISIO_IN_PDF", "TITLE_DRAW", "POPUP_DOC_BODY"] {
        assert!(out.contains(&format!("pub(super) const {name}: ")), "no {name}");
    }
}
