"""Finds disfluencies and marks them. Nothing is ever deleted here.

Marked tokens are to the grammar what comments are to a compiler: still in the
source, invisible to the parser. Terms follow Shriberg (1994): the speaker says a
*reparandum*, maybe an *editing term*, then the *repair* that replaces it.
"""
from dataclasses import dataclass, field

from .lexicon import rows

SOFT = {",", "-", "–", "—", "--", "...", "…", ".."}


@dataclass
class Mark:
    kind: str           # filled_pause cutoff repetition repair editing_term retraction discourse_marker hedge
    tokens: list        # token indices, including punctuation that only set it off
    rule: str
    certain: bool = True
    repair: list = field(default_factory=list)      # token indices of what replaced it

    @property
    def trivia(self):
        return self.kind != "hedge"


class Speech:
    def __init__(self, sets):
        self.sets = sets
        self.phrases = {}
        for kind, phrase, *strength in rows("disfluency.tsv"):
            self.phrases.setdefault(kind, {})[tuple(phrase.split())] = (strength or [""])[0]

    # -- helpers
    def _live(self, toks):
        """Unmarked words, without soft punctuation."""
        return [t for t in toks if not (t.mark and t.mark.trivia) and t.text not in SOFT]

    def _mark(self, toks, kind, group, rule, certain=True, repair=()):
        """Mark group (a token list) plus the soft punctuation that sets it off."""
        at = {t.i: n for n, t in enumerate(toks)}
        lo, hi = at[group[0].i], at[group[-1].i]
        idx = [t for t in toks[lo:hi + 1] if not (t.mark and t.mark.trivia)]

        def outward(n, step):
            n += step
            while 0 <= n < len(toks) and toks[n].mark and toks[n].mark.trivia:
                n += step
            return n if 0 <= n < len(toks) else None

        left, right = outward(lo, -1), outward(hi, 1)
        ltxt = toks[left].text if left is not None else None
        rtxt = toks[right].text if right is not None else None
        ends = rtxt is None or rtxt[0] in ".!?;:"
        if rtxt in SOFT and (kind in ("repetition", "repair", "cutoff", "editing_term") or ltxt is None
                             or ltxt in SOFT or not toks[left].kind == "word"):
            idx.append(toks[right])
        # "if the alarm rings, uh, close it": that first comma ends the condition, so it stays
        said = [t.norm for t in self._live(toks[:lo])]
        opener = max((n for n, w in enumerate(said) if w in self.sets["opener"]), default=None)
        closes = ltxt == "," and opener is not None and len(said) - opener > 2 and \
            not any(t.text == "," for t in toks[next(n for n, t in enumerate(toks) if t.norm == said[opener]):left])
        if ltxt in SOFT and (ends or (rtxt in SOFT and not closes and kind in ("filled_pause", "discourse_marker"))
                             or kind == "editing_term"):
            idx.insert(0, toks[left])
        m = Mark(kind, [t.i for t in idx], rule, certain, [t.i for t in repair])
        for t in idx:
            t.mark = m
        return m

    def _phrases(self, live, kind):
        """Longest-first, non-overlapping phrase hits: (start, end, strength)."""
        table, n = self.phrases[kind], 0
        longest = max(map(len, table))
        while n < len(live):
            for size in range(longest, 0, -1):
                key = tuple(t.norm for t in live[n:n + size])
                if len(key) == size and key in table:
                    yield n, n + size, table[key]
                    n += size - 1
                    break
            n += 1

    # -- passes that need no grammar
    def lexical(self, toks):
        marks = []
        for t in toks:
            if (t.norm,) in self.phrases["filled_pause"]:
                marks.append(self._mark(toks, "filled_pause", [t], "filled-pause"))
        for n, t in enumerate(toks):
            nxt = toks[n + 1].norm if n + 1 < len(toks) else ""
            if t.kind == "word" and t.text[-1] == "-" and nxt not in ("and", "or", "to"):
                marks.append(self._mark(toks, "cutoff", [t], "cut-off-word"))
        return marks + self._repetitions(toks)

    def _repetitions(self, toks):
        marks, again = [], True
        while again:
            again = False
            live = self._live(toks)
            words = [t.norm for t in live]
            for n in range(len(live)):
                for size in range(6, 0, -1):
                    unit = words[n:n + size]
                    if len(unit) < size or unit != words[n + size:n + 2 * size]:
                        continue
                    group = live[n:n + size]
                    if size > 1 and all((w,) in self.phrases["double"] for w in unit):
                        continue            # "no no no no"
                    if any(t.kind != "word" for t in group) or unit[-1] in ("and", "by", "after", "to") and size > 1:
                        continue
                    if size == 1 and ((unit[0],) in self.phrases["double"] or unit[0] in self.sets["numword"]):
                        continue
                    # "a long, long road", "early early": open-class doubles may be emphasis
                    closed = size > 1 or group[0].readings[0].pos not in ("ADJ", "ADV", "INTJ", "PROPN", "NUM")
                    at = {t.i: k for k, t in enumerate(toks)}
                    gap = toks[at[live[n + size - 1].i] + 1:at[live[n + size].i]]
                    apart = bool(gap)
                    comma = any(g.text == "," for g in gap)     # could be a list or for effect
                    if not closed or size == 1 and apart and group[0].readings[0].pos in ("NOUN", "VERB"):
                        continue
                    marks.append(self._mark(toks, "repetition", group, f"repeat-{size}",
                                            not comma, repair=live[n + size:n + 2 * size]))
                    again = True
                    break
                if again:
                    break
        return marks

    # -- passes that look at word classes
    def grammatical(self, toks, previous):
        marks = self._retractions(toks, previous)
        marks += self._explicit_repairs(toks)
        marks += self._restarts(toks)
        marks += self._markers(toks)
        for a, b, _ in self._phrases(self._live(toks), "hedge"):
            g = self._live(toks)[a:b]
            if len(g) == 1 or g[0].norm == "i" or self._after(toks, g[-1]).pos in ("ADJ", "VERB", "ADV"):
                m = Mark("hedge", [t.i for t in g], "hedge", False)
                for t in g:
                    t.mark = m
                marks.append(m)
        return marks

    def _after(self, toks, tok):
        live = self._live(toks)
        n = next((k for k, t in enumerate(live) if t.i > tok.i), None)
        return live[n] if n is not None else toks[-1]

    def _retractions(self, toks, previous):
        marks = []
        live = self._live(toks)
        for a, b, _ in self._phrases(live, "retraction"):
            nxt = live[b] if b < len(live) else None
            if nxt and nxt.pos in ("NOUN", "PROPN", "ADJ"):
                continue                    # "scratch that surface"
            target = live[:a] or self._live(previous)
            if all(t.kind == "punct" for t in target):
                target = []
            where = toks if live[:a] else previous
            if target:
                marks.append(self._mark(where, "repair", target, "retracted", repair=live[b:]))
            marks.append(self._mark(toks, "retraction", live[a:b] + [t for t in live[b:b + 1] if t.text in ".!"], "retraction"))
            live = self._live(toks)
        return marks

    def _kind(self, t):
        """What a token can be swapped for, in a like-for-like correction."""
        for s in ("weekday", "month"):
            if t.norm in self.sets[s]:
                return s
        if t.kind == "number" or t.pos == "NUM":
            return "NUM"
        return "NOUN" if t.pos == "PROPN" else t.pos

    def _explicit_repairs(self, toks):
        marks = []
        live = self._live(toks)
        for a, b, strength in list(self._phrases(live, "editing_term")):
            if a == 0 or b >= len(live):
                continue
            if live[a].norm == "make" and (live[a - 1].kind == "word" and live[a - 1].i == live[a].i - 1
                                           and live[a - 1].norm in self.sets["modal"] | {"to", "n't", "not"}):
                continue                    # "to make that a square"
            before, after = live[:a], live[b:]
            cut = max((k + 1 for k, t in enumerate(before) if t.kind == "punct" and t.text[0] in ".!?;:"), default=0)
            before = before[cut:]
            first = after[0]
            at = {t.i: n for n, t in enumerate(toks)}
            flagged = toks[at[live[a].i] - 1].text in SOFT or toks[at[live[a].i] - 1].mark is not None
            reach = 8 if strength == "strong" else 5 if flagged else 1
            start = None
            window = before[-reach:]
            for t in reversed(window):
                if t.norm == first.norm and (strength == "strong" or flagged):
                    start = t
                    break
            if start is not None and strength == "weak" and first.pos not in ("ADP", "DET", "NUM"):
                start = None                # "it's hard, I mean it's ..." goes on, it does not correct
            swappable = ("NOUN", "PROPN", "NUM", "ADJ") + (("VERB", "ADP") if strength == "strong" else ())
            if start is None and first.pos in swappable:
                near = window if strength == "strong" else window[-1:]
                start = next((t for t in reversed(near) if self._kind(t) == self._kind(first)), None)
            if start is None and first.pos in ("DET", "PRON") and strength == "strong":
                start = next((t for t in reversed(window) if t.pos in ("DET", "PRON")), None)
                if start and start.pos == "PRON" and first.pos == "DET" and start.norm in self.sets["subjpron"]:
                    start = None
            if live[a].norm in ("no", "wait", "actually") and b - a == 1 and not flagged and \
                    self._kind(first) not in ("NUM", "weekday", "month"):
                start = None
            if start is None and strength != "strong":
                continue
            if start is not None:
                group = [t for t in before if t.i >= start.i]
                marks.append(self._mark(toks, "repair", group, "explicit-correction", strength == "strong",
                                        repair=after[:len(group)]))
            m = self._mark(toks, "editing_term", live[a:b], "editing-term", strength == "strong")
            marks.append(m)
            # "John, I mean Mary, by Friday": the comma that closes the aside goes too
            n = at[first.i] + 1
            if flagged and n + 1 < len(toks) and toks[n].text == "," and toks[n].mark is None and \
                    toks[n + 1].pos in ("ADP", "VERB", "AUX", "SCONJ"):
                toks[n].mark = m
                m.tokens.append(toks[n].i)
        return marks

    def _restarts(self, toks):
        """Corrections with no announcement: "the a dog", "to the — to a store"."""
        marks, live = [], self._live(toks)
        at = {t.i: n for n, t in enumerate(toks)}
        for n in range(len(live) - 1):
            x, y = live[n], live[n + 1]
            if (x.mark and x.mark.trivia) or (y.mark and y.mark.trivia):
                continue
            gap = toks[at[x.i] + 1:at[y.i]]
            # two articles, or article + possessive, can never stand side by side
            left = self.sets["art"] | self.sets["poss"]
            if x.norm in left and y.norm in left and x.norm != "her" and y.pos in ("DET", "PRON"):
                marks.append(self._mark(toks, "repair", [x], "article-clash", repair=[y]))
                continue
            if x.norm in self.sets["subjpron"] and y.norm in self.sets["subjpron"] and not any(g.text == "," for g in gap):
                marks.append(self._mark(toks, "repair", [x], "subject-clash", False, repair=[y]))
                continue
            dashed = any(g.text in SOFT - {","} for g in gap) and \
                not any(g.mark and g.mark.kind in ("repetition", "repair") for g in gap)
            if dashed and self._abandoned(live, n):
                start = self._segment(live, n)
                marks.append(self._mark(toks, "repair", live[start:n + 1], "abandoned-start", False, repair=[y]))
                continue
            if dashed and y.kind == "word":
                # the restart picks up again from a word just said
                for back in range(1, 5):
                    k = n + 1 - back
                    if k < 0 or live[k].kind == "punct":
                        break
                    if live[k].mark and live[k].mark.trivia:
                        break
                    same = live[k].norm == y.norm
                    swap = back <= 2 and k == 0 and live[k].norm in self.sets["subjpron"] | {"it", "you", "this", "that"} \
                        and y.norm in self.sets["subjpron"] | {"it", "you", "this", "that"}
                    if (same and live[k].pos not in ("NOUN", "ADJ", "PROPN")) or swap:
                        marks.append(self._mark(toks, "repair", live[k:n + 1], "restart", False,
                                                repair=live[n + 1:n + 1 + back]))
                        break
        return marks

    def _segment(self, live, n):
        """Start of the stretch ending at n: back to punctuation or an earlier mark."""
        while n > 0 and live[n - 1].kind != "punct" and live[n].i - live[n - 1].i == 1:
            n -= 1
        return n

    def _abandoned(self, live, n):
        """"It was -- he wrestled": a few words that stop where no clause can stop."""
        start = self._segment(live, n)
        group = live[start:n + 1]
        return len(group) <= 5 and group[-1].norm != "there" and \
            (group[-1].pos in ("AUX", "DET", "ADP", "CCONJ", "SCONJ") or group[-1].norm in ("to", "na", "not")
             or group[-1].norm in self.sets["subjpron"]) and \
            (len(group) == 1 or any(t.pos == "PRON" for t in group[:2])) and live[n + 1].pos != "PUNCT"

    def _markers(self, toks):
        marks, live = [], self._live(toks)
        at = {t.i: n for n, t in enumerate(toks)}

        def edge(t, step):
            """Is the neighbour punctuation, a mark or the sentence boundary?"""
            n = at[t.i] + step
            return not 0 <= n < len(toks) or toks[n].kind == "punct" or bool(toks[n].mark and toks[n].mark.trivia)

        for a, b, strength in list(self._phrases(live, "discourse_marker")):
            g = live[a:b]
            prev = live[a - 1] if a else None
            nxt = live[b] if b < len(live) else None
            le, re_ = edge(g[0], -1), edge(g[-1], 1)
            rule = None
            if strength == "initial":
                if prev is None and nxt and (re_ or (g[0].norm == "well" and nxt.pos in ("PRON", "DET", "INTJ"))
                                             or len(g) > 1):
                    rule = "opening-marker"
            elif g[0].norm == "like":
                if le and re_ and prev is not None:
                    rule = "like-set-off"
                elif nxt and prev and prev.pos == "DET" and prev.norm != "that":
                    rule = "like-inside-np"
                elif nxt and prev and not re_ and prev.norm in self.sets["be"] and nxt.norm != "this" and (
                        nxt.pos == "ADV" or nxt.norm == "so" or nxt.pos == "VERB" and nxt.form == "part"):
                    rule = "like-after-be"
                elif nxt and prev and not le and prev.pos == "ADP" and prev.norm not in self.sets["tightparticle"]:
                    rule = "like-after-preposition"
                elif nxt and prev and not le and nxt.pos == "VERB" and (prev.pos == "AUX" and prev.form == "modal"
                                                                        or prev.norm in ("na", "to")) and nxt.form == "base":
                    rule = "like-before-verb"
                elif nxt and prev and not re_ and (nxt.pos == "NUM" and prev.pos in ("VERB", "ADV", "AUX")
                                                   or nxt.pos == "ADV" and nxt.norm in self.sets["degree"]):
                    rule = "like-before-degree"
                elif le and prev is not None and nxt and nxt.pos in ("ADP", "SCONJ"):
                    rule = "like-set-off"
                elif nxt and prev and prev.pos == "ADJ" and nxt.pos == "NOUN" and a > 1 and live[a - 2].pos in ("DET", "ADV"):
                    rule = "like-inside-np"
                elif re_ and nxt and prev and prev.pos in ("ADV", "CCONJ", "SCONJ"):
                    rule = "like-set-off"
            elif le and re_ and nxt is not None and not (nxt.norm == "?" and prev is None):
                rule = "set-off-by-punctuation"
            elif le and re_ and prev is not None:
                rule = "set-off-by-punctuation"
            elif prev and prev.pos in ("AUX", "DET", "ADP") and prev.norm not in self.sets["do"] | self.sets["modal"] \
                    and nxt and nxt.norm not in self.sets["wh"]:
                rule = "interrupts-phrase"
            elif g[0].norm == "i" and nxt and not re_ and nxt.norm in self.sets["subjpron"] and le:
                rule = "i-mean-clause"
            elif prev and prev.pos in ("CCONJ", "ADV") and nxt and nxt.norm in self.sets["subjpron"]:
                rule = "before-subject"
            if rule:
                marks.append(self._mark(toks, "discourse_marker", g, rule, False))
        return marks
