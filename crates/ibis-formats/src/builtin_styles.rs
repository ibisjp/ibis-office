// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The built-in styles of Word (K0144): what the document does not have is written into it, as Word defines it, when a style button of a name Word has is pressed (Heading 4, Quote, Strong...). The definitions are the
//! measured data `data/builtin_styles.xml` (Japanese UI template, Normal id `a`; source `data/BUILTIN-STYLES-SOURCE.txt`) and `data/builtin_styles_en.xml` (English en-US UI template, Normal id `Normal`; source
//! `data/BUILTIN-STYLES-EN-SOURCE.txt`), read by the one reading of a style that the document's styles part has (`docx::flow_style_of`): no value of a style is written in the source.
use std::collections::HashMap;
use std::sync::OnceLock;

use ibis_doc_model::{FlowStyle, FlowStyles, StyleKind};

const DATA: &str = include_str!("../data/builtin_styles.xml");
const DATA_EN: &str = include_str!("../data/builtin_styles_en.xml");

/// A built-in style as Word defines it.
#[derive(Clone, Debug)]
pub struct Builtin {
    /// Word's English id (`Heading1`, `Title`, `Heading1Char`).
    pub id: String,
    pub style: FlowStyle,
    /// The id of the style Word linked to it (a paragraph style's character style and the other way).
    pub link: Option<String>,
}

fn parse_builtin(xml: &str) -> HashMap<String, Builtin> {
    let mut out = HashMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else { return out };
    let theme = crate::theme::Theme::word_default();
    for node in doc.root_element().children().filter(|n| n.is_element() && n.tag_name().name() == "style") {
        let attr = |name: &str| node.attributes().find(|a| a.name() == name).map(|a| a.value().to_string());
        let Some(id) = attr("styleId") else { continue };
        let kind = match attr("type").as_deref() {
            Some("character") => StyleKind::Character,
            _ => StyleKind::Paragraph,
        };
        let style = crate::docx::flow_style_of(node, &id, kind, &theme);
        let link = node.children().find(|n| n.is_element() && n.tag_name().name() == "link").and_then(|n| n.attributes().find(|a| a.name() == "val").map(|a| a.value().to_string()));
        out.insert(id.clone(), Builtin { id, style, link });
    }
    out
}

fn all_builtin() -> &'static HashMap<String, Builtin> {
    static ALL: OnceLock<HashMap<String, Builtin>> = OnceLock::new();
    ALL.get_or_init(|| parse_builtin(DATA))
}

fn all_builtin_en() -> &'static HashMap<String, Builtin> {
    static ALL: OnceLock<HashMap<String, Builtin>> = OnceLock::new();
    ALL.get_or_init(|| parse_builtin(DATA_EN))
}

/// Whether the document's Normal style is the Japanese template's (`a`).
fn is_japanese_template(styles: &FlowStyles) -> bool {
    styles.default_paragraph.as_deref() == Some("a")
}

/// The measured catalog for a document: Japanese template (`builtin_styles.xml`) when Normal is `a`, else English template (`builtin_styles_en.xml`).
fn catalog_for(styles: &FlowStyles) -> &'static HashMap<String, Builtin> {
    if is_japanese_template(styles) { all_builtin() } else { all_builtin_en() }
}

use ibis_doc_model::flow::style_key as key;

/// The `w:style` element of the data for the id `id` as written there (for a part that is made as XML text, as the converted formats' styles part is).
pub fn xml_of(id: &str) -> Option<&'static str> {
    let at = DATA.find(&format!(r#"w:styleId="{id}""#))?;
    let start = DATA[..at].rfind("<w:style ")?;
    let end = at + DATA[at..].find("</w:style>")? + "</w:style>".len();
    Some(&DATA[start..end])
}

fn find_in(catalog: &'static HashMap<String, Builtin>, name: &str) -> Option<&'static Builtin> {
    let mut wanted = key(name);
    // The headings as a Japanese Word's screen names them (見出し 4) are the same styles. // i18n-ok（Word の画面の名前の照合）
    if let Some(n) = wanted.strip_prefix("見出し") {
        wanted = format!("heading{n}");
    }
    catalog.values().find(|b| key(&b.id) == wanted || key(&b.style.name) == wanted)
}

/// The built-in style called `name` (its Word name or its English id) from the Japanese template catalog.
pub fn find(name: &str) -> Option<&'static Builtin> {
    find_in(all_builtin(), name)
}

/// The built-in style called `name` from the catalog matching `styles` (Japanese template when Normal is `a`, else English template).
pub fn find_for(styles: &FlowStyles, name: &str) -> Option<&'static Builtin> {
    find_in(catalog_for(styles), name)
}

