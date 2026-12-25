// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use crate::value::{Fault, MAX_TEXT_BYTES};

const PRINT_ZONE_WIDTH: usize = 14;
const OUTPUT_LIMIT: Fault = (14, "Immediate output exceeds the execution limit");

pub(crate) enum OutputItem {
    Text(String),
    Spaces(usize),
    Tab(Option<usize>),
    Comma,
}

#[derive(Default)]
pub(crate) struct ImmediateOutput {
    lines: Vec<String>,
    line: String,
    column: usize,
    bytes: usize,
}

impl ImmediateOutput {
    pub(crate) fn print(&mut self, items: Vec<OutputItem>, newline: bool) -> Result<(), Fault> {
        for item in items {
            match item {
                OutputItem::Text(text) => self.write(&text)?,
                OutputItem::Spaces(count) => self.spaces(count)?,
                OutputItem::Tab(column) => self.tab(column)?,
                OutputItem::Comma => self.write("\t")?,
            }
        }
        if newline {
            self.newline()?;
        }
        Ok(())
    }

    pub(crate) fn check_capacity(&self, count: usize) -> Result<(), Fault> {
        if count > MAX_TEXT_BYTES - self.bytes {
            return Err(OUTPUT_LIMIT);
        }
        Ok(())
    }

    fn write(&mut self, text: &str) -> Result<(), Fault> {
        // limit-ok: self.reserve enforces MAX_OUTPUT_BYTES (not Vec::reserve)
        self.reserve(text.len())?;
        self.line.push_str(text);
        for character in text.chars() {
            match character {
                '\r' | '\n' => self.column = 0,
                '\t' => self.column += self.zone_distance(),
                _ => self.column += character.len_utf16(),
            }
        }
        Ok(())
    }

    fn spaces(&mut self, count: usize) -> Result<(), Fault> {
        // limit-ok: self.reserve enforces MAX_OUTPUT_BYTES (not Vec::reserve)
        self.reserve(count)?;
        self.line.extend(std::iter::repeat_n(' ', count));
        self.column += count;
        Ok(())
    }

    fn tab(&mut self, column: Option<usize>) -> Result<(), Fault> {
        let Some(column) = column else {
            return self.spaces(self.zone_distance());
        };
        if self.column > column {
            self.newline()?;
        }
        self.spaces(column - self.column)
    }

    fn newline(&mut self) -> Result<(), Fault> {
        self.reserve(1)?;
        self.lines.push(std::mem::take(&mut self.line));
        self.column = 0;
        Ok(())
    }

    pub(crate) fn into_lines(mut self) -> Vec<String> {
        if !self.line.is_empty() {
            self.lines.push(self.line);
        }
        self.lines
    }

    fn zone_distance(&self) -> usize {
        PRINT_ZONE_WIDTH - self.column % PRINT_ZONE_WIDTH
    }

    fn reserve(&mut self, count: usize) -> Result<(), Fault> {
        self.check_capacity(count)?;
        self.bytes += count;
        Ok(())
    }
}
