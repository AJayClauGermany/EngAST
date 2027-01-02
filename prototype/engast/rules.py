"""Interpreter for data/tagger.rules. See the header of that file for the syntax."""
import re
from dataclasses import dataclass


REACH = 50          # how far a "*" condition looks, in words


@dataclass(frozen=True)
class Term:
    kind: str       # pos, word, lemma, set, bos, eos, cap, and
    value: object


@dataclass(frozen=True)
class Test:
    terms: tuple
    negated: bool

    def reading(self, tok, r):
        """Does this one reading of the token satisfy any alternative?"""
        for t in self.terms:
            if t.kind == "and":
                if all(x.reading(tok, r) for x in t.value):
                    return True
            elif t.kind == "pos":
                if r.pos == t.value[0] and t.value[1] in (None, r.form):
                    return True
            elif t.kind == "word":
                if tok.norm == t.value:
                    return True
            elif t.kind == "set":
                if tok.norm in t.value or r.lemma in t.value:
                    return True
            elif t.kind == "lemma":
                if r.lemma == t.value:
                    return True
            elif t.kind == "cap" and tok.text[:1].isupper():
                return True
        return False

    def edge(self, kind):
        return any(t.kind == kind for t in self.terms) != self.negated

    def match(self, tok, mode=""):
        rs = tok.readings
        if mode == "?":
            hit = any(self.reading(tok, r) for r in rs)
        elif mode == "C":
            hit = all(self.reading(tok, r) for r in rs)
        else:
            hit = self.reading(tok, rs[0])
        return hit != self.negated


@dataclass(frozen=True)
class Condition:
    offset: int
    mode: str
    scan: bool
    test: Test
    barrier: Test = None

    def holds(self, toks, i):
        j = i + self.offset
        if not self.scan:
            return self._at(toks, j)
        step = 1 if self.offset > 0 else -1
        while 0 <= j < len(toks):
            if abs(j - i) > REACH:
                return False
            if self.test.match(toks[j], self.mode):
                return True
            if self.barrier and self.barrier.match(toks[j]):
                return False
            j += step
        return self._at(toks, j)

    def _at(self, toks, j):
        if j < 0:
            return self.test.edge("bos")
        if j >= len(toks):
            return self.test.edge("eos")
        return self.test.match(toks[j], self.mode)


@dataclass(frozen=True)
class Rule:
    id: str
    op: str
    target: Test
    conditions: tuple

    def apply(self, toks, i):
        tok = toks[i]
        if len(tok.readings) < 2:
            return False
        hit = [self.target.reading(tok, r) for r in tok.readings]
        if all(hit) or not any(hit):
            return False
        if not all(c.holds(toks, i) for c in self.conditions):
            return False
        keep = self.op == "SELECT"
        tok.readings = [r for r, h in zip(tok.readings, hit) if h == keep]
        tok.rule = self.id
        return True


def parse_test(src, sets):
    negated = src.startswith("!")
    terms = []
    for part in src.lstrip("!").split("|"):
        if "&" in part.strip('"'):
            terms.append(Term("and", tuple(parse_test(p, sets) for p in part.split("&"))))
        elif part[0] == '"':
            terms.append(Term("word", part.strip('"')))
        elif part[0] == "<":
            terms.append(Term("lemma", part.strip("<>")))
        elif part[0] == "$":
            terms.append(Term("set", sets[part[1:]]))
        elif part in ("BOS", "EOS", "CAP"):
            terms.append(Term(part.lower(), None))
        else:
            pos, _, form = part.partition(".")
            terms.append(Term("pos", (pos, form or None)))
    return Test(tuple(terms), negated)


_RULE = re.compile(r"([\w-]+):\s+(SELECT|REMOVE)\s+(\S+)(?:\s+IF\s+(.*))?$")
_COND = re.compile(r"\((-?\d+)([?C]?)(\*?)\s+(\S+?)(?:\s+BARRIER\s+(\S+?))?\)")


def load_rules(path, sets):
    rules = []
    for n, line in enumerate(path.read_text().splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        m = _RULE.match(line)
        if not m:
            raise ValueError(f"{path.name}:{n}: cannot read rule: {line}")
        conds = m[4] or ""
        if _COND.sub("", conds).strip():
            raise ValueError(f"{path.name}:{n}: cannot read conditions: {conds}")
        rules.append(Rule(m[1], m[2], parse_test(m[3], sets), tuple(
            Condition(int(o), mode, bool(star), parse_test(t, sets), parse_test(b, sets) if b else None)
            for o, mode, star, t, b in _COND.findall(conds))))
    ids = [r.id for r in rules]
    dupes = {i for i in ids if ids.count(i) > 1}
    if dupes:
        raise ValueError(f"{path.name}: duplicate rule ids {sorted(dupes)}")
    return rules
