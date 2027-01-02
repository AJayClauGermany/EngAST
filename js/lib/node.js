// Node, Bun and Deno: read the engine from disk. No waiting, so require("engast") works too.
import { readFileSync } from "node:fs";
import { connect } from "./core.js";

const bytes = readFileSync(new URL("./engast.wasm", import.meta.url));

export const { parse } = connect(new WebAssembly.Instance(new WebAssembly.Module(bytes)));
export { child, walk } from "./core.js";
