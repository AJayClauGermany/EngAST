//! From text to [`Document`], and what can be read off it.
use crate::data::Sets;
use crate::lexicon::Lexicon;
use crate::names::*;
use crate::parser::Grammar;
use crate::speech::{is_soft, starts_with_any, Mark, Speech, Work};
use crate::split::split;
use crate::token::{self, starts_upper, Kind, Token};
use crate::tree::{Arena, Link, Node};
use std::ops::Range;
use std::sync::OnceLock;

/// Tokens in one sentence. Longer ones are cut, so that time and nesting stay within limits.
const LONGEST: usize = 400;
/// Tokens without a sentence end that the speech rules look at together.
const STRETCH: usize = 2000;
/// Nodes inside each other. Many JSON readers stop at 64 levels, and a node takes two.
const DEEPEST: usize = 30;

/// What [`Document::clean`] removes. Hedges carry meaning, and the words of an abandoned start
/// may be the only mention, so both stay.
pub const DROP: [MarkKind; 7] = [
    MarkKind::FilledPause,
    MarkKind::Cutoff,
    MarkKind::Repetition,
    MarkKind::Repair,
    MarkKind::EditingTerm,
    MarkKind::Retraction,
    MarkKind::DiscourseMarker,
];

struct Engine {
    lexicon: Lexicon<'static>,
    speech: Speech<'static>,
    grammar: Grammar<'static>,
    sets: &'static Sets,
}

/// Rules and word lists are read once, on first use.
fn engine() -> &'static Engine {
    static SETS: OnceLock<Sets> = OnceLock::new();
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let sets = SETS.get_or_init(Sets::load);
        Engine { lexicon: Lexicon::load(sets), speech: Speech::load(sets), grammar: Grammar::load(sets), sets }
    })
}

/// How to parse. `Options::default()` is what [`parse`] uses.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Options {
    /// Look for fillers, repeats and corrections, and for sentence ends in text without
    /// punctuation. Turn it off for edited prose.
    pub speech: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { speech: true }
    }
}

impl Options {
    /// Set [`Options::speech`].
    pub fn speech(mut self, on: bool) -> Options {
        self.speech = on;
        self
    }

    /// Parse any English text. Never fails: what is not understood is kept and flagged.
    pub fn parse(self, text: impl Into<String>) -> Document {
        parse_with(text.into(), self)
    }
}

/// Parse any English text. Never fails: what is not understood is kept and flagged.
pub fn parse(text: impl Into<String>) -> Document {
    Options::default().parse(text)
}

/// A stretch of text that gets one sentence node.
struct Piece {
    toks: Range<usize>,
    rule: &'static str,
    /// The sentence it was cut from.
    sentence: usize,
}

fn parse_with(text: String, options: Options) -> Document {
    let e = engine();
    let toks = token::tokenize(&text, &e.sets.abbrev);
    let sentences = token::sentences(&text, &toks);
    let mut w = Work { text: &text, toks, marks: Vec::new() };
    let sentences: Vec<_> = sentences.into_iter().flat_map(|s| bounded(&w, s, &|i| i, "", STRETCH)).collect();
    // the tokens each sentence was last tagged with: tagging the same ones again changes nothing
    let mut tagged: Vec<Vec<usize>> = Vec::with_capacity(sentences.len());
    for (n, (s, _)) in sentences.iter().enumerate() {
        let mut seen: Vec<usize> = s.clone().collect();
        e.lexicon.tag(&text, &mut w.toks, &seen);
        if options.speech {
            let previous = if n > 0 { sentences[n - 1].0.clone() } else { 0..0 };
            e.speech.lexical(&e.lexicon, &mut w, s.clone());
            retag(e, &mut w, s.clone(), &mut seen);
            e.speech.grammatical(&mut w, s.clone(), previous);
            retag(e, &mut w, s.clone(), &mut seen);
        }
        tagged.push(seen);
    }
    let mut pieces = Vec::with_capacity(sentences.len());
    for (sentence, (s, rule)) in sentences.iter().enumerate() {
        let punctuated =
            |i: usize| w.toks[i].kind == Kind::Punct && matches!(w.txt(i), "." | "!" | "?" | "," | ";" | ":");
        let mut parts = if options.speech && !s.clone().any(punctuated) {
            split(&w, e.sets, s.clone())
        } else {
            vec![(s.clone(), "")]
        };
        parts[0].1 = rule;
        for (toks, rule) in parts {
            let parts = bounded(&w, toks, &|i| i, rule, LONGEST);
            pieces.extend(parts.into_iter().map(|(toks, rule)| Piece { toks, rule, sentence }));
        }
    }
    let (mut arena, mut roots) = (Arena::default(), Vec::new());
    for piece in &pieces {
        let mut todo = vec![(w.fluent(piece.toks.clone()), piece.rule)];
        while let Some((fluent, rule)) = todo.pop() {
            if fluent.iter().all(|&i| w.kind(i) == Kind::Punct) {
                continue;
            }
            if fluent != tagged[piece.sentence] {
                e.lexicon.tag(&text, &mut w.toks, &fluent);
            }
            let before = arena.0.len();
            let node = e.grammar.sentence(&e.lexicon, &w, &mut arena, &fluent);
            if arena.depth(node) > DEEPEST {
                arena.0.truncate(before);
                let halves = bounded(&w, 0..fluent.len(), &|n| fluent[n], rule, fluent.len().div_ceil(2));
                todo.extend(halves.into_iter().rev().map(|(part, rule)| (fluent[part].to_vec(), rule)));
                continue;
            }
            arena.0[node].attrs.split_rule = (!rule.is_empty()).then_some(rule);
            roots.push(node);
        }
    }
    let Work { mut toks, marks, .. } = w;
    let marks = in_text_order(marks, &mut toks);
    let pieces = pieces.into_iter().map(|p| p.toks).collect();
    Document { text, tokens: toks, marks, arena, roots, pieces }
}

