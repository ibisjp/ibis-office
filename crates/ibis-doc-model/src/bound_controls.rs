// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Content controls bound (`w:dataBinding`) to a property of the document or to an element of a custom XML part (K0434). Word shows what the property says, not the words in the control: an edit of
//! the control goes to the property, and every control bound to it says the same at once. [`follow`] gives the commands that do so, run by `Document::execute` in the same undo step.

use crate::flow::{Block, ControlLock, DocProperties, FlowDocument, FlowParagraph, FlowRun, FlowRunKind, DEFAULT_CONTROL_PROMPT};
use crate::flow_command::{FlowCommand, FlowPos, all_paragraphs_everywhere};

/// What a control is bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoundTo {
    Title,
    Subject,
    Creator,
    Keywords,
    Description,
    Category,
    ContentStatus,
    Company,
    Manager,
    /// `BoundControls::values`.
    CustomXml(usize),
}

/// The words of an element (or an attribute) of a custom XML part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomXmlValue {
    pub part: String,
    /// `w:dataBinding/@w:xpath` and `@w:prefixMappings`.
    pub xpath: String,
    pub prefixes: String,
    pub text: String,
}

/// A paragraph that a bound control is around.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundParagraph {
    pub id: u32,
    pub to: BoundTo,
    /// Its text is the control's prompt (`w:showingPlcHdr`), which is no words.
    pub prompt: Option<String>,
}

/// The bound controls of a document as it was read. (A control in a paragraph says what it is bound to itself: `ControlInfo::binding`.)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoundControls {
    /// There is one, in a paragraph or around one.
    pub any: bool,
    pub paragraphs: Vec<BoundParagraph>,
    pub values: Vec<CustomXmlValue>,
    /// The last id given in the reading (0 with no bound control): a paragraph with a higher one was made since.
    pub last_id: u32,
}

impl BoundTo {
    fn property(self, p: &mut DocProperties) -> Option<&mut Option<String>> {
        Some(match self {
            Self::Title => &mut p.title,
            Self::Subject => &mut p.subject,
            Self::Creator => &mut p.creator,
            Self::Keywords => &mut p.keywords,
            Self::Description => &mut p.description,
            Self::Category => &mut p.category,
            Self::ContentStatus => &mut p.content_status,
            Self::Company => &mut p.company,
            Self::Manager => &mut p.manager,
            Self::CustomXml(_) => return None,
        })
    }

    /// What the document says there; `None`: the property is not there.
    fn text(self, state: &State) -> Option<String> {
        match self {
            Self::CustomXml(i) => state.values.get(i).map(|v| v.text.clone()),
            _ => self.property(&mut state.properties.clone()).and_then(|p| p.clone()),
        }
    }
}

/// A bound control: `at` is the control in the paragraph, `None` when it is around it. `text`: its words, `None` while it holds what Word does not take in a control of text (a link, a field, a
/// picture, another paragraph): the save takes its binding off then (`ibis_formats::save::text_only_controls`), so the property stays as it is.
#[derive(Debug, PartialEq)]
struct Place {
    para: u32,
    at: Option<usize>,
    to: BoundTo,
    text: Option<String>,
}

/// The bound controls and what they are bound to, before an edit.
pub struct State {
    places: Vec<Place>,
    properties: DocProperties,
    values: Vec<CustomXmlValue>,
}

/// The state of `doc`; `None` when it has no bound control.
pub fn state(doc: &FlowDocument) -> Option<State> {
    doc.bound.any.then(|| State { places: places(doc), properties: doc.properties.clone(), values: doc.bound.values.clone() })
}

