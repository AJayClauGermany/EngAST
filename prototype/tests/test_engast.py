"""python3 -m unittest discover -s prototype/tests -t prototype"""
import json
import pathlib
import random
import unittest

from engast import Node, parse
from engast.dialects import ears, gherkin

CONFORMANCE = pathlib.Path(__file__).resolve().parents[2] / "conformance"


def main(text):
    return next(parse(text).find("Clause", "main"))


def part(clause, role):
    n = clause.child(role)
    return n and n.words()


class Tree(unittest.TestCase):
    def check(self, text, **want):
        c = main(text)
        got = {k: c.attrs.get(k) if k in ("mood", "negated") else part(c, k.replace("_", "-")) for k in want}
        self.assertEqual(got, want, text)

    def test_basic_clause(self):
        self.check("The customer opened an account.", subject="The customer", predicate="opened", object="an account")

    def test_moods(self):
        self.check("Close the door.", mood="imperative", subject=None, object="the door")
        self.check("Did you close the door?", mood="interrogative", subject="you", auxiliary="Did", predicate="close")
        self.check("What is the time?", mood="interrogative", subject="the time", complement="What")
        self.check("A cold morning.", mood="fragment")

    def test_two_objects(self):
        c = main("She gave the boy a book.")
        self.assertEqual((part(c, "indirect-object"), part(c, "object")), ("the boy", "a book"))

    def test_verb_attributes(self):
        v = main("The files have not been deleted.").child("predicate")
        self.assertEqual((v.head, v.attrs["voice"], v.attrs["aspect"], v.attrs["negated"]),
                         ("delete", "passive", "perfect", True))

    def test_subordinate_roles(self):
        for marker, role in (("If", "condition"), ("When", "time"), ("Because", "reason"), ("Although", "concession")):
            c = main(f"{marker} the door opens, the light turns on.")
            self.assertEqual(c.child(role).attrs["marker"], marker.lower())
            self.assertEqual(part(c, "subject"), "the light")

    def test_relative_clause_hangs_on_its_noun(self):
        for text in ("The man who called left.", "The man I saw left.", "The man that I saw left."):
            c = main(text)
            self.assertEqual(c.child("predicate").words(), "left", text)
            self.assertIsNotNone(c.child("subject").child("relative"), text)

    def test_agreement_blocks_false_clauses(self):
        c = main("Let the user choose a colour.")
        self.assertEqual(part(c, "object"), "the user")
        self.assertEqual(c.child("complement").child("predicate").head, "choose")

    def test_run_on_is_split_and_flagged(self):
        doc = parse("i went to the store i bought some milk")
        self.assertEqual([c.child("predicate").head for c in doc.find("Clause", "main")], ["go", "buy"])
        self.assertIn("run-on", [i[0] for i in doc.issues()])

    def test_coordination(self):
        self.assertEqual(main("I saw John and Mary.").child("object").attrs["coordination"], "and")
        doc = parse("The system stores the file and sends an email.")
        second = list(doc.find("Clause", "main"))[1]
        self.assertTrue(second.attrs["shared_subject"])

    def test_phrasal_verbs(self):
        for text in ("Turn off the light.", "Turn the light off."):
            v = main(text).child("predicate")
            self.assertEqual((v.head, v.attrs["particle"]), ("turn", "off"), text)

    def test_quotes_are_one_phrase(self):
        c = main('The screen shall display "insert card to begin".')
        self.assertEqual(c.child("object").type, "Quote")

    def test_attachment_is_flagged(self):
        self.assertIn("attachment", [i[0] for i in parse("I saw the man with the telescope.").issues()])


class SpeechLayer(unittest.TestCase):
    def clean(self, text, want):
        self.assertEqual(parse(text).clean(), want)

    def test_removed(self):
        self.clean("So um I think we should, uh, send the the report.", "So I think we should send the report.")
        self.clean("I was, like, really tired.", "I was really tired.")
        self.clean("Send it to John, I mean Mary, by Friday.", "Send it to Mary by Friday.")
        self.clean("Meet me at five, no wait, at six.", "Meet me at six.")
        self.clean("Send it to Bob. Scratch that. Send it to Alice.", "Send it to Alice.")
        self.clean("It was -- he wrestled well.", "He wrestled well.")
        self.clean("If the alarm rings, uh, close the door.", "If the alarm rings, close the door.")
        self.clean("Send it to th- the boss.", "Send it to the boss.")
        self.clean("In what year, no sorry, where was he born?", "Where was he born?")
        self.clean("The first law, uh, third law of motion.", "The third law of motion.")

    def test_removed_without_punctuation(self):
        self.clean("well you know i think we should we should cancel it", "i think we should cancel it")
        self.clean("the meeting is on tuesday sorry wednesday at three", "the meeting is on wednesday at three")
        self.clean("turn off the lights in the kitchen i mean the bathroom", "turn off the lights in the bathroom")
        self.clean("what did uh when did they leave", "when did they leave")
        self.clean("where did or no make that when did they leave", "when did they leave")
        self.clean("i think it was a it was an adult book", "i think it was an adult book")

    def test_kept(self):
        for text in ("I like pizza.", "It looks like rain.", "You know that I mean it.", "She had had enough.",
                     "It was very, very cold.", "He said that that was fine.", "Do you know John?",
                     "We need pre- and post-war data.", "I actually like it.", "No, I am sorry about that.",
                     "If you push it, it will break.", "We have no desk, no chair, no help.", "It went on and on and on.",
                     "We met face to face to talk.", "All of the above terms apply.", "I would like more detail.",
                     "He did it all as well.", "Did he forget that he already has one?", "bland food no spices", "Great service- high class.",
                     "I know how well you know the answer.", "No data is lost.", "There is no reason to wait for me.",
                     "do you know if she left", "i like two of them", "that's how i do it", "it was a long long day"):
            self.clean(text, text)

    def test_drop_is_selectable(self):
        doc = parse("Um, I was, like, tired.")
        self.assertEqual(doc.clean(drop={"filled_pause"}), "I was, like, tired.")
        self.assertEqual(doc.clean(certain_only=True), "I was, like, tired.")

    def test_marks_are_invisible_to_the_grammar(self):
        a, b = main("We uh need the the um report."), main("We need the report.")
        shape = lambda n: (n.type, n.role, n.head, [shape(k) for k in n.children if isinstance(k, Node)])
        self.assertEqual(shape(a), shape(b))

    def test_speech_can_be_off(self):
        self.assertEqual(parse("The the.", speech=False).marks, [])


