"""Score sentence splitting when a transcript has no punctuation at all.

    python3 eval/evaluate_splits.py                 every corpus, dev part
    python3 eval/evaluate_splits.py gum --test      held-out part
    python3 eval/evaluate_splits.py swb --show missed    also: extra, rules

swb   Switchboard phone calls, one turn at a time, fillers included
gum   spoken genres of UD GUM (interviews, podcasts, talks, conversation), five sentences at a time
ewt   web text from UD EWT, five sentences at a time
ami   AMI meetings, five sentences of one speaker at a time. Never used for tuning.

Punctuation and capitals are removed and the text is parsed. A split is the start of a Sentence.

recall     how many of the original sentence ends (. ? !) became a split
precision  how many splits fall where the original had punctuation of any kind
"""
import argparse
import collections
import itertools
import multiprocessing
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "prototype"))
from conllu import CACHE
from engast import parse
from evaluate_speech import ami, switchboard

SPOKEN = ("conversation", "court", "interview", "podcast", "speech", "vlog")


def treebank(names, genres=()):
    """Sentences grouped by document, five at a time."""
    for name in names:
        docs = {}
        doc = ""
        for line in open(CACHE / f"{name}.conllu", encoding="utf-8"):
            if line.startswith("# newdoc id"):
                doc = line.split("=", 1)[1].strip()
            elif line.startswith("# text = "):
                docs.setdefault(doc, []).append(line[9:].strip())
        for doc, sents in docs.items():
            if not genres or doc.split("_")[1] in genres:
                # a fragment such as a heading has no end mark; every sentence here ends by definition
                yield from fives([[(w, "") for w in s.split()] for s in sents])


def fives(sents):
    for n in range(0, len(sents), 5):
        group = []
        for s in sents[n:n + 5]:
            if s:
                group += s[:-1] + [(s[-1][0].rstrip(".,?!") + ".", s[-1][1])]
        yield group


def corpus(name, test):
    if name == "swb":
        return switchboard(test)
    if name == "ami":
        return fives(list(ami(test)))
    if name == "gum":
        return treebank(["en_gum-test"] if test else ["en_gum-train", "en_gum-dev"], SPOKEN)
    return treebank(["en_ewt-test"] if test else ["en_ewt-dev"])


def strip(words):
    """(text, {offset: "" | "," | "."}): the mark that stood before the word at each offset."""
    text, before, last = "", {}, ""
    for w, _ in words:
        bare = re.sub(r"^\W+|[^\w-]+$", "", w).lower()
        end = "." if re.search(r"[.?!][\"'”’)]*$", w) and not re.match(r"(?:\w\.)+$|(?:mr|mrs|dr|ms|st|vs|etc)\.$", w.lower()) \
            else "," if re.search(r"\W$", w) else ""
        lead = "," if re.match(r"[(\"“\-–—]", w) else ""
        if bare and not bare.endswith("-"):
            text += " " if text else ""
            before[len(text)] = max(last, lead, key=" ,.".find) if last or lead else ""
            text += bare
            last = end
        else:
            last = max(last, end, key=" ,.".find) if last or end else ""
    return text, before


def splits(doc):
    """{offset where a sentence starts: rule}"""
    return {next(s.tokens()).start: s.attrs.get("split_rule", "") for s in doc.children}


def score(words):
    text, before = strip(words)
    if not text:
        return None
    doc = parse(text)
    live = [t for t in doc.all_tokens if t.start in before]
    first = {}              # a filler at the join belongs to neither side: move to the next kept word
    mark = ""
    for t in live:
        mark = max(mark, before[t.start], key=" ,.".find) if mark or before[t.start] else ""
        if not (t.mark and t.mark.trivia):
            first[t.start] = mark
            mark = ""
    keys = list(first)
    if not keys:
        return None
    first.pop(keys[0])
    got = {p: r for p, r in splits(doc).items() if p in first}
    return text, first, got


def show(text, at):
    return text[max(0, at - 45):at].rjust(45) + "| " + text[at:at + 40]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("corpora", nargs="*", default=["swb", "gum", "ewt", "ami"])
    ap.add_argument("--test", action="store_true")
    ap.add_argument("--show", choices=["missed", "extra", "rules"])
    a = ap.parse_args()
    with multiprocessing.Pool() as pool:
        for name in a.corpora:
            rows = [r for r in pool.map(score, corpus(name, a.test), chunksize=20) if r]
            if a.show == "rules":
                tally = collections.defaultdict(collections.Counter)
                for _, f, g in rows:
                    for at, rule in g.items():
                        tally[rule][f[at]] += 1
                for rule, c in sorted(tally.items(), key=lambda x: -sum(x[1].values())):
                    k = sum(c.values())
                    print(f"  {k:5}  {1 - c[''] / k:4.0%} at punctuation  {c['.'] / k:4.0%} at a sentence end  {rule}")
            elif a.show:
                for text, first, got in rows:
                    for at, m in first.items():
                        if (m == "." and at not in got) if a.show == "missed" else (not m and at in got):
                            print(f"{got.get(at, ''):22}", show(text, at))
            ends = sum(m == "." for _, f, _ in rows for m in f.values())
            hit = sum(f[p] == "." for _, f, g in rows for p in g)
            good = sum(f[p] != "" for _, f, g in rows for p in g)
            n = sum(len(g) for *_, g in rows)
            p, r = good / max(n, 1), hit / max(ends, 1)
            print(f"{name}: {sum(len(f) for _, f, _ in rows)} words, {ends} sentence ends, {n} splits  "
                  f"precision {p:.1%} ({hit / max(n, 1):.1%} on a sentence end)  recall {r:.1%}  F1 {2 * p * r / max(p + r, 1e-9):.1%}")


if __name__ == "__main__":
    main()
