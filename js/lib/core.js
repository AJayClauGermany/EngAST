// Everything that is the same in Node and in browsers.

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { ignoreBOM: true });

/** Load the engine from a URL, a Response, the bytes of engast.wasm or a WebAssembly.Module. */
export async function load(source) {
  source = await source;
  if (source instanceof URL || typeof source === "string") source = await fetch(source);
  if (typeof Response !== "undefined" && source instanceof Response) {
    if (!source.ok) throw new Error(`engast: ${source.url} answered ${source.status}`);
    source = await source.arrayBuffer();
  }
  const result = await WebAssembly.instantiate(source);
  return connect(result.instance ?? result);
}

/** The parser of a WebAssembly instance that is already running. */
export function connect(instance) {
  const wasm = instance.exports;

  // size and fill come first: the memory can move whenever the engine asks for more
  function send(text, flags = []) {
    const bytes = encoder.encode(text);
    const at = wasm.input(bytes.length + flags.length);
    const room = new Uint8Array(wasm.memory.buffer, at, bytes.length + flags.length);
    room.set(bytes);
    room.set(flags, bytes.length);
  }

  function receive(from, to) {
    return decoder.decode(new Uint8Array(wasm.memory.buffer, wasm.output() + from, to - from));
  }

  function parse(text, { speech = true } = {}) {
    if (typeof text !== "string") throw new TypeError("engast: the text to parse must be a string");
    send(text);
    const middle = wasm.parse(speech ? 1 : 0);
    const clean = receive(0, middle);
    const tree = JSON.parse(receive(middle, wasm.output_size()));
    return new Document(text, tree, (drop) => {
      if (!drop) return clean;
      send(text, tree.marks.map((mark) => (drop(mark) ? 1 : 0)));
      wasm.clean(speech ? 1 : 0, tree.marks.length);
      return receive(0, wasm.output_size());
    });
  }

  return { parse };
}

export class Document {
  #clean;

  constructor(text, tree, clean) {
    Object.assign(this, tree);
    this.#clean = clean;
    // not part of the format, so JSON.stringify leaves it out
    Object.defineProperty(this, "text", { value: text });
  }

  clean(drop) {
    return this.#clean(drop);
  }

  *walk() {
    for (const sentence of this.children) yield* walk(sentence);
  }

  find(wanted) {
    const wants = Object.entries(wanted);
    return [...this.walk()].filter((node) => wants.every(([name, value]) => node[name] === value));
  }

  source(item) {
    return this.text.slice(...item.span);
  }

  words(node) {
    let out = "";
    let end = -1;
    for (const { token } of leaves(node)) {
      const { text, span, pos } = this.tokens[token];
      const glued = end < 0 || span[0] === end || (pos === "PUNCT" && ",.;:!?)".includes(text));
      out += glued ? text : " " + text;
      end = span[1];
    }
    return out;
  }
}

const isNode = (item) => "children" in item;

export function* walk(node) {
  yield node;
  for (const item of node.children) if (isNode(item)) yield* walk(item);
}

function* leaves(node) {
  for (const item of node.children) {
    if (isNode(item)) yield* leaves(item);
    else yield item;
  }
}

export function child(node, role) {
  return node.children.find((item) => isNode(item) && item.role === role);
}
