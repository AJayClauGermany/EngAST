// Compiled, never run: checks that the types fit how the package is used.
import { child, parse, type Clause, type Document, type Mark } from "engast";
import { load } from "engast/load";

const doc: Document = parse("Close the door.", { speech: false });
const clauses: Clause[] = doc.find({ type: "Clause", role: "main" });
const mood: "declarative" | "interrogative" | "imperative" | "fragment" = clauses[0].mood;
const object = child(clauses[0], "object");
if (object?.type === "NounPhrase") object.definite satisfies boolean | undefined;
doc.clean((mark: Mark) => mark.certain && mark.kind === "repair");
for (const node of doc.walk()) doc.words(node).toUpperCase();
for (const issue of doc.issues) doc.source(issue);
(await load(new URL("https://example.com/engast.wasm"))).parse("x").text.length + mood.length;

// @ts-expect-error
parse(3);
// @ts-expect-error
doc.find({ type: "Clause", role: "predicate" });
// @ts-expect-error
child(clauses[0], "boss");
