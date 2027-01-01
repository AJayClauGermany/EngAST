//! Phrase matcher for `data/chunks.rules`.
//!
//! All patterns run side by side as one finite automaton, built once. Matching takes time
//! proportional to the text, whatever the patterns.
use crate::data::{self, Sets};
use crate::rules::Test;
use crate::token::Token;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Name of a chunk or token class, as written in the rule file.
pub type Symbol = &'static str;

pub struct Chunks<'s> {
    /// Token classes in the order they are tried: name, column in `moves`, tests.
    symbols: Vec<(Symbol, usize, Vec<Test<'s>>)>,
    /// The column of tokens in no class.
    other: usize,
    /// Per state and symbol, the next state. State 0 is the dead end, 1 the start.
    moves: Vec<Vec<usize>>,
    /// Per state, the chunk that is complete there.
    done: Vec<Option<Symbol>>,
}

#[derive(Default)]
struct Builder {
    edges: Vec<BTreeMap<Symbol, usize>>,
    skips: Vec<Vec<usize>>,
}

impl Builder {
    fn state(&mut self) -> usize {
        self.edges.push(BTreeMap::new());
        self.skips.push(Vec::new());
        self.edges.len() - 1
    }

    /// Alternatives separated by "|". Returns the first and last state.
    fn any(&mut self, words: &mut std::iter::Peekable<std::vec::IntoIter<Symbol>>) -> (usize, usize) {
        let (a, b) = (self.state(), self.state());
        loop {
            let (p, q) = self.sequence(words);
            self.skips[a].push(p);
            self.skips[q].push(b);
            if words.next_if_eq(&"|").is_none() {
                return (a, b);
            }
        }
    }

    fn sequence(&mut self, words: &mut std::iter::Peekable<std::vec::IntoIter<Symbol>>) -> (usize, usize) {
        let a = self.state();
        let mut b = a;
        while let Some(w) = words.next_if(|w| *w != "|" && *w != ")") {
            let (mut p, mut q) = if w == "(" {
                let inner = self.any(words);
                words.next();
                inner
            } else {
                let (p, q) = (self.state(), self.state());
                self.edges[p].insert(w, q);
                (p, q)
            };
            if let Some(op) = words.next_if(|w| ["?", "*", "+"].contains(w)) {
                let (x, y) = (self.state(), self.state());
                self.skips[x].push(p);
                self.skips[q].push(y);
                if op != "+" {
                    self.skips[x].push(y);
                }
                if op != "?" {
                    self.skips[q].push(p);
                }
                (p, q) = (x, y);
            }
            self.skips[b].push(p);
            b = q;
        }
        (a, b)
    }

    fn closure(&self, states: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut todo: Vec<usize> = states.into_iter().collect();
        while let Some(s) = todo.pop() {
            if seen.insert(s) {
                todo.extend(&self.skips[s]);
            }
        }
        seen
    }
}

/// The words of a pattern, with each `let` name replaced by its pattern in brackets.
fn words(body: Symbol, lets: &HashMap<Symbol, Symbol>, out: &mut Vec<Symbol>) {
    let mut rest = body;
    while let Some(c) = rest.chars().next() {
        let n =
            if c.is_ascii_uppercase() { rest.find(|c: char| !c.is_ascii_uppercase()).unwrap_or(rest.len()) } else { 1 };
        let word = &rest[..n];
        rest = &rest[n..];
        if let Some(pattern) = lets.get(word) {
            out.push("(");
            words(pattern, lets, out);
            out.push(")");
        } else if word != " " {
            out.push(word);
        }
    }
}

impl<'s> Chunks<'s> {
    pub fn load(sets: &'s Sets) -> Chunks<'s> {
        let mut symbols = Vec::new();
        let mut names: Vec<Symbol> = Vec::new();
        let mut lets = HashMap::new();
        let mut build = Builder::default();
        let (mut starts, mut finals) = (Vec::new(), BTreeMap::new());
        for line in data::lines(data::CHUNKS) {
            let (kind, rest) = line.split_once(' ').expect("chunks.rules: kind name pattern");
            let (name, body) = rest.trim_start().split_once(' ').expect("chunks.rules: kind name pattern");
            match kind {
                "symbol" => {
                    let column = names.iter().position(|n| *n == name).unwrap_or_else(|| {
                        names.push(name);
                        names.len() - 1
                    });
                    symbols.push((name, column, body.split_whitespace().map(|t| Test::parse(t, sets)).collect()));
                }
                "let" => drop(lets.insert(name, body)),
                _ => {
                    let mut list = Vec::new();
                    words(body, &lets, &mut list);
                    let (a, b) = build.any(&mut list.into_iter().peekable());
                    starts.push(a);
                    finals.insert(b, (finals.len(), name));
                }
            }
        }
        let other = names.iter().position(|n| *n == "PUNCT").expect("chunks.rules: symbol PUNCT");
        // each set of states the patterns can be in together becomes one state
        let mut ids = HashMap::from([(BTreeSet::new(), 0), (build.closure(starts), 1)]);
        let mut todo = vec![BTreeSet::new(), ids.iter().find(|(_, &n)| n == 1).expect("start").0.clone()];
        let (mut moves, mut done) = (Vec::new(), Vec::new());
        let mut n = 0;
        while n < todo.len() {
            let states = todo[n].clone();
            done.push(states.iter().filter_map(|s| finals.get(s)).min().map(|&(_, name)| name));
            let row = names.iter().map(|name| {
                let next = build.closure(states.iter().filter_map(|&s| build.edges[s].get(name).copied()));
                *ids.entry(next).or_insert_with_key(|next| {
                    todo.push(next.clone());
                    todo.len() - 1
                })
            });
            moves.push(row.collect::<Vec<_>>());
            n += 1;
        }
        Chunks { symbols, other, moves, done }
    }

    /// Class of a token: its column in the table and its name.
    pub fn symbol(&self, text: &str, tok: &Token) -> (usize, Symbol) {
        let hit = self.symbols.iter().find(|(_, _, tests)| tests.iter().all(|t| t.best(text, tok)));
        hit.map_or((self.other, "PUNCT"), |&(name, column, _)| (column, name))
    }

    /// The longest chunk at `i` and where it ends. The pattern listed first wins a tie.
    pub fn longest(&self, symbols: &[(usize, Symbol)], i: usize) -> Option<(Symbol, usize)> {
        let (mut state, mut best) = (1, None);
        for (n, &(column, _)) in symbols.iter().enumerate().skip(i) {
            state = self.moves[state][column];
            if state == 0 {
                break;
            }
            if let Some(name) = self.done[state] {
                best = Some((name, n + 1));
            }
        }
        best
    }
}
