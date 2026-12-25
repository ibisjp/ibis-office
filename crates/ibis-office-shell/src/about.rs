// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ヘルプ > ibisOffice について (the app menu's ibisOffice について on macOS), a dialog inside the editor window on every
//! platform (the shared dialog layer, shell/dialog.rs `InteractionLayer::About`):
//! the version, "Powered by ibisOffice" with the link to the project, the
//! copyright and the license. The "Powered by ibisOffice" line and its link
//! are the additional term under AGPL-3.0 section 7(b) (NOTICE,
//! docs/TRADEMARK.md): a derivative keeps them on its own About screen.
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Root, h_flex, v_flex};
use crate::editor::BaseEditor;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::i18n;

/// One licence or notice file belonging to a downloaded font or dictionary (#257).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LicenseFile {
    pub name: String,
    #[cfg(not(target_family = "wasm"))]
    pub path: std::path::PathBuf,
    #[cfg(target_family = "wasm")]
    pub idb_key: String,
}

/// One downloaded font or dictionary listed in the About dialog (#257).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DownloadedLicenseItem {
    pub id: String,
    pub files: Vec<LicenseFile>,
}

/// Text shown in the child dialog opened over About when a licence link is pressed (#257, uiDesignRule.md §3).
#[derive(Clone)]
pub(crate) struct AboutLicenseView {
    pub title: SharedString,
    /// The lines, and whether each is a heading.
    lines: Rc<[(SharedString, bool)]>,
    /// Only the lines in sight are laid out: the list of the bundled parts has thousands.
    list: ListState,
}

impl AboutLicenseView {
    /// A licence file as it is.
    pub(crate) fn plain(title: SharedString, body: &str) -> Self {
        Self::new(title, body.lines().map(|l| (SharedString::from(l.to_string()), false)).collect())
    }

    /// The list `scripts/gen-web-licenses.py` writes (Markdown), without the marks.
    fn markdown(title: SharedString, body: &str) -> Self {
        Self::new(title, markdown_lines(body))
    }

    fn new(title: SharedString, lines: Vec<(SharedString, bool)>) -> Self {
        let list = ListState::new(lines.len(), ListAlignment::Top, px(400.)).with_uniform_item_height(px(20.));
        Self { title, lines: lines.into(), list }
    }
}

/// The lines of the list of the bundled parts to read: headings without `#`, a table's row as its cells, and the texts between the fences as they are.
fn markdown_lines(text: &str) -> Vec<(SharedString, bool)> {
    let mut fenced = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if fenced {
            out.push((line.to_string().into(), false));
        } else if let Some(row) = line.strip_prefix('|') {
            if !row.starts_with("---") {
                out.push((row.trim_end_matches('|').split(" | ").map(str::trim).collect::<Vec<_>>().join(" / ").into(), false));
            }
        } else if line.starts_with('#') {
            out.push((line.trim_start_matches('#').trim().to_string().into(), true));
        } else {
            out.push((line.replace("**", "").into(), false));
        }
    }
    out
}

/// The licences of the bundled parts (this platform's `license.md`, as `scripts/gen-web-licenses.py` writes it): the app hands it over, once.
static LICENSES: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

pub fn register_licenses(text: &'static str) {
    let _ = LICENSES.set(text);
}

/// 同梱の部品のライセンス, where the list is in the program itself: Android's package has no file to open, as the computers' downloads have (K0305 A22).
fn bundled_licenses() -> Option<&'static str> {
    LICENSES.get().copied().filter(|_| crate::mobile_os::is_android_os())
}

pub(crate) fn bundled_licenses_view() -> Option<AboutLicenseView> {
    bundled_licenses().map(|text| AboutLicenseView::markdown(i18n::text("about.licenses").into(), text))
}

/// Control id of a licence file link in About (`tasks/doc/test-design/issue-257-about-licenses.md` §3).
pub(crate) fn license_control_id(id: &str, file: &str) -> String {
    format!("about-license-{id}-{file}")
}

