// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust, linear-time (ReDoS-resistant) PII candidate scanner for PDF redaction (#405 Step B: R17, R18).
//!
//! Scans positioned glyphs extracted directly from PDF content streams (including Form XObjects,
//! `TJ`-split strings, horizontal/vertical writing, and line wraps) using single-pass deterministic
//! state machines and KMP substring search. Zero backtracking regex engines are used.

use std::collections::{HashMap, HashSet};

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, ObjectId};
use crate::redaction::content::{
    Matrix, RectF64, collect_page_content_bytes, parse_content_stream, resolve_inherited_resources,
};
use crate::redaction::font::{ResolvedFont, WritingMode, resolve_font};
use crate::redaction::verify::glyph_page_bbox;
use crate::redaction::RedactionRegion;
use crate::scene::{PdfRect, collect_pages};
use crate::Result;

const MAX_FORM_DEPTH: usize = 32;
const MAX_EMAIL_LOCAL_LEN: usize = 64;
const MAX_EMAIL_DOMAIN_LEN: usize = 255;
const MAX_FIELD_VALUE_CHARS: usize = 80;
const MAX_DIGIT_RUN_FOR_MATCH: usize = 20;

/// Built-in PII detection preset category (R17).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PiiPreset {
    /// Japanese Individual Number (マイナンバー: 12 digits with valid check digit).
    MyNumber,
    /// Japanese Corporate Number (法人番号: 13 digits with valid leading check digit).
    CorporateNumber,
    /// Telephone number (landline, mobile, toll-free, IP; 10–11 digits starting with 0).
    Phone,
    /// Email address (`local@domain.tld`).
    Email,
    /// Japanese postal code (`〒NNN-NNNN` or standalone `NNN-NNNN`).
    PostalCode,
    /// Bank account number (`口座番号` / `普通` / `当座` / `貯蓄` + 7 digits).
    BankAccount,
    /// Name / address field values following field labels (`氏名`, `住所`, `所在地`, etc.).
    NameAddressField,
}

impl PiiPreset {
    /// All built-in presets in standard display order.
    pub const ALL: &'static [PiiPreset] = &[
        PiiPreset::MyNumber,
        PiiPreset::CorporateNumber,
        PiiPreset::Phone,
        PiiPreset::Email,
        PiiPreset::PostalCode,
        PiiPreset::BankAccount,
        PiiPreset::NameAddressField,
    ];

    /// Stable machine identifier (snake_case, used by MCP and serialization).
    pub const fn as_str(self) -> &'static str {
        match self {
            PiiPreset::MyNumber => "my_number",
            PiiPreset::CorporateNumber => "corporate_number",
            PiiPreset::Phone => "phone",
            PiiPreset::Email => "email",
            PiiPreset::PostalCode => "postal_code",
            PiiPreset::BankAccount => "bank_account",
            PiiPreset::NameAddressField => "name_address_field",
        }
    }

    /// Parse a preset name (case-insensitive, hyphen or underscore).
    pub fn from_str_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "my_number" | "mynumber" => Some(PiiPreset::MyNumber),
            "corporate_number" | "corporatenumber" | "corp_number" => {
                Some(PiiPreset::CorporateNumber)
            }
            "phone" | "tel" | "telephone" => Some(PiiPreset::Phone),
            "email" | "mail" => Some(PiiPreset::Email),
            "postal_code" | "postal" | "zip" => Some(PiiPreset::PostalCode),
            "bank_account" | "account" => Some(PiiPreset::BankAccount),
            "name_address_field" | "name_address" | "address" | "name" => {
                Some(PiiPreset::NameAddressField)
            }
            _ => None,
        }
    }
}

/// What kind of rule produced a [`RedactionCandidate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CandidateKind {
    Preset(PiiPreset),
    CustomPhrase,
    ManualRect,
}

impl CandidateKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            CandidateKind::Preset(p) => p.as_str(),
            CandidateKind::CustomPhrase => "custom_phrase",
            CandidateKind::ManualRect => "manual_rect",
        }
    }
}

/// A detected (or manually added) redaction candidate on a PDF page.
#[derive(Clone, Debug, PartialEq)]
pub struct RedactionCandidate {
    /// Stable 1-based sequence ID within this scan result.
    pub id: usize,
    /// 0-based page index.
    pub page_index: usize,
    /// One or more PDF user-space rectangles covering the matched glyphs (one per line segment when wrapped).
    pub rects: Vec<PdfRect>,
    /// Matched display text (shown in UI/MCP candidate list for user confirmation; NEVER logged or written to audit JSON).
    pub matched_text: String,
    /// Which preset or rule produced this candidate.
    pub kind: CandidateKind,
    /// Suggested disclosure exemption reason label (e.g. `"5条1号"` for `ja`, editable by user).
    pub reason_label: String,
    /// Whether this candidate is enabled for redaction (default `true`).
    pub enabled: bool,
}

impl RedactionCandidate {
    /// Expand this candidate (if enabled) into one or more [`RedactionRegion`] values.
    pub fn to_regions(&self) -> Vec<RedactionRegion> {
        if !self.enabled {
            return Vec::new();
        }
        let reason = (!self.reason_label.trim().is_empty()).then(|| self.reason_label.clone());
        self.rects
            .iter()
            .copied()
            .map(|rect| RedactionRegion {
                page_index: self.page_index,
                rect,
                reason_label: reason.clone(),
            })
            .collect()
    }
}

