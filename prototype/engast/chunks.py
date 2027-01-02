"""Phrase matcher for data/chunks.rules.

All patterns run side by side as one finite automaton, so matching takes time proportional
to the text, whatever the patterns. A backtracking regular expression does not promise that.
"""
import re

from .rules import parse_test


class Chunks:
    def __init__(self, lines, sets):
        self.symbols, self.names = [], []           # names: chunk name of each pattern, in file order
        self.edges, self.skips, self.final = [], [], {}     # per state: {symbol: state}, free moves; pattern it completes
        lets, starts = {}, []
        for line in lines:
            if not line or line.startswith("#"):
                continue
            kind, name, body = line.split(None, 2)
            if kind == "symbol":
                self.symbols.append((name, [parse_test(t, sets) for t in body.split()]))
            elif kind == "let":
                lets[name] = body
            else:
                a, b = self._any(self._words(body, lets))
                starts.append(a)
                self.final[b] = len(self.names)
                self.names.append(name)
        self.start = self._closure(starts)
        self.moves = {}             # (set of states, symbol) -> set of states, filled in as needed

    def symbol(self, tok):
        for name, tests in self.symbols:
            if all(t.match(tok) for t in tests):
                return name
        return "PUNCT"

    def longest(self, symbols, i):
        """(chunk name, end) of the longest match at i; the pattern listed first wins a tie."""
        states, best = self.start, (None, i)
        while i < len(symbols):
            key = states, symbols[i]
            if key not in self.moves:
                self.moves[key] = self._closure([self.edges[s][symbols[i]] for s in states if symbols[i] in self.edges[s]])
            states = self.moves[key]
            if not states:
                break
            i += 1
            done = min((self.final[s] for s in states if s in self.final), default=None)
            if done is not None:
                best = self.names[done], i
        return best

    # -- building: each piece of pattern becomes a (first state, last state) pair
    def _words(self, body, lets):
        out = []
        for w in re.findall(r"[A-Z]+|[()|?*+]", body):
            out += ["(", *self._words(lets[w], lets), ")"] if w in lets else [w]
        return out

    def _state(self):
        self.edges.append({})
        self.skips.append([])
        return len(self.edges) - 1

    def _any(self, words):
        a, b = self._state(), self._state()
        while True:
            p, q = self._sequence(words)
            self.skips[a].append(p)
            self.skips[q].append(b)
            if not words or words[0] != "|":
                return a, b
            words.pop(0)

    def _sequence(self, words):
        a = b = self._state()
        while words and words[0] not in ("|", ")"):
            w = words.pop(0)
            if w == "(":
                p, q = self._any(words)
                words.pop(0)
            else:
                p, q = self._state(), self._state()
                self.edges[p][w] = q
            if words and words[0] in "?*+":
                op = words.pop(0)
                x, y = self._state(), self._state()
                self.skips[x].append(p)
                self.skips[q].append(y)
                if op != "+":
                    self.skips[x].append(y)
                if op != "?":
                    self.skips[q].append(p)
                p, q = x, y
            self.skips[b].append(p)
            b = q
        return a, b

    def _closure(self, states):
        seen, todo = set(), list(states)
        while todo:
            s = todo.pop()
            if s not in seen:
                seen.add(s)
                todo += self.skips[s]
        return frozenset(seen)
