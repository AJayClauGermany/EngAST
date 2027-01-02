"""Score disfluency removal on spontaneous speech.

    python3 eval/evaluate_speech.py                      every corpus, dev part
    python3 eval/evaluate_speech.py swb raw-swb --test   held-out part
    python3 eval/evaluate_speech.py swb --show missed    also: extra, and --only repair|filler|marker

swb       Switchboard phone calls (DisfluencySpeech), with punctuation and cut-off words
raw-swb   the same as a speech recognizer might give it: lower case, no punctuation, no cut-off words
ami       AMI meetings. Never used for tuning.
disflqa   Disfl-QA: questions with a correction in them, each with its fluent version

The first three count removed words, as Switchboard work and the DRES benchmark do:
precision = removed words that a human also removed, recall = the reverse.
"""
import argparse
import collections
import difflib
import json
import multiprocessing
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "prototype"))
from engast import DROP, parse

CACHE = pathlib.Path(__file__).resolve().parent / ".cache"
OURS = {"filled_pause": "filler", "discourse_marker": "marker", "editing_term": "marker", "retraction": "marker",
        "repair": "repair", "repetition": "repair", "cutoff": "repair"}


# -- corpora: lists of (word, label), label "" for words to keep ------------

def switchboard(test):
    """{F uh} filler, {D you know} / {E I mean} marker, [ taken back + repair ]. {C and} and {A aside} stay."""
    for x in json.loads((CACHE / "disfluencyspeech.json").read_text()):
        held = x["split"] != "train" or x["row"] >= 3000
        if held != test:
            continue
        s = re.sub(r"<[^>]*>", " ", x["transcript_annotated"])
        pieces = re.findall(r"\{[A-Z]|[\[\]+}]|[^\s\[\]{}+]+", s)
        # a "[" only opens a repair if its "+" is there; utterance cuts can lose either
        stack, opens = [], {}
        for k, p in enumerate(pieces):
            if p == "[":
                stack.append(k)
            elif p == "+" and stack:
                opens[stack[-1]] = k
            elif p == "]" and stack:
                stack.pop()
        out, depth, labels = [], [], []
        for k, p in enumerate(pieces):
            if p == "[":
                depth.append(k if k in opens else None)
            elif p == "+":
                if depth and depth[-1] is not None:
                    depth[-1] = None
            elif p == "]":
                if depth:
                    depth.pop()
            elif p[0] == "{":
                labels.append({"F": "filler", "D": "marker", "E": "marker"}.get(p[1:], ""))
            elif p == "}":
                if labels:
                    labels.pop()
            elif re.fullmatch(r"[-–—]+|[.,?!/]+", p):
                if p[0] in ".,?!" and out:
                    out[-1] = (out[-1][0].rstrip(".,?!") + p[0], out[-1][1])
            else:
                label = "repair" if any(d is not None for d in depth) else next((v for v in reversed(labels) if v), "")
                out.append((p, label))
        if out:
            yield out


def ami(test):
    """Each speaker's words, cut at sentence punctuation."""
    removed = {"1": "repair", "3": "marker", "4": "marker", "5": "filler", "16": "repair", "19": "repair"}
    ns = "{http://nite.sourceforge.net/}"
    for f in sorted((CACHE / "ami/disfluency").glob("*.xml")):
        label = {}

        def visit(node, above):
            kind = next((p.get("href").split("_")[-1].rstrip(")") for p in node.findall(ns + "pointer")
                         if p.get("role") == "dsfl-type"), None)
            here = above or removed.get(kind, "")
            for c in node:
                if c.tag == ns + "child":
                    ids = [int(n) for n in re.findall(r"words(\d+)\)", c.get("href"))]
                    for n in range(ids[0], ids[-1] + 1):
                        label[n] = label.get(n) or here
                elif c.tag == "dsfl":
                    visit(c, here)

        for d in ET.parse(f).getroot():
            visit(d, "")
        if not label:
            continue
        words, cur = ET.parse(CACHE / "ami/words" / f.name.replace("disfluency", "words")).getroot(), []
        last = max(label)
        for w in words:
            n = w.get(ns + "id").rsplit("words", 1)[1]
            n = int(n) if n.isdigit() else last + 1
            if n > last or w.tag != "w" or not w.text:
                continue
            if w.get("punc"):
                if cur:
                    cur[-1] = (cur[-1][0] + w.text, cur[-1][1])
                    if w.text in ".?!":
                        yield cur
                        cur = []
                continue
            text = w.text + ("-" if w.get("trunc") else "")
            cur.append((text, label.get(n, "")))
        if cur:
            yield cur


