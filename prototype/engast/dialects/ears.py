"""EARS requirements (Mavin et al., 2009), read off an ordinary parse.

    While <state>, when <trigger>, where <feature>, if <problem>, then the <system> shall <response>

check(doc) returns one Requirement per sentence. Sentences that are not
requirements get problems explaining why, so it doubles as a linter.
"""
from dataclasses import dataclass, field

from ..tree import Node

KEYWORDS = {"while": ("state", "state-driven"), "when": ("trigger", "event-driven"),
            "where": ("feature", "optional-feature"), "if": ("condition", "unwanted-behaviour")}
VAGUE = {"fast", "quick", "easy", "user-friendly", "appropriate", "adequate", "sufficient", "efficient", "flexible",
         "robust", "reasonable", "simple", "intuitive", "seamless", "quickly", "easily", "efficiently", "properly"}


@dataclass
class Requirement:
    pattern: str                    # ubiquitous, event-driven, ..., complex, or "" if not a requirement
    system: str = ""
    response: str = ""
    conditions: list = field(default_factory=list)      # (slot, text)
    problems: list = field(default_factory=list)
    span: tuple = (0, 0)


def _slot(clause):
    marker = clause.attrs.get("marker", "")
    return KEYWORDS.get(marker)


def requirement(sentence):
    r = Requirement("", span=(sentence.start, sentence.end))
    mains = [c for c in sentence.children if isinstance(c, Node)]
    first = mains[0]
    kinds = []
    for sub in first.children:
        if isinstance(sub, Node) and sub.type == "Clause" and sub.role != "main":
            hit = _slot(sub)
            if hit is None and sub.attrs.get("joined_by") and r.conditions:
                hit = (r.conditions[-1][0], None)
            if hit and first.children.index(sub) < _index(first, "subject"):
                body = Node("Clause", children=[c for c in sub.children if sub.roles.get(getattr(c, "i", None)) != "marker"])
                r.conditions.append((hit[0], body.words().rstrip(",")))
                if hit[1]:
                    kinds.append(hit[1])
    subject, pred = first.child("subject"), first.child("predicate")
    if pred is None:
        r.problems.append("no main verb")
        return r
    if subject is None:
        r.problems.append("no system named as the subject")
    else:
        r.system = subject.words()
    modal = pred.attrs.get("modal")
    if modal != "shall":
        r.problems.append(f'uses "{modal}" instead of "shall"' if modal else 'no "shall"')
    if pred.attrs.get("voice") == "passive":
        r.problems.append("passive: says what is done, not what the system does")
    seen = []
    for c in mains:
        after = [k for k in c.children if c is not first or _after(c, k, pred)]
        part = Node("Clause", children=[k for k in after if not (getattr(k, "pos", "") == "PUNCT" and k.text in ".")])
        seen.append(part.words())
    if seen:
        verbs = [t for t in pred.children if pred.roles.get(t.i) not in ("modal",)]
        r.response = " and ".join(x for x in [Node("", children=verbs).words() + " " + seen[0]] + seen[1:] if x).strip()
    for t in sentence.tokens():
        if t.norm in VAGUE:
            r.problems.append(f'"{t.text}" cannot be tested')
    if modal == "shall" and subject is not None:
        r.pattern = "ubiquitous" if not kinds else kinds[0] if len(set(kinds)) == 1 else "complex"
    return r


def _index(clause, role):
    return next((n for n, c in enumerate(clause.children) if isinstance(c, Node) and c.role == role), len(clause.children))


def _after(clause, child, pred):
    return clause.children.index(child) > clause.children.index(pred)


def check(doc):
    return [requirement(s) for s in doc.children]
