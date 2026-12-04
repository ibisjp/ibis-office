// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The kind of soft keyboard a field asks for (K0148 item 16): a field of numbers only (the spinner fields: sizes, spaces, margins) gets the number pad, as the platforms name it; a text field the
//! ordinary keyboard. The kind is worked out from the field's own spec (`chrome::SpinnerSpec`: its decimals and its least value) in one place ([`for_spec`]); the Android activity is told the
//! `EditorInfo.inputType` of it ([`android_input_type`]) when the focus moves between a number field and a text one.

/// What a field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum InputKind {
    /// Text (the ordinary keyboard).
    #[default]
    Text,
    /// Whole numbers, not below 0.
    Integer,
    /// Whole numbers that may be negative.
    SignedInteger,
    /// Numbers with a decimal point, not below 0.
    Decimal,
    /// Numbers with a decimal point that may be negative.
    SignedDecimal,
}

/// The kind of a number field of this spec: whole numbers when it shows no decimals, with a sign when its least value is below 0 (or it has none).
pub fn for_spec(spec: &crate::chrome::SpinnerSpec) -> InputKind {
    let whole = spec.integer_only || spec.decimals == Some(0);
    let signed = spec.min.is_none_or(|m| m < 0.0);
    match (whole, signed) {
        (true, false) => InputKind::Integer,
        (true, true) => InputKind::SignedInteger,
        (false, false) => InputKind::Decimal,
        (false, true) => InputKind::SignedDecimal,
    }
}

/// `android.text.InputType` of a kind: TYPE_CLASS_NUMBER (2), with TYPE_NUMBER_FLAG_DECIMAL (0x2000) and TYPE_NUMBER_FLAG_SIGNED (0x1000); text is TYPE_CLASS_TEXT (1) with
/// TYPE_TEXT_FLAG_MULTI_LINE (0x20000), what the activity's input view has always asked for.
pub const fn android_input_type(kind: InputKind) -> i32 {
    match kind {
        InputKind::Text => 0x0002_0001,
        InputKind::Integer => 0x2,
        InputKind::SignedInteger => 0x2 | 0x1000,
        InputKind::Decimal => 0x2 | 0x2000,
        InputKind::SignedDecimal => 0x2 | 0x2000 | 0x1000,
    }
}

/// `UIKeyboardType` of a kind: the default keyboard (0) for text, the number pad (4) for whole numbers, the decimal pad (8) for numbers with a decimal point; iOS has no pad with a minus sign, so the
/// numbers that may be negative get the numbers and punctuation keyboard (2).
pub const fn ios_keyboard_type(kind: InputKind) -> i32 {
    match kind {
        InputKind::Text => 0,
        InputKind::Integer => 4,
        InputKind::Decimal => 8,
        InputKind::SignedInteger | InputKind::SignedDecimal => 2,
    }
}

/// The kind is told to the platform (once, when it changes).
pub fn tell_platform(kind: InputKind) {
    #[cfg(target_os = "android")]
    {
        static LAST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
        let input_type = android_input_type(kind);
        if LAST.swap(input_type, std::sync::atomic::Ordering::Relaxed) != input_type {
            gpui_android::set_input_type(input_type);
        }
    }
    #[cfg(target_os = "ios")]
    gpui_ios::set_keyboard_type(ios_keyboard_type(kind));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = kind;
}
