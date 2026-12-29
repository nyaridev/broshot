//! One real run: the helper as it's shipped, with the engine and the model, reads a picture made here. Without the engine
//! (`python scripts/get-engine.py`) it says so and passes, so the other tests run on any PC.
#![cfg(windows)]

use std::path::Path;

use broshot_core::Picture;
use broshot_core::mirage::{self, Engine, Go, helper::Helper};
use broshot_core::search;
use broshot_core::text::Fonts;

const INK: [u8; 4] = [20, 20, 24, 255];

#[test]
fn the_helper_reads_a_picture() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine");
    if !folder.join("cactus.dll").exists() || !folder.join("mirage.cact").exists() {
        eprintln!("skipped: the engine isn't in {}", folder.display());
        return;
    }
    let font = std::fs::read(Path::new(&std::env::var_os("WINDIR").unwrap()).join("Fonts/segoeui.ttf")).unwrap();
    let fonts = Fonts::new([font], 400.0);
    // Wide enough for two pieces, with a line across the place where they meet.
    let mut picture = Picture::filled(1600, 500, [250, 250, 250, 255]);
    let lines = [
        "Invoice number 48210 from the lighthouse",
        "The quick brown fox jumps over the lazy dog while seventeen gray wizards quietly study",
        "Łódź, Kraków, Gdańsk",
    ];
    for (i, line) in lines.iter().enumerate() {
        fonts.draw(&mut picture, line, (60.0, 60.0 + i as f32 * 90.0), 34.0, INK);
    }

    // Two side by side, as when somebody waits.
    let one = || Helper::new(env!("CARGO_BIN_EXE_broshot-mirage").into(), vec![folder.display().to_string()]);
    let mut helpers = [one(), one()];
    let reading = mirage::read(&picture, &mut helpers, || Go::Hurry, |_| {}).unwrap().unwrap();
    assert!(helpers.iter().all(Helper::is_running));
    let [helper, _] = &mut helpers;
    let text = reading.text();
    for wanted in ["invoice 48210 lighthouse", "quick brown jumps lazy seventeen wizards study", "łódź kraków gdańsk"]
    {
        assert!(search::has(&text, wanted), "{wanted:?} isn't in {text:?}");
    }
    assert_eq!(text.matches("brown").count(), 1, "the line both pieces saw is there once: {text:?}");

    // A picture the engine can't take is an answer, not its end.
    assert!(helper.describe(&[], 0, 0, "{}").is_err());
    assert!(helper.is_running());
    helper.rest();
    assert!(!helper.is_running());
}
