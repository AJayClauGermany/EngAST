//! Chunks, then clauses. One left-to-right pass, no backtracking, no failure: anything the
//! grammar has no place for is kept under the role "loose".
use crate::chunks::{Chunks, Symbol};
use crate::data::{self, Map, Sets};
use crate::lexicon::Lexicon;
use crate::names::*;
use crate::speech::Work;
use crate::token::Kind;
use crate::tree::{Arena, Attributes, Link};

pub(crate) struct Grammar<'s> {
    sets: &'s Sets,
    chunks: Chunks<'s>,
    /// Words that open a clause: its role, and whether a subject and verb must follow.
    markers: Map<&'static str, (Role, bool)>,
}

/// What the clause parser reads: a phrase, or a word that is in none.
#[derive(Clone, Copy)]
enum Item {
    Node(usize),
    Token(usize, Symbol),
}

struct Parser<'a> {
    g: &'a Grammar<'a>,
    lx: &'a Lexicon<'a>,
    w: &'a Work<'a>,
    arena: &'a mut Arena,
    items: Vec<Item>,
    p: usize,
}

/// The parts of the clause being read.
#[derive(Default)]
struct Parts {
    subj: Option<usize>,
    pred: Option<usize>,
    obj: Option<usize>,
    aux: Option<usize>,
}

fn is_finite(form: Option<VerbForm>) -> bool {
    matches!(form, Some(VerbForm::Finite | VerbForm::Base))
}

impl<'s> Grammar<'s> {
    pub fn load(sets: &'s Sets) -> Grammar<'s> {
        let markers = data::lines(data::MARKERS).map(|line| {
            let mut parts = line.split('\t');
            let (phrase, role) = parts.next().zip(parts.next()).expect("markers.tsv: phrase<TAB>role");
            let role = Role::from_name(role).unwrap_or_else(|| panic!("markers.tsv: no role {role}"));
            (phrase, (role, parts.next().is_some()))
        });
        Grammar { sets, chunks: Chunks::load(sets), markers: markers.collect() }
    }

    /// Parse one sentence. Returns its node.
    pub fn sentence(&self, lx: &Lexicon, w: &Work, arena: &mut Arena, toks: &[usize]) -> usize {
        Parser { g: self, lx, w, arena, items: Vec::new(), p: 0 }.sentence(toks)
    }
}

impl Parser<'_> {
    fn attrs(&self, node: usize) -> &Attributes {
        &self.arena.0[node].attrs
    }
    fn attrs_mut(&mut self, node: usize) -> &mut Attributes {
        &mut self.arena.0[node].attrs
    }
    fn role(&self, node: usize) -> Option<Role> {
        self.arena.0[node].role
    }
    fn set_role(&mut self, node: usize, role: Role) {
        self.arena.0[node].role = Some(role);
    }
    fn head(&self, node: usize) -> &str {
        self.attrs(node).head.as_deref().unwrap_or("")
    }
    fn head_in(&self, node: usize, words: &[&str]) -> bool {
        words.contains(&self.head(node))
    }

    // -- chunking
    fn chunk(&mut self, toks: &[usize], out: &mut Vec<Item>) {
        let names: Vec<(usize, Symbol)> =
            toks.iter().map(|&t| self.g.chunks.symbol(self.w.text, &self.w.toks[t])).collect();
        let mut i = 0;
        while i < toks.len() {
            let Some((name, end)) = self.g.chunks.longest(&names, i).filter(|(n, _)| *n != "TO" && *n != "WH") else {
                let bare = self.g.chunks.longest(&names, i).map_or(names[i].1, |(name, _)| name);
                out.push(Item::Token(toks[i], bare));
                i += 1;
                continue;
            };
            let names: Vec<Symbol> = names[i..end].iter().map(|n| n.1).collect();
            out.push(Item::Node(self.phrase(name, &toks[i..end], &names)));
            i = end;
        }
    }

    fn phrase(&mut self, name: Symbol, toks: &[usize], names: &[Symbol]) -> usize {
        let w = self.w;
        let mut a = Attributes::default();
        let mut lone_aux = false;
        let (kind, head);
        match name {
            "NP" => {
                kind = NodeKind::NounPhrase;
                let noun = |t: &usize| matches!(w.pos(*t), Pos::Noun | Pos::Propn | Pos::Pron | Pos::X | Pos::Sym);
                head = toks.iter().rposition(noun).unwrap_or(toks.len() - 1);
                if w.pos(toks[head]) == Pos::Pron {
                    a.pronoun = true;
                } else {
                    a.number = match w.form(toks[head]) {
                        Form::Sg => Some(Number::Singular),
                        Form::Pl => Some(Number::Plural),
                        _ => None,
                    };
                }
                a.question = matches!(names[0], "HOW" | "WHDET");
                a.definite = w.isin(toks[0], &self.g.sets.art).then(|| w.norm(toks[0]) == "the");
            }
            "AP" => {
                kind = NodeKind::AdjPhrase;
                head = toks.iter().rposition(|&t| w.pos(t) == Pos::Adj).expect("an adjective");
                a.question = names[0] == "HOW";
            }
            "ADVP" => {
                kind = NodeKind::AdvPhrase;
                head = toks.len() - 1;
                a.question = names[0] == "HOW";
            }
            _ => {
                kind = NodeKind::VerbPhrase;
                let verbs: Vec<usize> = (0..toks.len())
                    .filter(|&n| matches!(names[n], "MODAL" | "AUX" | "VFIN" | "VEN" | "VING"))
                    .collect();
                head = verbs[verbs.len() - 1];
                lone_aux = names.iter().all(|n| matches!(*n, "MODAL" | "AUX" | "NEG" | "ADV"));
                self.verb(&mut a, toks, names, &verbs);
            }
        }
        a.head = Some(w.toks[toks[head]].readings[0].lemma.clone());
        a.head_token = Some(toks[head]);
        let role = |n: usize| {
            let t = toks[n];
            if w.pos(t) == Pos::Punct && kind != NodeKind::VerbPhrase {
                return None;
            }
            Some(match (kind, names[n]) {
                (NodeKind::NounPhrase, _) if w.norm(t) == "whose" => Role::Possessor,
                _ if n == head => Role::Head,
                (NodeKind::NounPhrase, "ART" | "DET" | "DEM" | "PREDET" | "WHDET") => Role::Determiner,
                (NodeKind::NounPhrase, "PPOSS") => Role::Possessor,
                (NodeKind::NounPhrase, "POSS") => Role::Possessive,
                (NodeKind::NounPhrase, "NUM") => Role::Quantity,
                (NodeKind::NounPhrase, "CC") => Role::Coordinator,
                (NodeKind::AdjPhrase | NodeKind::VerbPhrase, "NEG") => Role::Negation,
                (NodeKind::AdvPhrase, _) if w.is(t, &["not", "n't"]) => Role::Negation,
                (NodeKind::VerbPhrase, "MODAL") => Role::Modal,
                (NodeKind::VerbPhrase, "AUX") => Role::Auxiliary,
                (NodeKind::VerbPhrase, "TO") => Role::Infinitive,
                _ => Role::Modifier,
            })
        };
        let children = (0..toks.len()).map(|n| Link::Token(toks[n], role(n))).collect();
        let node = self.arena.add(kind, None, name, children);
        self.arena.0[node].attrs = a;
        self.arena.0[node].lone_aux = lone_aux;
        node
    }