/// Options for [`find_pdf_redaction_candidates`].
#[derive(Clone, Debug)]
pub struct CandidateSearchOptions {
    /// Built-in PII presets to run (default: all 7 presets).
    pub presets: Vec<PiiPreset>,
    /// User-supplied custom phrases to match (spans `TJ` splits and line wraps).
    pub custom_phrases: Vec<String>,
    /// Password to open an encrypted PDF, if needed.
    pub password: Option<String>,
    /// BCP-47 / locale prefix (e.g. `"ja"`, `"en"`) used to choose default reason labels (D2).
    pub locale: String,
}

impl Default for CandidateSearchOptions {
    fn default() -> Self {
        Self {
            presets: PiiPreset::ALL.to_vec(),
            custom_phrases: Vec::new(),
            password: None,
            locale: "ja".to_string(),
        }
    }
}

/// Default disclosure exemption reason label for a candidate kind and locale (D2 / R17).
pub fn default_reason_label(kind: CandidateKind, locale: &str) -> &'static str {
    let is_ja = locale.to_ascii_lowercase().starts_with("ja");
    match kind {
        CandidateKind::Preset(PiiPreset::CorporateNumber) => {
            if is_ja { "5条2号イ" } else { "Corporate Info" }
        }
        CandidateKind::Preset(_) => {
            if is_ja { "5条1号" } else { "Personal Info" }
        }
        CandidateKind::CustomPhrase | CandidateKind::ManualRect => {
            if is_ja { "5条1号" } else { "Redacted" }
        }
    }
}

/// Validate a 12-digit Japanese Individual Number (マイナンバー) check digit.
pub fn is_valid_my_number(digits: &[u8]) -> bool {
    if digits.len() != 12 {
        return false;
    }
    // Reject all-identical digits (e.g. 000000000000, 111111111111) as non-real placeholder numbers.
    if digits.iter().all(|&d| d == digits[0]) {
        return false;
    }
    let mut sum: u32 = 0;
    for n in 1..=11usize {
        let p = u32::from(digits[11 - n]);
        let q = if n <= 6 { (n + 1) as u32 } else { (n - 5) as u32 };
        sum += p * q;
    }
    let rem = sum % 11;
    let expected = if rem <= 1 { 0 } else { (11 - rem) as u8 };
    digits[11] == expected
}

/// Validate a 13-digit Japanese Corporate Number (法人番号) check digit.
pub fn is_valid_corporate_number(digits: &[u8]) -> bool {
    if digits.len() != 13 {
        return false;
    }
    if digits[0] == 0 || digits[0] > 9 {
        return false;
    }
    let mut sum: u32 = 0;
    for n in 1..=12usize {
        let p = u32::from(digits[13 - n]);
        let q = if n % 2 == 1 { 1 } else { 2 };
        sum += p * q;
    }
    let expected = (9 - (sum % 9)) as u8;
    digits[0] == expected
}

/// A single plain-text match produced by [`scan_text_for_candidates`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextMatch {
    /// Start index in `chars` (character offset, inclusive).
    pub char_start: usize,
    /// End index in `chars` (character offset, exclusive).
    pub char_end: usize,
    /// Matched substring (newlines stripped for compact display).
    pub matched_text: String,
    /// Rule that matched.
    pub kind: CandidateKind,
}

/// Linear-time ($O(n)$) PII & custom-phrase scanner on a plain string (R17 / R18 / T17 / T18).
///
/// Guarantees worst-case linear time even on pathological inputs such as 1,000,000 alternating
/// digits and hyphens or 100,000 `@` characters.
pub fn scan_text_for_candidates(
    text: &str,
    presets: &[PiiPreset],
    custom_phrases: &[String],
) -> Vec<TextMatch> {
    let chars: Vec<char> = text.chars().collect();
    scan_chars_for_candidates(&chars, presets, custom_phrases)
}

fn scan_chars_for_candidates(
    chars: &[char],
    presets: &[PiiPreset],
    custom_phrases: &[String],
) -> Vec<TextMatch> {
    if chars.is_empty() {
        return Vec::new();
    }
    let preset_set: HashSet<PiiPreset> = presets.iter().copied().collect();
    let mut matches: Vec<TextMatch> = Vec::new();

    if preset_set.contains(&PiiPreset::MyNumber)
        || preset_set.contains(&PiiPreset::CorporateNumber)
        || preset_set.contains(&PiiPreset::Phone)
        || preset_set.contains(&PiiPreset::PostalCode)
    {
        scan_digit_patterns(chars, &preset_set, &mut matches);
    }
    if preset_set.contains(&PiiPreset::Email) {
        scan_emails(chars, &mut matches);
    }
    if preset_set.contains(&PiiPreset::BankAccount) {
        scan_bank_accounts(chars, &mut matches);
    }
    if preset_set.contains(&PiiPreset::NameAddressField) {
        scan_name_address_fields(chars, &mut matches);
    }
    for phrase in custom_phrases {
        if !phrase.trim().is_empty() {
            scan_custom_phrase_kmp(chars, phrase, &mut matches);
        }
    }

    // Sort deterministically by position and priority, then remove exact duplicates / dominated overlaps.
    matches.sort_by(|a, b| {
        a.char_start
            .cmp(&b.char_start)
            .then_with(|| b.char_end.cmp(&a.char_end))
            .then_with(|| kind_priority(a.kind).cmp(&kind_priority(b.kind)))
    });
    dedup_overlapping_matches(matches)
}

fn kind_priority(kind: CandidateKind) -> u8 {
    match kind {
        CandidateKind::CustomPhrase => 0,
        CandidateKind::Preset(PiiPreset::CorporateNumber) => 1,
        CandidateKind::Preset(PiiPreset::MyNumber) => 2,
        CandidateKind::Preset(PiiPreset::BankAccount) => 3,
        CandidateKind::Preset(PiiPreset::Phone) => 4,
        CandidateKind::Preset(PiiPreset::PostalCode) => 5,
        CandidateKind::Preset(PiiPreset::Email) => 6,
        CandidateKind::Preset(PiiPreset::NameAddressField) => 7,
        CandidateKind::ManualRect => 8,
    }
}

