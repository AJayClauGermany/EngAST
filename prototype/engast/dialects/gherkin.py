"""Gherkin: lines and keywords from Gherkin, every step parsed as English.

For full Gherkin (i18n, tags on examples, rules) use Cucumber's own parser and
hand its step text to engast.parse. This shows how little a dialect needs.
"""
import re
from dataclasses import dataclass, field

from ..document import Document, parse

BLOCK = re.compile(r"(Feature|Rule|Background|Scenario Outline|Scenario Template|Scenario|Example|Examples|Scenarios):\s*(.*)$")
STEP = re.compile(r"(Given|When|Then|And|But|\*)\s+(.*)$")


@dataclass
class Step:
    keyword: str
    phase: str          # given, when or then; And/But take the phase of the step before
    text: str
    line: int
    doc: Document
    table: list = field(default_factory=list)
    docstring: str = None


@dataclass
class Block:
    kind: str
    name: str
    line: int
    tags: list = field(default_factory=list)
    description: list = field(default_factory=list)
    steps: list = field(default_factory=list)
    table: list = field(default_factory=list)


def read(text):
    """Parse a feature file into a flat list of blocks, in order."""
    blocks, tags, quote = [], [], None
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        block = blocks[-1] if blocks else None
        step = block.steps[-1] if block and block.steps else None
        if quote is not None:
            if line == quote:
                quote = None
            else:
                step.docstring += raw.strip("\n") + "\n"
            continue
        if not line or line.startswith("#"):
            continue
        if line[:3] in ('"""', "```") and step:
            quote, step.docstring = line[:3], ""
        elif line[0] == "@":
            tags += line.split()
        elif m := BLOCK.match(line):
            blocks.append(Block(m[1], m[2], n, tags))
            tags = []
        elif line[0] == "|" and block:
            (step.table if step else block.table).append([c.strip() for c in line.strip("|").split("|")])
        elif (m := STEP.match(line)) and block and block.kind != "Feature":
            phase = m[1].lower() if m[1] in ("Given", "When", "Then") else step.phase if step else "given"
            block.steps.append(Step(m[1], phase, m[2], n, parse(m[2], speech=False)))
        elif block:
            block.description.append(line)
        else:
            raise ValueError(f"line {n}: expected a Feature, found {line!r}")
    return blocks