/// Collect downloaded fonts and dictionaries from this PC's folders (called fresh each time About opens, #257 R3/R10/R17).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn collect_desktop_licenses() -> Vec<DownloadedLicenseItem> {
    ibis_office_base::app_data::downloaded_item_licenses()
        .into_iter()
        .map(|item| DownloadedLicenseItem {
            id: item.id,
            files: item.files.into_iter().map(|(name, path)| LicenseFile { name, path }).collect(),
        })
        .collect()
}

/// What a derivative must show (NOTICE): the line and where the link goes.
pub const POWERED_BY: &str = "Powered by ibisOffice";
pub const PROJECT_URL: &str = "https://github.com/ibisjp/ibis-office";
/// The privacy policy (Google Play asks for a link to it inside the app too; the same on every system).
pub const PRIVACY_URL: &str = "https://office.ibis.ne.jp/manual/index.html?p=oth-privacy";

/// The blue of the start view's links (`start_view.rs`): the 「新しいバージョンがあります。」 button.
const UPDATE_LINK_COLOR: u32 = 0x0f6cbd;

/// ヘルプ > ibisOffice について (and the app menu's item): open the About dialog in the editor window the user is in (the
/// active one, else any editor window; with none open, a start window is opened for it). Deferred: the action comes while
/// the window with the keys is being updated, when its editor cannot be updated.
pub fn open(cx: &mut App) {
    cx.defer(|cx| {
        let mut found = editor_window(cx);
        if found.is_none() {
            crate::app::open_editor(None, None, cx);
            found = editor_window(cx);
        }
        if let Some((handle, editor)) = found {
            editor.update(cx, |editor, cx| editor.show_about(cx));
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
    });
}

/// The editor window to show the dialog in: the active window when it is one, else the first.
fn editor_window(cx: &mut App) -> Option<(AnyWindowHandle, Entity<BaseEditor>)> {
    let of = |handle: AnyWindowHandle, cx: &mut App| -> Option<(AnyWindowHandle, Entity<BaseEditor>)> {
        let root = handle.downcast::<Root>()?;
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten()?;
        Some((handle, editor))
    };
    if let Some(found) = cx.active_window().and_then(|w| of(w, cx)) {
        return Some(found);
    }
    cx.windows().into_iter().find_map(|w| of(w, cx))
}

/// Whether the start-up check found a newer version (never in the browser).
pub fn update_available() -> bool {
    #[cfg(not(target_family = "wasm"))]
    {
        crate::update::available_version().is_some()
    }
    #[cfg(target_family = "wasm")]
    {
        false
    }
}

/// The button's click: the question the start-up check asked, once more.
fn offer_update_again(_cx: &mut App) {
    #[cfg(not(target_family = "wasm"))]
    crate::update::offer_again(_cx);
}

/// The version number alone (`ibisOffice --version`; the version line below is this, in the words of the language).
pub fn version() -> &'static str {
    env!("IBIS_VERSION")
}

/// The version line, as shown.
pub fn version_line() -> String {
    i18n::format("about.version", &[("version", &env!("IBIS_VERSION"))])
}

