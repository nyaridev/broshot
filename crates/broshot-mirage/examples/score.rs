//! Scores what Mirage reads, through the same code the app uses. For a change of engine, model or how pictures are cut.
//!
//! cargo run --release -p broshot-mirage --example score -- <folder> [helpers: 2, as when somebody waits]
//!
//! The folder holds pictures and `truth.json`, `{ "<picture's name>": "<its text>" }`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Instant;

use broshot_core::mirage::{self, Go, helper::Helper};
use broshot_core::{Picture, search};

/// How many of `wanted`'s words are in `had`, in percent, each as often as it's there.
fn share(wanted: &[String], had: &[String]) -> usize {
    let mut left: HashMap<&str, usize> = HashMap::new();
    had.iter().for_each(|word| *left.entry(word).or_default() += 1);
    let found = wanted.iter().filter(|word| {
        let count = left.get_mut(word.as_str()).filter(|count| **count > 0);
        count.map(|count| *count -= 1).is_some()
    });
    100 * found.count() / wanted.len().max(1)
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 1).map(Into::into).collect()
}

fn main() {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("a folder with truth.json"));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The helper is built beside the examples' folder.
    let program = std::env::current_exe().unwrap().parent().unwrap().join("../broshot-mirage.exe");
    let count = std::env::args().nth(2).map_or(2, |count| count.parse().expect("how many helpers"));
    let one = |_| Helper::new(program.clone(), vec![root.join("engine").display().to_string()]);
    let mut helpers: Vec<Helper> = (0..count).map(one).collect();
    let truth = std::fs::read_to_string(folder.join("truth.json")).unwrap();
    let truth: BTreeMap<String, String> = serde_json::from_str(&truth).unwrap();
    for (name, truth) in truth {
        let picture = Picture::read(&folder.join(format!("{name}.png"))).unwrap();
        let start = Instant::now();
        let (mut seen, mut first) = (None, None);
        let so_far = |reading: &mirage::Reading| {
            seen.get_or_insert_with(|| start.elapsed());
            if !reading.lines.is_empty() {
                first.get_or_insert_with(|| (start.elapsed(), reading.lines.len()));
            }
        };
        let reading = mirage::read(&picture, &mut helpers, || Go::Hurry, so_far).unwrap().unwrap();
        let took = start.elapsed();
        let seen = seen.unwrap_or(took);
        let (soon, lines) = first.unwrap_or((took, reading.lines.len()));
        let (wanted, read) = (words(&truth), words(&reading.text()));
        let fold = |words: &[String]| words.iter().map(|word| search::fold(word)).collect::<Vec<_>>();
        let found = wanted.iter().filter(|word| search::has(&reading.text(), word)).count();
        println!(
            "{name} {}x{}: objects after {seen:.1?}, {lines} lines after {soon:.1?}, all {} after {took:.1?}, words exact {}%, without accents {}%, found by search {}%, right of those read {}%",
            picture.width,
            picture.height,
            reading.lines.len(),
            share(&wanted, &read),
            share(&fold(&wanted), &fold(&read)),
            100 * found / wanted.len().max(1),
            share(&fold(&read), &fold(&wanted)),
        );
        println!("  {} | {} | {:?}", reading.description, reading.scene, reading.named());
    }
}
