"""Build data/lexicon.tsv and data/phrasal.tsv from WordNet 3.0.

Only dictionary facts are kept: which word classes a lemma can have, and how
often WordNet's own SemCor counts saw each. No treebank data is used here, so
the evaluation corpora stay unseen. Run eval/fetch.sh first.
"""
import collections, pathlib, re

ROOT = pathlib.Path(__file__).resolve().parent.parent
WN = ROOT / "eval/.cache/wn/dict"
CODE = {"1": "N", "2": "V", "3": "A", "4": "R", "5": "A"}
PARTICLES = set("up down out off on in over away back around along apart through by about".split())

counts = collections.defaultdict(collections.Counter)
phrasal = collections.Counter()
for line in open(WN / "index.sense", encoding="ascii"):
    key, _, _, n = line.split()
    lemma, rest = key.split("%")
    code = CODE[rest[0]]
    counts[lemma][code] += int(n)
    if code == "V" and lemma.count("_") == 1:
        verb, particle = lemma.split("_")
        if particle in PARTICLES:
            phrasal[verb, particle] += int(n)

# A lemma WordNet only ever writes with a capital is a name (mexico, tuesday).
cased = collections.defaultdict(set)
for line in open(WN / "data.noun", encoding="ascii"):
    if line.startswith(" "):
        continue
    f = line.split()
    for k in range(int(f[3], 16)):
        w = f[4 + 2 * k]
        cased[w.lower()].add(w[0].isupper())

rows = []
for lemma, c in sorted(counts.items()):
    if not re.fullmatch(r"[a-z]+(-[a-z]+)*", lemma) or len(lemma) < 2:
        continue
    c = dict(c)
    if cased.get(lemma) == {True}:
        n = c.pop("N", 0)
        if len(lemma) > 3 and (c or n):
            c["P"] = n
        elif not c:
            continue
    # Nouns are the fallback class, so rare noun-only lemmas add nothing.
    if set(c) == {"N"} and c["N"] == 0:
        continue
    order = sorted(c.items(), key=lambda kv: (-kv[1], "NVARP".index(kv[0])))
    rows.append(lemma + "\t" + " ".join(f"{k}:{v}" for k, v in order))

(ROOT / "data/lexicon.tsv").write_text(
    "# lemma<TAB>class:count ...  N noun, V verb, A adjective, R adverb, P proper noun\n"
    "# Derived from WordNet 3.0 by eval/build_lexicon.py. See data/NOTICE.\n"
    + "\n".join(rows) + "\n")
(ROOT / "data/phrasal.tsv").write_text(
    "# verb<TAB>particle<TAB>count   Derived from WordNet 3.0. See data/NOTICE.\n"
    + "\n".join(f"{v}\t{p}\t{n}" for (v, p), n in sorted(phrasal.items())) + "\n")
print(len(rows), "lemmas,", len(phrasal), "phrasal verbs")
