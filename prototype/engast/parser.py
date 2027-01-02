"""Chunks, then clauses. One left-to-right pass, no backtracking, no failure:
anything the grammar has no place for is kept under the role "loose"."""
from .chunks import Chunks
from .lexer import Token
from .lexicon import DATA, rows
from .tree import Node

TYPES = {"NP": "NounPhrase", "VP": "VerbPhrase", "AP": "AdjPhrase", "ADVP": "AdvPhrase", "PP": "PrepPhrase"}
QUOTES = set("\"'“”‘’()[]")
CLOSING = {'"': '"', "“": "”", "«": "»"}
SEPARATORS = {";", ":", "-", "–", "—", "--", "...", "…"}


class Parser:
    def __init__(self, lexicon):
        self.lx, self.sets = lexicon, lexicon.sets
        self.chunks = Chunks((DATA / "chunks.rules").read_text(encoding="utf-8").splitlines(), self.sets)
        self.markers = {}
        for phrase, role, *cond in rows("markers.tsv"):
            self.markers[tuple(phrase.split())] = (role, bool(cond))

    # -- chunking ---------------------------------------------------------
    def chunk(self, toks):
        names = [self.chunks.symbol(t) for t in toks]
        items, i = [], 0
        while i < len(toks):
            best, end = self.chunks.longest(names, i)
            if best is None or best in ("TO", "WH"):
                items.append(toks[i])
                toks[i].sym = best or names[i]
                i += 1
                continue
            node = Node(TYPES[best], children=list(toks[i:end]), sym=best)
            getattr(self, "_" + best.lower())(node, names[i:end])
            items.append(node)
            i = end
        return items

    def _np(self, n, names):
        heads = [t for t in n.children if t.pos in ("NOUN", "PROPN", "PRON", "X", "SYM")] or n.children
        head = heads[-1]
        n.attrs["head"] = head.lemma
        n.attrs["head_token"] = head.i
        if head.pos == "PRON":
            n.attrs["pronoun"] = True
        elif head.form in ("sg", "pl"):
            n.attrs["number"] = {"sg": "singular", "pl": "plural"}[head.form]
        for t, s in zip(n.children, names):
            if t.pos == "PUNCT":
                continue
            n.roles[t.i] = "head" if t is head else {
                "ART": "determiner", "DET": "determiner", "DEM": "determiner", "PREDET": "determiner",
                "WHDET": "determiner", "PPOSS": "possessor", "POSS": "possessive", "NUM": "quantity",
                "CC": "coordinator"}.get(s, "modifier")
            if t.norm == "whose":
                n.roles[t.i] = "possessor"
        if names[0] in ("HOW", "WHDET"):
            n.attrs["question"] = True
        if n.children[0].norm in self.sets["art"]:
            n.attrs["definite"] = n.children[0].norm == "the"

    def _ap(self, n, names):
        head = [t for t in n.children if t.pos == "ADJ"][-1]
        n.attrs.update(head=head.lemma, head_token=head.i)
        if names[0] == "HOW":
            n.attrs["question"] = True
        n.roles = {t.i: "head" if t is head else "negation" if s == "NEG" else "modifier"
                   for t, s in zip(n.children, names) if t.pos != "PUNCT"}

    def _advp(self, n, names):
        head = n.children[-1]
        n.attrs.update(head=head.lemma, head_token=head.i)
        if names[0] == "HOW":
            n.attrs["question"] = True
        n.roles = {t.i: "head" if t is head else "negation" if t.norm in ("not", "n't") else "modifier"
                   for t in n.children if t.pos != "PUNCT"}

    def _vp(self, n, names):
        verbs = [t for t, s in zip(n.children, names) if s in ("MODAL", "AUX", "VFIN", "VEN", "VING")]
        head, first = verbs[-1], verbs[0]
        aux = [t.lemma for t in verbs[:-1]]
        a = n.attrs
        a.update(head=head.lemma, head_token=head.i)
        infinitive = n.children[0].norm in ("to", "ta", "na") or any(s == "TO" for s in names[:2])
        if infinitive:
            a["form"] = "infinitive"
        elif first.norm in self.sets["modal"] and first.pos == "AUX":
            a["form"] = "finite"
            a["modal"] = first.lemma
            a["tense"] = "future" if first.lemma in ("will", "shall") else "present"
        elif first.form in ("pres", "past", "base"):
            a["form"] = "base" if first.form == "base" else "finite"
            a["tense"] = "past" if first.form == "past" else "present"
        else:
            a["form"] = {"part": "participle", "ing": "gerund"}.get(first.form, "finite")
        aspects = []
        if "have" in aux:
            aspects.append("perfect")
        if "be" in aux and head.form == "ing":
            aspects.append("progressive")
        if aspects:
            a["aspect"] = "_".join(aspects)
        if "be" in aux and head.form == "part":
            a["voice"] = "passive"
        if "NEG" in names:
            a["negated"] = True
        n.lone_aux = all(s in ("MODAL", "AUX", "NEG", "ADV") for s in names)
        for t, s in zip(n.children, names):
            n.roles[t.i] = "head" if t is head else {
                "NEG": "negation", "MODAL": "modal", "AUX": "auxiliary", "TO": "infinitive"}.get(s, "modifier")

    # -- grouping: particles, coordination, prepositional phrases ---------
    def group(self, items):
        items = self._particles(items)
        items = self._coordinate(items)
        return self._prepositions(items)

    def _particles(self, items):
        out = []
        for k, x in enumerate(items):
            prev = out[-1] if out else None
            tok = x if isinstance(x, Token) else x.children[0] if x.sym == "ADVP" and len(x.children) == 1 else None
            verb = next((p for p in reversed(out[-2:]) if sym(p) == "VP"), None)
            if tok is not None and verb is not None and (verb is prev or sym(prev) == "NP") \
                    and (verb.head, tok.norm) in self.lx.phrasal and "particle" not in verb.attrs:
                before_np = k + 1 < len(items) and sym(items[k + 1]) == "NP"
                if not before_np or (verb is prev and (tok.norm in self.sets["tightparticle"] or
                                                       verb.head in self.sets["looseparticle"])):
                    verb.attrs["particle"] = tok.norm
                    if verb is prev:
                        verb.children.append(tok)
                        verb.roles[tok.i] = "particle"
                    else:
                        out.append(loose(tok, "ParticlePhrase", "particle"))
                    continue
            out.append(x)
        return out

    def _coordinate(self, items):
        out, k, seen_verb = [], 0, False
        while k < len(items):
            x = items[k]
            s = sym(x)
            if s == "VP" and finite(x):
                seen_verb = True
            elif s in ("SUB", "PUNCT") or s == "WH":
                seen_verb = False
            if s == "NP":
                parts, j, cc = [x], k + 1, None
                while j < len(items):
                    n, word = j, None
                    if sym(items[n]) == "COMMA":
                        n += 1
                    if n < len(items) and sym(items[n]) == "CC":
                        word, n = items[n].norm, n + 1
                    if n == j or n >= len(items) or sym(items[n]) != "NP":
                        break
                    follows = next((items[m] for m in range(n + 1, len(items)) if sym(items[m]) != "ADVP"), None)
                    if seen_verb and follows is not None and sym(follows) == "VP" and finite(follows):
                        break
                    parts += items[j:n + 1]
                    j, cc = n + 1, word
                    if cc:
                        break
                if cc and cc != "but":
                    node = Node("NounPhrase", children=parts, sym="NP")
                    for p in parts:
                        if isinstance(p, Node):
                            p.role = "conjunct"
                        else:
                            if p.pos == "CCONJ":
                                node.roles[p.i] = "coordinator"
                    node.attrs.update(head=x.head, head_token=x.attrs["head_token"], coordination=cc)
                    out.append(node)
                    k = j
                    continue
            out.append(x)
            k += 1
        return out

    def _prepositions(self, items):
        out = []
        for x in reversed(items):       # right to left, so phrases nest inwards
            nxt = out[-1] if out else None
            if sym(x) == "ADP" and nxt is not None and sym(nxt) in ("NP", "PP") and not (
                    sym(nxt) == "PP" and x.norm == "of"):
                if sym(nxt) == "PP":    # "out of the box", "from under the bed"
                    nxt.children.insert(0, x)
                    nxt.attrs["preposition"] = x.norm + " " + nxt.attrs["preposition"]
                    nxt.roles[x.i] = "preposition"
                    continue
                out.pop()
                nxt.role = "object"
                pp = Node("PrepPhrase", children=[x, nxt], sym="PP", roles={x.i: "preposition"})
                pp.attrs.update(preposition=x.norm, head=nxt.head, head_token=nxt.attrs["head_token"])
                out.append(pp)
            elif sym(x) == "NP" and nxt is not None and sym(nxt) == "PP" and nxt.attrs["preposition"] == "of":
                out.pop()
                nxt.role = "modifier"
                x.children.append(nxt)
                out.append(x)
            else:
                out.append(x)
        return out[::-1]

    # -- clauses ----------------------------------------------------------
    def _quotes(self, toks):
        """Split at balanced quotes: a list of plain token runs and Quote nodes.
        What is inside a quote gets its own tree, and acts as one noun phrase outside."""
        out, run, k = [], [], 0
        while k < len(toks):
            close = CLOSING.get(toks[k].text)
            end = close and next((j for j in range(k + 1, len(toks)) if toks[j].text == close), None)
            # '"unrestricted" strikes': quotes around one word of a phrase are only decoration
            scare = end and (k > 0 and toks[k - 1].pos in ("DET", "ADJ") or
                             end + 1 < len(toks) and toks[end + 1].pos in ("NOUN", "PROPN"))
            if end and end > k + 1 and not scare and end - k < len(toks) - 2 and \
                    any(t.kind != "punct" for t in toks[k + 1:end]):
                inner = Parser.sentence(self._twin(), toks[k + 1:end])
                inner.role = "content"
                q = Node("Quote", children=[toks[k], inner, toks[end]], sym="NP")
                word = next(t for t in toks[k + 1:end] if t.kind != "punct")
                q.attrs.update(head=" ".join(t.text for t in toks[k + 1:end] if t.kind != "punct"), head_token=word.i)
                out += [run, q]
                run, k = [], end + 1
                continue
            run.append(toks[k])
            k += 1
        return out + [run]

    def _twin(self):
        """A parser sharing the grammar but not the cursor."""
        other = object.__new__(Parser)
        other.__dict__.update(self.__dict__)
        return other

    def sentence(self, toks):
        items = []
        for part in self._quotes(toks):
            items += [part] if isinstance(part, Node) else self.chunk(part)
        self.items = self.group(items)
        self.p = 0
        s = Node("Sentence")
        joiner = None
        while self.p < len(self.items):
            before = self.p
            c = self._clause("main")
            if joiner == "":
                c.attrs["run_on"] = True
            elif joiner is not None:
                c.attrs["joined_by"] = joiner
                main = next((m for m in reversed(s.children) if isinstance(m, Node)), None)
                if "predicate" in roles(c) and "subject" not in roles(c) and main is not None and \
                        main.attrs["mood"] != "imperative":
                    c.attrs["mood"] = main.attrs["mood"]
                    c.attrs["shared_subject"] = True
                    first, verb = main.child("predicate"), c.child("predicate")
                    if verb.attrs["form"] == "base" and first is not None and not main.child("auxiliary") and \
                            first.attrs["form"] == "finite" and "modal" not in first.attrs:
                        verb.attrs.update(form="finite", tense="present")     # "I cook and eat"
            s.children.append(c)
            joiner = ""
            while self.p < len(self.items) and sym(self.items[self.p]) in ("COMMA", "PUNCT", "CC"):
                t = self.items[self.p]
                s.children.append(t)
                if t.pos == "CCONJ":
                    joiner = t.norm
                    s.roles[t.i] = "coordinator"
                elif joiner == "":
                    joiner = t.text
                self.p += 1
            assert self.p > before
        moods = [c.attrs["mood"] for c in s.children if isinstance(c, Node)]
        final = next((t.text for t in reversed(toks) if t.kind == "punct" and t.text[0] in ".!?"), "")
        s.attrs["mood"] = "interrogative" if "?" in final else \
            next((m for m in moods if m != "fragment"), "fragment")
        return s

    def _peek(self, k=0):
        return self.items[self.p + k] if self.p + k < len(self.items) else None

    def _opens_clause(self, k):
        """From item k: a subject followed by its own finite verb?"""
        n = len(self.items)
        while k < n and (sym(self.items[k]) in ("ADVP", "INTJ") or self._is_day(self.items[k])):
            k += 1
        if k >= n or sym(self.items[k]) != "NP":
            return False
        np, k = self.items[k], k + 1
        while k < n and sym(self.items[k]) in ("ADVP", "PP"):
            k += 1
        return k < n and sym(self.items[k]) == "VP" and finite(self.items[k]) and self._agree(np, self.items[k])

    def _gapped(self, k):
        """Is the clause at item k missing its object, as a relative clause without "that" must be?
        "the milk I bought" yes, "the store I bought some milk" no."""
        while sym(self.items[k]) != "VP":
            k += 1
        nxt = self.items[k + 1] if k + 1 < len(self.items) else None
        return nxt is None or sym(nxt) not in ("NP", "AP") or self._is_time(nxt)

    def _agree(self, np, vp):
        """Could np be the subject of vp? Rules out "me know" and "the user choose"."""
        word = next(t for t in np.tokens() if t.i == np.attrs["head_token"])
        if word.norm in self.sets["objpron"]:
            return False
        if vp.attrs["form"] != "base":
            return True
        return bool(np.attrs.get("coordination")) or word.form == "pl" or word.norm in (
            "i", "you", "we", "they", "who", "that", "which", "these", "those", "people", "all", "some", "many")

    def _marker(self, at=None):
        """A subordinating phrase at the cursor: (role, number of items), or None."""
        at = self.p if at is None else at
        words, k = [], at
        flat = []
        while k < len(self.items) and len(flat) < 5:
            x = self.items[k]
            ts = [x] if isinstance(x, Token) else list(x.tokens())
            flat.append((ts, k))
            k += 1
        best = None
        for n in range(1, len(flat) + 1):
            words += [t.norm for t in flat[n - 1][0]]
            hit = self.markers.get(tuple(words))
            if hit:
                best = hit[0], n, hit[1]
        if best and best[0] == "result" and all(sym(x) in ("PUNCT", "COMMA") for x in self.items[:at]):
            return None                     # "So I went", "- So I went": nothing for it to be the result of
        if best and best[2] and not self._opens_clause(at + best[1]):
            return None
        return best and best[:2]

    def _take(self, c, role=None):
        x = self.items[self.p]
        self.p += 1
        if isinstance(x, Node):
            x.role = role or "loose"
        elif role:
            c.roles[x.i] = role
        elif x.pos != "PUNCT":
            c.roles[x.i] = "loose"
        c.children.append(x)
        return x

    def _sub(self, parent, role, marker=0, host=None, **kw):
        """Parse a subordinate clause and hang it on host (default: parent)."""
        lead = [self.items[self.p + k] for k in range(marker)]
        self.p += marker
        c = self._clause(role, **kw)
        toks = [t for x in lead for t in ([x] if isinstance(x, Token) else x.tokens())]
        c.children[:0] = toks
        c.roles.update({t.i: "marker" for t in toks})
        if toks:
            c.attrs["marker"] = " ".join(t.norm for t in toks)
        if host is not None and host is not parent:
            # keep source order: in "Kim, who left" the comma moves inside with the clause
            tail = []
            while parent.children and isinstance(parent.children[-1], Token) and parent.children[-1].pos == "PUNCT":
                tail.insert(0, parent.children.pop())
            host.children += tail
        (host or parent).children.append(c)
        return c

    def _clause(self, role, first=None):
        c = Node("Clause", role)
        sub = role != "main"
        subj = pred = obj = aux = wh = None
        conj = None             # role to repeat after "and"
        bump = self.p

        def last_np():
            tail = [x for x in c.children if isinstance(x, Node) or x.pos != "PUNCT" or x.text not in QUOTES]
            x = tail[-1] if tail else None
            if isinstance(x, Node):
                while x.type == "PrepPhrase":
                    x = x.child("object") or x.children[-1]
                if x.type == "NounPhrase":
                    return x
            return None

        while (x := self._peek()) is not None:
            s = sym(x)
            if s in ("COMMA", "PUNCT"):
                nxt = self._peek(1)
                if not sub and pred is not None and s == "COMMA" and self._marker(self.p + 1):
                    self._take(c)           # "it rained, so we stayed home": belongs to this clause
                    continue
                ahead = nxt is not None and (self._opens_clause(self.p + 1) or (
                    sym(nxt) == "VP" and finite(nxt)) or (isinstance(nxt, Node) and nxt.head == "then"))
                if sub and pred is not None and (ahead or role == "relative" or nxt is None):
                    break
                if sub and pred is not None and nxt is not None and sym(nxt) in ("CC", "INTJ", "ADVP", "SUB", "WH"):
                    break
                if not sub and pred is not None and (ahead or nxt is not None and sym(nxt) == "CC"
                                                     and self._coordinates(self.p + 2)):
                    break
                if not sub and s == "PUNCT" and x.text in SEPARATORS and nxt is not None and (pred or x.text == ":"):
                    if self.p > bump:
                        break
                self._take(c)
                continue

            if s == "CC":
                if pred is not None and self._coordinates(self.p + 1):
                    break
                conj = next((k.role for k in reversed(c.children) if isinstance(k, Node)), None)
                if conj not in ("subject", "object", "complement", "modifier", "apposition", "topic"):
                    conj = conj and "loose"         # "he left and the dog": nothing there to join
                self._take(c, "coordinator")
                continue

            if sub and pred is not None and s == "ADVP" and x.head == "then" and self._peek(1) is not None:
                break

            # "if ...", "because ...", "as soon as ..."
            question = s in ("WH", "ADVP") and aux is None and pred is None and wh is None and \
                isinstance(self._peek(1), Node) and sym(self._peek(1)) == "VP" and self._peek(1).lone_aux
            m = None if question else self._marker()
            if m and not (self.p == bump and sub and m[0] == role):
                if pred is None and subj is not None and m[0] in ("time", "place") and last_np() is not None \
                        and s in ("WH", "ADVP"):
                    self._sub(c, "relative", m[1], host=last_np())
                    continue
                k = self._sub(c, *m)
                while pred is None and self._peek() is not None and sym(self._peek()) == "CC" and \
                        self._opens_clause(self.p + 1):
                    cc = self._take(c, "coordinator")
                    self._sub(c, m[0]).attrs["joined_by"] = cc.norm
                if pred is None and self._peek() is not None and sym(self._peek()) == "COMMA":
                    self._take(c)
                continue

            if s in ("SUB", "WH") or (s == "NP" and len(x.children) == 1 and lead(x).norm in self.sets["relpron"]
                                      and lead(x).pos == "PRON" and last_np() is not None):
                word = x if isinstance(x, Token) else lead(x)
                after = self._peek(1)
                np = last_np()
                if np is None and len(c.children) > 1 and isinstance(c.children[-1], Token) and \
                        c.children[-1].text == "," and word.norm != "that":
                    tail = c.children.pop()
                    np = last_np()
                    c.children.append(tail)
                if np is not None and word.norm in self.sets["relpron"] and not np.attrs.get("pronoun") and \
                        after is not None and sym(after) in ("VP", "NP", "ADVP"):
                    # "the man who left": who is the subject. "the book that I read": only a marker
                    self._sub(c, "relative", 0 if sym(after) != "NP" and word.pos != "SCONJ" else 1, host=np)
                    continue
                if word.pos == "SCONJ":
                    if after is None:
                        self._take(c)
                    else:
                        self._sub(c, "complement", 1)
                    continue
                if pred is not None and not (isinstance(x, Node)):
                    self._sub(c, "complement")
                    continue
                if c.role == "main" and subj is None and pred is None and word.pos != "SCONJ" and \
                        self._opens_clause(self.p + 1) and self._finite_later(self.p + 1, 2):
                    subj = self._sub(c, "complement")       # "what he did was wrong"
                    subj.role = "subject"
                    continue
                # question word, or the wh-word heading this clause
                n = loose(word, "NounPhrase" if word.pos in ("PRON", "DET") else "AdvPhrase", "")
                n.sym = "NP" if word.pos in ("PRON", "DET") else "ADVP"
                n.attrs.update(head=word.lemma, head_token=word.i, question=True)
                self.items[self.p] = n
                wh = n
                if after is not None and sym(after) == "VP" and not (after.lone_aux and self._peek(2) is not None
                                                                     and sym(self._peek(2)) == "NP") and n.sym == "NP":
                    subj = self._take(c, "subject")
                else:
                    self._take(c, "object" if n.sym == "NP" else "modifier")
                continue

            if isinstance(x, Node) and x.attrs.get("question") and (lead(x).norm != "whose" or last_np() is None):
                nxt = self._peek(1)
                if pred is not None and nxt is not None and (self._opens_clause(self.p + 1) or s == "NP" and sym(nxt) == "VP" and finite(nxt)):
                    self._sub(c, "complement")      # "I know which one you want"
                    continue
                if s == "NP" and pred is None and subj is None and nxt is not None and (
                        sym(nxt) == "VP" and nxt.lone_aux and self._peek(2) is not None and sym(self._peek(2)) == "NP"
                        or self._opens_clause(self.p + 1)):
                    be = sym(nxt) == "VP" and nxt.head == "be"
                    self._take(c, "modifier" if self._is_time(x) and not be else "object")      # "which one do you want"
                    continue

            if s == "NP" and lead(x).norm == "whose" and len(x.children) > 1 and last_np() is not None and \
                    self.p != bump and not last_np().attrs.get("pronoun"):
                self._sub(c, "relative", host=last_np())        # "the man whose car broke"
                continue

            if s == "VP":
                if pred is None and aux is None and subj is None and not sub and not finite(x) and \
                        x.attrs["form"] != "participle" and self._finite_later(self.p + 1):
                    # "Having a pet isn't easy" / "To unsubscribe, click here"
                    k = self._sub(c, x.attrs["form"])
                    nxt = self._peek()
                    if nxt is not None and sym(nxt) == "VP" and finite(nxt):
                        k.attrs["form"], k.role, subj = k.role, "subject", k
                    continue
                if pred is None and aux is None:
                    inverted = x.lone_aux and subj is None and isinstance(self._peek(1), Node) and \
                        sym(self._peek(1)) == "NP" and x.attrs["form"] in ("finite", "base")
                    if inverted:
                        aux = self._take(c, "predicate")
                        pred = aux
                        c.attrs["inverted"] = True
                        continue
                    if subj is not None and not finite(x) and x.attrs["form"] != "infinitive" and not sub and \
                            self._finite_later(self.p + 1):
                        # "the files created yesterday are gone"
                        np = last_np()
                        if np is not None:
                            self._sub(c, "relative", host=np)
                            continue
                    pred = self._take(c, "predicate")
                    continue
                if aux is not None and pred is aux and aux.lone_aux and subj is not None and obj is None and \
                        x.attrs["form"] != "infinitive" and not (aux.head == "be" and x.attrs["form"] == "base"):
                    aux.role = "auxiliary"
                    for k in ("tense", "modal", "negated"):
                        if k in aux.attrs:
                            x.attrs[k] = aux.attrs[k]
                    x.attrs["form"] = "finite"
                    if aux.head == "be" and next(iter(x.children)).form == "part":
                        x.attrs["voice"] = "passive"
                    pred = self._take(c, "predicate")
                    continue
                if not finite(x):
                    kind = {"infinitive": "infinitive", "gerund": "gerund"}.get(x.attrs["form"], "participle")
                    np = last_np()
                    self._sub(c, kind, host=np if kind == "participle" and np is not None and np.role == "object" else None)
                    continue
                if x.attrs["form"] == "base" and obj is not None and pred.head in self.sets["bareinf"]:
                    self._sub(c, "complement")
                    continue
                if x.attrs["form"] == "base" and obj is None and pred.head in ("help", "go", "come", "let"):
                    self._sub(c, "complement")
                    continue
                break

            if s == "NP":
                opens = self._opens_clause(self.p)
                if c.role == "relative" and pred is not None and self._is_time(x):
                    self._take(c, "modifier")       # "the film I saw last night was good"
                    continue
                if pred is None:
                    if subj is None:
                        if self._is_time(x) and self._np_after(self.p + 1):
                            self._take(c, "modifier")
                        else:
                            subj = self._take(c, "subject")
                    elif conj:
                        self._take(c, conj)
                    elif opens and self._gapped(self.p) and last_np() is subj and self._describable(subj) and \
                            self._finite_later(self.p + 1, 2):
                        self._sub(c, "relative", host=subj)
                    else:
                        subj.role = "complement" if subj.type == "Clause" else "topic"
                        subj = self._take(c, "subject")
                    conj = None
                    continue
                if pred is aux and aux is not None and (subj is None or subj.head == "there" and aux.head == "be"):
                    if subj is not None:
                        subj.role = "expletive"
                    subj = self._take(c, "subject")
                    continue
                if subj is None and obj is None and pred.head in ("come", "go") and isinstance(c.children[0], Node) \
                        and c.children[0].head in ("here", "there"):
                    subj = self._take(c, "subject")         # "here comes the bus"
                    continue
                if opens:
                    np = last_np()
                    plain = c.role in ("gerund", "infinitive") and pred.head not in self.sets["clausal"]
                    if obj is None and np is None and pred.head != "be" and not plain or pred.head in self.sets["clausal"] and np is obj:
                        self._sub(c, "complement")
                        continue
                    if np is not None and self._describable(np) and not (sub and role != "relative") and \
                            self._gapped(self.p) and not lead(x).norm in self.sets["art"]:
                        self._sub(c, "relative", host=np)
                        continue
                    if self.p > bump and not (plain and obj is None):
                        break
                if conj:
                    self._take(c, conj)
                elif self._is_time(x) and (obj is not None or isinstance(self._peek(1), Node) and self._peek(1).head in ("ago", "later", "earlier") or x.head in ("today", "tomorrow", "yesterday", "tonight")
                                           or lead(x).norm in ("last", "next", "every", "this")):
                    self._take(c, "modifier")
                elif subj is not None and subj.head == "there" and pred.head == "be" and obj is None:
                    subj.role = "expletive"         # "there is a door": the door is what there is
                    subj = obj = self._take(c, "subject")
                elif pred.head in self.sets["linking"] and not pred.attrs.get("voice") and obj is None:
                    obj = self._take(c, "complement")
                elif obj is not None and obj.role == "object" and c.children[-1] is obj and \
                        pred.head in self.sets["ditransitive"]:
                    obj.role = "indirect_object"
                    obj = self._take(c, "object")
                elif obj is not None:
                    self._take(c, "apposition" if isinstance(c.children[-1], Token) else "modifier")
                else:
                    obj = self._take(c, "object")
                conj = None
                continue

            if s == "ADP" and isinstance(self._peek(1), Node) and sym(self._peek(1)) == "VP" \
                    and self._peek(1).attrs["form"] in ("gerund", "participle", "base"):
                self._sub(c, "gerund", 1)           # "by clicking the button"
                continue
            if s == "ADP" and self._peek(1) is not None and sym(self._peek(1)) == "WH":
                self._sub(c, "complement", 1)       # "about what we did"
                continue

            self._take(c, {"PP": "modifier", "ADVP": "modifier", "AP": "complement", "INTJ": "interjection",
                           "ADP": "stranded", "PRT": "particle"}.get(s))
            conj = None

        self._finish(c, subj, pred, aux)
        return c

    def _finish(self, c, subj, pred, aux):
        if pred is None:
            c.attrs["mood"] = "fragment"
            if subj is not None:
                subj.role = "complement" if subj.type == "Clause" else "topic"
        elif "inverted" in c.attrs and self._fronted(c):
            c.attrs["mood"] = "declarative"
        elif "inverted" in c.attrs or c.role == "main" and any(
                isinstance(k, Node) and k.attrs.get("question") for k in c.children[:2]):
            c.attrs["mood"] = "interrogative"
        elif subj is None and c.role == "main" and pred.attrs["form"] == "base":
            c.attrs["mood"] = "imperative"
            pred.attrs.pop("tense", None)
        elif subj is None and c.role == "main" and not finite(pred):
            c.attrs["mood"] = "fragment"
        else:
            c.attrs["mood"] = "declarative"
        if pred is not None and pred.head in self.sets["linking"]:
            for k in c.children:
                if isinstance(k, Node) and k.role == "object" and k.attrs.get("question"):
                    k.role = "complement"       # "what is the time"
        if pred is not None and subj is not None and subj.head == "there" and subj.role == "subject":
            subj.role = "expletive"             # "there seems to be a problem"
        for v in (pred, aux):
            if v is not None and v.attrs.pop("negated", False):
                c.attrs["negated"] = True
        if pred is not None and pred.attrs["form"] == "base":
            if subj is not None and c.role != "infinitive":
                pred.attrs["form"] = "finite"           # "they run": looks like the base form, but is not
            else:
                pred.attrs.pop("tense", None)

    def _fronted(self, c):
        """Is the verb before its subject because of what comes first, and not to ask?
        "here is your order", "on the table is a book", "never have I seen it"."""
        at = next(n for n, k in enumerate(c.children) if isinstance(k, Node) and k.type == "VerbPhrase")
        first = c.children[at - 1] if at else None
        return isinstance(first, Node) and not first.attrs.get("question") and (
            first.type == "PrepPhrase" and lead(first).norm not in self.sets["wh"] and
            not any(t.norm in self.sets["wh"] for t in first.tokens()) or
            first.type == "AdvPhrase" and first.head in ("here", "there", "never", "rarely", "seldom", "nor", "neither"))

    def _describable(self, np):
        """Can a clause follow that describes it? "the man I saw", "everything I saw", not "him I saw"."""
        return not np.attrs.get("pronoun") or np.head in self.sets["headpron"]

    def _coordinates(self, k):
        """Does a new clause (or a second verb for the same subject) start at item k?"""
        if self._opens_clause(k):
            return True
        while k < len(self.items) and sym(self.items[k]) in ("ADVP", "INTJ", "COMMA"):
            k += 1
        if k >= len(self.items):
            return False
        x = self.items[k]
        if sym(x) == "VP":
            return finite(x)
        return bool(self._marker(k))

    def _finite_later(self, k, count=1):
        for x in self.items[k:]:
            if sym(x) in ("PUNCT", "CC", "SUB"):
                return False
            if sym(x) == "VP" and finite(x):
                count -= 1
                if not count:
                    return True
        return False

    def _np_after(self, k):
        while k < len(self.items) and sym(self.items[k]) in ("COMMA", "ADVP"):
            k += 1
        return self._opens_clause(k)

    def _is_day(self, x):
        """"yesterday" and friends: nouns that act as adverbs."""
        return sym(x) == "NP" and len(x.children) == 1 and x.head in ("today", "tomorrow", "yesterday", "tonight")

    def _is_time(self, np):
        return np.head in self.sets["timenoun"] and "coordination" not in np.attrs


def sym(x):
    """Chunk symbol of an item, which is either a Node or a loose Token."""
    return x.sym


def lead(x):
    """First token of an item."""
    return next(x.tokens()) if isinstance(x, Node) else x


def finite(vp):
    return vp.attrs["form"] in ("finite", "base")


def loose(tok, type_, role):
    return Node(type_, role, [tok], {"head": tok.lemma, "head_token": tok.i}, "PRT" if role == "particle" else "",
                roles={tok.i: "head"})


def roles(c):
    return {k.role for k in c.children if isinstance(k, Node)}
