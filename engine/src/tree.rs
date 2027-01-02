//! The tree, and read access to it.
use crate::document::Document;
use crate::names::*;
use crate::token::Token;
use std::borrow::Cow;
use std::ops::Range;

/// What is known about a node besides its kind and role. Fields that do not apply are empty;
/// `docs/format.md` says which can appear where.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Attributes {
    /// Dictionary form of the main word.
    pub head: Option<Cow<'static, str>>,
    /// Token number of the main word.
    pub head_token: Option<usize>,
    pub mood: Option<Mood>,
    /// The words that open a subordinate clause.
    pub marker: Option<String>,
    pub negated: bool,
    /// The verb comes before the subject.
    pub inverted: bool,
    /// The word or punctuation between this clause and the one before.
    pub joined_by: Option<String>,
    /// Nothing stands between this clause and the one before.
    pub run_on: bool,
    /// No subject of its own: it uses the one before.
    pub shared_subject: bool,
    pub form: Option<VerbForm>,
    pub tense: Option<Tense>,
    pub aspect: Option<Aspect>,
    pub passive: bool,
    pub modal: Option<Cow<'static, str>>,
    pub particle: Option<String>,
    pub preposition: Option<String>,
    pub number: Option<Number>,
    /// "the" is true, "a" is false.
    pub definite: Option<bool>,
    pub pronoun: bool,
    pub question: bool,
    /// The word that joins the parts of a list.
    pub coordination: Option<String>,
    /// The rule that started this sentence in text without punctuation.
    pub split_rule: Option<&'static str>,
}

/// Value of an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Text(&'a str),
    Number(usize),
    Flag(bool),
}

impl std::fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Text(s) => f.write_str(s),
            Value::Number(n) => n.fmt(f),
            Value::Flag(b) => b.fmt(f),
        }
    }
}

impl Attributes {
    /// Name and value of everything that is known, as in the JSON.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, Value<'_>)> {
        let flag = |on: bool| on.then_some(Value::Flag(true));
        [
            ("mood", self.mood.map(|x| Value::Text(x.as_str()))),
            ("preposition", self.preposition.as_deref().map(Value::Text)),
            ("head", self.head.as_deref().map(Value::Text)),
            ("head_token", self.head_token.map(Value::Number)),
            ("marker", self.marker.as_deref().map(Value::Text)),
            ("negated", flag(self.negated)),
            ("inverted", flag(self.inverted)),
            ("joined_by", self.joined_by.as_deref().map(Value::Text)),
            ("run_on", flag(self.run_on)),
            ("shared_subject", flag(self.shared_subject)),
            ("form", self.form.map(|x| Value::Text(x.as_str()))),
            ("tense", self.tense.map(|x| Value::Text(x.as_str()))),
            ("aspect", self.aspect.map(|x| Value::Text(x.as_str()))),
            ("voice", self.passive.then_some(Value::Text("passive"))),
            ("modal", self.modal.as_deref().map(Value::Text)),
            ("particle", self.particle.as_deref().map(Value::Text)),
            ("number", self.number.map(|x| Value::Text(x.as_str()))),
            ("definite", self.definite.map(Value::Flag)),
            ("pronoun", flag(self.pronoun)),
            ("question", flag(self.question)),
            ("coordination", self.coordination.as_deref().map(Value::Text)),
            ("split_rule", self.split_rule.map(Value::Text)),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Link {
    Node(usize),
    Token(usize, Option<Role>),
}

#[derive(Clone, Debug)]
pub(crate) struct NodeData {
    pub kind: NodeKind,
    pub role: Option<Role>,
    pub children: Vec<Link>,
    pub attrs: Attributes,
    /// Chunk name, used by the parser only.
    pub sym: &'static str,
    /// Verb phrase of auxiliaries only, used by the parser only.
    pub lone_aux: bool,
}

/// All nodes of a document. Nodes refer to each other by index.
#[derive(Clone, Debug, Default)]
pub(crate) struct Arena(pub Vec<NodeData>);

impl Arena {
    pub fn add(&mut self, kind: NodeKind, role: Option<Role>, sym: &'static str, children: Vec<Link>) -> usize {
        self.0.push(NodeData { kind, role, children, attrs: Attributes::default(), sym, lone_aux: false });
        self.0.len() - 1
    }

    /// Call f with each token under a node, in order, until it returns false.
    pub fn each_token(&self, node: usize, f: &mut dyn FnMut(usize) -> bool) -> bool {
        self.0[node].children.iter().all(|c| match *c {
            Link::Node(n) => self.each_token(n, f),
            Link::Token(t, _) => f(t),
        })
    }

    pub fn tokens(&self, node: usize) -> Vec<usize> {
        let mut out = Vec::new();
        self.each_token(node, &mut |t| {
            out.push(t);
            true
        });
        out
    }

    pub fn first_token(&self, node: usize) -> usize {
        let mut first = 0;
        self.each_token(node, &mut |t| {
            first = t;
            false
        });
        first
    }

    /// How many nodes are inside each other, at most.
    pub fn depth(&self, node: usize) -> usize {
        1 + self.nodes(node).map(|n| self.depth(n)).max().unwrap_or(0)
    }

    /// First and last token under a node.
    pub fn ends(&self, node: usize) -> (usize, usize) {
        let mut last = node;
        loop {
            match self.0[last].children.last() {
                Some(&Link::Node(n)) => last = n,
                Some(&Link::Token(t, _)) => return (self.first_token(node), t),
                None => unreachable!("every node holds at least one token"),
            }
        }
    }

    /// First direct child node with this role.
    pub fn child(&self, node: usize, role: Role) -> Option<usize> {
        self.nodes(node).find(|&n| self.0[n].role == Some(role))
    }

    pub fn nodes(&self, node: usize) -> impl DoubleEndedIterator<Item = usize> + '_ {
        self.0[node].children.iter().filter_map(|c| match *c {
            Link::Node(n) => Some(n),
            Link::Token(..) => None,
        })
    }
}

/// A node of the tree: a sentence, clause or phrase.
#[derive(Clone, Copy)]
pub struct Node<'d> {
    pub(crate) doc: &'d Document,
    pub(crate) id: usize,
}

