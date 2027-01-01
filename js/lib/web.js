// Browsers and bundlers: fetch the engine while the module loads, so that parse() need not wait.
import { load } from "./core.js";

export const { parse } = await load(new URL("./engast.wasm", import.meta.url));
export { child, walk } from "./core.js";