class Splitting(unittest.TestCase):
    """Sentence ends in text that has no punctuation."""

    def split(self, *want):
        doc = parse(" ".join(want))
        self.assertEqual([doc.source(s) for s in doc.children], list(want))

    def test_split(self):
        self.split("i went to the store", "i bought some milk")
        self.split("we talked about the budget", "it's too high")
        self.split("she called me yesterday", "what do you think")
        self.split("we should ship it", "but i need more time")
        self.split("i finished the report", "then i went home")
        self.split("that sounds good", "okay let's do it")

    def test_kept_whole(self):
        for text in ("i think we should go", "the milk i bought was sour", "if it rains we stay home",
                     "the steps they took to fix it worked", "i know what he did", "she is taller than i am",
                     "why don't you call him", "the way i see it he is right", "he said that she left",
                     "whatever you need i can get", "i like the one you bought", "yeah i do", "no it's okay",
                     "what kind of car do you drive", "i came and i saw"):
            self.split(text)

    def test_punctuated_text_is_not_split_further(self):
        self.assertEqual(len(parse("I came, I saw, I conquered.").children), 1)


class Dialects(unittest.TestCase):
    def test_ears(self):
        rs = ears.check(parse(
            "While the aircraft is on ground, when reverse thrust is commanded, the engine shall enable it.\n"
            "The pump shall stop.\nThe report should load quickly."))
        self.assertEqual([r.pattern for r in rs], ["complex", "ubiquitous", ""])
        self.assertEqual([s for s, _ in rs[0].conditions], ["state", "trigger"])
        self.assertEqual(rs[0].system, "the engine")
        self.assertEqual(len(rs[2].problems), 2)

    def test_gherkin(self):
        f = gherkin.read("@web\nFeature: Basket\n  Scenario: Add\n    Given the basket is empty\n"
                         "    And the user has an account\n    When the user adds these books\n      | title |\n")
        self.assertEqual([s.phase for s in f[1].steps], ["given", "given", "when"])
        self.assertEqual(f[1].steps[2].table, [["title"]])


class Guarantees(unittest.TestCase):
    """What a caller may rely on for any input at all."""

    def verify(self, text):
        doc = parse(text)
        # lossless: tokens plus whitespace rebuild the source
        at = 0
        for t in doc.all_tokens:
            self.assertEqual(text[at:t.start].strip(), "", text)
            self.assertEqual(text[t.start:t.end], t.text)
            at = t.end
        self.assertEqual(text[at:].strip(), "", text)
        # complete: every unmarked word is in the tree exactly once
        seen = [t.i for t in doc.tokens()]
        self.assertEqual(len(seen), len(set(seen)), text)
        words = {t.i for t in doc.all_tokens if t.kind != "punct" and not (t.mark and t.mark.trivia)}
        self.assertEqual(words - set(seen), set(), text)
        # source order
        self.assertEqual(seen, sorted(seen), text)
        json.dumps(doc.to_dict())
        doc.clean()
        return doc

    def test_odd_input(self):
        for text in ("", " ", "\n\n", ".", "...", "?!", "um", "um uh", '"', '""', "'", "a", "- - -", "the the the",
                     "to to to to", "and and", "😀 ok", "naïve café", "1. Open it\n2. Close it", "I mean", "scratch that",
                     "if if if", "who who", "x" * 500, "C:\\temp\\a.txt", "a@b.co http://x.y/z?q=1.", "\t\u00a0hi"):
            self.verify(text)

    def test_word_salad(self):
        rng = random.Random(7)
        words = ("the a dog run runs ran running is was be been to of in on and or but if when who that which like i you "
                 "he it not n't can will have has done um uh , . ; \" ( ) - — ? three red quickly yesterday no wait "
                 "i mean scratch that what because so then there").split()
        for _ in range(1500):
            self.verify(" ".join(rng.choices(words, k=rng.randint(1, 18))))

    def test_deterministic(self):
        text = "If the door is, um, open then close it, I mean lock it, before you go to the to the car."
        self.assertEqual(json.dumps(parse(text).to_dict()), json.dumps(parse(text).to_dict()))


class Conformance(unittest.TestCase):
    """The files any other implementation has to reproduce byte for byte."""

    def test_all(self):
        files = sorted(CONFORMANCE.glob("*.json"))
        self.assertTrue(files)
        for f in files:
            want = json.loads(f.read_text(encoding="utf-8"))
            self.assertEqual(parse(want["text"]).to_dict(), want["tree"], f.name)
            self.assertEqual(parse(want["text"]).clean(), want["clean"], f.name)


if __name__ == "__main__":
    unittest.main()
