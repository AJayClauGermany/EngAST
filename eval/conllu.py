"""Minimal CoNLL-U reader, with character offsets into the sentence text."""
import pathlib

CACHE = pathlib.Path(__file__).resolve().parent / ".cache"


class Word:
    def __init__(self, f, start, end):
        self.id, self.text, self.lemma, self.pos, self.xpos = int(f[0]), f[1], f[2], f[3], f[4]
        self.head, self.rel = int(f[6]), f[7]
        self.start, self.end = start, end


def raw(items, size=5):
    """Sentences run together, size at a time, with no punctuation or capitals: an unedited transcript."""
    group = []
    for k, (text, words) in enumerate(items):
        group.append((text, words))
        if len(group) == size:
            yield _join(group)
            group = []
    if group:
        yield _join(group)


def _join(group):
    out, words = "", []
    for k, (text, ws) in enumerate(group):
        end = None
        for w in ws:
            if w.pos in ("PUNCT", "SYM"):
                continue
            out += " " if out and w.start != end else ""
            end = w.end
            w.start, w.end = len(out), len(out) + len(w.text)
            out += w.text.lower()
            w.id, w.head = w.id + 1000 * k, w.head + 1000 * k if w.head else 0
            words.append(w)
    return out, words


def read(name):
    text, words, at, mwt = None, [], 0, None
    for line in open(CACHE / f"{name}.conllu", encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("# text = "):
            text = line[9:]
        elif line and line[0] != "#":
            f = line.split("\t")
            if "." in f[0]:
                continue
            if "-" in f[0]:
                continue
            s = text.find(f[1], at)
            if s < 0:
                s = at
            at = s + len(f[1])
            words.append(Word(f, s, at))
        elif not line and words:
            yield text, words
            words, at = [], 0
