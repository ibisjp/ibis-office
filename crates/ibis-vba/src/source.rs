// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Physical lines and lexical tokens in Microsoft [MS-VBAL], section 3.

use std::fmt;

const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_TOKENS: usize = 200_000;
const MAX_LINE_CONTINUATIONS: u8 = 24;
const LINE_TERMINATORS: [char; 4] = ['\r', '\n', '\u{2028}', '\u{2029}'];

/// Byte offsets and one-based physical line and column.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceRange {
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceError {
    pub range: SourceRange,
    pub message: String,
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.range.line, self.range.column, self.message
        )
    }
}

impl std::error::Error for SourceError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokenKind<'a> {
    Word(&'a str),
    Number(&'a str),
    Text(String),
    Date(&'a str),
    Foreign(&'a str),
    Operator(&'a str),
    Punctuation(char),
    EndLine,
    EndFile,
}

impl TokenKind<'_> {
    /// Decode an Integer or Long without executing expressions in editor tooling.
    pub fn integer_literal(&self) -> Option<i32> {
        let Self::Number(text) = self else {
            return None;
        };
        match crate::value::literal(text).ok()? {
            crate::Value::Integer(n) => Some(i32::from(n)),
            crate::Value::Long(n) => Some(n),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token<'a> {
    pub kind: TokenKind<'a>,
    pub range: SourceRange,
}

#[derive(Clone, Copy)]
struct Position {
    offset: usize,
    line: u32,
    column: u32,
}

impl Position {
    fn through(self, end: Position) -> SourceRange {
        SourceRange {
            start: self.offset,
            end: end.offset,
            line: self.line,
            column: self.column,
        }
    }
}

struct Scanner<'a> {
    source: &'a str,
    at: Position,
}

impl<'a> Scanner<'a> {
    fn remaining(&self) -> &'a str {
        &self.source[self.at.offset..]
    }

    fn peek(&self) -> Option<char> {
        self.remaining().chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let value = self.peek()?;
        self.at.offset += value.len_utf8();
        self.at.column += 1;
        Some(value)
    }

    fn take_while(&mut self, mut predicate: impl FnMut(char) -> bool) {
        while self.peek().is_some_and(&mut predicate) {
            self.advance();
        }
    }

    fn newline(&mut self) {
        if self.advance() == Some('\r') && self.peek() == Some('\n') {
            self.advance();
        }
        self.at.line += 1;
        self.at.column = 1;
    }

    fn error(&self, start: Position, message: &str) -> SourceError {
        SourceError {
            range: start.through(self.at),
            message: message.into(),
        }
    }

    fn quoted(&mut self, start: Position) -> Result<TokenKind<'a>, SourceError> {
        self.advance();
        let mut value = String::new();
        loop {
            match self.peek() {
                Some('"') => {
                    self.advance();
                    if self.peek() != Some('"') {
                        return Ok(TokenKind::Text(value));
                    }
                    self.advance();
                    value.push('"');
                }
                Some(character) if !LINE_TERMINATORS.contains(&character) => {
                    self.advance();
                    value.push(character);
                }
                _ => return Err(self.error(start, "Unclosed string literal")),
            }
        }
    }

    fn date_or_symbol(&mut self) -> TokenKind<'a> {
        let line = self
            .remaining()
            .split(LINE_TERMINATORS)
            .next()
            .unwrap_or_default();
        if let Some(close) = line[1..].find('#') {
            let value = &line[1..close + 1];
            if value.chars().any(|character| character.is_ascii_digit()) {
                for _ in line[..close + 2].chars() {
                    self.advance();
                }
                return TokenKind::Date(value);
            }
        }
        self.advance();
        TokenKind::Punctuation('#')
    }

    fn number(&mut self, start: Position) -> Result<TokenKind<'a>, SourceError> {
        match self.remaining().as_bytes() {
            [b'&', b'H' | b'h', ..] => {
                self.advance();
                self.advance();
                let digits = self.at.offset;
                self.take_while(|character| character.is_ascii_hexdigit());
                if digits == self.at.offset {
                    return Err(self.error(start, "Missing hexadecimal digits"));
                }
            }
            [b'&', b'O' | b'o', ..] => {
                self.advance();
                self.advance();
                let digits = self.at.offset;
                self.take_while(|character| matches!(character, '0'..='7'));
                if digits == self.at.offset
                    || self
                        .peek()
                        .is_some_and(|character| character.is_ascii_digit())
                {
                    return Err(self.error(start, "Invalid octal literal"));
                }
            }
            _ => {
                self.take_while(|character| character.is_ascii_digit());
                if self.peek() == Some('.') {
                    self.advance();
                    self.take_while(|character| character.is_ascii_digit());
                }
                if matches!(self.peek(), Some('e' | 'E' | 'd' | 'D')) {
                    self.advance();
                    if matches!(self.peek(), Some('+' | '-')) {
                        self.advance();
                    }
                    let exponent = self.at.offset;
                    self.take_while(|character| character.is_ascii_digit());
                    if exponent == self.at.offset {
                        return Err(self.error(start, "Missing exponent digits"));
                    }
                }
            }
        }
        self.suffix(false);
        Ok(TokenKind::Number(
            &self.source[start.offset..self.at.offset],
        ))
    }

    fn suffix(&mut self, identifier: bool) {
        if let Some(suffix @ ('%' | '&' | '!' | '#' | '@' | '$' | '^')) = self.peek() {
            let following = self.remaining()[1..].chars().next();
            if identifier
                && suffix == '!'
                && following.is_some_and(|character| word_start(character) || character == '[')
            {
                return;
            }
            if !matches!(suffix, '&' | '^')
                || identifier && following == Some('(')
                || !following.is_some_and(word_start)
                    && !following.is_some_and(|c| c.is_ascii_digit() || matches!(c, '"' | '('))
            {
                self.advance();
            }
        }
    }

    fn word(&mut self, start: Position) -> TokenKind<'a> {
        self.advance();
        self.take_while(|character| character == '_' || character.is_alphanumeric());
        self.suffix(true);
        TokenKind::Word(&self.source[start.offset..self.at.offset])
    }

    fn dictionary_foreign_name(&mut self, start: Position) -> Result<TokenKind<'a>, SourceError> {
        self.advance();
        let name_start = self.at.offset;
        self.take_while(|character| character != ']' && !LINE_TERMINATORS.contains(&character));
        if self.at.offset == name_start || self.peek() != Some(']') {
            return Err(self.error(start, "Expected a nonempty bracketed dictionary key"));
        }
        self.advance();
        Ok(TokenKind::Word(&self.source[start.offset..self.at.offset]))
    }

    fn bracket_expression(&mut self, start: Position) -> Result<TokenKind<'a>, SourceError> {
        self.advance();
        let content = self.at.offset;
        let mut nested = 0usize;
        let mut quoted = None;
        while let Some(character) = self.peek().filter(|c| !LINE_TERMINATORS.contains(c)) {
            let offset = self.at.offset;
            self.advance();
            if let Some(quote) = quoted {
                if character == quote {
                    if self.peek() == Some(quote) {
                        self.advance();
                    } else {
                        quoted = None;
                    }
                }
                continue;
            }
            match character {
                '"' | '\'' => quoted = Some(character),
                '[' => nested += 1,
                ']' if nested == 0 && offset > content => {
                    return Ok(TokenKind::Foreign(&self.source[content..offset]));
                }
                ']' if nested != 0 => nested -= 1,
                ']' => return Err(self.error(start, "Empty bracket expression")),
                _ => {}
            }
        }
        Err(self.error(start, "Unclosed bracket expression"))
    }

    fn operator(&mut self, start: Position) -> TokenKind<'a> {
        match (self.advance(), self.peek()) {
            (Some('<'), Some('=' | '>')) | (Some('>'), Some('=')) | (Some(':'), Some('=')) => {
                self.advance();
            }
            _ => {}
        }
        TokenKind::Operator(&self.source[start.offset..self.at.offset])
    }
}