fn sorted_catalog(catalog: &'static HashMap<String, Builtin>) -> Vec<&'static Builtin> {
    let mut list: Vec<&Builtin> = catalog.values().collect();
    list.sort_by(|a, b| a.style.ui_priority.unwrap_or(99).cmp(&b.style.ui_priority.unwrap_or(99)).then_with(|| a.id.cmp(&b.id)));
    list
}

/// Every built-in style the Japanese template data has (paragraph and character styles; the linked character styles of the headings and the like are among them).
pub fn all() -> Vec<&'static Builtin> {
    sorted_catalog(all_builtin())
}

/// Every built-in style the English template data has.
pub fn all_en() -> Vec<&'static Builtin> {
    sorted_catalog(all_builtin_en())
}

/// Every built-in style from the catalog matching `styles` (Japanese template when Normal is `a`, else English template).
pub fn all_for(styles: &FlowStyles) -> Vec<&'static Builtin> {
    sorted_catalog(catalog_for(styles))
}

/// The id the document has for a built-in style: a style of the same kind whose name is Word's (`heading 1`, `Heading 1`, `heading-1`), whatever the id it has (`1`, `a` for Normal in a Japanese Word's documents). A style that only has
/// Word's id (`Heading3` named something else) is another style: the built-in one gets another id.
pub fn document_style_of(styles: &FlowStyles, builtin: &Builtin) -> Option<String> {
    let name = key(&builtin.style.name);
    styles.styles.iter().find(|(_, s)| s.kind == builtin.style.kind && key(&s.name) == name).map(|(i, _)| i.clone())
}

/// The id the style `name` has in the document, and what has to be written first when it has none (`missing_for`): `None` for a name that is neither the document's nor Word's. The one way every entry (the list, the keys, the MCP tools, the
/// outline, the Markdown shortcuts `# ` and `> `) gets the style of a name.
pub fn ensure(styles: &FlowStyles, name: &str) -> Option<(Vec<(String, FlowStyle)>, String)> {
    if let Some(id) = styles.paragraph_style_named(name) {
        return Some((Vec::new(), id.to_string()));
    }
    let builtin = find_for(styles, name)?;
    if let Some(id) = document_style_of(styles, builtin) {
        return Some((Vec::new(), id));
    }
    missing_for(styles, name)
}

/// `missing_for` for each of `names`, one after the other (what an earlier one added is there for the later ones).
fn missing_all(styles: &FlowStyles, names: &[String]) -> Vec<(String, FlowStyle)> {
    let mut work = styles.clone();
    let mut out: Vec<(String, FlowStyle)> = Vec::new();
    for name in names {
        let Some((added, _)) = missing_for(&work, name) else { continue };
        for (id, style) in added {
            work.styles.insert(id.clone(), style.clone());
            out.push((id, style));
        }
    }
    out
}

/// What a new header (or footer) needs that the document lacks, as Word defines it (the data): the style, its linked character style and what it is based on; nothing when the document has it.
pub fn missing_header_footer_styles(styles: &FlowStyles, footer: bool) -> Vec<(String, FlowStyle)> {
    let name = if footer { "footer" } else { "header" };
    missing_all(styles, &[name.to_string()])
}

/// ヘッダーの追加 (フッターの追加): the styles the document lacks for it (DOCX-HEADER-014) and the header (footer).
pub fn add_header_commands(doc: &ibis_doc_model::FlowDocument, footer: bool) -> Vec<ibis_doc_model::FlowCommand> {
    use ibis_doc_model::FlowCommand;
    let styles = missing_header_footer_styles(&doc.styles, footer).into_iter().map(|(id, style)| FlowCommand::SetStyle { id, style: Some(style) });
    styles.chain([FlowCommand::AddHeader { footer }]).collect()
}

