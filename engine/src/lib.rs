//! English text in, syntax tree out. Deterministic rules and word lists, no model.
//!
//! ```
//! use engast::{parse, Role};
//!
//! let doc = parse("So um I think we should, uh, send the the report.");
//! assert_eq!(doc.clean(), "So I think we should send the report.");
//!
//! let main = doc.sentences().next().unwrap().child(Role::Main).unwrap();
//! assert_eq!(main.child(Role::Subject).unwrap().text(), "I");
//! assert_eq!(main.child(Role::Predicate).unwrap().head(), Some("think"));
//! ```
//!
//! Parsing never fails and loses nothing: what the grammar has no place for is kept under the
//! role [`Loose`](Role::Loose) and listed in [`Document::issues`]. Positions are byte offsets
//! into the text. [`Document::to_json`] writes the format of `docs/format.md` with the
//! positions another language needs.
#![forbid(unsafe_code)]

mod chunks;
mod data;
mod document;
mod json;
mod lexicon;
mod names;
mod parser;
mod rules;
mod speech;
mod split;
mod token;
mod tree;

pub use document::{parse, Document, Issue, Options, DROP};
pub use json::{OffsetUnit, FORMAT};
pub use names::{Aspect, Form, IssueCode, MarkKind, Mood, NodeKind, Number, Pos, Role, Tense, VerbForm};
pub use speech::Mark;
pub use token::Token;
pub use tree::{Attributes, Child, Node, Value, Word};

/// Runs the example in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
