//! Word readings: closed class list, dictionary, inflection, then suffix guesses.
use crate::data::{self, Map, Sets, Words};
use crate::names::{Form, Pos};
use crate::rules::{Line, Rule};
use crate::token::{starts_upper, Kind, Reading, Token};
use std::borrow::Cow;

/// Suffix guesses for words in no list, longest first.
const SUFFIXES: [(&str, Pos); 23] = [
    ("ology", Pos::Noun),
    ("ation", Pos::Noun),
    ("ment", Pos::Noun),
    ("ness", Pos::Noun),
    ("ship", Pos::Noun),
    ("able", Pos::Adj),
    ("ible", Pos::Adj),
    ("less", Pos::Adj),
    ("like", Pos::Adj),
    ("ical", Pos::Adj),
    ("ward", Pos::Adv),
    ("wise", Pos::Adv),
    ("ful", Pos::Adj),
    ("ous", Pos::Adj),
    ("ish", Pos::Adj),
    ("ive", Pos::Adj),
    ("ity", Pos::Noun),
    ("ism", Pos::Noun),
    ("ist", Pos::Noun),
    ("ion", Pos::Noun),
    ("ic", Pos::Adj),
    ("ly", Pos::Adv),
    ("al", Pos::Adj),
];

pub struct Lexicon<'s> {
    sets: &'s Sets,
    closed: Map<&'static str, Vec<Reading>>,
    /// Lemma to its line in the dictionary: "V:268 N:29".
    open: Map<&'static str, &'static str>,
    irregular: Map<&'static str, Vec<Reading>>,
    phrasal: Map<&'static str, Words>,
    rules: Vec<Rule<'s>>,
}

fn class(letter: &str) -> Pos {
    match letter {
        "N" => Pos::Noun,
        "V" => Pos::Verb,
        "A" => Pos::Adj,
        "R" => Pos::Adv,
        "P" => Pos::Propn,
        _ => panic!("no word class {letter}"),
    }
}

fn plain(pos: Pos) -> Form {
    match pos {
        Pos::Verb => Form::Base,
        Pos::Noun => Form::Sg,
        _ => Form::None,
    }
}

fn owned(pos: Pos, lemma: &str, form: Form) -> Reading {
    Reading { pos, lemma: Cow::Owned(lemma.to_owned()), form }
}

/// The word without its last character.
fn chop(w: &str) -> &str {
    let mut chars = w.chars();
    chars.next_back();
    chars.as_str()
}

fn longer(w: &str, n: usize) -> bool {
    w.chars().nth(n).is_some()
}

/// stopp -> stop: undo the consonant doubling before -ed, -ing, -er.
fn doubles(stem: &str) -> bool {
    let mut back = stem.chars().rev();
    let last = back.next();
    longer(stem, 3) && last == back.next() && !last.is_some_and(|c| "aeiouswlfz".contains(c))
}

/// Inflected forms found so far, with how often the dictionary counted the class.
type Scored = Vec<(i64, Reading)>;