fn dedup_overlapping_matches(sorted: Vec<TextMatch>) -> Vec<TextMatch> {
    let mut out: Vec<TextMatch> = Vec::new();
    for m in sorted {
        let duplicate_or_subsumed = out.iter().any(|prev| {
            // Exact same span or already covered by a higher-priority preset of the same digit span.
            (prev.char_start == m.char_start && prev.char_end == m.char_end)
                || (prev.char_start <= m.char_start
                    && prev.char_end >= m.char_end
                    && !matches!(m.kind, CandidateKind::CustomPhrase))
        });
        if !duplicate_or_subsumed {
            out.push(m);
        }
    }
    out
}

#[inline]
fn to_ascii_digit(ch: char) -> Option<u8> {
    match ch {
        '0'..='9' => Some((ch as u32 - '0' as u32) as u8),
        '０'..='９' => Some((ch as u32 - '０' as u32) as u8),
        _ => None,
    }
}

#[inline]
fn is_dash(ch: char) -> bool {
    matches!(
        ch,
        '-' | '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' | 'ー' | '－'
    )
}

#[inline]
fn is_digit_separator(ch: char) -> bool {
    is_dash(ch) || matches!(ch, ' ' | '\u{3000}' | '(' | ')' | '（' | '）' | '\n' | '\r')
}

#[inline]
fn is_postal_mark(ch: char) -> bool {
    ch == '〒'
}

fn compact_slice(chars: &[char], start: usize, end: usize) -> String {
    chars[start..end]
        .iter()
        .copied()
        .filter(|&c| c != '\n' && c != '\r')
        .collect()
}

/// Single-pass $O(n)$ scanner for digit-based presets (MyNumber, CorporateNumber, Phone, PostalCode).
///
/// Groups contiguous runs of digits and separators in one pass. Runs with more than
/// `MAX_DIGIT_RUN_FOR_MATCH` digits (e.g. a 1M alternating digit-hyphen adversarial string)
/// are consumed in $O(1)$ per character and skipped without backtracking.
fn scan_digit_patterns(
    chars: &[char],
    presets: &HashSet<PiiPreset>,
    out: &mut Vec<TextMatch>,
) {
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        // Optional leading 〒 or opening parenthesis before a digit run.
        let lead_start = i;
        let has_postal_mark = is_postal_mark(chars[i]);
        if has_postal_mark {
            i += 1;
            while i < n && matches!(chars[i], ' ' | '\u{3000}' | '\n' | '\r') {
                i += 1;
            }
        }
        let has_open_paren = i < n && matches!(chars[i], '(' | '（');
        if has_open_paren {
            if i + 1 < n && to_ascii_digit(chars[i + 1]).is_some() {
                i += 1;
            } else {
                i = lead_start + 1;
                continue;
            }
        }
        if i >= n || to_ascii_digit(chars[i]).is_none() {
            i = lead_start + 1;
            continue;
        }
        // Do not start inside an alphanumeric identifier (e.g. `id1234567890`).
        if !has_postal_mark
            && !has_open_paren
            && lead_start > 0
            && is_ascii_alnum(chars[lead_start - 1])
        {
            while i < n && to_ascii_digit(chars[i]).is_some() {
                i += 1;
            }
            continue;
        }

        // Consume one contiguous digit+separator run in a single linear pass.
        let run_start = if has_postal_mark || has_open_paren {
            lead_start
        } else {
            i
        };
        let mut digits: Vec<u8> = Vec::new();
        let mut digit_count_total: usize = 0;
        let mut last_digit_idx = i;
        let mut has_dash = false;
        let mut has_space_or_paren = has_open_paren;
        let mut groups: Vec<usize> = Vec::new();
        let mut cur_group_len = 0usize;
        let mut sep_streak = 0usize;

        while i < n {
            if let Some(d) = to_ascii_digit(chars[i]) {
                digit_count_total += 1;
                if digit_count_total <= MAX_DIGIT_RUN_FOR_MATCH {
                    digits.push(d);
                }
                last_digit_idx = i;
                cur_group_len += 1;
                sep_streak = 0;
                i += 1;
            } else if is_digit_separator(chars[i]) {
                // Allow up to 2 consecutive separators (e.g. ") " or "-\n"), break on longer whitespace runs.
                let is_break_sep = matches!(chars[i], '\n' | '\r');
                if sep_streak >= 2 || (is_break_sep && sep_streak >= 1 && !has_dash) {
                    break;
                }
                // Look ahead 1-2 chars: only consume separator if followed by a digit (or another separator+digit).
                let next_is_digit_soon = (i + 1 < n && to_ascii_digit(chars[i + 1]).is_some())
                    || (i + 2 < n
                        && is_digit_separator(chars[i + 1])
                        && to_ascii_digit(chars[i + 2]).is_some());
                if !next_is_digit_soon {
                    break;
                }
                if cur_group_len > 0 {
                    groups.push(cur_group_len);
                    cur_group_len = 0;
                }
                if is_dash(chars[i]) {
                    has_dash = true;
                } else if matches!(chars[i], ' ' | '\u{3000}' | '(' | ')' | '（' | '）') {
                    has_space_or_paren = true;
                }
                sep_streak += 1;
                i += 1;
            } else {
                break;
            }
        }
        if cur_group_len > 0 {
            groups.push(cur_group_len);
        }

        // Skip overly long runs immediately (O(n) ReDoS protection for T18).
        if digit_count_total > MAX_DIGIT_RUN_FOR_MATCH || digits.is_empty() {
            continue;
        }
        let run_end = last_digit_idx + 1;
        // Do not match if immediately followed by an ASCII letter (e.g. hex hash or product code).
        if run_end < n && chars[run_end].is_ascii_alphabetic() {
            continue;
        }

        // Evaluate presets in descending specificity order.
        if has_postal_mark {
            if presets.contains(&PiiPreset::PostalCode) && digits.len() == 7 {
                out.push(TextMatch {
                    char_start: run_start,
                    char_end: run_end,
                    matched_text: compact_slice(chars, run_start, run_end),
                    kind: CandidateKind::Preset(PiiPreset::PostalCode),
                });
            }
            continue;
        }

        if presets.contains(&PiiPreset::CorporateNumber)
            && digits.len() == 13
            && !has_open_paren
            && is_valid_corporate_number(&digits)
        {
            out.push(TextMatch {
                char_start: run_start,
                char_end: run_end,
                matched_text: compact_slice(chars, run_start, run_end),
                kind: CandidateKind::Preset(PiiPreset::CorporateNumber),
            });
            continue;
        }

        if presets.contains(&PiiPreset::MyNumber)
            && digits.len() == 12
            && !has_open_paren
            && is_valid_my_number(&digits)
        {
            out.push(TextMatch {
                char_start: run_start,
                char_end: run_end,
                matched_text: compact_slice(chars, run_start, run_end),
                kind: CandidateKind::Preset(PiiPreset::MyNumber),
            });
            continue;
        }

        if presets.contains(&PiiPreset::Phone)
            && is_japanese_phone_digits(&digits, &groups, has_dash || has_space_or_paren)
        {
            out.push(TextMatch {
                char_start: run_start,
                char_end: run_end,
                matched_text: compact_slice(chars, run_start, run_end),
                kind: CandidateKind::Preset(PiiPreset::Phone),
            });
            continue;
        }

        if presets.contains(&PiiPreset::PostalCode)
            && digits.len() == 7
            && has_dash
            && groups.as_slice() == [3, 4]
        {
            out.push(TextMatch {
                char_start: run_start,
                char_end: run_end,
                matched_text: compact_slice(chars, run_start, run_end),
                kind: CandidateKind::Preset(PiiPreset::PostalCode),
            });
        }
    }
}

