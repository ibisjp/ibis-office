// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The start view (スタート画面), shown while no file is open (at launch,
//! and after ファイル > 閉じる): 新規作成 (an empty document, workbook or
//! presentation), 選択 (開く…) and, on the desktop, the recently opened
//! files.

use gpui_kit::component::ActiveTheme as _;
#[cfg(not(target_family = "wasm"))]
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::palette::rgb;

use crate::actions::Open;
use crate::editor::BaseEditor;
use crate::icons::Material;
use gpui_kit::component::Icon;

/// The colour of the links (開く…), as Office's start screen.
const LINK_COLOR: u32 = 0x0f6cbd;
/// Width of the column of the start view, in pixels.
const COLUMN_WIDTH: f32 = 560.0;
/// Height of one row of the recent files list, in pixels.
#[cfg(not(target_family = "wasm"))]
const RECENT_ROW_HEIGHT: f32 = 44.0;
/// Space left under the recent files list, to the bottom of the window, in
/// pixels; also the space above each section's title.
const BOTTOM_MARGIN: f32 = 24.0;
/// The padding around a page of 新規作成 (where its hover shows), in pixels.
const TILE_PADDING: f32 = 8.0;
/// Space between a section's title and what it shows (開く…, the list), in
/// pixels: the pages' padding, which is all the space between 新規作成 and
/// its pages (their hover reaches the title), so that every title is as far
/// from what it shows.
const TITLE_GAP: f32 = TILE_PADDING;
/// The empty edge of a 20-pixel Material icon (開く…'s folder), in pixels.
const ICON_EDGE: f32 = 3.0;

/// A section's title (新規作成, 選択, 最近開いたファイル), `above` pixels
/// below what is over it and `below` pixels above what it shows; its line as tall as its letters, so that the
/// spaces are those of the letters.
fn section_title(key: &str, above: f32, below: f32) -> Div {
    div()
        .mt(px(above))
        .mb(px(below))
        .text_sm()
        .line_height(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(crate::i18n::text(key))
}
/// The scenarios measure a pane of the wide start view (K0190 T1): a place that records its bounds there, nothing elsewhere.
#[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
fn pane_probe(id: &'static str) -> Option<impl IntoElement> {
    Some(crate::scenario::button_probe::probe_child(id))
}
#[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
fn pane_probe(_id: &'static str) -> Option<Div> {
    None
}
/// A page of 新規作成, in pixels.
const PAGE_WIDTH: f32 = 52.0;
const PAGE_HEIGHT: f32 = 66.0;
/// How far a page's badge reaches out left of the page, in pixels.
const BADGE_OVERHANG: f32 = 6.0;
/// The column's padding on each side (`px_8`), in pixels: also the space
/// between the recent files list and the 協力のお願い panel, and right of it.
pub const COLUMN_PADDING: f32 = 32.0;
/// The 協力のお願い panel right of the column: as wide as the recent files
/// list, and as narrow as this when the window is (its text wraps), in pixels.
const REQUEST_WIDTH: f32 = COLUMN_WIDTH - 2.0 * COLUMN_PADDING;
const REQUEST_MIN_WIDTH: f32 = 220.0;
/// The narrowest the column gets beside the panel, in pixels.
const COLUMN_MIN_WIDTH: f32 = 320.0;
/// The size of the panel's letters, in pixels: 1.2 times `text_sm`'s.
const REQUEST_TEXT_SIZE: f32 = 14.0 * 1.2;
/// Under this width (a phone) the start view has the 協力のお願い panel below the column, not beside it (the two do not fit side by side), in pixels.
pub(crate) const NARROW_WIDTH: f32 = COLUMN_MIN_WIDTH + REQUEST_MIN_WIDTH + 2.0 * COLUMN_PADDING;
/// The width a start window opens at: the column, the panel and the space right of it.
pub const START_WINDOW_WIDTH: f32 = COLUMN_WIDTH + REQUEST_WIDTH + COLUMN_PADDING;
/// The start window's height (K0190 D1: as before; the request is about the width): the first-run height of a window, as far as the work area holds.
pub const START_WINDOW_HEIGHT: f32 = 800.;
/// Where 協力のお願い asks for reports.
const ISSUES_URL: &str = "https://github.com/ibisjp/ibis-office/issues";

/// The window's title while no file is open: the app and its version.
pub fn start_title() -> String {
    format!("ibisOffice {}", env!("IBIS_VERSION"))
}

/// 協力のお願い, right of the column: what ibisOffice aims at, and a link to
/// GitHub's issues (opened in the default browser) for reports.
fn request_panel(muted: Hsla) -> Div {
    // The link's words go where the text has {link}.
    let report = crate::i18n::text("start.request-report");
    let link = crate::i18n::text("start.request-link");
    let (before, after) = report.split_once("{link}").unwrap_or((&report, ""));
    let range = before.len()..before.len() + link.len();
    let link_style = HighlightStyle {
        color: Some(rgb(LINK_COLOR).into()),
        underline: Some(UnderlineStyle { thickness: px(1.), color: Some(rgb(LINK_COLOR).into()), wavy: false }),
        ..Default::default()
    };
    let report = InteractiveText::new("start-request-report", StyledText::new(format!("{before}{link}{after}")).with_highlights([(range.clone(), link_style)]))
        .on_click(vec![range], |_, _, cx| crate::external::open_url(ISSUES_URL, cx));
    v_flex()
        .w(px(REQUEST_WIDTH))
        .min_w(px(REQUEST_MIN_WIDTH))
        .flex_shrink(1.0)
        .mt(px(BOTTOM_MARGIN))
        .mr(px(COLUMN_PADDING))
        .p_4()
        .gap_2()
        .rounded(px(8.))
        .bg(rgb(0xf0f4f9))
        .text_size(px(REQUEST_TEXT_SIZE))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("start.request")))
        .child(div().text_color(muted).child(crate::i18n::text("start.request-body")))
        .child(div().text_color(muted).child(report))
}

