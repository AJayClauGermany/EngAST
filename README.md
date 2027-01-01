# EngAST

English text in, syntax tree out. Rules and word lists only: no language model, no
trained tagger, no network. The same input always gives the same tree. Every
word class and every filler mark names the rule or word list behind it.

```
$ echo "If the alarm rings, uh, close the the door." | python3 -m engast tree
Sentence  mood=imperative
  Clause [main]  mood=imperative
    Clause [condition]  mood=declarative marker=if
      SCONJ [marker]  "If"
      NounPhrase [subject]  head=alarm number=singular definite=True  "the alarm"
      VerbPhrase [predicate]  head=ring form=finite tense=present  "rings"
    PUNCT  ","
    VerbPhrase [predicate]  head=close form=base  "close"
    NounPhrase [object]  head=door number=singular definite=True  "the door"
    PUNCT  "."
~ filled_pause (filled-pause): uh ,
~ repetition (repeat-1): the
```

What you do with the tree is up to you. EngAST does not execute or interpret it.

There are two engines with the same rules and the same output, and a JavaScript package:

| | Use it for | Speed on one core |
|---|---|---|
| **Rust** (`engine/`) | your own projects | about 230,000 tokens a second |
| **JavaScript** (`js/`) | Node and browsers: the Rust engine as WebAssembly | about 75,000 tokens a second |
| **Python** (`prototype/`) | trying out rule changes | about 3,800 tokens a second |

## Try it in Rust

Not on crates.io yet, so point Cargo at the repository. No other dependencies come with it.

```bash
cargo add engast --git https://github.com/AJayClauGermany/EngAST
```

```rust
use engast::{parse, Role};

let doc = parse("When the user logs in, the system shall send an email.");
let main = doc.sentences().next().unwrap().child(Role::Main).unwrap();
main.child(Role::Subject).unwrap().head();      // Some("system")
doc.clean();                                    // fluent text
doc.to_json(engast::OffsetUnit::Utf16);         // positions for JavaScript
```

Or from the command line:

```bash
echo "Send it to John, I mean Mary, by Friday." | cargo run --release -- clean
```

More in [engine/README.md](engine/README.md).

## Try it in JavaScript

Not on npm yet. Building it needs Rust with the `wasm32-unknown-unknown` target:

```bash
cd js && npm install && npm run build
```

```js
import { child, parse } from "engast";

const doc = parse("Send it to John, I mean Mary, by Friday.");
doc.clean();                                        // "Send it to Mary by Friday."
const [main] = doc.find({ type: "Clause", role: "main" });
child(main, "predicate").head;                      // "send"
```

It works in Node, Vite, webpack and plain browsers, and comes with TypeScript types. More in
[js/README.md](js/README.md).

## Try it in Python

Python 3.10+, no dependencies. Run from `prototype/`:

```bash
echo "Send it to John, I mean Mary, by Friday." | python3 -m engast clean
```

```
$ echo "yeah well you know it's it's like i was i was telling her the the other day um we can't wait" | python3 -m engast clean
yeah it's like i was telling her the other day we can't wait
```

Modes are `tree`, `json`, `clean` and `issues`.

```python
from engast import parse

doc = parse("When the user logs in, the system shall send an email.")
for clause in doc.find("Clause", "main"):
    print(clause.child("subject").head, clause.child("predicate").head)   # system send

doc.clean()                          # fluent text, fillers and corrections removed
doc.clean(drop={"filled_pause"})     # only um and uh
doc.clean(certain_only=True)         # leave anything the rules were unsure of
doc.issues()                         # where not to trust the tree
doc.to_dict()                        # plain JSON; to_dict("utf16") for JavaScript positions
```

## What you can rely on

Checked by the tests of both engines on random word salad, and by `eval/verify.py` on about
5,000 treebank sentences:

- **It never fails.** Words with no place in the grammar are kept under the role `loose`.
- **It loses nothing.** Tokens plus whitespace rebuild the source exactly. Fillers are
  marked, not deleted.
- **It stays fast.** Time grows in step with the length of the text, whatever the text is. A
  sentence is cut at 400 tokens, and a tree is at most 30 nodes deep.
- **It is the same everywhere.** `eval/compare.py` runs both engines over 18,500 texts and
  finds no difference.
- **It is deterministic**, and tagging always terminates: a rule can only remove options.

## How accurate it is

