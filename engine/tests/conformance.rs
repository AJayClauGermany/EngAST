//! The files every implementation has to reproduce, and what a caller may rely on for any input.
use engast::{parse, Child, Document, MarkKind, Node, NodeKind, OffsetUnit, Options, Role};
use serde_json::Value;
use std::fs;
use std::path::Path;

fn conformance() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance")
}

fn json(doc: &Document, unit: OffsetUnit) -> Value {
    serde_json::from_str(&doc.to_json(unit)).expect("valid JSON")
}

#[test]
fn trees_match_the_conformance_files() {
    let mut seen = 0;
    for entry in fs::read_dir(conformance()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.ends_with(".json") || name == "format.schema.json" {
            continue;
        }
        let want: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let doc = parse(want["text"].as_str().unwrap());
        assert_eq!(json(&doc, OffsetUnit::CodePoint), want["tree"], "{name}");
        assert_eq!(doc.clean(), want["clean"].as_str().unwrap(), "{name}");
        seen += 1;
    }
    assert!(seen >= 10);
}

/// One line showing the structure, as `prototype/engast/shape.py` writes it.
fn shape(n: Node) -> String {
    if !matches!(n.kind(), NodeKind::Sentence | NodeKind::Clause) {
        return format!("{}({})", n.role().unwrap(), n.text());
    }
    let inside: Vec<String> = n.nodes().map(shape).collect();
    let label = n.role().map_or_else(|| n.attributes().mood.unwrap().as_str(), |r| r.as_str());
    format!("{label}[{}]", inside.join(" "))
}

#[test]
fn everyday_sentences_keep_their_shape() {
    for line in fs::read_to_string(conformance().join("everyday.txt")).unwrap().lines() {
        let (text, want) = line.split_once('\t').unwrap();
        let got: Vec<String> = parse(text).sentences().map(shape).collect();
        assert_eq!(got.join(" "), want, "{text}");
    }
}

#[test]
fn spans_slice_the_text_in_every_unit() {
    let text = "😀 Café owner called, um, Zoë.";
    let wide: Vec<u16> = text.encode_utf16().collect();
    let chars: Vec<char> = text.chars().collect();
    for unit in [OffsetUnit::Utf8, OffsetUnit::Utf16, OffsetUnit::CodePoint] {
        for t in json(&parse(text), unit)["tokens"].as_array().unwrap() {
            let (a, b) = (t["span"][0].as_u64().unwrap() as usize, t["span"][1].as_u64().unwrap() as usize);
            let got = match unit {
                OffsetUnit::Utf8 => text[a..b].to_owned(),
                OffsetUnit::Utf16 => String::from_utf16(&wide[a..b]).unwrap(),
                OffsetUnit::CodePoint => chars[a..b].iter().collect(),
            };
            assert_eq!(got, t["text"].as_str().unwrap(), "{unit:?}");
        }
    }
}

#[test]
fn what_clean_removes_can_be_chosen() {
    let doc = parse("Um, I was, like, tired.");
    assert_eq!(doc.clean(), "I was tired.");
    assert_eq!(doc.clean_where(|m| m.kind() == MarkKind::FilledPause), "I was, like, tired.");
    assert_eq!(doc.clean_where(|m| m.is_certain()), "I was, like, tired.");
    assert!(Options::default().speech(false).parse("The the.").marks().is_empty());
}

/// Levels of brackets in JSON.
fn nesting(json: &str) -> usize {
    let (mut now, mut most, mut quoted, mut escaped) = (0, 0, false, false);
    for c in json.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => (now, most) = (now + 1, most.max(now + 1)),
            ']' | '}' if !quoted => now -= 1,
            _ => {}
        }
    }
    most
}

fn words(n: Node, out: &mut Vec<usize>) {
    for c in n.children() {
        match c {
            Child::Node(n) => words(n, out),
            Child::Word(w) => out.push(w.index()),
        }
    }
}