/// The words of a paragraph of letters, tabs and line breaks only.
pub fn words(p: &FlowParagraph) -> Option<String> {
    if !p.bookmarks.is_empty() || p.field_start.is_some() || p.field_end {
        return None;
    }
    let mut out = String::new();
    for run in &p.runs {
        if run.link.is_some() {
            return None;
        }
        let deleted = run.revision.as_ref().is_some_and(|r| r.deletion().is_some());
        match &run.kind {
            _ if deleted => {}
            FlowRunKind::Text(t) => out.push_str(t),
            FlowRunKind::Tab => out.push('\t'),
            FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => out.push('\n'),
            FlowRunKind::PageBreak | FlowRunKind::ColumnBreak | FlowRunKind::CommentStart(_) | FlowRunKind::CommentEnd(_) => {}
            _ => return None,
        }
    }
    Some(out)
}

/// `text` as `FlowCommand::InsertText` writes it in one paragraph.
fn in_one_paragraph(text: &str) -> String {
    text.replace("\r\n", "\n").replace(['\n', '\r'], "\u{b}").replace('\u{c}', "")
}

fn places(doc: &FlowDocument) -> Vec<Place> {
    let bound = &doc.bound;
    let all = all_paragraphs_everywhere(doc);
    let mut out = Vec::new();
    for (i, p) in all.iter().enumerate() {
        if let Some(b) = bound.paragraphs.iter().find(|b| b.id == p.id) {
            // Divided by Enter, the control is around the new paragraph too.
            let divided = all.get(i + 1).is_some_and(|next| next.id > bound.last_id);
            let text = words(p).filter(|_| !divided).map(|t| if b.prompt.as_ref() == Some(&t) { String::new() } else { t });
            out.push(Place { para: p.id, at: None, to: b.to, text });
        }
        let mut at = 0;
        for run in &p.runs {
            if let (Some(to), Some(text)) = (run.control.as_ref().and_then(|c| c.binding), control_text(run)) {
                out.push(Place { para: p.id, at: Some(at), to, text: Some(text) });
            }
            at += run.len();
        }
    }
    out
}

fn control_text(run: &FlowRun) -> Option<String> {
    match &run.kind {
        FlowRunKind::PlainText { text, placeholder } | FlowRunKind::RichText { text, placeholder } => Some(if *placeholder { String::new() } else { text.clone() }),
        _ => None,
    }
}

/// The commands after an edit of a document that was `before`: the property says what the edited control says, and the other controls what the property says.
pub fn follow(before: &State, doc: &FlowDocument) -> Vec<FlowCommand> {
    let Some(after) = state(doc) else { return Vec::new() };
    if before.places == after.places && before.properties == after.properties && before.values == after.values {
        return Vec::new();
    }
    let mut targets: Vec<BoundTo> = Vec::new();
    for place in &after.places {
        if !targets.contains(&place.to) {
            targets.push(place.to);
        }
    }
    let mut properties = after.properties.clone();
    let mut commands = Vec::new();
    let mut texts: Vec<(&Place, String)> = Vec::new();
    for to in targets {
        let (was, now) = (to.text(before), to.text(&after));
        let of_target = || after.places.iter().filter(move |p| p.to == to);
        let had: Vec<&Place> = before.places.iter().filter(|p| p.to == to).collect();
        let was_there = |p: &&Place| had.iter().any(|b| b.para == p.para);
        let new = if was != now {
            now.clone().unwrap_or_default()
        } else if let Some(edited) = of_target().find(|p| p.text.is_some() && was_there(p) && !had.iter().any(|b| b.para == p.para && b.text == p.text)) {
            edited.text.clone().unwrap_or_default()
        } else if let Some(now) = now.clone().filter(|_| of_target().any(|p| !was_there(&p))) {
            // A copy put in elsewhere: what it says is the property's.
            now
        } else {
            continue;
        };
        if now.clone().unwrap_or_default() != new {
            match to {
                BoundTo::CustomXml(index) => commands.push(FlowCommand::SetCustomXmlValue { index, text: new.clone() }),
                _ => {
                    if let Some(p) = to.property(&mut properties) {
                        *p = Some(new.clone()).filter(|t| !t.is_empty());
                    }
                }
            }
        }
        texts.extend(of_target().filter(|p| p.text.as_ref().is_some_and(|t| *t != new)).map(|p| (p, new.clone())));
    }
    if properties != after.properties {
        commands.push(FlowCommand::SetDocumentProperties(properties));
    }
    // (The last of a paragraph first: the places before it stay.)
    for (place, text) in texts.into_iter().rev() {
        commands.extend(set_text(doc, place, &text));
    }
    commands
}

