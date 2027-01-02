//! Interpreter for `data/tagger.rules`. The header of that file explains the syntax.
use crate::data::{Sets, Words};
use crate::names::{Form, Pos};
use crate::token::{starts_upper, Reading, Token};

/// How far a "*" condition looks, in words.
const REACH: usize = 50;

enum Term<'s> {
    Pos(Pos, Option<Form>),
    Word(&'static str),
    Lemma(&'static str),
    Set(&'s Words),
    All(Vec<Test<'s>>),
    Capital,
    Begin,
    End,
}

pub struct Test<'s> {
    terms: Vec<Term<'s>>,
    negated: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Best,
    Any,
    Every,
}

/// A stretch of text being tagged: the tokens, and the indices of those that take part.
pub struct Line<'a> {
    pub text: &'a str,
    pub toks: &'a mut [Token],
    pub at: &'a [usize],
}

impl<'s> Test<'s> {
    pub fn parse(src: &'static str, sets: &'s Sets) -> Test<'s> {
        let body = src.trim_start_matches('!');
        let terms = body
            .split('|')
            .map(|part| {
                if part.trim_matches('"').contains('&') {
                    Term::All(part.split('&').map(|p| Test::parse(p, sets)).collect())
                } else if part.starts_with('"') {
                    Term::Word(part.trim_matches('"'))
                } else if part.starts_with('<') {
                    Term::Lemma(part.trim_matches(['<', '>']))
                } else if let Some(name) = part.strip_prefix('$') {
                    Term::Set(sets.named(name))
                } else {
                    match part {
                        "BOS" => Term::Begin,
                        "EOS" => Term::End,
                        "CAP" => Term::Capital,
                        _ => {
                            let (pos, form) = part.split_once('.').map_or((part, None), |(p, f)| (p, Some(f)));
                            Term::Pos(
                                Pos::from_name(pos).unwrap_or_else(|| panic!("no word class {pos} in {src}")),
                                form.map(|f| Form::from_name(f).unwrap_or_else(|| panic!("no form {f} in {src}"))),
                            )
                        }
                    }
                }
            })
            .collect();
        Test { terms, negated: body.len() < src.len() }
    }

    /// Does this one reading of the token satisfy any alternative?
    fn reading(&self, text: &str, tok: &Token, r: &Reading) -> bool {
        self.terms.iter().any(|t| match t {
            Term::Pos(pos, form) => r.pos == *pos && form.map_or(true, |f| f == r.form),
            Term::Word(w) => *tok.norm == **w,
            Term::Lemma(w) => r.lemma == *w,
            Term::Set(s) => s.contains(&*tok.norm) || s.contains(&*r.lemma),
            Term::All(tests) => tests.iter().all(|x| x.reading(text, tok, r)),
            Term::Capital => starts_upper(&text[tok.span()]),
            Term::Begin | Term::End => false,
        })
    }

    pub fn best(&self, text: &str, tok: &Token) -> bool {
        self.reading(text, tok, &tok.readings[0]) != self.negated
    }

    fn matches(&self, text: &str, tok: &Token, mode: Mode) -> bool {
        match mode {
            Mode::Best => self.best(text, tok),
            Mode::Any => tok.readings.iter().any(|r| self.reading(text, tok, r)) != self.negated,
            Mode::Every => tok.readings.iter().all(|r| self.reading(text, tok, r)) != self.negated,
        }
    }

    fn edge(&self, begin: bool) -> bool {
        let hit = self.terms.iter().any(|t| matches!((t, begin), (Term::Begin, true) | (Term::End, false)));
        hit != self.negated
    }
}

struct Condition<'s> {
    offset: isize,
    mode: Mode,
    scan: bool,
    test: Test<'s>,
    barrier: Option<Test<'s>>,
}

impl Condition<'_> {
    fn holds(&self, line: &Line, i: usize) -> bool {
        let mut j = i as isize + self.offset;
        while self.scan && 0 <= j && (j as usize) < line.at.len() {
            if j.abs_diff(i as isize) > REACH {
                return false;
            }
            let tok = &line.toks[line.at[j as usize]];
            if self.test.matches(line.text, tok, self.mode) {
                return true;
            }
            if self.barrier.as_ref().is_some_and(|b| b.best(line.text, tok)) {
                return false;
            }
            j += if self.offset > 0 { 1 } else { -1 };
        }
        if j < 0 {
            return self.test.edge(true);
        }
        match line.at.get(j as usize) {
            None => self.test.edge(false),
            Some(&t) => self.test.matches(line.text, &line.toks[t], self.mode),
        }
    }
}

pub struct Rule<'s> {
    id: &'static str,
    select: bool,
    target: Test<'s>,
    conditions: Vec<Condition<'s>>,
}

impl<'s> Rule<'s> {
    pub fn parse(line: &'static str, sets: &'s Sets) -> Rule<'s> {
        let bad = || -> ! { panic!("tagger.rules: cannot read {line}") };
        let Some((id, rest)) = line.split_once(':') else { bad() };
        let mut words = rest.split_whitespace();
        let select = match words.next() {
            Some("SELECT") => true,
            Some("REMOVE") => false,
            _ => bad(),
        };
        let Some(target) = words.next() else { bad() };
        let mut conditions = Vec::new();
        for part in rest.split('(').skip(1) {
            let words: Vec<&'static str> = part.trim_end().trim_end_matches(')').split_whitespace().collect();
            let (place, test, barrier) = match words[..] {
                [place, test] => (place, test, None),
                [place, test, "BARRIER", b] => (place, test, Some(Test::parse(b, sets))),
                _ => bad(),
            };
            let scan = place.ends_with('*');
            let place = place.trim_end_matches('*');
            let (place, mode) = match place.as_bytes().last() {
                Some(b'?') => (&place[..place.len() - 1], Mode::Any),
                Some(b'C') => (&place[..place.len() - 1], Mode::Every),
                _ => (place, Mode::Best),
            };
            let Ok(offset) = place.parse() else { bad() };
            conditions.push(Condition { offset, mode, scan, test: Test::parse(test, sets), barrier });
        }
        Rule { id: id.trim(), select, target: Test::parse(target, sets), conditions }
    }

    /// Strike out readings of word `i` if the rule applies. Never takes the last one.
    pub fn apply(&self, line: &mut Line, i: usize) -> bool {
        let tok = &line.toks[line.at[i]];
        let n = tok.readings.len();
        let hits = tok.readings.iter().filter(|r| self.target.reading(line.text, tok, r)).count();
        if n < 2 || hits == 0 || hits == n || !self.conditions.iter().all(|c| c.holds(line, i)) {
            return false;
        }
        let tok = &mut line.toks[line.at[i]];
        let mut readings = std::mem::take(&mut tok.readings);
        readings.retain(|r| self.target.reading(line.text, tok, r) == self.select);
        tok.readings = readings;
        tok.rule = self.id;
        true
    }
}
