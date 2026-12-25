// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The regular expressions of the formulas (REGEXTEST, REGEXEXTRACT, REGEXREPLACE, and XLOOKUP and XMATCH with match_mode 3), read as
//! Excel reads them: Excel's engine is PCRE2 (GitHub #494, `tasks/doc/test-design/issue-494.md`).
//!
//! A pattern is first read here (the PCRE2 syntax: the backtracking verbs `(*SKIP)` `(*F)` `(*PRUNE)` `(*COMMIT)` `(*ACCEPT)` `(*THEN)`
//! `(*MARK)`, recursion and subroutine calls, conditions, `\K`, atomic groups and possessive quantifiers, lookbehind of a fixed length…).
//! Every pattern runs on the backtracking machine of this module (one engine, so that a pattern means one thing whatever it uses), with
//! PCRE2's match limit: 10 000 000 backtracking points at one start of the search, then an error, as PCRE2's `PCRE2_ERROR_MATCHLIMIT`
//! (Excel: #VALUE! for `(a+)+$` on 19 `a` and a `b`, FALSE on 18; for `^(a|aa)*$` from 26 `a`).
//!
//! What differs from PCRE2 (not measured in Excel): a call of a group (`(?R)`, `(?1)`) is atomic (PCRE2 before 10.30); `\X` is any one
//! character. `\d` `\w` `\s` `\b` and the case of letters are Unicode's, as Excel's (measured: `１` is `\d`, `あ` is `\w`, U+3000 is `\s`).

use std::rc::Rc;

/// Why a pattern cannot be used (Excel: #VALUE!).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a pattern PCRE2 reads.
    Syntax(String),
    /// Too much backtracking or too deep a recursion (PCRE2's match and depth limits).
    Limit,
}

type R<T> = Result<T, Error>;

fn syntax<T>(what: &str) -> R<T> {
    Err(Error::Syntax(what.to_string()))
}

/// PCRE2's default match limit (`MATCH_LIMIT`): how many backtracking points one attempt at one start may set (PCRE2 counts them afresh
/// at each start of the search).
const MATCH_LIMIT: u64 = 10_000_000;
/// A guard of time of this machine, not PCRE2's: every instruction of a whole search (about 3 seconds). PCRE2 has no such bound; it is
/// there so that a pattern near the match limit at each of the 32 767 places of a long text does not stall the app.
const WORK_LIMIT: u64 = 1_000_000_000;
/// How deep calls of groups and nested assertions go: PCRE2's default nesting limit of parentheses (`PARENS_NEST_LIMIT`, 250).
const DEPTH_LIMIT: usize = 250;
/// How deep the syntax tree may be, which bounds the stack of the functions that walk it (`fixed_len`, `resolve`, `emit`, ...). One level of
/// parentheses (at most `DEPTH_LIMIT`) makes at most 5 nodes in a row (a group, its alternation, a sequence, a repeat, and a condition's or
/// an assertion's node), and an escape such as `\R` makes 3 more: 6 per level is room enough for every pattern the parser takes. Checked in
/// `parse` without recursion (`tree_depth`), so a walker never goes deeper than this.
const TREE_DEPTH_LIMIT: usize = 6 * (DEPTH_LIMIT + 1);
/// The most instructions a pattern compiles to (a repeat `{n,m}` is written out). A guard of this machine's memory, not PCRE2's number:
/// PCRE2 stops a large pattern with its own size limit, which counts its own code.
const SIZE_LIMIT: usize = 200_000;
/// The most matches a text is searched for (a guard of memory; a cell holds 32 767 characters, far fewer matches).
const MATCH_COUNT_LIMIT: usize = 1_000_000;

// ---------------------------------------------------------------------------------------------------------------------------------
// The syntax tree.