fn is_japanese_phone_digits(digits: &[u8], groups: &[usize], has_separator: bool) -> bool {
    if digits.first() != Some(&0) {
        return false;
    }
    match digits.len() {
        11 => {
            // Mobile / IP / toll-free: 090/080/070/050/060/020/0800
            let is_valid_prefix = matches!(
                (digits[1], digits[2]),
                (7, 0) | (8, 0) | (9, 0) | (5, 0) | (6, 0) | (2, 0)
            ) || (digits[1] == 8 && digits[2] == 0 && digits[3] == 0);
            if !is_valid_prefix {
                return false;
            }
            !has_separator || matches!(groups, [3, 4, 4] | [4, 3, 4] | [3, 8] | [11])
        }
        10 => {
            // Landline (03, 06, 045, 0120, etc.): second digit 1..=9
            if digits[1] == 0 {
                return false;
            }
            if !has_separator {
                return true;
            }
            // Standard 3-group Japanese area-exchange-subscriber splits or 2-group splits
            groups.len() == 3
                && groups[0] >= 2
                && groups[0] <= 5
                && groups[1] >= 1
                && groups[1] <= 4
                && groups[2] >= 3
                && groups[2] <= 4
                || (groups.len() == 2 && groups[0] >= 2 && groups[0] <= 5)
        }
        _ => false,
    }
}

#[inline]
fn is_ascii_alnum(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
}

#[inline]
fn is_email_local_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(ch, '.' | '_' | '%' | '+' | '-')
        || matches!(ch, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
}

#[inline]
fn is_email_domain_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-')
}

/// Single-pass $O(n)$ email scanner anchored on `@` / `＠`.
///
/// Each `@` scans at most `MAX_EMAIL_LOCAL_LEN` (64) chars backward and `MAX_EMAIL_DOMAIN_LEN` (255)
/// chars forward, stopping immediately on another `@`, guaranteeing strict $O(n)$ even on 100k `@`s.
fn scan_emails(chars: &[char], out: &mut Vec<TextMatch>) {
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        if chars[i] != '@' && chars[i] != '＠' {
            i += 1;
            continue;
        }
        // Scan backward for local part (allow a single line-wrap newline inside local part).
        let mut start = i;
        let mut local_len = 0usize;
        let mut cur = i;
        while cur > 0 && local_len < MAX_EMAIL_LOCAL_LEN {
            let prev = cur - 1;
            let c = chars[prev];
            if is_email_local_char(c) {
                start = prev;
                local_len += 1;
                cur = prev;
            } else if matches!(c, '\n' | '\r')
                && prev > 0
                && is_email_local_char(chars[prev - 1])
            {
                cur = prev;
            } else {
                break;
            }
        }
        if local_len == 0 {
            i += 1;
            continue;
        }
        // Trim leading dots in local part.
        while start < i && (chars[start] == '.' || matches!(chars[start], '\n' | '\r')) {
            start += 1;
        }
        if start >= i {
            i += 1;
            continue;
        }

        // Scan forward for domain part (allow a single line-wrap newline inside domain).
        let mut end = i + 1;
        let mut domain_len = 0usize;
        let mut domain_chars: Vec<char> = Vec::new();
        let mut j = i + 1;
        while j < n && domain_len < MAX_EMAIL_DOMAIN_LEN {
            let c = chars[j];
            if is_email_domain_char(c) {
                domain_chars.push(c);
                domain_len += 1;
                j += 1;
                end = j;
            } else if matches!(c, '\n' | '\r')
                && j + 1 < n
                && is_email_domain_char(chars[j + 1])
            {
                j += 1;
            } else {
                break;
            }
        }

        // Trim trailing dots/dashes from domain.
        while end > i + 1
            && matches!(chars[end - 1], '.' | '-' | '\n' | '\r')
        {
            if !matches!(chars[end - 1], '\n' | '\r') {
                domain_chars.pop();
            }
            end -= 1;
        }

        if is_valid_email_domain(&domain_chars) {
            out.push(TextMatch {
                char_start: start,
                char_end: end,
                matched_text: compact_slice(chars, start, end),
                kind: CandidateKind::Preset(PiiPreset::Email),
            });
            i = end;
        } else {
            i += 1;
        }
    }
}

