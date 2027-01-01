import type { Document, Options } from "./index.js";

export interface Engine {
  parse(text: string, options?: Options): Document;
}

/**
 * Load the engine yourself, for places where engast.wasm cannot be found automatically.
 * Takes a URL, a Response, the bytes, or a compiled module.
 */
export function load(source: Source | Promise<Source>): Promise<Engine>;

export type Source = string | URL | Response | BufferSource | WebAssembly.Module;

export { child, walk } from "./index.js";