fn directive_head(source: &str) -> bool {
    let name = source[1..]
        .trim_start_matches([' ', '\t'])
        .split(|character: char| !character.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    ["if", "elseif", "else", "end", "endif", "const"]
        .iter()
        .any(|directive| name.eq_ignore_ascii_case(directive))
}

fn word_start(character: char) -> bool {
    character.is_alphabetic() || character == '_'
}

pub(crate) fn input_function_name(word: &str) -> bool {
    ["Input", "Input$", "InputB", "InputB$"]
        .iter()
        .any(|name| word.eq_ignore_ascii_case(name))
}

/// Tokenize a module while retaining source ranges for editor diagnostics.
pub fn tokenize(source: &str) -> Result<Vec<Token<'_>>, SourceError> {
    let mut scanner = Scanner {
        source,
        at: Position {
            offset: 0,
            line: 1,
            column: 1,
        },
    };
    if source.len() > MAX_SOURCE_BYTES {
        return Err(scanner.error(scanner.at, "VBA module exceeds the source size limit"));
    }
    let mut tokens: Vec<Token<'_>> = Vec::new();
    let mut statement_start = true;
    let mut closing_files = false;
    let mut input_call_parens = Vec::new();
    let mut continuations = 0;
    while let Some(character) = scanner.peek() {
        let start = scanner.at;
        if tokens.len() >= MAX_TOKENS {
            return Err(scanner.error(start, "VBA module exceeds the token limit"));
        }
        let kind = match character {
            ' ' | '\t' | '\u{feff}' => {
                scanner.advance();
                continue;
            }
            value if LINE_TERMINATORS.contains(&value) => {
                continuations = 0;
                scanner.newline();
                TokenKind::EndLine
            }
            '\'' => {
                scanner.take_while(|value| !LINE_TERMINATORS.contains(&value));
                continue;
            }
            '_' if source[..start.offset].ends_with([' ', '\t'])
                && scanner.remaining()[1..]
                    .trim_start_matches([' ', '\t'])
                    .starts_with(LINE_TERMINATORS) =>
            {
                scanner.advance();
                continuations += 1;
                if continuations > MAX_LINE_CONTINUATIONS {
                    return Err(scanner.error(start, "Too many line continuations"));
                }
                scanner.take_while(|value| matches!(value, ' ' | '\t'));
                scanner.newline();
                continue;
            }
            '"' => scanner.quoted(start)?,
            '#' if statement_start && directive_head(scanner.remaining()) => {
                scanner.advance();
                TokenKind::Punctuation('#')
            }
            '#' if tokens.last().is_some_and(|token| match token.kind {
                TokenKind::Word(word) => {
                    // File statements consume a channel marker even when followed
                    // by a date literal on the same line. Debug.Print takes a value.
                    let member = matches!(tokens.as_slice(), [.., qualifier, _]
                        if qualifier.kind == TokenKind::Punctuation('.'));
                    !member
                        && [
                            "As", "Close", "Input", "Seek", "Print", "Write", "Get", "Put", "Lock",
                            "Unlock",
                        ]
                        .iter()
                        .any(|name| word.eq_ignore_ascii_case(name))
                }
                TokenKind::Punctuation(',') => {
                    closing_files || input_call_parens.last() == Some(&true)
                }
                _ => false,
            }) =>
            {
                scanner.advance();
                TokenKind::Punctuation('#')
            }
            '#' => scanner.date_or_symbol(),
            '0'..='9' => scanner.number(start)?,
            '.' if scanner.remaining()[1..].starts_with(|value: char| value.is_ascii_digit()) => {
                scanner.number(start)?
            }
            '&' if matches!(
                scanner.remaining().as_bytes(),
                [b'&', b'H' | b'h' | b'O' | b'o', ..]
            ) =>
            {
                scanner.number(start)?
            }
            value if word_start(value) => {
                let token = scanner.word(start);
                if statement_start
                    && matches!(token, TokenKind::Word(word) if word.eq_ignore_ascii_case("Rem"))
                {
                    scanner.take_while(|value| !LINE_TERMINATORS.contains(&value));
                    continue;
                }
                token
            }
            ':' if scanner.remaining().starts_with(":=") => scanner.operator(start),
            '+' | '-' | '*' | '/' | '\\' | '^' | '&' | '=' | '<' | '>' => scanner.operator(start),
            '[' if tokens
                .last()
                .is_some_and(|token| token.kind == TokenKind::Punctuation('!')) =>
            {
                scanner.dictionary_foreign_name(start)?
            }
            '[' => scanner.bracket_expression(start)?,
            ':' | '.' | ',' | '(' | ')' | ';' | ']' | '!' => {
                scanner.advance();
                TokenKind::Punctuation(character)
            }
            _ => {
                scanner.advance();
                return Err(scanner.error(start, "Unexpected VBA source character"));
            }
        };
        match kind {
            TokenKind::Punctuation('(') => {
                input_call_parens.push(tokens.last().is_some_and(|token| {
                    matches!(token.kind, TokenKind::Word(word) if input_function_name(word))
                }));
            }
            TokenKind::Punctuation(')') => {
                input_call_parens.pop();
            }
            _ => {}
        }
        if matches!(kind, TokenKind::Word(word) if word.eq_ignore_ascii_case("Close"))
            && (statement_start || tokens.last().is_some_and(|token| {
                matches!(
                    token.kind,
                    TokenKind::Word(word)
                        if word.eq_ignore_ascii_case("Then") || word.eq_ignore_ascii_case("Else")
                )
            }))
        {
            closing_files = true;
        }
        statement_start = matches!(kind, TokenKind::EndLine | TokenKind::Punctuation(':'));
        if statement_start {
            closing_files = false;
            if kind == TokenKind::EndLine {
                input_call_parens.clear();
            }
        }
        tokens.push(Token {
            kind,
            range: start.through(scanner.at),
        });
    }
    tokens.push(Token {
        kind: TokenKind::EndFile,
        range: scanner.at.through(scanner.at),
    });
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::{TokenKind, tokenize};

    #[test]
    fn keeps_physical_positions_across_logical_line_continuations() {
        let tokens =
            tokenize("Dim 名前 As String\r\n名前 = \"a\"\"b\" & _\r\n    \"c\"  ' note").unwrap();
        assert_eq!(tokens[1].kind, TokenKind::Word("名前"));
        assert_eq!((tokens[1].range.line, tokens[1].range.column), (1, 5));
        assert_eq!(tokens[7].kind, TokenKind::Text("a\"b".into()));
        assert_eq!(tokens[9].kind, TokenKind::Text("c".into()));
        assert_eq!((tokens[9].range.line, tokens[9].range.column), (3, 5));
    }

    #[test]
    fn tracks_unicode_line_break_bytes_and_ends_literals_at_the_boundary() {
        let source = "x\u{2028}  y\u{2029}#12\u{2028}#\r\nz";
        let tokens = tokenize(source).unwrap();
        assert_eq!(tokens[1].kind, TokenKind::EndLine);
        assert_eq!(
            &source[tokens[1].range.start..tokens[1].range.end],
            "\u{2028}"
        );
        assert_eq!((tokens[2].range.line, tokens[2].range.column), (2, 3));
        assert_eq!(tokens[4].kind, TokenKind::Punctuation('#'));
        assert_eq!(tokens[7].kind, TokenKind::Punctuation('#'));
        assert_eq!((tokens[9].range.line, tokens[9].range.column), (5, 1));
        let error = tokenize("x = \"open\u{2029}closed\"").unwrap_err();
        assert_eq!(error.message, "Unclosed string literal");
        assert_eq!((error.range.line, error.range.column), (1, 5));
    }

    #[test]
    fn diagnoses_the_twenty_fifth_explicit_line_continuation() {
        let logical = |extra_lines: usize| {
            format!(
                "x = 1 + _\r\n{}    1\r\n",
                "    1 + _\r\n".repeat(extra_lines)
            )
        };
        let allowed = logical(23);
        assert!(tokenize(&allowed.repeat(2)).is_ok());
        let invalid = logical(24);
        let error = tokenize(&invalid).unwrap_err();
        assert_eq!(error.message, "Too many line continuations");
        assert_eq!((error.range.line, error.range.column), (25, 9));
        assert_eq!(&invalid[error.range.start..error.range.end], "_");
    }

    #[test]
    fn recognizes_statement_separators_and_literal_delimiters() {
        let tokens = tokenize("x=2^3: Rem ignored\nCall Demo(n:=&H10, d:=#1/2/2020#)").unwrap();
        let kinds = tokens
            .into_iter()
            .map(|token| token.kind)
            .collect::<Vec<_>>();
        assert_eq!(
            kinds[2..6],
            [
                TokenKind::Number("2"),
                TokenKind::Operator("^"),
                TokenKind::Number("3"),
                TokenKind::Punctuation(':')
            ]
        );
        assert!(kinds.contains(&TokenKind::Operator(":=")));
        assert!(kinds.contains(&TokenKind::Number("&H10")));
        assert!(kinds.contains(&TokenKind::Date("1/2/2020")));
    }

    #[test]
    fn file_number_markers_on_one_line_are_not_a_date_literal() {
        for source in [
            r#"Print #1, "x": Close #1"#,
            "Write #1, 1: Close #1",
            "Write #f, 2: Close #f",
        ] {
            let kinds: Vec<_> = tokenize(source)
                .unwrap()
                .into_iter()
                .map(|token| token.kind)
                .collect();
            assert!(
                !kinds.iter().any(|kind| matches!(kind, TokenKind::Date(_))),
                "{source}: {kinds:?}"
            );
            assert_eq!(
                kinds
                    .iter()
                    .filter(|kind| **kind == TokenKind::Punctuation('#'))
                    .count(),
                2
            );
        }
        for (source, date) in [
            ("Debug.Print #10:30 AM#", "10:30 AM"),
            ("x = #10:30 AM#: y = 1", "10:30 AM"),
            ("x = #January 1, 2024#", "January 1, 2024"),
            ("If d = #1/2/2020# Then Close #1", "1/2/2020"),
        ] {
            let kinds: Vec<_> = tokenize(source)
                .unwrap()
                .into_iter()
                .map(|token| token.kind)
                .collect();
            assert!(
                kinds.contains(&TokenKind::Date(date)),
                "{source}: {kinds:?}"
            );
        }
    }

    #[test]
    fn integer_tokens_apply_runtime_radix_sign_and_width_rules() {
        for (literal, number) in [
            ("&HFFFF", Some(-1)),
            ("&HFFFF&", Some(65535)),
            ("&O10", Some(8)),
            ("32768%", None),
            ("32768&", Some(32768)),
            ("1.2", None),
            ("1!", None),
        ] {
            let tokens = tokenize(literal).unwrap();
            assert_eq!(tokens[0].kind.integer_literal(), number, "{literal}");
        }
        assert_eq!(TokenKind::Word("Index").integer_literal(), None);
    }

    #[test]
    fn file_statements_can_transfer_date_literals() {
        for source in [
            "Print #1, #1/2/2020#",
            "Write #f, #1/2/2020#",
            "Put #1, , #1/2/2020#",
        ] {
            let tokens = tokenize(source).unwrap();
            assert_eq!(tokens[1].kind, TokenKind::Punctuation('#'));
            assert!(tokens.iter().any(|t| t.kind == TokenKind::Date("1/2/2020")));
        }
    }

    #[test]
    fn keeps_type_suffixes_before_indexes_and_arguments() {
        let tokens = tokenize("Total&(0), x & (2), Limit^(4), 2^(3)").unwrap();
        let kinds: Vec<_> = tokens.into_iter().map(|token| token.kind).collect();
        assert_eq!(kinds[0], TokenKind::Word("Total&"));
        assert_eq!(kinds[5], TokenKind::Word("x"));
        assert_eq!(kinds[6], TokenKind::Operator("&"));
        assert_eq!(kinds[11], TokenKind::Word("Limit^"));
        assert_eq!(kinds[16], TokenKind::Number("2"));
        assert_eq!(kinds[17], TokenKind::Operator("^"));
    }

    #[test]
    fn diagnoses_malformed_literals_at_their_source_ranges() {
        for (source, column) in [("x = \"unclosed\n", 5), ("x = 1e+\n", 5), ("x = &O18", 5)] {
            let error = tokenize(source).unwrap_err();
            assert_eq!((error.range.line, error.range.column), (1, column));
        }
    }
}
