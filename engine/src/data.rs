//! The rule files and word lists, compiled in.
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

macro_rules! file {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/", $name))
    };
}

pub const CHUNKS: &str = file!("chunks.rules");
pub const CLOSED: &str = file!("closed.tsv");
pub const DISFLUENCY: &str = file!("disfluency.tsv");
pub const IRREGULAR: &str = file!("irregular.tsv");
pub const LEXICON: &str = file!("lexicon.tsv");
pub const MARKERS: &str = file!("markers.tsv");
pub const MODERN: &str = file!("modern.tsv");
pub const PHRASAL: &str = file!("phrasal.tsv");
pub const SETS: &str = file!("sets.tsv");
pub const TAGGER: &str = file!("tagger.rules");

/// The lines of a data file that carry data.
pub fn lines(file: &'static str) -> impl Iterator<Item = &'static str> {
    file.lines().filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// A fast hash for short words. The tables are fixed, so nobody can choose colliding keys.
#[derive(Default)]
pub struct WordHasher(u64);

impl Hasher for WordHasher {
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
}

pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<WordHasher>>;
pub type Words = HashSet<&'static str, BuildHasherDefault<WordHasher>>;

macro_rules! sets {
    ($($field:ident),* $(,)?) => {
        /// The named word lists of `data/sets.tsv`.
        #[derive(Default)]
        pub struct Sets { $(pub $field: Words),* }

        impl Sets {
            pub fn load() -> Sets {
                let mut sets = Sets::default();
                for line in lines(SETS) {
                    let (name, words) = line.split_once('\t').expect("sets.tsv: name<TAB>words");
                    *sets.find(name).unwrap_or_else(|| panic!("sets.tsv: {name} is used nowhere")) =
                        words.split_whitespace().collect();
                }
                sets
            }

            fn find(&mut self, name: &str) -> Option<&mut Words> {
                $(if name == stringify!($field).trim_end_matches('_') { return Some(&mut self.$field); })*
                None
            }

            pub fn named(&self, name: &str) -> &Words {
                $(if name == stringify!($field).trim_end_matches('_') { return &self.$field; })*
                panic!("no set named {name}")
            }
        }
    };
}

sets! {
    be, have, do_, modal, subjpron, objpron, poss, wh, relpron, art, dem, degree, numword, weekday, month,
    timenoun, clausal, linking, ditransitive, bareinf, abbrev, tightparticle, looseparticle, opener,
    knowbefore, wellbefore, likebefore, clitic, stutter, adjprep, andon, midverb, opening, fronted, fronting,
    leadsin, needsobject, ingadj, factnoun, clausaladj, relhead, headpron,
}
