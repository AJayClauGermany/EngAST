# engast

English text in, syntax tree out, in Node and in browsers. Rules and word lists only: no
language model, no network calls to a service, no dependencies. The same input always gives the
same tree.

```js
import { child, parse } from "engast";

const doc = parse("Um, when the user logs in, the the system shall send an email.");

doc.clean();                                  // "When the user logs in, the system shall send an email."

const [main] = doc.find({ type: "Clause", role: "main" });
child(main, "subject").head;                  // "system"
doc.words(child(main, "time"));               // "when the user logs in"

doc.issues;                                   // where not to trust the tree
JSON.stringify(doc);                          // the tree format
```

`parse` is an ordinary function that returns at once. It never throws on a string, whatever is in
it. Positions count what JavaScript counts, so `text.slice(...node.span)` works. TypeScript types
are included.

## More

| | |
|---|---|
| `parse(text, { speech: false })` | for edited prose: no search for fillers and corrections |
| `doc.clean(mark => mark.certain)` | choose what goes: here, only what the rules are sure of |
| `doc.marks` | the fillers, repeats and corrections that were found |
| `doc.tokens` | every word, with class and dictionary form |
| `doc.find({ type, role, ... })` | every node with these values |
| `doc.walk()`, `walk(node)` | every node, in text order |
| `child(node, role)` | first node directly below with this role |
| `doc.words(node)`, `doc.source(node)` | its text, without and with hidden words |

The [tree format](https://github.com/AJayClauGermany/EngAST/blob/main/docs/format.md) lists every
type, role and attribute.

## Where it runs

- **Node** 20 or later. `require("engast")` works too, from 20.19 and 22.12.
- **Browsers**, with Vite, webpack 5 or no bundler. The engine is one file, `engast.wasm`: about
  450 KB compressed, fetched once while the module loads.
- **esbuild** does not copy that file by itself. Bundle with `--loader:.wasm=file` and load it
  by hand:

  ```js
  import { load } from "engast/load";
  import wasm from "engast/engast.wasm";

  const { parse } = await load(new URL(wasm, import.meta.url));
  ```

`load` takes a URL, a `Response`, the bytes, or a `WebAssembly.Module`, so it also covers places
that only allow modules compiled in advance.

The first call reads the word lists, which takes some 30 ms. For long texts in a browser, call
`parse` in a worker to keep the page responsive.

## Building it

Needs Rust with the `wasm32-unknown-unknown` target.

```bash
npm install
```

```bash
npm run build
```

```bash
npm test
```

Licence: EPL-2.0. The dictionary derives from WordNet 3.0; see `NOTICE`.
