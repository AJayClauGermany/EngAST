# Design

## Pipeline

```
text -> lexer -> tagger -> speech -> tagger again -> chunker -> clause parser -> Document
```

| Stage | Does | Rules live in |
|---|---|---|
| Lexer | Splits words, punctuation, contractions (`don't` = `do` + `n't`) and sentences. Keeps offsets. | `lexer.py` |
| Tagger | Lists every class a word could have, then rules strike out the impossible ones | `closed.tsv`, `lexicon.tsv`, `irregular.tsv`, `tagger.rules` |
| Speech | Marks fillers, repeats, corrections and retractions | `disfluency.tsv`, `speech.py` |
| Chunker | Groups words into simple phrases; longest match wins | `chunks.rules` |
| Clause parser | One left-to-right pass that gives phrases a role and nests clauses | `markers.tsv`, `phrasal.tsv`, `parser.py` |

Three ideas carry most of the weight.

**Small words give the structure.** About 300 words (the, of, if, was, which ...) mark where
phrases start and how clauses connect. That list is finite and can be complete. An unknown
noun or name costs little, because its neighbours already say what it is.

**Disfluencies are comments.** A compiler keeps comments in the source but hides them from the
grammar. Fillers and corrected words get the same treatment, so "we uh need the the um report"
and "we need the report" give the same tree, and the marks still say what was hidden.

**Rules are data.** An engine in another language loads the same files. Today the clause parser
and speech rules are still code, so a port has to translate those two.

## The tree

Every node has `type`, `role` (its job in the parent), `span` (character offsets) and `children`.

| Type | Roles it takes | Attributes |
|---|---|---|
| `Sentence` | `content` inside a quote | `kind`: declarative, interrogative, imperative, fragment |
| `Clause` | `main`, `condition`, `time`, `place`, `reason`, `purpose`, `result`, `concession`, `contrast`, `comparison`, `manner`, `exception`, `complement`, `relative`, `infinitive`, `gerund`, `participle`, `subject` | `mood`, `marker`, `negated`, `joined_by`, `shared_subject`, `inverted` |
| `NounPhrase` | `subject`, `object`, `indirect-object`, `complement`, `modifier`, `topic`, `expletive`, `apposition`, `conjunct` | `head`, `number`, `definite`, `pronoun`, `coordination`, `question` |
| `VerbPhrase` | `predicate`, `auxiliary` | `head`, `form`, `tense`, `aspect`, `voice`, `modal`, `negated`, `particle` |
| `PrepPhrase` | `modifier` | `preposition`, `head` |
| `AdjPhrase`, `AdvPhrase` | `complement`, `modifier` | `head` |
| `ParticlePhrase` | `particle` | `head` |
| `Quote` | as `NounPhrase` | `head`; holds its own `Sentence` |
| `Word`, `Punct` | `head`, `determiner`, `marker`, `coordinator`, `negation`, `loose` ... | `text`, `token`, `pos`, `lemma`, `form` |

`head_token` and `token` index into the document's `tokens` list, which also holds the marked
words and, under `why`, the rule or word list that settled each word's class. Word classes are
the 17 Universal Dependencies tags.

## Marks

| Kind | Example |
|---|---|
| `filled_pause` | um, uh |
| `cutoff` | `th-` the boss |
| `repetition` | the the |
| `repair` | words that were replaced; `repair` lists what replaced them |
| `editing_term` | no wait, I mean |
| `retraction` | scratch that |
| `discourse_marker` | , you know, / , like, |
| `hedge` | sort of, basically. Labelled only: kept in the tree and by `clean()` |

`certain` is false when a mark depends on context that can mislead.

## Ambiguity

English is ambiguous, and a deterministic parser has to pick. Each pick is fixed, and the
ones that matter show up in `issues()`.

| Case | Fixed choice |
|---|---|
| "saw the man **with the telescope**" | attaches to the verb, and reports `attachment` |
| "the roof **of the house**" | `of` always attaches to the noun before it |
| "A because B **and** C" | C starts a new main clause |
| two clauses with nothing between them | split, and reports `run-on` |
| word in no list | class guessed from its ending, and reports `guessed-word` |
| no main verb | `fragment` |

A sentence with no issues is the nearest thing to "valid EngAST". A tool that wants
controlled English can reject the rest.

## Dialects

A dialect reads a finished tree and adds its own meaning. It never changes the parser. `ears.py`
sorts requirements into the EARS patterns and explains what breaks the template. `gherkin.py`
handles lines and keywords, and parses each step as English.

## Known limits

- At best half of self-corrections are caught. Ones with no dash, pause or "I mean" are
  mostly invisible without audio.
- Transcripts with no punctuation at all rely on run-on splitting, which has not been scored.
- Objects are the weakest grammatical role, mostly because of verb or noun confusion.
- Pronouns are not resolved, and meaning is not represented: "bank" is just a noun.
- Newspaper-style headlines and text with every word capitalised tag poorly.

## Next: the production engine

Proposed: Rust, as one dependency-free core that builds for native, WebAssembly, Python and C.
The conformance files define "done", and the treebank scores should match.

Settle first, because changing them later breaks users:

1. Node types, roles and attribute names above.
2. Whether offsets count Unicode code points (now) or bytes/UTF-16 units.
3. Whether speech rules move into the rule files, so that no grammar lives in code.