/// The commands that give `doc` the watermark `watermark` (`None`: 透かしなし): a watermark is drawn in the headers, so a document without one gets one first. The window's 透かし and the
/// tools' (K0347) are this one change.
pub fn watermark_commands(doc: &ibis_doc_model::FlowDocument, watermark: Option<ibis_doc_model::Watermark>) -> Vec<ibis_doc_model::FlowCommand> {
    let headless = watermark.is_some() && doc.header.is_empty() && ibis_doc_model::flow_command::resolved_part(doc, 0, ibis_doc_model::PartKind::Header).is_empty();
    let mut commands = if headless { add_header_commands(doc, false) } else { Vec::new() };
    commands.push(ibis_doc_model::FlowCommand::SetWatermark { watermark, sections: Vec::new() });
    commands
}

/// The styles a table of contents of the given levels uses (`toc 1`...) that the document lacks.
pub fn missing_toc_styles_for_levels(styles: &FlowStyles, levels: impl IntoIterator<Item = u32>) -> Vec<(String, FlowStyle)> {
    let mut seen = std::collections::HashSet::new();
    let names: Vec<String> = levels.into_iter().filter(|l| (1..=9).contains(l) && seen.insert(*l)).map(|l| format!("toc {l}")).collect();
    missing_all(styles, &names)
}

/// The styles of a table of contents of levels `from` to `to`.
pub fn missing_toc_styles(styles: &FlowStyles, from: u32, to: u32) -> Vec<(String, FlowStyle)> {
    missing_toc_styles_for_levels(styles, from.max(1)..=to.min(9))
}

/// The styles a bibliography uses that the document lacks: `bibliography` (the entries) and `heading 1` (Word's gallery puts the heading in Heading 1).
pub fn missing_bibliography_styles(styles: &FlowStyles) -> Vec<(String, FlowStyle)> {
    missing_all(styles, &["bibliography".to_string(), "heading 1".to_string()])
}

/// The style a caption (図表番号) uses when the document lacks it: Word's `caption`.
pub fn missing_caption_styles(styles: &FlowStyles) -> Vec<(String, FlowStyle)> {
    missing_all(styles, &["caption".to_string()])
}

/// The style a table of figures uses when the document lacks it: Word's `table of figures`.
pub fn missing_table_of_figures_styles(styles: &FlowStyles) -> Vec<(String, FlowStyle)> {
    missing_all(styles, &["table of figures".to_string()])
}

/// The styles an index uses (`index 1`..., `index heading`) that the document lacks.
pub fn missing_index_styles(styles: &FlowStyles, levels: impl IntoIterator<Item = u32>) -> Vec<(String, FlowStyle)> {
    let mut names: Vec<String> = levels.into_iter().filter(|l| (1..=9).contains(l)).map(|l| format!("index {l}")).collect();
    names.push("index heading".to_string());
    missing_all(styles, &names)
}

/// The styles a table of authorities uses (`table of authorities`, `toa heading`) that the document lacks.
pub fn missing_toa_styles(styles: &FlowStyles) -> Vec<(String, FlowStyle)> {
    missing_all(styles, &["table of authorities".to_string(), "toa heading".to_string()])
}

/// The built-in styles of `kind` that Word offers in its style gallery (`w:qFormat`) and the document lacks, in Word's order (its `w:uiPriority`, then its name), except those named in `except` (the ones a list always shows): what the
/// gallery adds to the document's own (K0144 R8). Offering them writes nothing: a style is written into the document when it is pressed.
pub fn gallery_missing(styles: &FlowStyles, kind: StyleKind, except: &[&str]) -> Vec<&'static Builtin> {
    let mut list: Vec<&Builtin> = catalog_for(styles).values().filter(|b| b.style.kind == kind && b.style.quick && document_style_of(styles, b).is_none() && !except.iter().any(|e| key(e) == key(&b.style.name))).collect();
    list.sort_by(|a, b| a.style.ui_priority.unwrap_or(99).cmp(&b.style.ui_priority.unwrap_or(99)).then_with(|| a.id.len().cmp(&b.id.len())).then_with(|| a.id.cmp(&b.id)));
    list
}

