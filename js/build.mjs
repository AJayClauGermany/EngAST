// Builds the engine and writes the types of the tree from the format's schema. Needs Rust with
// the wasm32-unknown-unknown target.
import { execFileSync } from "node:child_process";
import { copyFileSync, readFileSync, writeFileSync } from "node:fs";

const at = (path) => new URL(path, import.meta.url);

const cargo = ["build", "--release", "--package", "engast-wasm", "--target", "wasm32-unknown-unknown"];
execFileSync("cargo", cargo, { cwd: at(".."), stdio: "inherit" });
copyFileSync(at("../target/wasm32-unknown-unknown/release/engast_wasm.wasm"), at("lib/engast.wasm"));
copyFileSync(at("../LICENSE"), at("LICENSE"));
copyFileSync(at("../data/NOTICE"), at("NOTICE"));

const schema = JSON.parse(readFileSync(at("../conformance/format.schema.json"), "utf8"));
const title = (name) => name[0].toUpperCase() + name.slice(1);

function type(rule, indent) {
  if (rule.$ref) return title(rule.$ref.split("/").pop());
  if ("const" in rule) return JSON.stringify(rule.const);
  if (rule.enum) return rule.enum.map((v) => JSON.stringify(v)).join(" | ");
  if (rule.oneOf) return rule.oneOf.map((v) => type(v, indent)).join(" | ");
  if (rule.type === "array") {
    const item = type(rule.items, indent);
    return rule.maxItems === 2 ? `[${item}, ${item}]` : item.includes("|") ? `(${item})[]` : `${item}[]`;
  }
  if (rule.type === "object") return shape(rule, indent);
  return { string: "string", integer: "number", boolean: "boolean" }[rule.type];
}

function shape(rule, indent) {
  const lines = Object.entries(rule.properties).map(([name, value]) => {
    const optional = rule.required.includes(name) ? "" : "?";
    return `${indent}  ${name}${optional}: ${type(value, indent + "  ")};\n`;
  });
  return `{\n${lines.join("")}${indent}}`;
}

const defs = Object.entries(schema.$defs).map(([name, rule]) =>
  rule.type === "object" ? `export interface ${title(name)} ${type(rule, "")}` : `export type ${title(name)} = ${type(rule, "")};`);
const nodes = Object.entries(schema.$defs).filter(([, rule]) => rule.properties?.children).map(([name]) => name);
writeFileSync(at("lib/tree.d.ts"), `// Written by build.mjs from conformance/format.schema.json. docs/format.md explains every name.

export interface DocumentTree ${shape(schema, "")}

${defs.join("\n\n")}

export type Node = ${nodes.join(" | ")};
export type Role = NonNullable<Node["role"]>;
`);
