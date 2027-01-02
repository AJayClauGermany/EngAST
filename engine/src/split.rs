//! Finds sentence ends in text that has none, such as raw speech recognition output.
//!
//! A split needs two things at once: the words so far can stand as a statement, and the next
//! words start a new one. Anything else stays together.
use crate::data::Sets;
use crate::names::{Form, Pos, Pos::*};
use crate::speech::Work;
use crate::token::Kind;
use std::ops::Range;

pub(crate) struct Splitter<'a> {
    w: &'a Work<'a>,
    s: &'a Sets,
    live: Vec<usize>,
    /// Where the current piece begins, in `live`.
    begin: usize,
    /// Where clauses started in the current piece.
    clauses: Vec<usize>,
}

fn is_finite(form: Form) -> bool {
    matches!(form, Form::Pres | Form::Past | Form::Modal)
}

/// Pieces of a sentence, each with the rule that started it ("" for the first).
pub(crate) fn split(w: &Work, s: &Sets, toks: Range<usize>) -> Vec<(Range<usize>, &'static str)> {
    let mut x = Splitter { w, s, live: w.fluent(toks.clone()), begin: 0, clauses: Vec::new() };
    let (mut out, mut rule, mut cut) = (Vec::new(), "", toks.start);
    if x.subject(0).is_some() {
        x.clauses.push(0);
    }
    for n in 1..x.live.len() {
        let spoken = |i: usize| w.kind(i) != Kind::Punct;
        let why = (spoken(x.live[n - 1]) && spoken(x.live[n])).then(|| x.starts(n)).flatten();
        if let Some(why) = why {
            let at = x.live[n - 1] + 1;
            out.push((cut..at, rule));
            (cut, rule) = (at, why);
            x.begin = n;
            x.clauses.clear();
        }
        if x.subject(n).is_some() {
            x.clauses.push(n);
        }
    }
    out.push((cut..toks.end, rule));
    out
}

