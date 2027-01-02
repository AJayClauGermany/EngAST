// Written by build.mjs from conformance/format.schema.json. docs/format.md explains every name.

export interface DocumentTree {
  type: "Document";
  format: 1;
  offset_unit: "codepoint" | "utf8" | "utf16";
  span: Span;
  children: Sentence[];
  tokens: Token[];
  marks: Mark[];
  issues: Issue[];
}

export type Span = [number, number];

export interface Sentence {
  type: "Sentence";
  span: Span;
  children: Child[];
  mood: "declarative" | "interrogative" | "imperative" | "fragment";
  split_rule?: string;
  role?: "content";
}

export interface Clause {
  type: "Clause";
  span: Span;
  children: Child[];
  mood: "declarative" | "interrogative" | "imperative" | "fragment";
  role: "main" | "condition" | "time" | "place" | "reason" | "purpose" | "result" | "concession" | "contrast" | "comparison" | "manner" | "exception" | "complement" | "relative" | "infinitive" | "gerund" | "participle" | "subject";
  marker?: string;
  negated?: true;
  inverted?: true;
  joined_by?: string;
  run_on?: true;
  shared_subject?: true;
  form?: "infinitive" | "gerund";
}

export interface NounPhrase {
  type: "NounPhrase";
  span: Span;
  children: Child[];
  head: string;
  head_token: number;
  role: "subject" | "object" | "indirect_object" | "complement" | "modifier" | "topic" | "expletive" | "apposition" | "conjunct" | "loose";
  number?: "singular" | "plural";
  definite?: boolean;
  pronoun?: true;
  question?: true;
  coordination?: string;
}

export interface VerbPhrase {
  type: "VerbPhrase";
  span: Span;
  children: Child[];
  head: string;
  head_token: number;
  form: "finite" | "base" | "infinitive" | "gerund" | "participle";
  role: "predicate" | "auxiliary";
  tense?: "present" | "past" | "future";
  aspect?: "perfect" | "progressive" | "perfect_progressive";
  voice?: "passive";
  modal?: string;
  particle?: string;
}

export interface PrepPhrase {
  type: "PrepPhrase";
  span: Span;
  children: Child[];
  preposition: string;
  head: string;
  head_token: number;
  role: "modifier" | "loose";
}

export interface AdjPhrase {
  type: "AdjPhrase";
  span: Span;
  children: Child[];
  head: string;
  head_token: number;
  role: "complement" | "loose";
  question?: true;
}

export interface AdvPhrase {
  type: "AdvPhrase";
  span: Span;
  children: Child[];
  head: string;
  head_token: number;
  role: "modifier" | "loose";
  question?: true;
}

export interface ParticlePhrase {
  type: "ParticlePhrase";
  span: Span;
  children: Child[];
  head: string;
  head_token: number;
  role: "particle";
}

export interface Quote {
  type: "Quote";
  span: Span;
  children: Child[];
  head: string;
  head_token: number;
  role: "subject" | "object" | "indirect_object" | "complement" | "modifier" | "topic" | "expletive" | "apposition" | "conjunct" | "loose";
}

export interface Word {
  type: "Word";
  role: "head" | "determiner" | "quantity" | "possessor" | "possessive" | "modifier" | "preposition" | "coordinator" | "marker" | "auxiliary" | "modal" | "infinitive" | "negation" | "particle" | "stranded" | "interjection" | "loose";
  token: number;
  text: string;
}

export interface Punct {
  type: "Punct";
  token: number;
  text: string;
}

export type Child = Sentence | Clause | NounPhrase | VerbPhrase | PrepPhrase | AdjPhrase | AdvPhrase | ParticlePhrase | Quote | Word | Punct;

export interface Token {
  text: string;
  span: Span;
  pos: "ADJ" | "ADP" | "ADV" | "AUX" | "CCONJ" | "DET" | "INTJ" | "NOUN" | "NUM" | "PART" | "PRON" | "PROPN" | "PUNCT" | "SCONJ" | "SYM" | "VERB" | "X";
  lemma: string;
  rule: string;
  number?: "singular" | "plural";
  form?: "base" | "finite" | "participle" | "gerund" | "modal";
  tense?: "present" | "past";
  degree?: "comparative" | "superlative" | "ordinal";
}

export interface Mark {
  kind: "filled_pause" | "cutoff" | "repetition" | "repair" | "abandoned" | "editing_term" | "retraction" | "discourse_marker" | "hedge";
  tokens: number[];
  certain: boolean;
  rule: string;
  replaced_by?: number[];
}

export interface Issue {
  code: "fragment" | "run_on" | "attachment" | "loose" | "guessed_word";
  span: Span;
  message: string;
}

export type Node = Sentence | Clause | NounPhrase | VerbPhrase | PrepPhrase | AdjPhrase | AdvPhrase | ParticlePhrase | Quote;
export type Role = NonNullable<Node["role"]>;