#[derive(Clone, Debug)]
enum GroupRef {
    Index(usize),
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// `\A`, `^` (not multiline).
    TextStart,
    /// `^` (multiline).
    LineStart,
    /// `\z`.
    TextEnd,
    /// `\Z`, `$` (not multiline): the end, or before a line break that ends the text.
    TextEndNl,
    /// `$` (multiline).
    LineEnd,
    WordBoundary,
    NotWordBoundary,
    /// `\G`.
    SearchStart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RepKind {
    Greedy,
    Lazy,
    Possessive,
}

#[derive(Clone, Debug)]
enum Verb {
    Fail,
    Accept,
    Commit,
    Prune,
    Skip(Option<Rc<str>>),
    Then,
    Mark(Rc<str>),
}

#[derive(Clone, Debug)]
enum Condition {
    Group(GroupRef),
    Recursion(Option<GroupRef>),
    Define,
    Assert(Box<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Perl {
    Digit,
    Word,
    Space,
    HSpace,
    VSpace,
}

#[derive(Clone, Debug)]
enum ClassItem {
    Range(char, char),
    Perl(Perl, bool),
    Posix(String, bool),
    Prop(String, bool),
}

#[derive(Clone, Debug)]
struct ClassSet {
    items: Vec<ClassItem>,
    negated: bool,
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Lit { c: char, ci: bool },
    Any { dotall: bool },
    Class { set: Rc<ClassSet>, ci: bool },
    Assert(Look),
    Group { index: Option<usize>, node: Box<Node> },
    Concat(Vec<Node>),
    Alt { alts: Vec<Node>, id: usize },
    Repeat { node: Box<Node>, min: u32, max: Option<u32>, kind: RepKind },
    Atomic(Box<Node>),
    Ahead { negate: bool, node: Box<Node> },
    Behind { negate: bool, alts: Vec<(usize, Node)> },
    Backref { group: GroupRef, ci: bool },
    Call(GroupRef),
    Cond { cond: Condition, yes: Box<Node>, no: Option<Box<Node>> },
    Verb(Verb),
    Keep,
}

fn concat(mut v: Vec<Node>) -> Node {
    match v.len() {
        0 => Node::Empty,
        1 => v.pop().unwrap(),
        _ => Node::Concat(v),
    }
}

/// The length in characters of what `n` matches, when it is always the same (a lookbehind needs it).
// limit-ok: the tree is at most TREE_DEPTH_LIMIT deep (checked in parse), so is this recursion.
fn fixed_len(n: &Node) -> Option<usize> {
    match n {
        Node::Empty | Node::Assert(_) | Node::Ahead { .. } | Node::Behind { .. } | Node::Verb(_) | Node::Keep => Some(0),
        Node::Lit { .. } | Node::Any { .. } | Node::Class { .. } => Some(1),
        Node::Group { node, .. } | Node::Atomic(node) => fixed_len(node),
        Node::Concat(v) => v.iter().map(fixed_len).sum(),
        Node::Alt { alts, .. } => {
            let first = fixed_len(&alts[0])?;
            alts.iter().all(|a| fixed_len(a) == Some(first)).then_some(first)
        }
        Node::Repeat { node, min, max: Some(max), .. } if min == max => fixed_len(node).map(|l| l * *min as usize),
        Node::Cond { yes, no, .. } => {
            let y = fixed_len(yes)?;
            (no.as_ref().map_or(Some(0), |n| fixed_len(n)) == Some(y)).then_some(y)
        }
        _ => None,
    }
}

/// Whether `n` may match the empty string (a loop of it needs a guard against looping without moving).
// limit-ok: the tree is at most TREE_DEPTH_LIMIT deep (checked in parse), so is this recursion.
fn can_be_empty(n: &Node) -> bool {
    match n {
        Node::Lit { .. } | Node::Any { .. } | Node::Class { .. } => false,
        Node::Group { node, .. } | Node::Atomic(node) => can_be_empty(node),
        Node::Concat(v) => v.iter().all(can_be_empty),
        Node::Alt { alts, .. } => alts.iter().any(can_be_empty),
        Node::Repeat { node, min, .. } => *min == 0 || can_be_empty(node),
        _ => true,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Reading a pattern.

#[derive(Clone, Copy, Default)]
struct Flags {
    ci: bool,
    multi: bool,
    dotall: bool,
    ext: bool,
    no_capture: bool,
    ungreedy: bool,
}

struct Parsed {
    node: Node,
    groups: usize,
    names: Vec<(String, usize)>,
}

struct Parser {
    s: Vec<char>,
    i: usize,
    groups: usize,
    total: usize,
    names: Vec<(String, usize)>,
    alt_ids: usize,
    /// How many parentheses are open where the parser is (PCRE2 stops at `PARENS_NEST_LIMIT`, so a damaged pattern does not run the
    /// stack out: the web version has 1 MB).
    open: usize,
}

/// The capture groups of a pattern, counted before it is read (a `\10` is a back reference only when there are 10 groups).
fn count_groups(s: &[char]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            '\\' => {
                if s.get(i + 1) == Some(&'Q') {
                    i += 2;
                    while i < s.len() && !(s[i] == '\\' && s.get(i + 1) == Some(&'E')) {
                        i += 1;
                    }
                }
                i += 1;
            }
            '[' => {
                i += 1;
                if s.get(i) == Some(&'^') {
                    i += 1;
                }
                if s.get(i) == Some(&']') {
                    i += 1;
                }
                while i < s.len() && s[i] != ']' {
                    if s[i] == '\\' {
                        i += 1;
                    } else if s[i] == '[' && s.get(i + 1) == Some(&':') {
                        while i < s.len() && !(s[i] == ':' && s.get(i + 1) == Some(&']')) {
                            i += 1;
                        }
                        i += 1;
                    }
                    i += 1;
                }
            }
            '(' => {
                let next = s.get(i + 1).copied();
                if next != Some('?') && next != Some('*') {
                    n += 1;
                } else if next == Some('?') {
                    let a = s.get(i + 2).copied();
                    let b = s.get(i + 3).copied();
                    if a == Some('\'') || (a == Some('<') && b != Some('=') && b != Some('!')) || (a == Some('P') && b == Some('<')) {
                        n += 1;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    n
}

const START_OPTIONS: [&str; 18] = [
    "UTF", "UTF8", "UCP", "CR", "LF", "CRLF", "ANYCRLF", "ANY", "NUL", "BSR_ANYCRLF", "BSR_UNICODE", "NO_AUTO_POSSESS", "NO_DOTSTAR_ANCHOR",
    "NO_JIT", "NO_START_OPT", "NOTEMPTY", "NOTEMPTY_ATSTART", "CASELESS_RESTRICT",
];

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn peek_at(&self, k: usize) -> Option<char> {
        self.s.get(self.i + k).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.i += 1;
        }
        c
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn starts_with(&self, t: &str) -> bool {
        t.chars().enumerate().all(|(k, c)| self.peek_at(k) == Some(c))
    }

    fn new_alt_id(&mut self) -> usize {
        self.alt_ids += 1;
        self.alt_ids
    }

    /// `(*UTF)`, `(*LIMIT_MATCH=1000)`… at the start of a pattern: read and set aside.
    fn start_options(&mut self) {
        while self.starts_with("(*") {
            let mut j = self.i + 2;
            let mut name = String::new();
            while j < self.s.len() && self.s[j] != ')' {
                name.push(self.s[j]);
                j += 1;
            }
            let known = START_OPTIONS.contains(&name.as_str())
                || ["LIMIT_MATCH=", "LIMIT_HEAP=", "LIMIT_DEPTH=", "LIMIT_RECURSION="]
                    .iter()
                    .any(|p| name.strip_prefix(p).is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())));
            if !known || j >= self.s.len() {
                return;
            }
            self.i = j + 1;
        }
    }

    fn skip_ext(&mut self, flags: &Flags) {
        if !flags.ext {
            return;
        }
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => self.i += 1,
                Some('#') => {
                    while let Some(c) = self.next() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => return,
            }
        }
    }

    /// Alternatives up to a `)` or the end. `branch_reset`: `(?|…)`, each alternative numbers its groups from the same number.
    fn alternation(&mut self, flags: &mut Flags, branch_reset: bool) -> R<Node> {
        let start_groups = self.groups;
        let mut most = self.groups;
        let mut alts = Vec::new();
        let mut seq = Vec::new();
        loop {
            self.skip_ext(flags);
            match self.peek() {
                None | Some(')') => break,
                Some('|') => {
                    self.i += 1;
                    alts.push(concat(std::mem::take(&mut seq)));
                    if branch_reset {
                        most = most.max(self.groups);
                        self.groups = start_groups;
                    }
                }
                _ => {
                    if let Some(atom) = self.atom(flags)? {
                        let atom = self.quantifier(atom, flags)?;
                        seq.push(atom);
                    }
                }
            }
        }
        alts.push(concat(seq));
        if branch_reset {
            self.groups = most.max(self.groups);
        }
        Ok(if alts.len() == 1 { alts.pop().unwrap() } else { Node::Alt { alts, id: self.new_alt_id() } })
    }

    fn close(&mut self) -> R<()> {
        if self.eat(')') { Ok(()) } else { syntax("missing )") }
    }

    fn atom(&mut self, flags: &mut Flags) -> R<Option<Node>> {
        let c = self.next().unwrap();
        Ok(Some(match c {
            '(' => return self.group(flags),
            '[' => self.class(flags)?,
            '\\' => self.escape(flags)?,
            '.' => Node::Any { dotall: flags.dotall },
            '^' => Node::Assert(if flags.multi { Look::LineStart } else { Look::TextStart }),
            '$' => Node::Assert(if flags.multi { Look::LineEnd } else { Look::TextEndNl }),
            '*' | '+' | '?' => return syntax("quantifier does not follow a repeatable item"),
            '{' if self.brace_quantifier(self.i - 1).is_some() => return syntax("quantifier does not follow a repeatable item"),
            c => Node::Lit { c, ci: flags.ci },
        }))
    }

    /// `{n}`, `{n,}`, `{n,m}`, `{,m}` at `at`: (min, max, the index after it). Anything else is a literal `{`.
    fn brace_quantifier(&self, at: usize) -> Option<(u32, Option<u32>, usize)> {
        let s = &self.s;
        if s.get(at) != Some(&'{') {
            return None;
        }
        let mut j = at + 1;
        let digits = |j: &mut usize| -> Option<u32> {
            let start = *j;
            while *j < s.len() && s[*j].is_ascii_digit() {
                *j += 1;
            }
            (*j > start).then(|| s[start..*j].iter().collect::<String>().parse::<u32>().unwrap_or(u32::MAX))
        };
        let min = digits(&mut j);
        let (min, max) = if s.get(j) == Some(&',') {
            j += 1;
            let max = digits(&mut j);
            if min.is_none() && max.is_none() {
                return None;
            }
            (min.unwrap_or(0), max)
        } else {
            let m = min?;
            (m, Some(m))
        };
        if s.get(j) != Some(&'}') {
            return None;
        }
        Some((min, max, j + 1))
    }

    fn quantifier(&mut self, atom: Node, flags: &Flags) -> R<Node> {
        self.skip_ext(flags);
        let (min, max) = match self.peek() {
            Some('*') => {
                self.i += 1;
                (0, None)
            }
            Some('+') => {
                self.i += 1;
                (1, None)
            }
            Some('?') => {
                self.i += 1;
                (0, Some(1))
            }
            Some('{') => match self.brace_quantifier(self.i) {
                Some((min, max, next)) => {
                    self.i = next;
                    (min, max)
                }
                None => return Ok(atom),
            },
            _ => return Ok(atom),
        };
        if min > 65535 || max.is_some_and(|m| m > 65535) {
            return syntax("number too big in {} quantifier");
        }
        if max.is_some_and(|m| m < min) {
            return syntax("numbers out of order in {} quantifier");
        }
        let mut kind = if self.eat('?') {
            RepKind::Lazy
        } else if self.eat('+') {
            RepKind::Possessive
        } else {
            RepKind::Greedy
        };
        if flags.ungreedy {
            kind = match kind {
                RepKind::Greedy => RepKind::Lazy,
                RepKind::Lazy => RepKind::Greedy,
                k => k,
            };
        }
        if matches!(atom, Node::Verb(_)) {
            return syntax("quantifier does not follow a repeatable item");
        }
        Ok(Node::Repeat { node: Box::new(atom), min, max, kind })
    }

    fn name(&mut self, end: char) -> R<String> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c == end {
                self.i += 1;
                if name.is_empty() || name.chars().next().unwrap().is_ascii_digit() {
                    return syntax("bad group name");
                }
                return Ok(name);
            }
            if !(c.is_alphanumeric() || c == '_') {
                return syntax("bad group name");
            }
            name.push(c);
            self.i += 1;
        }
        syntax("missing terminator for group name")
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        (self.i > start).then(|| self.s[start..self.i].iter().collect::<String>().parse().unwrap_or(usize::MAX))
    }

    /// `+n`, `-n`, `n`: a group number relative to the groups opened so far.
    fn signed_group(&mut self) -> R<Option<usize>> {
        let sign = match self.peek() {
            Some('+') => 1i64,
            Some('-') => -1,
            _ => 0,
        };
        let save = self.i;
        if sign != 0 {
            self.i += 1;
        }
        let Some(n) = self.number() else {
            self.i = save;
            return Ok(None);
        };
        let g = match sign {
            1 => self.groups + n,
            -1 => {
                if n == 0 || n > self.groups {
                    return syntax("reference to non-existent subpattern");
                }
                self.groups + 1 - n
            }
            _ => n,
        };
        Ok(Some(g))
    }

    fn named_group(&mut self, end: char, flags: &Flags) -> R<Option<Node>> {
        let name = self.name(end)?;
        self.groups += 1;
        let index = self.groups;
        if self.names.iter().any(|(n, _)| *n == name) {
            return syntax("two named subpatterns have the same name");
        }
        self.names.push((name, index));
        let mut f = *flags;
        let node = self.alternation(&mut f, false)?;
        self.close()?;
        Ok(Some(Node::Group { index: Some(index), node: Box::new(node) }))
    }

    fn lookbehind(&mut self, negate: bool, flags: &Flags) -> R<Node> {
        let mut f = *flags;
        let node = self.alternation(&mut f, false)?;
        self.close()?;
        let alts = match node {
            Node::Alt { alts, .. } => alts,
            n => vec![n],
        };
        let mut out = Vec::new();
        for a in alts {
            let Some(len) = fixed_len(&a) else { return syntax("lookbehind assertion is not fixed length") };
            out.push((len, a));
        }
        Ok(Node::Behind { negate, alts: out })
    }

    fn sub(&mut self, flags: &Flags) -> R<Node> {
        let mut f = *flags;
        let node = self.alternation(&mut f, false)?;
        self.close()?;
        Ok(node)
    }

    /// After `(`.
    fn group(&mut self, flags: &mut Flags) -> R<Option<Node>> {
        if self.open >= DEPTH_LIMIT {
            return syntax("parentheses are too deeply nested");
        }
        self.open += 1;
        let node = self.group_body(flags);
        self.open -= 1;
        node
    }

    fn group_body(&mut self, flags: &mut Flags) -> R<Option<Node>> {
        if self.eat('*') {
            return self.verb(flags).map(Some);
        }
        if !self.eat('?') {
            if flags.no_capture {
                return Ok(Some(self.sub(flags)?));
            }
            self.groups += 1;
            let index = self.groups;
            let node = self.sub(flags)?;
            return Ok(Some(Node::Group { index: Some(index), node: Box::new(node) }));
        }
        let Some(c) = self.next() else { return syntax("unrecognized character after (?") };
        Ok(Some(match c {
            '#' => {
                while let Some(c) = self.next() {
                    if c == ')' {
                        return Ok(None);
                    }
                }
                return syntax("missing ) after (?# comment");
            }
            ':' => self.sub(flags)?,
            '|' => {
                let mut f = *flags;
                let node = self.alternation(&mut f, true)?;
                self.close()?;
                node
            }
            '>' => {
                Node::Atomic(Box::new(self.sub(flags)?))
            }
            '=' | '!' => {
                Node::Ahead { negate: c == '!', node: Box::new(self.sub(flags)?) }
            }
            '<' if self.peek() == Some('=') || self.peek() == Some('!') => {
                let negate = self.next() == Some('!');
                self.lookbehind(negate, flags)?
            }
            '<' => return self.named_group('>', flags),
            '\'' => return self.named_group('\'', flags),
            'P' => match self.next() {
                Some('<') => return self.named_group('>', flags),
                Some('=') => {
                    let name = self.name(')')?;
                    Node::Backref { group: GroupRef::Name(name), ci: flags.ci }
                }
                Some('>') => {
                    let name = self.name(')')?;
                    Node::Call(GroupRef::Name(name))
                }
                _ => return syntax("unrecognized character after (?P"),
            },
            'R' => {
                self.close()?;
                Node::Call(GroupRef::Index(0))
            }
            '&' => {
                let name = self.name(')')?;
                Node::Call(GroupRef::Name(name))
            }
            '(' => {
                self.conditional(flags)?
            }
            'C' => {
                // A callout: nothing to call here.
                while let Some(c) = self.next() {
                    if c == ')' {
                        return Ok(None);
                    }
                }
                return syntax("missing ) after (?C");
            }
            c if c.is_ascii_digit() || ((c == '+' || c == '-') && self.peek().is_some_and(|d| d.is_ascii_digit())) => {
                self.i -= 1;
                let g = self.signed_group()?.unwrap();
                self.close()?;
                Node::Call(GroupRef::Index(g))
            }
            _ => {
                self.i -= 1;
                return self.option_setting(flags);
            }
        }))
    }

    /// `(?i)`, `(?-i)`, `(?^)`, `(?i:…)`.
    fn option_setting(&mut self, flags: &mut Flags) -> R<Option<Node>> {
        let mut f = *flags;
        let mut on = true;
        loop {
            let Some(c) = self.next() else { return syntax("missing )") };
            match c {
                '^' => {
                    f.ci = false;
                    f.multi = false;
                    f.dotall = false;
                    f.ext = false;
                    f.no_capture = false;
                }
                '-' => on = false,
                'i' => f.ci = on,
                'm' => f.multi = on,
                's' => f.dotall = on,
                'x' => {
                    f.ext = on;
                    if self.peek() == Some('x') {
                        self.i += 1;
                    }
                }
                'n' => f.no_capture = on,
                'U' => f.ungreedy = on,
                'J' => {}
                ')' => {
                    *flags = f;
                    return Ok(None);
                }
                ':' => {
                    let node = self.alternation(&mut f, false)?;
                    self.close()?;
                    return Ok(Some(node));
                }
                _ => return syntax("unrecognized character after (? or (?-"),
            }
        }
    }

    /// After `(?(`.
    fn conditional(&mut self, flags: &Flags) -> R<Node> {
        let cond = if self.peek() == Some('?') {
            // An assertion (`?=…)`, read as the group it is).
            let mut f = *flags;
            let Some(node) = self.group(&mut f)? else { return syntax("assertion expected after (?(") };
            match node {
                Node::Ahead { .. } | Node::Behind { .. } => Condition::Assert(Box::new(node)),
                _ => return syntax("assertion expected after (?("),
            }
        } else if self.starts_with("DEFINE)") {
            self.i += 7;
            Condition::Define
        } else if self.peek() == Some('R') {
            self.i += 1;
            if self.eat(')') {
                Condition::Recursion(None)
            } else if self.eat('&') {
                Condition::Recursion(Some(GroupRef::Name(self.name(')')?)))
            } else {
                match self.number() {
                    Some(n) => {
                        self.close()?;
                        Condition::Recursion(Some(GroupRef::Index(n)))
                    }
                    None => {
                        // A group named R…
                        self.i -= 1;
                        Condition::Group(GroupRef::Name(self.name(')')?))
                    }
                }
            }
        } else if self.eat('<') {
            let name = self.name('>')?;
            self.close()?;
            Condition::Group(GroupRef::Name(name))
        } else if self.eat('\'') {
            let name = self.name('\'')?;
            self.close()?;
            Condition::Group(GroupRef::Name(name))
        } else if let Some(g) = self.signed_group()? {
            self.close()?;
            Condition::Group(GroupRef::Index(g))
        } else {
            Condition::Group(GroupRef::Name(self.name(')')?))
        };
        let mut f = *flags;
        let body = self.alternation(&mut f, false)?;
        self.close()?;
        let (yes, no) = match body {
            Node::Alt { mut alts, .. } => {
                if alts.len() > 2 {
                    return syntax("conditional subpattern contains more than two branches");
                }
                let no = alts.pop().unwrap();
                (alts.pop().unwrap(), Some(Box::new(no)))
            }
            n => (n, None),
        };
        if matches!(cond, Condition::Define) && no.is_some() {
            return syntax("DEFINE subpattern contains more than one branch");
        }
        Ok(Node::Cond { cond, yes: Box::new(yes), no })
    }

    /// After `(*`.
    fn verb(&mut self, flags: &Flags) -> R<Node> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c == ')' || c == ':' {
                break;
            }
            name.push(c);
            self.i += 1;
        }
        let mut arg: Option<Rc<str>> = None;
        if self.eat(':') {
            // The alphabetic assertions (`(*pla:…)`, `(*atomic:…)`…).
            let look = match name.as_str() {
                "pla" | "positive_lookahead" => Some((false, false)),
                "nla" | "negative_lookahead" => Some((false, true)),
                "plb" | "positive_lookbehind" => Some((true, false)),
                "nlb" | "negative_lookbehind" => Some((true, true)),
                _ => None,
            };
            if let Some((behind, negate)) = look {
                return if behind { self.lookbehind(negate, flags) } else { Ok(Node::Ahead { negate, node: Box::new(self.sub(flags)?) }) };
            }
            if name == "atomic" {
                return Ok(Node::Atomic(Box::new(self.sub(flags)?)));
            }
            let mut a = String::new();
            while let Some(c) = self.peek() {
                if c == ')' {
                    break;
                }
                a.push(c);
                self.i += 1;
            }
            arg = Some(a.into());
        }
        self.close()?;
        let verb = match name.as_str() {
            "F" | "FAIL" => Verb::Fail,
            "ACCEPT" => Verb::Accept,
            "COMMIT" => Verb::Commit,
            "PRUNE" => Verb::Prune,
            "SKIP" => Verb::Skip(arg.clone()),
            "THEN" => Verb::Then,
            "MARK" | "" => match arg.clone() {
                Some(a) if !a.is_empty() => Verb::Mark(a),
                _ => return syntax("(*MARK) must have an argument"),
            },
            _ => return syntax("(*VERB) not recognized or malformed"),
        };
        // A name on (*PRUNE:N), (*THEN:N), (*COMMIT:N), (*ACCEPT:N), (*F:N) is a mark as well.
        Ok(match (&verb, arg) {
            (Verb::Skip(_) | Verb::Mark(_), _) | (_, None) => Node::Verb(verb),
            (_, Some(a)) => Node::Concat(vec![Node::Verb(Verb::Mark(a)), Node::Verb(verb)]),
        })
    }