impl Splitter<'_> {
    fn norm(&self, k: usize) -> &str {
        self.live.get(k).map_or("", |&i| self.w.norm(i))
    }
    fn pos(&self, k: usize) -> Option<Pos> {
        self.live.get(k).map(|&i| self.w.pos(i))
    }
    fn lemma(&self, k: usize) -> &str {
        self.w.lemma(self.live[k])
    }
    fn form(&self, k: usize) -> Form {
        self.w.form(self.live[k])
    }
    /// The word before k, if it is in the current piece.
    fn back(&self, k: usize, by: usize) -> Option<usize> {
        k.checked_sub(by).filter(|&b| b >= self.begin)
    }
    fn is(&self, k: usize, words: &[&str]) -> bool {
        words.contains(&self.norm(k))
    }

    // -- does a statement start here?
    fn starts(&self, n: usize) -> Option<&'static str> {
        let s = self.s;
        let prev = n - 1;
        if s.opening.contains(self.norm(n)) {
            if self.is(n, &["gosh", "okay", "ok", "alright"])
                && (self.norm(prev) == "my" || matches!(self.pos(prev), Some(Aux | Verb | Adv)))
            {
                return None; // "oh my gosh", "it's okay"
            }
            let alone = !s.opening.contains(self.norm(prev))
                && !self.is(prev, &["well", "no", "so", "say"])
                && !matches!(self.pos(prev), Some(Det | Cconj | Adp));
            return alone.then_some("opening-word");
        }
        let joiner = ["and", "but", "so"].into_iter().find(|j| *j == self.norm(n));
        if joiner == Some("so") && self.is(prev, &["and", "or", "think", "guess", "hope"]) {
            return None;
        }
        let mut k = n + usize::from(joiner.is_some());
        while k - n < 3 && s.fronted.contains(self.norm(k)) {
            k += 1;
        }
        let new = if self.subject(k).is_some() {
            "new-subject"
        } else if self.question(k) {
            "new-question"
        } else if matches!((self.norm(k), self.norm(k + 1)), ("let", "'s") | ("thank", "you")) {
            "new-phrase"
        } else {
            return None;
        };
        if self.pos(prev) == Some(Cconj) || self.norm(prev) == "so" {
            return None;
        }
        if joiner.is_none() && s.fronted.contains(self.norm(prev)) && prev > self.begin {
            return None; // decided one word ago: "then | i went"
        }
        if !self.complete(n) || joiner.is_none() && new == "new-subject" && self.embedded(n) {
            return None;
        }
        match joiner {
            None => Some(new),
            Some("and") if n - self.begin < 12 => None,
            Some("and") => Some("new-clause-after-and"),
            Some("but") => Some("new-clause-after-but"),
            Some(_) => Some("new-clause-after-so"),
        }
    }

    /// Index of the finite verb if a subject with its verb starts at k.
    fn subject(&self, k: usize) -> Option<usize> {
        let s = self.s;
        let pos = self.pos(k)?;
        let mut v = k + 1;
        if self.norm(k) == "that" && !self.live.get(v).is_some_and(|&i| self.w.txt(i) == "'s") {
            return None; // "people that are", "I said that she"
        }
        let pronoun = |k: usize, more: &[&str]| s.subjpron.contains(self.norm(k)) || self.is(k, more);
        let plural = if pronoun(k, &["it", "you", "there"]) {
            !self.is(k, &["he", "she", "it"])
        } else if matches!(pos, Det | Propn | Pron)
            && !s.objpron.contains(self.norm(k))
            && !s.wh.contains(self.norm(k))
            && !self.norm(k).ends_with("self")
            && !self.norm(k).ends_with("selves")
        {
            if pos != Pron {
                if k > 0
                    && (matches!(self.pos(k - 1), Some(Det | Adj | Num | Part))
                        || self.is(k - 1, &["all", "both", "half"]))
                {
                    return None; // the middle of a noun phrase
                }
                v = self.phrase(k);
                while self.pos(v) == Some(Adp) && v - k < 8 {
                    let after = self.phrase(v + 1);
                    if after == v + 1 {
                        return None;
                    }
                    v = after;
                }
                if v < self.live.len() && pronoun(v, &["you", "it"]) {
                    if let Some(inner) = self.subject(v) {
                        v = inner + 1; // "the milk I bought was"
                    }
                }
            }
            self.form(v - 1) == Form::Pl || self.is(k, &["these", "those", "all", "some"])
        } else {
            return None;
        };
        while self.pos(v) == Some(Adv) && v - k < 9 {
            v += 1;
        }
        let verb = matches!(self.pos(v), Some(Aux | Verb));
        (verb && (is_finite(self.form(v)) || self.form(v) == Form::Base && plural)).then_some(v)
    }

    /// End of a simple noun phrase starting at k.
    fn phrase(&self, mut k: usize) -> usize {
        while matches!(self.pos(k), Some(Det | Adj | Num | Noun | Propn)) {
            k += 1;
        }
        k
    }

    /// "do you ...", "what time is it", but not the tail of "what kind of car | do you".
    fn question(&self, k: usize) -> bool {
        let s = self.s;
        if k + 1 >= self.live.len() {
            return false;
        }
        let before = self.pos(k - 1);
        if s.wh.contains(self.norm(k)) {
            if matches!(before, Some(Verb | Adp | Sconj))
                || self.is(k, &["who", "which"]) && matches!(before, Some(Noun | Pron | Propn | Num))
            {
                return false; // "I know what", "the man who"
            }
            let mut v = k;
            while v < self.live.len() && v - k < 4 && self.pos(v) != Some(Aux) {
                v += 1;
            }
            return v + 1 < self.live.len()
                && self.pos(v) == Some(Aux)
                && v > k
                && (matches!(self.pos(v + 1), Some(Pron | Det | Propn)) || v == k + 1);
        }
        if (self.begin.max(k.saturating_sub(6))..k).any(|j| s.wh.contains(self.norm(j))) {
            return false;
        }
        self.pos(k) == Some(Aux)
            && !self.w.txt(self.live[k]).starts_with('\'')
            && is_finite(self.form(k))
            && (s.subjpron.contains(self.norm(k + 1)) || self.is(k + 1, &["you", "it"]))
            && !(matches!(before, Some(Pron | Noun | Propn | Adv)) && self.lemma(k) == "be")
    }

    // -- could the words so far stand alone?
    fn complete(&self, n: usize) -> bool {
        let s = self.s;
        let part = self.begin..n;
        let last = n - 1;
        let verb = |k: usize| matches!(self.pos(k), Some(Aux | Verb));
        if part.clone().all(|k| self.pos(k) == Some(Intj)) {
            return false; // "yeah i do" is one statement
        }
        if matches!(self.pos(last), Some(Det | Cconj | Sconj | Part))
            && !self.is(last, &["that", "this", "those", "these", "not", "n't", "all"])
            || [&s.subjpron, &s.wh, &s.poss].iter().any(|set| set.contains(self.norm(last)))
        {
            return false;
        }
        let before = self.back(n, 2);
        let wants_object = |b: usize| {
            let lemma = self.lemma(b);
            (s.needsobject.contains(lemma) || lemma == "do") && !s.clausal.contains(lemma)
        };
        if s.leadsin.contains(self.norm(last))
            || self.norm(last) == "that" && !before.is_some_and(|b| self.pos(b) == Some(Adp) || wants_object(b))
        {
            return false;
        }
        if self.pos(last) == Some(Aux) {
            // "yes i do | ..." but not "it is | ..."
            return self.lemma(last) != "be"
                && before.is_some_and(|b| s.subjpron.contains(self.norm(b)) || self.is(b, &["it", "you"]))
                && part.len() <= 5;
        }
        if self.is(last, &["n't", "not"]) && self.clauses.is_empty() {
            return false; // "why don't | you"
        }
        if self.pos(last) == Some(Adp) && !before.is_some_and(|b| matches!(self.pos(b), Some(Verb | Noun | Pron))) {
            return false;
        }
        if !part.clone().any(|k| verb(k) && (is_finite(self.form(k)) || self.form(k) == Form::Base)) {
            return false;
        }
        if let Some(&first) = self.clauses.first() {
            if first - self.begin > 1
                && self.clauses.len() < 2
                && self.embedded(first)
                && !(self.begin..first).any(verb)
            {
                return false; // "the way I see it | he is right": only a topic so far
            }
        }
        let lead = part
            .clone()
            .find(|&k| !matches!(self.pos(k), Some(Intj | Cconj)) && !self.is(k, &["so", "then"]))
            .unwrap_or(self.begin);
        // "if it rains | we stay": the main clause is still to come
        !(s.fronting.contains(self.norm(lead)) && self.clauses.len() < 2)
    }

    /// Does the clause at n depend on the words before it?
    fn embedded(&self, n: usize) -> bool {
        let s = self.s;
        let last = n - 1;
        let before = self.back(n, 2);
        for j in (self.begin.max(n.saturating_sub(4))..n).rev() {
            if matches!(self.pos(j), Some(Verb | Aux)) {
                break;
            }
            if s.wh.contains(self.norm(j)) {
                return true; // "whatever size container | you have"
            }
        }
        let pos = self.pos(last).expect("a word");
        let lemma = self.lemma(last);
        if matches!(pos, Verb | Adj) && (s.clausal.contains(lemma) || s.clausaladj.contains(lemma)) {
            // "I think it ...", but "I don't know | it ..." can stand alone
            return !(lemma == "know" && before.is_some_and(|b| self.norm(b) == "n't"));
        }
        if pos == Verb
            && (matches!(self.pos(n), Some(Det | Propn))
                || self.is(n, &["it", "you", "that", "this", "these", "those"]))
            && !self.live.get(n + 1).is_some_and(|&i| self.w.txt(i).starts_with('\''))
        {
            return true; // an object: "I like the ..."
        }
        if (s.objpron.contains(self.norm(last)) || self.norm(last) == "you")
            && before.is_some_and(|b| ["tell", "show", "let", "make", "help", "see", "hear"].contains(&self.lemma(b)))
        {
            return true;
        }
        if pos == Adp && !s.subjpron.contains(self.norm(n)) {
            return true; // "deal with the ..."
        }
        if matches!(pos, Noun | Propn | Num) || pos == Pron && s.headpron.contains(self.norm(last)) {
            return self.relative(n);
        }
        false
    }

    /// "the milk | I bought was": a clause right after a noun with its own object missing.
    fn relative(&self, n: usize) -> bool {
        let s = self.s;
        let Some(mut v) = self.subject(n) else { return false };
        if s.relhead.contains(self.lemma(n - 1)) || s.headpron.contains(self.norm(n - 1)) {
            return true;
        }
        while matches!(self.pos(v), Some(Aux | Adv | Part)) {
            v += 1;
        }
        if self.pos(v) != Some(Verb) {
            if self.lemma(v - 1) != "have" {
                return false; // "... | it's good"
            }
            v -= 1; // "any choice | we have"
        }
        let next = v + 1;
        if matches!(self.pos(next), Some(Aux | Verb)) && is_finite(self.form(next)) {
            return true;
        }
        // "the steps | they took to ...": a verb that needs an object and has none
        let object = matches!(self.pos(next), Some(Det | Noun | Propn | Adj | Num))
            || self.pos(next) == Some(Pron) && !s.subjpron.contains(self.norm(next));
        s.needsobject.contains(self.lemma(v)) && !object
    }
}