/// The About content (logo, version, the update button, "Powered by ibisOffice" with its link, copyright, license),
/// the dialog's content.
fn about_body(on_bundled_licenses: Rc<dyn Fn(&mut App)>, cx: &App) -> Div {
    let theme = cx.theme().clone();
    v_flex()
        .items_center()
        .justify_center()
        .gap_2()
        .child(img(crate::chrome::app_logo()).h(px(34.)).w(px(34.0 * crate::chrome::LOGO_ASPECT))) // body-picture-ok: the application logo of the About dialog, not a picture of a document
        .child(div().text_color(theme.muted_foreground).child(version_line()))
        // A newer version was found at start-up: a link-like button (no frame, no underline) asks the question again.
        .when(update_available(), |d| {
            d.child(div().id("about-update").text_color(gpui_kit::rgb(UPDATE_LINK_COLOR)).cursor_pointer().child(i18n::text("about.update-available")).on_click(|_, _, cx| offer_update_again(cx)))
        })
        .child(probed_link(div().id("about-powered").mt_3().text_color(theme.link).underline().cursor_pointer().child(POWERED_BY).on_click(|_, _, cx| crate::external::open_url(PROJECT_URL, cx)), "about-powered"))
        .child(probed_link(div().id("about-url").text_size(px(12.)).text_color(theme.link).cursor_pointer().child(PROJECT_URL).on_click(|_, _, cx| crate::external::open_url(PROJECT_URL, cx)), "about-url"))
        .child(probed_link(div().id("about-privacy").text_size(px(12.)).text_color(theme.link).underline().cursor_pointer().child(i18n::text("about.privacy")).on_click(|_, _, cx| crate::external::open_url(PRIVACY_URL, cx)), "about-privacy"))
        .when(bundled_licenses().is_some(), |d| {
            d.child(probed_link(div().id("about-licenses").text_size(px(12.)).text_color(theme.link).underline().cursor_pointer().child(i18n::text("about.licenses")).on_click(move |_, _, cx| on_bundled_licenses(cx)), "about-licenses"))
        })
        .child(div().mt_3().text_size(px(12.)).text_color(theme.muted_foreground).child("Copyright (c) ibis inc."))
        .child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(i18n::text("about.license")))
        // Hancom asks for this notice (and the line in the user's language) for products built on its published HWP specification.
        .child(div().mt_2().text_size(px(12.)).text_color(theme.muted_foreground).text_center().child(i18n::text("about.hwp-spec-credit")))
        .child(div().text_size(px(12.)).text_color(theme.muted_foreground).text_center().child(ibis_formats::hwp::SPEC_CREDIT))
}

/// The downloaded fonts/dictionaries licence section inside About (#257), shown only when at least one item is downloaded.
fn downloaded_licenses_section(
    licenses: &[DownloadedLicenseItem],
    scroll: &ScrollHandle,
    on_open_license: Rc<dyn Fn(String, LicenseFile, &mut Window, &mut App)>,
    cx: &App,
) -> Div {
    let theme = cx.theme().clone();
    let mut list = v_flex()
        .id("about-downloaded-licenses-list")
        .w_full()
        .max_h(px(340.))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .gap(px(2.));
    for item in licenses {
        let mut links = h_flex().items_center().gap_2().flex_wrap(); // ui-row-ok: read-only licence file link group in About
        for file in &item.files {
            let control_id = license_control_id(&item.id, &file.name);
            let on_open = on_open_license.clone();
            let item_id = item.id.clone();
            let file_cloned = file.clone();
            let link = div()
                .id(SharedString::from(control_id.clone()))
                .text_size(px(12.))
                .text_color(theme.link)
                .underline()
                .cursor_pointer()
                .child(file.name.clone())
                .on_click(move |_, window, cx| on_open(item_id.clone(), file_cloned.clone(), window, cx));
            links = links.child(probed_link(link, control_id));
        }
        let row = h_flex() // ui-row-ok: read-only downloaded item row in About (no input controls)
            .w_full()
            .items_center()
            .justify_between()
            .gap_2()
            .py(px(1.))
            .child(div().text_size(px(12.)).text_color(theme.foreground).child(item.id.clone()))
            .child(links);
        list = list.child(row);
    }
    v_flex()
        .w_full()
        .px_4()
        .pt_2()
        .pb_2()
        .gap_1()
        .border_t_1()
        .border_color(theme.border)
        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(i18n::text("about.downloaded-licenses")))
        .child(div().relative().w_full().child(list).child(crate::chrome::always_visible_scrollbar_overlay("about-downloaded-licenses-scrollbar", scroll.clone(), None)))
}

