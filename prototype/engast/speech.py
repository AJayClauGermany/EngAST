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
    kind: str           # filled_pause cutoff repetition repair abandoned editing_term retraction discourse_marker hedge
    tokens: list        # token indices, including punctuation that only set it off
    rule: str
    certain: bool = True
    repair: list = field(default_factory=list)      # token indices of what replaced it

    @property
    def trivia(self):
        return self.kind != "hedge"


class Speech:
    def __init__(self, lexicon):
        self.sets = sets = lexicon.sets
        self.is_word = lambda w: w in lexicon.closed or w in lexicon.open or w in lexicon.irregular
        self.phrases = {}
        for kind, phrase, *note in rows("disfluency.tsv"):
            self.phrases.setdefault(kind, {})[tuple(phrase.split())] = (note or [""])[0]
        self.fresh = sets["subjpron"]
        self.fresh_if_verb = frozenset(("it", "you", "that", "there", "this"))

    # -- helpers
    def _live(self, toks):
        """Unmarked words, without soft punctuation."""
        return [t for t in toks if not (t.mark and t.mark.trivia) and t.text not in SOFT]

    def _mark(self, toks, kind, group, rule, certain=True, repair=()):
        """Mark group (a token list) plus the soft punctuation that sets it off."""
        base = toks[0].i
        lo, hi = group[0].i - base, group[-1].i - base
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
        if ltxt in SOFT and (ends or kind == "editing_term" or (
                rtxt in SOFT and kind in ("filled_pause", "discourse_marker") and not self._closes(toks, left, lo))):
            idx.insert(0, toks[left])
        m = Mark(kind, [t.i for t in idx], rule, certain, [t.i for t in repair])
        for t in idx:
            t.mark = m
        return m

    def _closes(self, toks, left, lo):
        """"if the alarm rings, uh, close it": that first comma ends the condition, so it stays."""
        if toks[left].text != ",":
            return False
        opener = max((n for n in range(left) if toks[n].norm in self.sets["opener"]), default=None)
        return opener is not None and len(self._live(toks[opener + 1:lo])) > 1 and \
            not any(t.text == "," for t in toks[opener:left])

    def _phrases(self, live, kind):
        """Longest-first, non-overlapping phrase hits: (start, end, note)."""
        table, n = self.phrases[kind], 0
        longest = max(map(len, table))
        words = [t.norm for t in live]
        while n < len(live):
            for size in range(min(longest, len(live) - n), 0, -1):
                note = table.get(tuple(words[n:n + size]))
                if note is not None:
                    yield n, n + size, note
                    n += size - 1
                    break
            n += 1

    def _fresh_subject(self, live, n):
        """Does a new clause start at n: "i ...", "it was ..."?"""
        if n >= len(live):
            return False
        if n + 1 < len(live) and live[n].norm == "i" and len(live[n + 1].norm) == 1 and live[n + 1].norm != "a":
            return False                    # a spelled-out name: "i b m"
        return live[n].norm in self.fresh or live[n].norm in self.fresh_if_verb and n + 1 < len(live) \
            and live[n + 1].pos in (("AUX",) if live[n].norm == "there" else ("AUX", "VERB"))

    # -- passes that need no grammar
    def lexical(self, toks):
        marks = []
        for t in toks:
            if (t.norm,) in self.phrases["filled_pause"]:
                marks.append(self._mark(toks, "filled_pause", [t], "filled-pause"))
        for n, t in enumerate(toks):
            nxt = toks[n + 1].norm if n + 1 < len(toks) else ""
            stem = t.norm.rstrip("-")
            if t.kind == "word" and t.text[-1] == "-" and nxt and nxt not in ("and", "or", "to") and \
                    not (len(stem) > 3 and self.is_word(stem) and nxt != stem):    # "great service- high class"
                marks.append(self._mark(toks, "cutoff", [t], "cut-off-word"))
        return marks

    # -- passes that look at word classes
    def grammatical(self, toks, previous):
        marks = self._corrections(toks, previous)
        marks += self._markers(toks)
        marks += self._repetitions(toks)
        marks += self._restarts(toks)
        marks += self._repetitions(toks)
        live = self._live(toks)
        for a, b, _ in list(self._phrases(live, "hedge")):
            g = live[a:b]
            if len(g) == 1 or g[0].norm == "i" or b < len(live) and live[b].pos in ("ADJ", "VERB", "ADV"):
                m = Mark("hedge", [t.i for t in g], "hedge", False)
                for t in g:
                    t.mark = m
                marks.append(m)
        return marks

    def _repetitions(self, toks):
        """"the the", "i was i was": the first copy goes. Longest repeat first."""
        marks, base = [], toks[0].i if toks else 0
        live = self._live(toks)
        words = [t.norm for t in live]
        n = 0
        while n < len(live):
            for size in range(min(6, (len(live) - n) // 2), 0, -1):
                unit = words[n:n + size]
                if unit != words[n + size:n + 2 * size]:
                    continue
                group = live[n:n + size]
                if any(t.kind != "word" for t in group) or size > 1 and (
                        unit[-1] in ("and", "by", "after") or unit[-1] == "to" and group[0].pos == "NOUN"):
                    continue
                if all((w,) in self.phrases["double"] or w in self.sets["numword"] for w in unit):
                    continue
                gap = toks[group[-1].i - base + 1:live[n + size].i - base]
                comma = any(g.text == "," for g in gap)     # could be a list, or for effect
                open_class = group[0].pos in ("ADJ", "ADV", "INTJ", "PROPN", "NUM", "NOUN", "VERB") and \
                    unit[0] not in self.sets["stutter"]
                if open_class and size == 1 and words[n:n + 3] == unit * 3:
                    continue                                # "cheap cheap cheap"
                last, then = group[-1], live[n + 2 * size] if n + 2 * size < len(live) else None
                if "and" in (unit[0], unit[-1]) and any(w in self.sets["andon"] for w in unit):
                    continue                                # "on and on and on"
                if comma and n and then is not None and then.pos in ("AUX", "VERB") and (
                        live[n - 1].pos in ("VERB", "ADP") and (last.pos in ("NOUN", "PROPN") or unit[-1] in ("it", "you"))
                        or unit[0] == "and" and last.pos in ("NOUN", "PROPN")):
                    continue                                # "if you push it, it will break"
                if size == 1 and open_class and (gap or group[0].pos == "PROPN"):
                    continue
                after = live[n + 2] if n + 2 < len(live) else None
                if unit == ["that"] and not gap and after is not None and after.pos in ("AUX", "VERB") and \
                        n and live[n - 1].pos in ("VERB", "ADJ", "NOUN"):
                    continue                                # "he said that that was fine"
                marks.append(self._mark(toks, "repetition", group, f"repeat-{min(size, 3)}{'+' * (size > 3)}",
                                        not comma and not (size == 1 and open_class),
                                        repair=live[n + size:n + 2 * size]))
                del live[n:n + size], words[n:n + size]
                n = max(-1, n - 6)
                break
            n += 1
        return marks

    # -- corrections the speaker announces
    def _corrections(self, toks, previous):
        """"to Boston, no wait, Denver". Adjacent editing terms and pauses form one cue."""
        marks = []
        done = -1
        while True:
            live = self._live(toks)
            run = next((r for r in self._cues(toks, live) if live[r[0]].i > done), None)
            if run is None:
                return marks
            a, b, strength, retracts = run
            done = live[a].i
            before, after = live[:a], live[b:]
            cut = max((k + 1 for k, t in enumerate(before) if t.kind == "punct" and t.text[0] in ".!?;:"), default=0)
            before = before[cut:]
            if after and after[0].kind == "punct":
                after = []
            start = self._span(before, after, strength) if before and after else None
            weak = a < b and live[a].norm in ("actually", "instead", "rather", "wait", "oops", "whoops")
            if start is not None and strength == 1 and not (
                    after[0].i - (live[b - 1].i if weak else before[-1].i) > (1 if weak else b - a + 1)   # set off
                    or live[a].norm in ("no", "nope", "nah", "neigh")       # "the name no title" has no other reading
                    or self._class(after[0]) in ("NUM", "weekday", "month") or after[0].pos == "PROPN"
                    or after[0].norm in self.sets["wh"]
                    or not weak and any(t.norm == after[0].norm for t in before[start:])):
                start = None
            if start is None and retracts:
                where, group = (toks, before) if before else (previous, self._live(previous))
                if all(t.kind == "punct" for t in group):
                    group = []
                if after and after[0].pos in ("NOUN", "PROPN", "ADJ"):
                    continue                            # "scratch that surface"
                if group:
                    marks.append(self._mark(where, "repair", group, "retracted", repair=after))
                end = [t for t in live[b:b + 1] if t.text in ".!"]
                marks.append(self._mark(toks, "retraction", live[a:b] + end, "retraction"))
                continue
            if start is None:
                continue
            group = before[start:]
            sure = strength >= 2
            marks.append(self._mark(toks, "repair", group, "announced-correction", sure, repair=after[:len(group)]))
            if a == b:
                continue                                # the cue was only a pause, marked already
            m = self._mark(toks, "editing_term", live[a:b], "editing-term", sure)
            marks.append(m)
            # "no the ctenophora rather", and the comma closing "John, I mean Mary, by Friday"
            for n, t in enumerate(after[1:6], 1):
                if t.norm == "rather" and (n + 1 >= len(after) or after[n + 1].norm != "than"):
                    marks.append(self._mark(toks, "editing_term", [t], "editing-term", sure))
                    break
            n = after[0].i - toks[0].i + 1
            if n + 1 < len(toks) and toks[n].text == "," and toks[n].mark is None and \
                    toks[n + 1].pos in ("ADP", "VERB", "AUX", "SCONJ"):
                toks[n].mark = m
                m.tokens.append(toks[n].i)

    def _cues(self, toks, live):
        """Runs of editing terms: (start, end, strength, is a retraction)."""
        base, hits = toks[0].i if toks else 0, list(self._phrases(live, "editing_term"))
        hits = [(a, b, int(s)) for a, b, s in hits if not self._literal_cue(live, a, b)]
        runs = []
        for a, b, s in hits:
            if runs and runs[-1][1] == a:
                runs[-1][1:3] = [b, runs[-1][2] + s]
            else:
                runs.append([a, b, s, False])
            runs[-1][3] |= tuple(t.norm for t in live[a:b]) in self.phrases["retraction"]
        for a, b, s, retracts in runs:
            # a pause or dash beside the cue makes it likelier; a plain comma does not
            edges = [live[a].i - base - 1, live[b - 1].i - base + 1]
            paused = any(0 <= e < len(toks) and (toks[e].text in SOFT - {","} or toks[e].mark is not None) for e in edges)
            unfinished = b < len(live) and live[b].norm in self.sets["wh"] and a and (
                live[a - 1].pos == "AUX" or a == 1 and paused)
            if s or unfinished:             # "where did or when did"
                yield a, b, s + (0.5 if paused else 0), retracts

        # a bare pause is the weakest cue: only a restarted question counts
        for n in range(1, len(live)):
            gap = toks[live[n - 1].i - base + 1:live[n].i - base]
            paused = any(g.mark and g.mark.kind == "filled_pause" for g in gap)
            unfinished = live[n - 1].pos == "AUX" and n + 1 < len(live) and live[n + 1].pos == "AUX"
            if any(live[n - 1].norm in self.sets[s] and live[n].norm in self.sets[s] for s in ("weekday", "month")) \
                    and paused or paused and all(len(t.text) == 4 and t.text.isdigit() for t in live[n - 1:n + 1]):
                yield n, n, 1, False            # "in 2011 erm 2009"
            elif paused and n > 1 and n + 1 < len(live) and live[n - 1].norm == live[n + 1].norm and \
                    live[n].pos == live[n - 2].pos and live[n].pos in ("ADJ", "NOUN", "PROPN", "NUM") and \
                    live[n - 1].pos in ("NOUN", "PROPN"):
                yield n, n, 1, False            # "the first law, uh, third law"
            elif live[n].norm in self.sets["wh"] and live[0].norm in self.sets["wh"] and n <= 4 and \
                    (paused or unfinished) and not any(r[0] <= n <= r[1] for r in runs):
                yield n, n, 0, False

    def _literal_cue(self, live, a, b):
        words = [t.norm for t in live[a:b]]
        prev, nxt = live[a - 1] if a else None, live[b] if b < len(live) else None
        if len(words) == 2 and words[1] == "that" and words[0] in ("make", "forget"):
            return prev is not None and (prev.norm in self.sets["modal"] | {"to", "n't", "not"} or prev.pos in ("PRON", "VERB"))
        if words == ["no"] and nxt is not None and nxt.norm in ("one", "more", "longer", "matter", "problem"):
            return True
        if words == ["no"] and nxt is not None and nxt.norm in self.sets["wh"]:
            return False
        if words == ["no"] and prev is not None and live[a].i - prev.i > 1 and nxt is not None and \
                nxt.i - live[a].i == 1 and nxt.pos in ("NOUN", "PROPN", "ADJ", "VERB", "ADV", "NUM"):
            return not (nxt.pos == prev.pos == "PROPN")     # "no desk, no chair, no help"
        if words == ["no"] and prev is not None and nxt is not None and nxt.pos in ("VERB", "ADJ") and a > 1 and \
                (prev.pos == "ADJ" or prev.pos == "VERB" and prev.form in ("past", "part") and prev.lemma not in ("have", "be", "get")):
            # "in populated no isolated areas" against "found no written record"
            then = live[b + 1] if b + 1 < len(live) else None
            return then is not None and then.pos == "NOUN" and live[a - 2].pos not in ("ADP", "DET", "ADV")
        if words == ["no"]:             # "no evidence" against "no what", "no the", "no inspired"
            return nxt is not None and nxt.pos in ("NOUN", "ADJ", "ADV", "VERB") and not (
                nxt.pos == "VERB" and prev is not None and prev.pos == "VERB" and prev.form == nxt.form) \
                and not (prev is not None and prev.pos in ("NOUN", "PROPN", "ADJ") and nxt.pos in ("NOUN", "ADJ"))
        if words == ["instead"] and nxt is not None and nxt.norm == "of":
            return True
        if words == ["rather"]:
            return nxt is None or nxt.norm == "than" or nxt.pos in ("ADJ", "ADV", "VERB") or \
                prev is not None and prev.norm in self.sets["modal"]
        if words == ["wait"]:
            return prev is not None and prev.pos in ("PART", "AUX", "PRON", "DET") or nxt is not None and nxt.norm in ("for", "a", "until")
        return False

    def _class(self, t):
        """What a word can be swapped for, like for like."""
        for s in ("weekday", "month"):
            if t.norm in self.sets[s]:
                return s
        if t.kind == "number" or t.pos == "NUM":
            return "NUM"
        if t.norm in self.sets["poss"]:
            return "DET"
        return "NOUN" if t.pos == "PROPN" else t.pos

    def _span(self, before, after, strength):
        """Where the words being replaced begin, or None if nothing lines up."""
        first, sure = after[0], strength >= 2
        wh = self.sets["wh"]
        # a question started over: "where did the no who was in charge"
        if first.norm in wh and (before[0].norm in wh or before[0].pos == "ADP" and len(before) > 1 and before[1].norm in wh or before[0].pos == "AUX" and sure):
            return 0
        if not strength:
            return None
        # picks up again from a word just said
        reach = 10 if sure else 4
        if sure or first.pos in ("ADP", "DET", "NUM"):
            best = None
            for n in range(max(0, len(before) - reach), len(before)):
                size = 0
                while n + size < len(before) and size < len(after) and before[n + size].norm == after[size].norm:
                    size += 1
                if size and (best is None or size >= best[0]):
                    best = size, n
            if best:
                return best[1]
        # the same run of word classes on both sides: "Wahl and Ammann" / "Karlen and Singer"
        ours, theirs = [self._class(t) for t in before[-6:]], [self._class(t) for t in after[:6]]
        size = next((k for k in range(min(len(ours), len(theirs)), 0, -1) if ours[-k:] == theirs[:k]), 0)
        kind = theirs[0]
        if size and kind == "VERB" and before[-1].form == first.form and not sure:
            return len(before) - 1                  # "weaken I mean strengthen"
        if size and (sure or kind in ("NOUN", "NUM", "weekday", "month", "DET", "ADJ") and (size > 1 or kind != "ADJ")):
            start = len(before) - size
            if first.pos == "PROPN":                # "Bank of America": take the whole name
                while start and before[start - 1].pos == "PROPN" and before[start].pos == "PROPN":
                    start -= 1
            return start
        if not sure:
            return None
        if kind == "DET":                           # "Smith's study ... the Jones study"
            start = len(before)
            while start and len(before) - start < 6 and before[start - 1].pos in ("DET", "ADJ", "NUM", "NOUN", "PROPN", "PART"):
                start -= 1
            return start if start < len(before) else None
        if kind in ("PUNCT", "INTJ", "CCONJ", "ADV"):
            return None
        return next((n for n in range(len(before) - 1, max(-1, len(before) - 4), -1)
                     if self._class(before[n]) == kind), len(before) - 1 if kind == "NOUN" else None)

    # -- corrections with no announcement
    def _restarts(self, toks):
        """Fragments that no clause can contain, and near-repeats that start over.
        Distances follow Heeman and Allen (1994): a word comes back within 3 others."""
        marks, n = [], 0
        live = self._live(toks)
        base = toks[0].i if toks else 0
        while n < len(live) - 1:
            hit = self._restart_at(toks, live, n, base)
            if hit:
                a, b, rule, certain = hit
                kind = "repair"
                if rule in ("verb-without-rest", "article-without-noun") and not self._taken_up(live, a, b):
                    kind = "abandoned"
                marks.append(self._mark(toks, kind, live[a:b], rule, certain,
                                        repair=live[b:b + b - a] if kind == "repair" else ()))
                live = self._live(toks)
                n = max(0, a - 3)
                continue
            n += 1
        return marks

    def _taken_up(self, live, a, b):
        """Does what follows say the fragment again in some form? "that's i think that's ..." """
        said = {t.norm for t in live[a:b] if t.norm not in self.sets["clitic"]}
        return any(t.norm in said for t in live[b:b + 5])

    def _restart_at(self, toks, live, n, base):
        """(start, end, rule, certain) of a fragment whose last word is n."""
        x, y = live[n], live[n + 1]
        if x.kind == "punct" or y.kind == "punct":
            return None
        gap = toks[x.i - base + 1:y.i - base]
        comma = any(g.text == "," for g in gap)
        dash = any(g.text in SOFT - {","} for g in gap) and not any(
            g.mark and g.mark.kind in ("repetition", "repair") for g in gap)
        fresh = self._fresh_subject(live, n + 1)
        art, poss = self.sets["art"], self.sets["poss"]

        # "the my", "a the": two articles never stand side by side
        if x.norm in art | poss and y.norm in art | poss and x.norm not in ("her", "whose", "its", "your") and y.pos in ("DET", "PRON"):
            return n, n + 1, "article-clash", True
        # "it's i think": a contracted verb cannot end a clause
        start = n
        while start and live[start].norm in self.sets["midverb"] and n - start < 2:
            start -= 1
        if fresh and live[start].norm in self.sets["clitic"] and live[start].pos == "AUX" and start and \
                live[start - 1].pos in ("PRON", "ADV") and live[start].i == live[start - 1].i + 1 and \
                live[start - 1].norm not in self.sets["wh"] and x.norm not in self.sets["wh"]:
            return start - 1, n + 1, "verb-without-rest", False
        if y.norm in self.fresh and x.norm in self.fresh and not comma:
            return (n, n + 1, "subject-clash", False) if x.norm != y.norm and (
                n == 0 or live[n - 1].pos in ("CCONJ", "PUNCT")) else None
        if dash and self._abandoned(live, n):
            return self._segment(live, n), n + 1, "abandoned-start", False
        # the same word again after at most 3 others, where what lies between is unfinished
        if y.kind == "word" and y.pos in ("PRON", "DET", "ADP", "AUX", "SCONJ", "CCONJ"):
            for back in range(2, 7):
                a = n + 1 - back
                if a < 0 or live[a].kind == "punct":
                    break
                if live[a].norm != y.norm:
                    continue
                pair = n + 2 < len(live) and live[a + 1].norm == live[n + 2].norm
                if back > 4 and not pair:
                    continue
                if self._unfinished(live[a - 1] if a else None, live[a:n + 1], pair):
                    return a, n + 1, "starts-over", False
                break
        # "in the i think", "in a in": an article needs its noun
        if x.norm in art and (fresh or y.pos in ("SCONJ", "ADP") and y.norm not in self.sets["adjprep"]):
            a = n
            while a and live[a - 1].pos in ("ADP", "ADJ", "ADV") and live[a - 1].norm not in ("like", "so") and n - a < 3:
                a -= 1
            if y.pos == "ADP" and a < n and live[a].pos != "ADP":
                a = n
            return a, n + 1, "article-without-noun", False
        # "the pollutants the main pollutants": same noun, better described
        if x.pos == "NOUN" and n and live[n - 1].norm in art and y.norm in art:
            again = next((k for k in range(n + 3, min(n + 5, len(live))) if live[k].norm == x.norm), None)
            if again and all(t.pos in ("ADJ", "NOUN", "VERB", "ADV", "NUM") for t in live[n + 2:again]):
                return n - 1, n + 1, "described-again", False
        return None

    def _unfinished(self, prev, part, pair):
        """Could a clause or phrase stop after these words? If not, they were dropped."""
        first, last = part[0], part[-1]
        if any(t.pos in ("CCONJ", "SCONJ") or t.norm in self.sets["wh"] for t in part[1:]):
            return False
        if pair and (last.norm in self.sets["art"] | self.sets["poss"] or last.norm in ("any", "some", "every")):
            return True                     # "I think our, I think my"
        if prev is not None and (prev.pos in ("ADP", "SCONJ", "INTJ") or prev.norm in self.sets["wh"] | {"no", "yes", "yeah", "than", "as"}):
            return False                    # "than I do I suppose", "no I don't, I ..."
        return first.pos == "PRON" and (last.pos == "AUX" and last.lemma != "do" or last.norm in ("n't", "not")) and \
            not any(t.pos in ("NOUN", "PROPN", "NUM", "VERB", "ADJ") for t in part)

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

    # -- you know, i mean, like, well, oh
    def _markers(self, toks):
        marks, base = [], toks[0].i if toks else 0
        again = True
        while again:                    # removing one marker can expose the next
            again = False
            live = self._live(toks)
            for a, b, note in list(self._phrases(live, "discourse_marker")):
                rule = self._marker_rule(toks, live, a, b, note, base)
                if rule:
                    marks.append(self._mark(toks, "discourse_marker", live[a:b], rule, False))
                    again = True
        return marks

    def _marker_rule(self, toks, live, a, b, note, base):
        g = live[a:b]
        prev = live[a - 1] if a and live[a - 1].kind != "punct" else None
        nxt = live[b] if b < len(live) and live[b].kind != "punct" else None

        def edge(n):
            """Punctuation, a mark or the sentence boundary at this position?"""
            return not 0 <= n < len(toks) or toks[n].kind == "punct" or bool(toks[n].mark and toks[n].mark.trivia)

        left, right = edge(g[0].i - base - 1), edge(g[-1].i - base + 1)
        pausedl = g[0].i > base and left
        if nxt is None and prev is None:
            return None                 # all there is: "Oh." "You know?"
        if note == "set-off":
            return "set-off-by-punctuation" if left and right else None
        if note == "opening":
            return "opening-marker" if (prev is None or prev.pos in ("INTJ", "CCONJ")) and nxt is not None or \
                g[0].norm == "oh" else None
        if note == "well":
            if prev is not None and (prev.norm in self.sets["wellbefore"] or prev.pos == "VERB" and prev.lemma != "say" and not pausedl):
                return None
            if nxt is None or nxt.norm in ("as", "enough") or nxt.kind == "punct":
                return None
            starts = nxt.pos in ("PRON", "DET", "INTJ", "SCONJ", "AUX", "CCONJ") or nxt.norm in self.sets["wh"] or \
                nxt.norm in ("there", "yes", "no", "like", "i", "you") or right
            return "opening-marker" if starts or prev is None and pausedl else None
        if g[0].norm == "like":
            return self._like_rule(live, a, prev, nxt, left, right)
        # you know / i mean
        if left and right:
            return "set-off-by-punctuation"
        if prev is not None and prev.norm in self.sets["knowbefore"] and not pausedl:
            return None
        if prev is not None and prev.norm == "of" and a > 1 and live[a - 2].pos in ("DET", "PRON", "NUM") and not pausedl:
            return None                 # "any of you know"
        if prev is not None and prev.pos == "ADV" and a > 1 and live[a - 2].norm == "how" and not pausedl:
            return None                 # "how well you know"
        if prev is None and nxt is not None and nxt.norm == "when" and not right:
            return None
        if nxt is not None and nxt.norm in ("about", "of", "anyone", "by", "how", "what", "why", "who", "whether") and not right:
            return None
        if nxt is not None and nxt.norm in ("that", "it", "the", "this", "him", "her", "them") or \
                nxt is not None and nxt.pos in ("NOUN", "PROPN", "DET", "ADJ"):
            # "you know the answer": if this is the only verb around, it is the verb
            rest = [t for t in live if t not in g and t.pos in ("VERB", "AUX") and t.form in ("base", "pres", "past", "modal")]
            mean = g[0].norm == "i"
            if not rest or not mean and prev is None and not any(t.i > g[-1].i for t in rest) or not mean and nxt.norm in ("that", "it") and prev is None \
                    and not (b + 1 < len(live) and live[b + 1].pos in ("AUX", "VERB")):
                return None
        if nxt is not None and nxt.norm in ("it", "that", "this", "him", "her", "them") and (
                b + 1 == len(live) or live[b + 1].kind == "punct"):
            return None                 # "I mean it."
        if nxt is not None and nxt.norm == "that" and prev is None and not right:
            return None                 # "You know that I mean it"
        return "know-mean-aside"

    def _like_rule(self, live, a, prev, nxt, left, right):
        if nxt is not None and nxt.norm in ("this", "that", "these", "those"):
            return "like-set-off" if left and right and prev is not None else None
        if left and right and prev is not None:
            return "like-set-off"
        if prev is None:
            return "like-opening" if nxt is not None and (right or nxt.norm in self.sets["subjpron"] | self.sets["wh"]
                                                          or nxt.pos in ("SCONJ", "AUX")) else None
        if nxt is None or prev.norm in self.sets["likebefore"] and not (prev.norm == "is" and nxt.pos in ("ADV", "NUM")) \
                and not (prev.norm == "just" and nxt.pos in ("VERB", "ADV")):
            return None
        if prev.pos == "PRON" and prev.norm in self.sets["subjpron"] | {"you"} or prev.pos == "AUX" and prev.form == "modal" \
                and nxt.pos != "VERB":
            return None                 # "I like two", "would like more"
        if prev.pos == "DET" and prev.norm != "that":
            return "like-inside-np" if nxt.pos in ("NOUN", "ADJ", "ADV", "VERB", "NUM") else None
        if prev.norm in self.sets["be"] and not right and (
                nxt.pos == "ADV" or nxt.norm == "so" or nxt.pos == "VERB" and nxt.form == "part" or nxt.pos == "NUM"):
            return "like-after-be"
        if prev.pos == "ADP" and prev.norm not in self.sets["tightparticle"] | {"of"}:
            return "like-after-preposition"
        if nxt.pos == "VERB" and nxt.form == "base" and (prev.pos == "AUX" and prev.form == "modal" or prev.norm in ("na", "to")):
            return "like-before-verb"
        if not right and (nxt.pos == "NUM" and prev.pos in ("VERB", "ADV", "AUX", "PRON")
                          or nxt.pos == "ADV" and nxt.norm in self.sets["degree"]):
            return "like-before-degree"
        if prev.norm in self.sets["have"] | {"get", "got", "need", "want"} and nxt.pos in ("DET", "NUM", "NOUN", "ADJ"):
            return "like-after-have"
        if left and nxt.pos in ("ADP", "SCONJ"):
            return "like-set-off"
        if right and prev.pos in ("ADV", "CCONJ", "SCONJ"):
            return "like-set-off"
        if prev.pos in ("CCONJ", "SCONJ") and nxt.norm in self.sets["subjpron"] | self.sets["wh"]:
            return "like-opening"
        if prev.pos == "ADJ" and nxt.pos == "NOUN" and a > 1 and live[a - 2].pos == "DET":
            return "like-inside-np"
        return None
