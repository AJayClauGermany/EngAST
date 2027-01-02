//! `engast [tree|json|clean|issues] [file]` reads standard input without a file.
use engast::{parse, Child, Document, Node, OffsetUnit};
use std::fmt::Write as _;
use std::io::{self, Read, Write as _};
use std::process::ExitCode;

const USAGE: &str = "engast [tree|json|clean|issues] [file]   reads standard input without a file";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args.first().map(String::as_str) {
        Some("tree" | "json" | "clean" | "issues") => args.remove(0),
        _ => "tree".to_owned(),
    };
    if args.len() > 1 || args.first().is_some_and(|a| a.starts_with('-')) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let text = match args.first() {
        Some(path) => std::fs::read_to_string(path),
        None => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text).map(|_| text)
        }
    };
    let text = match text {
        Ok(text) => text,
        Err(e) => {
            eprintln!("engast: {}: {e}", args.first().map_or("standard input", |a| a));
            return ExitCode::FAILURE;
        }
    };
    let doc = parse(text);
    let out = match &*mode {
        "json" => doc.to_json(OffsetUnit::CodePoint) + "\n",
        "clean" => doc.clean() + "\n",
        "issues" => issues(&doc),
        _ => tree(&doc),
    };
    match io::stdout().write_all(out.as_bytes()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("engast: {e}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

/// One `line:column: code: message` per issue.
fn issues(doc: &Document) -> String {
    let (mut out, mut line, mut counted) = (String::new(), 1, 0);
    for x in doc.issues() {
        let at = x.span().start;
        line += doc.text()[counted..at].matches('\n').count();
        counted = at;
        let start = doc.text()[..at].rfind('\n').map_or(0, |n| n + 1);
        let column = doc.text()[start..at].chars().count() + 1;
        let _ = writeln!(out, "{line}:{column}: {}: {}", x.code(), x.message());
    }
    out
}

fn tree(doc: &Document) -> String {
    let mut out = String::new();
    for s in doc.sentences() {
        show(s, 0, &mut out);
    }
    for m in doc.marks() {
        let likely = if m.is_certain() { "" } else { ", likely" };
        let words: Vec<&str> = m.tokens().iter().map(|&i| &doc.text()[doc.tokens()[i].span()]).collect();
        let _ = writeln!(out, "~ {} ({}{likely}): {}", m.kind(), m.rule(), words.join(" "));
    }
    out
}

fn show(node: Node, depth: usize, out: &mut String) {
    let _ = write!(out, "{:1$}{2}", "", 2 * depth, node.kind());
    if let Some(role) = node.role() {
        let _ = write!(out, " [{role}]");
    }
    let mut gap = "  ";
    for (name, value) in node.attributes().iter().filter(|(name, _)| *name != "head_token") {
        let _ = write!(out, "{gap}{name}={value}");
        gap = " ";
    }
    if node.nodes().next().is_none() {
        let _ = writeln!(out, "  \"{}\"", node.text());
        return;
    }
    out.push('\n');
    for child in node.children() {
        match child {
            Child::Node(n) => show(n, depth + 1, out),
            Child::Word(w) => {
                let _ = write!(out, "{:1$}{2}", "", 2 * depth + 2, w.token().pos());
                if let Some(role) = w.role() {
                    let _ = write!(out, " [{role}]");
                }
                let _ = writeln!(out, "  \"{}\"", w.text());
            }
        }
    }
}
