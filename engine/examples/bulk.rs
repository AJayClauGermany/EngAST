//! Parse many texts at once: one JSON string per line in, `{"clean":...,"tree":...}` per line
//! out. Used to compare engines. With `--time`, print the speed and nothing else.
use engast::{parse, OffsetUnit};
use std::io::{self, BufWriter, Read, Write};
use std::time::Instant;

fn main() -> io::Result<()> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let texts: Vec<String> = input.lines().map(unquote).collect();
    if std::env::args().any(|a| a == "--time") {
        let began = Instant::now();
        parse("warm up");
        let load = began.elapsed();
        let began = Instant::now();
        let words: usize = texts.iter().map(|t| parse(t.as_str()).tokens().len()).sum();
        let took = began.elapsed().as_secs_f64();
        println!(
            "load {:.1} ms, {words} tokens in {took:.3} s: {:.0} per second",
            load.as_secs_f64() * 1e3,
            words as f64 / took
        );
        return Ok(());
    }
    let mut out = BufWriter::new(io::stdout().lock());
    for text in texts {
        let doc = parse(text);
        writeln!(out, "{{\"clean\":{},\"tree\":{}}}", quote(&doc.clean()), doc.to_json(OffsetUnit::CodePoint))?;
    }
    out.flush()
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Read a JSON string as Python's `json.dumps(text, ensure_ascii=False)` writes it.
fn unquote(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line[1..line.len() - 1].chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('b') => '\u{8}',
                Some('f') => '\u{c}',
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).expect("a \\u escape")
                }
                Some(c) => c,
                None => break,
            },
            c => c,
        });
    }
    out
}
