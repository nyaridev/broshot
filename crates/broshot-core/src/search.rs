//! Search: finds screenshots by their words, whatever the accents and the case, and by words Mirage read slightly wrong:
//! "łódź" finds text read as "Lodz", "kraków" text read as "Krakw". Every different word is kept once with the
//! screenshots that have it, so a search looks at words and never at whole texts.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

// ── Constants ─────────────────────────────
/// A word this long may be one letter off, and a long one two. In a shorter one that would be another word.
const ONE_OFF: usize = 5;
const TWO_OFF: usize = 9;

// ── Types ─────────────────────────────────
/// The words of many texts, each text by its place.
#[derive(Default)]
pub struct Index {
    words: HashMap<Box<str>, Vec<u32>>,
}

/// How well a text matches: all its words are there, or some only nearly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    Exact,
    Close,
}

// ── Private helpers ───────────────────────
/// A letter without its marks; the Latin letters of the languages Mirage reads.
fn plain(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' | 'ā' | 'ă' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ę' | 'ě' | 'ē' | 'ė' => "e",
        'ğ' | 'ģ' => "g",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'ł' | 'ľ' | 'ĺ' | 'ļ' => "l",
        'ñ' | 'ń' | 'ň' | 'ņ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ő' | 'ō' => "o",
        'œ' => "oe",
        'ř' | 'ŕ' => "r",
        'ś' | 'š' | 'ş' | 'ș' => "s",
        'ß' => "ss",
        'ť' | 'ț' | 'ţ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'ű' | 'ū' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => "",
    }
}

/// Characters that look alike to a reader, as one of them.
fn alike(word: &str) -> String {
    let swapped = word.chars().map(|c| match c {
        '0' => 'o',
        '1' | 'l' | '|' => 'i',
        '5' => 's',
        '8' => 'b',
        c => c,
    });
    swapped.collect::<String>().replace("rn", "m").replace("vv", "w")
}

/// Whether `a` becomes `b` by changing, adding or dropping at most `most` letters.
fn within(a: &[char], b: &[char], most: usize) -> bool {
    if a.len().abs_diff(b.len()) > most {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        let mut least = row[0];
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
            least = least.min(next);
        }
        if least > most {
            return false;
        }
    }
    row[b.len()] <= most
}

/// A word that's looked for, ready to be compared with many.
struct Wanted {
    word: String,
    alike: String,
    letters: Vec<char>,
    off: usize,
}

impl Wanted {
    fn new(word: String) -> Wanted {
        let alike = alike(&word);
        let letters: Vec<char> = alike.chars().collect();
        let off = match letters.len() {
            TWO_OFF.. => 2,
            ONE_OFF.. => 1,
            _ => 0,
        };
        // A number that's one digit off is another number.
        let off = if word.chars().all(|c| c.is_ascii_digit()) { 0 } else { off };
        Wanted { word, alike, letters, off }
    }

    fn finds(&self, word: &str) -> Option<Match> {
        if word.contains(&self.word) {
            return Some(Match::Exact);
        }
        // Words that share no length can't match any more: this skips most of them.
        let long = word.chars().count();
        if long + self.off + 1 < self.letters.len() {
            return None;
        }
        let other = alike(word);
        if self.letters.len() > 2 && other.contains(&self.alike) {
            return Some(Match::Close);
        }
        let other: Vec<char> = other.chars().collect();
        (self.off > 0 && within(&self.letters, &other, self.off)).then_some(Match::Close)
    }
}

// ── Public API ────────────────────────────
/// `text` in small letters and without their marks: "Łódź" becomes "lodz".
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match plain(c) {
            // The marks of a letter written as two characters.
            "" if ('\u{300}'..='\u{36f}').contains(&c) => {}
            "" => folded.push(c),
            plain => folded.push_str(plain),
        }
    }
    folded
}

/// The words of `text`, folded; a hyphen or a slash ends one.
pub fn words(text: &str) -> impl Iterator<Item = String> {
    let folded = fold(text);
    let words: Vec<String> = folded.split(|c: char| !c.is_alphanumeric()).map(Into::into).collect();
    words.into_iter().filter(|word: &String| !word.is_empty())
}