    fn verb(&self, a: &mut Attributes, toks: &[usize], names: &[Symbol], verbs: &[usize]) {
        let w = self.w;
        let (first, last) = (toks[verbs[0]], toks[verbs[verbs.len() - 1]]);
        if w.is(toks[0], &["to", "ta", "na"]) || names.iter().take(2).any(|n| *n == "TO") {
            a.form = Some(VerbForm::Infinitive);
        } else if w.isin(first, &self.g.sets.modal) && w.pos(first) == Pos::Aux {
            a.form = Some(VerbForm::Finite);
            a.modal = Some(w.toks[first].readings[0].lemma.clone());
            a.tense = Some(if matches!(w.lemma(first), "will" | "shall") { Tense::Future } else { Tense::Present });
        } else {
            (a.form, a.tense) = match w.form(first) {
                Form::Base => (Some(VerbForm::Base), Some(Tense::Present)),
                Form::Pres => (Some(VerbForm::Finite), Some(Tense::Present)),
                Form::Past => (Some(VerbForm::Finite), Some(Tense::Past)),
                Form::Part => (Some(VerbForm::Participle), None),
                Form::Ing => (Some(VerbForm::Gerund), None),
                _ => (Some(VerbForm::Finite), None),
            };
        }
        let helper = |lemma: &str| verbs[..verbs.len() - 1].iter().any(|&n| w.lemma(toks[n]) == lemma);
        let progressive = helper("be") && w.form(last) == Form::Ing;
        a.aspect = match (helper("have"), progressive) {
            (true, true) => Some(Aspect::PerfectProgressive),
            (true, false) => Some(Aspect::Perfect),
            (false, true) => Some(Aspect::Progressive),
            (false, false) => None,
        };
        a.passive = helper("be") && w.form(last) == Form::Part;
        a.negated = names.contains(&"NEG");
    }

    // -- grouping: particles, coordination, prepositional phrases
    fn particles(&mut self, items: Vec<Item>) -> Vec<Item> {
        let sets = self.g.sets;
        let mut out: Vec<Item> = Vec::with_capacity(items.len());
        for (k, &x) in items.iter().enumerate() {
            let tok = match x {
                Item::Token(t, _) => Some(t),
                Item::Node(n) => match self.arena.0[n].children[..] {
                    [Link::Token(t, _)] if self.sym(x) == "ADVP" => Some(t),
                    _ => None,
                },
            };
            // the verb is right before, or one noun phrase back
            let verb = match (out.last(), out.iter().rev().nth(1)) {
                (Some(&Item::Node(v)), _) if self.arena.0[v].sym == "VP" => Some((v, true)),
                (Some(&np), Some(&Item::Node(v))) if self.sym(np) == "NP" && self.arena.0[v].sym == "VP" => {
                    Some((v, false))
                }
                _ => None,
            };
            if let (Some(t), Some((verb, adjacent))) = (tok, verb) {
                let particle = self.w.norm(t);
                let before_np = items.get(k + 1).is_some_and(|&n| self.sym(n) == "NP");
                if self.lx.is_phrasal(self.head(verb), particle)
                    && self.attrs(verb).particle.is_none()
                    && (!before_np
                        || adjacent
                            && (sets.tightparticle.contains(particle) || sets.looseparticle.contains(self.head(verb))))
                {
                    self.attrs_mut(verb).particle = Some(particle.to_owned());
                    if adjacent {
                        self.arena.0[verb].children.push(Link::Token(t, Some(Role::Particle)));
                    } else {
                        let node = self.single(t, NodeKind::ParticlePhrase, "PRT");
                        self.set_role(node, Role::Particle);
                        out.push(Item::Node(node));
                    }
                    continue;
                }
            }
            out.push(x);
        }
        out
    }

    /// A phrase of one word.
    fn single(&mut self, t: usize, kind: NodeKind, sym: Symbol) -> usize {
        let node = self.arena.add(kind, None, sym, vec![Link::Token(t, Some(Role::Head))]);
        let head = self.w.toks[t].readings[0].lemma.clone();
        let a = self.attrs_mut(node);
        a.head = Some(head);
        a.head_token = Some(t);
        node
    }