    fn hex(&mut self, max: usize) -> String {
        let mut h = String::new();
        while h.len() < max && self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
            h.push(self.next().unwrap());
        }
        h
    }

    fn code_point(v: u32) -> R<char> {
        char::from_u32(v).map_or_else(|| syntax("character code point value is too large"), Ok)
    }

    /// The escapes that are one character (in and out of a class). `None`: not one of those.
    fn char_escape(&mut self, c: char) -> R<Option<char>> {
        Ok(Some(match c {
            'a' => '\x07',
            'e' => '\x1b',
            'f' => '\x0c',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '0' => {
                let mut v = 0u32;
                let mut k = 0;
                while k < 2 && self.peek().is_some_and(|d| ('0'..='7').contains(&d)) {
                    v = v * 8 + self.next().unwrap().to_digit(8).unwrap();
                    k += 1;
                }
                Self::code_point(v)?
            }
            'o' => {
                if !self.eat('{') {
                    return syntax("missing opening brace after \\o");
                }
                let mut v = 0u32;
                while let Some(d) = self.next() {
                    if d == '}' {
                        return Ok(Some(Self::code_point(v)?));
                    }
                    let Some(x) = d.to_digit(8) else { return syntax("non-octal character in \\o{}") };
                    v = v.saturating_mul(8).saturating_add(x);
                }
                return syntax("missing } after \\o{");
            }
            'x' => {
                if self.eat('{') {
                    let h = self.hex(8);
                    if !self.eat('}') || h.is_empty() {
                        return syntax("\\x{ is not followed by hexadecimal digits and }");
                    }
                    Self::code_point(u32::from_str_radix(&h, 16).unwrap())?
                } else {
                    let h = self.hex(2);
                    Self::code_point(if h.is_empty() { 0 } else { u32::from_str_radix(&h, 16).unwrap() })?
                }
            }
            'c' => match self.next() {
                Some(d) if d.is_ascii() && !d.is_ascii_control() => Self::code_point((d.to_ascii_uppercase() as u32) ^ 0x40)?,
                _ => return syntax("\\c must be followed by a printable ASCII character"),
            },
            _ => return Ok(None),
        }))
    }

    fn property(&mut self) -> R<(String, bool)> {
        let mut negated = false;
        let name = if self.eat('{') {
            if self.eat('^') {
                negated = true;
            }
            let mut n = String::new();
            loop {
                match self.next() {
                    Some('}') => break,
                    Some(c) => n.push(c),
                    None => return syntax("malformed \\P or \\p sequence"),
                }
            }
            n
        } else {
            match self.next() {
                Some(c) => c.to_string(),
                None => return syntax("malformed \\P or \\p sequence"),
            }
        };
        if name.is_empty() {
            return syntax("malformed \\P or \\p sequence");
        }
        Ok((name, negated))
    }

    fn perl_class(c: char) -> Option<(Perl, bool)> {
        Some(match c {
            'd' => (Perl::Digit, false),
            'D' => (Perl::Digit, true),
            'w' => (Perl::Word, false),
            'W' => (Perl::Word, true),
            's' => (Perl::Space, false),
            'S' => (Perl::Space, true),
            'h' => (Perl::HSpace, false),
            'H' => (Perl::HSpace, true),
            'v' => (Perl::VSpace, false),
            'V' => (Perl::VSpace, true),
            _ => return None,
        })
    }

    fn one_item(item: ClassItem, ci: bool) -> Node {
        Node::Class { set: Rc::new(ClassSet { items: vec![item], negated: false }), ci }
    }

    /// After `\` (outside a class).
    fn escape(&mut self, flags: &Flags) -> R<Node> {
        let Some(c) = self.next() else { return syntax("\\ at end of pattern") };
        if let Some((p, neg)) = Self::perl_class(c) {
            return Ok(Self::one_item(ClassItem::Perl(p, neg), false));
        }
        if let Some(ch) = self.char_escape(c)? {
            return Ok(Node::Lit { c: ch, ci: flags.ci });
        }
        Ok(match c {
            'b' => Node::Assert(Look::WordBoundary),
            'B' => Node::Assert(Look::NotWordBoundary),
            'A' => Node::Assert(Look::TextStart),
            'z' => Node::Assert(Look::TextEnd),
            'Z' => {
                Node::Assert(Look::TextEndNl)
            }
            'G' => {
                Node::Assert(Look::SearchStart)
            }
            'K' => {
                Node::Keep
            }
            'N' => Node::Any { dotall: false },
            'X' => Node::Any { dotall: true },
            'R' => {
                let breaks = ClassSet {
                    items: ['\n', '\x0b', '\x0c', '\r', '\u{85}', '\u{2028}', '\u{2029}'].iter().map(|&c| ClassItem::Range(c, c)).collect(),
                    negated: false,
                };
                let crlf = Node::Concat(vec![Node::Lit { c: '\r', ci: false }, Node::Lit { c: '\n', ci: false }]);
                let id = self.new_alt_id();
                Node::Atomic(Box::new(Node::Alt { alts: vec![crlf, Node::Class { set: Rc::new(breaks), ci: false }], id }))
            }
            'p' | 'P' => {
                let (name, neg) = self.property()?;
                Self::one_item(ClassItem::Prop(name, neg != (c == 'P')), flags.ci)
            }
            'Q' => {
                let mut lits = Vec::new();
                while self.i < self.s.len() {
                    if self.starts_with("\\E") {
                        self.i += 2;
                        break;
                    }
                    lits.push(Node::Lit { c: self.next().unwrap(), ci: flags.ci });
                }
                concat(lits)
            }
            'E' => Node::Empty,
            'g' => {
                if self.eat('<') {
                    return Ok(Node::Call(self.group_ref('>')?));
                }
                if self.eat('\'') {
                    return Ok(Node::Call(self.group_ref('\'')?));
                }
                let group = if self.eat('{') { self.group_ref('}')? } else {
                    match self.signed_group()? {
                        Some(g) => GroupRef::Index(g),
                        None => return syntax("a numbered reference must not be zero"),
                    }
                };
                Node::Backref { group, ci: flags.ci }
            }
            'k' => {
                let end = match self.next() {
                    Some('<') => '>',
                    Some('\'') => '\'',
                    Some('{') => '}',
                    _ => return syntax("\\k is not followed by a braced, angle-bracketed, or quoted name"),
                };
                Node::Backref { group: GroupRef::Name(self.name(end)?), ci: flags.ci }
            }
            '1'..='9' => {
                self.i -= 1;
                let save = self.i;
                let n = self.number().unwrap();
                if n < 10 || n <= self.total {
                    Node::Backref { group: GroupRef::Index(n), ci: flags.ci }
                } else {
                    // An octal character.
                    self.i = save;
                    let mut v = 0u32;
                    let mut k = 0;
                    while k < 3 && self.peek().is_some_and(|d| ('0'..='7').contains(&d)) {
                        v = v * 8 + self.next().unwrap().to_digit(8).unwrap();
                        k += 1;
                    }
                    if k == 0 {
                        return syntax("reference to non-existent subpattern");
                    }
                    Node::Lit { c: Self::code_point(v)?, ci: flags.ci }
                }
            }
            c if c.is_ascii_alphanumeric() => return syntax("unrecognized character follows \\"),
            c => Node::Lit { c, ci: flags.ci },
        })
    }

    /// A group named or numbered (`name`, `n`, `+n`, `-n`) up to `end`.
    fn group_ref(&mut self, end: char) -> R<GroupRef> {
        if let Some(g) = self.signed_group()? {
            if !self.eat(end) {
                return syntax("syntax error in subpattern name");
            }
            return Ok(GroupRef::Index(g));
        }
        Ok(GroupRef::Name(self.name(end)?))
    }

    /// After `[`.
    fn class(&mut self, flags: &Flags) -> R<Node> {
        let negated = self.eat('^');
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(c) = self.next() else { return syntax("missing terminating ] for character class") };
            if c == ']' && !first {
                break;
            }
            first = false;
            if c == '[' && self.peek() == Some(':') {
                let rest: String = self.s[self.i..].iter().collect();
                if let Some(end) = rest.find(":]") {
                    let inner = &rest[1..end];
                    let (name, neg) = match inner.strip_prefix('^') {
                        Some(n) => (n.to_string(), true),
                        None => (inner.to_string(), false),
                    };
                    if !POSIX.contains(&name.as_str()) {
                        return syntax("unknown POSIX class name");
                    }
                    self.i += inner.chars().count() + 3;
                    items.push(ClassItem::Posix(name, neg));
                    continue;
                }
            }
            if c == '\\' && self.peek() == Some('Q') {
                self.i += 1;
                while self.i < self.s.len() {
                    if self.starts_with("\\E") {
                        self.i += 2;
                        break;
                    }
                    let d = self.next().unwrap();
                    items.push(ClassItem::Range(d, d));
                }
                continue;
            }
            let lo = if c == '\\' { self.class_escape()? } else { ClassAtom::Char(c) };
            let a = match lo {
                ClassAtom::None => continue,
                ClassAtom::Set(item) => {
                    items.push(item);
                    continue;
                }
                ClassAtom::Char(a) => a,
            };
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|d| d != ']') {
                self.i += 1;
                let d = self.next().unwrap();
                let hi = if d == '\\' { self.class_escape()? } else { ClassAtom::Char(d) };
                match hi {
                    ClassAtom::Char(b) => {
                        if b < a {
                            return syntax("range out of order in character class");
                        }
                        items.push(ClassItem::Range(a, b));
                    }
                    ClassAtom::Set(item) => {
                        items.push(ClassItem::Range(a, a));
                        items.push(ClassItem::Range('-', '-'));
                        items.push(item);
                    }
                    ClassAtom::None => {
                        items.push(ClassItem::Range(a, a));
                        items.push(ClassItem::Range('-', '-'));
                    }
                }
            } else {
                items.push(ClassItem::Range(a, a));
            }
        }
        Ok(Node::Class { set: Rc::new(ClassSet { items, negated }), ci: flags.ci })
    }

    fn class_escape(&mut self) -> R<ClassAtom> {
        let Some(c) = self.next() else { return syntax("\\ at end of pattern") };
        if let Some((p, neg)) = Self::perl_class(c) {
            return Ok(ClassAtom::Set(ClassItem::Perl(p, neg)));
        }
        if let Some(ch) = self.char_escape(c)? {
            return Ok(ClassAtom::Char(ch));
        }
        Ok(match c {
            'b' => {
                ClassAtom::Char('\x08')
            }
            'p' | 'P' => {
                let (name, neg) = self.property()?;
                ClassAtom::Set(ClassItem::Prop(name, neg != (c == 'P')))
            }
            'E' => ClassAtom::None,
            '1'..='7' => {
                self.i -= 1;
                let mut v = 0u32;
                let mut k = 0;
                while k < 3 && self.peek().is_some_and(|d| ('0'..='7').contains(&d)) {
                    v = v * 8 + self.next().unwrap().to_digit(8).unwrap();
                    k += 1;
                }
                ClassAtom::Char(Self::code_point(v)?)
            }
            c if c.is_ascii_alphanumeric() => return syntax("unrecognized character follows \\"),
            c => ClassAtom::Char(c),
        })
    }
}