/// What has to be added to a document's styles for the built-in style `name` to be applied: (the id it gets in the document, its definition), the ones that come first first (the style it is based on and the one that
/// follows it where the document lacks them, then the style, then its linked character style), and the id the style itself has in the document. Nothing is added for a style the document has already (by name: the
/// id may be another, `a` for Normal in a Japanese Word's documents); an id that is taken by another style is made another (`_` after it). `None`: the document has the style (or there is none of that name): nothing to add.
pub fn missing_for(styles: &FlowStyles, name: &str) -> Option<(Vec<(String, FlowStyle)>, String)> {
    let catalog = catalog_for(styles);
    let wanted = find_in(catalog, name)?;
    if document_style_of(styles, wanted).is_some() {
        return None;
    }
    let mut added: Vec<(String, FlowStyle)> = Vec::new();
    let mut assigned: HashMap<String, String> = HashMap::new();
    // The id a built-in id (or name) has in the document: the document's own style of that name, else a new one.
    fn plan(catalog: &'static HashMap<String, Builtin>, builtin: &Builtin, styles: &FlowStyles, added: &mut Vec<(String, FlowStyle)>, assigned: &mut HashMap<String, String>, depth: usize) -> String {
        if let Some(id) = assigned.get(&builtin.id) {
            return id.clone();
        }
        if let Some(id) = document_style_of(styles, builtin) {
            assigned.insert(builtin.id.clone(), id.clone());
            return id;
        }
        let mut id = builtin.id.clone();
        while styles.styles.contains_key(&id) || added.iter().any(|(i, _)| *i == id) {
            id.push('_');
        }
        assigned.insert(builtin.id.clone(), id.clone());
        let mut style = builtin.style.clone();
        if depth < 8 {
            for (field, target) in [("based_on", builtin.style.based_on.clone()), ("next", builtin.style.next.clone())] {
                let Some(target) = target else { continue };
                // The style it refers to: the document's own of that name, or the built-in one (added before it).
                let resolved = match catalog.get(&target) {
                    Some(other) if other.id != builtin.id => Some(plan(catalog, other, styles, added, assigned, depth + 1)),
                    _ => styles.styles.contains_key(&target).then_some(target),
                };
                match field {
                    "based_on" => style.based_on = resolved,
                    _ => style.next = resolved,
                }
            }
        }
        added.push((id.clone(), style));
        id
    }
    let id = plan(catalog, wanted, styles, &mut added, &mut assigned, 0);
    if let Some(link) = wanted.link.as_deref().and_then(|l| catalog.get(l)) {
        // The linked character style: it refers back to the style (its `based_on` is the default character style, which a document without it leaves to the model).
        let before = added.len();
        let char_id = plan(catalog, link, styles, &mut added, &mut assigned, 1);
        let _ = (before, char_id);
    }
    // The theme's typefaces they refer to are those of Word's own theme; a document that has a theme gives them its own (`FlowCommand::SetStyle`).
    if let Some(fonts) = crate::normal_template::word_theme_fonts() {
        added.iter_mut().for_each(|(_, style)| style.run.resolve_theme_fonts(&fonts));
    }
    Some((added, id))
}

#[cfg(test)]
mod tests {
    use super::{all, find, missing_for};
    use ibis_doc_model::{FlowStyle, FlowStyles, StyleKind};

    /// K0144 M6, R12: the data has the headings 1 to 9, the title and the like as Word wrote them (the sizes are Word's: 16 pt for Heading 1), and where they come from is written beside it.
    #[test]
    fn the_data_is_words_and_says_where_it_comes_from() {
        let heading = find("heading 1").expect("Heading 1");
        assert_eq!((heading.id.as_str(), heading.style.name.as_str()), ("Heading1", "heading 1"));
        assert_eq!(heading.style.run.size, Some(1600), "16 pt as Word wrote (32 half-points), in hundredths of a point");
        for n in 1..=9 {
            assert!(find(&format!("Heading {n}")).is_some(), "Heading {n}");
            assert!(find(&format!("heading{n}")).is_some());
        }
        assert!(find("Title").is_some() && find("Quote").is_some() && find("Strong").is_some() && find("No Spacing").is_some());
        assert!(find("Foo").is_none());
        assert!(all().len() >= 60, "{}", all().len());
        let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/BUILTIN-STYLES-SOURCE.txt")).unwrap();
        assert!(source.contains("SHA-256") && source.contains("Microsoft 365") && source.contains("2026-12-01"), "{source}");
        let source_en = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/BUILTIN-STYLES-EN-SOURCE.txt")).unwrap();
        assert!(source_en.contains("SHA-256") && source_en.contains("Microsoft 365") && source_en.contains("1033") && source_en.contains("2026-12-12"), "{source_en}");
        assert!(super::all_en().len() >= 60, "{}", super::all_en().len());
        let en_h1 = super::find_for(&FlowStyles::default(), "heading 1").expect("English Heading 1");
        assert_eq!(en_h1.style.run.size, Some(2000), "20 pt as English Microsoft 365 Word wrote (40 half-points)");
    }

