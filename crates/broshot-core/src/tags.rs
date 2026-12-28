//! Tags: the ones a screenshot gets by itself, from the app and window it shows, from what Mirage saw on it, and from the
//! user's own rules.

// ── Imports ───────────────────────────────
use serde::{Deserialize, Serialize};

use crate::mirage::Reading;
use crate::search::{self, fold};

// ── Constants ─────────────────────────────
/// What nearly every screenshot has. Mirage calls dozens of parts of a window by these names, so as tags they'd say
/// nothing.
const EVERYWHERE: [&str; 40] = [
    "app",
    "application",
    "background",
    "bar",
    "box",
    "button",
    "character",
    "computer",
    "content",
    "cursor",
    "display",
    "field",
    "graphic",
    "icon",
    "image",
    "input",
    "interface",
    "label",
    "letter",
    "line",
    "list",
    "logo",
    "menu",
    "monitor",
    "number",
    "page",
    "panel",
    "rectangle",
    "row",
    "screen",
    "screenshot",
    "sidebar",
    "symbol",
    "tab",
    "text",
    "title",
    "toolbar",
    "website",
    "window",
    "word",
];
/// How sure Mirage has to be of an object for it to become a tag. It says 0.3 to 0.5 for its guesses.
const SURE: f32 = 0.5;
/// The most objects that become tags.
const OBJECTS: usize = 4;
/// Words of a scene that say something, and the tag for each.
const SCENES: [(&str, &str); 8] = [
    ("document", "document"),
    ("photo", "photo"),
    ("illustration", "illustration"),
    ("drawing", "illustration"),
    ("map", "map"),
    ("game", "game"),
    ("chart", "chart"),
    ("diagram", "chart"),
];
/// The longest tag, in characters.
const LONGEST: usize = 40;

// ── Types ─────────────────────────────────
/// The user's own: a screenshot whose words have `find` gets `tag`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub find: String,
    pub tag: String,
}

// ── Private helpers ───────────────────────
/// Whether an object's name says something about a picture: "red car" does, "text label" doesn't.
fn telling(name: &str) -> bool {
    let mut words = search::words(name).peekable();
    // `buttons` is `button` too, and a word such as `block` only counts beside one that tells something.
    let everywhere = |word: &str| {
        let one = word.strip_suffix('s').unwrap_or(word);
        EVERYWHERE.contains(&word) || EVERYWHERE.contains(&one) || matches!(one, "block" | "area" | "section")
    };
    words.peek().is_some() && words.all(|word| !everywhere(&word))
}

fn scene_tags(scene: &str) -> impl Iterator<Item = String> {
    let words: Vec<String> = search::words(scene).collect();
    let telling = SCENES.iter().filter(move |(word, _)| words.iter().any(|own| own.starts_with(word)));
    telling.map(|(_, tag)| (*tag).to_string())
}

// ── Public API ────────────────────────────
/// `typed` as a tag is kept: small letters, one space between words; none when nothing is left.
pub fn clean(typed: &str) -> Option<String> {
    let words: Vec<String> =
        typed.to_lowercase().split_whitespace().map(|word| word.trim_matches(',').into()).collect();
    let tag: String = words.join(" ").trim().chars().take(LONGEST).collect();
    let tag = tag.trim_end().to_string();
    (!tag.is_empty()).then_some(tag)
}

/// The tags of a screenshot of `app`, each once. Without a `reading` only what's known without Mirage counts.
pub fn automatic(app: &str, title: &str, reading: Option<&Reading>, rules: &[Rule]) -> Vec<String> {
    let mut tags: Vec<String> = clean(app).into_iter().collect();
    if let Some(reading) = reading {
        tags.extend(scene_tags(&reading.scene));
        let mut objects: Vec<_> =
            reading.objects.iter().filter(|object| object.score >= SURE && telling(&object.name)).collect();
        objects.sort_by(|a, b| b.score.total_cmp(&a.score));
        tags.extend(objects.iter().filter_map(|object| clean(&object.name)).take(OBJECTS));
    }
    let text = reading.map(Reading::text).unwrap_or_default();
    let said = format!("{app}\n{title}\n{text}");
    tags.extend(rules.iter().filter(|rule| search::has(&said, &rule.find)).filter_map(|rule| clean(&rule.tag)));
    let mut seen = Vec::new();
    tags.retain(|tag| {
        let folded = fold(tag);
        let new = !seen.contains(&folded);
        seen.push(folded);
        new
    });
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirage::{Line, Object};

    fn object(name: &str, score: f32) -> Object {
        Object { name: name.into(), score, area: [0.0, 0.0, 9.0, 9.0] }
    }

    fn reading(objects: Vec<Object>, scene: &str, text: &str) -> Reading {
        let lines = vec![Line { text: text.into(), score: 0.9, area: [0.0, 0.0, 9.0, 9.0] }];
        Reading { lines, objects, scene: scene.into(), ..Reading::default() }
    }

    #[test]
    fn parts_of_a_window_never_become_tags() {
        let names = ["button", "text label", "Text Blocks", "computer screen", "icons", "window"];
        let read = reading(names.map(|name| object(name, 0.9)).into(), "computer interface, white, screenshot", "");
        assert_eq!(automatic("Firefox", "Home", Some(&read), &[]), ["firefox"]);
    }

    #[test]
    fn sure_objects_and_a_telling_scene_do() {
        let objects = vec![object("cat", 0.6), object("Red car", 0.9), object("cat", 0.8), object("dog", 0.3)];
        let read = reading(objects, "outdoor photograph", "");
        assert_eq!(automatic("", "", Some(&read), &[]), ["photo", "red car", "cat"]);
    }

    #[test]
    fn the_users_rules_look_at_the_text_and_the_title() {
        let rules = [("faktura", "invoice"), ("Budget", "Money "), ("", "never")]
            .map(|(find, tag)| Rule { find: find.into(), tag: tag.into() });
        let read = reading(Vec::new(), "", "FAKTURA nr 12");
        assert_eq!(automatic("Excel", "budget.xlsx", Some(&read), &rules), ["excel", "invoice", "money"]);
        assert_eq!(automatic("Excel", "budget.xlsx", None, &rules), ["excel", "money"], "the title is known at once");
    }

    #[test]
    fn a_tag_is_tidied() {
        assert_eq!(clean("  To  Do, "), Some("to do".into()));
        assert_eq!(clean(" , "), None);
        assert_eq!(clean(&"ż".repeat(90)).unwrap().chars().count(), LONGEST);
    }
}
