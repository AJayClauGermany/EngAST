//! Tokens, and the lossless tokenizer that makes them.
use crate::data::Words;
use crate::names::{Form, Pos};
use std::borrow::Cow;
use std::ops::Range;

/// One class a word could have, with its dictionary form.
#[derive(Clone, Debug)]
pub(crate) struct Reading {
    pub pos: Pos,
    pub lemma: Cow<'static, str>,
    pub form: Form,
}

/// How the tokenizer saw a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Word,
    Number,
    Punct,
    Symbol,
    Url,
}

/// A word or punctuation mark of the text.
#[derive(Clone, Debug)]
pub struct Token {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: Kind,
    /// Lower case, with straight apostrophes.
    pub(crate) norm: Box<str>,
    /// The first one counts.
    pub(crate) readings: Vec<Reading>,
    pub(crate) rule: &'static str,
    pub(crate) known: bool,
    pub(crate) mark: Option<usize>,
}

impl Token {
    /// Where the token is in the text, in bytes.
    pub fn span(&self) -> Range<usize> {
        self.start..self.end
    }

    /// Word class.
    pub fn pos(&self) -> Pos {
        self.readings[0].pos
    }

    /// Dictionary form.
    pub fn lemma(&self) -> &str {
        &self.readings[0].lemma
    }

    /// Word form: number of a noun, tense of a verb, degree of an adjective.
    pub fn form(&self) -> Form {
        self.readings[0].form
    }

    /// The rule or word list that settled the word class. For people, not for code to branch on.
    pub fn rule(&self) -> &'static str {
        self.rule
    }

    /// False if the word is in no list and its class is a guess.
    pub fn is_known(&self) -> bool {
        self.known
    }

    /// Index into [`Document::marks`](crate::Document::marks), if a mark covers this token.
    pub fn mark(&self) -> Option<usize> {
        self.mark
    }
}

pub(crate) fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_apostrophe(c: char) -> bool {
    c == '\'' || c == '’'
}

/// Byte offset where the run of matching characters from `at` ends.
fn run(text: &str, at: usize, test: impl Fn(char) -> bool) -> usize {
    text[at..].find(|c| !test(c)).map_or(text.len(), |n| at + n)
}

fn first(text: &str, at: usize) -> Option<char> {
    text[at..].chars().next()
}

fn starts_with_ignoring_case(text: &str, prefix: &str) -> bool {
    text.as_bytes().get(..prefix.len()).is_some_and(|b| b.eq_ignore_ascii_case(prefix.as_bytes()))
}

struct Scanner<'a> {
    text: &'a str,
    /// No e-mail address starts before this offset.
    no_email: usize,
}