fn is_valid_email_domain(domain: &[char]) -> bool {
    if domain.len() < 4 || !domain.contains(&'.') {
        return false;
    }
    let mut label_len = 0usize;
    let mut last_label_len = 0usize;
    let mut last_label_all_alpha = true;
    for &c in domain {
        if c == '.' {
            if label_len == 0 {
                return false;
            }
            label_len = 0;
            last_label_len = 0;
            last_label_all_alpha = true;
        } else {
            label_len += 1;
            last_label_len += 1;
            if !c.is_ascii_alphabetic() {
                last_label_all_alpha = false;
            }
        }
    }
    last_label_len >= 2 && last_label_all_alpha
}

const BANK_KEYWORDS: &[&str] = &["口座番号", "普通預金", "当座預金", "貯蓄預金", "普通", "当座", "貯蓄", "口座"];

/// Linear-time scanner for Japanese bank account numbers (`口座番号`/`普通`/`当座` + 7 digits).
fn scan_bank_accounts(chars: &[char], out: &mut Vec<TextMatch>) {
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let Some(kw_len) = match_keyword_at(chars, i, BANK_KEYWORDS) else {
            i += 1;
            continue;
        };
        let mut j = i + kw_len;
        // Skip optional punctuation/spaces/single newline between keyword and account number.
        let mut skipped = 0usize;
        while j < n
            && skipped < 12
            && matches!(
                chars[j],
                ':' | '：' | ' ' | '\u{3000}' | 'N' | 'o' | '.' | '．' | '番' | '号' | '（' | '）' | '(' | ')' | '\n' | '\r'
            )
        {
            j += 1;
            skipped += 1;
        }
        // Check for a 7-digit account number (allowing optional spaces/hyphens/newline).
        if j < n && to_ascii_digit(chars[j]).is_some() {
            let num_start = j;
            let mut digit_count = 0usize;
            let mut last_digit = j;
            let mut k = j;
            while k < n && k - num_start < 16 {
                if to_ascii_digit(chars[k]).is_some() {
                    digit_count += 1;
                    last_digit = k;
                    k += 1;
                } else if is_digit_separator(chars[k])
                    && k + 1 < n
                    && to_ascii_digit(chars[k + 1]).is_some()
                {
                    k += 1;
                } else {
                    break;
                }
            }
            if digit_count == 7 {
                out.push(TextMatch {
                    char_start: num_start,
                    char_end: last_digit + 1,
                    matched_text: compact_slice(chars, num_start, last_digit + 1),
                    kind: CandidateKind::Preset(PiiPreset::BankAccount),
                });
                i = last_digit + 1;
                continue;
            }
        }
        i += kw_len;
    }
}

const NAME_ADDRESS_KEYWORDS: &[&str] = &[
    "氏名",
    "名前",
    "代表者名",
    "代表者",
    "申請者",
    "担当者",
    "住所",
    "所在地",
    "居所",
];

/// Linear-time scanner for name/address values after labeled fields (`氏名：...`, `住所：...`).
fn scan_name_address_fields(chars: &[char], out: &mut Vec<TextMatch>) {
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let Some(kw_len) = match_keyword_at(chars, i, NAME_ADDRESS_KEYWORDS) else {
            i += 1;
            continue;
        };
        let mut j = i + kw_len;
        // Require an explicit label delimiter (`:` / `：` / space / full-width space).
        let mut saw_delim = false;
        while j < n && matches!(chars[j], ':' | '：' | ' ' | '\u{3000}') {
            saw_delim = true;
            j += 1;
        }
        if !saw_delim || j >= n || matches!(chars[j], '\n' | '\r') {
            i += kw_len;
            continue;
        }
        let val_start = j;
        let mut val_end = j;
        let mut count = 0usize;
        while j < n && count < MAX_FIELD_VALUE_CHARS {
            let c = chars[j];
            if matches!(c, '\n' | '\r' | '。' | '、' | ',' | ';') {
                break;
            }
            // Stop before another field label if separated by space.
            if matches!(c, ' ' | '\u{3000}')
                && j + 1 < n
                && match_keyword_at(chars, j + 1, NAME_ADDRESS_KEYWORDS).is_some()
            {
                break;
            }
            if !matches!(c, ' ' | '\u{3000}') {
                val_end = j + 1;
            }
            j += 1;
            count += 1;
        }
        if val_end > val_start {
            let matched = compact_slice(chars, val_start, val_end);
            if matched.chars().count() >= 2 {
                out.push(TextMatch {
                    char_start: val_start,
                    char_end: val_end,
                    matched_text: matched,
                    kind: CandidateKind::Preset(PiiPreset::NameAddressField),
                });
            }
        }
        i = j.max(i + kw_len);
    }
}

