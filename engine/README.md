# engast

English text in, syntax tree out. Rules and word lists only: no language model, no trained
tagger, no network, no dependencies, no unsafe code. The same input always gives the same tree.

```rust
use engast::{parse, OffsetUnit, Options, Role};

let doc = parse("Um, when the user logs in, the the system shall send an email.");

assert_eq!(doc.clean(), "When the user logs in, the system shall send an email.");

let main = doc.sentences().next().unwrap().child(Role::Main).unwrap();
assert_eq!(main.child(Role::Subject).unwrap().head(), Some("system"));
assert_eq!(main.child(Role::Time).unwrap().text(), "when the user logs in");

doc.issues();                       // where not to trust the tree
doc.to_json(OffsetUnit::Utf16);     // for JavaScript; positions count what the reader counts
Options::default().speech(false).parse("Edited prose needs no cleaning.");
```

- **Parsing never fails and loses nothing.** Words the grammar has no place for are kept under
  the role `loose`. Fillers are marked, not deleted.
- **Time grows in step with the length of the text**, and trees are at most 30 nodes deep,
  whatever the input.
- Positions in the Rust API are byte offsets, so they slice the text directly.
- The word lists are compiled in, and are read once, on the first call (about 15 ms).

The command line has the same modes as the library: `engast [tree|json|clean|issues] [file]`.

The [tree format](https://github.com/AJayClauGermany/EngAST/blob/main/docs/format.md) lists
every type, role and attribute.

Licence: EPL-2.0. The dictionary derives from WordNet 3.0; see `data/NOTICE`.
