//! The editor's own behavior, run without a window.

use iro_ui::rune::{Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::fake::{self, window};

fn marks(rt: &Runtime<App>) -> &[Mark] {
    &rt.state.editor.as_ref().unwrap().history.now.marks
}

/// Drags over the picture, from one share of it to another.
fn drag(rt: &mut Runtime<App>, from: (f32, f32), to: (f32, f32)) {
    let ([x, y, w, h], _) = rt.presented("editor-sheet").expect("the picture shows");
    let at = |(across, down): (f32, f32)| (x + w * across, y + h * down);
    let ((x0, y0), (x1, y1)) = (at(from), at(to));
    rt.pointer_move(x0, y0);
    rt.pointer_down(x0, y0);
    rt.pointer_move((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    rt.frame(0.02);
    rt.pointer_move(x1, y1);
    rt.pointer_up(x1, y1);
    rt.frame(0.02);
}

fn command(s: &mut App, letter: char, shift: bool, tx: &mut Tx) {
    let mods = Mods { cmd: true, ctrl: true, shift, ..Mods::default() };
    assert!(key(s, &KeyEvent { key: Key::Command(letter), mods }, tx));
}

#[test]
fn a_drag_draws_where_it_was_made_and_can_be_undone() {
    let mut rt = window(fake::editing(Tool::Shape, None));
    rt.frame(0.5);
    let before = marks(&rt).len();
    drag(&mut rt, (0.25, 0.5), (0.5, 0.75));
    let Some(Mark::Shape { from, to, .. }) = marks(&rt).last().cloned() else { panic!("no box") };
    assert_eq!(marks(&rt).len(), before + 1);
    for (got, wanted) in [(from.0, 320.0), (from.1, 400.0), (to.0, 640.0), (to.1, 600.0_f32)] {
        assert!((got - wanted).abs() < 2.0, "{from:?} to {to:?}");
    }
    rt.update(|s, tx| command(s, 'z', false, tx));
    assert_eq!(marks(&rt).len(), before);
    rt.update(|s, tx| command(s, 'z', true, tx));
    assert_eq!(marks(&rt).len(), before + 1);
    // A press alone draws nothing.
    drag(&mut rt, (0.8, 0.8), (0.8, 0.8));
    assert_eq!(marks(&rt).len(), before + 1);
}

#[test]
fn a_shape_is_drawn_as_its_settings_say() {
    let mut rt = window(fake::editing(Tool::Shape, None));
    rt.frame(0.5);
    rt.click_by_role("radio", "Circle");
    rt.click("filled");
    rt.click("see-through");
    rt.frame(0.5);
    drag(&mut rt, (0.25, 0.5), (0.5, 0.75));
    let Some(Mark::Shape { shape, filled, color, .. }) = marks(&rt).last() else { panic!("no shape") };
    assert_eq!((*shape, *filled, color[3]), (Shape::Circle, true, CLEAR));
    // A line has nothing to fill, whatever the last shape was.
    rt.click_by_role("radio", "Line");
    rt.frame(0.5);
    drag(&mut rt, (0.25, 0.5), (0.5, 0.75));
    assert!(matches!(marks(&rt).last(), Some(Mark::Shape { shape: Shape::Line, filled: false, .. })));
}

#[test]
fn a_line_by_hand_goes_where_the_pointer_went_and_may_end_where_it_began() {
    let mut rt = window(fake::editing(Tool::Draw, None));
    rt.frame(0.5);
    let before = marks(&rt).len();
    let ([x, y, w, h], _) = rt.presented("editor-sheet").expect("the picture shows");
    let at = |across: f32, down: f32| (x + w * across, y + h * down);
    let points = [(0.2, 0.2), (0.4, 0.2), (0.4, 0.4), (0.2, 0.2)].map(|(across, down)| at(across, down));
    rt.pointer_move(points[0].0, points[0].1);
    rt.pointer_down(points[0].0, points[0].1);
    for (x, y) in points {
        rt.pointer_move(x, y);
        rt.frame(0.02);
    }
    rt.pointer_up(points[3].0, points[3].1);
    rt.frame(0.02);
    let Some(Mark::Pen { points, .. }) = marks(&rt).last() else { panic!("no line") };
    assert_eq!((marks(&rt).len(), points.len()), (before + 1, 4));
    assert!((points[2].0 - 512.0).abs() < 3.0 && (points[2].1 - 320.0).abs() < 3.0, "{points:?}");
    // A press alone draws nothing.
    drag(&mut rt, (0.8, 0.8), (0.8, 0.8));
    assert_eq!(marks(&rt).len(), before + 1);
}

#[test]
fn a_mark_moves_in_one_step_and_goes_with_delete() {
    let mut rt = window(fake::editing(Tool::Move, None));
    rt.frame(0.5);
    let before = marks(&rt).to_vec();
    // The arrow, near its middle.
    drag(&mut rt, (0.547, 0.4575), (0.647, 0.4575));
    let (Mark::Arrow { from: was, .. }, Mark::Arrow { from: is, .. }) = (&before[1], &marks(&rt)[1]) else {
        panic!("the arrow is the second")
    };
    assert!((is.0 - was.0 - 128.0).abs() < 3.0, "{was:?} to {is:?}");
    rt.update(|s, tx| command(s, 'z', false, tx));
    assert_eq!(marks(&rt), before);
    drag(&mut rt, (0.547, 0.4575), (0.547, 0.4575));
    rt.update(|s, tx| assert!(key(s, &KeyEvent::from(Key::Delete), tx)));
    assert_eq!(marks(&rt).len(), before.len() - 1);
}

#[test]
fn a_text_is_typed_where_the_picture_was_pressed() {
    let mut rt = window(fake::editing(Tool::Text, None));
    rt.poll = Some(crate::app::poll);
    rt.frame(0.5);
    let before = marks(&rt).len();
    drag(&mut rt, (0.5, 0.25), (0.5, 0.25));
    rt.frame(0.1);
    rt.frame(0.1);
    assert_eq!(fake::focused(&mut rt).as_deref(), Some(TYPING));
    rt.key(KeyEvent::from(Key::Text("Zażółć".into())));
    rt.frame(0.1);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.1);
    let Some(Mark::Text { at, words, .. }) = marks(&rt).last() else { panic!("no text") };
    assert_eq!((marks(&rt).len(), words.as_str()), (before + 1, "Zażółć"));
    assert!((at.0 - 640.0).abs() < 2.0 && (at.1 - 200.0).abs() < 2.0, "{at:?}");
}

#[test]
fn a_crop_is_one_step_however_far_it_was_dragged() {
    let mut s = fake::editing(Tool::Crop, None);
    let editor = s.editor.as_mut().unwrap();
    let before = editor.history.now.clone();
    let area = |x| Area { x, y: 10, width: 400, height: 300 };
    (10..60).for_each(|x| editor.crop_to(area(x)));
    assert_eq!(editor.history.now.crop, Some(area(59)));
    editor.undo();
    assert_eq!(editor.history.now, before);
    editor.redo();
    assert_eq!(editor.history.now.crop, Some(area(59)));
}

#[test]
fn a_picture_on_its_way_to_the_disk_stays_as_it_is() {
    let mut s = fake::editing(Tool::Shape, None);
    let before = s.editor.as_ref().unwrap().history.now.clone();
    s.editor.as_mut().unwrap().saving = true;
    with(&mut s, State::undo);
    leave(&mut s);
    let next = Shot { picture: Arc::new(fake::screenshot(1)), about: names::Shot::default() };
    assert!(!open(&mut s, next, None), "the next one doesn't take its place");
    let editor = s.editor.as_ref().unwrap();
    assert!(editor.history.now == before && !editor.leaving);
}

#[test]
fn leaving_asks_only_when_something_would_be_lost() {
    let mut rt = window(fake::editing(Tool::Arrow, None));
    rt.click_by_role("button", "Close the editor");
    assert!(rt.state.editor.as_ref().unwrap().leaving);
    rt.frame(0.5);
    rt.click_by_role("button", "Close");
    assert!(rt.state.editor.is_none());
    let mut s = fake::editing(Tool::Arrow, None);
    let editor = s.editor.as_mut().unwrap();
    editor.saved = editor.history.now.clone();
    leave(&mut s);
    assert!(s.editor.is_none());
}