def raw(items):
    """Roughly what speech recognition gives without a punctuation model."""
    for words in items:
        out = [(w.strip(".,?!").lower(), l) for w, l in words if not w.strip(".,?!").endswith("-")]
        out = [(w, l) for w, l in out if w]
        if out:
            yield out


def disflqa(test):
    for x in json.loads((CACHE / f"disflqa-{'test' if test else 'dev'}.json").read_text()).values():
        if x["disfluent"] and x["disfluent"] != "#VALUE!":
            yield x["disfluent"].replace('\\"', '"').strip(), x["original"].strip()


# -- scoring ----------------------------------------------------------------

def score_words(words):
    text, spans = "", []
    for w, label in words:
        text += " " if text else ""
        spans.append((len(text), len(text) + len(w), label))
        text += w
    doc = parse(text)
    got = {}
    for t in doc.all_tokens:
        if t.mark and t.mark.kind in DROP and t.kind != "punct":
            got[t.start] = t.mark
    out = []
    for a, b, label in spans:
        m = next((got[p] for p in range(a, b) if p in got), None)
        out.append((text[a:b], label, OURS[m.kind] if m else "", m.rule if m else ""))
    return text, out


def normal(s):
    return re.findall(r"[\w']+", s.lower().replace("’", "'"))


def score_pair(pair):
    said, want = pair
    got = parse(said).clean()
    a, b, c = normal(got), normal(want), normal(said)
    errors = lambda x: sum(max(i2 - i1, j2 - j1) for op, i1, i2, j1, j2 in
                           difflib.SequenceMatcher(None, x, b, False).get_opcodes() if op != "equal")
    return said, want, got, a == b, errors(a), errors(c), len(b)


def prf(hit, ours, gold):
    p, r = hit / max(ours, 1), hit / max(gold, 1)
    return f"P {p:5.1%}  R {r:5.1%}  F1 {2 * p * r / max(p + r, 1e-9):5.1%}  (n={gold})"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("corpora", nargs="*", default=["swb", "raw-swb", "ami", "disflqa"])
    ap.add_argument("--test", action="store_true")
    ap.add_argument("--show", choices=["missed", "extra", "rules"])
    ap.add_argument("--only", choices=["repair", "filler", "marker"])
    a = ap.parse_args()
    with multiprocessing.Pool() as pool:
        for name in a.corpora:
            if name == "disflqa":
                rows = pool.map(score_pair, disflqa(a.test), chunksize=50)
                if a.show:
                    for said, want, got, ok, *_ in rows:
                        if not ok and (got == said) == (a.show == "missed"):
                            print(f"  said {said}\n  want {want}\n  got  {got}\n")
                n, size = len(rows), sum(r[6] for r in rows)
                print(f"disflqa: {n} questions  exact match {sum(r[3] for r in rows) / n:.1%}  "
                      f"word errors {sum(r[4] for r in rows) / size:.1%} (left alone: {sum(r[5] for r in rows) / size:.1%})")
                continue
            items = {"swb": switchboard, "ami": ami}[name.removeprefix("raw-")](a.test)
            rows = pool.map(score_words, raw(items) if name.startswith("raw-") else items, chunksize=50)
            words = [w for _, out in rows for w in out]
            print(f"{name}: {len(words)} words, {sum(bool(w[1]) for w in words) / len(words):.1%} removed by humans")
            print("  all removals ", prf(sum(bool(l and o) for _, l, o, _ in words), sum(bool(o) for _, _, o, _ in words),
                                         sum(bool(l) for _, l, _, _ in words)))
            for kind in ("repair", "filler", "marker"):
                print(f"  {kind:13}", prf(sum(l == o == kind for _, l, o, _ in words),
                                          sum(o == kind for _, _, o, _ in words), sum(l == kind for _, l, _, _ in words)))
            if a.show == "rules":
                n, hit = collections.Counter(), collections.Counter()
                for _, l, o, rule in words:
                    if o:
                        n[o, rule] += 1
                        hit[o, rule] += bool(l)
                for k, c in n.most_common():
                    print(f"  {c:6} {hit[k] / c:5.0%}  {k[0]} {k[1]}")
            elif a.show:
                for text, out in rows:
                    bad = [w for w, l, o, _ in out if (l and not o if a.show == "missed" else o and not l)
                           and a.only in (None, l or o)]
                    if bad:
                        print(f"  {bad} | {text}")


if __name__ == "__main__":
    main()