enum ClassAtom {
    Char(char),
    Set(ClassItem),
    None,
}

const POSIX: [&str; 14] = ["alpha", "digit", "alnum", "upper", "lower", "space", "blank", "punct", "print", "graph", "cntrl", "xdigit", "word", "ascii"];

/// Names to numbers; checks that every group referred to is there.
// limit-ok: the tree is at most TREE_DEPTH_LIMIT deep (checked in parse before this), so is this recursion.
fn resolve(n: &mut Node, names: &[(String, usize)], groups: usize) -> R<()> {
    let fix = |g: &mut GroupRef| -> R<()> {
        let i = match g {
            GroupRef::Index(i) => *i,
            GroupRef::Name(name) => match names.iter().find(|(m, _)| m == name) {
                Some((_, i)) => *i,
                None => return syntax("reference to non-existent subpattern"),
            },
        };
        if i > groups {
            return syntax("reference to non-existent subpattern");
        }
        *g = GroupRef::Index(i);
        Ok(())
    };
    match n {
        Node::Group { node, .. } | Node::Atomic(node) | Node::Ahead { node, .. } | Node::Repeat { node, .. } => resolve(node, names, groups),
        Node::Concat(v) => v.iter_mut().try_for_each(|x| resolve(x, names, groups)),
        Node::Alt { alts, .. } => alts.iter_mut().try_for_each(|x| resolve(x, names, groups)),
        Node::Behind { alts, .. } => alts.iter_mut().try_for_each(|(_, x)| resolve(x, names, groups)),
        Node::Backref { group, .. } => {
            fix(group)?;
            if matches!(group, GroupRef::Index(0)) {
                return syntax("a numbered reference must not be zero");
            }
            Ok(())
        }
        Node::Call(g) => fix(g),
        Node::Cond { cond, yes, no } => {
            match cond {
                Condition::Group(g) => fix(g)?,
                Condition::Recursion(Some(g)) => fix(g)?,
                Condition::Assert(a) => resolve(a, names, groups)?,
                _ => {}
            }
            resolve(yes, names, groups)?;
            if let Some(no) = no {
                resolve(no, names, groups)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// How deep the tree under `root` is, walked with a stack of its own (not the program's), so that a tree of any depth is measured.
fn tree_depth(root: &Node) -> usize {
    let mut most = 0;
    let mut stack: Vec<(&Node, usize)> = vec![(root, 1)];
    while let Some((n, d)) = stack.pop() {
        most = most.max(d);
        match n {
            Node::Group { node, .. } | Node::Atomic(node) | Node::Ahead { node, .. } | Node::Repeat { node, .. } => stack.push((node, d + 1)),
            Node::Concat(v) | Node::Alt { alts: v, .. } => stack.extend(v.iter().map(|x| (x, d + 1))),
            Node::Behind { alts, .. } => stack.extend(alts.iter().map(|(_, x)| (x, d + 1))),
            Node::Cond { cond, yes, no } => {
                if let Condition::Assert(a) = cond {
                    stack.push((a, d + 1));
                }
                stack.push((yes, d + 1));
                if let Some(no) = no {
                    stack.push((no, d + 1));
                }
            }
            _ => {}
        }
    }
    most
}

fn parse(pattern: &str, ci: bool) -> R<Parsed> {
    let s: Vec<char> = pattern.chars().collect();
    let total = count_groups(&s);
    let mut p = Parser { s, i: 0, groups: 0, total, names: Vec::new(), alt_ids: 0, open: 0 };
    p.start_options();
    let mut flags = Flags { ci, ..Flags::default() };
    let mut node = p.alternation(&mut flags, false)?;
    if p.i < p.s.len() {
        return syntax("unmatched closing parenthesis");
    }
    if tree_depth(&node) > TREE_DEPTH_LIMIT {
        return syntax("parentheses are too deeply nested");
    }
    resolve(&mut node, &p.names, p.groups)?;
    Ok(Parsed { node, groups: p.groups, names: p.names })
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Classes of characters.

#[derive(Clone, Copy, Debug)]
enum Prop {
    Any,
    Letter,
    Upper,
    Lower,
    OtherLetter,
    Number,
    Punct,
    Symbol,
    Separator,
    Control,
    Mark,
    Script(&'static [(char, char)]),
}

const HAN: &[(char, char)] = &[('\u{2E80}', '\u{2FDF}'), ('\u{3005}', '\u{3007}'), ('\u{3021}', '\u{3029}'), ('\u{3038}', '\u{303B}'), ('\u{3400}', '\u{4DBF}'), ('\u{4E00}', '\u{9FFF}'), ('\u{F900}', '\u{FAFF}'), ('\u{20000}', '\u{3FFFF}')];
const HIRAGANA: &[(char, char)] = &[('\u{3041}', '\u{3096}'), ('\u{309D}', '\u{309F}'), ('\u{1B001}', '\u{1B11F}'), ('\u{1F200}', '\u{1F200}')];
const KATAKANA: &[(char, char)] = &[('\u{30A1}', '\u{30FA}'), ('\u{30FD}', '\u{30FF}'), ('\u{31F0}', '\u{31FF}'), ('\u{32D0}', '\u{32FE}'), ('\u{3300}', '\u{3357}'), ('\u{FF66}', '\u{FF6F}'), ('\u{FF71}', '\u{FF9D}'), ('\u{1B000}', '\u{1B000}')];
const LATIN: &[(char, char)] = &[('A', 'Z'), ('a', 'z'), ('\u{AA}', '\u{AA}'), ('\u{BA}', '\u{BA}'), ('\u{C0}', '\u{D6}'), ('\u{D8}', '\u{F6}'), ('\u{F8}', '\u{24F}'), ('\u{1E00}', '\u{1EFF}'), ('\u{FF21}', '\u{FF3A}'), ('\u{FF41}', '\u{FF5A}')];
const GREEK: &[(char, char)] = &[('\u{370}', '\u{3FF}'), ('\u{1F00}', '\u{1FFF}')];
const CYRILLIC: &[(char, char)] = &[('\u{400}', '\u{52F}'), ('\u{1C80}', '\u{1C8F}'), ('\u{2DE0}', '\u{2DFF}'), ('\u{A640}', '\u{A69F}')];
const HANGUL: &[(char, char)] = &[('\u{1100}', '\u{11FF}'), ('\u{3131}', '\u{318E}'), ('\u{A960}', '\u{A97F}'), ('\u{AC00}', '\u{D7AF}'), ('\u{FFA0}', '\u{FFDC}')];
const ARABIC: &[(char, char)] = &[('\u{600}', '\u{6FF}'), ('\u{750}', '\u{77F}'), ('\u{8A0}', '\u{8FF}'), ('\u{FB50}', '\u{FDFF}'), ('\u{FE70}', '\u{FEFF}')];
const HEBREW: &[(char, char)] = &[('\u{591}', '\u{5F4}'), ('\u{FB1D}', '\u{FB4F}')];
const THAI: &[(char, char)] = &[('\u{E01}', '\u{E5B}')];

fn prop(name: &str) -> R<Prop> {
    let n: String = name.chars().filter(|c| !matches!(c, ' ' | '_' | '-')).collect::<String>().to_ascii_lowercase();
    Ok(match n.as_str() {
        "any" => Prop::Any,
        "l" | "l&" | "lc" | "letter" => Prop::Letter,
        "lu" | "uppercaseletter" => Prop::Upper,
        "ll" | "lowercaseletter" => Prop::Lower,
        "lo" | "lm" | "lt" | "otherletter" => Prop::OtherLetter,
        "n" | "nd" | "nl" | "no" | "number" | "decimalnumber" => Prop::Number,
        "p" | "pc" | "pd" | "ps" | "pe" | "pi" | "pf" | "po" | "punctuation" => Prop::Punct,
        "s" | "sm" | "sc" | "sk" | "so" | "symbol" => Prop::Symbol,
        "z" | "zs" | "zl" | "zp" | "separator" => Prop::Separator,
        "c" | "cc" | "control" => Prop::Control,
        "m" | "mn" | "mc" | "me" | "mark" => Prop::Mark,
        "han" | "hani" => Prop::Script(HAN),
        "hiragana" | "hira" => Prop::Script(HIRAGANA),
        "katakana" | "kana" => Prop::Script(KATAKANA),
        "latin" | "latn" => Prop::Script(LATIN),
        "greek" | "grek" => Prop::Script(GREEK),
        "cyrillic" | "cyrl" => Prop::Script(CYRILLIC),
        "hangul" | "hang" => Prop::Script(HANGUL),
        "arabic" | "arab" => Prop::Script(ARABIC),
        "hebrew" | "hebr" => Prop::Script(HEBREW),
        "thai" => Prop::Script(THAI),
        _ => return syntax("unknown property name after \\P or \\p"),
    })
}

fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5BD}' | '\u{610}'..='\u{61A}' | '\u{64B}'..='\u{65F}'
        | '\u{E31}' | '\u{E34}'..='\u{E3A}' | '\u{E47}'..='\u{E4E}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}'
        | '\u{3099}' | '\u{309A}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}')
}

fn is_punct(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation() && !matches!(c, '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~');
    }
    matches!(c, '\u{A1}' | '\u{A7}' | '\u{AB}' | '\u{B6}' | '\u{B7}' | '\u{BB}' | '\u{BF}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}'
        | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{3014}'..='\u{301F}' | '\u{30FB}' | '\u{FF01}'..='\u{FF03}' | '\u{FF05}'..='\u{FF0A}'
        | '\u{FF0C}'..='\u{FF0F}' | '\u{FF1A}' | '\u{FF1B}' | '\u{FF1F}' | '\u{FF20}' | '\u{FF3B}'..='\u{FF3D}' | '\u{FF3F}' | '\u{FF5B}' | '\u{FF5D}'
        | '\u{FF5F}'..='\u{FF65}')
}

impl Prop {
    fn matches(self, c: char) -> bool {
        match self {
            Prop::Any => true,
            Prop::Letter => c.is_alphabetic() && !is_mark(c) && !c.is_numeric(),
            Prop::Upper => c.is_uppercase(),
            Prop::Lower => c.is_lowercase(),
            Prop::OtherLetter => c.is_alphabetic() && !c.is_uppercase() && !c.is_lowercase() && !is_mark(c) && !c.is_numeric(),
            Prop::Number => c.is_numeric(),
            Prop::Punct => is_punct(c),
            Prop::Symbol => !c.is_alphanumeric() && !c.is_whitespace() && !c.is_control() && !is_punct(c) && !is_mark(c),
            Prop::Separator => c.is_whitespace() && !c.is_control(),
            Prop::Control => c.is_control(),
            Prop::Mark => is_mark(c),
            Prop::Script(ranges) => ranges.iter().any(|&(a, b)| a <= c && c <= b),
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_mark(c)
}

impl Perl {
    fn matches(self, c: char) -> bool {
        match self {
            Perl::Digit => c.is_ascii_digit() || is_decimal_digit(c),
            Perl::Word => is_word(c),
            Perl::Space => c.is_whitespace(),
            Perl::HSpace => matches!(c, ' ' | '\t' | '\u{A0}' | '\u{1680}' | '\u{180E}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'),
            Perl::VSpace => matches!(c, '\n' | '\x0b' | '\x0c' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'),
        }
    }
}

/// The decimal digits (general category Nd) of the common scripts, as the `regex` crate's `\d`.
fn is_decimal_digit(c: char) -> bool {
    matches!(c, '\u{660}'..='\u{669}' | '\u{6F0}'..='\u{6F9}' | '\u{966}'..='\u{96F}' | '\u{9E6}'..='\u{9EF}' | '\u{E50}'..='\u{E59}' | '\u{FF10}'..='\u{FF19}')
}

fn posix(name: &str, c: char) -> bool {
    match name {
        "alpha" => c.is_ascii_alphabetic(),
        "digit" => c.is_ascii_digit(),
        "alnum" => c.is_ascii_alphanumeric(),
        "upper" => c.is_ascii_uppercase(),
        "lower" => c.is_ascii_lowercase(),
        "space" => matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'),
        "blank" => c == ' ' || c == '\t',
        "punct" => c.is_ascii_punctuation(),
        "print" => (' '..='~').contains(&c),
        "graph" => ('!'..='~').contains(&c),
        "cntrl" => c.is_ascii_control(),
        "xdigit" => c.is_ascii_hexdigit(),
        "word" => c.is_ascii_alphanumeric() || c == '_',
        "ascii" => c.is_ascii(),
        _ => false,
    }
}

/// A class ready to match (its properties known).
#[derive(Debug)]
struct Class {
    ranges: Vec<(char, char)>,
    perl: Vec<(Perl, bool)>,
    posix: Vec<(String, bool)>,
    props: Vec<(Prop, bool)>,
    negated: bool,
}

impl Class {
    fn new(set: &ClassSet) -> R<Class> {
        let mut c = Class { ranges: Vec::new(), perl: Vec::new(), posix: Vec::new(), props: Vec::new(), negated: set.negated };
        for item in &set.items {
            match item {
                ClassItem::Range(a, b) => c.ranges.push((*a, *b)),
                ClassItem::Perl(p, n) => c.perl.push((*p, *n)),
                ClassItem::Posix(p, n) => c.posix.push((p.clone(), *n)),
                ClassItem::Prop(p, n) => c.props.push((prop(p)?, *n)),
            }
        }
        Ok(c)
    }

    /// The items a case-insensitive pattern also matches in the other case (ranges, `\d`-like and `\p{…}`).
    fn raw(&self, c: char) -> bool {
        self.ranges.iter().any(|&(a, b)| a <= c && c <= b) || self.perl.iter().any(|&(p, n)| p.matches(c) != n) || self.props.iter().any(|&(p, n)| p.matches(c) != n)
    }

    /// A POSIX class (`[[:lower:]]`) keeps its case in a case-insensitive pattern: Excel's `REGEXTEST("A","[[:lower:]]",1)` is FALSE while
    /// `[a-z]` and `\p{Ll}` match `A` (measured).
    fn matches(&self, c: char, ci: bool) -> bool {
        let m = self.posix.iter().any(|(p, n)| posix(p, c) != *n)
            || self.raw(c)
            || (ci && (single(c.to_lowercase()).is_some_and(|l| self.raw(l)) || single(c.to_uppercase()).is_some_and(|u| self.raw(u))));
        m != self.negated
    }
}

fn single(mut it: impl Iterator<Item = char>) -> Option<char> {
    let c = it.next()?;
    it.next().is_none().then_some(c)
}

/// The letter a case-insensitive comparison compares.
fn fold(c: char) -> char {
    single(c.to_lowercase()).unwrap_or(c)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The machine's program.

#[derive(Debug)]
enum SubKind {
    Atomic,
    Ahead,
    NotAhead,
}

#[derive(Debug)]
enum CondTest {
    Group(usize),
    Recursion(Option<usize>),
    Define,
    Assert(Box<Inst>),
}

#[derive(Debug)]
enum VerbInst {
    Commit,
    Prune,
    Skip,
    SkipName(Rc<str>),
    Then(Option<usize>),
}

#[derive(Debug)]
enum Inst {
    Char(char),
    CharCi(char),
    Any,
    AnyNoNl,
    Class(Rc<Class>, bool),
    Look(Look),
    Split { first: usize, second: usize, alt: Option<usize> },
    Jmp(usize),
    Save(usize),
    RegSet(usize),
    RegCheck(usize),
    AltEnter(usize),
    Backref { group: usize, ci: bool },
    Sub { prog: usize, kind: SubKind },
    Behind { alts: Vec<(usize, usize)>, negate: bool },
    Call { prog: usize, group: usize },
    Cond { test: CondTest, no: usize },
    Fail,
    Verb(VerbInst),
    Mark(Rc<str>),
    Accept { close: Vec<usize> },
    Keep,
    Match,
}

#[derive(Debug)]
struct Program {
    progs: Vec<Vec<Inst>>,
    regs: usize,
    groups: usize,
    /// The character every match starts with (to skip to it).
    first: Option<char>,
    /// A character every match has (and whether its case is ignored): a text without it has no match, found before any backtracking, as
    /// PCRE2 does with its "required code unit" (Excel: `(x+x+)+y` on 21 `x` is FALSE at once, not past the match limit).
    required: Option<(char, bool)>,
}

struct Compiler<'a> {
    progs: Vec<Vec<Inst>>,
    regs: usize,
    size: usize,
    alts: Vec<usize>,
    open: Vec<usize>,
    group_nodes: Vec<Option<&'a Node>>,
    call_progs: Vec<Option<usize>>,
}

// limit-ok: the tree is at most TREE_DEPTH_LIMIT deep (checked in parse), so is this recursion.
fn collect_groups<'a>(n: &'a Node, out: &mut Vec<Option<&'a Node>>) {
    match n {
        Node::Group { index, node } => {
            if let Some(i) = index
                && out[*i].is_none()
            {
                out[*i] = Some(n);
            }
            collect_groups(node, out);
        }
        Node::Atomic(node) | Node::Ahead { node, .. } | Node::Repeat { node, .. } => collect_groups(node, out),
        Node::Concat(v) | Node::Alt { alts: v, .. } => v.iter().for_each(|x| collect_groups(x, out)),
        Node::Behind { alts, .. } => alts.iter().for_each(|(_, x)| collect_groups(x, out)),
        Node::Cond { cond, yes, no } => {
            if let Condition::Assert(a) = cond {
                collect_groups(a, out);
            }
            collect_groups(yes, out);
            if let Some(no) = no {
                collect_groups(no, out);
            }
        }
        _ => {}
    }
}

impl<'a> Compiler<'a> {
    fn prog(&mut self, node: &'a Node) -> R<usize> {
        let idx = self.progs.len();
        self.progs.push(Vec::new());
        self.body(idx, node)?;
        Ok(idx)
    }

    fn body(&mut self, idx: usize, node: &'a Node) -> R<()> {
        let alts = std::mem::take(&mut self.alts);
        let mut code = Vec::new();
        self.emit(node, &mut code)?;
        code.push(Inst::Match);
        self.alts = alts;
        self.progs[idx] = code;
        Ok(())
    }

    fn call_prog(&mut self, group: usize) -> R<usize> {
        if group == 0 {
            return Ok(0);
        }
        if let Some(p) = self.call_progs[group] {
            return Ok(p);
        }
        let Some(node) = self.group_nodes[group] else { return syntax("reference to non-existent subpattern") };
        let idx = self.progs.len();
        self.progs.push(Vec::new());
        self.call_progs[group] = Some(idx);
        let open = std::mem::take(&mut self.open);
        self.body(idx, node)?;
        self.open = open;
        Ok(idx)
    }

    fn look_inst(&mut self, node: &'a Node) -> R<Inst> {
        Ok(match node {
            Node::Ahead { negate, node } => Inst::Sub { prog: self.prog(node)?, kind: if *negate { SubKind::NotAhead } else { SubKind::Ahead } },
            Node::Behind { negate, alts } => {
                let mut v = Vec::new();
                for (len, n) in alts {
                    v.push((*len, self.prog(n)?));
                }
                Inst::Behind { alts: v, negate: *negate }
            }
            _ => return syntax("assertion expected after (?("),
        })
    }

    fn emit(&mut self, n: &'a Node, code: &mut Vec<Inst>) -> R<()> {
        self.size += 1;
        if self.size > SIZE_LIMIT {
            return syntax("regular expression is too large");
        }
        match n {
            Node::Empty => {}
            Node::Lit { c, ci } => code.push(if *ci && (fold(*c) != *c || single(c.to_uppercase()) != Some(*c)) {
                Inst::CharCi(fold(*c))
            } else {
                Inst::Char(*c)
            }),
            Node::Any { dotall } => code.push(if *dotall { Inst::Any } else { Inst::AnyNoNl }),
            Node::Class { set, ci } => code.push(Inst::Class(Rc::new(Class::new(set)?), *ci)),
            Node::Assert(l) => code.push(Inst::Look(*l)),
            Node::Group { index, node } => match index {
                Some(g) => {
                    code.push(Inst::Save(2 * g));
                    self.open.push(*g);
                    self.emit(node, code)?;
                    self.open.pop();
                    code.push(Inst::Save(2 * g + 1));
                }
                None => self.emit(node, code)?,
            },
            Node::Concat(v) => {
                for x in v {
                    self.emit(x, code)?;
                }
            }
            Node::Alt { alts, id } => {
                code.push(Inst::AltEnter(*id));
                let mut jumps = Vec::new();
                for (k, a) in alts.iter().enumerate() {
                    self.alts.push(*id);
                    if k + 1 < alts.len() {
                        let split = code.len();
                        code.push(Inst::Split { first: split + 1, second: 0, alt: Some(*id) });
                        self.emit(a, code)?;
                        jumps.push(code.len());
                        code.push(Inst::Jmp(0));
                        let next = code.len();
                        if let Inst::Split { second, .. } = &mut code[split] {
                            *second = next;
                        }
                    } else {
                        self.emit(a, code)?;
                    }
                    self.alts.pop();
                }
                let end = code.len();
                for j in jumps {
                    code[j] = Inst::Jmp(end);
                }
            }
            Node::Repeat { node, min, max, kind } => self.repeat(node, *min, *max, *kind, code)?,
            Node::Atomic(node) => {
                let prog = self.prog(node)?;
                code.push(Inst::Sub { prog, kind: SubKind::Atomic });
            }
            Node::Ahead { .. } | Node::Behind { .. } => {
                let inst = self.look_inst(n)?;
                code.push(inst);
            }
            Node::Backref { group, ci } => {
                let GroupRef::Index(g) = group else { unreachable!() };
                code.push(Inst::Backref { group: *g, ci: *ci });
            }
            Node::Call(group) => {
                let GroupRef::Index(g) = group else { unreachable!() };
                let prog = self.call_prog(*g)?;
                code.push(Inst::Call { prog, group: *g });
            }
            Node::Cond { cond, yes, no } => {
                let test = match cond {
                    Condition::Group(GroupRef::Index(g)) => CondTest::Group(*g),
                    Condition::Recursion(r) => CondTest::Recursion(r.as_ref().map(|g| match g {
                        GroupRef::Index(i) => *i,
                        GroupRef::Name(_) => unreachable!(),
                    })),
                    Condition::Define => CondTest::Define,
                    Condition::Assert(a) => CondTest::Assert(Box::new(self.look_inst(a)?)),
                    Condition::Group(GroupRef::Name(_)) => unreachable!(),
                };
                let at = code.len();
                code.push(Inst::Cond { test, no: 0 });
                self.emit(yes, code)?;
                let jump = code.len();
                code.push(Inst::Jmp(0));
                let no_at = code.len();
                if let Some(no) = no {
                    self.emit(no, code)?;
                }
                let end = code.len();
                code[jump] = Inst::Jmp(end);
                if let Inst::Cond { no, .. } = &mut code[at] {
                    *no = no_at;
                }
            }
            Node::Verb(v) => code.push(match v {
                Verb::Fail => Inst::Fail,
                Verb::Accept => Inst::Accept { close: self.open.clone() },
                Verb::Commit => Inst::Verb(VerbInst::Commit),
                Verb::Prune => Inst::Verb(VerbInst::Prune),
                Verb::Skip(None) => Inst::Verb(VerbInst::Skip),
                Verb::Skip(Some(name)) => Inst::Verb(VerbInst::SkipName(name.clone())),
                Verb::Then => Inst::Verb(VerbInst::Then(self.alts.last().copied())),
                Verb::Mark(name) => Inst::Mark(name.clone()),
            }),
            Node::Keep => code.push(Inst::Keep),
        }
        if code.len() > SIZE_LIMIT {
            return syntax("regular expression is too large");
        }
        Ok(())
    }

    // limit-ok: calls itself once, for a possessive repeat, with RepKind::Greedy, which does not call itself again; emit's depth is the
    // tree's (TREE_DEPTH_LIMIT, checked in parse).
    fn repeat(&mut self, node: &'a Node, min: u32, max: Option<u32>, kind: RepKind, code: &mut Vec<Inst>) -> R<()> {
        if kind == RepKind::Possessive {
            // `x*+` is `(?>x*)`: the same repeat, greedy, in an atomic group.
            let prog = self.progs.len();
            self.progs.push(Vec::new());
            let alts = std::mem::take(&mut self.alts);
            let mut sub = Vec::new();
            self.repeat(node, min, max, RepKind::Greedy, &mut sub)?;
            sub.push(Inst::Match);
            self.alts = alts;
            self.progs[prog] = sub;
            code.push(Inst::Sub { prog, kind: SubKind::Atomic });
            return Ok(());
        }
        let greedy = kind == RepKind::Greedy;
        for _ in 0..min {
            self.emit(node, code)?;
        }
        match max {
            Some(max) => {
                let mut splits = Vec::new();
                for _ in min..max {
                    splits.push(code.len());
                    code.push(Inst::Jmp(0));
                    self.emit(node, code)?;
                }
                let end = code.len();
                for s in splits {
                    code[s] = if greedy {
                        Inst::Split { first: s + 1, second: end, alt: None }
                    } else {
                        Inst::Split { first: end, second: s + 1, alt: None }
                    };
                }
            }
            None => {
                let reg = can_be_empty(node).then(|| {
                    self.regs += 1;
                    self.regs - 1
                });
                let top = code.len();
                code.push(Inst::Jmp(0));
                if let Some(r) = reg {
                    code.push(Inst::RegSet(r));
                }
                self.emit(node, code)?;
                if let Some(r) = reg {
                    code.push(Inst::RegCheck(r));
                }
                code.push(Inst::Jmp(top));
                let end = code.len();
                code[top] = if greedy {
                    Inst::Split { first: top + 1, second: end, alt: None }
                } else {
                    Inst::Split { first: end, second: top + 1, alt: None }
                };
            }
        }
        Ok(())
    }
}

fn compile(parsed: &Parsed) -> R<Program> {
    // limit-ok: one per capture group, and the groups are fewer than the characters of the pattern (a cell holds 32 767).
    let mut group_nodes = vec![None; parsed.groups + 1];
    collect_groups(&parsed.node, &mut group_nodes);
    let mut c = Compiler {
        progs: vec![Vec::new()],
        regs: 0,
        size: 0,
        alts: Vec::new(),
        open: Vec::new(),
        group_nodes,
        call_progs: vec![None; parsed.groups + 1], // limit-ok: one per capture group, as group_nodes.
    };
    c.body(0, &parsed.node)?;
    let first = match c.progs[0].first() {
        Some(Inst::Char(ch)) => Some(*ch),
        _ => None,
    };
    let required = if has_accept(&parsed.node) { None } else { required(&parsed.node) };
    Ok(Program { progs: c.progs, regs: c.regs, groups: parsed.groups, first, required })
}

/// A literal character that every match of `n` has (the last one of a sequence; PCRE2's "required code unit").
// limit-ok: the tree is at most TREE_DEPTH_LIMIT deep (checked in parse), so is this recursion.
fn required(n: &Node) -> Option<(char, bool)> {
    match n {
        Node::Lit { c, ci } => Some((*c, *ci)),
        Node::Group { node, .. } | Node::Atomic(node) => required(node),
        Node::Repeat { node, min, .. } if *min >= 1 => required(node),
        Node::Concat(v) => v.iter().rev().find_map(required),
        Node::Alt { alts, .. } => {
            let first = required(&alts[0])?;
            alts[1..].iter().all(|a| required(a) == Some(first)).then_some(first)
        }
        _ => None,
    }
}

/// Whether `n` has an `(*ACCEPT)`, which ends a match before the rest of the pattern (no character is then required).
// limit-ok: the tree is at most TREE_DEPTH_LIMIT deep (checked in parse), so is this recursion.
fn has_accept(n: &Node) -> bool {
    match n {
        Node::Verb(Verb::Accept) => true,
        Node::Group { node, .. } | Node::Atomic(node) | Node::Repeat { node, .. } | Node::Ahead { node, .. } => has_accept(node),
        Node::Concat(v) | Node::Alt { alts: v, .. } => v.iter().any(has_accept),
        Node::Behind { alts, .. } => alts.iter().any(|(_, a)| has_accept(a)),
        Node::Cond { cond, yes, no } => matches!(cond, Condition::Assert(a) if has_accept(a)) || has_accept(yes) || no.as_ref().is_some_and(|n| has_accept(n)),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The machine.

enum VerbBt {
    Prune,
    Skip(usize),
    SkipName(Rc<str>),
    Commit,
    Then(Option<usize>),
}

enum Bt {
    Resume { pc: usize, pos: usize, alt: Option<usize> },
    Slot(usize, Option<usize>),
    Reg(usize, usize),
    Barrier(usize),
    Mark,
    Verb(VerbBt),
}

#[derive(Debug)]
enum Outcome {
    Match { end: usize, accepted: bool },
    Fail,
    Prune,
    Skip(usize),
    Commit,
}

#[derive(Clone)]
struct State {
    slots: Vec<Option<usize>>,
    regs: Vec<usize>,
    marks: Vec<(Rc<str>, usize)>,
}

enum Back {
    Resume(usize, usize),
    Done(Outcome),
}

struct Vm<'a> {
    program: &'a Program,
    text: &'a str,
    /// The backtracking points of the attempt at this start (PCRE2's match limit).
    points: u64,
    /// The instructions of the whole search (the guard of time).
    work: u64,
    depth: usize,
    /// The calls of groups in progress: a group called again where it was called, without moving, fails (PCRE2 10.30's rule: a
    /// recursion that would loop for ever is a no match, not an error).
    calls: Vec<(usize, usize)>,
    search_start: usize,
    reject_empty_at: Option<usize>,
}

impl<'a> Vm<'a> {
    fn next(&self, pos: usize) -> Option<(char, usize)> {
        self.text[pos..].chars().next().map(|c| (c, pos + c.len_utf8()))
    }

    fn prev(&self, pos: usize) -> Option<char> {
        self.text[..pos].chars().next_back()
    }

    fn back(&self, pos: usize, chars: usize) -> Option<usize> {
        if chars == 0 {
            return Some(pos);
        }
        self.text[..pos].char_indices().rev().nth(chars - 1).map(|(i, _)| i)
    }

    fn look(&self, l: Look, pos: usize) -> bool {
        let len = self.text.len();
        match l {
            Look::TextStart => pos == 0,
            // Line breaks are CR, LF and CR LF (PCRE2's NEWLINE_ANYCRLF: Excel takes `a$` in `a` CR and in `a` CR LF, not before
            // U+0085, U+000B or U+2028; measured). `^` of a multiline pattern also matches after a line break that ends the text (Excel).
            Look::LineStart => pos == 0 || self.prev(pos) == Some('\n') || (self.prev(pos) == Some('\r') && !self.text[pos..].starts_with('\n')),
            Look::TextEnd => pos == len,
            Look::TextEndNl => pos == len || matches!(&self.text[pos..], "\n" | "\r" | "\r\n"),
            Look::LineEnd => pos == len || self.text[pos..].starts_with(['\n', '\r']),
            Look::WordBoundary | Look::NotWordBoundary => {
                let a = self.prev(pos).is_some_and(is_word);
                let b = self.next(pos).is_some_and(|(c, _)| is_word(c));
                (a != b) == (l == Look::WordBoundary)
            }
            Look::SearchStart => pos == self.search_start,
        }
    }

    /// Whether `sub` is at `pos` (a back reference): the position after it.
    fn same_text(&self, sub: &str, pos: usize, ci: bool) -> Option<usize> {
        if !ci {
            return self.text[pos..].starts_with(sub).then(|| pos + sub.len());
        }
        let mut p = pos;
        for c in sub.chars() {
            let (d, n) = self.next(p)?;
            if fold(c) != fold(d) {
                return None;
            }
            p = n;
        }
        Some(p)
    }

    fn nested(&mut self, prog: usize, pos: usize, st: &mut State, recursion: Option<usize>) -> R<Outcome> {
        if self.depth >= DEPTH_LIMIT {
            return Err(Error::Limit);
        }
        self.depth += 1;
        let r = self.run(prog, pos, st, recursion);
        self.depth -= 1;
        r
    }

    /// Changes of the slots made by an inner run, logged so that backtracking undoes them.
    fn adopt(stack: &mut Vec<Bt>, st: &mut State, inner: Vec<Option<usize>>) {
        for (i, v) in inner.into_iter().enumerate() {
            if st.slots[i] != v {
                stack.push(Bt::Slot(i, st.slots[i]));
                st.slots[i] = v;
            }
        }
    }

    /// An assertion (lookahead, lookbehind): whether it holds, and the slots its match set.
    fn assertion(&mut self, inst: &Inst, pos: usize, st: &State, recursion: Option<usize>) -> R<(bool, Option<Vec<Option<usize>>>)> {
        match inst {
            Inst::Sub { prog, kind } => {
                let mut inner = st.clone();
                let matched = matches!(self.nested(*prog, pos, &mut inner, recursion)?, Outcome::Match { .. });
                Ok(match kind {
                    SubKind::NotAhead => (!matched, None),
                    _ => (matched, matched.then_some(inner.slots)),
                })
            }
            Inst::Behind { alts, negate } => {
                for (len, prog) in alts {
                    if let Some(start) = self.back(pos, *len) {
                        let mut inner = st.clone();
                        if let Outcome::Match { .. } = self.nested(*prog, start, &mut inner, recursion)? {
                            return Ok(if *negate { (false, None) } else { (true, Some(inner.slots)) });
                        }
                    }
                }
                Ok((*negate, None))
            }
            _ => unreachable!(),
        }
    }

    fn backtrack(stack: &mut Vec<Bt>, st: &mut State) -> Back {
        loop {
            match stack.pop() {
                None => return Back::Done(Outcome::Fail),
                Some(Bt::Resume { pc, pos, .. }) => return Back::Resume(pc, pos),
                Some(Bt::Slot(i, old)) => st.slots[i] = old,
                Some(Bt::Reg(i, old)) => st.regs[i] = old,
                Some(Bt::Barrier(_)) => {}
                Some(Bt::Mark) => {
                    st.marks.pop();
                }
                Some(Bt::Verb(v)) => match v {
                    VerbBt::Prune | VerbBt::Then(None) => return Back::Done(Outcome::Prune),
                    VerbBt::Skip(p) => return Back::Done(Outcome::Skip(p)),
                    VerbBt::Commit => return Back::Done(Outcome::Commit),
                    VerbBt::SkipName(name) => {
                        if let Some(&(_, p)) = st.marks.iter().rev().find(|(m, _)| *m == name) {
                            return Back::Done(Outcome::Skip(p));
                        }
                    }
                    VerbBt::Then(Some(a)) => loop {
                        match stack.pop() {
                            None => return Back::Done(Outcome::Prune),
                            Some(Bt::Resume { pc, pos, alt }) if alt == Some(a) => return Back::Resume(pc, pos),
                            Some(Bt::Barrier(b)) if b == a => break,
                            Some(Bt::Slot(i, old)) => st.slots[i] = old,
                            Some(Bt::Reg(i, old)) => st.regs[i] = old,
                            Some(Bt::Mark) => {
                                st.marks.pop();
                            }
                            Some(_) => {}
                        }
                    },
                },
            }
        }
    }

    fn run(&mut self, prog: usize, mut pos: usize, st: &mut State, recursion: Option<usize>) -> R<Outcome> {
        let program = self.program;
        let code = &program.progs[prog];
        let mut stack: Vec<Bt> = Vec::new();
        let mut pc = 0;
        loop {
            self.work += 1;
            if self.work > WORK_LIMIT {
                return Err(Error::Limit);
            }
            let ok = match &code[pc] {
                Inst::Char(c) => match self.next(pos) {
                    Some((d, n)) if d == *c => {
                        pos = n;
                        true
                    }
                    _ => false,
                },
                Inst::CharCi(f) => match self.next(pos) {
                    Some((d, n)) if fold(d) == *f => {
                        pos = n;
                        true
                    }
                    _ => false,
                },
                Inst::Any => match self.next(pos) {
                    Some((_, n)) => {
                        pos = n;
                        true
                    }
                    None => false,
                },
                Inst::AnyNoNl => match self.next(pos) {
                    Some((d, n)) if d != '\n' && d != '\r' => {
                        pos = n;
                        true
                    }
                    _ => false,
                },
                Inst::Class(set, ci) => match self.next(pos) {
                    Some((d, n)) if set.matches(d, *ci) => {
                        pos = n;
                        true
                    }
                    _ => false,
                },
                Inst::Look(l) => self.look(*l, pos),
                Inst::Split { first, second, alt } => {
                    self.points += 1;
                    if self.points > MATCH_LIMIT {
                        return Err(Error::Limit);
                    }
                    stack.push(Bt::Resume { pc: *second, pos, alt: *alt });
                    pc = *first;
                    continue;
                }
                Inst::Jmp(t) => {
                    pc = *t;
                    continue;
                }
                Inst::Save(i) => {
                    stack.push(Bt::Slot(*i, st.slots[*i]));
                    st.slots[*i] = Some(pos);
                    true
                }
                Inst::RegSet(r) => {
                    stack.push(Bt::Reg(*r, st.regs[*r]));
                    st.regs[*r] = pos;
                    true
                }
                Inst::RegCheck(r) => st.regs[*r] != pos,
                Inst::AltEnter(a) => {
                    stack.push(Bt::Barrier(*a));
                    true
                }
                Inst::Backref { group, ci } => match (st.slots[2 * group], st.slots[2 * group + 1]) {
                    (Some(s), Some(e)) if s <= e => match self.same_text(&self.text[s..e], pos, *ci) {
                        Some(n) => {
                            pos = n;
                            true
                        }
                        None => false,
                    },
                    _ => false,
                },
                Inst::Sub { prog: p, kind: SubKind::Atomic } => {
                    let mut inner = st.clone();
                    match self.nested(*p, pos, &mut inner, recursion)? {
                        Outcome::Match { end, accepted } => {
                            Self::adopt(&mut stack, st, inner.slots);
                            if accepted {
                                return Ok(Outcome::Match { end, accepted: true });
                            }
                            pos = end;
                            true
                        }
                        Outcome::Fail => false,
                        other => return Ok(other),
                    }
                }
                inst @ (Inst::Sub { .. } | Inst::Behind { .. }) => {
                    let (holds, slots) = self.assertion(inst, pos, st, recursion)?;
                    if let Some(slots) = slots {
                        Self::adopt(&mut stack, st, slots);
                    }
                    holds
                }
                Inst::Call { prog: p, group } => {
                    if self.calls.contains(&(*group, pos)) {
                        false
                    } else {
                        let mut inner = st.clone();
                        self.calls.push((*group, pos));
                        let outcome = self.nested(*p, pos, &mut inner, Some(*group));
                        self.calls.pop();
                        match outcome? {
                            Outcome::Match { end, .. } => {
                                pos = end;
                                true
                            }
                            _ => false,
                        }
                    }
                }
                Inst::Cond { test, no } => {
                    let holds = match test {
                        CondTest::Group(g) => st.slots[2 * g + 1].is_some(),
                        CondTest::Recursion(None) => recursion.is_some(),
                        CondTest::Recursion(Some(g)) => recursion == Some(*g),
                        CondTest::Define => false,
                        CondTest::Assert(inst) => {
                            let (holds, slots) = self.assertion(inst, pos, st, recursion)?;
                            if let Some(slots) = slots {
                                Self::adopt(&mut stack, st, slots);
                            }
                            holds
                        }
                    };
                    if !holds {
                        pc = *no;
                        continue;
                    }
                    true
                }
                Inst::Fail => false,
                Inst::Verb(v) => {
                    stack.push(Bt::Verb(match v {
                        VerbInst::Commit => VerbBt::Commit,
                        VerbInst::Prune => VerbBt::Prune,
                        VerbInst::Skip => VerbBt::Skip(pos),
                        VerbInst::SkipName(n) => VerbBt::SkipName(n.clone()),
                        VerbInst::Then(a) => VerbBt::Then(*a),
                    }));
                    true
                }
                Inst::Mark(name) => {
                    st.marks.push((name.clone(), pos));
                    stack.push(Bt::Mark);
                    true
                }
                Inst::Accept { close } => {
                    for g in close {
                        if st.slots[2 * g].is_some() {
                            st.slots[2 * g + 1] = Some(pos);
                        }
                    }
                    return Ok(Outcome::Match { end: pos, accepted: true });
                }
                Inst::Keep => {
                    stack.push(Bt::Slot(0, st.slots[0]));
                    st.slots[0] = Some(pos);
                    true
                }
                Inst::Match => {
                    let empty_at_start = prog == 0 && self.depth == 0 && self.reject_empty_at == Some(pos) && st.slots[0] == Some(pos);
                    if !empty_at_start {
                        return Ok(Outcome::Match { end: pos, accepted: false });
                    }
                    false
                }
            };
            if ok {
                pc += 1;
            } else {
                match Self::backtrack(&mut stack, st) {
                    Back::Resume(p, q) => {
                        pc = p;
                        pos = q;
                    }
                    Back::Done(o) => return Ok(o),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The regular expression.

/// Where the groups of a match are (byte offsets in the text; group 0 is the match, from `\K` when there is one).
#[derive(Clone, Debug)]
pub struct Captures {
    slots: Vec<Option<usize>>,
}

impl Captures {
    /// The start and end of group `i`, when it took part in the match.
    pub fn get(&self, i: usize) -> Option<(usize, usize)> {
        match (self.slots.get(2 * i)?, self.slots.get(2 * i + 1)?) {
            (Some(s), Some(e)) => Some(((*s).min(*e), *e)),
            _ => None,
        }
    }
}

/// A pattern of a formula, ready to search texts.
pub struct Regex {
    program: Program,
    groups: usize,
    names: Vec<(String, usize)>,
}

impl Regex {
    /// Reads `pattern` as PCRE2 does (`case_insensitive`: PCRE2_CASELESS).
    pub fn new(pattern: &str, case_insensitive: bool) -> R<Regex> {
        let parsed = parse(pattern, case_insensitive)?;
        let program = compile(&parsed)?;
        Ok(Regex { program, groups: parsed.groups, names: parsed.names })
    }

    /// The capture groups (not counting the whole match).
    pub fn groups(&self) -> usize {
        self.groups
    }

    /// The first match from `start` (`not_empty_at_start`: an empty match at `start` does not count; `anchored`: only at `start`).
    fn find_at(&self, text: &str, start: usize, not_empty_at_start: bool, anchored: bool) -> R<Option<Captures>> {
        let program = &self.program;
        if let Some((c, ci)) = program.required {
            let found = if ci { text[start..].chars().any(|d| fold(d) == fold(c)) } else { text[start..].contains(c) };
            if !found {
                return Ok(None);
            }
        }
        let mut vm = Vm { program, text, points: 0, work: 0, depth: 0, calls: Vec::new(), search_start: start, reject_empty_at: not_empty_at_start.then_some(start) };
        let mut p = start;
        loop {
            if let (Some(c), false) = (program.first, anchored) {
                match text[p..].find(c) {
                    Some(k) => p += k,
                    None => return Ok(None),
                }
            }
            let mut st = State { slots: vec![None; 2 * (program.groups + 1)], regs: vec![0; program.regs], marks: Vec::new() };
            st.slots[0] = Some(p);
            vm.points = 0;
            match vm.run(0, p, &mut st, None)? {
                Outcome::Match { end, .. } => {
                    st.slots[1] = Some(end);
                    return Ok(Some(Captures { slots: st.slots }));
                }
                Outcome::Commit => return Ok(None),
                Outcome::Skip(q) if q > p && !anchored => p = q,
                _ => {
                    if anchored {
                        return Ok(None);
                    }
                    match text[p..].chars().next() {
                        Some(c) => p += c.len_utf8(),
                        None => return Ok(None),
                    }
                }
            }
        }
    }

    /// The first match.
    pub fn first(&self, text: &str) -> R<Option<Captures>> {
        self.find_at(text, 0, false, false)
    }

    /// Whether the pattern is anywhere in `text`.
    pub fn is_match(&self, text: &str) -> R<bool> {
        Ok(self.first(text)?.is_some())
    }

    /// Every match, left to right, as PCRE2's global search finds them (after an empty match, a match that is not empty at the same
    /// place is tried first, then the search goes on one character further).
    pub fn all(&self, text: &str) -> R<Vec<Captures>> {
        let mut out = Vec::new();
        let mut pos = 0;
        let mut last_empty = false;
        while pos <= text.len() && out.len() < MATCH_COUNT_LIMIT {
            let found = if last_empty {
                match self.find_at(text, pos, true, true)? {
                    Some(c) => Some(c),
                    None => match text[pos..].chars().next() {
                        Some(c) => {
                            pos += c.len_utf8();
                            self.find_at(text, pos, false, false)?
                        }
                        None => None,
                    },
                }
            } else {
                self.find_at(text, pos, false, false)?
            };
            let Some(caps) = found else { break };
            let (s, e) = caps.get(0).unwrap();
            last_empty = s == e;
            pos = e;
            out.push(caps);
        }
        Ok(out)
    }

    /// The text `replacement` stands for at a match: `$n`, `${n}`, `${name}`, `$name` are groups (one that did not take part is empty),
    /// `$$` is `$`.
    pub fn expand(&self, caps: &Captures, text: &str, replacement: &str, out: &mut String) {
        let r: Vec<char> = replacement.chars().collect();
        let mut i = 0;
        let group = |out: &mut String, g: Option<usize>| {
            if let Some((s, e)) = g.and_then(|g| caps.get(g)) {
                out.push_str(&text[s..e]);
            }
        };
        while i < r.len() {
            if r[i] != '$' || i + 1 == r.len() {
                out.push(r[i]);
                i += 1;
                continue;
            }
            let c = r[i + 1];
            if c == '$' {
                out.push('$');
                i += 2;
            } else if c.is_ascii_digit() {
                let mut j = i + 1;
                while j < r.len() && r[j].is_ascii_digit() {
                    j += 1;
                }
                let n: usize = r[i + 1..j].iter().collect::<String>().parse().unwrap_or(usize::MAX);
                group(out, Some(n));
                i = j;
            } else if c == '{' {
                match r[i + 2..].iter().position(|&d| d == '}') {
                    Some(k) => {
                        let inner: String = r[i + 2..i + 2 + k].iter().collect();
                        group(out, self.group_index(&inner));
                        i += 3 + k;
                    }
                    None => {
                        out.push('$');
                        i += 1;
                    }
                }
            } else if c.is_alphabetic() || c == '_' {
                let mut j = i + 1;
                while j < r.len() && (r[j].is_alphanumeric() || r[j] == '_') {
                    j += 1;
                }
                let name: String = r[i + 1..j].iter().collect();
                group(out, self.group_index(&name));
                i = j;
            } else {
                out.push('$');
                i += 1;
            }
        }
    }

    fn group_index(&self, name: &str) -> Option<usize> {
        if let Ok(n) = name.parse::<usize>() {
            return Some(n);
        }
        self.names.iter().find(|(m, _)| m == name).map(|(_, i)| *i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pattern near the deepest the parser takes (249 parentheses, three per level with an alternation, a sequence, a repeat and a condition) stays under
    /// TREE_DEPTH_LIMIT, so the check of the tree's depth refuses no pattern PCRE2 takes; one parenthesis more is refused by the parser.
    #[test]
    fn tree_depth_limit_takes_the_deepest_pattern() {
        let mut p = String::new();
        for _ in 0..DEPTH_LIMIT / 3 {
            p.push_str("(?(?=a)(?:b|(");
        }
        p.push('a');
        for _ in 0..DEPTH_LIMIT / 3 {
            // (`*`, not `+`: a `+` writes its group out twice, so 83 levels of it would pass SIZE_LIMIT.)
            p.push_str(")*\\R*)|c)");
        }
        let parsed = parse(&p, false).unwrap_or_else(|_| panic!("refused"));
        assert!(tree_depth(&parsed.node) <= TREE_DEPTH_LIMIT);
        assert!(Regex::new(&p, false).is_ok());
        assert!(Regex::new(&format!("({})", "(".repeat(DEPTH_LIMIT) + &")".repeat(DEPTH_LIMIT)), false).is_err());
    }

    fn replace(text: &str, pattern: &str, with: &str) -> R<String> {
        let re = Regex::new(pattern, false)?;
        let mut out = String::new();
        let mut last = 0;
        for c in re.all(text)? {
            let (s, e) = c.get(0).unwrap();
            out.push_str(&text[last..s]);
            re.expand(&c, text, with, &mut out);
            last = e;
        }
        out.push_str(&text[last..]);
        Ok(out)
    }

    #[test]
    fn verbs() {
        assert_eq!(replace("000 PM 0:0 AM PM", r"(?:\d+:|\d+:\d+(?:\.\d+)?) +(AM|A|PM|P)(*SKIP)(*F)| +", "_").unwrap(), "000_PM_0:0 AM_PM");
        assert_eq!(replace("a1 b2 c3", r"b\d(*SKIP)(*F)|\d", "#").unwrap(), "a# b2 c#");
        assert_eq!(replace("a1 b2 c3", r"b\d(*SKIP)(?!)|\d", "#").unwrap(), "a# b2 c#");
        assert_eq!(replace("aaab", r"a+(*PRUNE)b|a", "x").unwrap(), "x");
        assert_eq!(replace("abc abd", r"ab(*COMMIT)d|ab", "X").unwrap(), "abc abd");
        assert_eq!(replace("abc", r"a(*ACCEPT)bc", "X").unwrap(), "Xbc");
        assert_eq!(replace("abd", r"a(*THEN)bc|abd", "X").unwrap(), "X");
        assert!(Regex::new(r"(*FOO)\d", false).is_err());
    }

    #[test]
    fn other_syntax() {
        assert_eq!(replace("price: 100", r"price: \K\d+", "X").unwrap(), "price: X");
        assert_eq!(replace("aaab", r"(?>a+)b", "X").unwrap(), "X");
        assert!(!Regex::new(r"(?>a+)a", false).unwrap().is_match("aaa").unwrap());
        assert!(!Regex::new(r"a++a", false).unwrap().is_match("aaa").unwrap());
        let re = Regex::new(r"\((?:[^()]|(?R))*\)", false).unwrap();
        let c = re.first("x(a(b)c)y").unwrap().unwrap();
        assert_eq!(c.get(0), Some((1, 8)));
        assert_eq!(replace("ab c", r"(a)?(?(1)b|c)", "X").unwrap(), "X X");
        assert_eq!(replace("2026-12-22", r"(?<y>\d{4})-(?<m>\d\d)", "${m}/${y}").unwrap(), "12/2026-22");
        assert_eq!(replace("2026-12-22", r"(\d{4})-(\d\d)", "$2/$1").unwrap(), "12/2026-22");
        assert!(Regex::new(r"(?<=a+)b", false).is_err());
        assert!(Regex::new(r"(?<=\(\s).*?(?=\s\))", false).unwrap().is_match("( (#) )").unwrap());
        assert_eq!(replace("a1 b1 c1", r"(?<=[ab])1", "X").unwrap(), "aX bX c1");
        assert!(Regex::new(r"(?<n>ab)\k<n>", false).unwrap().is_match("abab").unwrap());
        assert!(Regex::new(r"B\d", true).unwrap().is_match("b2").unwrap());
        assert!(!Regex::new(r"B\d", false).unwrap().is_match("b2").unwrap());
    }

    #[test]
    fn empty_matches_and_limits() {
        assert_eq!(replace("baaa", "a*", "-").unwrap(), "-b--");
        assert_eq!(replace("abc", "(?=b)|x", "-").unwrap(), "a-bc");
        // Catastrophic backtracking stops at the match limit (PCRE2: an error)…
        assert_eq!(Regex::new(r"(a+)+(?=$)\1?b", false).unwrap().is_match(&("a".repeat(30) + "b")), Err(Error::Limit));
        // …unless a character every match needs is not in the text (PCRE2's required code unit: no match at once).
        assert_eq!(Regex::new(r"(a+)+(?=$)\1?b", false).unwrap().is_match(&"a".repeat(30)), Ok(false));
        assert_eq!(Regex::new(r"(x+x+)+y", false).unwrap().is_match(&"x".repeat(40)), Ok(false));
        assert_eq!(Regex::new(r"(x+x+)+(*ACCEPT)y", false).unwrap().is_match("xx"), Ok(true));
        // Line breaks: CR, LF and CR LF.
        for (p, t, want) in [("a$", "a\n", true), ("a$", "a\r", true), ("a$", "a\r\n", true), ("a$", "a\u{85}", false), ("a$", "a\n\n", false), ("(?m)^a", "x\ra", true), ("(?m)a$", "a\r\nb", true), ("a.b", "a\rb", false), ("a.", "a\u{2029}", true)] {
            assert_eq!(Regex::new(p, false).unwrap().is_match(t), Ok(want), "{p} {t:?}");
        }
    }
    #[test]
    fn more_syntax() {
        let m = |p: &str, t: &str| Regex::new(p, false).unwrap().is_match(t).unwrap();
        // Verbs with the case ignored, and on texts of other scripts.
        assert_eq!(replace("1:2 PM 3 PM", r"\d+:\d+ +PM(*SKIP)(*F)| +", "_").unwrap(), "1:2 PM_3_PM");
        let re = Regex::new(r"B\d(*SKIP)(*F)|\d", true).unwrap();
        assert_eq!(re.all("A1 b2").unwrap().len(), 1);
        assert_eq!(replace("あいう いい", r"い+(*SKIP)(*F)|う", "x").unwrap(), "あいx いい");
        // Classes, escapes and options.
        assert!(m(r"^[[:alpha:]]+$", "abc") && !m(r"^[[:alpha:]]+$", "ab1"));
        assert!(m(r"(?i)ABC", "xabcx") && m(r"(?i:a)b", "Ab") && !m(r"(?i:a)b", "AB"));
        assert!(m(r"\Qa.b\E", "a.b") && !m(r"\Qa.b\E", "axb"));
        assert!(m(r"(?x) a b # comment", "ab"));
        assert!(m(r"\x{3042}", "あ") && m(r"\p{Hiragana}+(*COMMIT)", "あい"));
        assert!(m(r"a\Rb", "a\r\nb") && m(r"\h", "\u{3000}"));
        assert!(m(r"(a)(?1)", "aa") && m(r"(?<x>a)(?&x)", "aa") && m(r"(?|(a)|(b))\1", "bb"));
        assert!(m(r"(?(DEFINE)(?<d>\d))(?&d)-(?&d)", "1-2"));
        assert!(m(r"^(?(?=a)ab|cd)$", "ab") && m(r"^(?(?=a)ab|cd)$", "cd") && !m(r"^(?(?=a)ab|cd)$", "ad"));
        assert!(m(r"a{2,3}+a", "aaaa") && !m(r"^a{2,3}+a$", "aaa"));
        assert!(m(r"\bfoo\b", "a foo b") && !m(r"\bfoo\b", "afoob"));
        assert!(m(r"a(*MARK:m)b(*SKIP:m)(*F)|b", "ab"));
        assert!(m(r"(*UTF)(*UCP)a", "a"));
        for bad in [r"(", r")", r"[a", r"a{2,1}", r"*a", r"\k<n>", r"(?<n>a)(?<n>b)", r"(?(1)a|b|c)", r"\p{Nope}(?=x)", r"\i"] {
            assert!(Regex::new(bad, false).is_err(), "{bad}");
        }
        // A recursion that does not move is no match (PCRE2 10.30), and one that moves goes on.
        assert_eq!(Regex::new(r"(?R)?a", false).unwrap().is_match("b"), Ok(false));
        assert!(m(r"^(a(?1)?b)$", "aaabbb") && !m(r"^(a(?1)?b)$", "aabbb"));
        // POSIX classes keep their case when the case is ignored; ranges and properties do not.
        let ci = |p: &str, t: &str| Regex::new(p, true).unwrap().is_match(t).unwrap();
        assert!(!ci("[[:lower:]]", "A") && ci("[a-z]", "A") && ci(r"\p{Ll}", "A"));
        // A long text with a simple fancy pattern is quick.
        let long = "ab ".repeat(10000);
        assert_eq!(Regex::new(r"(?<=a)b", false).unwrap().all(&long).unwrap().len(), 10000);
    }
}
