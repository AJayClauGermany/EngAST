import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { child, parse, walk } from "engast";
import { load } from "engast/load";
import { connect } from "../lib/core.js";

const conformance = new URL("../../conformance/", import.meta.url);
const read = (name) => readFileSync(new URL(name, conformance), "utf8");
const plain = (doc) => JSON.parse(JSON.stringify(doc));

test("trees match the conformance files", () => {
  const files = readdirSync(conformance).filter((f) => f.endsWith(".json") && f !== "format.schema.json");
  assert.ok(files.length >= 10);
  for (const file of files) {
    const want = JSON.parse(read(file));
    assert.match(want.text, /^[\x00-\x7f]*$/, "code points and UTF-16 units are the same here");
    const doc = parse(want.text);
    assert.deepEqual(plain(doc), { ...want.tree, offset_unit: "utf16" }, file);
    assert.equal(doc.clean(), want.clean, file);
  }
});

test("everyday sentences keep their shape", () => {
  for (const line of read("everyday.txt").trimEnd().split("\n")) {
    const [text, want] = line.split("\t");
    const doc = parse(text);
    const shape = (n) => {
      if (n.type !== "Sentence" && n.type !== "Clause") return `${n.role}(${doc.words(n)})`;
      return `${n.role ?? n.mood}[${n.children.filter((c) => "children" in c).map(shape).join(" ")}]`;
    };
    assert.equal(doc.children.map(shape).join(" "), want, text);
  }
});

test("positions slice JavaScript strings", () => {
  // the last one is half a character, which UTF-8 cannot hold
  for (const text of ["😀 Café owner called, um, Zoë 👩‍👩‍👧 today.", "\ufeffHi there.", "a \ud83d b"]) {
    const doc = parse(text);
    assert.equal(doc.span[1], text.length);
    for (const token of doc.tokens) assert.equal(doc.source(token).toWellFormed(), token.text);
    assert.equal(doc.text, text);
  }
});

test("what clean removes can be chosen", () => {
  const doc = parse("Um, I was, like, tired.");
  assert.equal(doc.clean(), "I was tired.");
  assert.equal(doc.clean((mark) => mark.kind === "filled_pause"), "I was, like, tired.");
  assert.equal(doc.clean((mark) => mark.certain), "I was, like, tired.");
  assert.equal(doc.clean(() => false), doc.text);
  assert.equal(doc.clean(), "I was tired.");
  assert.deepEqual(parse("The the.", { speech: false }).marks, []);
});

test("the tree can be searched", () => {
  const doc = parse("If the alarm rings, close the, uh, the door.");
  const [main] = doc.find({ type: "Clause", role: "main" });
  assert.equal(child(main, "predicate").head, "close");
  assert.equal(doc.words(child(main, "object")), "the door");
  assert.equal(doc.source(child(main, "condition")), "If the alarm rings");
  assert.equal(child(main, "subject"), undefined);
  assert.deepEqual([...walk(child(main, "condition"))].map((n) => n.type), ["Clause", "NounPhrase", "VerbPhrase"]);
});

test("any input is accepted", () => {
  for (const text of ["", " ", ".", "um", "\0", "(".repeat(5000), "um ".repeat(5000), "I think that he said that ".repeat(400),
    "the man who saw the dog that bit ".repeat(400), "on tuesday sorry wednesday ".repeat(600)]) {
    const doc = parse(text);
    doc.clean();
    JSON.stringify(doc);
  }
  for (const wrong of [undefined, null, 3, ["a"]]) assert.throws(() => parse(wrong), TypeError);
});

test("the engine gives back the memory it uses", () => {
  // its own memory only: what Node holds as well depends on when it collects garbage
  const bytes = readFileSync(new URL("../lib/engast.wasm", import.meta.url));
  const instance = new WebAssembly.Instance(new WebAssembly.Module(bytes));
  const engine = connect(instance);
  const text = "Send it to John, I mean Mary, by Friday. ".repeat(500);
  const round = () => engine.parse(text).clean((mark) => mark.certain);
  round();
  const before = instance.exports.memory.buffer.byteLength;
  for (let n = 0; n < 30; n++) round();
  assert.equal(instance.exports.memory.buffer.byteLength, before);
});

test("can be loaded by hand, and with require", async () => {
  const bytes = readFileSync(new URL("../lib/engast.wasm", import.meta.url));
  for (const source of [bytes, new WebAssembly.Module(bytes), new Response(bytes), Promise.resolve(bytes)]) {
    assert.equal((await load(source)).parse("The the dog barks.").clean(), "The dog barks.");
  }
  await assert.rejects(load(new Response("", { status: 404 })), /404/);
  assert.equal(createRequire(import.meta.url)("engast").parse("um yes").clean(), "yes");
});