    /// K0144 R1, R3, R9: what a blank document lacks is the style, its linked character style and the style it is based on; a document that has the style (by name, whatever its id) lacks nothing; an id that is taken is changed.
    #[test]
    fn what_a_document_lacks_is_added_and_what_it_has_is_not() {
        let blank = FlowStyles::default();
        let (added, id) = missing_for(&blank, "Heading 4").expect("a blank document lacks it");
        assert_eq!(id, "Heading4");
        let ids: Vec<&str> = added.iter().map(|(i, _)| i.as_str()).collect();
        assert!(ids.contains(&"Normal") && ids.contains(&"Heading4") && ids.contains(&"Heading4Char"), "{ids:?}");
        assert!(ids.iter().position(|i| *i == "Normal") < ids.iter().position(|i| *i == "Heading4"), "the style it is based on comes first: {ids:?}");
        let style = &added.iter().find(|(i, _)| i == "Heading4").unwrap().1;
        assert_eq!((style.based_on.as_deref(), style.next.as_deref()), (Some("Normal"), Some("Normal")));
        // A document that has it (a Japanese Word's: id `1`, name `heading 1`) is left as it is.
        let mut japanese = FlowStyles::default();
        japanese.styles.insert("1".into(), FlowStyle { kind: StyleKind::Paragraph, name: "heading 1".into(), ..FlowStyle::default() });
        assert!(missing_for(&japanese, "Heading 1").is_none());
        assert!(missing_for(&japanese, "heading1").is_none());
        // Its Normal is `a`: the heading is based on it and Normal is not added again.
        japanese.styles.insert("a".into(), FlowStyle { kind: StyleKind::Paragraph, name: "Normal".into(), ..FlowStyle::default() });
        japanese.default_paragraph = Some("a".into());
        let (added, id) = missing_for(&japanese, "Heading 2").unwrap();
        assert_eq!(id, "Heading2");
        assert!(!added.iter().any(|(_, s)| s.name == "Normal"));
        assert_eq!(added.iter().find(|(i, _)| i == "Heading2").unwrap().1.based_on.as_deref(), Some("a"));
        // An id of another style that is taken: another id.
        let mut taken = FlowStyles::default();
        taken.styles.insert("Heading3".into(), FlowStyle { kind: StyleKind::Paragraph, name: "My own".into(), ..FlowStyle::default() });
        let (_, id) = missing_for(&taken, "Heading 3").unwrap();
        assert_eq!(id, "Heading3_");
    }

