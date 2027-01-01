"""Lossless tokenizer. Every non-space character lands in exactly one token."""
import re
from dataclasses import dataclass, field


@dataclass
class Reading:
    pos: str
    lemma: str
    form: str = ""


@dataclass
class Token:
    i: int
    text: str
    start: int
    end: int
    kind: str                       # word, number, punct, symbol, url
    norm: str = ""
    readings: list = field(default_factory=list)
    rule: str = ""                  # what decided the word class
    known: bool = True              # False if the class was guessed
    mark: object = None             # the Mark covering this token, if any
    sym: str = ""                   # chunk symbol, parser-internal

    @property
    def pos(self): return self.readings[0].pos
    @property
    def lemma(self): return self.readings[0].lemma
    @property
    def form(self): return self.readings[0].form
    @property
    def features(self): return FEATURES.get(self.form, {})      # the form, in the words the tree uses


FEATURES = {
    "sg": {"number": "singular"}, "pl": {"number": "plural"},
    "base": {"form": "base"}, "pres": {"form": "finite", "tense": "present"}, "past": {"form": "finite", "tense": "past"},
    "part": {"form": "participle"}, "ing": {"form": "gerund"}, "modal": {"form": "modal"},
    "cmp": {"degree": "comparative"}, "sup": {"degree": "superlative"}, "ord": {"degree": "ordinal"},
}


_TOKEN = re.compile(r"""
    (?P<url>(?:https?://|www\.)[^\s<>"]*[^\s<>".,;:!?)\]'] | [\w.+-]+@[\w-]+(?:\.[\w-]+)+)
  | (?P<number>[$£€]?[0-9]+(?:[.,:/][0-9]+)*(?:%|st\b|nd\b|rd\b|th\b|s\b|[ap]m\b|k\b)?)
  | (?P<abbr>(?-i:(?:[A-Za-z]\.){2,}|[A-Za-z]\.[A-Za-z]\b))
  | (?P<word>[^\W_]+(?:[-'’_][^\W_]+)*(?:-(?=[\s,.—–]|$))?)
  | (?P<clitic>['’](?:s|m|re|ve|ll|d|em|cause|til)\b)
  | (?P<punct>\.{2,}|-{2,}|[!?]+|[^\w\s])
  | (?P<symbol>_+|\S)
""", re.X | re.I)

_SPLIT = re.compile(r"(?i)^(.+?)(n['’]t|['’](?:s|m|re|ve|ll|d))$")
_FUSED = {"cannot": 3, "gonna": 3, "wanna": 3, "gotta": 3, "dunno": 2}
_SYMBOLS = set("$%&*+=#@<>/\\^~|§£€")


def tokenize(text, abbrev=()):
    out = []

    def add(s, e, kind):
        t = text[s:e]
        out.append(Token(len(out), t, s, e, kind, t.lower().replace("’", "'")))

    pos = 0
    while m := _TOKEN.search(text, pos):
        kind, s, e = m.lastgroup, m.start(), m.end()
        pos = e
        if kind in ("word", "abbr"):
            # "Dr." and "e.g." keep their full stop
            if kind == "word" and text[e:e + 1] == "." and text[s:e + 1].lower() in abbrev \
                    and not (text[s:e].lower() in ("no", "sun", "mar", "jan", "fig", "max", "min", "est", "st", "co", "may")
                             and not re.match(r"\.\s+[0-9A-Z]", text[e:])):
                e = pos = e + 1
            word = text[s:e]
            cuts = []
            if word.lower() in _FUSED:
                cuts = [s + _FUSED[word.lower()]]
            else:
                end = e
                while c := _SPLIT.match(text[s:end]):
                    end = s + c.start(2)
                    cuts.insert(0, end)
                if not cuts and word[-1:] in "sS" and text[e:e + 1] in "'’" and text[e:e + 1] and \
                        re.match(r"['’]\s+\w", text[e:]) and text.count("'", 0, s) % 2 == 0:
                    add(s, e, "word")
                    add(e, e + 1, "word")       # plural possessive: the users' data
                    pos = e + 1
                    continue
            for a, b in zip([s] + cuts, cuts + [e]):
                add(a, b, "word")
        elif kind == "clitic":
            add(s, e, "word")
        elif kind == "punct" and text[s:e] in _SYMBOLS:
            add(s, e, "symbol")
        else:
            add(s, e, kind)
    return out


_CLOSERS = set("\"')]}”’»")


def sentences(text, toks):
    """Split tokens into sentences at ., !, ? and blank lines or list items."""
    out, cur = [], []
    for k, t in enumerate(toks):
        if cur:
            gap = text[toks[k - 1].end:t.start]
            if re.search(r"\n\s*\n", gap) or ("\n" in gap and (t.text in "-*•#" or
                                              re.match(r"[0-9]+[.)]\s", text[t.start:t.start + 5]))):
                out.append(cur)
                cur = []
            elif "\n" in gap and t.text[:1].isupper():
                # a short line followed by a capital is a line of its own, not wrapped prose
                end = toks[k - 1].end
                if end - (text.rfind("\n", 0, end) + 1) < 60:
                    out.append(cur)
                    cur = []
        cur.append(t)
        if t.kind == "punct" and (t.text in (".", "…") or t.text[0] in "!?" or t.text.startswith("..")):
            n = k + 1
            if n < len(toks) and (toks[n].text in _CLOSERS and toks[n].start == t.end):
                continue
            if n >= len(toks) or "\n" in text[t.end:toks[n].start] or _starts(text, t, toks[n]):
                # the "." of a list number ("1. Open") does not end a sentence
                if not (len(cur) == 2 and cur[0].kind == "number" and t.text == "."):
                    out.append(cur)
                    cur = []
        elif t.text in _CLOSERS and len(cur) > 1 and cur[-2].text[0] in ".!?" and cur[-2].end == t.start:
            if k + 1 >= len(toks) or _starts(text, t, toks[k + 1]):
                out.append(cur)
                cur = []
    if cur:
        out.append(cur)
    return out


def _starts(text, prev, nxt):
    if prev.end == nxt.start:
        return False
    if prev.text.startswith((".", "…")) and len(prev.text) + (prev.text == "…") > 1:
        return nxt.text[:1].isupper()
    return prev.text[0] in "!?" or not nxt.text[:1].islower() or len(nxt.text) > 1