/// Child modal dialog showing the text of a downloaded licence file over About (#257 R4/R15, uiDesignRule.md §3).
fn render_license_child(
    view: &AboutLicenseView,
    on_close_child: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let footer = crate::chrome::action_bar().action(
        crate::chrome::ActionDefinition::new("license-view-close", i18n::text("_shell.close"), crate::chrome::ActionButtonKind::Normal).on_click(on_close_child),
    );
    let (lines, color) = (view.lines.clone(), theme.foreground);
    let body = list(view.list.clone(), move |ix, _, _| {
        let (line, heading) = &lines[ix];
        let line = if line.is_empty() { SharedString::from(" ") } else { line.clone() };
        div().px_4().pb_1().text_size(px(12.)).text_color(color).when(*heading, |d| d.pt_2().font_weight(FontWeight::SEMIBOLD)).child(line).into_any_element()
    });
    let body_box = div().id("license-view-body").w_full().h(px(420.)).min_h_0().py_3().child(body.size_full());
    crate::dialog::confirmation_surface("license-view-dialog", false).child(
        v_flex()
            .id("license-view-dialog-box")
            .w(px(520.))
            .max_w_full()
            .max_h_full()
            .rounded_lg()
            .overflow_hidden()
            .bg(theme.background)
            .text_color(theme.foreground)
            .border_1()
            .border_color(theme.border)
            .shadow_xl()
            .child(
                div()
                    .w_full()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(view.title.clone()),
            )
            .child(body_box)
            .child(crate::chrome::action_bar_host(footer.access_scope(crate::access_key::Scope::MessageBox))),
    )
}

/// The About screen: a modal dialog inside the window (shell/dialog.rs `InteractionLayer::About`), over the window's
/// confirmation surface, the same on every platform; 閉じる, Esc and Enter close it.
pub(crate) fn render_modal(
    licenses: &[DownloadedLicenseItem],
    licenses_scroll: &ScrollHandle,
    license_view: Option<&AboutLicenseView>,
    on_open_license: Rc<dyn Fn(String, LicenseFile, &mut Window, &mut App)>,
    on_bundled_licenses: Rc<dyn Fn(&mut App)>,
    on_close_license: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let footer = crate::chrome::action_bar().action(crate::chrome::ActionDefinition::new("about-close", i18n::text("_shell.close"), crate::chrome::ActionButtonKind::Normal).on_click(on_close));
    let has_licenses = !licenses.is_empty();
    let mut dialog_box = v_flex()
        .id("about-dialog-box")
        .w(px(420.))
        .max_w_full()
        .rounded_lg()
        .overflow_hidden()
        .bg(theme.background)
        .text_color(theme.foreground)
        .border_1()
        .border_color(theme.border)
        .shadow_xl()
        .child(if has_licenses { about_body(on_bundled_licenses, cx).py_3() } else { about_body(on_bundled_licenses, cx).py_6() });
    if has_licenses {
        dialog_box = dialog_box.child(downloaded_licenses_section(licenses, licenses_scroll, on_open_license, cx));
    }
    dialog_box = dialog_box.child(crate::chrome::action_bar_host(footer.access_scope(crate::access_key::Scope::MessageBox)));
    let surface = crate::dialog::confirmation_surface("about-dialog", false).child(dialog_box);
    if let Some(view) = license_view {
        surface.child(render_license_child(view, on_close_license, cx))
    } else {
        surface
    }
}

/// The scenario tests (K0087, #257) find a link by where it is drawn; otherwise the link as it is.
fn probed_link(link: gpui_kit::Stateful<gpui_kit::Div>, _id: impl Into<SharedString>) -> gpui_kit::Stateful<gpui_kit::Div> {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let link = crate::scenario::button_probe::observe_control(link, ElementId::Name(_id.into()));
    link
}

#[cfg(test)]
mod tests {
    // (Not `*`: GPUI has a `test` of its own.)
    use super::markdown_lines;

    #[test]
    fn k0305_a22_the_list_is_read_without_its_marks() {
        let lines = markdown_lines("# T\n\n| 名前 | 版 |\n|---|---|\n| a | 1 |\n- **a 1**：(c) b\n```text\n# as it is | x\n```\n");
        let lines: Vec<(&str, bool)> = lines.iter().map(|(l, h)| (l.as_ref(), *h)).collect();
        assert_eq!(lines, [("T", true), ("", false), ("名前 / 版", false), ("a / 1", false), ("- a 1：(c) b", false), ("# as it is | x", false)]);
    }
}
