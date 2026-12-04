// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The part of a source file that is built into the program, for the rules that read the source (`body_picture_rule.rs`, `body_picture_decode_rule.rs`): every line but the items
//! marked `#[cfg(test)]` (a `mod tests { ... }`, a test function, a `mod tests;`), which are left out as a whole: the code after one is still read (#323: a rule that stopped at the first
//! `#[cfg(test)]` did not see what came after it).

/// The lines of `text` that are not in an item marked `#[cfg(test)]`, with their numbers (from 1).
pub fn production(text: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut skipping = false;
    // The braces opened in the item being skipped (it ends where they are all closed, or at a `;` before the first one).
    let mut depth: i64 = 0;
    let mut opened = false;
    for (i, line) in text.lines().enumerate() {
        let code = code_of(line);
        if !skipping {
            if line.trim_start().starts_with("#[cfg(test)]") || line.trim_start().starts_with("#[cfg(all(test") || line.trim_start().starts_with("#[cfg(any(test") && !line.contains("feature") {
                skipping = true;
                depth = 0;
                opened = false;
                // (The attribute can have the item on its own line: nothing else to read here.)
                continue;
            }
            lines.push((i + 1, line));
            continue;
        }
        for c in code.chars() {
            match c {
                '{' => {
                    depth += 1;
                    opened = true;
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        if (opened && depth <= 0) || (!opened && code.trim_end().ends_with(';')) {
            skipping = false;
        }
    }
    lines
}

/// `line` without its comment and the insides of its string and character literals (so a brace in a string is not counted).
fn code_of(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '/' if chars.peek() == Some(&'/') => break,
            '\'' => {
                // A character literal ('{', '\n'), not a lifetime ('a).
                let rest: String = chars.clone().take(3).collect();
                if rest.starts_with('\\') || rest.chars().nth(1) == Some('\'') {
                    let mut n = 0;
                    for d in chars.by_ref() {
                        n += 1;
                        if d == '\'' && n > 1 || (d == '\'' && n == 1 && rest.starts_with('\'')) {
                            break;
                        }
                    }
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::production;

    #[test]
    fn a_test_module_is_left_out_and_what_comes_after_is_read() {
        let text = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() { let s = \"}\"; }\n}\nfn b() {}\n";
        let lines: Vec<&str> = production(text).iter().map(|(_, l)| *l).collect();
        assert_eq!(lines, ["fn a() {}", "fn b() {}"]);
    }

    #[test]
    fn a_test_function_and_a_module_in_a_file_are_left_out() {
        let text = "fn a() {}\n#[cfg(test)]\nmod tests;\nfn b() {}\n#[cfg(test)]\nfn t() {\n    if x { y }\n}\nfn c() {}\n";
        let lines: Vec<&str> = production(text).iter().map(|(_, l)| *l).collect();
        assert_eq!(lines, ["fn a() {}", "fn b() {}", "fn c() {}"]);
    }
}
