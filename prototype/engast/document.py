"""Public entry point: parse(text) -> Document."""
import functools
import itertools

from .lexer import sentences, tokenize
from .lexicon import Lexicon
from .parser import Parser
from .speech import SOFT, Speech
from .split import Splitter
from .tree import Node, details

LONGEST = 400       # tokens in one sentence
STRETCH = 2000      # tokens without a sentence end that the speech rules look at together
DEEPEST = 30        # nodes inside each other; many JSON readers stop at 64 levels, and a node takes two
FORMAT = 1          # of to_dict(); docs/format.md says what may change without raising it
# what clean() removes by default; hedges carry meaning, so they stay
DROP = frozenset({"filled_pause", "cutoff", "repetition", "repair", "editing_term", "retraction", "discourse_marker"})


@functools.lru_cache(maxsize=1)
def _engine():
    lx = Lexicon()
    return lx, Speech(lx), Splitter(lx), Parser(lx)


class Document(Node):
    def __init__(self, text, toks, sents, marks):
        super().__init__("Document", children=sents)
        self.text, self.all_tokens, self.marks = text, toks, marks

    def source(self, node):
        """Exact source text under a node, disfluencies included."""
        return self.text[node.start:node.end]

    def clean(self, drop=DROP, certain_only=False):
        """The text without the chosen kinds of mark. Spacing and capitals are repaired."""
        out, prev = [], None
        gone = lambda t: t.mark and t.mark.kind in drop and (t.mark.certain or not certain_only)
        for s in self._sentence_tokens:
            kept = [t for t in s if not gone(t)]
            if not any(t.kind != "punct" for t in kept):
                continue
            started = False
            for t in kept:
                if prev is None:
                    gap = ""
                else:
                    gap = self.text[prev.end:t.start] if prev.i + 1 == t.i else self._gap(prev, t)
                if not started and t.kind == "punct" and t.text in SOFT | {";", ":"}:
                    continue
                text = t.text
                if not started and t.i != s[0].i and t.kind == "word":
                    lead = next(x for x in s if x.kind == "word")
                    if lead.text[:1].isupper():
                        text = text[:1].upper() + text[1:]
                started = started or t.kind != "punct"
                out.append(gap + text)
                prev = t
        return "".join(out)

    def _gap(self, a, b):
        between = self.text[a.end:b.start]
        if b.kind == "punct" and b.text[0] in ".,;:!?)":
            return ""
        if "\n" in between:
            return "\n\n" if "\n\n" in between else "\n"
        glued = self.text[b.start - 1:b.start] not in (" ", "\n", "\t") and b.norm[:1] in ("'", "n") and "'" in b.norm
        return "" if glued else " "

    def issues(self):
        """Where the tree should not be trusted blindly: (code, start, end, message)."""
        out = []
        for s in self.children:
            if "split_rule" in s.attrs:
                out.append(("run_on", s.start, s.end, "no punctuation before this sentence; split by rule"))
            for n in s.walk():
                if n.type == "Clause" and n.role == "main":
                    if n.attrs["mood"] == "fragment":
                        out.append(("fragment", n.start, n.end, "no predicate found"))
                    if n.attrs.get("run_on"):
                        out.append(("run_on", n.start, n.end, "two clauses with nothing joining them"))
                if n.type == "Clause":
                    for a, b in zip(n.children, n.children[1:]):
                        if isinstance(a, Node) and isinstance(b, Node) and a.type == "NounPhrase" and \
                                a.role in ("object", "complement") and b.type == "PrepPhrase":
                            out.append(("attachment", b.start, b.end,
                                        f'"{b.words()}" may describe the verb or "{a.words()}"; attached to the verb'))
                if n.role == "loose":
                    out.append(("loose", n.start, n.end, f'"{n.words()}" fits no rule here'))
                for t in n.children:
                    if not isinstance(t, Node) and n.roles.get(t.i) == "loose":
                        out.append(("loose", t.start, t.end, f'"{t.text}" fits no rule here'))
                    elif not isinstance(t, Node) and not t.known:
                        out.append(("guessed_word", t.start, t.end, f'"{t.text}" is not in the dictionary, read as {t.pos}'))
        return sorted(set(out), key=lambda x: (x[1], x[0], x[2], x[3]))

    def to_dict(self, offset_unit="codepoint"):
        """Plain JSON data, as described in docs/format.md. Offsets count code points, as Python
        does; ask for "utf16" when the reader is JavaScript or Java, "utf8" for Rust, Go or C."""
        at = lambda n: n
        if offset_unit != "codepoint":
            width = {"utf8": lambda c: len(c.encode("utf-8", "surrogatepass")), "utf16": lambda c: 1 + (ord(c) > 0xFFFF)}[offset_unit]
            at = list(itertools.accumulate(map(width, self.text), initial=0)).__getitem__
        return {
            "type": "Document", "format": FORMAT, "offset_unit": offset_unit, "span": [0, at(len(self.text))],
            "children": [s.to_dict(at) for s in self.children],
            "tokens": [details(t, at) for t in self.all_tokens],
            "marks": [dict(kind=m.kind, tokens=m.tokens, **({"replaced_by": m.replaced_by} if m.replaced_by else {}),
                           certain=m.certain, rule=m.rule) for m in self.marks],
            "issues": [dict(code=c, span=[at(a), at(b)], message=msg) for c, a, b, msg in self.issues()],
        }


def _unpunctuated(toks):
    return not any(t.kind == "punct" and t.text in {".", "!", "?", ",", ";", ":"} for t in toks)


def _bounded(toks, rule, most):
    """Cut a stretch of over `most` tokens, so that time and nesting stay within limits."""
    while len(toks) > most:
        at = next((n for n in range(most, most // 2, -1) if toks[n - 1].text in (",", ";", ":")), most)
        yield toks[:at], rule
        toks, rule = toks[at:], "too-long"
    yield toks, rule


def parse(text, speech=True):
    """Parse any English text. Never fails: what is not understood is kept and flagged.

    speech=False turns off disfluency marking, for edited prose.
    """
    lx, sp, cut, ps = _engine()
    toks = tokenize(text, lx.sets["abbrev"])
    sents, marks = [x for s in sentences(text, toks) for x in _bounded(s, "", STRETCH)], []
    fluent = lambda s: [t for t in s if not (t.mark and t.mark.trivia)]
    previous = []
    for s, _ in sents:
        lx.tag(s)
        if speech:
            marks += sp.lexical(s)
            lx.tag(fluent(s))
            marks += sp.grammatical(s, previous)
            lx.tag(fluent(s))
        previous = s
    pieces = []
    for s, rule in sents:
        parts = cut.split(s) if speech and _unpunctuated(s) else [(s, "")]
        parts[0] = (parts[0][0], rule)
        pieces += [x for part in parts for x in _bounded(*part, LONGEST)]
    nodes = []
    for s, rule in pieces:
        todo = [(fluent(s), rule)]
        while todo:
            f, rule = todo.pop(0)
            if all(t.kind == "punct" for t in f):
                continue
            if len(f) < len(s) or rule or len(pieces) > len(sents):
                lx.tag(f)
            node = ps.sentence(f)
            if node.depth() > DEEPEST:
                todo[:0] = _bounded(f, rule, (len(f) + 1) // 2)
                continue
            nodes.append(node)
            if rule:
                node.attrs["split_rule"] = rule
    doc = Document(text, toks, nodes, sorted(marks, key=lambda m: m.tokens))
    doc._sentence_tokens = [s for s, _ in pieces]
    return doc