    fn coordinate(&mut self, items: Vec<Item>) -> Vec<Item> {
        let mut out = Vec::with_capacity(items.len());
        let (mut k, mut seen_verb) = (0, false);
        let sym = |p: &Self, n: usize| items.get(n).map_or("", |&x| p.sym(x));
        while k < items.len() {
            match sym(self, k) {
                "VP" if self.finite(items[k]) => seen_verb = true,
                "SUB" | "PUNCT" | "WH" => seen_verb = false,
                _ => {}
            }
            if let (Item::Node(first), "NP") = (items[k], sym(self, k)) {
                let (mut j, mut cc) = (k + 1, None);
                while j < items.len() {
                    let (mut n, mut word) = (j, None);
                    if sym(self, n) == "COMMA" {
                        n += 1;
                    }
                    if let (Some(&Item::Token(t, _)), "CC") = (items.get(n), sym(self, n)) {
                        word = Some(self.w.norm(t));
                        n += 1;
                    }
                    if n == j || sym(self, n) != "NP" {
                        break;
                    }
                    let follows = items[n + 1..].iter().find(|&&x| self.sym(x) != "ADVP");
                    if seen_verb && follows.is_some_and(|&x| self.finite(x)) {
                        break;
                    }
                    j = n + 1;
                    cc = word;
                    if cc.is_some() {
                        break;
                    }
                }
                if let Some(cc) = cc.filter(|&c| c != "but") {
                    let mut children = Vec::with_capacity(j - k);
                    for &part in &items[k..j] {
                        children.push(match part {
                            Item::Node(n) => {
                                self.set_role(n, Role::Conjunct);
                                Link::Node(n)
                            }
                            Item::Token(t, _) => {
                                Link::Token(t, (self.w.pos(t) == Pos::Cconj).then_some(Role::Coordinator))
                            }
                        });
                    }
                    let node = self.arena.add(NodeKind::NounPhrase, None, "NP", children);
                    self.copy_head(first, node);
                    self.attrs_mut(node).coordination = Some(cc.to_owned());
                    out.push(Item::Node(node));
                    k = j;
                    continue;
                }
            }
            out.push(items[k]);
            k += 1;
        }
        out
    }

    fn copy_head(&mut self, from: usize, to: usize) {
        let (head, token) = (self.attrs(from).head.clone(), self.attrs(from).head_token);
        let a = self.attrs_mut(to);
        a.head = head;
        a.head_token = token;
    }