fn check(text: &str) -> Document {
    let doc = parse(text);
    // lossless: tokens plus white space rebuild the text
    let mut at = 0;
    for t in doc.tokens() {
        let gap = &text[at..t.span().start];
        assert!(gap.chars().all(|c| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)), "{text:?}");
        at = t.span().end;
    }
    assert!(text[at..].chars().all(|c| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)), "{text:?}");
    // complete and in order: every word that no mark hides is in the tree exactly once
    let mut seen = Vec::new();
    for s in doc.sentences() {
        words(s, &mut seen);
    }
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{text:?}");
    for (i, t) in doc.tokens().iter().enumerate() {
        let hidden = t.mark().is_some_and(|m| doc.marks()[m].kind() != MarkKind::Hedge);
        let word = text[t.span()].chars().any(char::is_alphanumeric);
        assert!(!word || hidden != seen.binary_search(&i).is_ok(), "{text:?}");
    }
    for n in doc.walk() {
        assert!(n.span().start < n.span().end, "{text:?}");
    }
    doc.clean();
    doc
}

#[test]
fn odd_input() {
    for text in [
        "",
        " ",
        "\n\n",
        ".",
        "...",
        "?!",
        "um",
        "um uh",
        "\"",
        "\"\"",
        "'",
        "a",
        "- - -",
        "the the the",
        "to to to to",
        "and and",
        "😀 ok",
        "1. Open it\n2. Close it",
        "I mean",
        "scratch that",
        "if if if",
        "who who",
        "C:\\temp\\a.txt",
        "a@b.co http://x.y/z?q=1.",
        "\t\u{a0}hi",
        "\u{0}",
        "\u{1f}",
        "e\u{301}",
        "\u{200d}",
        "\u{feff}Hi.",
        "ß- ǅ İ.w",
    ] {
        check(text);
    }
}

#[test]
fn any_mix_of_words_and_characters() {
    let words: Vec<&str> = "the a dog runs ran running is was to of in on and or but if when who that which like i you he it \
        not n't can will have done um uh , . ; \" “ ” ' ( ) - — -- ... ? ! 3 1. $5 quickly yesterday no wait i mean scratch \
        what because so then users' we've cannot dunno http://a.b/c a@b.co 😀 İ ß th- blorfing Mary U.S. Dr. \n \u{a0} \u{2028}"
        .split(' ')
        .collect();
    let mut state: u64 = 7;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    for round in 0..3000 {
        let glue = if round % 3 == 0 { "" } else { " " };
        let picked: Vec<&str> = (0..1 + next(20)).map(|_| words[next(words.len())]).collect();
        json(&check(&picked.join(glue)), OffsetUnit::Utf16);
    }
}

/// Also a check of stack use: tests run on threads with 2 MB, and debug builds use the most.
#[test]
fn long_and_nested_input() {
    for (unit, times) in [
        ("I think that he said that we know that ", 300),
        ("the man who saw the dog that bit ", 300),
        ("if when because ", 600),
        ("\" a \" b ", 600),
        ("on tuesday sorry wednesday ", 600),
        ("um ", 4000),
        ("word ", 4000),
        ("(", 4000),
        ("a.b", 4000),
    ] {
        let depth = nesting(&check(&unit.repeat(times)).to_json(OffsetUnit::Utf8));
        assert!(depth < 64, "{unit}: {depth}");
    }
}

#[test]
fn can_be_shared_between_threads() {
    fn shared<T: Send + Sync + 'static>() {}
    shared::<Document>();
    let want = parse("The the dog barks.").to_json(OffsetUnit::Utf8);
    let all: Vec<_> =
        (0..4).map(|_| std::thread::spawn(|| parse("The the dog barks.").to_json(OffsetUnit::Utf8))).collect();
    for t in all {
        assert_eq!(t.join().unwrap(), want);
    }
}

#[test]
fn tree_can_be_read() {
    let doc = parse("If the alarm rings, close the door.");
    let main = doc.sentences().next().unwrap().child(Role::Main).unwrap();
    assert_eq!(main.child(Role::Object).unwrap().text(), "the door");
    assert_eq!(main.child(Role::Condition).unwrap().attributes().marker.as_deref(), Some("if"));
    assert_eq!(main.child(Role::Condition).unwrap().source(), "If the alarm rings");
}
