//! Finds disfluencies and marks them. Nothing is ever deleted here.
//!
//! Marked tokens are to the grammar what comments are to a compiler: still in the source,
//! invisible to the parser. Terms follow Shriberg (1994): the speaker says a *reparandum*,
//! maybe an *editing term*, then the *repair* that replaces it.
use crate::data::{self, Map, Sets, Words};
use crate::lexicon::Lexicon;
use crate::names::{Form, MarkKind, Pos};
use crate::token::{Kind, Token};
use std::ops::Range;

/// Words that are not part of what the speaker meant.
#[derive(Clone, Debug)]
pub struct Mark {
    pub(crate) kind: MarkKind,
    pub(crate) tokens: Vec<usize>,
    pub(crate) rule: &'static str,
    pub(crate) certain: bool,
    pub(crate) replaced_by: Vec<usize>,
}

impl Mark {
    /// Why the words were marked.
    pub fn kind(&self) -> MarkKind {
        self.kind
    }

    /// Indices of the tokens covered, including punctuation that only set them off.
    pub fn tokens(&self) -> &[usize] {
        &self.tokens
    }

    /// Indices of the tokens that took their place. Empty if nothing did.
    pub fn replaced_by(&self) -> &[usize] {
        &self.replaced_by
    }

    /// False if the mark depends on context that can mislead.
    pub fn is_certain(&self) -> bool {
        self.certain
    }

    /// The rule that made the mark. For people, not for code to branch on.
    pub fn rule(&self) -> &'static str {
        self.rule
    }
}

pub(crate) fn is_soft(s: &str) -> bool {
    matches!(s, "," | "-" | "–" | "—" | "--" | "..." | "…" | "..")
}

pub(crate) fn starts_with_any(s: &str, chars: &str) -> bool {
    s.chars().next().is_some_and(|c| chars.contains(c))
}

/// The text being worked on. Tokens are addressed by their index in the document.
pub(crate) struct Work<'a> {
    pub text: &'a str,
    pub toks: Vec<Token>,
    pub marks: Vec<Mark>,
}

impl Work<'_> {
    pub fn txt(&self, i: usize) -> &str {
        &self.text[self.toks[i].span()]
    }
    pub fn norm(&self, i: usize) -> &str {
        &self.toks[i].norm
    }
    pub fn pos(&self, i: usize) -> Pos {
        self.toks[i].pos()
    }
    pub fn lemma(&self, i: usize) -> &str {
        self.toks[i].lemma()
    }
    pub fn form(&self, i: usize) -> Form {
        self.toks[i].form()
    }
    pub fn kind(&self, i: usize) -> Kind {
        self.toks[i].kind
    }
    pub fn is(&self, i: usize, words: &[&str]) -> bool {
        words.contains(&self.norm(i))
    }
    pub fn isin(&self, i: usize, set: &Words) -> bool {
        set.contains(self.norm(i))
    }
    /// Hidden from the grammar?
    pub fn hidden(&self, i: usize) -> bool {
        self.toks[i].mark.is_some_and(|m| self.marks[m].kind != MarkKind::Hedge)
    }
    pub fn fluent(&self, toks: Range<usize>) -> Vec<usize> {
        toks.filter(|&i| !self.hidden(i)).collect()
    }
    /// Unmarked words, without soft punctuation.
    fn live(&self, toks: Range<usize>) -> Vec<usize> {
        toks.filter(|&i| !self.hidden(i) && !is_soft(self.txt(i))).collect()
    }
    fn norms(&self, at: &[usize]) -> Vec<&str> {
        at.iter().map(|&i| self.norm(i)).collect()
    }
}

/// Phrases of one kind: the words, joined by spaces, to the note beside them.
#[derive(Default)]
struct Phrases {
    notes: Map<&'static str, &'static str>,
    longest: usize,
}

/// A run of editing terms in the live words: start, end, strength in halves, is it a retraction.
type Cue = (usize, usize, i32, bool);

/// What a word can be swapped for, like for like.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Class {
    Weekday,
    Month,
    Of(Pos),
}

pub(crate) struct Speech<'s> {
    sets: &'s Sets,
    phrases: Map<&'static str, Phrases>,
}

use Pos::*;