/// Whether `text` has all of `wanted`'s words, as the user's own rules look for them.
pub fn has(text: &str, wanted: &str) -> bool {
    let wanted: Vec<Wanted> = words(wanted).map(Wanted::new).collect();
    let text: Vec<String> = words(text).collect();
    !wanted.is_empty() && wanted.iter().all(|wanted| text.iter().any(|word| wanted.finds(word).is_some()))
}

impl Index {
    /// Adds a text by its place; several of the same place are one.
    pub fn add(&mut self, place: u32, text: &str) {
        for word in words(text) {
            let places = self.words.entry(word.into()).or_default();
            if places.last() != Some(&place) {
                places.push(place);
            }
        }
    }

    /// How many different words there are.
    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The places that have every word of `search`, and how well.
    pub fn find(&self, search: &str) -> HashMap<u32, Match> {
        let mut found: Option<HashMap<u32, Match>> = None;
        for wanted in words(search).map(Wanted::new) {
            let mut places: HashMap<u32, Match> = HashMap::new();
            for (word, at) in &self.words {
                let Some(how) = wanted.finds(word) else { continue };
                for place in at {
                    let best = places.entry(*place).or_insert(how);
                    *best = how.min(*best);
                }
            }
            found = Some(match found {
                None => places,
                Some(before) => {
                    let both = |(place, how): (u32, Match)| places.get(&place).map(|other| (place, how.max(*other)));
                    before.into_iter().filter_map(both).collect()
                }
            });
        }
        found.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(texts: &[&str], search: &str) -> Vec<(u32, Match)> {
        let mut index = Index::default();
        texts.iter().enumerate().for_each(|(at, text)| index.add(at as u32, text));
        let mut found: Vec<_> = index.find(search).into_iter().collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn accents_and_case_never_matter() {
        assert_eq!(fold("ZAŻÓŁĆ Gęślą jaźń, Straße"), "zazolc gesla jazn, strasse");
        assert_eq!(fold("Lo\u{301}dz\u{301}"), "lodz");
        assert_eq!(found(&["Lodz, Krakow", "Łódź"], "łódź"), [(0, Match::Exact), (1, Match::Exact)]);
        assert_eq!(found(&["ŻÓŁĆ"], "zolc"), [(0, Match::Exact)]);
    }

    #[test]
    fn small_reading_mistakes_are_forgiven() {
        // As Mirage read the Polish test picture.
        let read = ["Lodz, Krakw, Gdansk", "Rzeszw. Czestoch", "nieodpowiada", "error Ox80070005", "test"];
        assert_eq!(found(&read, "kraków"), [(0, Match::Close)]);
        assert_eq!(found(&read, "Rzeszów"), [(1, Match::Close)]);
        assert_eq!(found(&read, "0x80070005"), [(3, Match::Close)]);
        assert_eq!(found(&read, "text"), [], "a short word that's one letter off is another word");
        assert_eq!(found(&["order 48210"], "48211"), [], "so is a number");
    }

    #[test]
    fn every_word_has_to_be_there_and_parts_of_words_count() {
        let texts = ["Invoice from Allegro", "Invoice 2026", "allegro.pl/oferta"];
        assert_eq!(found(&texts, "invoice allegro"), [(0, Match::Exact)]);
        assert_eq!(found(&texts, "alleg"), [(0, Match::Exact), (2, Match::Exact)]);
        assert_eq!(found(&texts, "  ,"), []);
    }

    #[test]
    fn a_rule_finds_its_words() {
        assert!(has("Prosze o przeslanie faktury nr 12", "faktury nr"));
        assert!(has("FAKTURA VAT", "faktura"));
        assert!(!has("Notes", "faktura"));
        assert!(!has("anything", " "));
    }

    #[test]
    fn letters_apart_are_counted_right() {
        let apart =
            |a: &str, b: &str, most| within(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>(), most);
        assert!(apart("kitten", "sitting", 3) && !apart("kitten", "sitting", 2));
        assert!(apart("", "ab", 2) && !apart("", "ab", 1) && apart("same", "same", 0));
    }
}
