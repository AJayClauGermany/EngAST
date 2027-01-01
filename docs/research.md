# Research notes

What exists, and what EngAST took from it. Sources were read mostly as abstracts and search
summaries, not in full; follow the links before relying on a detail.

## Controlled English

| Project | Idea | Taken |
|---|---|---|
| [Attempto Controlled English](https://arxiv.org/pdf/cmp-lg/9603003) | A subset of English parsed deterministically, like a programming language, with fixed interpretation rules for ambiguity | Fixed, documented choices. Not taken: rejecting everything outside the subset, which rules out transcripts |
| [Kuhn's survey of 100 controlled languages](https://arxiv.org/pdf/1507.01701) | Rates languages on precision, expressiveness, naturalness and simplicity | These trade off, so accept all English and report where precision is lost |
| [EARS](https://en.wikipedia.org/wiki/Easy_Approach_to_Requirements_Syntax) | Five sentence patterns keyed on while, when, where, if/then | Clause roles keyed on the same words; an EARS dialect |
| Gherkin | Keyword-led lines with free text after them | A dialect. EngAST parses the free text that Gherkin leaves as a string |

## Linguistics

| Work | Idea | Taken |
|---|---|---|
| [Abney, finite-state cascades](https://abney.github.io/vinartus/papers/97a.pdf) | Find simple phrases first with longest-match patterns, and leave hard attachments contained | The chunker, and flagged attachment |
| [Constraint Grammar](https://visl.sdu.dk/cg3_howto.html) | Start with every reading, then hand-written SELECT and REMOVE rules discard wrong ones | The tagger and its rule syntax |
| [Shriberg's repair structure](https://www1.icsi.berkeley.edu/ftp/pub/speech/papers/eurospeech2003-dfdetect.pdf) | Reparandum, editing term, repair: delete the first two and the sentence is fluent | The marks |
| [Lease et al., 2006](https://ischool.utexas.edu/ml/papers/lease06-sap.pdf) | A few deterministic rules find fillers surprisingly well | Confidence that rules suit this layer |
| [Universal Dependencies](https://www-nlp.stanford.edu/pubs/demarneffe2021universal.pdf) | Shared word classes and large hand-annotated treebanks | The tag set, and the scoring |

## Similar software

| Project | Overlap | Difference |
|---|---|---|
| [nlcst / retext](https://github.com/syntax-tree/nlcst) | A syntax tree format for natural language | Stops at sentences, words and punctuation: no phrases, clauses or roles |
| [compromise](https://npmjs.com/package/compromise) | Rule-based English tagging, about 14,000 words, runs in a browser | Tags and matches; not a clause tree |
| [Harper](https://docs.rs/crate/harper-core/2.7.0) | Offline rule-based grammar checker in Rust, usable through WebAssembly | Finds mistakes; shows the Rust plus WebAssembly route works |
| [whisrs](https://docs.rs/crate/whisrs/0.1.5/source/src/post_processing/filler.rs), [talk-core](https://docs.rs/talk-core/0.3.0/src/talk_core/cleanup.rs.html) | Deterministic transcript cleanup | Pattern matching on text with no grammar; whisrs, for one, only treats "like" as a filler before a comma |

An exporter to nlcst would let existing retext plugins run on EngAST output.

## Data

| Source | Licence | Used for |
|---|---|---|
| WordNet 3.0 (licence in `data/NOTICE`) | Permissive, with notice | Shipped: word classes and phrasal verbs |
| [UD English EWT](https://github.com/UniversalDependencies/UD_English-EWT) | CC BY-SA 4.0 | Scoring only |
| [UD English GUM](https://github.com/UniversalDependencies/UD_English-GUM) | CC BY-NC-SA 4.0 | Scoring only, including its speech repairs |

## Where else this could be useful

| Use | What the tree gives it |
|---|---|
| Transcript cleanup (the original goal) | Marks, with control over what is removed |
| Requirements checking | Missing "shall", passive voice, untestable words, conditions as fields |
| Test steps and runbooks | Actor, action and object for each step |
| Voice commands | Imperatives with their object, destination and condition |
| Meeting notes | Commitments: "I will", "we should", "can you" plus a verb and a date |
| Style checking | Passives, long noun phrases, buried conditions, run-ons |
| Comparing documents | Changes by clause rather than by line |
| Contracts and policies | Who must, may or must not do what, under which condition |
| Redaction and search | Match by role, such as "the customer" only as a subject |

Of these, EARS checking, Gherkin steps and transcript cleanup are built. The rest are untested ideas.
