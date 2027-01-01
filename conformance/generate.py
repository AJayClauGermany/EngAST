"""Rewrite the expected trees. Review the diff: every change is a behaviour change."""
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "prototype"))
from engast import parse
from engast.shape import shape

CASES = {
    "requirement": "When the user clicks the save button, the system shall store the file and send an email.",
    "dictation": "So um I think we should, uh, send the the report to John, I mean Mary, by Friday.",
    "question": "What will the new customers see when they log in?",
    "relative": "The book that I bought yesterday is on the table.",
    "imperative": "Turn off the lights and let me know if the alarm rings.",
    "run-on": "i went to the store i bought some milk",
    "no-punctuation": "if it rains we stay home the milk i bought was sour what do you think",
    "phone-call": "yeah well you know it's it's like i was i was telling her the the other day um we can't wait",
    "question-restart": "Where did, no sorry, when did the Normans settle in Italy?",
    "retraction": "Send it to Bob. Scratch that. Send it to Alice tomorrow.",
}
for name, text in CASES.items():
    doc = parse(text)
    (HERE / f"{name}.json").write_text(json.dumps(
        {"text": text, "clean": doc.clean(), "tree": doc.to_dict()}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")

# everyday.txt: a sentence, a tab, its shape. Add a sentence on a line of its own and run this.
everyday = HERE / "everyday.txt"
lines = [line.split("\t")[0] for line in everyday.read_text(encoding="utf-8").splitlines()]
everyday.write_text("".join(f"{x}\t{shape(parse(x))}\n" for x in lines), encoding="utf-8")
