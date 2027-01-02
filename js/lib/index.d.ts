import type { DocumentTree, Mark, Node, Role, Span } from "./tree.js";

export * from "./tree.js";

export interface Options {
  /**
   * Look for fillers, repeats and corrections, and for sentence ends in text without
   * punctuation. On by default. Turn it off for edited prose.
   */
  speech?: boolean;
}

/** Parse any English text. Never fails: what is not understood is kept and flagged. */
export function parse(text: string, options?: Options): Document;

/** The first node directly below with this role. */
export function child(node: Node, role: Role): Node | undefined;

/** A node and every node below it, in text order. */
export function walk(node: Node): Generator<Node>;

/** A parsed text. JSON.stringify gives the tree format, with positions as JavaScript counts them. */
export interface Document extends DocumentTree {
  /** The text as it was given. */
  readonly text: string;

  /**
   * The text without fillers, repeats and corrected words. Pass a function to choose which
   * marks go: `doc.clean(mark => mark.certain)`.
   */
  clean(drop?: (mark: Mark) => boolean): string;

  /** Every node of every tree, in text order. */
  walk(): Generator<Node>;

  /** Every node with these values: `doc.find({ type: "Clause", role: "main" })`. */
  find<T extends Node["type"]>(wanted: { type: T } & Partial<Extract<Node, { type: T }>>): Extract<Node, { type: T }>[];
  find(wanted: { role: Role }): Node[];

  /** The exact text under a node, token or issue, hidden words included. */
  source(item: { span: Span }): string;

  /** The text of a node without hidden words. */
  words(node: Node): string;
}
