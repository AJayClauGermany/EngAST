//! The JSON of `docs/format.md`.
use crate::document::{features, Document};
use crate::names::Pos;
use crate::tree::{Attributes, Link, Value};
use std::fmt::Write;

/// Version of the JSON format. `docs/format.md` says what may change without raising it.
pub const FORMAT: u32 = 1;

/// What the positions in the JSON count. Pick what the reader's language uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OffsetUnit {
    /// Bytes: Rust, Go, C.
    Utf8,
    /// 16-bit units: JavaScript, Java, C#.
    Utf16,
    /// Code points: Python. The conformance files use these.
    CodePoint,
}

impl OffsetUnit {
    /// The name used in the JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            OffsetUnit::Utf8 => "utf8",
            OffsetUnit::Utf16 => "utf16",
            OffsetUnit::CodePoint => "codepoint",
        }
    }

    fn measure(self, text: &str) -> usize {
        match self {
            OffsetUnit::Utf8 => text.len(),
            OffsetUnit::Utf16 => text.chars().map(char::len_utf16).sum(),
            OffsetUnit::CodePoint => text.chars().count(),
        }
    }
}

struct Writer<'d> {
    doc: &'d Document,
    out: String,
    /// Start and end of each token, in the wanted unit.
    spans: Vec<(usize, usize)>,
}

impl Document {
    /// The whole document as JSON, without line breaks.
    pub fn to_json(&self, unit: OffsetUnit) -> String {
        let (mut spans, mut at, mut from) = (Vec::with_capacity(self.tokens.len()), 0, 0);
        for t in &self.tokens {
            let start = at + unit.measure(&self.text[from..t.start]);
            at = start + unit.measure(&self.text[t.span()]);
            from = t.end;
            spans.push((start, at));
        }
        let length = at + unit.measure(&self.text[from..]);
        let mut w = Writer { doc: self, out: String::with_capacity(self.text.len() * 24 + 200), spans };
        w.document(unit, length);
        w.out
    }
}

impl Writer<'_> {
    fn string(&mut self, s: &str) {
        self.out.push('"');
        for c in s.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c if c < ' ' => self.show(format_args!("\\u{:04x}", c as u32)),
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }

    fn show(&mut self, args: std::fmt::Arguments) {
        self.out.write_fmt(args).expect("writing to a String cannot fail");
    }

    /// `,"name":"value"`. Names need no escaping.
    fn field(&mut self, name: &str, value: &str) {
        self.show(format_args!(",\"{name}\":"));
        self.string(value);
    }

    fn span(&mut self, first: usize, last: usize) {
        let (a, b) = (self.spans[first].0, self.spans[last].1);
        self.show(format_args!(",\"span\":[{a},{b}]"));
    }

    fn list<T>(&mut self, name: &str, items: impl IntoIterator<Item = T>, mut each: impl FnMut(&mut Self, T)) {
        self.show(format_args!(",\"{name}\":["));
        for (n, item) in items.into_iter().enumerate() {
            if n > 0 {
                self.out.push(',');
            }
            each(self, item);
        }
        self.out.push(']');
    }

    fn document(&mut self, unit: OffsetUnit, length: usize) {
        let doc = self.doc;
        self.show(format_args!("{{\"type\":\"Document\",\"format\":{FORMAT}"));
        self.field("offset_unit", unit.as_str());
        self.show(format_args!(",\"span\":[0,{length}]"));
        self.list("children", &doc.roots, |w, &n| w.node(n));
        self.list("tokens", doc.tokens.iter().enumerate(), |w, (i, t)| {
            w.out.push_str("{\"text\":");
            w.string(&doc.text[t.span()]);
            w.span(i, i);
            w.field("pos", t.pos().as_str());
            w.field("lemma", t.lemma());
            for (name, value) in features(t.form()) {
                w.field(name, value);
            }
            w.field("rule", t.rule);
            w.out.push('}');
        });
        let number = |w: &mut Self, n: &usize| w.show(format_args!("{n}"));
        self.list("marks", &doc.marks, |w, m| {
            w.show(format_args!("{{\"kind\":\"{}\"", m.kind));
            w.list("tokens", &m.tokens, number);
            if !m.replaced_by.is_empty() {
                w.list("replaced_by", &m.replaced_by, number);
            }
            w.show(format_args!(",\"certain\":{}", m.certain));
            w.field("rule", m.rule);
            w.out.push('}');
        });
        self.list("issues", doc.issues(), |w, x| {
            w.show(format_args!("{{\"code\":\"{}\"", x.code()));
            w.span(x.tokens.0, x.tokens.1);
            w.field("message", x.message());
            w.out.push('}');
        });
        self.out.push('}');
    }

    fn node(&mut self, n: usize) {
        let data = &self.doc.arena.0[n];
        self.show(format_args!("{{\"type\":\"{}\"", data.kind));
        if let Some(role) = data.role {
            self.field("role", role.as_str());
        }
        let (first, last) = self.doc.arena.ends(n);
        self.span(first, last);
        self.attributes(&data.attrs);
        self.list("children", &data.children, |w, c| match *c {
            Link::Node(n) => w.node(n),
            Link::Token(t, role) => {
                let tok = &w.doc.tokens[t];
                let kind = if tok.pos() == Pos::Punct { "Punct" } else { "Word" };
                w.show(format_args!("{{\"type\":\"{kind}\""));
                if let Some(role) = role {
                    w.field("role", role.as_str());
                }
                w.show(format_args!(",\"token\":{t}"));
                w.field("text", &w.doc.text[tok.span()]);
                w.out.push('}');
            }
        });
        self.out.push('}');
    }

    fn attributes(&mut self, attrs: &Attributes) {
        for (name, value) in attrs.iter() {
            match value {
                Value::Text(s) => self.field(name, s),
                other => self.show(format_args!(",\"{name}\":{other}")),
            }
        }
    }
}