fn match_keyword_at(chars: &[char], pos: usize, keywords: &[&str]) -> Option<usize> {
    'kw: for &kw in keywords {
        let mut k = pos;
        let mut count = 0usize;
        for expected in kw.chars() {
            if k >= chars.len() || chars[k] != expected {
                continue 'kw;
            }
            k += 1;
            count += 1;
        }
        return Some(count);
    }
    None
}

/// Normalize a character for custom phrase matching (full-width ASCII -> half-width lowercase).
#[inline]
fn normalize_phrase_char(ch: char) -> char {
    match ch {
        '０'..='９' => char::from_u32(ch as u32 - '０' as u32 + '0' as u32).unwrap_or(ch),
        'Ａ'..='Ｚ' => char::from_u32(ch as u32 - 'Ａ' as u32 + 'a' as u32).unwrap_or(ch),
        'ａ'..='ｚ' => char::from_u32(ch as u32 - 'ａ' as u32 + 'a' as u32).unwrap_or(ch),
        'A'..='Z' => ch.to_ascii_lowercase(),
        c if is_dash(c) => '-',
        other => other,
    }
}

/// Linear-time KMP search for a custom phrase, spanning line-wraps (`\n` / `\r`) transparently.
fn scan_custom_phrase_kmp(chars: &[char], phrase: &str, out: &mut Vec<TextMatch>) {
    let needle: Vec<char> = phrase
        .chars()
        .filter(|&c| c != '\n' && c != '\r')
        .map(normalize_phrase_char)
        .collect();
    if needle.is_empty() {
        return;
    }

    // Build KMP prefix table in O(m).
    // limit-ok: bounded by caller-supplied search phrase length
    let mut lps = vec![0usize; needle.len()];
    let mut len = 0usize;
    let mut idx = 1usize;
    while idx < needle.len() {
        if needle[idx] == needle[len] {
            len += 1;
            lps[idx] = len;
            idx += 1;
        } else if len > 0 {
            len = lps[len - 1];
        } else {
            lps[idx] = 0;
            idx += 1;
        }
    }

    // Filter out soft line-breaks from haystack while keeping exact original indices.
    // limit-ok: bounded by caller-supplied character buffer already in memory
    let mut hay_chars: Vec<char> = Vec::with_capacity(chars.len());
    // limit-ok: bounded by caller-supplied character buffer already in memory
    let mut hay_orig: Vec<usize> = Vec::with_capacity(chars.len());
    for (orig_idx, &ch) in chars.iter().enumerate() {
        if ch != '\n' && ch != '\r' {
            hay_chars.push(normalize_phrase_char(ch));
            hay_orig.push(orig_idx);
        }
    }

    // Standard KMP scan in O(n).
    let mut h = 0usize;
    let mut k = 0usize;
    while h < hay_chars.len() {
        if hay_chars[h] == needle[k] {
            h += 1;
            k += 1;
            if k == needle.len() {
                let start = hay_orig[h - k];
                let end = hay_orig[h - 1] + 1;
                out.push(TextMatch {
                    char_start: start,
                    char_end: end,
                    matched_text: compact_slice(chars, start, end),
                    kind: CandidateKind::CustomPhrase,
                });
                k = lps[k - 1];
            }
        } else if k > 0 {
            k = lps[k - 1];
        } else {
            h += 1;
        }
    }
}

/// A single decoded glyph with its exact PDF user-space bounding box.
#[derive(Clone, Debug)]
struct PositionedGlyph {
    ch: char,
    bbox: RectF64,
    vertical: bool,
    font_size: f64,
}

/// Scan a PDF byte buffer and return positioned [`RedactionCandidate`] entries across all pages.
pub fn find_pdf_redaction_candidates(
    pdf_bytes: &[u8],
    options: &CandidateSearchOptions,
) -> Result<Vec<RedactionCandidate>> {
    let mut container = match options.password.as_deref() {
        Some(pw) => PdfContainer::from_bytes_with_password(pdf_bytes.to_vec(), pw)?,
        None => PdfContainer::from_bytes(pdf_bytes.to_vec())?,
    };
    let pages = collect_pages(&mut container)?;
    let mut all_candidates = Vec::new();
    let mut next_id = 1usize;

    for page in &pages {
        let glyphs = extract_page_positioned_glyphs(&mut container, page.object_id)?;
        if glyphs.is_empty() {
            continue;
        }
        // Build virtual character stream (with synthetic '\n' on line wraps and ' ' on wide word gaps)
        // mapping each char index back to `Option<usize>` index into `glyphs`.
        // limit-ok: bounded by decoded glyphs on a single page already in memory
        let mut chars: Vec<char> = Vec::with_capacity(glyphs.len() + 32);
        // limit-ok: bounded by decoded glyphs on a single page already in memory
        let mut char_to_glyph: Vec<Option<usize>> = Vec::with_capacity(glyphs.len() + 32);

        for (gi, g) in glyphs.iter().enumerate() {
            if gi > 0 {
                let prev = &glyphs[gi - 1];
                let h = prev.font_size.max(g.font_size).max(4.0);
                let line_changed = if g.vertical || prev.vertical {
                    (prev.bbox.x0 - g.bbox.x0).abs() > 0.6 * h
                } else {
                    (prev.bbox.y0 - g.bbox.y0).abs() > 0.6 * h
                        || g.bbox.x0 < prev.bbox.x0 - 0.5 * h
                };
                if line_changed {
                    chars.push('\n');
                    char_to_glyph.push(None);
                } else if !g.vertical && !prev.vertical {
                    let gap = g.bbox.x0 - prev.bbox.x1;
                    if gap > 0.35 * h && !prev.ch.is_whitespace() && !g.ch.is_whitespace() {
                        chars.push(' ');
                        char_to_glyph.push(None);
                    }
                }
            }
            chars.push(g.ch);
            char_to_glyph.push(Some(gi));
        }

        let matches = scan_chars_for_candidates(&chars, &options.presets, &options.custom_phrases);
        for m in matches {
            let rects = build_line_segment_rects(&glyphs, &chars, &char_to_glyph, m.char_start, m.char_end);
            if rects.is_empty() {
                continue;
            }
            all_candidates.push(RedactionCandidate {
                id: next_id,
                page_index: page.index,
                rects,
                matched_text: m.matched_text,
                kind: m.kind,
                reason_label: default_reason_label(m.kind, &options.locale).to_string(),
                enabled: true,
            });
            next_id += 1;
        }
    }
    Ok(all_candidates)
}

