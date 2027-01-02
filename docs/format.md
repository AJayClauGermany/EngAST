# The tree format, version 1

This is what every EngAST engine produces. `conformance/format.schema.json` says the same in
JSON Schema, and the other files in `conformance/` are exact examples.

```json
{
  "type": "Document", "format": 1, "offset_unit": "codepoint", "span": [0, 19],
  "children": [
    {"type": "Sentence", "span": [0, 19], "mood": "imperative", "children": [
      {"type": "Clause", "role": "main", "span": [0, 19], "mood": "imperative", "children": [
        {"type": "VerbPhrase", "role": "predicate", "span": [0, 5],
         "head": "close", "head_token": 0, "form": "base",
         "children": [{"type": "Word", "role": "head", "token": 0, "text": "Close"}]}
      ]}
    ]}
  ],
  "tokens": [
    {"text": "Close", "span": [0, 5], "pos": "VERB", "lemma": "close", "form": "base", "rule": "imp-start"},
    {"text": "um", "span": [6, 8], "pos": "INTJ", "lemma": "um", "rule": "closed"}
  ],
  "marks": [{"kind": "filled_pause", "tokens": [1], "certain": true, "rule": "filled-pause"}],
  "issues": []
}
```

(Shortened: "Close um the doors.")

## Ground rules

- **Each fact is written once.** The tree holds structure. A word's class, lemma and position
  are in `tokens`, and a `Word` points there with its `token` number.
- **Nothing is lost.** Every word and punctuation mark of the text is in `tokens`, in order.
  Every one not hidden by a mark is in the tree exactly once, also in order.
- **Absent means no or not known.** A flag such as `negated` is either `true` or missing.
  `definite` is the one real yes or no: "the door" is `true`, "a door" is `false`, and it is
  missing when there is no article.
- **Names are lower case with underscores**, except node types and word classes.

## Positions

A `span` is `[start, end]` in the original text, end not included. `offset_unit` names what is
counted, because languages index strings differently:

| `offset_unit` | Slices correctly in |
|---|---|
| `codepoint` | Python |
| `utf16` | JavaScript, Java, C# |
| `utf8` | Rust, Go, C |

A library returns its own language's unit. JSON can be asked for in any of them
(`to_dict("utf16")` in Python, `to_json(OffsetUnit::Utf16)` in Rust; the JavaScript package
always uses `utf16`). The conformance files use `codepoint`. A node's span runs from its first
word to its last, so it can include hidden words in between.

## Nodes

Every node has `type`, `span` and `children`, and all but a top-level `Sentence` have a
`role`: its job inside its parent.

| Type | Roles | Always has | Can have |
|---|---|---|---|
| `Sentence` | `content` inside a quote | `mood` | `split_rule` |
| `Clause` | `main`, `condition`, `time`, `place`, `reason`, `purpose`, `result`, `concession`, `contrast`, `comparison`, `manner`, `exception`, `complement`, `relative`, `infinitive`, `gerund`, `participle`, `subject` | `mood` | `marker`, `negated`, `inverted`, `joined_by`, `run_on`, `shared_subject`, `form` |
| `NounPhrase` | `subject`, `object`, `indirect_object`, `complement`, `modifier`, `topic`, `expletive`, `apposition`, `conjunct`, `loose` | `head`, `head_token` | `number`, `definite`, `pronoun`, `question`, `coordination` |
| `VerbPhrase` | `predicate`, `auxiliary` | `head`, `head_token`, `form` | `tense`, `aspect`, `voice`, `modal`, `particle` |
| `PrepPhrase` | `modifier`, `loose` | `preposition`, `head`, `head_token` | |
| `AdjPhrase` | `complement`, `loose` | `head`, `head_token` | `question` |
| `AdvPhrase` | `modifier`, `loose` | `head`, `head_token` | `question` |
| `ParticlePhrase` | `particle` | `head`, `head_token` | |
| `Quote` | as `NounPhrase` | `head`, `head_token` | |

