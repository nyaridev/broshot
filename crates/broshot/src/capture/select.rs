//! Select: what the mouse and the keys do on the frozen screen, without a window: a drag marks an area, a click takes the
//! window under the pointer, the arrow keys move the pointer by a pixel.

// ── Imports ───────────────────────────────
use broshot_core::Area;

// ── Constants ─────────────────────────────
/// A press that moved less than this, in pixels, is a click.
const CLICK: u32 = 4;
/// How far an arrow key moves the pointer, and with Shift.
const STEP: i32 = 1;
const LEAP: i32 = 10;

// ── Types ─────────────────────────────────
pub type Point = (i32, i32);

/// What the user is selecting. All of it is on the frozen picture, whose top left is 0, 0.
#[derive(Clone, Debug)]
pub struct Select {
    /// Only whole windows, for the window hotkey.
    pub windows_only: bool,
    /// The screens and the windows, those in front first.
    pub screens: Vec<Area>,
    pub windows: Vec<Area>,
    pub pointer: Point,
    /// Where the area begins, once it does.
    pub from: Option<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Move(Point),
    Press,
    Release,
    /// Right, down; one of them is 0.
    Arrow(i32, i32, bool),
    /// Begins an area, or takes it.
    Enter,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// The picture of it changed.
    Changed,
    /// The mouse pointer has to go there too.
    Pointer(Point),
    Take(Area),
    /// The window at this place in the list.
    Window(usize),
    Cancel,
}

// ── Public API ────────────────────────────
impl Select {
    /// The screen the pointer is on, or the nearest to it.
    pub fn screen(&self) -> Area {
        let (x, y) = self.pointer;
        let away = |area: &Area| {
            let past = |at: i32, from: i32, to: i32| i64::from((from - at).max(at - to + 1).max(0));
            past(x, area.x, area.right()) + past(y, area.y, area.bottom())
        };
        self.screens.iter().copied().min_by_key(away).unwrap_or_default()
    }

    /// The front window under the pointer.
    fn window(&self) -> Option<usize> {
        self.windows.iter().position(|area| area.contains(self.pointer))
    }

    /// Takes the window under the pointer, or the screen where there's none.
    fn click(&self) -> Outcome {
        self.window().map_or_else(|| Outcome::Take(self.screen()), Outcome::Window)
    }

    /// What would be taken now: the drawn area, or the window under the pointer; none while neither is meant.
    pub fn marked(&self) -> Option<Area> {
        match self.from {
            Some(from) => Some(Area::between(from, self.pointer)),
            None if self.windows_only => Some(self.window().map_or_else(|| self.screen(), |at| self.windows[at])),
            None => None,
        }
    }

    pub fn hear(&mut self, input: Input) -> Outcome {
        match input {
            Input::Move(to) if to == self.pointer => Outcome::Nothing,
            Input::Move(to) => {
                self.pointer = to;
                Outcome::Changed
            }
            Input::Arrow(right, down, far) => {
                let step = if far { LEAP } else { STEP };
                let screen = self.screen();
                let to = (self.pointer.0 + right * step, self.pointer.1 + down * step);
                // It goes on to the next screen, and stops where there's none.
                self.pointer = if self.screens.iter().any(|screen| screen.contains(to)) {
                    to
                } else {
                    (to.0.clamp(screen.x, screen.right() - 1), to.1.clamp(screen.y, screen.bottom() - 1))
                };
                Outcome::Pointer(self.pointer)
            }
            Input::Cancel => Outcome::Cancel,
            Input::Press | Input::Enter if !self.windows_only && self.from.is_none() => {
                self.from = Some(self.pointer);
                Outcome::Changed
            }
            Input::Press => Outcome::Nothing,
            Input::Enter if self.windows_only => self.click(),
            Input::Enter => self.marked().map_or(Outcome::Nothing, Outcome::Take),
            Input::Release => {
                if self.windows_only {
                    return self.click();
                }
                let Some(from) = self.from else { return Outcome::Nothing };
                let area = Area::between(from, self.pointer);
                if area.width > CLICK || area.height > CLICK {
                    return Outcome::Take(area);
                }
                self.click()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Area = Area { x: 0, y: 0, width: 1000, height: 800 };
    const RIGHT: Area = Area { x: 1000, y: 100, width: 500, height: 400 };
    const FRONT: Area = Area { x: 100, y: 100, width: 300, height: 200 };
    const BACK: Area = Area { x: 50, y: 50, width: 600, height: 500 };

    fn select(windows_only: bool) -> Select {
        Select { windows_only, screens: vec![LEFT, RIGHT], windows: vec![FRONT, BACK], pointer: (0, 0), from: None }
    }

    fn all(select: &mut Select, inputs: &[Input]) -> Outcome {
        inputs.iter().fold(Outcome::Nothing, |_, input| select.hear(*input))
    }

    #[test]
    fn a_drag_takes_its_area_across_screens() {
        let mut s = select(false);
        let last = all(&mut s, &[Input::Move((1200, 300)), Input::Press, Input::Move((900, 200))]);
        let area = Area { x: 900, y: 200, width: 301, height: 101 };
        assert_eq!((last, s.marked()), (Outcome::Changed, Some(area)));
        assert_eq!(s.hear(Input::Release), Outcome::Take(area));
    }

    #[test]
    fn a_click_takes_the_front_window_or_the_screen() {
        let (front, back) = (Outcome::Window(0), Outcome::Window(1));
        let screens = (Outcome::Take(LEFT), Outcome::Take(RIGHT));
        for (at, taken) in [((150, 150), front), ((60, 60), back), ((900, 700), screens.0), ((1400, 450), screens.1)] {
            for windows_only in [false, true] {
                let mut s = select(windows_only);
                let clicked = [Input::Move(at), Input::Press, Input::Move((at.0 + 1, at.1)), Input::Release];
                assert_eq!(all(&mut s, &clicked), taken, "{at:?}");
            }
        }
    }

    #[test]
    fn the_keys_alone_can_select() {
        let mut s = select(false);
        let keys = [Input::Move((10, 10)), Input::Enter, Input::Arrow(1, 0, true), Input::Arrow(0, 1, false)];
        assert_eq!(all(&mut s, &keys), Outcome::Pointer((20, 11)));
        assert_eq!(s.hear(Input::Enter), Outcome::Take(Area { x: 10, y: 10, width: 11, height: 2 }));
        assert_eq!(select(true).hear(Input::Cancel), Outcome::Cancel);
    }

    #[test]
    fn the_arrows_stay_on_the_screens() {
        let mut s = select(false);
        assert_eq!(s.hear(Input::Arrow(-1, 0, true)), Outcome::Pointer((0, 0)));
        s.pointer = (999, 300);
        assert_eq!(s.hear(Input::Arrow(1, 0, false)), Outcome::Pointer((1000, 300)), "on to the next one");
        s.pointer = (999, 50);
        assert_eq!(s.hear(Input::Arrow(1, 0, false)), Outcome::Pointer((999, 50)), "there's none beside it here");
    }

    #[test]
    fn a_window_is_marked_before_the_click() {
        let mut s = select(true);
        s.hear(Input::Move((150, 150)));
        assert_eq!(s.marked(), Some(FRONT));
        assert_eq!(select(false).marked(), None);
    }
}
