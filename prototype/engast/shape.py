"""One line per sentence showing its structure, for tests: subject(Dogs) predicate(bark)."""
from .tree import Node


def shape(node):
    if node.type not in ("Document", "Sentence", "Clause"):
        return f"{node.role}({node.words()})"
    inside = " ".join(shape(c) for c in node.children if isinstance(c, Node))
    return inside if node.type == "Document" else f"{node.role or node.attrs['mood']}[{inside}]"