| Attribute | Meaning |
|---|---|
| `mood` | `declarative`, `interrogative`, `imperative`, or `fragment` when there is no main verb. A sentence ending in "?" is `interrogative` whatever its clauses are |
| `head`, `head_token` | the main word: its dictionary form, and its token number. For a `Quote`, the quoted words and the first of them |
| `marker` | the words that open a subordinate clause: "if", "as soon as" |
| `negated` | the clause says something is not so |
| `inverted` | the verb comes before the subject: "did she" |
| `joined_by` | the word or punctuation between this clause and the one before |
| `run_on` | nothing stands between this clause and the one before |
| `shared_subject` | no subject of its own, it uses the one before: "I came and **saw**" |
| `split_rule` | the text had no punctuation here, and this rule started the sentence |
| `form` | on a verb phrase: `finite`, `base`, `infinitive`, `gerund`, `participle`. On a clause used as a subject: `infinitive` or `gerund` |
| `tense`, `aspect`, `voice` | `present`, `past`, `future`; `perfect`, `progressive`, `perfect_progressive`; `passive` |
| `modal`, `particle`, `preposition` | the word itself: "must", "up" in "pick up", "out of" |
| `coordination` | the word that joins the parts of a list: "and" |
| `question` | a question word, alone or opening the phrase: "who", "which one", "how old" |

Roles that need a word of explanation: `topic` is a noun phrase with no verb to belong to,
`expletive` is the empty "there" or "it" of "there is a door", `apposition` renames the phrase
before it, and `loose` means no rule had a place for it.

Trees are at most 30 nodes deep (real text stays under 20), so the JSON has fewer than 64 levels,
where some readers stop. Deeper sentences are cut, with the `split_rule` "too-long".

## Leaves

`Word` has `role`, `token` and `text`. `Punct` has `token` and `text`; it also covers symbols
with no grammatical job, such as emoji.

Word roles: `head`, `determiner`, `quantity`, `possessor`, `possessive`, `modifier`,
`preposition`, `coordinator`, `marker`, `auxiliary`, `modal`, `infinitive` (the "to"),
`negation`, `particle`, `stranded` (a preposition whose noun is elsewhere), `interjection`,
`loose`.

## Tokens

| Field | |
|---|---|
| `text`, `span` | as written |
| `pos` | word class, one of the 17 [Universal Dependencies tags](https://universaldependencies.org/u/pos/) |
| `lemma` | dictionary form |
| `number` | nouns: `singular`, `plural` |
| `form`, `tense` | verbs: `base`, `finite` (with `tense`), `participle`, `gerund` (any -ing form), `modal` |
| `degree` | adjectives: `comparative`, `superlative`, `ordinal` |
| `rule` | the rule or word list that settled the class |

## Marks

A mark covers words that are not part of what the speaker meant. They are hidden from the tree
but stay in `tokens`. The exception is `hedge`, which only labels.

| Kind | Example |
|---|---|
| `filled_pause` | um, uh |
| `cutoff` | `th-` the boss |
| `repetition` | the the |
| `repair` | words that were replaced |
| `abandoned` | a start dropped for something else: "the, we saw it". `clean()` keeps it, because its words may be the only mention |
| `editing_term` | no wait, I mean |
| `retraction` | scratch that |
| `discourse_marker` | , you know, / , like, |
| `hedge` | sort of, basically. Stays in the tree and in `clean()` |

`tokens` lists what is covered, including punctuation that only set it off. `replaced_by`
lists the words that took its place. `certain` is false when the mark depends on context that
can mislead.

## Issues

Places where the tree should not be trusted blindly, each with a `span` and a `message`.

| Code | |
|---|---|
| `fragment` | no main verb found |
| `run_on` | two statements with nothing between them |
| `attachment` | a phrase that could belong to either of two words |
| `loose` | something no rule had a place for |
| `guessed_word` | not in the dictionary, class guessed |

## What may change

Within format 1, only these may change: new **optional** attributes, and the values of `rule`,
`split_rule` and `message`, which are for people and debugging. Do not branch on them.

The schema is strict, so it is updated whenever an optional attribute is added. Programs that
read EngAST should ignore attributes they do not know.

Anything else raises `format`: renaming or removing anything, or adding a type, role, kind or
issue code. A program that handles every value above will keep working.

Better rules can give the same sentence a different tree. That is not a format change.
