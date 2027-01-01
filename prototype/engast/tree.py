"""Tree nodes. A node is a type, a role in its parent, attributes and children."""
from dataclasses import dataclass, field

from .lexer import Token


@dataclass
class Node:
    type: str
    role: str = ""
    children: list = field(default_factory=list)    # Node or Token
    attrs: dict = field(default_factory=dict)
    sym: str = ""                                   # chunk symbol, parser-internal
    lone_aux: bool = False                          # verb phrase of auxiliaries only, parser-internal
    roles: dict = field(default_factory=dict)       # role of each direct Token child, by token index

    def tokens(self):
        for c in self.children:
            if isinstance(c, Token):
                yield c
            else:
                yield from c.tokens()

    @property
    def start(self): return min((t.start for t in self.tokens()), default=0)
    @property
    def end(self): return max((t.end for t in self.tokens()), default=0)
    @property
    def head(self): return self.attrs.get("head")

    def walk(self):
        yield self
        for c in self.children:
            if isinstance(c, Node):
                yield from c.walk()

    def find(self, type=None, role=None, **attrs):
        """Every descendant matching all the given properties, in source order."""
        for n in self.walk():
            if (type is None or n.type == type) and (role is None or n.role == role) \
                    and all(n.attrs.get(k) == v for k, v in attrs.items()):
                yield n

    def child(self, role):
        """First direct child with this role, or None."""
        return next((c for c in self.children if isinstance(c, Node) and c.role == role), None)

    def words(self):
        """The fluent text of this node, disfluencies left out."""
        out = ""
        prev = None
        for t in self.tokens():
            glue = prev is None or t.start == prev.end or t.kind == "punct" and t.text in ",.;:!?)"
            out += ("" if glue else " ") + t.text
            prev = t
        return out

    def to_dict(self):
        d = {"type": self.type}
        if self.role:
            d["role"] = self.role
        d["span"] = [self.start, self.end]
        d.update(self.attrs)
        d["children"] = [c.to_dict() if isinstance(c, Node) else word_dict(c, self.roles.get(c.i, ""))
                         for c in self.children]
        return d


def word_dict(t, role=""):
    d = {"type": "Punct" if t.pos == "PUNCT" else "Word"}
    if role:
        d["role"] = role
    d.update(span=[t.start, t.end], text=t.text, token=t.i)
    if t.pos != "PUNCT":
        d.update(pos=t.pos, lemma=t.lemma)
        if t.form:
            d["form"] = t.form
    return d