/// Cut a stretch of over `most` items, after a comma if there is one in its second half.
/// `token` gives the token number of an item.
fn bounded(
    w: &Work,
    mut toks: Range<usize>,
    token: &dyn Fn(usize) -> usize,
    mut rule: &'static str,
    most: usize,
) -> Vec<(Range<usize>, &'static str)> {
    let mut out = Vec::new();
    while toks.len() > most {
        let good = (most / 2 + 1..=most).rev().find(|n| matches!(w.txt(token(toks.start + n - 1)), "," | ";" | ":"));
        let at = toks.start + good.unwrap_or(most);
        out.push((toks.start..at, rule));
        (toks.start, rule) = (at, "too-long");
    }
    out.push((toks, rule));
    out
}

fn retag(e: &Engine, w: &mut Work, toks: Range<usize>, seen: &mut Vec<usize>) {
    let fluent = w.fluent(toks);
    if fluent != *seen {
        e.lexicon.tag(w.text, &mut w.toks, &fluent);
        *seen = fluent;
    }
}

fn in_text_order(marks: Vec<Mark>, toks: &mut [Token]) -> Vec<Mark> {
    let mut order: Vec<usize> = (0..marks.len()).collect();
    order.sort_by(|&a, &b| marks[a].tokens.cmp(&marks[b].tokens));
    let mut place = vec![0; marks.len()];
    for (new, &old) in order.iter().enumerate() {
        place[old] = new;
    }
    for t in toks {
        t.mark = t.mark.map(|m| place[m]);
    }
    let mut marks: Vec<Option<Mark>> = marks.into_iter().map(Some).collect();
    order.into_iter().filter_map(|old| marks[old].take()).collect()
}

/// A place where the tree should not be trusted blindly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    code: IssueCode,
    span: Range<usize>,
    pub(crate) tokens: (usize, usize),
    message: String,
}

impl Issue {
    /// What kind of problem it is.
    pub fn code(&self) -> IssueCode {
        self.code
    }

    /// Where it is in the text, in bytes.
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// An explanation for people. The wording can change.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// A parsed text: its tokens, one tree per sentence, and the words marked as not meant.
#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) text: String,
    pub(crate) tokens: Vec<Token>,
    pub(crate) marks: Vec<Mark>,
    pub(crate) arena: Arena,
    pub(crate) roots: Vec<usize>,
    /// Every token is in one of these, in order.
    pieces: Vec<Range<usize>>,
}