/// Group matched glyphs into one PDF user-space rectangle per line segment so wrapped matches
/// do not create an oversized box spanning unrelated lines.
fn build_line_segment_rects(
    glyphs: &[PositionedGlyph],
    chars: &[char],
    char_to_glyph: &[Option<usize>],
    start: usize,
    end: usize,
) -> Vec<PdfRect> {
    let mut rects: Vec<PdfRect> = Vec::new();
    let mut cur: Option<RectF64> = None;
    for idx in start..end.min(chars.len()) {
        if chars[idx] == '\n' {
            if let Some(r) = cur.take()
                && !r.is_empty()
            {
                rects.push(r.to_pdf_rect());
            }
            continue;
        }
        if let Some(gi) = char_to_glyph[idx] {
            let b = glyphs[gi].bbox;
            if !b.is_empty() {
                cur = Some(match cur {
                    Some(acc) => RectF64 {
                        x0: acc.x0.min(b.x0),
                        y0: acc.y0.min(b.y0),
                        x1: acc.x1.max(b.x1),
                        y1: acc.y1.max(b.y1),
                    },
                    None => b,
                });
            }
        }
    }
    if let Some(r) = cur
        && !r.is_empty()
    {
        rects.push(r.to_pdf_rect());
    }
    rects
}

fn extract_page_positioned_glyphs(
    container: &mut PdfContainer,
    page_id: ObjectId,
) -> Result<Vec<PositionedGlyph>> {
    let page_dict = match container.resolve(page_id)? {
        CosObj::Dict(d) => d,
        _ => return Ok(Vec::new()),
    };
    let resources = resolve_inherited_resources(container, &page_dict)?;
    let bytes = collect_page_content_bytes(container, &page_dict)?;
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut form_stack = HashSet::new();
    extract_stream_glyphs(
        container,
        &bytes,
        &resources,
        Matrix::IDENTITY,
        0,
        &mut form_stack,
        &mut out,
    )?;
    Ok(out)
}

