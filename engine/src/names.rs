//! Every fixed name of the tree format. `docs/format.md` explains them.

macro_rules! names {
    ($($(#[$doc:meta])* $T:ident { $($V:ident = $s:literal),* $(,)? })*) => { $(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[non_exhaustive]
        pub enum $T { $($V),* }

        impl $T {
            /// The name used in JSON and in `docs/format.md`.
            pub fn as_str(self) -> &'static str {
                match self { $($T::$V => $s),* }
            }

            #[allow(dead_code)]
            pub(crate) fn from_name(name: &str) -> Option<Self> {
                match name { $($s => Some($T::$V),)* _ => None }
            }
        }

        impl std::fmt::Display for $T {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.as_str())
            }
        }
    )* };
}

names! {
    /// What a node is.
    NodeKind {
        Sentence = "Sentence", Clause = "Clause", NounPhrase = "NounPhrase", VerbPhrase = "VerbPhrase",
        PrepPhrase = "PrepPhrase", AdjPhrase = "AdjPhrase", AdvPhrase = "AdvPhrase",
        ParticlePhrase = "ParticlePhrase", Quote = "Quote",
    }

    /// The job of a node or word inside its parent.
    Role {
        Content = "content", Main = "main", Condition = "condition", Time = "time", Place = "place",
        Reason = "reason", Purpose = "purpose", Result = "result", Concession = "concession",
        Contrast = "contrast", Comparison = "comparison", Manner = "manner", Exception = "exception",
        Complement = "complement", Relative = "relative", Infinitive = "infinitive", Gerund = "gerund",
        Participle = "participle", Subject = "subject", Object = "object",
        IndirectObject = "indirect_object", Modifier = "modifier", Topic = "topic",
        Expletive = "expletive", Apposition = "apposition", Conjunct = "conjunct", Loose = "loose",
        Predicate = "predicate", Auxiliary = "auxiliary", Particle = "particle", Head = "head",
        Determiner = "determiner", Quantity = "quantity", Possessor = "possessor",
        Possessive = "possessive", Preposition = "preposition", Coordinator = "coordinator",
        Marker = "marker", Modal = "modal", Negation = "negation", Stranded = "stranded",
        Interjection = "interjection",
    }

    /// Word class: the Universal Dependencies tags.
    Pos {
        Adj = "ADJ", Adp = "ADP", Adv = "ADV", Aux = "AUX", Cconj = "CCONJ", Det = "DET", Intj = "INTJ",
        Noun = "NOUN", Num = "NUM", Part = "PART", Pron = "PRON", Propn = "PROPN", Punct = "PUNCT",
        Sconj = "SCONJ", Sym = "SYM", Verb = "VERB", X = "X",
    }

    /// Word form, in the short names the rule files use.
    Form {
        None = "", Sg = "sg", Pl = "pl", Base = "base", Pres = "pres", Past = "past", Part = "part",
        Ing = "ing", Modal = "modal", Cmp = "cmp", Sup = "sup", Ord = "ord",
    }

    /// Form of a verb phrase, or of a clause used as a subject.
    VerbForm {
        Finite = "finite", Base = "base", Infinitive = "infinitive", Gerund = "gerund", Participle = "participle",
    }

    /// What a sentence or clause does.
    Mood {
        Declarative = "declarative", Interrogative = "interrogative", Imperative = "imperative", Fragment = "fragment",
    }

    /// Tense of a verb phrase.
    Tense { Present = "present", Past = "past", Future = "future" }

    /// Aspect of a verb phrase.
    Aspect { Perfect = "perfect", Progressive = "progressive", PerfectProgressive = "perfect_progressive" }

    /// Number of a noun phrase.
    Number { Singular = "singular", Plural = "plural" }

    /// Why words were marked as not part of what the speaker meant.
    MarkKind {
        FilledPause = "filled_pause", Cutoff = "cutoff", Repetition = "repetition", Repair = "repair",
        Abandoned = "abandoned", EditingTerm = "editing_term", Retraction = "retraction",
        DiscourseMarker = "discourse_marker", Hedge = "hedge",
    }

    /// What may be wrong at a place in the tree.
    IssueCode {
        Attachment = "attachment", Fragment = "fragment", GuessedWord = "guessed_word", Loose = "loose", RunOn = "run_on",
    }
}