/// The start view of a narrow window (batch 2 item 1), in pixels: the space above the logo, the logo's greatest height, the open row's and the space between the parts.
const NARROW_TOP: f32 = 12.0;
const NARROW_LOGO_MAX: f32 = 90.0;
const NARROW_OPEN_ROW: f32 = 44.0;
const NARROW_GAP: f32 = 8.0;

impl BaseEditor {
    /// The start view of a window under 720 px (batch 2 item 1), from the top: the logo (at most 90 px high, and whole in the width) and the version, the recent files (they take the height
    /// that is left), 選択 (開く…) and, last, 新規作成 (the pages in a row that scrolls sideways when they do not fit). There is no 協力のお願い and no menu bar, and the view does not scroll.
    fn render_start_view_narrow(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let width = f32::from(window.viewport_size().width);
        let open = div()
            .id("start-open")
            .h(px(NARROW_OPEN_ROW))
            .flex()
            .items_center()
            .gap_2()
            .text_color(rgb(LINK_COLOR))
            .text_base()
            .line_height(px(20.))
            .cursor_pointer()
            .hover(|s| s.underline())
            .child(Icon::new(Material("folder_open")).size(px(20.)).text_color(rgb(LINK_COLOR)))
            .child(crate::i18n::text("start.open"))
            .on_click(cx.listener(|this, _, window, cx| this.open_file(&Open, window, cx)));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let open = crate::scenario::button_probe::observe_control(open, "start-open".into());
        let new_files = div()
            .id("start-new-row")
            .flex()
            .gap_4()
            .ml(px(BADGE_OVERHANG - TILE_PADDING))
            .overflow_x_scroll()
            .track_scroll(&self.start_new_scroll)
            .children(crate::format::creatable_infos().into_iter().map(|(kind, info)| self.new_file_tile(kind, info.extension, info.new_badge_color, cx)));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let new_files = new_files.child(crate::scenario::button_probe::probe_child("start-new-row"));
        // The logo: as high as the width lets it be (it is not cut at the sides, its proportions stay), and 90 at the most.
        let logo_height = ((width - 2.0 * COLUMN_PADDING) / crate::chrome::LOGO_ASPECT).clamp(0.0, NARROW_LOGO_MAX);
        let logo = div().relative().flex_none().child(crate::chrome::brand_logo("start-app-logo", logo_height, false));
        let version = Self::version_line(muted);
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let version = div().relative().child(version).child(crate::scenario::button_probe::probe_child("start-version"));
        let top = v_flex().w_full().flex_none().px(px(COLUMN_PADDING)).pt(px(NARROW_TOP)).pb(px(NARROW_GAP)).children(Self::update_button()).child(logo).child(version);
        // The recent files take what the rest leaves (the list scrolls inside itself when the files are more than the room).
        let recent = self.recent_files_list(v_flex().relative().w_full().flex_1().min_h_0().px_8(), cx);
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let recent = recent.child(crate::scenario::button_probe::probe_child("start-recent"));
        div()
            .id("start-view")
            .key_context(crate::editor::WORKSPACE_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(rgb(0xffffff))
            .flex()
            .flex_col()
            .items_stretch()
            .overflow_hidden()
            .child(top)
            .child(recent)
            .child(v_flex().w_full().flex_none().px_8().child(section_title("start.select", NARROW_GAP, 0.0)).child(div().flex().child(open)))
            .child(v_flex().w_full().flex_none().px_8().pb(px(NARROW_GAP)).child(section_title("start.new", NARROW_GAP, 0.0)).child(new_files).when_some(self.status.clone(), |d, status| d.child(div().mt_3().text_sm().text_color(muted).child(status))))
            .into_any_element()
    }

    /// The white page under the title bar while no file is open.
    pub(crate) fn render_start_view(&self, narrow: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if crate::narrow_layout::is_narrow(window) {
            return self.render_start_view_narrow(window, cx);
        }
        self.render_start_view_wide(narrow, cx).into_any_element()
    }

    /// The start view of a wide window (the columns: 新規作成, 選択, the recent files; the logo, the version and 協力のお願い beside them).
    fn render_start_view_wide(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let open = div()
            .id("start-open")
            .ml_4()
            .mt(px(-ICON_EDGE))
            .flex()
            .items_center()
            .gap_2()
            .text_color(rgb(LINK_COLOR))
            .text_base()
            .line_height(px(20.))
            .cursor_pointer()
            .hover(|s| s.underline())
            .child(Icon::new(Material("folder_open")).size(px(20.)).text_color(rgb(LINK_COLOR)))
            .child(crate::i18n::text("start.open"))
            .on_click(cx.listener(|this, _, window, cx| this.open_file(&Open, window, cx)));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let open = crate::scenario::button_probe::observe_control(open, "start-open".into());
        // The first badge's left edge under 新規作成's.
        let new_files = div().flex().gap_4().ml(px(BADGE_OVERHANG - TILE_PADDING)).children(crate::format::creatable_infos().into_iter().map(|(kind, info)| self.new_file_tile(kind, info.extension, info.new_badge_color, cx)));

        div()
            .id("start-view")
            .key_context(crate::editor::WORKSPACE_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(rgb(0xffffff))
            .flex()
            .when(narrow, |d| d.flex_col().overflow_y_scroll().items_stretch())
            .when(!narrow, |d| d.overflow_hidden().items_start())
            .child(
                v_flex()
                    .when(!narrow, |d| d.w(px(COLUMN_WIDTH)).min_w(px(COLUMN_MIN_WIDTH)).flex_shrink(1.0).h_full())
                    .when(narrow, |d| d.w_full().flex_none().min_h(px(400.)))
                    .px_8()
                    .pb(px(BOTTOM_MARGIN))
                    .children(pane_probe("start-left-pane"))
                    .child(section_title("start.new", BOTTOM_MARGIN, 0.0))
                    .child(new_files)
                    // The pages' padding (their hover) is part of the space above 選択.
                    .child(section_title("start.select", BOTTOM_MARGIN - TILE_PADDING, TITLE_GAP))
                    .child(div().flex().child(open))
                    .map(|d| self.recent_files_list(d, cx))
                    .when_some(self.status.clone(), |d, status| d.child(div().mt_3().text_sm().text_color(muted).child(status))),
            )
            .child(v_flex().when(!narrow, |d| d.w(px(REQUEST_WIDTH)).min_w(px(REQUEST_MIN_WIDTH)).flex_shrink(1.).mr(px(COLUMN_PADDING))).when(narrow, |d| d.w_full().flex_none().px(px(COLUMN_PADDING)).pb(px(BOTTOM_MARGIN))).mt(px(BOTTOM_MARGIN)).gap_4()
                .children(pane_probe("start-right-pane"))
                .children(Self::update_button())
                .child(crate::chrome::brand_logo("start-app-logo",REQUEST_WIDTH / crate::chrome::LOGO_ASPECT,true))
                .child(Self::version_line(muted))
                .child(request_panel(muted).w_full().mt_0().mr_0()))
    }

    /// 「ver.0.8.6」 under the logo, right-aligned, a little smaller than the body text.
    fn version_line(muted: Hsla) -> impl IntoElement {
        div().id("start-version").w_full().flex().justify_end().text_xs().text_color(muted).mt(px(-8.)).child(crate::i18n::format("start.version", &[("version", &env!("IBIS_VERSION"))]))
    }

    /// 「ibisOffice を更新する」 over the logo, right-aligned, when a newer version is known (never in the browser, which has no
    /// updater): a pill, white with a blue border and label whatever the theme. A click asks the update question, as the About
    /// window's button does.
    #[cfg(not(target_family = "wasm"))]
    fn update_button() -> Option<impl IntoElement> {
        crate::update::available_version()?;
        Some(
            div().w_full().flex().justify_end().child(
                div()
                    .id("start-update")
                    .px_4()
                    .py_1()
                    .rounded(px(999.))
                    .border_1()
                    // White with a blue frame and label in the dark theme too (the request's colours, not theme tokens: `rgb` would invert them).
                    .border_color(crate::palette::doc(LINK_COLOR))
                    .bg(crate::palette::doc(0xffffff))
                    .text_color(crate::palette::doc(LINK_COLOR))
                    .text_sm()
                    .cursor_pointer()
                    .child(crate::i18n::text("start.update"))
                    .on_click(|_, _, cx| crate::update::offer_again(cx)),
            ),
        )
    }
    #[cfg(target_family = "wasm")]
    fn update_button() -> Option<Div> {
        None
    }

    /// One kind of 新規作成: a blank page with the format's badge on its
    /// lower left; a click makes an empty file of it.
    fn new_file_tile(&self, kind: ibis_formats::Kind, label: &'static str, color: u32, cx: &mut Context<Self>) -> AnyElement {
        let page = div()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0xc4c7c5))
            .rounded(px(3.));
        let badge = div()
            .absolute()
            .left(px(-BADGE_OVERHANG))
            .bottom(px(8.))
            .px(px(5.))
            .py(px(1.))
            .rounded(px(3.))
            .bg(rgb(color))
            .text_color(crate::palette::doc(0xffffff))
            .text_size(px(12.))
            .font_weight(FontWeight::BOLD)
            .child(label);
        let id = SharedString::from(format!("start-new-{label}"));
        let tile = div()
            .id(id.clone())
            .p(px(TILE_PADDING))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0xf0f4f9)))
            .child(div().relative().child(page).child(badge))
            .on_click(cx.listener(move |this, _, window, cx| this.new_file(kind, window, cx)));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let tile = crate::scenario::button_probe::observe_control(tile, id.into());
        tile.into_any_element()
    }

    #[cfg(not(target_family="wasm"))]
    pub(crate) fn recent_file_actions(&self,path:std::path::PathBuf)->Vec<crate::chrome::MenuEntry>{
        vec![crate::chrome::MenuItem::tr("start.recent.remove").icon("delete").on(move|e,_,cx|{
            e.recent_files=crate::recent_files::remove(&path);crate::app::set_app_menus(cx);cx.notify();
        }).into()]
    }

    /// Look up, once and off the UI thread, which files of the recent list exist (`recent_exists`).
    #[cfg(not(target_family = "wasm"))]
    fn check_recent_exists(&self, cx: &mut Context<Self>) {
        if self.recent_checking.get() {
            return;
        }
        let unknown: Vec<std::path::PathBuf> = self.recent_files.iter().filter(|p| !self.recent_exists.contains_key(*p)).cloned().collect();
        if unknown.is_empty() {
            return;
        }
        self.recent_checking.set(true);
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { unknown.into_iter().map(|p| { let (e, place) = (crate::working_copy::available(&p), crate::working_copy::place(&p)); (p, e, place) }).collect::<Vec<_>>() }).await;
            this.update(cx, |this, cx| {
                this.recent_checking.set(false);
                for (path, exists, place) in found {
                    this.recent_exists.insert(path.clone(), exists);
                    this.recent_places.insert(path, place.into());
                }
                cx.notify();
            }).ok();
        })
        .detach();
    }

    /// 最近開いたファイル and the list of them; a file that is gone is greyed.
    #[cfg(not(target_family = "wasm"))]
    fn recent_files_list(&self, column: Div, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (foreground, muted, border, hover, background) =
            (theme.foreground, theme.muted_foreground, theme.border, theme.muted, theme.background);
        self.check_recent_exists(cx);
        let rows: Vec<AnyElement> = self
            .recent_files
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let name: SharedString = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string_lossy().into_owned())
                    .into();
                // A phone's working copy lives in a folder of the app's own: the place is the original's, as the phone names it (`working_copy::place`), nothing until it was asked.
                let dir: SharedString = if crate::mobile_os::is_mobile_os() { self.recent_places.get(path).cloned().unwrap_or_default() } else { path.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default().into() };
                // Not yet checked: drawn as existing (the check is on a background thread).
                let exists = self.recent_exists.get(path).copied().unwrap_or(true);
                let path = path.clone();
                let entries=self.recent_file_actions(path.clone());
                let context_entries=entries.clone();
                div()
                    .id(("recent-file", index))
                    .flex_shrink_0()
                    .h(px(RECENT_ROW_HEIGHT))
                    .px_3()
                    .flex()
                    .group("row-actions")
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(border)
                    .text_color(if exists { foreground } else { muted })
                    .on_mouse_down(MouseButton::Right,cx.listener(move|e,event:&MouseDownEvent,w,cx|{
                        cx.stop_propagation();e.open_hyperlink_context(event.position,context_entries.clone(),w,cx);
                    }))
                    // A gone file is greyed but still clickable: the click tells why it cannot be opened (a message box).
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_path_or_raise(path.clone(), window, cx)))
                    .child(div().flex_1().min_w_0().child(div().text_sm().truncate().child(name)).child(div().text_xs().text_color(muted).truncate().child(if !exists && crate::mobile_os::is_mobile_os() { crate::i18n::text("shell.open-original-unreadable") } else { dir })))
                    .child(crate::chrome::hover_row_actions(index,entries,&cx.weak_entity()))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty();
        // The box reaches down to the bottom margin whatever the number of files,
        // and scrolls when the window is too short for them.
        column.child(section_title("start.recent", BOTTOM_MARGIN - ICON_EDGE, TITLE_GAP)).child(
            div()
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .border_1()
                .border_color(border)
                .rounded_sm()
                .bg(background)
                .overflow_hidden()
                .child(
                    div()
                        .id("recent-files-scroll")
                        .size_full()
                        .flex()
                        .flex_col()
                        .overflow_y_scroll()
                        .track_scroll(&self.recent_scroll)
                        .when(empty, |d| {
                            d.child(
                                div()
                                    .h(px(RECENT_ROW_HEIGHT))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(crate::i18n::text("start.recent-none")),
                            )
                        })
                        .children(rows),
                )
                .vertical_scrollbar(&self.recent_scroll),
        )
    }

    /// The browser gives no file paths to reopen, so the web build has no history.
    #[cfg(target_family = "wasm")]
    fn recent_files_list(&self, column: Div, _: &mut Context<Self>) -> Div {
        column
    }
}
