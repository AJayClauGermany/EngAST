"""Word readings: closed class list, dictionary, inflection, then suffix guesses."""
import pathlib
import re

from .lexer import Reading
from .rules import load_rules

DATA = pathlib.Path(__file__).resolve().parents[2] / "data"
CODE = {"N": "NOUN", "V": "VERB", "A": "ADJ", "R": "ADV", "P": "PROPN"}

# Suffix guesses for words in no list, longest first.
SUFFIXES = [
    ("ology", "NOUN"), ("ation", "NOUN"), ("ment", "NOUN"), ("ness", "NOUN"), ("ship", "NOUN"),
    ("able", "ADJ"), ("ible", "ADJ"), ("less", "ADJ"), ("like", "ADJ"), ("ical", "ADJ"),
    ("ward", "ADV"), ("wise", "ADV"), ("ful", "ADJ"), ("ous", "ADJ"), ("ish", "ADJ"),
    ("ive", "ADJ"), ("ity", "NOUN"), ("ism", "NOUN"), ("ist", "NOUN"), ("ion", "NOUN"),
    ("ic", "ADJ"), ("ly", "ADV"), ("al", "ADJ"),
]


def rows(name):
    for line in (DATA / name).read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            yield line.split("\t")


def doubles(stem):
    """stopp -> stop: undo the consonant doubling before -ed, -ing, -er."""
    return len(stem) > 3 and stem[-1] == stem[-2] and stem[-1] not in "aeiouswlfz"