Scored against human-annotated [Universal Dependencies](https://universaldependencies.org)
treebanks, on text the grammar rules were not tuned on.

| F1 unless noted | EWT test (web text) | GUM test (mixed genres) |
|---|---|---|
| word class (accuracy) | 91.6% | 94.4% |
| main verb (accuracy) | 87.6% | 86.3% |
| subject of a verb | 83.2% | 83.2% |
| object of a verb | 74.6% | 77.9% |

Trained neural parsers score well above this. Short, plain sentences parse far more
reliably than long ones.

### Cleaning transcripts

Words removed, compared with what human annotators removed. Precision is how often a removed
word should have gone; recall is how much of what should go was found.

| | Precision | Recall | F1 | F1 before this round |
|---|---|---|---|---|
| Phone calls, punctuated | 95.3% | 79.8% | 86.8% | 81.3% |
| Phone calls, no punctuation or capitals | 94.6% | 77.9% | 85.5% | 67.7% |
| Meetings | 71.4% | 66.6% | 68.9% | 67.5% |

- **Calls** are 2,000 Switchboard utterances kept apart from tuning. **Meetings** (AMI) were
  never used for tuning at all, so they are the fairest guess for new material.
- Meetings score lower partly because of what counts as removable: in AMI's annotation almost
  every "oh" and most cut-off words stay, and EngAST removes both.
- Within calls, um and uh are near perfect, "you know" and "well" are good, and words taken
  back are the weak part: about nine in ten of those removed are right, and about four in
  ten are missed.

On [Disfl-QA](https://github.com/google-research-datasets/Disfl-QA), where every question
contains a deliberate correction, 41% of 3,630 held-out questions come out word for word
as the human version. Many of the others are fine but worded differently, because the
humans also rephrased.

### Splitting text that has no punctuation

Raw speech recognition output often has no sentence ends. EngAST starts a new sentence
where the words so far can stand alone and the next ones start a new statement. Scored on
text whose punctuation was removed first:

| | Splits at real punctuation | Sentence ends found | Both, before this step |
|---|---|---|---|
| Phone calls | 74.7% | 34.6% | 44.1% / 15.1% |
| Spoken genres of GUM | 81.0% | 32.2% | 44.0% / 12.2% |
| Web text | 77.2% | 22.4% | 40.4% / 12.4% |
| Meetings, never used for tuning | 74.0% | 31.4% | 42.0% / 6.3% |

It prefers too few splits to wrong ones, so two thirds of sentence ends are still missed.
Many of those are a lone "yeah" or "okay", or sentences that open with "and". If your
recogniser can add punctuation, keep it on: subjects score 83% F1 on GUM test with
punctuation and 78% without.

### Edited prose

On edited prose use `parse(text, speech=False)`. With cleaning left on, it marks
something in about one web sentence in 70, often a real typo or a real "Well,".

## Layout

| Path | What it is |
|---|---|
| `data/` | The language itself: word lists, tagging rules, phrase patterns, clause markers. Shared by every implementation. |
| `engine/` | Rust engine: library and command line |
| `js/` | JavaScript package, built on the Rust engine |
| `prototype/` | Python engine, for trying ideas quickly |
| `prototype/engast/dialects/` | EARS and Gherkin readers, built on the tree |
| `conformance/` | Input and exact expected output, for checking another implementation. `everyday.txt` lists 336 plain sentences with their structure |
| `eval/` | Scoring on treebanks and speech corpora |
| `docs/format.md` | The tree format: every type, role and attribute, and what may change |
| `docs/design.md` | How it works, known limits |
| `docs/research.md` | What was borrowed from linguistics and other projects, and other use cases |

## Working on it

```bash
cargo test
```

```bash
python3 -m unittest discover -s prototype/tests -t prototype
```

```bash
eval/fetch.sh && python3 eval/evaluate.py en_gum-dev
```

```bash
python3 eval/evaluate_speech.py
```

```bash
python3 eval/evaluate_splits.py
```

GitHub runs all tests on every pull request, and checks that the engines agree
(`.github/workflows/check.yml`).

Files in `data/` are shared, so a change there reaches both engines. A change to the code of one
has to be made in the other. After a deliberate change, regenerate the expected trees, review
the diff, then check that the engines still agree:

```bash
python3 conformance/generate.py
```

```bash
cargo build --release --example bulk && python3 eval/compare.py
```

## Licence

EPL-2.0. `data/lexicon.tsv` and `data/phrasal.tsv` derive from WordNet 3.0; see `data/NOTICE`.
The treebanks and speech corpora are downloaded for scoring only and nothing from them is included here.
GUM is licensed for non-commercial use.
