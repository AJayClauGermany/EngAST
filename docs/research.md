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

| [DisfluencySpeech](https://huggingface.co/datasets/amaai-lab/DisfluencySpeech) (Switchboard utterances, annotated) | Apache-2.0 | Tuning and scoring the speech rules |
| [Disfl-QA](https://github.com/google-research-datasets/Disfl-QA) | CC BY 4.0 | Tuning and scoring corrections |
| [AMI meeting corpus](https://groups.inf.ed.ac.uk/ami/corpus/) annotations | CC BY 4.0 | Scoring only |

The full annotated Switchboard treebank is sold by the LDC and was not used.

## How others handle disfluencies

| Work | Approach | What was taken from it |
|---|---|---|
| Shriberg 1994 | The reparandum, editing term, repair model | The mark kinds |
| Heeman and Allen 1994 | Word-match patterns with distance limits, no grammar | A repeated word counts only within a few words, more when the next word matches too |
| Bear, Dowding and Shriberg 1992 | Pattern matching, then a parser to reject false hits | Repeats are checked against word classes |
| [Disfl-QA](https://arxiv.org/abs/2106.04016) (2021) | Trained models on questions with corrections | Its categories: restarted questions, swapped names, swapped adjectives |
| [DRES](https://arxiv.org/abs/2509.20321) (2025) | Language models on Switchboard, scored by removed words | The scoring method |

For scale, DRES reports F1 around the mid 70s for GPT-4o-mini as it comes and the mid 90s
after fine-tuning. That is the same kind of score on a different selection of Switchboard, so
it gives a rough idea only and is not a ranking.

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