impl Document {
    /// The text as it was given.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Every word and punctuation mark of the text, in order.
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// Words marked as not part of what the speaker meant, in text order.
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// The top of each tree.
    pub fn sentences(&self) -> impl DoubleEndedIterator<Item = Node<'_>> + ExactSizeIterator {
        self.roots.iter().map(move |&id| Node { doc: self, id })
    }

    /// Every node of every tree, in text order.
    pub fn walk(&self) -> impl Iterator<Item = Node<'_>> {
        self.sentences().flat_map(|s| s.walk())
    }

    /// The text without fillers, repeats and corrected words. Spacing and capitals are repaired.
    pub fn clean(&self) -> String {
        self.clean_where(|m| DROP.contains(&m.kind))
    }

    /// The text without the words of the marks that `drop` picks. It is asked about each of
    /// [`marks`](Document::marks) once, in order.
    pub fn clean_where(&self, drop: impl FnMut(&Mark) -> bool) -> String {
        let gone: Vec<bool> = self.marks.iter().map(drop).collect();
        let gone = |i: &usize| self.tokens[*i].mark.is_some_and(|m| gone[m]);
        let mut out = String::with_capacity(self.text.len());
        let mut prev: Option<usize> = None;
        for s in &self.pieces {
            let kept: Vec<usize> = s.clone().filter(|i| !gone(i)).collect();
            if kept.iter().all(|&i| self.tokens[i].kind == Kind::Punct) {
                continue;
            }
            let mut started = false;
            for i in kept {
                let t = &self.tokens[i];
                let word = &self.text[t.span()];
                if !started && t.kind == Kind::Punct && (is_soft(word) || matches!(word, ";" | ":")) {
                    continue;
                }
                match prev {
                    Some(p) if p + 1 == i => out.push_str(&self.text[self.tokens[p].end..t.start]),
                    Some(p) => out.push_str(self.gap(&self.tokens[p], t)),
                    None => {}
                }
                let mut rest = word;
                if !started && i != s.start && t.kind == Kind::Word {
                    // it now opens the sentence, so it takes over the capital
                    let lead = s.clone().find(|&x| self.tokens[x].kind == Kind::Word).unwrap_or(i);
                    if starts_upper(&self.text[self.tokens[lead].span()]) {
                        let mut chars = word.chars();
                        out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
                        rest = chars.as_str();
                    }
                }
                out.push_str(rest);
                started |= t.kind != Kind::Punct;
                prev = Some(i);
            }
        }
        out
    }

    /// The space to put between two tokens that had others between them.
    fn gap(&self, a: &Token, b: &Token) -> &'static str {
        let between = &self.text[a.end..b.start];
        if b.kind == Kind::Punct && starts_with_any(&self.text[b.span()], ".,;:!?)") {
            return "";
        }
        if between.contains('\n') {
            return if between.contains("\n\n") { "\n\n" } else { "\n" };
        }
        let attached = !self.text[..b.start].ends_with([' ', '\n', '\t']);
        if attached && b.norm.starts_with(['\'', 'n']) && b.norm.contains('\'') {
            ""
        } else {
            " "
        }
    }

    /// Where the tree should not be trusted blindly, in text order.
    pub fn issues(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut add = |code, (first, last): (usize, usize), message: String| {
            let span = self.tokens[first].start..self.tokens[last].end;
            out.push(Issue { code, span, tokens: (first, last), message });
        };
        for s in self.sentences() {
            if s.attributes().split_rule.is_some() {
                let message = "no punctuation before this sentence; split by rule";
                add(IssueCode::RunOn, self.arena.ends(s.id), message.to_owned());
            }
            for n in s.walk() {
                let (data, here) = (&self.arena.0[n.id], self.arena.ends(n.id));
                if data.kind == NodeKind::Clause && data.role == Some(Role::Main) {
                    if data.attrs.mood == Some(Mood::Fragment) {
                        add(IssueCode::Fragment, here, "no predicate found".to_owned());
                    }
                    if data.attrs.run_on {
                        add(IssueCode::RunOn, here, "two clauses with nothing joining them".to_owned());
                    }
                }
                if data.kind == NodeKind::Clause {
                    for pair in data.children.windows(2) {
                        let [Link::Node(a), Link::Node(b)] = pair else { continue };
                        let (x, y) = (&self.arena.0[*a], &self.arena.0[*b]);
                        if x.kind == NodeKind::NounPhrase
                            && matches!(x.role, Some(Role::Object | Role::Complement))
                            && y.kind == NodeKind::PrepPhrase
                        {
                            let text = |id| Node { doc: self, id }.text();
                            let message = format!(
                                "\"{}\" may describe the verb or \"{}\"; attached to the verb",
                                text(*b),
                                text(*a)
                            );
                            add(IssueCode::Attachment, self.arena.ends(*b), message);
                        }
                    }
                }
                if data.role == Some(Role::Loose) {
                    add(IssueCode::Loose, here, format!("\"{}\" fits no rule here", n.text()));
                }
                for c in &data.children {
                    let Link::Token(t, role) = *c else { continue };
                    let tok = &self.tokens[t];
                    let word = &self.text[tok.span()];
                    if role == Some(Role::Loose) {
                        add(IssueCode::Loose, (t, t), format!("\"{word}\" fits no rule here"));
                    } else if !tok.known {
                        let message = format!("\"{word}\" is not in the dictionary, read as {}", tok.pos());
                        add(IssueCode::GuessedWord, (t, t), message);
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            let key = |x: &Issue| (x.span.start, x.code.as_str(), x.span.end);
            key(a).cmp(&key(b)).then_with(|| a.message.cmp(&b.message))
        });
        out.dedup();
        out
    }
}

/// Word-level facts that a word form stands for, in the names of the tree format.
pub(crate) fn features(form: Form) -> &'static [(&'static str, &'static str)] {
    match form {
        Form::None => &[],
        Form::Sg => &[("number", "singular")],
        Form::Pl => &[("number", "plural")],
        Form::Base => &[("form", "base")],
        Form::Pres => &[("form", "finite"), ("tense", "present")],
        Form::Past => &[("form", "finite"), ("tense", "past")],
        Form::Part => &[("form", "participle")],
        Form::Ing => &[("form", "gerund")],
        Form::Modal => &[("form", "modal")],
        Form::Cmp => &[("degree", "comparative")],
        Form::Sup => &[("degree", "superlative")],
        Form::Ord => &[("degree", "ordinal")],
    }
}