    /// K0144 Q5: header, footer, toc, index and table of authorities styles are Word's measured ones (a Japanese template's document: Normal is `a`), an English template's document gets its own tabs and indents on top;
    /// what the document has is not added again.
    #[test]
    fn header_toc_index_and_toa_styles_are_the_data() {
        use super::{missing_header_footer_styles, missing_index_styles, missing_toa_styles, missing_toc_styles_for_levels};
        let mut japanese = FlowStyles::default();
        japanese.styles.insert("a".into(), FlowStyle { kind: StyleKind::Paragraph, name: "Normal".into(), ..FlowStyle::default() });
        japanese.default_paragraph = Some("a".into());
        let header = missing_header_footer_styles(&japanese, false);
        let header_style = &header.iter().find(|(_, s)| s.name == "header").unwrap().1;
        assert_eq!(header_style.para.tabs.iter().map(|t| t.position / 635).collect::<Vec<_>>(), [4252, 8504], "the Japanese template's tabs, from the data");
        assert_eq!(header_style.based_on.as_deref(), Some("a"));
        let toc = missing_toc_styles_for_levels(&japanese, [1, 3, 3, 12]);
        assert_eq!(toc.iter().filter(|(_, s)| s.name.starts_with("toc ")).map(|(_, s)| s.name.as_str()).collect::<Vec<_>>(), ["toc 1", "toc 3"]);
        assert_eq!(toc.iter().find(|(_, s)| s.name == "toc 3").unwrap().1.para.left, Some(420 * 635), "Word's toc 3: 420 twips");
        let index = missing_index_styles(&japanese, 1..=2);
        assert_eq!(index.iter().map(|(_, s)| s.name.as_str()).collect::<Vec<_>>(), ["index 1", "index 2", "index heading"]);
        assert_eq!(missing_toa_styles(&japanese).iter().map(|(_, s)| s.name.as_str()).collect::<Vec<_>>(), ["table of authorities", "toa heading"]);
        // A document that has them is given nothing; an English template's has its own numbers.
        let mut has = japanese.clone();
        for (id, style) in toc.iter().chain(header.iter()) {
            has.styles.insert(id.clone(), style.clone());
        }
        assert!(missing_toc_styles_for_levels(&has, [1, 3]).is_empty() && missing_header_footer_styles(&has, false).is_empty());
        let mut english = FlowStyles::default();
        english.styles.insert("Normal".into(), FlowStyle { kind: StyleKind::Paragraph, name: "Normal".into(), ..FlowStyle::default() });
        english.default_paragraph = Some("Normal".into());
        let header = missing_header_footer_styles(&english, true);
        let footer_style = &header.iter().find(|(_, s)| s.name == "footer").unwrap().1;
        assert_eq!(footer_style.para.tabs.iter().map(|t| t.position / 635).collect::<Vec<_>>(), [4252, 8504], "measured English Word footer tabs");
        assert_eq!(footer_style.para.after, Some(0), "measured English Word footer spacing after=0");
        let toc = missing_toc_styles_for_levels(&english, [2]);
        let toc2 = &toc.iter().find(|(_, s)| s.name == "toc 2").unwrap().1;
        assert_eq!((toc2.para.left, toc2.para.after), (Some(240 * 635), Some(100 * 635)), "measured English Word toc 2: 240 twips indent, 100 twips after");
    }

    /// K0144 Q5: caption and table of figures styles are Word's measured ones for both Japanese and English templates.
    #[test]
    fn caption_and_table_of_figures_styles_are_the_data() {
        use super::{missing_caption_styles, missing_table_of_figures_styles};
        let mut japanese = FlowStyles::default();
        japanese.styles.insert("a".into(), FlowStyle { kind: StyleKind::Paragraph, name: "Normal".into(), ..FlowStyle::default() });
        japanese.default_paragraph = Some("a".into());
        let caption = missing_caption_styles(&japanese);
        let caption = &caption.iter().find(|(_, s)| s.name == "caption").unwrap().1;
        assert_eq!((caption.run.bold, caption.run.italic), (Some(true), None), "Word's Japanese template: a bold caption");
        let figures = missing_table_of_figures_styles(&japanese);
        assert!(figures.iter().find(|(_, s)| s.name == "table of figures").unwrap().1.para.first_line.is_some(), "the measured hanging indent");
        let mut english = FlowStyles::default();
        english.styles.insert("Normal".into(), FlowStyle { kind: StyleKind::Paragraph, name: "Normal".into(), ..FlowStyle::default() });
        english.default_paragraph = Some("Normal".into());
        let caption = missing_caption_styles(&english);
        let caption = &caption.iter().find(|(_, s)| s.name == "caption").unwrap().1;
        assert_eq!((caption.run.italic, caption.run.size, caption.para.after), (Some(true), Some(900), Some(200 * 635)), "measured English Word caption: italic 9pt, after 10pt");
        let figures_en = missing_table_of_figures_styles(&english);
        let tof_en = &figures_en.iter().find(|(_, s)| s.name == "table of figures").unwrap().1;
        assert_eq!((tof_en.para.first_line, tof_en.para.after), (None, Some(0)), "measured English Word table of figures: no indent, after 0");
        assert!(missing_caption_styles(&{ let mut has = english.clone(); has.styles.insert("Caption".into(), FlowStyle { kind: StyleKind::Paragraph, name: "caption".into(), ..FlowStyle::default() }); has }).is_empty());
    }
}
