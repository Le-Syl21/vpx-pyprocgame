//! Python 2 source to Python 3 syntax.
//!
//! Only the syntax is handled here: `print x`, `except A, e`, `raise A, b`, `exec x in y`, backquotes, `<>`, `0777`,
//! `10L`, `ur""`, tuple parameters and tabs in the indentation. What behaves differently at run time (divisions, lists
//! returned by `dict.keys()`, bytes used as text...) is the job of `py/py2rt.py`.
//!
//! The text is edited in place, so the line numbers of the tracebacks stay the ones of the original file.

use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Name,
    Number,
    Str,
    Op,
    /// End of a logical line.
    Newline,
}

#[derive(Clone, Copy, Debug)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
    /// Number of open brackets around the token (an opening and its closing bracket have the depth of the outside).
    depth: usize,
}

struct Edit {
    start: usize,
    end: usize,
    text: String,
}

/// Decodes a Python 2 source: UTF-8 when it is valid, else Latin-1.
pub fn decode(source: &[u8]) -> String {
    let source = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    let text = std::str::from_utf8(source).map_or_else(|_| latin1(source), str::to_owned);
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|b| *b as char).collect()
}

/// Python 2 source, as found on the disk, to Python 3.
pub fn convert_bytes(source: &[u8]) -> String {
    let bytes = std::str::from_utf8(source).is_ok();
    convert_with(&decode(source), bytes)
}

/// Converts a source to Python 3 syntax.
pub fn convert(source: &str) -> String {
    convert_with(source, true)
}

/// `utf8`: the source was UTF-8, so a letter with an accent is several bytes in a plain string.
fn convert_with(source: &str, utf8: bool) -> String {
    let mut text = source.to_owned();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    // A tuple inside a tuple parameter needs another turn
    for turn in 0..8 {
        let mut converter = Converter::new(&text);
        converter.turn = turn;
        converter.utf8 = utf8;
        let (next, again) = converter.run();
        text = next;
        if !again {
            break;
        }
    }
    text
}

struct Converter<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    edits: Vec<Edit>,
    names: usize,
    again: bool,
    print_function: bool,
    unicode_literals: bool,
    utf8: bool,
    turn: usize,
    renamed: HashSet<&'static str>,
}

const BLOCKS: [&str; 11] = ["if", "elif", "else", "while", "for", "try", "except", "finally", "with", "class", "def"];
const NEW_KEYWORDS: [&str; 3] = ["async", "await", "nonlocal"];