impl Scanner<'_> {
    /// The token that starts at `at`, which is not a space.
    fn next(&mut self, at: usize) -> (usize, Kind, bool) {
        let c = first(self.text, at).expect("inside the text");
        if let Some(end) = self.url(at, c).or_else(|| self.email(at, c)) {
            return (end, Kind::Url, false);
        }
        if let Some(end) = self.number(at, c) {
            return (end, Kind::Number, false);
        }
        if let Some(end) = self.letters_with_stops(at, c) {
            return (end, Kind::Word, true);
        }
        if let Some(end) = self.word(at, c) {
            return (end, Kind::Word, false);
        }
        if is_apostrophe(c) {
            let from = at + c.len_utf8();
            let end = run(self.text, from, is_word);
            if ["s", "m", "re", "ve", "ll", "d", "em", "cause", "til"]
                .iter()
                .any(|w| self.text[from..end].eq_ignore_ascii_case(w))
            {
                return (end, Kind::Word, false);
            }
        }
        let end = match c {
            '.' | '-' if first(self.text, at + 1) == Some(c) => run(self.text, at, |x| x == c),
            '!' | '?' => run(self.text, at, |x| x == '!' || x == '?'),
            '_' => run(self.text, at, |x| x == '_'),
            _ => at + c.len_utf8(),
        };
        let symbol = c == '_' || end == at + c.len_utf8() && "$%&*+=#@<>/\\^~|§£€".contains(c);
        (end, if symbol { Kind::Symbol } else { Kind::Punct }, false)
    }

    fn url(&self, at: usize, c: char) -> Option<usize> {
        if !matches!(c, 'h' | 'H' | 'w' | 'W') {
            return None;
        }
        let prefix =
            ["https://", "http://", "www."].into_iter().find(|p| starts_with_ignoring_case(&self.text[at..], p))?;
        let from = at + prefix.len();
        let end = run(self.text, from, |c| !is_space(c) && !"<>\"".contains(c));
        let kept = self.text[from..end].trim_end_matches(|c| ".,;:!?)]'".contains(c)).len();
        (kept > 0).then_some(from + kept)
    }

    fn email(&mut self, at: usize, c: char) -> Option<usize> {
        let local = |c| is_word(c) || ".+-".contains(c);
        if at < self.no_email || !local(c) {
            return None;
        }
        let host = |c| is_word(c) || c == '-';
        let sign = run(self.text, at, local);
        let found = (first(self.text, sign) == Some('@')).then(|| {
            let mut end = run(self.text, sign + 1, host);
            let mut dots = 0;
            while end > sign + 1 && first(self.text, end) == Some('.') {
                let next = run(self.text, end + 1, host);
                if next == end + 1 {
                    break;
                }
                (end, dots) = (next, dots + 1);
            }
            (dots > 0).then_some(end)
        });
        if let Some(Some(end)) = found {
            return Some(end);
        }
        self.no_email = sign;
        None
    }

    fn number(&self, at: usize, c: char) -> Option<usize> {
        let digit = |c: char| c.is_ascii_digit();
        let from = if "$£€".contains(c) { at + c.len_utf8() } else { at };
        let mut end = run(self.text, from, digit);
        if end == from {
            return None;
        }
        while first(self.text, end).is_some_and(|c| ".,:/".contains(c)) {
            let next = run(self.text, end + 1, digit);
            if next == end + 1 {
                break;
            }
            end = next;
        }
        if first(self.text, end) == Some('%') {
            return Some(end + 1);
        }
        let letters = run(self.text, end, is_word);
        let unit = ["st", "nd", "rd", "th", "s", "am", "pm", "k"]
            .iter()
            .any(|u| self.text[end..letters].eq_ignore_ascii_case(u));
        Some(if unit { letters } else { end })
    }

    /// "U.S.", "e.g.", and "U.S" without the last stop.
    fn letters_with_stops(&self, at: usize, c: char) -> Option<usize> {
        let b = self.text.as_bytes();
        let pair = |n: usize| b.get(n).is_some_and(u8::is_ascii_alphabetic) && b.get(n + 1) == Some(&b'.');
        if !c.is_ascii_alphabetic() || !pair(at) {
            return None;
        }
        let mut end = at + 2;
        while pair(end) {
            end += 2;
        }
        if end > at + 2 {
            return Some(end);
        }
        let last = b.get(end).is_some_and(u8::is_ascii_alphabetic);
        (last && !first(self.text, end + 1).is_some_and(is_word)).then_some(end + 1)
    }

    fn word(&self, at: usize, c: char) -> Option<usize> {
        if !c.is_alphanumeric() {
            return None;
        }
        let mut end = run(self.text, at, char::is_alphanumeric);
        while let Some(c) = first(self.text, end).filter(|&c| c == '-' || c == '_' || is_apostrophe(c)) {
            let from = end + c.len_utf8();
            let next = run(self.text, from, char::is_alphanumeric);
            if next == from {
                break;
            }
            end = next;
        }
        // a word the speaker broke off: "th- the boss"
        let cut_off = first(self.text, end) == Some('-')
            && first(self.text, end + 1).map_or(true, |c| is_space(c) || ",.—–".contains(c));
        Some(if cut_off { end + 1 } else { end })
    }
}

/// Where the contracted ending of `word` begins: "ca|n't", "Kim|'s".
fn contraction(word: &str) -> Option<usize> {
    let quote = word.rfind(is_apostrophe)?;
    let tail = &word[quote + first(word, quote)?.len_utf8()..];
    let at = if tail.eq_ignore_ascii_case("t") {
        let n = quote.checked_sub(1)?;
        word.as_bytes()[n].eq_ignore_ascii_case(&b'n').then_some(n)?
    } else {
        ["s", "m", "re", "ve", "ll", "d"].iter().any(|s| tail.eq_ignore_ascii_case(s)).then_some(quote)?
    };
    (at > 0).then_some(at)
}