class Lexicon:
    def __init__(self):
        self.sets = {k: frozenset(v.split()) for k, v in rows("sets.tsv")}
        self.closed = {}
        for word, spec in rows("closed.tsv"):
            rs = []
            for r in spec.split():
                tag, _, lemma = r.partition(":")
                pos, _, form = tag.partition(".")
                rs.append(Reading(pos, lemma or word, form or ("sg" if pos == "NOUN" else "")))
            self.closed[word] = rs
        self.open = {}
        for lemma, spec in (*rows("lexicon.tsv"), *rows("modern.tsv")):      # the second file overrides
            self.open[lemma] = [(CODE[c[0]], int(c[2:])) for c in spec.split()]
        self.irregular = {}
        for kind, lemma, forms in rows("irregular.tsv"):
            names = {"V": ("past", "part"), "N": ("pl",), "A": ("cmp", "sup")}[kind]
            for form, alts in zip(names, forms.split()):
                for w in alts.split(","):
                    self.irregular.setdefault(w, []).append(Reading(CODE[kind], lemma, form))
        self.phrasal = {(v, p): int(n) for v, p, n in rows("phrasal.tsv")}
        self.rules = load_rules(DATA / "tagger.rules", self.sets)

    def has(self, lemma, pos):
        return next((n for p, n in self.open.get(lemma, ()) if p == pos), None)

    def inflections(self, w):
        """(count, Reading) for every way w can be an inflected dictionary word."""
        out = []

        def verb(stems, *forms):
            for s in stems:
                n = self.has(s, "VERB")
                if n is not None:
                    out.extend((n, Reading("VERB", s, f)) for f in forms)
                    return

        def noun(stems):
            for s in stems:
                n = self.has(s, "NOUN")
                if n is not None:
                    out.append((n, Reading("NOUN", s, "pl")))
                    return

        if w.endswith("ies") and len(w) > 4:
            verb([w[:-3] + "y", w[:-1]], "pres"); noun([w[:-3] + "y", w[:-1]])
        elif w.endswith("s") and not w.endswith("ss") and len(w) > 2:
            stems = [w[:-1]] + ([w[:-2]] if w.endswith("es") else [])
            verb(stems, "pres"); noun(stems)
        if w.endswith("ied"):
            verb([w[:-3] + "y", w[:-1]], "past", "part")
        elif w.endswith("ed") and len(w) > 3:
            s = w[:-2]
            verb([s[:-1]] * doubles(s) + [w[:-1], s] + [s[:-1]] * s.endswith("ll"), "past", "part")
        if w.endswith("ing") and len(w) > 4:
            s = w[:-3]
            verb([s[:-1]] * doubles(s) + [s, s + "e"] + [s[:-1]] * s.endswith("ll") + ([s[:-1] + "ie"] if s[-1] == "y" else []), "ing")
        for suf, form in (("er", "cmp"), ("est", "sup")):
            if w.endswith(suf) and len(w) > len(suf) + 2:
                s = w[:-len(suf)]
                for c in [s, s + "e"] + [s[:-1]] * doubles(s) + ([s[:-1] + "y"] if s[-1] == "i" else []):
                    if (n := self.has(c, "ADJ")) is not None:
                        out.append((n, Reading("ADJ", c, form)))
                        break
        return out

    def readings(self, tok, first):
        """Candidate readings, best first, plus where they came from."""
        w = tok.norm
        if tok.kind == "punct":
            return [Reading("PUNCT", w)], "punct"
        if tok.kind == "symbol":
            return [Reading("CCONJ" if w == "&" else "SYM", w)], "symbol"
        if tok.kind == "url":
            return [Reading("X", w)], "url"
        if tok.kind == "number":
            if w[-2:] in ("st", "nd", "rd", "th"):
                return [Reading("ADJ", w, "ord"), Reading("NOUN", w, "sg")], "number"
            if w.endswith("s"):
                return [Reading("NOUN", w[:-1], "pl")], "number"
            return [Reading("NUM", w)], "number"
        cap = tok.text[:1].isupper() and w != "i"
        if w in self.closed:
            rs = [Reading(r.pos, r.lemma, r.form) for r in self.closed[w]]
            if w in self.irregular:
                rs += [Reading(r.pos, r.lemma, r.form) for r in self.irregular[w]
                       if all((r.pos, r.form) != (q.pos, q.form) for q in rs)]
            return rs, "closed"
        scored = [(n, Reading(r.pos, r.lemma, r.form)) for r in self.irregular.get(w, ())
                  for n in [(self.has(r.lemma, r.pos) or 0) + (-1 if r.lemma == w else 1)]]   # "run": base form first
        irregular_verbs = {r.lemma for _, r in scored if r.pos == "VERB"}
        for pos, n in self.open.get(w, ()):
            form = {"VERB": "base", "NOUN": "sg"}.get(pos, "")
            scored.append((n, Reading(pos, w, form)))
        scored += [(n, r) for n, r in self.inflections(w) if r.lemma not in irregular_verbs or r.form not in ("past", "part")]
        if scored:
            scored.sort(key=lambda x: -x[0])
            # an -ed/-ing word listed as an adjective is usually the verb form
            rs, seen = [], set()
            for _, r in scored:
                if (r.pos, r.form) not in seen:
                    seen.add((r.pos, r.form))
                    rs.append(r)
            if cap and not first:
                adj = [r for r in rs if r.pos == "ADJ" and w.endswith(("an", "ish", "ese", "i", "ic", "ch"))]
                rs = [Reading("PROPN", tok.text)] + adj
                return rs, "capital"
            return rs, "dictionary"
        if cap:
            return [Reading("PROPN", tok.text)], "capital"
        if "-" in w.strip("-"):
            head = w.rsplit("-", 1)[1]
            if head.endswith(("ed", "en", "free", "like", "based", "time", "level", "term", "class")):
                return [Reading("ADJ", w), Reading("NOUN", w, "sg")], "suffix"
            if all(p in self.sets["numword"] for p in w.split("-")) or re.fullmatch("[0-9]+", w.split("-")[0]):
                return [Reading("NUM", w)], "number"
        for suf, pos in SUFFIXES:
            if w.endswith(suf) and len(w) > len(suf) + 2:
                return [Reading(pos, w, "sg" if pos == "NOUN" else "")], "suffix"
        if w.endswith("ing") and len(w) > 5:
            return [Reading("VERB", w[:-3], "ing"), Reading("NOUN", w, "sg")], "suffix"
        if w.endswith("ed") and len(w) > 4:
            return [Reading("VERB", w[:-2], "past"), Reading("VERB", w[:-2], "part"), Reading("ADJ", w)], "suffix"
        if w.endswith("s") and not w.endswith(("ss", "us", "is")) and len(w) > 3:
            return [Reading("NOUN", w[:-1], "pl"), Reading("VERB", w[:-1], "pres")], "suffix"
        return [Reading("NOUN", w, "sg")], "default"

    def tag(self, sent):
        """Assign readings, then run the rules until nothing changes."""
        words = [t for t in sent if t.kind == "word"]
        shouting = len(words) > 1 and sum(t.text[:1].isupper() for t in words) > 0.7 * len(words)
        first = True
        for t in sent:
            t.readings, t.rule = self.readings(t, first or shouting)
            t.known = t.rule not in ("suffix", "default")
            if t.kind in ("word", "number", "url") or t.text in ":":
                first = t.text == ":"
        changed = True
        while changed:
            changed = False
            for rule in self.rules:
                for i in range(len(sent)):
                    changed |= rule.apply(sent, i)
