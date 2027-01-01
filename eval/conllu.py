"""Minimal CoNLL-U reader, with character offsets into the sentence text."""
import pathlib

CACHE = pathlib.Path(__file__).resolve().parent / ".cache"


class Word:
    def __init__(self, f, start, end):
        self.id, self.text, self.lemma, self.pos, self.xpos = int(f[0]), f[1], f[2], f[3], f[4]
        self.head, self.rel = int(f[6]), f[7]
        self.start, self.end = start, end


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