impl<'s> Speech<'s> {
    pub fn load(sets: &'s Sets) -> Speech<'s> {
        let mut phrases: Map<_, Phrases> = Map::default();
        for line in data::lines(data::DISFLUENCY) {
            let mut parts = line.split('\t');
            let (kind, phrase) = parts.next().zip(parts.next()).expect("disfluency.tsv: kind<TAB>phrase");
            let table = phrases.entry(kind).or_default();
            table.notes.insert(phrase, parts.next().unwrap_or(""));
            table.longest = table.longest.max(phrase.split(' ').count());
        }
        Speech { sets, phrases }
    }

    fn listed(&self, kind: &str, phrase: &str) -> bool {
        self.phrases[kind].notes.contains_key(phrase)
    }

    /// Mark a group of words plus the soft punctuation that sets it off.
    #[allow(clippy::too_many_arguments)]
    fn mark(
        &self,
        w: &mut Work,
        toks: &Range<usize>,
        kind: MarkKind,
        group: &[usize],
        rule: &'static str,
        certain: bool,
        replaced_by: &[usize],
    ) -> usize {
        let (lo, hi) = (group[0], group[group.len() - 1]);
        let mut idx = w.fluent(lo..hi + 1);
        let left = (toks.start..lo).rev().find(|&i| !w.hidden(i));
        let right = (hi + 1..toks.end).find(|&i| !w.hidden(i));
        let soft = |i: Option<usize>| i.filter(|&i| is_soft(w.txt(i)));
        let ends = right.map_or(true, |i| starts_with_any(w.txt(i), ".!?;:"));
        let sets_off =
            matches!(kind, MarkKind::Repetition | MarkKind::Repair | MarkKind::Cutoff | MarkKind::EditingTerm)
                || left.map_or(true, |i| is_soft(w.txt(i)) || w.kind(i) != Kind::Word);
        let before = soft(left).filter(|&i| {
            ends || kind == MarkKind::EditingTerm
                || soft(right).is_some()
                    && matches!(kind, MarkKind::FilledPause | MarkKind::DiscourseMarker)
                    && !self.closes(w, toks.start, i, lo)
        });
        if let Some(i) = soft(right).filter(|_| sets_off) {
            idx.push(i);
        }
        if let Some(i) = before {
            idx.insert(0, i);
        }
        let id = w.marks.len();
        for &i in &idx {
            w.toks[i].mark = Some(id);
        }
        w.marks.push(Mark { kind, tokens: idx, rule, certain, replaced_by: replaced_by.to_vec() });
        id
    }

    /// "if the alarm rings, uh, close it": that first comma ends the condition, so it stays.
    fn closes(&self, w: &Work, start: usize, left: usize, lo: usize) -> bool {
        if w.txt(left) != "," {
            return false;
        }
        let opener = (start..left).rev().find(|&i| w.isin(i, &self.sets.opener));
        opener.is_some_and(|o| w.live(o + 1..lo).len() > 1 && !(o..left).any(|i| w.txt(i) == ","))
    }

    /// Longest-first, non-overlapping phrase hits: start, end, note.
    fn phrases(&self, w: &Work, live: &[usize], kind: &str) -> Vec<(usize, usize, &'static str)> {
        let table = &self.phrases[kind];
        let words = w.norms(live);
        let (mut out, mut n) = (Vec::new(), 0);
        while n < live.len() {
            let most = table.longest.min(live.len() - n);
            let hit = (1..=most).rev().find_map(|size| {
                let note = if size == 1 {
                    table.notes.get(words[n])
                } else {
                    table.notes.get(words[n..n + size].join(" ").as_str())
                };
                note.map(|&note| (size, note))
            });
            match hit {
                Some((size, note)) => {
                    out.push((n, n + size, note));
                    n += size;
                }
                None => n += 1,
            }
        }
        out
    }

    /// Does a new clause start at n: "i ...", "it was ..."?
    fn fresh_subject(&self, w: &Work, live: &[usize], n: usize) -> bool {
        let Some(&t) = live.get(n) else { return false };
        let next = live.get(n + 1).copied();
        if let Some(x) = next.filter(|_| w.norm(t) == "i") {
            if w.norm(x).chars().nth(1).is_none() && w.norm(x) != "a" {
                return false; // a spelled-out name: "i b m"
            }
        }
        w.isin(t, &self.sets.subjpron)
            || w.is(t, &["it", "you", "that", "there", "this"])
                && next.is_some_and(|x| w.pos(x) == Aux || w.pos(x) == Verb && w.norm(t) != "there")
    }

    // -- passes that need no grammar
    pub fn lexical(&self, lx: &Lexicon, w: &mut Work, toks: Range<usize>) {
        for i in toks.clone() {
            if self.listed("filled_pause", w.norm(i)) {
                self.mark(w, &toks, MarkKind::FilledPause, &[i], "filled-pause", true, &[]);
            }
        }
        for i in toks.clone().take(toks.len().saturating_sub(1)) {
            let (stem, next) = (w.norm(i).trim_end_matches('-'), w.norm(i + 1));
            // "great service- high class" only has a dash in an odd place
            let whole = stem.chars().nth(3).is_some() && lx.is_word(stem) && next != stem;
            if w.kind(i) == Kind::Word && w.txt(i).ends_with('-') && !matches!(next, "and" | "or" | "to") && !whole {
                self.mark(w, &toks, MarkKind::Cutoff, &[i], "cut-off-word", true, &[]);
            }
        }
    }

    // -- passes that look at word classes
    pub fn grammatical(&self, w: &mut Work, toks: Range<usize>, previous: Range<usize>) {
        self.corrections(w, &toks, &previous);
        self.markers(w, &toks);
        self.repetitions(w, &toks);
        self.restarts(w, &toks);
        self.repetitions(w, &toks);
        let live = w.live(toks);
        for (a, b, _) in self.phrases(w, &live, "hedge") {
            let g = &live[a..b];
            if g.len() == 1 || w.norm(g[0]) == "i" || live.get(b).is_some_and(|&i| matches!(w.pos(i), Adj | Verb | Adv))
            {
                let id = w.marks.len();
                for &i in g {
                    w.toks[i].mark = Some(id);
                }
                let (tokens, rule) = (g.to_vec(), "hedge");
                w.marks.push(Mark { kind: MarkKind::Hedge, tokens, rule, certain: false, replaced_by: Vec::new() });
            }
        }
    }

    /// "the the", "i was i was": the first copy goes. Longest repeat first.
    fn repetitions(&self, w: &mut Work, toks: &Range<usize>) {
        let mut live = w.live(toks.clone());
        let mut n = 0;
        while n < live.len() {
            let most = ((live.len() - n) / 2).min(6);
            let hit = (1..=most).rev().find_map(|size| self.repeat_at(w, &live, n, size).map(|sure| (size, sure)));
            let Some((size, certain)) = hit else {
                n += 1;
                continue;
            };
            let rule = ["repeat-1", "repeat-2", "repeat-3", "repeat-3+"][size.min(4) - 1];
            let (group, repair) = (&live[n..n + size], &live[n + size..n + 2 * size]);
            self.mark(w, toks, MarkKind::Repetition, group, rule, certain, repair);
            live.drain(n..n + size);
            n = n.saturating_sub(5);
        }
    }

    /// Do `size` words repeat at n, by accident? Then: is that certain?
    fn repeat_at(&self, w: &Work, live: &[usize], n: usize, size: usize) -> Option<bool> {
        let s = self.sets;
        let (group, copy) = (&live[n..n + size], &live[n + size..n + 2 * size]);
        if group.iter().zip(copy).any(|(&a, &b)| w.norm(a) != w.norm(b))
            || group.iter().any(|&i| w.kind(i) != Kind::Word)
        {
            return None;
        }
        let (head, last) = (group[0], group[size - 1]);
        if size > 1 && (w.is(last, &["and", "by", "after"]) || w.norm(last) == "to" && w.pos(head) == Noun) {
            return None;
        }
        if group.iter().all(|&i| self.listed("double", w.norm(i)) || w.isin(i, &s.numword)) {
            return None;
        }
        let gap = last + 1..copy[0];
        let comma = gap.clone().any(|i| w.txt(i) == ","); // could be a list, or for effect
        let open_class =
            matches!(w.pos(head), Adj | Adv | Intj | Propn | Num | Noun | Verb) && !w.isin(head, &s.stutter);
        let third = live.get(n + 2).copied();
        if open_class && size == 1 && third.is_some_and(|i| w.norm(i) == w.norm(head)) {
            return None; // "cheap cheap cheap"
        }
        if (w.norm(head) == "and" || w.norm(last) == "and") && group.iter().any(|&i| w.isin(i, &s.andon)) {
            return None; // "on and on and on"
        }
        let name = matches!(w.pos(last), Noun | Propn);
        let before = n.checked_sub(1).map(|p| live[p]);
        if let (Some(p), Some(&then)) = (before, live.get(n + 2 * size)) {
            if matches!(w.pos(then), Aux | Verb)
                && (matches!(w.pos(p), Verb | Adp)
                    && (name || w.is(last, &["it", "you"]))
                    && !s.clausal.contains(w.lemma(p))
                    || w.norm(head) == "and" && name)
            {
                return None; // "if you push it, it will break"
            }
        }
        if size == 1 && open_class && (!gap.is_empty() || w.pos(head) == Propn) {
            return None;
        }
        if size == 1
            && w.norm(head) == "that"
            && gap.is_empty()
            && third.is_some_and(|i| matches!(w.pos(i), Aux | Verb))
            && before.is_some_and(|p| matches!(w.pos(p), Verb | Adj | Noun))
        {
            return None; // "he said that that was fine"
        }
        Some(!comma && !(size == 1 && open_class))
    }

    // -- corrections the speaker announces
    /// "to Boston, no wait, Denver". Adjacent editing terms and pauses form one cue.
    fn corrections(&self, w: &mut Work, toks: &Range<usize>, previous: &Range<usize>) {
        let mut done = None;
        loop {
            let live = w.live(toks.clone());
            let next = self.cues(w, toks, &live).into_iter().find(|c| done.map_or(true, |d| live[c.0] > d));
            let Some((a, b, strength, retracts)) = next else { return };
            done = Some(live[a]);
            let cut = live[..a]
                .iter()
                .rposition(|&i| w.kind(i) == Kind::Punct && starts_with_any(w.txt(i), ".!?;:"))
                .map_or(0, |n| n + 1);
            let before = &live[cut..a];
            let after = &live[b..];
            let after = if after.first().is_some_and(|&i| w.kind(i) == Kind::Punct) { &[][..] } else { after };
            let start = self.replaced_from(w, &live, a, b, before, after, strength);
            if start.is_none() && retracts {
                if after.first().is_some_and(|&i| matches!(w.pos(i), Noun | Propn | Adj)) {
                    continue; // "scratch that surface"
                }
                let (place, group) =
                    if before.is_empty() { (previous, w.live(previous.clone())) } else { (toks, before.to_vec()) };
                if group.iter().any(|&i| w.kind(i) != Kind::Punct) {
                    self.mark(w, place, MarkKind::Repair, &group, "retracted", true, after);
                }
                let mut cue = live[a..b].to_vec();
                cue.extend(live.get(b).filter(|&&i| matches!(w.txt(i), "." | "!")));
                self.mark(w, toks, MarkKind::Retraction, &cue, "retraction", true, &[]);
                continue;
            }
            let Some(start) = start else { continue };
            let group = &before[start..];
            let sure = strength >= 4;
            let repair = &after[..group.len().min(after.len())];
            self.mark(w, toks, MarkKind::Repair, group, "announced-correction", sure, repair);
            if a == b {
                continue; // the cue was only a pause, marked already
            }
            let cue = self.mark(w, toks, MarkKind::EditingTerm, &live[a..b], "editing-term", sure, &[]);
            // "no the ctenophora rather", and the comma closing "John, I mean Mary, by Friday"
            let rather = (1..after.len().min(6))
                .find(|&n| w.norm(after[n]) == "rather" && after.get(n + 1).map_or(true, |&i| w.norm(i) != "than"));
            if let Some(n) = rather {
                self.mark(w, toks, MarkKind::EditingTerm, &after[n..n + 1], "editing-term", sure, &[]);
            }
            let n = after[0] + 1;
            if n + 1 < toks.end
                && w.txt(n) == ","
                && w.toks[n].mark.is_none()
                && matches!(w.pos(n + 1), Adp | Verb | Aux | Sconj)
            {
                w.toks[n].mark = Some(cue);
                w.marks[cue].tokens.push(n);
            }
        }
    }

    /// Index into `before` of the first word the cue takes back.
    #[allow(clippy::too_many_arguments)]
    fn replaced_from(
        &self,
        w: &Work,
        live: &[usize],
        a: usize,
        b: usize,
        before: &[usize],
        after: &[usize],
        strength: i32,
    ) -> Option<usize> {
        let (&last, &next) = before.last().zip(after.first())?;
        let start = self.span(w, before, after, strength)?;
        if strength != 2 {
            return Some(start);
        }
        // a cue this weak needs more to go on
        let weak = a < b && w.is(live[a], &["actually", "instead", "rather", "wait", "oops", "whoops"]);
        let set_off = if weak { next - live[b - 1] > 1 } else { next - last > b - a + 1 };
        let class = self.class(w, next);
        let backed = set_off
            || w.is(live[a], &["no", "nope", "nah", "neigh"]) // "the name no title" has no other reading
            || matches!(class, Class::Weekday | Class::Month | Class::Of(Num))
            || w.pos(next) == Propn
            || w.isin(next, &self.sets.wh)
            || !weak && before[start..].iter().any(|&i| w.norm(i) == w.norm(next));
        backed.then_some(start)
    }

    fn cues(&self, w: &Work, toks: &Range<usize>, live: &[usize]) -> Vec<Cue> {
        let s = self.sets;
        let mut runs: Vec<Cue> = Vec::new();
        for (a, b, strength) in self.phrases(w, live, "editing_term") {
            if self.literal_cue(w, toks, live, a, b) {
                continue;
            }
            let strength: i32 = 2 * strength.parse::<i32>().expect("disfluency.tsv: strength of an editing term");
            let retracts = self.listed("retraction", &w.norms(&live[a..b]).join(" "));
            match runs.last_mut().filter(|r| r.1 == a) {
                Some(r) => *r = (r.0, b, r.2 + strength, r.3 || retracts),
                None => runs.push((a, b, strength, retracts)),
            }
        }
        let mut out = Vec::new();
        for &(a, b, strength, retracts) in &runs {
            // a pause or dash beside the cue makes it likelier; a plain comma does not
            let edges = [live[a].checked_sub(1), Some(live[b - 1] + 1)];
            let paused = edges
                .into_iter()
                .flatten()
                .filter(|i| toks.contains(i))
                .any(|i| is_soft(w.txt(i)) && w.txt(i) != "," || w.toks[i].mark.is_some());
            let unfinished = live.get(b).is_some_and(|&i| w.isin(i, &s.wh))
                && a > 0
                && (w.pos(live[a - 1]) == Aux || a == 1 && paused);
            if strength > 0 || unfinished {
                out.push((a, b, strength + i32::from(paused), retracts)); // "where did or when did"
            }
        }
        // a bare pause is the weakest cue: only a restarted question counts
        for n in 1..live.len() {
            let (x, y) = (live[n - 1], live[n]);
            let then = live.get(n + 1).copied();
            let pause = |i: usize| w.toks[i].mark.is_some_and(|m| w.marks[m].kind == MarkKind::FilledPause);
            let paused = (x + 1..y).any(pause);
            let unfinished = w.pos(x) == Aux && then.is_some_and(|i| w.pos(i) == Aux);
            let both = |set: &Words| w.isin(x, set) && w.isin(y, set);
            let year = |i: usize| w.txt(i).len() == 4 && w.txt(i).bytes().all(|b| b.is_ascii_digit());
            if paused && (both(&s.weekday) || both(&s.month) || year(x) && year(y)) {
                out.push((n, n, 2, false)); // "in 2011 erm 2009"
            } else if paused
                && n > 1
                && then.is_some_and(|i| w.norm(i) == w.norm(x))
                && w.pos(y) == w.pos(live[n - 2])
                && matches!(w.pos(y), Adj | Noun | Propn | Num)
                && matches!(w.pos(x), Noun | Propn)
            {
                out.push((n, n, 2, false)); // "the first law, uh, third law"
            } else if w.isin(y, &s.wh)
                && w.isin(live[0], &s.wh)
                && n <= 4
                && (paused || unfinished)
                && !runs.iter().any(|r| (r.0..=r.1).contains(&n))
            {
                out.push((n, n, 0, false));
            }
        }
        out
    }

    /// Is the phrase plain English here: "no evidence", "wait for me"?
    fn literal_cue(&self, w: &Work, toks: &Range<usize>, live: &[usize], a: usize, b: usize) -> bool {
        let s = self.sets;
        let prev = a.checked_sub(1).map(|p| live[p]);
        let next = live.get(b).copied();
        let words = w.norms(&live[a..b]);
        let prev_pos = prev.map(|i| w.pos(i));
        match words[..] {
            ["make" | "forget", "that"] => prev.is_some_and(|i| {
                w.isin(i, &s.modal) || w.is(i, &["to", "n't", "not"]) || matches!(w.pos(i), Pron | Verb)
            }),
            ["no"] => {
                let Some(y) = next else { return false };
                if w.is(y, &["one", "more", "longer", "matter", "problem"]) {
                    return true;
                }
                if w.isin(y, &s.wh) {
                    return false;
                }
                if matches!(w.pos(y), Noun | Adj)
                    && w.kind(toks.end - 1) != Kind::Punct
                    && !toks.clone().any(|i| matches!(w.txt(i), "," | ";" | ":"))
                {
                    return true; // "bland food no spices", punctuation stripped
                }
                if let Some(p) = prev {
                    if live[a] - p > 1 && y - live[a] == 1 && matches!(w.pos(y), Noun | Propn | Adj | Verb | Adv | Num)
                    {
                        return !(w.pos(y) == Propn && w.pos(p) == Propn); // "no desk, no chair, no help"
                    }
                    let described = w.pos(p) == Adj
                        || w.pos(p) == Verb
                            && matches!(w.form(p), Form::Past | Form::Part)
                            && !["have", "be", "get"].contains(&w.lemma(p));
                    if matches!(w.pos(y), Verb | Adj) && a > 1 && described {
                        // "in populated no isolated areas" against "found no written record"
                        return live.get(b + 1).is_some_and(|&i| w.pos(i) == Noun)
                            && !matches!(w.pos(live[a - 2]), Adp | Det | Adv);
                    }
                }
                // "no evidence" against "no what", "no the", "no inspired"
                matches!(w.pos(y), Noun | Adj | Adv | Verb)
                    && !(w.pos(y) == Verb && prev.is_some_and(|p| w.pos(p) == Verb && w.form(p) == w.form(y)))
                    && !(matches!(prev_pos, Some(Noun | Propn | Adj)) && matches!(w.pos(y), Noun | Adj))
            }
            ["instead"] => next.is_some_and(|i| w.norm(i) == "of"),
            ["rather"] => {
                next.map_or(true, |i| w.norm(i) == "than" || matches!(w.pos(i), Adj | Adv | Verb))
                    || prev.is_some_and(|i| w.isin(i, &s.modal))
            }
            ["wait"] => {
                matches!(prev_pos, Some(Part | Aux | Pron | Det))
                    || next.is_some_and(|i| w.is(i, &["for", "a", "until"]))
            }
            _ => false,
        }
    }

    fn class(&self, w: &Work, i: usize) -> Class {
        if w.isin(i, &self.sets.weekday) {
            Class::Weekday
        } else if w.isin(i, &self.sets.month) {
            Class::Month
        } else if w.kind(i) == Kind::Number || w.pos(i) == Num {
            Class::Of(Num)
        } else if w.isin(i, &self.sets.poss) {
            Class::Of(Det)
        } else if w.pos(i) == Propn {
            Class::Of(Noun)
        } else {
            Class::Of(w.pos(i))
        }
    }

    /// Where the words being replaced begin, or None if nothing lines up.
    fn span(&self, w: &Work, before: &[usize], after: &[usize], strength: i32) -> Option<usize> {
        let wh = &self.sets.wh;
        let (first, sure, len) = (after[0], strength >= 4, before.len());
        // a question started over: "where did the no who was in charge"
        if w.isin(first, wh)
            && (w.isin(before[0], wh)
                || w.pos(before[0]) == Adp && len > 1 && w.isin(before[1], wh)
                || w.pos(before[0]) == Aux && sure)
        {
            return Some(0);
        }
        if strength == 0 {
            return None;
        }
        // picks up again from a word just said
        if sure || matches!(w.pos(first), Adp | Det | Num) {
            let mut best = None;
            for n in len.saturating_sub(if sure { 10 } else { 4 })..len {
                let size = before[n..].iter().zip(after).take_while(|(&x, &y)| w.norm(x) == w.norm(y)).count();
                if size > 0 && best.map_or(true, |(most, _)| size >= most) {
                    best = Some((size, n));
                }
            }
            if let Some((_, n)) = best {
                return Some(n);
            }
        }
        // the same run of word classes on both sides: "Wahl and Ammann" / "Karlen and Singer"
        let ours: Vec<Class> = before[len.saturating_sub(6)..].iter().map(|&i| self.class(w, i)).collect();
        let theirs: Vec<Class> = after.iter().take(6).map(|&i| self.class(w, i)).collect();
        let size = (1..=ours.len().min(theirs.len())).rev().find(|&k| ours[ours.len() - k..] == theirs[..k]);
        let kind = theirs[0];
        if let Some(size) = size {
            if kind == Class::Of(Verb) && w.form(before[len - 1]) == w.form(first) && !sure {
                return Some(len - 1); // "weaken I mean strengthen"
            }
            let fits = match kind {
                Class::Of(Adj) => size > 1,
                Class::Of(Noun | Num | Det) | Class::Weekday | Class::Month => true,
                _ => false,
            };
            if sure || fits {
                let mut start = len - size;
                if w.pos(first) == Propn {
                    // "Bank of America": take the whole name
                    while start > 0 && w.pos(before[start - 1]) == Propn && w.pos(before[start]) == Propn {
                        start -= 1;
                    }
                }
                return Some(start);
            }
        }
        if !sure {
            return None;
        }
        match kind {
            Class::Of(Det) => {
                // "Smith's study ... the Jones study"
                let phrase = before.iter().rev().take(6);
                let n = phrase.take_while(|&&i| matches!(w.pos(i), Det | Adj | Num | Noun | Propn | Part)).count();
                (n > 0).then_some(len - n)
            }
            Class::Of(Punct | Intj | Cconj | Adv) => None,
            _ => (len.saturating_sub(3)..len)
                .rev()
                .find(|&n| self.class(w, before[n]) == kind)
                .or((kind == Class::Of(Noun)).then_some(len - 1)),
        }
    }

    // -- corrections with no announcement
    /// Fragments that no clause can contain, and near-repeats that start over.
    /// Distances follow Heeman and Allen (1994): a word comes back within 3 others.
    fn restarts(&self, w: &mut Work, toks: &Range<usize>) {
        let mut live = w.live(toks.clone());
        let mut n = 0;
        while n + 1 < live.len() {
            let Some((a, b, rule, certain)) = self.restart_at(w, &live, n) else {
                n += 1;
                continue;
            };
            let dropped =
                matches!(rule, "verb-without-rest" | "article-without-noun") && !self.taken_up(w, &live, a, b);
            let kind = if dropped { MarkKind::Abandoned } else { MarkKind::Repair };
            let repair = if dropped { &[][..] } else { &live[b..(2 * b - a).min(live.len())] };
            self.mark(w, toks, kind, &live[a..b], rule, certain, repair);
            live = w.live(toks.clone());
            n = a.saturating_sub(3);
        }
    }

    /// Does what follows say the fragment again in some form? "that's i think that's ..."
    fn taken_up(&self, w: &Work, live: &[usize], a: usize, b: usize) -> bool {
        live[b..]
            .iter()
            .take(5)
            .any(|&t| live[a..b].iter().any(|&i| w.norm(i) == w.norm(t) && !w.isin(i, &self.sets.clitic)))
    }

    /// A fragment whose last word is n: start, end, rule, certain.
    fn restart_at(&self, w: &Work, live: &[usize], n: usize) -> Option<(usize, usize, &'static str, bool)> {
        let s = self.sets;
        let (x, y) = (live[n], live[n + 1]);
        if w.kind(x) == Kind::Punct || w.kind(y) == Kind::Punct {
            return None;
        }
        let comma = (x + 1..y).any(|i| w.txt(i) == ",");
        let dash = (x + 1..y).any(|i| is_soft(w.txt(i)) && w.txt(i) != ",")
            && !(x + 1..y).any(|i| {
                w.toks[i].mark.is_some_and(|m| matches!(w.marks[m].kind, MarkKind::Repetition | MarkKind::Repair))
            });
        let fresh = self.fresh_subject(w, live, n + 1);
        let article = |i: usize| w.isin(i, &s.art) || w.isin(i, &s.poss);

        // "the my", "a the": two articles never stand side by side
        if article(x) && article(y) && !w.is(x, &["her", "whose", "its", "your"]) && matches!(w.pos(y), Det | Pron) {
            return Some((n, n + 1, "article-clash", true));
        }
        // "it's i think": a contracted verb cannot end a clause
        let mut start = n;
        while start > 0 && w.isin(live[start], &s.midverb) && n - start < 2 {
            start -= 1;
        }
        if fresh && start > 0 {
            let (v, subject) = (live[start], live[start - 1]);
            if w.isin(v, &s.clitic)
                && w.pos(v) == Aux
                && matches!(w.pos(subject), Pron | Adv)
                && v == subject + 1
                && !w.isin(subject, &s.wh)
                && !w.isin(x, &s.wh)
            {
                return Some((start - 1, n + 1, "verb-without-rest", false));
            }
        }
        if w.isin(y, &s.subjpron) && w.isin(x, &s.subjpron) && !comma {
            let opens = n == 0 || matches!(w.pos(live[n - 1]), Cconj | Punct);
            return (w.norm(x) != w.norm(y) && opens).then_some((n, n + 1, "subject-clash", false));
        }
        if dash && self.abandoned(w, live, n) {
            return Some((self.segment(w, live, n), n + 1, "abandoned-start", false));
        }
        // the same word again after at most 3 others, where what lies between is unfinished
        if w.kind(y) == Kind::Word && matches!(w.pos(y), Pron | Det | Adp | Aux | Sconj | Cconj) {
            for back in 2..7 {
                let Some(a) = (n + 1).checked_sub(back).filter(|&a| w.kind(live[a]) != Kind::Punct) else { break };
                if w.norm(live[a]) != w.norm(y) {
                    continue;
                }
                let pair = live.get(n + 2).is_some_and(|&i| w.norm(i) == w.norm(live[a + 1]));
                if back > 4 && !pair {
                    continue;
                }
                let prev = a.checked_sub(1).map(|p| live[p]);
                if self.unfinished(w, prev, &live[a..n + 1], pair) {
                    return Some((a, n + 1, "starts-over", false));
                }
                break;
            }
        }
        // "in the i think", "in a in": an article needs its noun
        if w.isin(x, &s.art) && (fresh || matches!(w.pos(y), Sconj | Adp) && !w.isin(y, &s.adjprep)) {
            let mut a = n;
            while a > 0
                && matches!(w.pos(live[a - 1]), Adp | Adj | Adv)
                && !w.is(live[a - 1], &["like", "so"])
                && n - a < 3
            {
                a -= 1;
            }
            if w.pos(y) == Adp && a < n && w.pos(live[a]) != Adp {
                a = n;
            }
            return Some((a, n + 1, "article-without-noun", false));
        }
        None
    }

    /// Could a clause or phrase stop after these words? If not, they were dropped.
    fn unfinished(&self, w: &Work, prev: Option<usize>, part: &[usize], pair: bool) -> bool {
        let s = self.sets;
        let (first, last) = (part[0], part[part.len() - 1]);
        if part[1..].iter().any(|&i| matches!(w.pos(i), Cconj | Sconj) || w.isin(i, &s.wh)) {
            return false;
        }
        if pair && (w.isin(last, &s.art) || w.isin(last, &s.poss) || w.is(last, &["any", "some", "every"])) {
            return true; // "I think our, I think my"
        }
        if prev.is_some_and(|p| {
            matches!(w.pos(p), Adp | Sconj | Intj) || w.isin(p, &s.wh) || w.is(p, &["no", "yes", "yeah", "than", "as"])
        }) {
            return false; // "than I do I suppose", "no I don't, I ..."
        }
        w.pos(first) == Pron
            && (w.pos(last) == Aux && w.lemma(last) != "do" || w.is(last, &["n't", "not"]))
            && !part.iter().any(|&i| matches!(w.pos(i), Noun | Propn | Num | Verb | Adj))
    }

    /// Start of the stretch ending at n: back to punctuation or an earlier mark.
    fn segment(&self, w: &Work, live: &[usize], mut n: usize) -> usize {
        while n > 0 && w.kind(live[n - 1]) != Kind::Punct && live[n] - live[n - 1] == 1 {
            n -= 1;
        }
        n
    }

    /// "It was -- he wrestled": a few words that stop where no clause can stop.
    fn abandoned(&self, w: &Work, live: &[usize], n: usize) -> bool {
        let group = &live[self.segment(w, live, n)..n + 1];
        let last = live[n];
        group.len() <= 5
            && w.norm(last) != "there"
            && (matches!(w.pos(last), Aux | Det | Adp | Cconj | Sconj)
                || w.is(last, &["to", "na", "not"])
                || w.isin(last, &self.sets.subjpron))
            && (group.len() == 1 || group[..2].iter().any(|&i| w.pos(i) == Pron))
            && w.pos(live[n + 1]) != Punct
    }

    // -- you know, i mean, like, well, oh
    fn markers(&self, w: &mut Work, toks: &Range<usize>) {
        let mut again = true;
        while again {
            // removing one marker can expose the next
            again = false;
            let live = w.live(toks.clone());
            for (a, b, note) in self.phrases(w, &live, "discourse_marker") {
                if let Some(rule) = self.marker_rule(w, toks, &live, a, b, note) {
                    self.mark(w, toks, MarkKind::DiscourseMarker, &live[a..b], rule, false, &[]);
                    again = true;
                }
            }
        }
    }

    fn marker_rule(
        &self,
        w: &Work,
        toks: &Range<usize>,
        live: &[usize],
        a: usize,
        b: usize,
        note: &str,
    ) -> Option<&'static str> {
        let s = self.sets;
        let g = &live[a..b];
        let (head, tail) = (g[0], g[g.len() - 1]);
        let prev = a.checked_sub(1).map(|p| live[p]).filter(|&i| w.kind(i) != Kind::Punct);
        let next = live.get(b).copied().filter(|&i| w.kind(i) != Kind::Punct);
        // punctuation, a mark or the sentence boundary there?
        let edge = |i: usize| w.kind(i) == Kind::Punct || w.hidden(i);
        let left = head == toks.start || edge(head - 1);
        let right = tail + 1 == toks.end || edge(tail + 1);
        let paused = head > toks.start && left;
        if next.is_none() && prev.is_none() {
            return None; // all there is: "Oh." "You know?"
        }
        match note {
            "set-off" => return (left && right).then_some("set-off-by-punctuation"),
            "opening" => {
                let opens = prev.map_or(true, |i| matches!(w.pos(i), Intj | Cconj)) && next.is_some();
                return (opens || w.norm(head) == "oh").then_some("opening-marker");
            }
            "well" => {
                if prev.is_some_and(|i| w.isin(i, &s.wellbefore) || w.pos(i) == Verb && w.lemma(i) != "say" && !paused)
                {
                    return None;
                }
                let y = next.filter(|&i| !w.is(i, &["as", "enough"]))?;
                let starts = matches!(w.pos(y), Pron | Det | Intj | Sconj | Aux | Cconj)
                    || w.isin(y, &s.wh)
                    || w.is(y, &["there", "yes", "no", "like", "i", "you"])
                    || right;
                return (starts || prev.is_none() && paused).then_some("opening-marker");
            }
            _ => {}
        }
        if w.norm(head) == "like" {
            return self.like_rule(w, live, a, prev, next, left, right);
        }
        // you know / i mean
        if left && right {
            return Some("set-off-by-punctuation");
        }
        if let Some(p) = prev.filter(|_| !paused) {
            let before = a.checked_sub(2).map(|n| live[n]);
            if w.isin(p, &s.knowbefore)
                || w.norm(p) == "of" && before.is_some_and(|i| matches!(w.pos(i), Det | Pron | Num)) // "any of you know"
                || w.pos(p) == Adv && before.is_some_and(|i| w.norm(i) == "how")
            // "how well you know"
            {
                return None;
            }
        }
        if let Some(y) = next {
            if prev.is_none() && w.norm(y) == "when" && !right {
                return None;
            }
            if w.is(y, &["about", "of", "anyone", "by", "how", "what", "why", "who", "whether"]) && !right {
                return None;
            }
            let then = live.get(b + 1).copied();
            if w.is(y, &["that", "it", "the", "this", "him", "her", "them"])
                || matches!(w.pos(y), Noun | Propn | Det | Adj)
            {
                // "you know the answer": if this is the only verb around, it is the verb
                let verb = |i: usize| {
                    matches!(w.pos(i), Verb | Aux)
                        && matches!(w.form(i), Form::Base | Form::Pres | Form::Past | Form::Modal)
                };
                let (before, after) = (live[..a].iter().any(|&i| verb(i)), live[b..].iter().any(|&i| verb(i)));
                let mean = w.norm(head) == "i";
                if !before && !after
                    || !mean && prev.is_none() && !after
                    || !mean
                        && w.is(y, &["that", "it"])
                        && prev.is_none()
                        && !then.is_some_and(|i| matches!(w.pos(i), Aux | Verb))
                {
                    return None;
                }
            }
            if w.is(y, &["it", "that", "this", "him", "her", "them"]) && then.map_or(true, |i| w.kind(i) == Kind::Punct)
            {
                return None; // "I mean it."
            }
            if w.norm(y) == "that" && prev.is_none() && !right {
                return None; // "You know that I mean it"
            }
        }
        Some("know-mean-aside")
    }

