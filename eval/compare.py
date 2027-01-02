"""Do the Python and Rust engines give the same answer? python3 eval/compare.py [seed]

Runs both over the treebanks that are in eval/.cache and over random words and characters.
Build first: cargo build --release --example bulk
"""
import json
import multiprocessing
import pathlib
import random
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "prototype"), str(ROOT / "eval")]
from conllu import raw, read
from engast import parse

BULK = ROOT / "target/release/examples/bulk"
WORDS = ("the a an dog dogs run runs ran running is was be been to of in on and or but if when who that which like i you "
         "whose how he it not n't can will have has done um uh , . ; : \" “ ” ' ’ ( ) - — -- ... … ? ! ?! three 3 3rd 1. $5 5% "
         "5pm red quickly yesterday no wait i mean scratch what because so then there know well oh okay actually rather "
         "instead Monday Tuesday John Mary U.S. e.g. Dr. th- we've can't cannot gonna dunno users' boss's http://a.b/c a@b.co "
         "naïve 😀 İ ß ǅ ² ½ ٣ _ __ a_b state-of-the-art twenty-one 3-year blorf blorfing blorfed blorfs \n \n\n * # • \t \u00a0 "
         "\x1f \u2028 as soon let 's thank our my their both out off up turn give me him help make sorry").split(" ")
CHARACTERS = "aAzZ .,'’-_!?\"0159$%:/@wsdtn\n“”\u00e9\u0130"


def texts(seed):
    for name in ("en_gum-dev", "en_gum-test", "en_ewt-dev", "en_ewt-test"):
        if (ROOT / f"eval/.cache/{name}.conllu").exists():
            yield from (t for t, _ in read(name))
            yield from (t for t, _ in raw(read(name)))
    rng = random.Random(seed)
    for _ in range(6000):
        yield " ".join(rng.choices(WORDS, k=rng.randint(1, 24)))
    for _ in range(2000):
        yield "".join(rng.choices(WORDS, k=rng.randint(1, 10)))
        yield "".join(rng.choices(CHARACTERS, k=rng.randint(1, 30)))
    for unit in ("the man who saw the dog that bit ", "word ", "um ", "It is, ", "on tuesday sorry wednesday "):
        yield unit * (2500 // len(unit.split()))


def python(text):
    doc = parse(text)
    return {"clean": doc.clean(), "tree": doc.to_dict()}


def main():
    todo = list(texts(int(sys.argv[1]) if len(sys.argv) > 1 else 1))
    lines = "".join(json.dumps(t, ensure_ascii=False) + "\n" for t in todo)
    rust = subprocess.run([BULK], input=lines.encode(), stdout=subprocess.PIPE, check=True).stdout.decode().split("\n")
    assert len(rust) == len(todo) + 1, "one line per text"
    bad = 0
    with multiprocessing.Pool() as pool:
        for text, ours, theirs in zip(todo, pool.imap(python, todo, chunksize=25), rust):
            if ours != json.loads(theirs):
                bad += 1
                if bad <= 20:
                    print(f"differs: {text[:200]!r}")
    print(f"{len(todo)} texts, {bad} differ")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
