//! Answer: the engine's JSON as lines and objects in the picture's own pixels. Its boxes run from 0 to 1000 across what it
//! was shown. Whatever is missing or odd is left out: a model writes this, so nothing in it is certain.

// ── Imports ───────────────────────────────
use serde_json::Value;

use super::{Bounds, Line, Object};
use crate::Area;

// ── Constants ─────────────────────────────
const ACROSS: f32 = 1000.0;
/// The longest description that's kept, in characters.
const LONGEST: usize = 160;

// ── Types ─────────────────────────────────
#[derive(Debug, Default)]
pub struct Answer {
    pub lines: Vec<Line>,
    pub objects: Vec<Object>,
    pub scene: String,
    pub description: String,
}

// ── Private helpers ───────────────────────
fn bounds(found: &Value, shown: Area) -> Option<Bounds> {
    let numbers: Vec<f32> = found["bbox"].as_array()?.iter().filter_map(|n| Some(n.as_f64()? as f32)).collect();
    let [left, top, right, bottom] = <[f32; 4]>::try_from(numbers).ok()?;
    let x = |at: f32| shown.x as f32 + at.clamp(0.0, ACROSS) / ACROSS * shown.width as f32;
    let y = |at: f32| shown.y as f32 + at.clamp(0.0, ACROSS) / ACROSS * shown.height as f32;
    (right > left && bottom > top).then(|| [x(left), y(top), x(right), y(bottom)])
}

/// The items of a section that have a name, a box and a score.
fn items<'a>(
    answer: &'a Value,
    section: &str,
    name: &'a str,
    shown: Area,
) -> impl Iterator<Item = (String, Bounds, f32)> + 'a {
    let list = answer[section].as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(move |found| {
        // A letter it couldn't write.
        let words = found[name].as_str()?.replace('\u{fffd}', "");
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let area = bounds(found, shown)?;
        (!words.is_empty()).then(|| (words, area, found["score"].as_f64().unwrap_or(0.0) as f32))
    })
}

/// The part of Mirage's reasoning that says what's to see. It writes a few remarks with bars between them: the
/// language, what it sees, then general knowledge and what it can't tell.
fn description(reasoning: &str) -> String {
    let seen = reasoning.split('|').map(str::trim).find(|part| !part.is_empty() && !part.starts_with("lang:"));
    let seen: String = seen.unwrap_or_default().chars().take(LONGEST).collect();
    let mut letters = seen.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

// ── Public API ────────────────────────────
impl Answer {
    /// Reads what the engine said of the part of a picture it was `shown`.
    pub fn read(said: &str, shown: Area) -> Result<Answer, String> {
        let answer: Value =
            serde_json::from_str(said).map_err(|error| format!("Mirage's answer can't be read: {error}"))?;
        let lines = items(&answer, "text", "string", shown).map(|(text, area, score)| Line { text, area, score });
        let objects = items(&answer, "objects", "name", shown);
        let objects = objects.map(|(name, area, score)| Object { name: name.to_lowercase(), area, score });
        let scene = answer["scene"].as_object().map(|scene| {
            let parts = ["setting", "background", "style"].iter().filter_map(|name| scene.get(*name)?.as_str());
            parts.collect::<Vec<_>>().join(", ")
        });
        Ok(Answer {
            lines: lines.collect(),
            objects: objects.collect(),
            scene: scene.unwrap_or_default(),
            description: description(answer["reasoning"].as_str().unwrap_or_default()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOWN: Area = Area { x: 100, y: 50, width: 2000, height: 1000 };

    #[test]
    fn boxes_land_where_they_are_in_the_picture() {
        let said = r#"{"text":[{"string":" Fix  10 images\ufffd ","bbox":[500,100,1100,200],"score":0.8}]}"#;
        let answer = Answer::read(said, SHOWN).unwrap();
        assert_eq!(
            answer.lines,
            [Line { text: "Fix 10 images".into(), area: [1100.0, 150.0, 2100.0, 250.0], score: 0.8 }]
        );
    }

    #[test]
    fn odd_answers_leave_out_what_makes_no_sense() {
        let said = r#"{"text":[{"string":"a","bbox":[1,2,3]},{"string":7,"bbox":[0,0,9,9]},{"bbox":[0,0,9,9]},
            {"string":"b","bbox":[9,9,0,0]},null],"objects":"none","scene":[],"reasoning":null}"#;
        let answer = Answer::read(said, SHOWN).unwrap();
        assert!(answer.lines.is_empty() && answer.objects.is_empty());
        assert_eq!((answer.scene, answer.description), (String::new(), String::new()));
        assert!(Answer::read("not json", SHOWN).is_err());
    }

    #[test]
    fn the_description_is_what_it_sees() {
        let said = "lang: en | black screen with white text blocks | screens display text | cannot read the text";
        assert_eq!(description(said), "Black screen with white text blocks");
        assert_eq!(description("lang: en"), "");
    }
}
