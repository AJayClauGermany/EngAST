"""Check the guarantees in the README on treebank text: python3 eval/verify.py en_gum-dev raw-en_gum-dev"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "prototype"))
from conllu import raw, read
from tests.test_engast import Guarantees

for name in sys.argv[1:]:
    n = 0
    for text, _ in raw(read(name[4:])) if name.startswith("raw-") else read(name):
        Guarantees().verify(text)
        n += 1
    print(f"{name}: {n} texts lossless, complete and in order")
