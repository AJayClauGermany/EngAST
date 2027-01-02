"""python -m engast [tree|json|clean|issues] [file]   reads stdin without a file"""
import json
import sys

from . import parse
from .tree import Node


def show(n, depth=0, out=None):
    out = [] if out is None else out
    pad = "  " * depth
    skip = ("head_token",)
    attrs = " ".join(f"{k}={v}" for k, v in n.attrs.items() if k not in skip)
    kids = [c for c in n.children if isinstance(c, Node)]
    label = pad + n.type + (f" [{n.role}]" if n.role else "") + (f"  {attrs}" if attrs else "")
    if not kids:
        out.append(f'{label}  "{n.words()}"')
        return out
    out.append(label)
    for c in n.children:
        if isinstance(c, Node):
            show(c, depth + 1, out)
        else:
            role = n.roles.get(c.i, "")
            out.append("  " * (depth + 1) + f'{c.pos}{f" [{role}]" if role else ""}  "{c.text}"')
    return out


def main(argv):
    mode = argv[0] if argv and argv[0] in ("tree", "json", "clean", "issues") else None
    rest = argv[1:] if mode else argv
    if rest and rest[0].startswith("-"):
        sys.exit(__doc__)
    text = open(rest[0], encoding="utf-8").read() if rest else sys.stdin.read()
    doc = parse(text)
    if mode == "json":
        print(json.dumps(doc.to_dict(), ensure_ascii=False, indent=2))
    elif mode == "clean":
        print(doc.clean())
    elif mode == "issues":
        for code, a, b, msg in doc.issues():
            line = text.count("\n", 0, a) + 1
            print(f"{line}:{a - text.rfind(chr(10), 0, a)}: {code}: {msg}")
    else:
        for s in doc.children:
            print("\n".join(show(s)))
        for m in doc.marks:
            print(f"~ {m.kind} ({m.rule}{'' if m.certain else ', likely'}): "
                  + " ".join(doc.all_tokens[i].text for i in m.tokens))


if __name__ == "__main__":
    main(sys.argv[1:])
