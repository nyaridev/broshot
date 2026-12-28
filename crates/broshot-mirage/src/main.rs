//! Broshot's Mirage helper: loads the engine and its model from a folder, then answers looks at pictures on its input until
//! that closes. The talk is in `broshot_core::mirage::helper`.
//!
//! Usage: broshot-mirage <engine folder>
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod engine;

#[cfg(windows)]
fn main() {
    use std::io::{BufReader, BufWriter, stdin, stdout};
    use std::path::PathBuf;

    use broshot_core::mirage::helper::{Ask, write_answer};

    let Some(folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: broshot-mirage <engine folder>");
        std::process::exit(2);
    };
    let mut engine = engine::Engine::load(&folder);
    let (mut from, mut to) = (BufReader::new(stdin().lock()), BufWriter::new(stdout().lock()));
    // The input closes when Broshot is done with the helper.
    while let Ok(ask) = Ask::read(&mut from) {
        let answer = engine.as_mut().map_err(|error| error.clone()).and_then(|engine| engine.describe(&ask));
        let answer = answer.as_ref().map(Vec::as_slice).map_err(String::as_str);
        if write_answer(&mut to, answer).is_err() {
            return;
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Mirage's engine is only bundled for Windows.");
}
