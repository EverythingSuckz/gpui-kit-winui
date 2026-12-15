//! Colouring for the "Source code" panes, after the Visual Studio palettes
//! WinUI Gallery's ColorCode formatter uses.

use std::ops::Range;

use gpui_kit::{Hsla, rgb};

#[derive(Clone, Copy)]
enum Kind {
    Delimiter,
    Name,
    Attribute,
    Value,
    Comment,
    Keyword,
    Str,
    Number,
}

fn colour(kind: Kind, dark: bool) -> Hsla {
    let hex = match (kind, dark) {
        (Kind::Delimiter, true) => 0x808080,
        (Kind::Name, true) => 0x569cd6,
        (Kind::Attribute, true) => 0x92caf4,
        (Kind::Value, true) | (Kind::Str, true) => 0xd69d85,
        (Kind::Comment, true) => 0x57a64a,
        (Kind::Keyword, true) => 0x569cd6,
        (Kind::Number, true) => 0xb5cea8,
        (Kind::Delimiter, false) => 0x0000ff,
        (Kind::Name, false) => 0xa31515,
        (Kind::Attribute, false) => 0xff0000,
        (Kind::Value, false) => 0x0000ff,
        (Kind::Comment, false) => 0x008000,
        (Kind::Keyword, false) => 0x0000ff,
        (Kind::Str, false) => 0xa31515,
        (Kind::Number, false) => 0x000000,
    };
    rgb(hex).into()
}

const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "base", "bool", "break", "case", "catch", "class", "const", "continue",
    "default", "double", "else", "enum", "false", "float", "for", "foreach", "get", "if", "in", "int", "interface",
    "internal", "is", "long", "namespace", "new", "null", "object", "out", "override", "partial", "private",
    "protected", "public", "readonly", "ref", "return", "sealed", "set", "static", "string", "struct", "switch",
    "this", "throw", "true", "try", "typeof", "using", "var", "virtual", "void", "while",
];

fn xaml(code: &str) -> Vec<(Range<usize>, Kind)> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut in_tag) = (0, false);
    let word = |i: usize| {
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b"_:.-".contains(&b[j])) {
            j += 1;
        }
        j
    };
    while i < b.len() {
        if !in_tag {
            if code[i..].starts_with("<!--") {
                let end = code[i..].find("-->").map_or(b.len(), |e| i + e + 3);
                out.push((i..end, Kind::Comment));
                i = end;
            } else if b[i] == b'<' {
                let mut j = i + 1;
                if j < b.len() && (b[j] == b'/' || b[j] == b'?') {
                    j += 1;
                }
                out.push((i..j, Kind::Delimiter));
                let end = word(j);
                out.push((j..end, Kind::Name));
                i = end;
                in_tag = true;
            } else {
                i += b[i].len_utf8_hint();
            }
            continue;
        }
        match b[i] {
            b'>' | b'/' | b'?' => {
                out.push((i..i + 1, Kind::Delimiter));
                in_tag = b[i] != b'>';
                i += 1;
            }
            b'"' | b'\'' => {
                let q = b[i];
                let end = code[i + 1..].find(q as char).map_or(b.len(), |e| i + 1 + e + 1);
                out.push((i..end, Kind::Value));
                i = end;
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let end = word(i);
                out.push((i..end, Kind::Attribute));
                i = end;
            }
            _ => i += b[i].len_utf8_hint(),
        }
    }
    out
}

fn csharp(code: &str) -> Vec<(Range<usize>, Kind)> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if code[i..].starts_with("//") {
            let end = code[i..].find('\n').map_or(b.len(), |e| i + e);
            out.push((i..end, Kind::Comment));
            i = end;
        } else if code[i..].starts_with("/*") {
            let end = code[i..].find("*/").map_or(b.len(), |e| i + e + 2);
            out.push((i..end, Kind::Comment));
            i = end;
        } else if c == b'"' || (c == b'$' && b.get(i + 1) == Some(&b'"')) || c == b'\'' {
            let q = if c == b'$' { b'"' } else { c };
            let mut j = i + if c == b'$' { 2 } else { 1 };
            while j < b.len() && b[j] != q && b[j] != b'\n' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            let end = (j + 1).min(b.len());
            out.push((i..end, Kind::Str));
            i = end;
        } else if c.is_ascii_digit() {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'.') {
                j += 1;
            }
            out.push((i..j, Kind::Number));
            i = j;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            if KEYWORDS.contains(&&code[i..j]) {
                out.push((i..j, Kind::Keyword));
            }
            i = j;
        } else {
            i += c.len_utf8_hint();
        }
    }
    out
}

trait Utf8Hint {
    fn len_utf8_hint(self) -> usize;
}

impl Utf8Hint for u8 {
    fn len_utf8_hint(self) -> usize {
        match self {
            0xf0.. => 4,
            0xe0.. => 3,
            0xc0.. => 2,
            _ => 1,
        }
    }
}

/// A line of code and its coloured runs, as byte ranges into the line.
pub type Line = (String, Vec<(Range<usize>, Hsla)>);

/// The lines of `code`, coloured.
pub fn lines(code: &str, is_csharp: bool, dark: bool) -> Vec<Line> {
    let spans = if is_csharp { csharp(code) } else { xaml(code) };
    let mut out = Vec::new();
    let mut start = 0;
    for line in code.split('\n') {
        let end = start + line.len();
        let runs = spans
            .iter()
            .filter(|(r, _)| r.start < end && r.end > start && r.start < r.end)
            .map(|(r, k)| (r.start.max(start) - start..r.end.min(end) - start, colour(*k, dark)))
            .filter(|(r, _)| r.start < r.end)
            .collect();
        out.push((line.to_string(), runs));
        start = end + 1;
    }
    out
}