/// A word or punctuation mark in the tree.
#[derive(Clone, Copy)]
pub struct Word<'d> {
    pub(crate) doc: &'d Document,
    pub(crate) index: usize,
    pub(crate) role: Option<Role>,
}

/// A child of a node.
#[derive(Clone, Copy, Debug)]
pub enum Child<'d> {
    Node(Node<'d>),
    Word(Word<'d>),
}

impl<'d> Node<'d> {
    fn data(&self) -> &'d NodeData {
        &self.doc.arena.0[self.id]
    }

    pub fn kind(&self) -> NodeKind {
        self.data().kind
    }

    /// Its job inside its parent. Only a top-level sentence has none.
    pub fn role(&self) -> Option<Role> {
        self.data().role
    }

    pub fn attributes(&self) -> &'d Attributes {
        &self.data().attrs
    }

    /// Dictionary form of the main word. Sentences and clauses have none.
    pub fn head(&self) -> Option<&'d str> {
        self.data().attrs.head.as_deref()
    }

    /// Nodes and words directly below, in text order.
    pub fn children(&self) -> impl DoubleEndedIterator<Item = Child<'d>> {
        let doc = self.doc;
        self.data().children.iter().map(move |c| match *c {
            Link::Node(id) => Child::Node(Node { doc, id }),
            Link::Token(index, role) => Child::Word(Word { doc, index, role }),
        })
    }

    /// Nodes directly below.
    pub fn nodes(&self) -> impl DoubleEndedIterator<Item = Node<'d>> {
        let doc = self.doc;
        doc.arena.nodes(self.id).map(move |id| Node { doc, id })
    }

    /// First node directly below with this role.
    pub fn child(&self, role: Role) -> Option<Node<'d>> {
        self.nodes().find(|n| n.role() == Some(role))
    }

    /// This node and every node below it, in text order.
    pub fn walk(&self) -> impl Iterator<Item = Node<'d>> {
        let mut todo = vec![*self];
        std::iter::from_fn(move || {
            let node = todo.pop()?;
            todo.extend(node.nodes().rev());
            Some(node)
        })
    }

    /// Where the node is in the text, in bytes. May include hidden words in between.
    pub fn span(&self) -> Range<usize> {
        let (first, last) = self.doc.arena.ends(self.id);
        self.doc.tokens[first].start..self.doc.tokens[last].end
    }

    /// The exact text under this node, hidden words included.
    pub fn source(&self) -> &'d str {
        &self.doc.text[self.span()]
    }

    /// The text of this node without hidden words.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut end = None;
        for t in self.doc.arena.tokens(self.id) {
            let tok = &self.doc.tokens[t];
            let s = &self.doc.text[tok.span()];
            let glued = end.map_or(true, |e| e == tok.start) || tok.pos() == Pos::Punct && ",.;:!?)".contains(s);
            if !glued {
                out.push(' ');
            }
            out.push_str(s);
            end = Some(tok.end);
        }
        out
    }
}

impl<'d> Word<'d> {
    pub fn role(&self) -> Option<Role> {
        self.role
    }

    /// Index into [`Document::tokens`].
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn token(&self) -> &'d Token {
        &self.doc.tokens[self.index]
    }

    pub fn text(&self) -> &'d str {
        &self.doc.text[self.token().span()]
    }
}

impl std::fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}({:?})", self.kind(), self.text())
    }
}

impl std::fmt::Debug for Word<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}({:?})", self.token().pos(), self.text())
    }
}