impl<'a> Converter<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, tokens: vec![], edits: vec![], names: 0, again: false, print_function: false, unicode_literals: false, utf8: true, turn: 0, renamed: NEW_KEYWORDS.into_iter().collect() }
    }

    fn run(mut self) -> (String, bool) {
        self.tokenize();
        if self.turn == 0 {
            self.print_function = self.has_future("print_function");
            self.unicode_literals = self.has_future("unicode_literals");
            self.tokens_alone();
            let mut from = 0;
            for i in 0..self.tokens.len() {
                if self.tokens[i].kind == Kind::Newline {
                    self.logical_line(from, i);
                    from = i + 1;
                }
            }
        }
        self.lambdas();
        let again = self.again;
        (self.apply(), again)
    }

    fn str(&self, i: usize) -> &'a str {
        self.tokens.get(i).map_or("", |t| &self.text[t.start..t.end])
    }
    fn is(&self, i: usize, kind: Kind, text: &str) -> bool {
        self.tokens.get(i).is_some_and(|t| t.kind == kind && &self.text[t.start..t.end] == text)
    }
    fn op(&self, i: usize, text: &str) -> bool {
        self.is(i, Kind::Op, text)
    }
    fn name(&self, i: usize, text: &str) -> bool {
        self.is(i, Kind::Name, text)
    }
    fn edit(&mut self, start: usize, end: usize, text: impl Into<String>) {
        self.edits.push(Edit { start, end, text: text.into() });
    }
    fn insert(&mut self, at: usize, text: impl Into<String>) {
        self.edit(at, at, text);
    }
    fn new_name(&mut self) -> String {
        self.names += 1;
        format!("py2p{}_{}", self.names, self.text.len())
    }

    // ---- Tokens -------------------------------------------------------------------------------------

    fn tokenize(&mut self) {
        let b = self.text.as_bytes();
        let (mut i, mut depth, mut line_start, mut has_token) = (0, 0usize, true, false);
        while i < b.len() {
            if line_start {
                line_start = false;
                // Python 2 counts a tab as "up to the next multiple of 8"
                let (from, mut column, mut tabs) = (i, 0, false);
                while i < b.len() && matches!(b[i], b' ' | b'\t' | 0x0c) {
                    match b[i] {
                        b' ' => column += 1,
                        b'\t' => (column, tabs) = (column / 8 * 8 + 8, true),
                        _ => (column, tabs) = (0, true),
                    }
                    i += 1;
                }
                if tabs {
                    self.edit(from, i, " ".repeat(column));
                }
                continue;
            }
            let c = b[i];
            let next = b.get(i + 1).copied().unwrap_or(0);
            match c {
                b'\n' => {
                    if depth == 0 {
                        if has_token {
                            self.push(Kind::Newline, i, i + 1, 0);
                        }
                        has_token = false;
                        line_start = true;
                    }
                    i += 1;
                }
                b' ' | b'\t' | 0x0c => i += 1,
                b'\\' if next == b'\n' => i += 2,
                b'#' => {
                    while i < b.len() && b[i] != b'\n' {
                        i += 1;
                    }
                }
                _ => {
                    has_token = true;
                    let end = if let Some(end) = string_end(b, i) {
                        self.push(Kind::Str, i, end, depth);
                        end
                    } else if c.is_ascii_digit() || (c == b'.' && next.is_ascii_digit()) {
                        let end = number_end(b, i);
                        self.push(Kind::Number, i, end, depth);
                        end
                    } else if is_name(c) {
                        let end = (i..b.len()).find(|j| !is_name(b[*j]) && !b[*j].is_ascii_digit()).unwrap_or(b.len());
                        self.push(Kind::Name, i, end, depth);
                        end
                    } else {
                        let end = i + op_len(b, i);
                        if matches!(c, b')' | b']' | b'}') {
                            depth = depth.saturating_sub(1);
                        }
                        self.push(Kind::Op, i, end, depth);
                        if matches!(c, b'(' | b'[' | b'{') {
                            depth += 1;
                        }
                        end
                    };
                    i = end;
                }
            }
        }
    }
    fn push(&mut self, kind: Kind, start: usize, end: usize, depth: usize) {
        self.tokens.push(Token { kind, start, end, depth });
    }

    fn has_future(&self, what: &str) -> bool {
        (0..self.tokens.len()).any(|i| self.name(i, "from") && self.name(i + 1, "__future__") && (i..self.tokens.len()).take_while(|j| self.tokens[*j].kind != Kind::Newline).any(|j| self.name(j, what)))
    }

    /// The changes that only depend on one token.
    fn tokens_alone(&mut self) {
        let mut in_backquotes = false;
        for i in 0..self.tokens.len() {
            let t = self.tokens[i];
            let s = self.str(i);
            match t.kind {
                Kind::Op if s == "<>" => self.edit(t.start, t.end, "!="),
                Kind::Op if s == "`" => {
                    self.edit(t.start, t.end, if in_backquotes { "))" } else { "repr((" });
                    in_backquotes = !in_backquotes;
                }
                Kind::Number => {
                    if let Some(n) = number(s) {
                        self.edit(t.start, t.end, n);
                    }
                }
                Kind::Str if s.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("ur")) => self.edit(t.start, t.end, raw_unicode(s)),
                Kind::Str => {
                    if let Some(plain) = plain_string(s, self.unicode_literals, self.utf8) {
                        self.edit(t.start, t.end, plain);
                    }
                }
                Kind::Name if self.renamed.contains(s) => self.insert(t.end, "_"),
                _ => {}
            }
        }
    }

    // ---- Statements ---------------------------------------------------------------------------------

    /// One logical line: tokens from..end, `end` being the newline.
    fn logical_line(&mut self, from: usize, end: usize) {
        let mut at = from;
        if self.tokens[from].kind == Kind::Name && BLOCKS.contains(&self.str(from)) {
            let Some(colon) = self.block_colon(from, end) else { return };
            match self.str(from) {
                "except" => self.except(from, colon, end),
                "def" => self.def(from, colon, end),
                _ => {}
            }
            at = colon + 1;
        }
        while at < end {
            let stop = (at..end).find(|i| self.tokens[*i].depth == 0 && self.op(*i, ";")).unwrap_or(end);
            if at < stop {
                self.simple(at, stop);
            }
            at = stop + 1;
        }
    }

    /// The colon that opens the block, not one of a lambda.
    fn block_colon(&self, from: usize, end: usize) -> Option<usize> {
        let mut lambdas = 0;
        for i in from..end {
            if self.tokens[i].depth != 0 {
                continue;
            }
            if self.name(i, "lambda") {
                lambdas += 1;
            } else if self.op(i, ":") {
                if lambdas == 0 {
                    return Some(i);
                }
                lambdas -= 1;
            }
        }
        None
    }

    fn commas(&self, from: usize, end: usize) -> Vec<usize> {
        (from..end).filter(|i| self.tokens[*i].depth == self.tokens[from].depth && self.op(*i, ",")).collect()
    }

    fn simple(&mut self, from: usize, end: usize) {
        if self.tokens[from].kind != Kind::Name {
            return;
        }
        let first = self.tokens[from];
        let last = self.tokens[end - 1].end;
        match self.str(from) {
            "print" if !self.print_function => self.print(from, end),
            "raise" => {
                let commas = if from + 1 < end { self.commas(from + 1, end) } else { vec![] };
                if let [c] = commas[..]
                    && self.tokens.get(c + 1).is_some_and(|t| t.kind == Kind::Str)
                    && (c + 2 == end || self.op(c + 2, "%"))
                {
                    // raise E, "message" -> raise E("message")
                    self.edit(self.tokens[c].start, self.tokens[c + 1].start, "(");
                    self.insert(last, ")");
                } else if !commas.is_empty() {
                    self.insert(first.end, " py2raise_(");
                    self.insert(last, ")");
                }
            }
            "exec" => {
                if from + 1 == end || self.op(from + 1, "=") {
                    return;
                }
                let gap = (first.end, self.tokens[from + 1].start);
                let within = (from + 1..end).find(|i| self.tokens[*i].depth == 0 && self.name(*i, "in"));
                let whole = within.is_none() && self.op(from + 1, "(") && self.closing(from + 1) == end - 1;
                if whole {
                    return;
                }
                self.edit(gap.0, gap.1, "(");
                if let Some(i) = within {
                    let t = self.tokens[i];
                    self.edit(self.tokens[i - 1].end, t.end, ",");
                }
                self.insert(last, ")");
            }
            _ => {}
        }
    }

    fn closing(&self, open: usize) -> usize {
        (open + 1..self.tokens.len()).find(|i| self.tokens[*i].depth == self.tokens[open].depth && matches!(self.str(*i), ")" | "]" | "}")).unwrap_or(self.tokens.len() - 1)
    }

    fn print(&mut self, from: usize, end: usize) {
        let t = self.tokens[from];
        let last = self.tokens[end - 1];
        if from + 1 == end {
            return self.insert(t.end, "()");
        }
        let trailing = self.op(end - 1, ",");
        if self.op(from + 1, ">>") {
            let to = self.tokens[from + 1];
            let comma = self.commas(from + 1, end).first().copied();
            let last_of_file = comma.unwrap_or(end) - 1;
            let simple = (from + 2..=last_of_file).all(|i| self.tokens[i].kind == Kind::Name || self.op(i, "."));
            if let (Some(c), true) = (comma.filter(|c| c + 1 < end), simple) {
                // print >>f, a -> print(a, file=f)
                let file = &self.text[self.tokens[from + 2].start..self.tokens[last_of_file].end];
                self.edit(t.end, self.tokens[c + 1].start, "(");
                return self.insert(last.end, format!("{}file={file})", if trailing { " end=' ', " } else { ", " }));
            }
            self.edit(t.end, to.end, "(file=");
            match comma {
                Some(c) if c + 1 < end => {
                    let c = self.tokens[c];
                    self.insert(c.end, if trailing { " end=' ', *(" } else { " *(" });
                    self.insert(last.end, if trailing { "))" } else { ",))" });
                }
                _ => self.insert(last.end, ")"),
            }
            return;
        }
        // Not `print (`, that Python would read as a call of the result: print ("%d") % 3
        self.edit(t.end, self.tokens[from + 1].start, "(");
        self.insert(last.end, if trailing { " end=' ')" } else { ")" });
    }

    fn except(&mut self, from: usize, colon: usize, end: usize) {
        if from + 1 >= colon {
            return;
        }
        let Some(comma) = self.commas(from + 1, colon).first().copied() else { return };
        if (from + 1..colon).any(|i| self.tokens[i].depth == 0 && self.name(i, "as")) {
            return;
        }
        let (c, last) = (self.tokens[comma], self.tokens[colon - 1]);
        if comma + 2 == colon && self.tokens[comma + 1].kind == Kind::Name {
            return self.edit(c.start, c.end, " as");
        }
        // except IOError, (number, text):
        let name = self.new_name();
        let target = &self.text[self.tokens[comma + 1].start..last.end];
        let several = self.op(comma + 1, "(") || self.op(comma + 1, "[") || self.commas(comma + 1, colon).len() > 1;
        self.edit(c.start, last.end, format!(" as {name}"));
        let statement = format!("{target} = {name}{}", if several { ".args" } else { "" });
        self.first_in_block(colon, end, &statement);
    }

    fn def(&mut self, from: usize, colon: usize, end: usize) {
        let Some(open) = (from..colon).find(|i| self.op(*i, "(")) else { return };
        let close = self.closing(open);
        let mut statements = vec![];
        for i in open + 1..close {
            if self.tokens[i].depth == self.tokens[open].depth + 1 && self.op(i, "(") && (i == open + 1 || self.op(i - 1, ",")) {
                let name = self.new_name();
                let (start, stop) = (self.tokens[i].start, self.tokens[self.closing(i)].end);
                statements.push(format!("{} = {name}", &self.text[start..stop]));
                self.edit(start, stop, name);
            }
        }
        if !statements.is_empty() {
            self.first_in_block(colon, end, &statements.join("; "));
        }
    }

    /// Adds a statement at the top of the block opened by a colon.
    fn first_in_block(&mut self, colon: usize, end: usize, statement: &str) {
        if colon + 1 < end {
            let at = self.tokens[colon].end;
            return self.insert(at, format!(" {statement};"));
        }
        let Some(first) = self.tokens.get(end + 1).copied() else { return };
        let compound = self.op(end + 1, "@") || BLOCKS.contains(&self.str(end + 1));
        if compound {
            let line = self.text[..first.start].rfind('\n').map_or(0, |i| i + 1);
            let indent = column(&self.text[line..first.start]);
            self.insert(first.start, format!("{statement}\n{}", " ".repeat(indent)));
        } else {
            self.insert(first.start, format!("{statement}; "));
        }
    }

    /// lambda (a, b): x -> lambda p: (lambda a, b: x)(*p)
    fn lambdas(&mut self) {
        let mut done = 0;
        for i in 0..self.tokens.len() {
            if i < done || !self.name(i, "lambda") {
                continue;
            }
            let depth = self.tokens[i].depth;
            let mut nested = 0;
            let Some(colon) = (i + 1..self.tokens.len()).find(|j| {
                if self.tokens[*j].depth != depth {
                    return false;
                }
                if self.name(*j, "lambda") {
                    nested += 1;
                } else if self.op(*j, ":") {
                    if nested == 0 {
                        return true;
                    }
                    nested -= 1;
                }
                false
            }) else {
                continue;
            };
            let tuples: Vec<usize> = (i + 1..colon).filter(|j| self.tokens[*j].depth == depth && self.op(*j, "(") && (*j == i + 1 || self.op(*j - 1, ","))).collect();
            if tuples.is_empty() {
                continue;
            }
            let mut lambdas = 0;
            let stop = (colon + 1..self.tokens.len())
                .find(|j| {
                    let t = self.tokens[*j];
                    if t.kind == Kind::Newline {
                        return true;
                    }
                    if t.depth > depth {
                        return false;
                    }
                    match self.str(*j) {
                        "lambda" => lambdas += 1,
                        ":" if lambdas > 0 => lambdas -= 1,
                        "," if lambdas > 0 => {}
                        "," | ":" | ";" | "=" | "for" => return true,
                        _ => {}
                    }
                    t.depth < depth
                })
                .unwrap_or(self.tokens.len() - 1);
            let (mut inner, mut args) = (vec![], vec![]);
            for j in tuples {
                let (start, end) = (self.tokens[j].start, self.tokens[self.closing(j)].end);
                let name = self.new_name();
                let content = self.text[start + 1..end - 1].trim().trim_end_matches(',');
                self.again |= content.contains('(');
                inner.push(content.to_owned());
                args.push(format!("*{name}"));
                self.edit(start, end, name);
            }
            self.insert(self.tokens[colon].end, format!(" (lambda {}:", inner.join(", ")));
            self.insert(self.tokens[stop - 1].end, format!(")({})", args.join(", ")));
            // One lambda with tuples inside another one: the next turn sees it
            self.again |= (colon + 1..stop).any(|j| self.name(j, "lambda"));
            done = stop;
        }
    }

    fn apply(mut self) -> String {
        self.edits.sort_by_key(|e| (e.start, e.end));
        let mut out = String::with_capacity(self.text.len() + self.text.len() / 16);
        let mut at = 0;
        for e in &self.edits {
            if e.start < at {
                continue; // Inside a text already replaced
            }
            out.push_str(&self.text[at..e.start]);
            out.push_str(&e.text);
            at = e.end;
        }
        out.push_str(&self.text[at..]);
        out
    }
}