fn extract_stream_glyphs(
    container: &mut PdfContainer,
    bytes: &[u8],
    resources: &CosDict,
    initial_ctm: Matrix,
    depth: usize,
    form_stack: &mut HashSet<ObjectId>,
    out: &mut Vec<PositionedGlyph>,
) -> Result<()> {
    if depth > MAX_FORM_DEPTH {
        return Ok(());
    }
    let fonts = resolve_resource_fonts(container, resources)?;
    let ops = parse_content_stream(bytes)?;
    let mut ctm = initial_ctm;
    let mut gs_stack: Vec<Matrix> = Vec::new();
    let mut tm = Matrix::IDENTITY;
    let mut tlm = Matrix::IDENTITY;
    let mut cur_font: Vec<u8> = Vec::new();
    let mut tfs = 12.0f64;
    let mut tc = 0.0f64;
    let mut tw = 0.0f64;
    let mut tz = 100.0f64;
    let mut tl = 0.0f64;
    let mut ts = 0.0f64;

    for op in &ops {
        match op.operator.as_slice() {
            b"q" => gs_stack.push(ctm),
            b"Q" => {
                if let Some(prev) = gs_stack.pop() {
                    ctm = prev;
                }
            }
            b"cm" if op.operands.len() >= 6 => {
                if let Some(m) = Matrix::from_array(&op.operands[..6]) {
                    ctm = m.concat(ctm);
                }
            }
            b"BT" => {
                tm = Matrix::IDENTITY;
                tlm = Matrix::IDENTITY;
            }
            b"Tf" if op.operands.len() >= 2 => {
                if let CosObj::Name(name) = &op.operands[0] {
                    cur_font = name.clone();
                }
                if let Some(sz) = op.operands[1].as_f64() {
                    tfs = sz;
                }
            }
            b"Tc" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tc = v;
                }
            }
            b"Tw" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tw = v;
                }
            }
            b"Tz" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tz = v;
                }
            }
            b"TL" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tl = v;
                }
            }
            b"Ts" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    ts = v;
                }
            }
            b"Td" if op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    tlm = Matrix::translate(tx, ty).concat(tlm);
                    tm = tlm;
                }
            }
            b"TD" if op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    tl = -ty;
                    tlm = Matrix::translate(tx, ty).concat(tlm);
                    tm = tlm;
                }
            }
            b"Tm" if op.operands.len() >= 6 => {
                if let Some(m) = Matrix::from_array(&op.operands[..6]) {
                    tm = m;
                    tlm = m;
                }
            }
            b"T*" => {
                tlm = Matrix::translate(0.0, -tl).concat(tlm);
                tm = tlm;
            }
            b"Tj" | b"'" | b"\"" | b"TJ" => {
                if op.operator.as_slice() == b"'" {
                    tlm = Matrix::translate(0.0, -tl).concat(tlm);
                    tm = tlm;
                } else if op.operator.as_slice() == b"\"" && op.operands.len() >= 3 {
                    if let Some(v) = op.operands[0].as_f64() {
                        tw = v;
                    }
                    if let Some(v) = op.operands[1].as_f64() {
                        tc = v;
                    }
                    tlm = Matrix::translate(0.0, -tl).concat(tlm);
                    tm = tlm;
                }

                let mut items: Vec<std::result::Result<&[u8], f64>> = Vec::new();
                match op.operator.as_slice() {
                    b"Tj" | b"'" => {
                        if let Some(CosObj::Str(s)) = op.operands.first() {
                            items.push(Ok(s.as_bytes()));
                        }
                    }
                    b"\"" => {
                        if let Some(CosObj::Str(s)) = op.operands.get(2) {
                            items.push(Ok(s.as_bytes()));
                        }
                    }
                    b"TJ" => {
                        if let Some(CosObj::Array(arr)) = op.operands.first() {
                            for el in arr {
                                match el {
                                    CosObj::Str(s) => items.push(Ok(s.as_bytes())),
                                    other => {
                                        if let Some(adj) = other.as_f64() {
                                            items.push(Err(adj));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }

                if let Some(rf) = fonts.get(&cur_font)
                    && rf.is_unsupported().is_none()
                {
                    let th = tz / 100.0;
                    let wmode = rf.writing_mode();
                    let eff_size = (tfs.abs() * (tm.0[0].hypot(tm.0[1])).max(0.01)
                        * (ctm.0[0].hypot(ctm.0[1])).max(0.01))
                    .max(1.0);
                    for item in items {
                        match item {
                            Err(adj) => {
                                if wmode == WritingMode::Vertical {
                                    let dy = (-adj / 1000.0) * tfs;
                                    tm = Matrix::translate(0.0, dy).concat(tm);
                                } else {
                                    let dx = (-adj / 1000.0) * tfs * th;
                                    tm = Matrix::translate(dx, 0.0).concat(tm);
                                }
                            }
                            Ok(str_bytes) => {
                                if let Ok(glyphs) = rf.decode_glyphs(str_bytes) {
                                    for g in glyphs {
                                        let gbox = glyph_page_bbox(
                                            rf, &g, tm, ctm, tfs, th, ts, wmode,
                                        );
                                        for ch in g.unicode.chars() {
                                            if !ch.is_control() {
                                                out.push(PositionedGlyph {
                                                    ch,
                                                    bbox: gbox,
                                                    vertical: wmode == WritingMode::Vertical,
                                                    font_size: eff_size,
                                                });
                                            }
                                        }
                                        let space_extra = if g.is_word_space { tw } else { 0.0 };
                                        if wmode == WritingMode::Vertical {
                                            let dy =
                                                (g.v_disp_1000 / 1000.0) * tfs + tc + space_extra;
                                            tm = Matrix::translate(0.0, dy).concat(tm);
                                        } else {
                                            let dx = ((g.width_1000 / 1000.0) * tfs
                                                + tc
                                                + space_extra)
                                                * th;
                                            tm = Matrix::translate(dx, 0.0).concat(tm);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            b"Do" if !op.operands.is_empty() => {
                if let CosObj::Name(xname) = &op.operands[0]
                    && let Some(form_id) = resolve_xobject_ref(container, resources, xname)?
                    && form_stack.insert(form_id)
                {
                    if let Ok(CosObj::Stream { dict: fdict, data: fdata }) = container.resolve(form_id)
                        && fdict.get_name(b"Subtype") == Some(b"Form")
                        && let Ok(decoded) = container.decode_stream(&fdict, &fdata)
                    {
                        let form_matrix = fdict
                            .get_array(b"Matrix")
                            .and_then(Matrix::from_array)
                            .unwrap_or(Matrix::IDENTITY);
                        let form_res = match fdict.get(b"Resources").cloned() {
                            Some(r) => container
                                .deref(&r)
                                .ok()
                                .and_then(|o| o.as_dict().cloned())
                                .unwrap_or_else(|| resources.clone()),
                            None => resources.clone(),
                        };
                        let _ = extract_stream_glyphs(
                            container,
                            &decoded,
                            &form_res,
                            form_matrix.concat(ctm),
                            depth + 1,
                            form_stack,
                            out,
                        );
                    }
                    form_stack.remove(&form_id);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn resolve_resource_fonts(
    container: &mut PdfContainer,
    resources: &CosDict,
) -> Result<HashMap<Vec<u8>, ResolvedFont>> {
    let mut map = HashMap::new();
    let Some(font_entry) = resources.get(b"Font").cloned() else {
        return Ok(map);
    };
    let font_dict = match font_entry {
        CosObj::Dict(d) => d,
        CosObj::Ref(id) => match container.resolve(id)? {
            CosObj::Dict(d) => d,
            _ => return Ok(map),
        },
        _ => return Ok(map),
    };
    let entries: Vec<(Vec<u8>, CosObj)> = font_dict
        .entries()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (name, val) in entries {
        let name_str = String::from_utf8_lossy(&name);
        if let Ok(rf) = resolve_font(container, &name_str, &val) {
            map.insert(name, rf);
        }
    }
    Ok(map)
}

fn resolve_xobject_ref(
    container: &mut PdfContainer,
    resources: &CosDict,
    xname: &[u8],
) -> Result<Option<ObjectId>> {
    let Some(xobj_entry) = resources.get(b"XObject").cloned() else {
        return Ok(None);
    };
    let xobj_dict = match xobj_entry {
        CosObj::Dict(d) => d,
        CosObj::Ref(id) => match container.resolve(id)? {
            CosObj::Dict(d) => d,
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(match xobj_dict.get(xname) {
        Some(CosObj::Ref(id)) => Some(*id),
        _ => None,
    })
}