/// Split the text into tokens. Every character that is not a space lands in exactly one.
pub(crate) fn tokenize(text: &str, abbreviations: &Words) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(text.len() / 5 + 1);
    let mut add = |start: usize, end: usize, kind| {
        out.push(Token {
            start,
            end,
            kind,
            norm: text[start..end].to_lowercase().replace('’', "'").into(),
            readings: Vec::new(),
            rule: "",
            known: true,
            mark: None,
        })
    };
    let mut scanner = Scanner { text, no_email: 0 };
    let (mut quotes, mut counted) = (0, 0);
    let mut at = 0;
    loop {
        at = run(text, at, is_space);
        if at == text.len() {
            break;
        }
        let (mut end, kind, stops) = scanner.next(at);
        let started_by_apostrophe = first(text, at).is_some_and(is_apostrophe);
        if kind != Kind::Word || started_by_apostrophe {
            add(at, end, kind);
            at = end;
            continue;
        }
        // "Dr." and "e.g." keep their full stop
        if !stops && first(text, end) == Some('.') {
            let short = text[at..end].to_lowercase();
            if abbreviations.contains(format!("{short}.").as_str()) {
                let also_a_word = ["no", "sun", "mar", "jan", "fig", "max", "min", "est", "st", "co", "may"]
                    .contains(&short.as_str());
                let next = run(text, end + 1, is_space);
                let goes_on =
                    next > end + 1 && first(text, next).is_some_and(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
                if !also_a_word || goes_on {
                    end += 1;
                }
            }
        }
        let word = &text[at..end];
        let mut cuts = Vec::new();
        let fused = ["cannot", "gonna", "wanna", "gotta", "dunno"].iter().find(|w| word.eq_ignore_ascii_case(w));
        if let Some(&fused) = fused {
            cuts.push(at + if fused == "dunno" { 2 } else { 3 });
        } else {
            let mut stop = word.len();
            while let Some(n) = contraction(&word[..stop]) {
                cuts.insert(0, at + n);
                stop = n;
            }
            let after = first(text, end).filter(|&c| is_apostrophe(c));
            if let (true, Some(c), true) = (cuts.is_empty(), after, word.ends_with(['s', 'S'])) {
                quotes += text[counted..at].matches('\'').count();
                counted = at;
                let mark = end + c.len_utf8();
                let next = run(text, mark, is_space);
                if next > mark && first(text, next).is_some_and(is_word) && quotes % 2 == 0 {
                    add(at, end, Kind::Word);
                    add(end, mark, Kind::Word); // plural possessive: the users' data
                    at = mark;
                    continue;
                }
            }
        }
        let mut from = at;
        for cut in cuts.into_iter().chain([end]) {
            add(from, cut, Kind::Word);
            from = cut;
        }
        at = end;
    }
    out
}

pub(crate) fn starts_upper(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_uppercase)
}

/// Group the tokens into sentences: at ., !, ?, blank lines and list items.
pub(crate) fn sentences(text: &str, toks: &[Token]) -> Vec<Range<usize>> {
    let closes = |t: &Token| matches!(&text[t.span()], "\"" | "'" | ")" | "]" | "}" | "”" | "’" | "»");
    let starts_at = |t: &Token, c: &[char]| text[t.span()].starts_with(c);
    let mut out = Vec::new();
    let mut from = 0;
    for (k, t) in toks.iter().enumerate() {
        let s = &text[t.span()];
        if k > from {
            let gap = &text[toks[k - 1].end..t.start];
            let breaks = gap.matches('\n').count();
            if breaks > 0 && (breaks > 1 || matches!(s, "-" | "*" | "•" | "#") || is_list_number(&text[t.start..])) {
                out.push(from..k);
                from = k;
            } else if breaks > 0 && starts_upper(s) {
                // a short line followed by a capital is a line of its own, not wrapped prose
                let end = toks[k - 1].end;
                let line = text[..end].rfind('\n').map_or(0, |n| n + 1);
                if text[line..end].chars().take(60).count() < 60 {
                    out.push(from..k);
                    from = k;
                }
            }
        }
        let next = toks.get(k + 1);
        if t.kind == Kind::Punct && (s == "." || s == "…" || s.starts_with(['!', '?']) || s.starts_with("..")) {
            if next.is_some_and(|n| closes(n) && n.start == t.end) {
                continue;
            }
            // the "." of a list number ("1. Open") does not end a sentence
            let list_number = k == from + 1 && toks[from].kind == Kind::Number && s == ".";
            if next.map_or(true, |n| text[t.end..n.start].contains('\n') || starts_sentence(text, t, n)) && !list_number
            {
                out.push(from..k + 1);
                from = k + 1;
            }
        } else if closes(t)
            && k > from
            && starts_at(&toks[k - 1], &['.', '!', '?'])
            && toks[k - 1].end == t.start
            && next.map_or(true, |n| starts_sentence(text, t, n))
        {
            out.push(from..k + 1);
            from = k + 1;
        }
    }
    if from < toks.len() {
        out.push(from..toks.len());
    }
    out
}

/// "1. " or "12) ", within five characters.
fn is_list_number(text: &str) -> bool {
    let n = run(text, 0, |c| c.is_ascii_digit());
    (1..4).contains(&n) && text[n..].starts_with(['.', ')']) && first(text, n + 1).is_some_and(is_space)
}

fn starts_sentence(text: &str, prev: &Token, next: &Token) -> bool {
    if prev.end == next.start {
        return false;
    }
    let (p, n) = (&text[prev.span()], &text[next.span()]);
    if p.starts_with('…') || p.starts_with("..") {
        return starts_upper(n);
    }
    p.starts_with(['!', '?']) || !n.starts_with(char::is_lowercase) || n.chars().nth(1).is_some()
}
