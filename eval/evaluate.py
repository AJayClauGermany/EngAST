"""Score the parser against Universal Dependencies treebanks.

    python3 eval/evaluate.py en_gum-dev            scores
    python3 eval/evaluate.py en_gum-train/4        scores on every 4th sentence
    python3 eval/evaluate.py raw-en_gum-dev        the same text with punctuation and capitals removed
    python3 eval/evaluate.py en_gum-dev pos        word-class confusions
    python3 eval/evaluate.py en_gum-dev subject    misses and false hits, also: object like reparandum

pos         word class, on tokens both sides split alike
predicate   head verb of the sentence's first main clause (UD root, or its copula)
subject     (verb, subject) pairs; the UD subject must sit in our subject phrase
object      (verb, direct object) pairs, same criterion
reparandum  words the speaker took back (GUM only)
like        "like" used as a filler (UD tags it INTJ)
"""
import collections
import itertools
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "prototype"))
from conllu import raw, read
from engast import Node, parse

TOOK_BACK = {"repair", "repetition", "cutoff"}


def gold_pairs(words, rels):
    by = {w.id: w for w in words}
    cop = {w.head: w for w in words if w.rel == "cop"}
    for w in words:
        if w.rel.split(":")[0] in rels and w.head in by:
            v = cop.get(w.head, by[w.head])
            if v.pos in ("VERB", "AUX"):
                yield v.start, w.start


def our_pairs(doc, role_names):
    for c in doc.find("Clause"):
        pred = c.child("predicate")
        if pred is None:
            continue
        verb = doc.all_tokens[pred.attrs["head_token"]].start
        for n in c.children:
            if isinstance(n, Node) and n.role in role_names and n.type == "NounPhrase":
                inner = n
                while inner.attrs.get("coordination"):
                    inner = inner.children[0]
                yield verb, {t.start for t in inner.children if not isinstance(t, Node)}


def main(name, show=None):
    score = collections.defaultdict(lambda: [0, 0, 0])      # hit, ours, gold
    conf, examples = collections.Counter(), collections.defaultdict(collections.Counter)
    ok = aligned = total = sents = clean_ok = preds = 0

    def compare(key, ours, gold, hit, text):
        s = score[key]
        s[0] += hit
        s[1] += len(ours)
        s[2] += len(gold)

    corpus, _, every = name.partition("/")
    items = raw(read(corpus[4:])) if corpus.startswith("raw-") else read(corpus)
    for text, words in itertools.islice(items, 0, None, int(every or 1)):
        doc = parse(text)
        sents += 1
        toks = {(t.start, t.end): t for t in doc.all_tokens}
        word_at = {w.start: w.text for w in words}
        for w in words:
            total += 1
            t = toks.get((w.start, w.end))
            if t is None:
                continue
            aligned += 1
            if t.pos == w.pos:
                ok += 1
            else:
                conf[w.pos, t.pos] += 1
                examples[w.pos, t.pos][f"{t.norm}[{t.rule}]"] += 1
        root = next((w for w in words if w.rel == "root"), None)
        cop = next((w for w in words if root and w.rel == "cop" and w.head == root.id), None)
        root = cop or root
        if root and root.pos in ("VERB", "AUX"):
            preds += 1
            first = next((c for c in doc.find("Clause", "main")), None)
            p = first and first.child("predicate")
            clean_ok += bool(p) and doc.all_tokens[p.attrs["head_token"]].start == root.start
        for key, rels, names in (("subject", {"nsubj"}, {"subject"}), ("object", {"obj"}, {"object"})):
            gold, ours = list(gold_pairs(words, rels)), list(our_pairs(doc, names))
            left, hit = list(gold), 0
            extra = []
            for v, span in ours:
                m = next((g for g in left if g[0] == v and g[1] in span), None)
                if m:
                    left.remove(m)
                    hit += 1
                else:
                    extra.append((v, min(span, default=v)))
            compare(key, ours, gold, hit, text)
            if show == key and (left or extra):
                print("missed", [(word_at.get(a), word_at.get(b)) for a, b in left],
                      " extra", [(text[a:].split()[0], text[b:].split()[0]) for a, b in extra], "|", text[:150])
        kids = collections.defaultdict(list)
        for w in words:
            kids[w.head].append(w)
        gold, stack = set(), [w for w in words if w.rel == "reparandum"]
        while stack:
            w = stack.pop()
            if w.pos != "PUNCT" and w.lemma not in ("uh", "um"):
                gold.add(w.start)
            stack += kids[w.id]
        # UD marks a cut-off word only when a repair follows, so a sentence-final one is not counted
        last = max((t.i for t in doc.all_tokens if t.kind == "word"), default=-1)
        ours = {t.start for t in doc.all_tokens if t.mark and t.mark.kind in TOOK_BACK and t.kind != "punct"
                and not (t.mark.kind == "cutoff" and t.i == last)}
        compare("reparandum", ours, gold, len(ours & gold), text)
        if show == "reparandum" and ours != gold:
            f = lambda xs: [text[a:].split()[0] for a in sorted(xs)]
            print("missed", f(gold - ours), " extra", f(ours - gold), "|", text[:170])
        gold = {w.start for w in words if w.text.lower() == "like" and w.pos == "INTJ"}
        ours = {t.start for t in doc.all_tokens if t.norm == "like" and t.mark and t.mark.kind == "discourse_marker"}
        compare("like", ours, gold, len(ours & gold), text)
        if show == "like" and ours != gold:
            print("missed" if gold - ours else "extra ", "|", text[:170])
    if show == "pos":
        for k, n in conf.most_common(30):
            print(f"{n:5} {k[0]:5} read as {k[1]:5}", ", ".join(f"{w}:{c}" for w, c in examples[k].most_common(8)))
    print(f"{name}: {sents} sentences, {aligned / total:.1%} of tokens split alike")
    print(f"  pos         {ok / aligned:.1%}")
    print(f"  predicate   {clean_ok / preds:.1%}")
    for key in ("subject", "object", "reparandum", "like"):
        hit, ours, gold = score[key]
        if gold:
            p, r = hit / max(ours, 1), hit / gold
            print(f"  {key:11} precision {p:.1%}  recall {r:.1%}  F1 {2 * p * r / max(p + r, 1e-9):.1%}  (n={gold})")


if __name__ == "__main__":
    main(*sys.argv[1:])