    /// Right to left, so phrases nest inwards.
    fn prepositions(&mut self, items: Vec<Item>) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::with_capacity(items.len());
        for &x in items.iter().rev() {
            let next = out.last().copied();
            match (x, self.sym(x), next, next.map_or("", |n| self.sym(n))) {
                // "out of the box", "from under the bed"
                (Item::Token(t, _), "ADP", Some(Item::Node(pp)), "PP") if self.w.norm(t) != "of" => {
                    self.arena.0[pp].children.insert(0, Link::Token(t, Some(Role::Preposition)));
                    let a = &mut self.arena.0[pp].attrs;
                    a.preposition = Some(format!("{} {}", self.w.norm(t), a.preposition.as_deref().unwrap_or("")));
                }
                (Item::Token(t, _), "ADP", Some(Item::Node(np)), "NP") => {
                    out.pop();
                    self.set_role(np, Role::Object);
                    let children = vec![Link::Token(t, Some(Role::Preposition)), Link::Node(np)];
                    let pp = self.arena.add(NodeKind::PrepPhrase, None, "PP", children);
                    self.copy_head(np, pp);
                    self.attrs_mut(pp).preposition = Some(self.w.norm(t).to_owned());
                    out.push(Item::Node(pp));
                }
                (Item::Node(np), "NP", Some(Item::Node(pp)), "PP")
                    if self.attrs(pp).preposition.as_deref() == Some("of") =>
                {
                    out.pop();
                    self.set_role(pp, Role::Modifier);
                    self.arena.0[np].children.push(Link::Node(pp));
                    out.push(x);
                }
                _ => out.push(x),
            }
        }
        out.reverse();
        out
    }

    // -- sentences
    /// Chunk the tokens, except that what stands in balanced quotes gets its own tree
    /// and acts as one noun phrase outside.
    fn quotes(&mut self, toks: &[usize]) -> Vec<Item> {
        let w = self.w;
        let mut out = Vec::new();
        let (mut from, mut k) = (0, 0);
        while k < toks.len() {
            let close = match w.txt(toks[k]) {
                "\"" => "\"",
                "“" => "”",
                "«" => "»",
                _ => "",
            };
            let end = (!close.is_empty()).then(|| (k + 1..toks.len()).find(|&j| w.txt(toks[j]) == close)).flatten();
            k += 1;
            let Some(end) = end else { continue };
            let (open, inside) = (k - 1, &toks[k..end]);
            // '"unrestricted" strikes': quotes around one word of a phrase are only decoration
            let scare = open > 0 && matches!(w.pos(toks[open - 1]), Pos::Det | Pos::Adj)
                || toks.get(end + 1).is_some_and(|&t| matches!(w.pos(t), Pos::Noun | Pos::Propn));
            let words: Vec<usize> = inside.iter().copied().filter(|&t| w.kind(t) != Kind::Punct).collect();
            if scare || words.is_empty() || end - open + 2 >= toks.len() {
                continue;
            }
            self.chunk(&toks[from..open], &mut out);
            let inner = self.g.sentence(self.lx, w, self.arena, inside);
            self.set_role(inner, Role::Content);
            let children = vec![Link::Token(toks[open], None), Link::Node(inner), Link::Token(toks[end], None)];
            let quote = self.arena.add(NodeKind::Quote, None, "NP", children);
            let text: Vec<&str> = words.iter().map(|&t| w.txt(t)).collect();
            let a = self.attrs_mut(quote);
            a.head = Some(text.join(" ").into());
            a.head_token = Some(words[0]);
            out.push(Item::Node(quote));
            (from, k) = (end + 1, end + 1);
        }
        self.chunk(&toks[from..], &mut out);
        out
    }

    fn sentence(mut self, toks: &[usize]) -> usize {
        let w = self.w;
        let items = self.quotes(toks);
        let items = self.particles(items);
        let items = self.coordinate(items);
        self.items = self.prepositions(items);
        let s = self.arena.add(NodeKind::Sentence, None, "", Vec::new());
        let mut joiner: Option<String> = None;
        let mut main: Option<usize> = None;
        let mut mood = Mood::Fragment;
        while self.p < self.items.len() {
            let c = self.clause(Role::Main);
            match joiner.take() {
                Some(j) if j.is_empty() => self.attrs_mut(c).run_on = true,
                Some(j) => {
                    self.attrs_mut(c).joined_by = Some(j);
                    self.share_subject(main.expect("a clause before the joiner"), c);
                }
                None => {}
            }
            let own = self.attrs(c).mood.expect("every clause has a mood");
            if mood == Mood::Fragment {
                mood = own;
            }
            self.arena.0[s].children.push(Link::Node(c));
            main = Some(c);
            let mut join = String::new();
            while let Some(&Item::Token(t, "COMMA" | "PUNCT" | "CC")) = self.items.get(self.p) {
                let conjunction = w.pos(t) == Pos::Cconj;
                self.arena.0[s].children.push(Link::Token(t, conjunction.then_some(Role::Coordinator)));
                if conjunction {
                    join = w.norm(t).to_owned();
                } else if join.is_empty() {
                    join = w.txt(t).to_owned();
                }
                self.p += 1;
            }
            joiner = Some(join);
        }
        let end = toks.iter().rev().find(|&&t| w.kind(t) == Kind::Punct && w.txt(t).starts_with(['.', '!', '?']));
        let asks = end.is_some_and(|&t| w.txt(t).contains('?'));
        self.attrs_mut(s).mood = Some(if asks { Mood::Interrogative } else { mood });
        s
    }

    /// "I came and saw": the second verb has the subject of the first.
    fn share_subject(&mut self, main: usize, c: usize) {
        let Some(verb) = self.arena.child(c, Role::Predicate) else { return };
        let mood = self.attrs(main).mood;
        if self.arena.child(c, Role::Subject).is_some() || mood == Some(Mood::Imperative) {
            return;
        }
        let a = self.attrs_mut(c);
        a.mood = mood;
        a.shared_subject = true;
        let first = self.arena.child(main, Role::Predicate).map(|v| self.attrs(v));
        let plain = first.is_some_and(|a| a.form == Some(VerbForm::Finite) && a.modal.is_none());
        if self.attrs(verb).form == Some(VerbForm::Base) && plain && self.arena.child(main, Role::Auxiliary).is_none() {
            let a = self.attrs_mut(verb); // "I cook and eat"
            a.form = Some(VerbForm::Finite);
            a.tense = Some(Tense::Present);
        }
    }

    // -- looking ahead
    fn sym(&self, x: Item) -> Symbol {
        match x {
            Item::Node(n) => self.arena.0[n].sym,
            Item::Token(_, s) => s,
        }
    }

    fn peek(&self, k: usize) -> Option<Item> {
        self.items.get(self.p + k).copied()
    }

    /// Chunk name of item k, "" past the end.
    fn name(&self, k: usize) -> Symbol {
        self.items.get(k).map_or("", |&x| self.sym(x))
    }

    /// A verb phrase that can be the verb of a clause?
    fn finite(&self, x: Item) -> bool {
        matches!(x, Item::Node(n) if self.arena.0[n].sym == "VP" && is_finite(self.attrs(n).form))
    }

    /// First token of an item.
    fn lead(&self, x: Item) -> usize {
        match x {
            Item::Node(n) => self.arena.first_token(n),
            Item::Token(t, _) => t,
        }
    }

    /// From item k: a subject followed by its own finite verb?
    fn opens_clause(&self, mut k: usize) -> bool {
        while matches!(self.name(k), "ADVP" | "INTJ") || self.items.get(k).is_some_and(|&x| self.is_day(x)) {
            k += 1;
        }
        let Some(&Item::Node(np)) = self.items.get(k).filter(|&&x| self.sym(x) == "NP") else { return false };
        k += 1;
        while matches!(self.name(k), "ADVP" | "PP") {
            k += 1;
        }
        match self.items.get(k) {
            Some(&x @ Item::Node(vp)) => self.finite(x) && self.agree(np, vp),
            _ => false,
        }
    }

    /// Is the clause at item k missing its object, as a relative clause without "that" must be?
    /// "the milk I bought" yes, "the store I bought some milk" no.
    fn gapped(&self, mut k: usize) -> bool {
        while self.name(k) != "VP" {
            k += 1;
        }
        !matches!(self.name(k + 1), "NP" | "AP") || self.is_time(self.items[k + 1])
    }

    /// Could np be the subject of vp? Rules out "me know" and "the user choose".
    fn agree(&self, np: usize, vp: usize) -> bool {
        let t = self.attrs(np).head_token.expect("a noun phrase has a head");
        if self.w.isin(t, &self.g.sets.objpron) {
            return false;
        }
        self.attrs(vp).form != Some(VerbForm::Base)
            || self.attrs(np).coordination.is_some()
            || self.w.form(t) == Form::Pl
            || self.w.is(
                t,
                &["i", "you", "we", "they", "who", "that", "which", "these", "those", "people", "all", "some", "many"],
            )
    }

    /// A subordinating phrase at item `at`: its role and number of items.
    fn marker(&self, at: usize) -> Option<(Role, usize)> {
        let mut words = String::new();
        let mut best = None;
        for (n, &x) in self.items.iter().skip(at).take(5).enumerate() {
            let mut add = |t| {
                if !words.is_empty() {
                    words.push(' ');
                }
                words.push_str(self.w.norm(t));
                words.len() < 40 // no marker is longer
            };
            let short = match x {
                Item::Node(node) => self.arena.each_token(node, &mut add),
                Item::Token(t, _) => add(t),
            };
            if !short {
                break;
            }
            if let Some(&(role, strict)) = self.g.markers.get(words.as_str()) {
                best = Some((role, n + 1, strict));
            }
        }
        let (role, n, strict) = best?;
        // "So I went", "- So I went": nothing for it to be the result of
        let nothing = |&x: &Item| matches!(self.sym(x), "PUNCT" | "COMMA");
        let result_of_nothing = role == Role::Result && self.items[..at].iter().all(nothing);
        (!result_of_nothing && (!strict || self.opens_clause(at + n))).then_some((role, n))
    }

    /// Does a new clause, or a second verb for the same subject, start at item k?
    fn coordinates(&self, mut k: usize) -> bool {
        if self.opens_clause(k) {
            return true;
        }
        while matches!(self.name(k), "ADVP" | "INTJ" | "COMMA") {
            k += 1;
        }
        match self.items.get(k) {
            None => false,
            Some(&x) if self.sym(x) == "VP" => self.finite(x),
            Some(_) => self.marker(k).is_some(),
        }
    }

    /// Do `count` finite verbs follow from item k, before the next break?
    fn finite_later(&self, k: usize, count: usize) -> bool {
        let rest = self.items.iter().skip(k).take_while(|&&x| !matches!(self.sym(x), "PUNCT" | "CC" | "SUB"));
        rest.filter(|&&x| self.finite(x)).nth(count - 1).is_some()
    }

    fn clause_after(&self, mut k: usize) -> bool {
        while matches!(self.name(k), "COMMA" | "ADVP") {
            k += 1;
        }
        self.opens_clause(k)
    }

    /// "yesterday" and friends: nouns that act as adverbs.
    fn is_day(&self, x: Item) -> bool {
        matches!(x, Item::Node(n) if self.arena.0[n].sym == "NP" && self.arena.0[n].children.len() == 1
            && self.head_in(n, &["today", "tomorrow", "yesterday", "tonight"]))
    }

    fn is_time(&self, x: Item) -> bool {
        matches!(x, Item::Node(n) if self.g.sets.timenoun.contains(self.head(n)) && self.attrs(n).coordination.is_none())
    }

    /// Can a clause follow that describes it? "the man I saw", "everything I saw", not "him I saw".
    fn describable(&self, np: usize) -> bool {
        !self.attrs(np).pronoun || self.g.sets.headpron.contains(self.head(np))
    }

    /// The noun phrase that was read last, if nothing came after it.
    fn last_np(&self, c: usize) -> Option<usize> {
        let quote = |t| {
            self.w.pos(t) == Pos::Punct
                && matches!(self.w.txt(t), "\"" | "'" | "“" | "”" | "‘" | "’" | "(" | ")" | "[" | "]")
        };
        let mut last = *self.arena.0[c].children.iter().rev().find(|l| !matches!(l, Link::Token(t, _) if quote(*t)))?;
        loop {
            let Link::Node(n) = last else { return None };
            match self.arena.0[n].kind {
                NodeKind::PrepPhrase => {
                    last = match self.arena.child(n, Role::Object) {
                        Some(object) => Link::Node(object),
                        None => *self.arena.0[n].children.last()?,
                    }
                }
                NodeKind::NounPhrase => return Some(n),
                _ => return None,
            }
        }
    }

    // -- building
    /// Move the next item into clause c. Returns it if it is a node.
    fn take(&mut self, c: usize, role: Role) -> Option<usize> {
        let x = self.items[self.p];
        self.p += 1;
        match x {
            Item::Node(n) => {
                self.set_role(n, role);
                self.arena.0[c].children.push(Link::Node(n));
                Some(n)
            }
            Item::Token(t, _) => {
                let role = (role != Role::Loose || self.w.pos(t) != Pos::Punct).then_some(role);
                self.arena.0[c].children.push(Link::Token(t, role));
                None
            }
        }
    }

    /// Parse a subordinate clause that `marker` items open, and hang it on host.
    fn sub(&mut self, parent: usize, role: Role, marker: usize, host: Option<usize>) -> usize {
        let mut lead = Vec::new();
        for k in 0..marker {
            match self.items[self.p + k] {
                Item::Node(n) => lead.extend(self.arena.tokens(n)),
                Item::Token(t, _) => lead.push(t),
            }
        }
        self.p += marker;
        let c = self.clause(role);
        if !lead.is_empty() {
            let words: Vec<&str> = lead.iter().map(|&t| self.w.norm(t)).collect();
            self.attrs_mut(c).marker = Some(words.join(" "));
            let links = lead.iter().map(|&t| Link::Token(t, Some(Role::Marker)));
            self.arena.0[c].children.splice(0..0, links);
        }
        let host = host.unwrap_or(parent);
        if host != parent {
            // keep source order: in "Kim, who left" the comma moves inside with the clause
            let all = &self.arena.0[parent].children;
            let punct = |l: &&Link| matches!(l, Link::Token(t, _) if self.w.pos(*t) == Pos::Punct);
            let keep = all.len() - all.iter().rev().take_while(punct).count();
            let tail = self.arena.0[parent].children.split_off(keep);
            self.arena.0[host].children.extend(tail);
        }
        self.arena.0[host].children.push(Link::Node(c));
        c
    }

    fn clause(&mut self, role: Role) -> usize {
        let c = self.arena.add(NodeKind::Clause, Some(role), "", Vec::new());
        let start = self.p;
        let mut x = Parts::default();
        let mut asked = false; // a question word was read
        let mut conj = None; // role to repeat after "and"
        while let Some(item) = self.peek(0) {
            if !self.step(c, role, start, item, &mut x, &mut asked, &mut conj) {
                break;
            }
        }
        self.finish(c, role, &x);
        c
    }

    /// Read one item into clause c. False if the clause ends before it.
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        c: usize,
        role: Role,
        start: usize,
        item: Item,
        x: &mut Parts,
        asked: &mut bool,
        conj: &mut Option<Role>,
    ) -> bool {
        let sets = self.g.sets;
        let sub = role != Role::Main;
        let s = self.sym(item);
        let next = self.peek(1);
        let next_name = self.name(self.p + 1);
        let next_finite = next.is_some_and(|n| self.finite(n));

        if s == "COMMA" || s == "PUNCT" {
            if x.pred.is_some() {
                if !sub && s == "COMMA" && self.marker(self.p + 1).is_some() {
                    self.take(c, Role::Loose); // "it rained, so we stayed home": belongs to this clause
                    return true;
                }
                let ahead = self.opens_clause(self.p + 1)
                    || next_finite
                    || matches!(next, Some(Item::Node(n)) if self.head(n) == "then");
                let ends = if sub {
                    ahead
                        || role == Role::Relative
                        || next.is_none()
                        || matches!(next_name, "CC" | "INTJ" | "ADVP" | "SUB" | "WH")
                } else {
                    ahead || next_name == "CC" && self.coordinates(self.p + 2)
                };
                if ends {
                    return false;
                }
            }
            let text = self.w.txt(self.lead(item));
            let separates = matches!(text, ";" | ":" | "-" | "–" | "—" | "--" | "..." | "…");
            if !sub
                && s == "PUNCT"
                && separates
                && next.is_some()
                && (x.pred.is_some() || text == ":")
                && self.p > start
            {
                return false;
            }
            self.take(c, Role::Loose);
            return true;
        }

        if s == "CC" {
            if x.pred.is_some() && self.coordinates(self.p + 1) {
                return false;
            }
            let last = self.arena.nodes(c).next_back().and_then(|n| self.role(n));
            *conj = last.map(|r| match r {
                Role::Subject | Role::Object | Role::Complement | Role::Modifier | Role::Apposition | Role::Topic => r,
                _ => Role::Loose, // "he left and the dog": nothing there to join
            });
            self.take(c, Role::Coordinator);
            return true;
        }

        if sub
            && x.pred.is_some()
            && s == "ADVP"
            && next.is_some()
            && matches!(item, Item::Node(n) if self.head(n) == "then")
        {
            return false;
        }

        // "if ...", "because ...", "as soon as ..."
        let next_aux = matches!(next, Some(Item::Node(n)) if next_name == "VP" && self.arena.0[n].lone_aux);
        let question = matches!(s, "WH" | "ADVP") && x.pred.is_none() && !*asked && next_aux;
        let marker = if question { None } else { self.marker(self.p) };
        if let Some((kind, n)) = marker.filter(|m| !(self.p == start && sub && m.0 == role)) {
            self.marked(c, s, kind, n, x);
            return true;
        }

        let lead = self.lead(item);
        let np = self.last_np(c);
        let alone = matches!(item, Item::Node(n) if self.arena.0[n].children.len() == 1);
        let relative = s == "NP" && alone && self.w.isin(lead, &sets.relpron) && self.w.pos(lead) == Pos::Pron;
        if matches!(s, "SUB" | "WH") || relative && np.is_some() {
            self.opener(c, role, item, lead, x, asked);
            return true;
        }

        if let Item::Node(n) = item {
            let whose = self.w.norm(lead) == "whose";
            if self.attrs(n).question && (!whose || np.is_none()) && next.is_some() {
                let clause_next = self.opens_clause(self.p + 1);
                if x.pred.is_some() && (clause_next || s == "NP" && next_finite) {
                    self.sub(c, Role::Complement, 0, None); // "I know which one you want"
                    return true;
                }
                let inverted = next_aux && self.name(self.p + 2) == "NP";
                if s == "NP" && x.pred.is_none() && x.subj.is_none() && (inverted || clause_next) {
                    let be = matches!(next, Some(Item::Node(v)) if next_name == "VP" && self.head(v) == "be");
                    // "which one do you want"
                    self.take(c, if self.is_time(item) && !be { Role::Modifier } else { Role::Object });
                    return true;
                }
            }
            if let Some(host) =
                np.filter(|&h| s == "NP" && whose && !alone && self.p != start && !self.attrs(h).pronoun)
            {
                self.sub(c, Role::Relative, 0, Some(host)); // "the man whose car broke"
                return true;
            }
            if s == "VP" {
                return self.verb_phrase(c, sub, item, n, x);
            }
            if s == "NP" {
                return self.noun_phrase(c, role, start, item, n, x, conj);
            }
        }

        if s == "ADP" {
            if let Some(Item::Node(v)) = next.filter(|_| next_name == "VP") {
                let form = self.attrs(v).form;
                if matches!(form, Some(VerbForm::Gerund | VerbForm::Participle | VerbForm::Base)) {
                    self.sub(c, Role::Gerund, 1, None); // "by clicking the button"
                    return true;
                }
            }
            if next_name == "WH" {
                self.sub(c, Role::Complement, 1, None); // "about what we did"
                return true;
            }
        }
        let role = match s {
            "PP" | "ADVP" => Role::Modifier,
            "AP" => Role::Complement,
            "INTJ" => Role::Interjection,
            "ADP" => Role::Stranded,
            "PRT" => Role::Particle,
            _ => Role::Loose,
        };
        self.take(c, role);
        *conj = None;
        true
    }

    /// A clause that a marker of n items opens.
    fn marked(&mut self, c: usize, s: Symbol, kind: Role, n: usize, x: &Parts) {
        if x.pred.is_none()
            && x.subj.is_some()
            && matches!(kind, Role::Time | Role::Place)
            && matches!(s, "WH" | "ADVP")
        {
            if let Some(np) = self.last_np(c) {
                self.sub(c, Role::Relative, n, Some(np));
                return;
            }
        }
        self.sub(c, kind, n, None);
        while x.pred.is_none() && self.name(self.p) == "CC" && self.opens_clause(self.p + 1) {
            let word = self.w.norm(self.lead(self.items[self.p])).to_owned();
            self.take(c, Role::Coordinator);
            let more = self.sub(c, kind, 0, None);
            self.attrs_mut(more).joined_by = Some(word);
        }
        if x.pred.is_none() && self.name(self.p) == "COMMA" {
            self.take(c, Role::Loose);
        }
    }

    /// "that", "who", "what" and the like.
    fn opener(&mut self, c: usize, role: Role, item: Item, word: usize, x: &mut Parts, asked: &mut bool) {
        let w = self.w;
        let next = self.peek(1);
        let after = self.name(self.p + 1);
        let pos = w.pos(word);
        let mut np = self.last_np(c);
        if np.is_none() && w.norm(word) != "that" && self.arena.0[c].children.len() > 1 {
            // look past the comma in "Kim, who left"
            if let Some(&comma @ Link::Token(t, _)) = self.arena.0[c].children.last() {
                if w.txt(t) == "," {
                    self.arena.0[c].children.pop();
                    np = self.last_np(c);
                    self.arena.0[c].children.push(comma);
                }
            }
        }
        if let Some(np) = np.filter(|&n| !self.attrs(n).pronoun) {
            if w.isin(word, &self.g.sets.relpron) && matches!(after, "VP" | "NP" | "ADVP") {
                // "the man who left": who is the subject. "the book that I read": only a marker
                let marker = usize::from(after == "NP" || pos == Pos::Sconj);
                self.sub(c, Role::Relative, marker, Some(np));
                return;
            }
        }
        if pos == Pos::Sconj {
            if next.is_none() {
                self.take(c, Role::Loose);
            } else {
                self.sub(c, Role::Complement, 1, None);
            }
            return;
        }
        if x.pred.is_some() && matches!(item, Item::Token(..)) {
            self.sub(c, Role::Complement, 0, None);
            return;
        }
        if role == Role::Main
            && x.subj.is_none()
            && x.pred.is_none()
            && self.opens_clause(self.p + 1)
            && self.finite_later(self.p + 1, 2)
        {
            let clause = self.sub(c, Role::Subject, 0, None); // "what he did was wrong"
            x.subj = Some(clause);
            return;
        }
        // question word, or the wh-word heading this clause
        let noun = matches!(pos, Pos::Pron | Pos::Det);
        let (kind, sym) = if noun { (NodeKind::NounPhrase, "NP") } else { (NodeKind::AdvPhrase, "ADVP") };
        let n = self.single(word, kind, sym);
        self.attrs_mut(n).question = true;
        self.items[self.p] = Item::Node(n);
        *asked = true;
        let aux = matches!(next, Some(Item::Node(v)) if self.arena.0[v].lone_aux);
        let inverted = aux && self.name(self.p + 2) == "NP";
        if noun && after == "VP" && !inverted {
            x.subj = self.take(c, Role::Subject);
        } else {
            self.take(c, if noun { Role::Object } else { Role::Modifier });
        }
    }

    fn verb_phrase(&mut self, c: usize, sub: bool, item: Item, v: usize, x: &mut Parts) -> bool {
        let sets = self.g.sets;
        let form = self.attrs(v).form;
        let finite = self.finite(item);
        let Some(pred) = x.pred else {
            if x.subj.is_none()
                && !sub
                && !finite
                && form != Some(VerbForm::Participle)
                && self.finite_later(self.p + 1, 1)
            {
                // "Having a pet isn't easy" / "To unsubscribe, click here"
                let role = if form == Some(VerbForm::Infinitive) { Role::Infinitive } else { Role::Gerund };
                let clause = self.sub(c, role, 0, None);
                if self.peek(0).is_some_and(|n| self.finite(n)) {
                    self.attrs_mut(clause).form = form;
                    self.set_role(clause, Role::Subject);
                    x.subj = Some(clause);
                }
                return true;
            }
            let np_next = matches!(self.peek(1), Some(Item::Node(_))) && self.name(self.p + 1) == "NP";
            if self.arena.0[v].lone_aux && x.subj.is_none() && np_next && finite {
                x.aux = self.take(c, Role::Predicate);
                x.pred = x.aux;
                self.attrs_mut(c).inverted = true;
                return true;
            }
            if x.subj.is_some()
                && !finite
                && form != Some(VerbForm::Infinitive)
                && !sub
                && self.finite_later(self.p + 1, 1)
            {
                // "the files created yesterday are gone"
                if let Some(np) = self.last_np(c) {
                    self.sub(c, Role::Relative, 0, Some(np));
                    return true;
                }
            }
            x.pred = self.take(c, Role::Predicate);
            return true;
        };
        if let Some(aux) = x.aux.filter(|&a| a == pred && self.arena.0[a].lone_aux) {
            let be = self.head(aux) == "be";
            if x.subj.is_some()
                && x.obj.is_none()
                && form != Some(VerbForm::Infinitive)
                && !(be && form == Some(VerbForm::Base))
            {
                self.set_role(aux, Role::Auxiliary);
                let Attributes { tense, modal, negated, .. } = self.attrs(aux).clone();
                let first = self.arena.first_token(v);
                let passive = be && self.w.form(first) == Form::Part;
                let a = self.attrs_mut(v);
                a.tense = tense.or(a.tense);
                a.modal = modal.or(a.modal.take());
                a.negated |= negated;
                a.form = Some(VerbForm::Finite);
                a.passive |= passive;
                x.pred = self.take(c, Role::Predicate);
                return true;
            }
        }
        if !finite {
            let (role, host) = match form {
                Some(VerbForm::Infinitive) => (Role::Infinitive, None),
                Some(VerbForm::Gerund) => (Role::Gerund, None),
                _ => (Role::Participle, self.last_np(c).filter(|&n| self.role(n) == Some(Role::Object))),
            };
            self.sub(c, role, 0, host);
            return true;
        }
        let takes_verb = if x.obj.is_some() {
            sets.bareinf.contains(self.head(pred))
        } else {
            self.head_in(pred, &["help", "go", "come", "let"])
        };
        if form == Some(VerbForm::Base) && takes_verb {
            self.sub(c, Role::Complement, 0, None);
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn noun_phrase(
        &mut self,
        c: usize,
        role: Role,
        start: usize,
        item: Item,
        n: usize,
        x: &mut Parts,
        conj: &mut Option<Role>,
    ) -> bool {
        let sets = self.g.sets;
        let opens = self.opens_clause(self.p);
        let Some(pred) = x.pred else {
            match (x.subj, *conj) {
                (None, _) if self.is_time(item) && self.clause_after(self.p + 1) => {
                    self.take(c, Role::Modifier);
                }
                (None, _) => x.subj = self.take(c, Role::Subject),
                (Some(_), Some(role)) => {
                    self.take(c, role);
                }
                (Some(subj), None) => {
                    if opens
                        && self.gapped(self.p)
                        && self.last_np(c) == Some(subj)
                        && self.describable(subj)
                        && self.finite_later(self.p + 1, 2)
                    {
                        self.sub(c, Role::Relative, 0, Some(subj));
                    } else {
                        self.demote(subj);
                        x.subj = self.take(c, Role::Subject);
                    }
                }
            }
            *conj = None;
            return true;
        };
        if role == Role::Relative && self.is_time(item) {
            self.take(c, Role::Modifier); // "the film I saw last night was good"
            return true;
        }
        let there = x.subj.is_some_and(|s| self.head(s) == "there");
        if x.aux == Some(pred) && (x.subj.is_none() || there && self.head(pred) == "be") {
            if let Some(subj) = x.subj {
                self.set_role(subj, Role::Expletive);
            }
            x.subj = self.take(c, Role::Subject);
            return true;
        }
        if x.subj.is_none()
            && x.obj.is_none()
            && self.head_in(pred, &["come", "go"])
            && matches!(self.arena.0[c].children[0], Link::Node(f) if self.head_in(f, &["here", "there"]))
        {
            x.subj = self.take(c, Role::Subject); // "here comes the bus"
            return true;
        }
        if opens {
            let np = self.last_np(c);
            let clausal = sets.clausal.contains(self.head(pred));
            let plain = matches!(role, Role::Gerund | Role::Infinitive) && !clausal;
            if x.obj.is_none() && np.is_none() && self.head(pred) != "be" && !plain || clausal && np == x.obj {
                self.sub(c, Role::Complement, 0, None);
                return true;
            }
            if let Some(host) = np.filter(|&h| self.describable(h) && matches!(role, Role::Main | Role::Relative)) {
                if self.gapped(self.p) && !self.w.isin(self.lead(item), &sets.art) {
                    self.sub(c, Role::Relative, 0, Some(host));
                    return true;
                }
            }
            if self.p > start && !(plain && x.obj.is_none()) {
                return false;
            }
        }
        let after_punct = matches!(self.arena.0[c].children.last(), Some(Link::Token(..)));
        if let Some(role) = conj.take() {
            self.take(c, role);
        } else if self.is_time(item)
            && (x.obj.is_some()
                || matches!(self.peek(1), Some(Item::Node(a)) if self.head_in(a, &["ago", "later", "earlier"]))
                || self.head_in(n, &["today", "tomorrow", "yesterday", "tonight"])
                || self.w.is(self.lead(item), &["last", "next", "every", "this"]))
        {
            self.take(c, Role::Modifier);
        } else if let Some(subj) = x.subj.filter(|_| there && self.head(pred) == "be" && x.obj.is_none()) {
            self.set_role(subj, Role::Expletive); // "there is a door": the door is what there is
            x.subj = self.take(c, Role::Subject);
            x.obj = x.subj;
        } else if let Some(obj) = x.obj {
            let adjacent = self.arena.0[c].children.last() == Some(&Link::Node(obj));
            if self.role(obj) == Some(Role::Object) && adjacent && sets.ditransitive.contains(self.head(pred)) {
                self.set_role(obj, Role::IndirectObject);
                x.obj = self.take(c, Role::Object);
            } else {
                self.take(c, if after_punct { Role::Apposition } else { Role::Modifier });
            }
        } else {
            let links = sets.linking.contains(self.head(pred)) && !self.attrs(pred).passive;
            x.obj = self.take(c, if links { Role::Complement } else { Role::Object });
        }
        true
    }

    /// It looked like the subject, but another one came, or no verb did.
    fn demote(&mut self, subj: usize) {
        let clause = self.arena.0[subj].kind == NodeKind::Clause;
        self.set_role(subj, if clause { Role::Complement } else { Role::Topic });
    }

    /// Settle the mood, and what only the whole clause can tell.
    fn finish(&mut self, c: usize, role: Role, x: &Parts) {
        let main = role == Role::Main;
        let Some(pred) = x.pred else {
            self.attrs_mut(c).mood = Some(Mood::Fragment);
            if let Some(subj) = x.subj {
                self.demote(subj);
            }
            return;
        };
        let inverted = self.attrs(c).inverted;
        let asks =
            self.arena.0[c].children.iter().take(2).any(|l| matches!(l, Link::Node(n) if self.attrs(*n).question));
        let form = self.attrs(pred).form;
        let mood = if inverted && self.fronted(c) {
            Mood::Declarative
        } else if inverted || main && asks {
            Mood::Interrogative
        } else if x.subj.is_none() && main && form == Some(VerbForm::Base) {
            Mood::Imperative
        } else if x.subj.is_none() && main && !is_finite(form) {
            Mood::Fragment
        } else {
            Mood::Declarative
        };
        self.attrs_mut(c).mood = Some(mood);
        if self.g.sets.linking.contains(self.head(pred)) {
            let asked: Vec<usize> = self.arena.nodes(c).collect();
            for n in asked {
                if self.role(n) == Some(Role::Object) && self.attrs(n).question {
                    self.set_role(n, Role::Complement); // "what is the time"
                }
            }
        }
        if let Some(subj) = x.subj.filter(|&s| self.head(s) == "there" && self.role(s) == Some(Role::Subject)) {
            self.set_role(subj, Role::Expletive); // "there seems to be a problem"
        }
        for v in [x.pred, x.aux].into_iter().flatten() {
            if std::mem::take(&mut self.attrs_mut(v).negated) {
                self.attrs_mut(c).negated = true;
            }
        }
        if form == Some(VerbForm::Base) {
            let a = self.attrs_mut(pred);
            if x.subj.is_some() && role != Role::Infinitive {
                a.form = Some(VerbForm::Finite); // "they run": looks like the base form, but is not
            } else {
                a.tense = None;
            }
        }
    }

    /// Is the verb before its subject because of what comes first, and not to ask?
    /// "here is your order", "on the table is a book", "never have I seen it".
    fn fronted(&self, c: usize) -> bool {
        let children = &self.arena.0[c].children;
        let verb = |l: &Link| matches!(l, Link::Node(n) if self.arena.0[*n].kind == NodeKind::VerbPhrase);
        let Some(at) = children.iter().position(verb).filter(|&n| n > 0) else { return false };
        let Link::Node(first) = children[at - 1] else { return false };
        if self.attrs(first).question {
            return false;
        }
        match self.arena.0[first].kind {
            NodeKind::PrepPhrase => self.arena.each_token(first, &mut |t| !self.w.isin(t, &self.g.sets.wh)),
            NodeKind::AdvPhrase => {
                self.head_in(first, &["here", "there", "never", "rarely", "seldom", "nor", "neither"])
            }
            _ => false,
        }
    }
}