/// The commands that make `place` say `text`.
fn set_text(doc: &FlowDocument, place: &Place, text: &str) -> Vec<FlowCommand> {
    let Some(p) = crate::flow_command::paragraph(doc, place.para) else { return Vec::new() };
    let pos = |offset: usize| FlowPos::new(place.para, offset);
    let Some(offset) = place.at else {
        let (len, text) = (p.len(), in_one_paragraph(text));
        if text.is_empty() {
            return vec![FlowCommand::Delete { from: pos(0), to: pos(len) }];
        }
        if len == 0 {
            return vec![FlowCommand::InsertText { at: pos(0), text, format: None }];
        }
        // After the first character, whose format it takes; then what was there goes.
        let end = 1 + text.chars().count();
        let mut commands = vec![FlowCommand::InsertText { at: pos(1), text, format: None }];
        if len > 1 {
            commands.push(FlowCommand::Delete { from: pos(end), to: pos(end + len - 1) });
        }
        commands.push(FlowCommand::Delete { from: pos(0), to: pos(1) });
        return commands;
    };
    let at = pos(offset);
    let placeholder = text.is_empty();
    let set = FlowCommand::SetContentControlText { at, text: if placeholder { DEFAULT_CONTROL_PROMPT.to_string() } else { text.to_string() }, placeholder };
    // A lock is for the user's edits: the property is shown all the same.
    let mut start = 0;
    let info = p.runs.iter().find_map(|r| {
        let here = start == offset && r.is_content_control();
        start += r.len();
        here.then(|| r.control.clone()).flatten()
    });
    match info.filter(|c| c.lock.keeps_content()) {
        Some(info) => {
            let open = Box::new(crate::flow::ControlInfo { lock: ControlLock::None, ..(*info).clone() });
            vec![FlowCommand::SetControlInfo { at, info: Some(open) }, set, FlowCommand::SetControlInfo { at, info: Some(info) }]
        }
        None => vec![set],
    }
}

/// A control put in another place than it was read from (pasted, taken from the other of two documents compared): bound to nothing, as the save writes it. A binding says what it means in one
/// document only.
pub fn unbind(run: &mut FlowRun) {
    if let Some(info) = run.control.as_mut().filter(|c| c.binding.is_some()) {
        info.binding = None;
        if **info == Default::default() {
            run.control = None;
        }
    }
}

/// The paragraphs of `doc`, wherever they are, given to `change`.
pub fn change_paragraphs(doc: &mut FlowDocument, change: &mut dyn FnMut(&mut FlowParagraph)) {
    // limit-ok: walks a document tree whose nest is kept by every reader and command (`MAX_TABLE_NESTING`, `valid_groups`)
    fn walk(blocks: &mut [Block], change: &mut dyn FnMut(&mut FlowParagraph)) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    change(p);
                    if p.section.as_ref().is_some_and(|s| s.parts.iter().any(Option::is_some))
                        && let Some(section) = &mut p.section
                    {
                        for part in std::sync::Arc::make_mut(section).parts.iter_mut().flatten() {
                            walk(part, change);
                        }
                    }
                }
                Block::Table(t) => {
                    for cell in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                        walk(&mut cell.blocks, change);
                    }
                }
            }
        }
    }
    for list in [&mut doc.body, &mut doc.header, &mut doc.footer, &mut doc.header_first, &mut doc.footer_first, &mut doc.header_even, &mut doc.footer_even] {
        walk(list, change);
    }
    for note in doc.footnotes.iter_mut().chain(&mut doc.endnotes) {
        walk(&mut note.blocks, change);
    }
    for comment in &mut doc.comments {
        walk(&mut comment.blocks, change);
    }
}
