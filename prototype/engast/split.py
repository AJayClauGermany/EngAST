"""Finds sentence ends in text that has none, such as raw speech recognition output.

A split needs two things at once: the words so far can stand as a statement, and the
next words start a new one. Anything else stays together.
"""


class Splitter:
    def __init__(self, lexicon):
        self.sets = lexicon.sets

    def split(self, toks):
        """toks in one or more pieces: [(tokens, rule that started the piece or "")]."""
        live = [t for t in toks if not (t.mark and t.mark.trivia)]
        out, rule, begin, n = [], "", 0, 1          # begin and n index live
        cut = 0                                     # index into toks
        self.clauses = [0] if live and self._subject(live, 0) else []
        while n < len(live):
            why = live[n - 1].kind != "punct" and live[n].kind != "punct" and self._starts(live, begin, n)
            if why:
                at = live[n - 1].i - toks[0].i + 1
                out.append((toks[cut:at], rule))
                cut, rule, begin, self.clauses = at, why, n, []
            if self._subject(live, n):
                self.clauses.append(n)
            n += 1
        out.append((toks[cut:], rule))
        return out

    # -- does a statement start here?
    def _starts(self, live, begin, n):
        s, t, prev = self.sets, live[n], live[n - 1]
        word = lambda k: live[k].norm if k < len(live) else ""
        if t.norm in s["opening"]:
            if word(n) in ("gosh", "okay", "ok", "alright") and (prev.norm == "my" or prev.pos in ("AUX", "VERB", "ADV")):
                return None                         # "oh my gosh", "it's okay"
            return "opening-word" if live[n - 1].norm not in s["opening"] | {"well", "no", "so", "say"} and \
                prev.pos not in ("DET", "CCONJ", "ADP") else None
        k = n
        joiner = ""
        if t.norm in ("and", "but", "so"):
            joiner, k = t.norm, n + 1
            if joiner == "so" and prev.norm in ("and", "or", "think", "guess", "hope"):
                return None
        while word(k) in s["fronted"] and k - n < 3:
            k += 1
        new = self._subject(live, k) and "subject" or self._question(live, begin, k) and "question" or \
            (word(k), word(k + 1)) in (("let", "'s"), ("thank", "you")) and "phrase"
        if not new or prev.pos == "CCONJ" or prev.norm == "so":
            return None
        if not joiner and prev.norm in s["fronted"] and n - 1 > begin:
            return None                             # decided one word ago: "then | i went"
        if not self._complete(live, begin, n):
            return None
        if not joiner and new == "subject" and self._embedded(live, begin, n, k):
            return None
        if joiner == "and" and n - begin < 12:
            return None
        return "new-" + new if not joiner else "new-clause-after-" + joiner

    def _subject(self, live, k):
        """Index of the finite verb if a subject with its verb starts at k, else None."""
        s = self.sets
        if k >= len(live):
            return None
        t, v = live[k], k + 1
        plural = True
        if t.norm == "that" and not (v < len(live) and live[v].text == "'s"):
            return None                             # "people that are", "I said that she"
        if t.norm in s["subjpron"] | {"it", "you", "there"}:
            plural = t.norm not in ("he", "she", "it")
        elif t.pos in ("DET", "PROPN", "PRON") and t.norm not in s["objpron"] | s["wh"] and not t.norm.endswith(("self", "selves")):
            if k and t.pos != "PRON" and (live[k - 1].pos in ("DET", "ADJ", "NUM", "PART") or live[k - 1].norm in ("all", "both", "half")):
                return None                         # the middle of a noun phrase
            if t.pos != "PRON":
                v = self._phrase(live, k)
                while v < len(live) and live[v].pos == "ADP" and v - k < 8:
                    after = self._phrase(live, v + 1)
                    if after == v + 1:
                        return None
                    v = after
                if v < len(live) and live[v].norm in s["subjpron"] | {"you", "it"}:     # "the milk I bought was"
                    inner = self._subject(live, v)
                    if inner is not None:
                        v = inner + 1
            plural = live[v - 1].form == "pl" or t.norm in ("these", "those", "all", "some")
        else:
            return None
        while v < len(live) and live[v].pos == "ADV" and v - k < 9:
            v += 1
        if v < len(live) and live[v].pos in ("AUX", "VERB") and (
                live[v].form in ("pres", "past", "modal") or live[v].form == "base" and plural):
            return v
        return None

    def _phrase(self, live, k):
        """End of a simple noun phrase starting at k."""
        while k < len(live) and live[k].pos in ("DET", "ADJ", "NUM", "NOUN", "PROPN"):
            k += 1
        return k

    def _question(self, live, begin, k):
        """"do you ...", "what time is it", but not the tail of "what kind of car | do you"."""
        s = self.sets
        if k + 1 >= len(live):
            return False
        v = k
        if live[k].norm in s["wh"]:
            if live[k - 1].pos in ("VERB", "ADP", "SCONJ") or live[k].norm in ("who", "which") and live[k - 1].pos in ("NOUN", "PRON", "PROPN", "NUM"):
                return False                        # "I know what", "the man who"
            while v < len(live) and v - k < 4 and live[v].pos != "AUX":
                v += 1
            if v + 1 >= len(live) or live[v].pos != "AUX":
                return False
            return v > k and (live[v + 1].pos in ("PRON", "DET", "PROPN") or v == k + 1)
        if any(live[j].norm in s["wh"] for j in range(max(begin, k - 6), k)):
            return False
        return live[k].pos == "AUX" and live[k].text[0] != "'" and live[k].form in ("pres", "past", "modal") and \
            live[k + 1].norm in s["subjpron"] | {"you", "it"} and \
            not (live[k - 1].pos in ("PRON", "NOUN", "PROPN", "ADV") and live[k].lemma == "be")

    # -- could the words so far stand alone?
    def _complete(self, live, begin, n):
        s, part, last = self.sets, live[begin:n], live[n - 1]
        if all(t.pos == "INTJ" for t in part):
            return False                            # "yeah i do" is one statement
        if last.pos in ("DET", "CCONJ", "SCONJ", "PART") and last.norm not in ("that", "this", "those", "these", "not", "n't", "all") or \
                last.norm in s["subjpron"] | s["wh"] | s["poss"]:
            return False
        before = live[n - 2] if n - 2 >= begin else None
        if last.norm in s["leadsin"] or last.norm == "that" and not (before is not None and (
                before.pos == "ADP" or before.lemma in (s["needsobject"] | {"do"}) - s["clausal"])):
            return False
        if last.pos == "AUX":                       # "yes i do | ..." but not "it is | ..."
            return last.lemma != "be" and before is not None and before.norm in s["subjpron"] | {"it", "you"} and len(part) <= 5
        if last.norm in ("n't", "not") and not self.clauses:
            return False                            # "why don't | you"
        if last.pos == "ADP" and not (before is not None and (before.pos == "VERB" or before.pos in ("NOUN", "PRON"))):
            return False
        if not any(t.pos in ("AUX", "VERB") and t.form in ("pres", "past", "modal", "base") for t in part):
            return False
        first = next((c for c in self.clauses if c >= begin), None)
        if first is not None and first - begin > 1 and len(self.clauses) < 2 and self._embedded(live, begin, first, first) and \
                not any(t.pos in ("AUX", "VERB") for t in live[begin:first]):
            return False                            # "the way I see it | he is right": only a topic so far
        lead = next((t for t in part if t.pos not in ("INTJ", "CCONJ") and t.norm not in ("so", "then")), part[0])
        if lead.norm in s["fronting"] and len([c for c in self.clauses if c >= begin]) < 2:
            return False                            # "if it rains | we stay": the main clause is still to come
        return True

    def _embedded(self, live, begin, n, k):
        """Does the clause at n depend on the words before it?"""
        s, last = self.sets, live[n - 1]
        before = live[n - 2] if n - 2 >= begin else None
        t = live[n]
        for j in range(n - 1, max(begin, n - 4) - 1, -1):
            if live[j].pos in ("VERB", "AUX"):
                break
            if live[j].norm in s["wh"]:
                return True                         # "whatever size container | you have"
        if last.pos in ("VERB", "ADJ") and last.lemma in s["clausal"] | s["clausaladj"]:
            # "I think it ...", but "I don't know | it ..." can stand alone
            return not (last.lemma == "know" and before is not None and before.norm == "n't")
        if last.pos == "VERB" and (t.pos in ("DET", "PROPN") or t.norm in ("it", "you", "that", "this", "these", "those")) \
                and not live[n + 1].text.startswith("'"):
            return True                             # an object: "I like the ..."
        if last.norm in s["objpron"] | {"you"} and before is not None and before.lemma in ("tell", "show", "let", "make", "help", "see", "hear"):
            return True
        if last.pos == "ADP" and t.norm not in s["subjpron"]:
            return True                             # "deal with the ..."
        if last.pos in ("NOUN", "PROPN", "PRON", "NUM") and (last.pos != "PRON" or last.norm in s["headpron"]):
            return self._relative(live, begin, n)
        return False

    def _relative(self, live, begin, n):
        """"the milk | I bought was": a clause right after a noun with its own object missing."""
        s, head = self.sets, live[n - 1]
        v = self._subject(live, n)
        if v is None:
            return False
        if head.lemma in s["relhead"] or head.norm in s["headpron"]:
            return True
        while v < len(live) and live[v].pos in ("AUX", "ADV", "PART"):
            v += 1
        if v >= len(live) or live[v].pos != "VERB":
            if live[v - 1].lemma != "have":
                return False                        # "... | it's good"
            v -= 1                                  # "any choice | we have"
        nxt = live[v + 1] if v + 1 < len(live) else None
        if nxt is not None and nxt.pos in ("AUX", "VERB") and nxt.form in ("pres", "past", "modal"):
            return True
        # "the steps | they took to ...": a verb that needs an object and has none
        return live[v].lemma in s["needsobject"] and (nxt is None or not (
            nxt.pos in ("DET", "NOUN", "PROPN", "ADJ", "NUM") or nxt.pos == "PRON" and nxt.norm not in s["subjpron"]))