fn is_name(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn column(indent: &str) -> usize {
    indent.bytes().fold(0, |c, b| if b == b'\t' { c / 8 * 8 + 8 } else { c + 1 })
}

/// End of the string that starts here, prefix included.
fn string_end(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    while i < start + 2 && b.get(i).is_some_and(|c| matches!(c.to_ascii_lowercase(), b'u' | b'b' | b'r')) {
        i += 1;
    }
    let quote = *b.get(i)?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    let triple = b.get(i + 1) == Some(&quote) && b.get(i + 2) == Some(&quote);
    i += if triple { 3 } else { 1 };
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'\n' if !triple => return Some(i),
            c if c == quote => {
                if !triple {
                    return Some(i + 1);
                }
                if b.get(i + 1) == Some(&quote) && b.get(i + 2) == Some(&quote) {
                    return Some(i + 3);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Some(b.len())
}

fn number_end(b: &[u8], start: usize) -> usize {
    let at = |i: usize| b.get(i).map_or(0, |c| c.to_ascii_lowercase());
    let digits = |mut i: usize, hex: bool| {
        while at(i).is_ascii_digit() || (hex && at(i).is_ascii_hexdigit()) {
            i += 1;
        }
        i
    };
    let mut i;
    if at(start) == b'0' && matches!(at(start + 1), b'x' | b'b' | b'o') {
        i = digits(start + 2, at(start + 1) == b'x');
    } else {
        i = digits(start, false);
        if at(i) == b'.' {
            i = digits(i + 1, false);
        }
        if at(i) == b'e' && (at(i + 1).is_ascii_digit() || (matches!(at(i + 1), b'+' | b'-') && at(i + 2).is_ascii_digit())) {
            i = digits(i + 2, false);
        }
    }
    if matches!(at(i), b'l' | b'j') { i + 1 } else { i }
}

fn op_len(b: &[u8], i: usize) -> usize {
    let s = &b[i..b.len().min(i + 3)];
    if [&b"**="[..], b"//=", b">>=", b"<<="].contains(&s) {
        return 3;
    }
    let two = &s[..s.len().min(2)];
    if [&b"<>"[..], b"!=", b"==", b"<=", b">=", b"+=", b"-=", b"*=", b"/=", b"%=", b"&=", b"|=", b"^=", b"**", b"//", b"<<", b">>", b"->"].contains(&two) { 2 } else { 1 }
}

/// 0777 -> 0o777, 10L -> 10
fn number(s: &str) -> Option<String> {
    let n = s.trim_end_matches(['l', 'L']);
    let octal = n.len() > 1 && n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit());
    if octal {
        let digits = n.trim_start_matches('0');
        return Some(if digits.is_empty() { "0".into() } else { format!("0o{digits}") });
    }
    // Python 3 refuses "00.5" as little as Python 2: only integers are concerned
    (n.len() != s.len()).then(|| n.to_owned())
}

/// A string without `u` holds bytes: no \u20ac in it, a letter with an accent is its UTF-8 bytes, and `b` means nothing.
fn plain_string(s: &str, unicode_literals: bool, utf8: bool) -> Option<String> {
    let quote = s.find(['"', '\''])?;
    let prefix = s[..quote].to_ascii_lowercase();
    if prefix.contains('u') || (unicode_literals && !prefix.contains('b')) {
        return None;
    }
    let raw = prefix.contains('r');
    let mut out = String::from(if raw { "r" } else { "" });
    let mut changed = prefix.contains('b');
    let mut chars = s[quote..].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !raw => {
                let next = chars.next().unwrap_or('\\');
                if matches!(next, 'u' | 'U' | 'N') {
                    out.push('\\');
                    changed = true;
                }
                out.push('\\');
                push_bytes(&mut out, next, utf8, &mut changed);
            }
            c => push_bytes(&mut out, c, utf8, &mut changed),
        }
    }
    changed.then_some(out)
}

