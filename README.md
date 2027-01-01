# EngAST

English text in, syntax tree out. Rules and word lists only: no language model, no
trained tagger, no network. The same input always gives the same tree. Every
word class and every filler mark names the rule or word list behind it.

```
$ echo "If the alarm rings, uh, close the the door." | python3 -m engast tree
Sentence  kind=imperative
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

## Try it

Python 3.10+, no dependencies. Run from `prototype/`:

```bash
echo "Send it to John, I mean Mary, by Friday." | python3 -m engast clean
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
doc.to_dict()                        # plain JSON
```

## What you can rely on

Checked by the tests on random word salad, and by `eval/verify.py` on about 5,000 treebank
sentences:

- **It never fails.** Words with no place in the grammar are kept under the role `loose`.
- **It loses nothing.** Tokens plus whitespace rebuild the source exactly. Fillers are
  marked, not deleted.
- **It is deterministic**, and tagging always terminates: a rule can only remove options.

## How accurate it is

Scored against human-annotated [Universal Dependencies](https://universaldependencies.org)
treebanks. Rules were tuned on the dev splits only, except that the speech rules also had
one round of fixes based on GUM train.

| F1 unless noted | EWT test (web text) | GUM test (mixed genres) | GUM train, every 4th |
|---|---|---|---|
| word class (accuracy) | 91.4% | 94.1% | 93.7% |
| main verb (accuracy) | 86.6% | 85.4% | 84.8% |
| subject of a verb | 82.2% | 82.3% | 82.2% |
| object of a verb | 74.2% | 76.9% | 72.0% |
| words taken back by a speaker | n/a | 50.6% | 60.9% |

Trained neural parsers score well above this. Short, plain sentences parse far more
reliably than long ones. Self-corrections are the weakest part: about three in four of the
words it marks are right, but it misses half or more. On edited prose use
`parse(text, speech=False)`, since there is nothing there to clean.

## Layout

| Path | What it is |
|---|---|
| `data/` | The language itself: word lists, tagging rules, phrase patterns, clause markers. Shared by every implementation. |
| `prototype/` | Python engine, for trying ideas quickly |
| `prototype/engast/dialects/` | EARS and Gherkin readers, built on the tree |
| `conformance/` | Input and exact expected output, for checking another implementation |
| `eval/` | Treebank scoring |
| `docs/design.md` | How it works, the tree format, known limits |
| `docs/research.md` | What was borrowed from linguistics and other projects, and other use cases |

## Working on it

```bash
python3 -m unittest discover -s prototype/tests -t prototype
```

```bash
eval/fetch.sh && python3 eval/evaluate.py en_gum-dev
```

After a deliberate behaviour change, run `python3 conformance/generate.py` and review the diff.

## Licence

EPL-2.0. `data/lexicon.tsv` and `data/phrasal.tsv` derive from WordNet 3.0; see `data/NOTICE`.
The treebanks are downloaded for scoring only and nothing from them is included here.
GUM is licensed for non-commercial use.
