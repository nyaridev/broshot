//! Broshot: takes screenshots, saves them your way, and finds them again by what's on them. Only wires things up; each part
//! is its own module.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod capture_page;
mod clipboard;
mod config;
mod editor;
#[cfg(any(test, debug_assertions))]
mod fake;
mod folders;
mod format;
mod hotkeys;
mod library;
mod motion;
mod parts;
mod pictures;
mod preferences;
mod presets;
mod reader;
mod release;
mod settings_page;
mod sheet;
mod shell;
mod shots;
mod system;
mod theme;
mod update;
mod viewer;
mod wake;

use broshot_core::settings::{self, Settings};
use iro_ui::rune::{self, AppSpec, Titlebar};

use app::{App, Jobs};
use shell::curtain;
use system::pick::{self, Pick};
use system::{card, chooser, edge, start, taskbar_icon, tray, tray_menu};

// ── Constants ─────────────────────────────
const SIZE: (f32, f32) = (1100.0, 760.0);
const MIN_SIZE: (f32, f32) = (680.0, 520.0);

/// The window's states on made-up data, for pictures and checks: `cargo run -- --scene library --snap library.png`.
#[cfg(debug_assertions)]
const SCENES: &[app::Scene] = fake::SCENES;
#[cfg(not(debug_assertions))]
const SCENES: &[app::Scene] = &[];

fn main() {
    rune::set_app_id(config::ID);
    // The icon `build.rs` puts in the program.
    rune::set_app_icon_resource(1);
    // A second start hands what it was started for to the running copy, and ends here.
    if !rune::is_headless() && !rune::single_instance(&config::instance()) {
        eprintln!("broshot: another copy is running, so this start went to it. Quit it from its tray icon first.");
        return;
    }
    let picked = pick::picked(std::env::args());
    // There's no running copy to quit.
    if picked == Some(Pick::Quit) {
        return;
    }
    let dir = config::dir();
    #[cfg(debug_assertions)]
    if let Some(count) = config::sample() {
        fake::sample(&dir, count);
    }
    let settings = if rune::is_headless() { Settings::default() } else { settings::load(&dir) };
    let own_frame = !settings.look.native_frame;

    let mut window = rune::App::new(AppSpec {
        min_size: Some(MIN_SIZE),
        scenes: SCENES,
        fonts: iro_ui::fonts::FILES,
        families: iro_ui::fonts::FAMILIES,
        poll: Some(app::poll),
        ..AppSpec::without_init("Broshot", SIZE, shell::view)
    });
    if own_frame {
        window = window.titlebar(Titlebar::new(shell::HEIGHT).controls(false));
    }
    let handle = window.handle();
    let menu = tray_menu::add(&mut window);
    let (card, chooser) = (card::add(&mut window), chooser::add(&mut window));
    let mut icon = None;
    // A picture shows its scene, and leaves this PC alone.
    if !rune::is_headless() {
        icon = tray::add(handle.clone(), menu).map_err(|error| eprintln!("broshot: no tray icon: {error}")).ok();
        if start::at_sign_in() {
            window = window.windowless();
            // Without "Close to tray" the window is where the app lives, so it waits in the taskbar.
            if !settings.preferences.close_to_tray || icon.is_none() {
                handle.show();
                handle.minimize();
            }
        }
        handle.update(App::start);
        pick::offer();
        if let Some(picked) = picked {
            handle.update(move |s, tx| app::do_pick(s, picked, tx));
        }
    }
    let app = handle.clone();
    window
        .on_window(move |window: &rune::WindowHandle| {
            taskbar_icon::attach(window);
            if own_frame {
                let app = app.clone();
                edge::attach(window, move || app.update(curtain::minimize));
            }
        })
        // The view rounds the window's corners, larger than Windows', and leaves the rest of them open.
        .transparent(own_frame)
        // What's inside keeps step with the window's edge while it's dragged. A transparent window goes without it.
        .resize_sync(rune::ResizeSync::On)
        .init(move || {
            let mut app = App::new(Jobs::new(handle, dir), settings, own_frame);
            (app.shots.card, app.shots.chooser) = (Some(card), Some(chooser));
            if own_frame {
                app.curtain = curtain::State::away();
            }
            app
        })
        .prewarm_shaders(curtain::shader())
        .on_visibility(curtain::seen)
        .on_close_request(curtain::asked)
        .args(config::others())
        .centered()
        // Whether closing the window ends the app is `app::closed`'s call.
        .keep_running()
        .on_close(app::closed)
        .on_quit(app::quitting)
        .on_focus(app::focused)
        .on_open_args(app::started_again)
        .on_key_capture(app::key)
        // The right-click menus of text are the app's own too.
        .in_window_popup_menus(true)
        .on_field_menu(shell::text_menu::field)
        .on_popup_menu(shell::text_menu::selection)
        .run();
    drop(icon);
}