fn push_bytes(out: &mut String, c: char, utf8: bool, changed: &mut bool) {
    if c.is_ascii() || !utf8 {
        return out.push(c);
    }
    *changed = true;
    out.push_str(&latin1(c.encode_utf8(&mut [0; 4]).as_bytes()));
}

/// ur"\d\u20ac" -> u"\\d\u20ac"
fn raw_unicode(s: &str) -> String {
    let mut out = String::from("u");
    let mut chars = s[2..].chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '\\' && !matches!(chars.peek(), Some('u' | 'U')) {
            out.push('\\');
            if let Some(quote @ ('"' | '\'')) = chars.peek().copied() {
                // \" stays a backslash and a quote
                out.push('\\');
                out.push(quote);
                chars.next();
            } else if chars.peek() == Some(&'\\') {
                chars.next();
                out.push_str("\\\\");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::convert;

    #[track_caller]
    fn check(from: &str, to: &str) {
        assert_eq!(convert(&format!("{from}\n")), format!("{to}\n"));
    }

    #[test]
    fn print() {
        check("print", "print()");
        check("print 'a', b", "print('a', b)");
        check("print 'a',", "print('a', end=' ')");
        check("print ('%d') % 3", "print(('%d') % 3)");
        check("print >>f, a, b", "print(a, b, file=f)");
        check("print >>f, a,", "print(a, end=' ', file=f)");
        check("print >>self.log, a % (b, c)", "print(a % (b, c), file=self.log)");
        check("print >>open(n), a, b", "print(file=open(n), *( a, b,))");
        check("print >>f", "print(file=f)");
        check("if a: print 1; print 2", "if a: print(1); print(2)");
        check("x = {'print': 1}", "x = {'print': 1}");
        check("from __future__ import print_function\nprint(1)", "from __future__ import print_function\nprint(1)");
    }

    #[test]
    fn exceptions() {
        check("try: a\nexcept E, e: b", "try: a\nexcept E as e: b");
        check("except (A, B), e: pass", "except (A, B) as e: pass");
        check("except (A, B): pass", "except (A, B): pass");
        check("raise E, 'x'", "raise E('x')");
        check("raise E, 'x %d' % (1, 2)", "raise E('x %d' % (1, 2))");
        check("raise E, value", "raise py2raise_( E, value)");
        check("raise E, 'x', t", "raise py2raise_( E, 'x', t)");
        check("raise E('a', 1)", "raise E('a', 1)");
        check("raise", "raise");
    }

    #[test]
    fn exec() {
        check("exec a in b, c", "exec(a, b, c)");
        check("exec(a, b)", "exec(a, b)");
        check("exec 'x=1'", "exec('x=1')");
    }

    #[test]
    fn small_things() {
        check("a = 0777 + 10L + 0xffL + 0 + 00 + 1.5 + 1e5", "a = 0o777 + 10 + 0xff + 0 + 0 + 1.5 + 1e5");
        check("a = `b` <> c", "a = repr((b)) != c");
        check("if a:\n\tb\n        c", "if a:\n        b\n        c");
        check("a = '''\n\tx'''", "a = '''\n\tx'''");
        check("f(async=1)", "f(async_=1)");
    }

    #[test]
    fn strings() {
        check("a = b'x' + br'\\d' + '\\u20ac' + u'\\u20ac' + r'\\u'", "a = 'x' + r'\\d' + '\\\\u20ac' + u'\\u20ac' + r'\\u'");
        check("a = 'é' + u'é'", "a = 'Ã©' + u'é'");
        assert_eq!(super::convert_bytes(b"a = '\xe9'"), "a = 'é'\n");
        check("a = ur'\\d€'", "a = u'\\\\d€'");
        check("a = 'x' '€", "a = 'x' 'â\u{82}¬");
        let c = convert("f(lambda (a, (b, c)): '\\u1')\n");
        assert_eq!(c.matches("\\\\u1").count(), 1, "{c}");
    }

    #[test]
    fn tuples() {
        let c = convert("def f(a, (b, c)):\n\treturn b\n");
        assert!(c.contains("(b, c) = py2p"), "{c}");
        let c = convert("print >>f, map(lambda (a, (b, c)): a, l)\nprint 1\n");
        assert!(c.starts_with("print(map(") && c.ends_with(", file=f)\nprint(1)\n"), "{c}");
        let c = convert("x = sorted(d, key=lambda (k, v): (v, k), reverse=True)\n");
        assert!(c.contains("(lambda k, v: (v, k))(*py2p") && c.ends_with(", reverse=True)\n"), "{c}");
    }
}