    #[allow(clippy::too_many_arguments)]
    fn like_rule(
        &self,
        w: &Work,
        live: &[usize],
        a: usize,
        prev: Option<usize>,
        next: Option<usize>,
        left: bool,
        right: bool,
    ) -> Option<&'static str> {
        let s = self.sets;
        let set_off = (left && right && prev.is_some()).then_some("like-set-off");
        if next.is_some_and(|i| w.is(i, &["this", "that", "these", "those"])) || set_off.is_some() {
            return set_off;
        }
        let Some(p) = prev else {
            return next
                .filter(|&y| right || w.isin(y, &s.subjpron) || w.isin(y, &s.wh) || matches!(w.pos(y), Sconj | Aux))
                .map(|_| "like-opening");
        };
        let y = next?;
        let (pp, yp) = (w.pos(p), w.pos(y));
        if w.isin(p, &s.likebefore)
            && !(w.norm(p) == "is" && matches!(yp, Adv | Num))
            && !(w.norm(p) == "just" && matches!(yp, Verb | Adv))
        {
            return None;
        }
        let modal = pp == Aux && w.form(p) == Form::Modal;
        if pp == Pron && (w.isin(p, &s.subjpron) || w.norm(p) == "you") || modal && yp != Verb {
            return None; // "I like two", "would like more"
        }
        if pp == Det && w.norm(p) != "that" {
            return matches!(yp, Noun | Adj | Adv | Verb | Num).then_some("like-inside-np");
        }
        if w.isin(p, &s.be)
            && !right
            && (matches!(yp, Adv | Num) || w.norm(y) == "so" || yp == Verb && w.form(y) == Form::Part)
        {
            return Some("like-after-be");
        }
        if pp == Adp && !w.isin(p, &s.tightparticle) && w.norm(p) != "of" {
            return Some("like-after-preposition");
        }
        if yp == Verb && w.form(y) == Form::Base && (modal || w.is(p, &["na", "to"])) {
            return Some("like-before-verb");
        }
        if !right && (yp == Num && matches!(pp, Verb | Adv | Aux | Pron) || yp == Adv && w.isin(y, &s.degree)) {
            return Some("like-before-degree");
        }
        if (w.isin(p, &s.have) || w.is(p, &["get", "got", "need", "want"])) && matches!(yp, Det | Num | Noun | Adj) {
            return Some("like-after-have");
        }
        if left && matches!(yp, Adp | Sconj) || right && matches!(pp, Adv | Cconj | Sconj) {
            return Some("like-set-off");
        }
        if matches!(pp, Cconj | Sconj) && (w.isin(y, &s.subjpron) || w.isin(y, &s.wh)) {
            return Some("like-opening");
        }
        let determined = a.checked_sub(2).is_some_and(|n| w.pos(live[n]) == Det);
        (pp == Adj && yp == Noun && determined).then_some("like-inside-np")
    }
}
