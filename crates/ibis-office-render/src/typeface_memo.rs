// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What `Fonts` (shape_view.rs) answered for a typeface's name, kept (K0426): looking a name up goes through the names and the aliases of every font, and a document asks it for each of its
//! characters, always of the same few names. (A phone spent more than half of the opening of a 159-page document in it.)
//!
//! Kept in the document's `Resources`, whose `Fonts` changes in one way only once it is made (what the file says, the substitutions and the embedded fonts are given to it in `Resources::new`):
//! `Resources::follow_substitutions` gives it other substitutions, and lets go of all of this. It is also let go of when the fonts of the running app change ([`fonts_now`]), which is looked at in
//! every question, in the one place that reads what is kept (`Memo::get`).

use gpui_kit::{Font, FontWeight, SharedString};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// What the answers depend on outside `Fonts`: the fonts added while the app runs (a download, another text system) and the blocks of fonts the browser version took.
pub(crate) fn fonts_now() -> (u64, u64) {
    (crate::shape_view::fonts_generation(), crate::subset_fonts::revision())
}

/// A typeface's answers of one kind, by its name.
pub(crate) struct Memo<T> {
    made_with: Cell<(u64, u64)>,
    by_name: RefCell<HashMap<String, T>>,
}

impl<T> Default for Memo<T> {
    fn default() -> Self {
        Self { made_with: Cell::new((0, 0)), by_name: RefCell::default() }
    }
}

impl<T: Clone> Memo<T> {
    /// The answer kept for `name`, or `find`'s, which is kept from now on.
    pub(crate) fn get(&self, name: &str, find: impl FnOnce() -> T) -> T {
        let now = fonts_now();
        if self.made_with.replace(now) != now {
            self.by_name.borrow_mut().clear();
        }
        if let Some(kept) = self.by_name.borrow().get(name) {
            return kept.clone();
        }
        let found = find();
        self.by_name.borrow_mut().insert(name.to_string(), found.clone());
        found
    }
}

/// The font and what of the style besides its typeface it was made for.
#[derive(Clone)]
pub(crate) struct StyledFont {
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) kerned: bool,
    pub(crate) fallback: Option<String>,
    pub(crate) font: Font,
}

#[derive(Default)]
pub(crate) struct TypefaceMemo {
    pub(crate) available: Memo<Option<(SharedString, FontWeight)>>,
    pub(crate) measured: Memo<Option<(SharedString, FontWeight)>>,
    /// Whether the PC has the typeface itself (`Fonts::itself`).
    pub(crate) itself: Memo<bool>,
    /// The typeface Word draws a Latin and an East Asian character of the name with.
    pub(crate) word_drawn: [Memo<Option<&'static str>>; 2],
    pub(crate) office_ships: Memo<bool>,
    /// The faces of the table of the typefaces Office ships: regular, bold, italic, both.
    pub(crate) office_faces: [Memo<Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>>>; 4],
    /// Whether the typeface is one a Mac lacks itself (`Fonts::mac_word_lacks_itself`), and one of the Mac's own (`Fonts::mac_own_typeface`).
    pub(crate) mac_word_lacks: Memo<bool>,
    pub(crate) mac_own: Memo<bool>,
    /// The typeface Word draws for the name (`typeface_lookup::word_name_stand_in`).
    pub(crate) name_stand_in: Memo<Option<&'static str>>,
    pub(crate) korean_office: Memo<bool>,
    /// The advances kept for a typeface the PC may lack: regular, bold, italic, both (`fallback_widths::fallback_advance_table`).
    pub(crate) fallback_advances: [Memo<Option<&'static crate::fallback_widths::AdvanceTable>>; 4],
    /// The fonts made of a typeface, one for each style asked for.
    pub(crate) fonts: Memo<std::rc::Rc<RefCell<Vec<StyledFont>>>>,
}

#[cfg(test)]
mod tests {
    use super::Memo;

    /// An answer is found once for a name, and again when fonts came since: a downloaded one, another text system, a block of the browser's.
    #[test]
    fn an_answer_is_kept_until_the_fonts_change() {
        // (Other tests of this process may add fonts at the same time: an answer may be asked again, never kept too long, so only "asked again" is held to a change.)
        let memo = Memo::default();
        let asked = std::cell::Cell::new(0);
        let ask = |memo: &Memo<i32>| {
            memo.get("Arial", || {
                asked.set(asked.get() + 1);
                asked.get()
            })
        };
        assert_eq!(ask(&memo), 1);
        let changes: [fn(); 2] = [
            crate::shape_view::text_system_replaced,
            || crate::subset_fonts::mark_loaded("k0426", "a block"),
        ];
        for change in changes {
            let before = asked.get();
            change();
            assert_eq!(ask(&memo), before + 1, "asked again after the fonts changed");
        }
        assert!((0..100).any(|_| { let n = asked.get(); ask(&memo); asked.get() == n }), "an answer is kept");
        assert_eq!(memo.get("Calibri", || 7), 7, "each name has its own");
    }
}