impl<'s> Lexicon<'s> {
    pub fn load(sets: &'s Sets) -> Lexicon<'s> {
        let mut closed: Map<_, _> = Map::default();
        for line in data::lines(data::CLOSED) {
            let (word, spec) = line.split_once('\t').expect("closed.tsv: word<TAB>readings");
            let readings = spec.split_whitespace().map(|r| {
                let (tag, lemma) = r.split_once(':').unwrap_or((r, word));
                let (pos, form) = tag.split_once('.').unwrap_or((tag, ""));
                let pos = Pos::from_name(pos).unwrap_or_else(|| panic!("closed.tsv: {line}"));
                let form = Form::from_name(form).unwrap_or_else(|| panic!("closed.tsv: {line}"));
                let form = if form == Form::None && pos == Pos::Noun { Form::Sg } else { form };
                Reading { pos, lemma: Cow::Borrowed(lemma), form }
            });
            closed.insert(word, readings.collect());
        }
        // the second file overrides the first
        let open = data::lines(data::LEXICON).chain(data::lines(data::MODERN));
        let open = open.map(|l| l.split_once('\t').expect("lexicon.tsv: lemma<TAB>classes")).collect();
        let mut irregular: Map<_, Vec<_>> = Map::default();
        for line in data::lines(data::IRREGULAR) {
            let mut parts = line.split('\t');
            let (kind, lemma, forms) = (parts.next(), parts.next(), parts.next());
            let (kind, lemma, forms) = kind.zip(lemma).zip(forms).map(|((a, b), c)| (a, b, c)).expect("irregular.tsv");
            let names: &[Form] = match kind {
                "V" => &[Form::Past, Form::Part],
                "N" => &[Form::Pl],
                _ => &[Form::Cmp, Form::Sup],
            };
            for (&form, alternatives) in names.iter().zip(forms.split_whitespace()) {
                for word in alternatives.split(',') {
                    let reading = Reading { pos: class(kind), lemma: Cow::Borrowed(lemma), form };
                    irregular.entry(word).or_default().push(reading);
                }
            }
        }
        let mut phrasal: Map<_, Words> = Map::default();
        for line in data::lines(data::PHRASAL) {
            let mut parts = line.split('\t');
            let (verb, particle) = parts.next().zip(parts.next()).expect("phrasal.tsv: verb<TAB>particle");
            phrasal.entry(verb).or_default().insert(particle);
        }
        let rules = data::TAGGER.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
        let rules = rules.map(|l| Rule::parse(l, sets)).collect();
        Lexicon { sets, closed, open, irregular, phrasal, rules }
    }

    pub fn is_word(&self, w: &str) -> bool {
        self.closed.contains_key(w) || self.open.contains_key(w) || self.irregular.contains_key(w)
    }

    pub fn is_phrasal(&self, verb: &str, particle: &str) -> bool {
        self.phrasal.get(verb).is_some_and(|p| p.contains(particle))
    }

    fn classes(&self, w: &str) -> impl Iterator<Item = (Pos, i64, &'static str)> + '_ {
        let hit = self.open.get_key_value(w);
        hit.into_iter().flat_map(|(&lemma, spec)| {
            spec.split_whitespace().map(move |c| {
                let (letter, n) = c.split_once(':').expect("lexicon.tsv: class:count");
                (class(letter), n.parse().expect("lexicon.tsv: class:count"), lemma)
            })
        })
    }

    fn has(&self, lemma: &str, pos: Pos) -> Option<(i64, &'static str)> {
        self.classes(lemma).find(|c| c.0 == pos).map(|(_, n, lemma)| (n, lemma))
    }

    /// Add a reading per form for the first stem the dictionary knows in this class.
    fn try_stems(&self, out: &mut Scored, pos: Pos, forms: &[Form], stems: &[Option<&str>]) {
        if let Some((n, lemma)) = stems.iter().flatten().find_map(|s| self.has(s, pos)) {
            out.extend(forms.iter().map(|&form| (n, Reading { pos, lemma: Cow::Borrowed(lemma), form })));
        }
    }

    /// Every way w can be an inflected dictionary word.
    fn inflections(&self, w: &str, out: &mut Scored) {
        use Form::*;
        let (verb, noun) = (Pos::Verb, Pos::Noun);
        if let Some(s) = w.strip_suffix("ies").filter(|_| longer(w, 4)) {
            let y = format!("{s}y");
            let stems = [Some(&*y), Some(chop(w))];
            self.try_stems(out, verb, &[Pres], &stems);
            self.try_stems(out, noun, &[Pl], &stems);
        } else if w.ends_with('s') && !w.ends_with("ss") && longer(w, 2) {
            let stems = [Some(chop(w)), w.strip_suffix("es")];
            self.try_stems(out, verb, &[Pres], &stems);
            self.try_stems(out, noun, &[Pl], &stems);
        }
        if let Some(s) = w.strip_suffix("ied") {
            self.try_stems(out, verb, &[Past, Part], &[Some(&format!("{s}y")), Some(chop(w))]);
        } else if let Some(s) = w.strip_suffix("ed").filter(|_| longer(w, 3)) {
            let single = doubles(s).then(|| chop(s));
            let british = s.ends_with("ll").then(|| chop(s));
            self.try_stems(out, verb, &[Past, Part], &[single, Some(chop(w)), Some(s), british]);
        }
        if let Some(s) = w.strip_suffix("ing").filter(|_| longer(w, 4)) {
            let single = doubles(s).then(|| chop(s));
            let british = s.ends_with("ll").then(|| chop(s));
            let (e, ie) = (format!("{s}e"), format!("{}ie", chop(s)));
            let ie = s.ends_with('y').then_some(&*ie);
            self.try_stems(out, verb, &[Ing], &[single, Some(s), Some(&e), british, ie]);
        }
        for (suffix, form) in [("er", Cmp), ("est", Sup)] {
            if let Some(s) = w.strip_suffix(suffix).filter(|_| longer(w, suffix.len() + 2)) {
                let single = doubles(s).then(|| chop(s));
                let (e, y) = (format!("{s}e"), format!("{}y", chop(s)));
                let y = s.ends_with('i').then_some(&*y);
                self.try_stems(out, Pos::Adj, &[form], &[Some(s), Some(&e), single, y]);
            }
        }
    }

    /// Candidate readings, best first, plus where they came from.
    fn readings(&self, text: &str, tok: &Token, first: bool) -> (Vec<Reading>, &'static str) {
        let w = &*tok.norm;
        let one = |pos, lemma, form| vec![owned(pos, lemma, form)];
        match tok.kind {
            Kind::Punct => return (one(Pos::Punct, w, Form::None), "punct"),
            Kind::Symbol => return (one(if w == "&" { Pos::Cconj } else { Pos::Sym }, w, Form::None), "symbol"),
            Kind::Url => return (one(Pos::X, w, Form::None), "url"),
            Kind::Number => {
                let readings = if ["st", "nd", "rd", "th"].iter().any(|s| w.ends_with(s)) {
                    vec![owned(Pos::Adj, w, Form::Ord), owned(Pos::Noun, w, Form::Sg)]
                } else if let Some(stem) = w.strip_suffix('s') {
                    one(Pos::Noun, stem, Form::Pl)
                } else {
                    one(Pos::Num, w, Form::None)
                };
                return (readings, "number");
            }
            Kind::Word => {}
        }
        let as_written = &text[tok.span()];
        let capital = starts_upper(as_written) && w != "i";
        let irregular = self.irregular.get(w).map_or(&[][..], |r| r);
        if let Some(closed) = self.closed.get(w) {
            let mut out = closed.clone();
            out.extend(irregular.iter().filter(|r| closed.iter().all(|q| (r.pos, r.form) != (q.pos, q.form))).cloned());
            return (out, "closed");
        }
        let mut scored: Scored = irregular
            .iter()
            .map(|r| {
                // "run": base form first
                let n = self.has(&r.lemma, r.pos).map_or(0, |h| h.0) + if r.lemma == w { -1 } else { 1 };
                (n, r.clone())
            })
            .collect();
        let irregular_verbs = scored.len();
        scored.extend(
            self.classes(w).map(|(pos, n, lemma)| (n, Reading { pos, lemma: Cow::Borrowed(lemma), form: plain(pos) })),
        );
        let mut regular = Vec::new();
        self.inflections(w, &mut regular);
        regular.retain(|(_, r)| {
            !matches!(r.form, Form::Past | Form::Part)
                || !scored[..irregular_verbs].iter().any(|(_, q)| q.pos == Pos::Verb && q.lemma == r.lemma)
        });
        scored.extend(regular);
        if !scored.is_empty() {
            scored.sort_by_key(|(n, _)| -n);
            let mut out: Vec<Reading> = Vec::with_capacity(scored.len());
            for (_, r) in scored {
                if out.iter().all(|q| (r.pos, r.form) != (q.pos, q.form)) {
                    out.push(r);
                }
            }
            if capital && !first {
                let of_a_place = ["an", "ish", "ese", "i", "ic", "ch"].iter().any(|s| w.ends_with(s));
                out.retain(|r| r.pos == Pos::Adj && of_a_place);
                out.insert(0, owned(Pos::Propn, as_written, Form::None));
                return (out, "capital");
            }
            return (out, "dictionary");
        }
        if capital {
            return (one(Pos::Propn, as_written, Form::None), "capital");
        }
        self.guess(w)
    }

    fn guess(&self, w: &str) -> (Vec<Reading>, &'static str) {
        if let Some((_, head)) = w.trim_matches('-').contains('-').then(|| w.rsplit_once('-')).flatten() {
            let made_of = ["ed", "en", "free", "like", "based", "time", "level", "term", "class"];
            if made_of.iter().any(|s| head.ends_with(s)) {
                return (vec![owned(Pos::Adj, w, Form::None), owned(Pos::Noun, w, Form::Sg)], "suffix");
            }
            let start = w.split('-').next().unwrap_or("");
            if w.split('-').all(|p| self.sets.numword.contains(p))
                || !start.is_empty() && start.bytes().all(|b| b.is_ascii_digit())
            {
                return (vec![owned(Pos::Num, w, Form::None)], "number");
            }
        }
        for (suffix, pos) in SUFFIXES {
            if w.ends_with(suffix) && longer(w, suffix.len() + 2) {
                let form = if pos == Pos::Noun { Form::Sg } else { Form::None };
                return (vec![owned(pos, w, form)], "suffix");
            }
        }
        if let Some(s) = w.strip_suffix("ing").filter(|_| longer(w, 5)) {
            return (vec![owned(Pos::Verb, s, Form::Ing), owned(Pos::Noun, w, Form::Sg)], "suffix");
        }
        if let Some(s) = w.strip_suffix("ed").filter(|_| longer(w, 4)) {
            let verb = |form| owned(Pos::Verb, s, form);
            return (vec![verb(Form::Past), verb(Form::Part), owned(Pos::Adj, w, Form::None)], "suffix");
        }
        if let Some(s) = w.strip_suffix('s').filter(|_| longer(w, 3)) {
            if !["ss", "us", "is"].iter().any(|e| w.ends_with(e)) {
                return (vec![owned(Pos::Noun, s, Form::Pl), owned(Pos::Verb, s, Form::Pres)], "suffix");
            }
        }
        (vec![owned(Pos::Noun, w, Form::Sg)], "default")
    }

    /// Assign readings to the tokens `at`, then run the rules until nothing changes.
    pub fn tag(&self, text: &str, toks: &mut [Token], at: &[usize]) {
        let words = at.iter().filter(|&&i| toks[i].kind == Kind::Word);
        let (mut all, mut upper) = (0, 0);
        for &i in words {
            all += 1;
            upper += usize::from(starts_upper(&text[toks[i].span()]));
        }
        let shouting = all > 1 && upper as f64 > 0.7 * all as f64;
        let mut first = true;
        for &i in at {
            let (readings, rule) = self.readings(text, &toks[i], first || shouting);
            let tok = &mut toks[i];
            tok.readings = readings;
            tok.rule = rule;
            tok.known = rule != "suffix" && rule != "default";
            let colon = &*tok.norm == ":";
            if matches!(tok.kind, Kind::Word | Kind::Number | Kind::Url) || colon {
                first = colon;
            }
        }
        // only words with a choice left can change
        let mut open: Vec<usize> = (0..at.len()).filter(|&n| toks[at[n]].readings.len() > 1).collect();
        let mut line = Line { text, toks, at };
        let mut changed = true;
        while changed {
            changed = false;
            for rule in &self.rules {
                for &n in &open {
                    changed |= rule.apply(&mut line, n);
                }
            }
            open.retain(|&n| line.toks[at[n]].readings.len() > 1);
        }
    }
}
