//! Region selection, independent of any UI toolkit.
//!
//! The overlay opens with a rectangle already on screen. The user can:
//! - drag inside it to **move** it,
//! - drag an edge or corner handle to **resize** it,
//! - drag outside it to **draw** a new one,
//! - press the ✓ button (or Enter) to **confirm**, the ✕ button (or Esc) to cancel.
//!
//! All coordinates are display-local logical points.

use crate::geometry::{Point, Rect, Size};

/// Grab tolerance around edges, in points.
pub const HANDLE_GRAB: f64 = 8.0;
/// Visual size of the square handles, in points.
pub const HANDLE_SIZE: f64 = 8.0;
/// Size of the confirm (✓) and cancel (✕) buttons, in points.
pub const BUTTON_SIZE: Size = Size::new(44.0, 30.0);
const BUTTON_GAP: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::NW,
        Handle::N,
        Handle::NE,
        Handle::E,
        Handle::SE,
        Handle::S,
        Handle::SW,
        Handle::W,
    ];

    fn moves_left(self) -> bool {
        matches!(self, Handle::W | Handle::NW | Handle::SW)
    }
    fn moves_right(self) -> bool {
        matches!(self, Handle::E | Handle::NE | Handle::SE)
    }
    fn moves_top(self) -> bool {
        matches!(self, Handle::N | Handle::NE | Handle::NW)
    }
    fn moves_bottom(self) -> bool {
        matches!(self, Handle::S | Handle::SE | Handle::SW)
    }

    /// Centre of the handle on `r`.
    pub fn anchor(self, r: &Rect) -> Point {
        let cx = r.x + r.width / 2.0;
        let cy = r.y + r.height / 2.0;
        let x = if self.moves_left() {
            r.x
        } else if self.moves_right() {
            r.right()
        } else {
            cx
        };
        let y = if self.moves_top() {
            r.y
        } else if self.moves_bottom() {
            r.bottom()
        } else {
            cy
        };
        Point::new(x, y)
    }
}

/// What is under a point. The UI maps this to a cursor shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Empty area: dragging draws a new rectangle.
    Outside,
    /// Inside the rectangle: dragging moves it.
    Inside,
    Handle(Handle),
    ConfirmButton,
    CancelButton,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SelectionInput {
    Press(Point),
    Move(Point),
    Release(Point),
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SelectionOutcome {
    /// Still editing; redraw.
    Pending,
    Confirmed(Rect),
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Creating { anchor: Point, previous: Rect },
    Moving { offset: Point },
    Resizing { handle: Handle },
    PressingConfirm,
    PressingCancel,
}

/// What dragging is allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditMode {
    /// Initial selection: move, resize, draw a new one, confirm with ✓.
    #[default]
    Free,
    /// While sharing, "Move" tool: dragging anywhere inside moves the region.
    Move,
    /// While sharing, "Resize" tool: only edges and corners respond.
    Resize,
}

#[derive(Debug, Clone)]
pub struct Selection {
    bounds: Rect,
    min_size: f64,
    rect: Rect,
    drag: Option<Drag>,
    mode: EditMode,
}

/// Default rectangle: centred, half the display width, 16:9, never bigger than the display.
pub fn default_rect(bounds: &Rect) -> Rect {
    let w = (bounds.width * 0.5).round();
    let h = (w * 9.0 / 16.0).min(bounds.height * 0.8).round();
    Rect::new(
        (bounds.x + (bounds.width - w) / 2.0).round(),
        (bounds.y + (bounds.height - h) / 2.0).round(),
        w,
        h,
    )
}

/// The ✕ (cancel) and ✓ (confirm) buttons, side by side, right-aligned with the
/// rectangle: under its bottom-right corner, else above its top-right, else inside its
/// bottom-right corner. Always kept within `bounds` horizontally.
pub fn control_buttons_rect(rect: &Rect, bounds: &Rect) -> (Rect, Rect) {
    let s = BUTTON_SIZE;
    let group = 2.0 * s.width + BUTTON_GAP;
    let x = (rect.right() - group).clamp(bounds.x, (bounds.right() - group).max(bounds.x));
    let below = rect.bottom() + BUTTON_GAP;
    let above = rect.y - BUTTON_GAP - s.height;
    let y = if below + s.height <= bounds.bottom() {
        below
    } else if above >= bounds.y {
        above
    } else {
        rect.bottom() - s.height - BUTTON_GAP
    };
    (
        Rect::new(x, y, s.width, s.height),
        Rect::new(x + s.width + BUTTON_GAP, y, s.width, s.height),
    )
}

fn contains(r: &Rect, p: Point) -> bool {
    p.x >= r.x && p.x <= r.right() && p.y >= r.y && p.y <= r.bottom()
}

impl Selection {
    /// Start with `initial` (e.g. the last region used) or a centred default.
    pub fn new(bounds: Rect, min_size: f64, initial: Option<Rect>) -> Self {
        let rect = initial
            .map(|r| r.clamp_to(&bounds))
            .filter(|r| r.width >= min_size && r.height >= min_size)
            .unwrap_or_else(|| default_rect(&bounds));
        Self {
            bounds,
            min_size,
            rect,
            drag: None,
            mode: EditMode::Free,
        }
    }

    pub fn with_mode(mut self, mode: EditMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn mode(&self) -> EditMode {
        self.mode
    }

    /// Replace the rectangle (e.g. when the region changed elsewhere). Ignored mid-drag.
    pub fn set_rect(&mut self, rect: Rect) {
        if self.drag.is_none() {
            self.rect = rect.clamp_to(&self.bounds);
        }
    }

    pub fn set_mode(&mut self, mode: EditMode) {
        self.mode = mode;
        self.drag = None;
    }

    pub fn rect(&self) -> Rect {
        self.rect.snap()
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether handles and the ✓ button should be drawn in [`EditMode::Free`]
    /// (hidden while drawing a new rectangle).
    pub fn show_controls(&self) -> bool {
        self.mode == EditMode::Free && !matches!(self.drag, Some(Drag::Creating { .. }))
    }

    pub fn confirm_button(&self) -> Rect {
        control_buttons_rect(&self.rect(), &self.bounds).1
    }

    pub fn cancel_button(&self) -> Rect {
        control_buttons_rect(&self.rect(), &self.bounds).0
    }

    /// Visual handle squares.
    pub fn handle_rects(&self) -> [Rect; 8] {
        let r = self.rect();
        Handle::ALL.map(|h| {
            let c = h.anchor(&r);
            Rect::new(
                c.x - HANDLE_SIZE / 2.0,
                c.y - HANDLE_SIZE / 2.0,
                HANDLE_SIZE,
                HANDLE_SIZE,
            )
        })
    }

    /// What is under `p`; also what a drag starting there would do.
    pub fn hit_test(&self, p: Point) -> Hit {
        if let Some(drag) = self.drag {
            return match drag {
                Drag::Creating { .. } => Hit::Outside,
                Drag::Moving { .. } => Hit::Inside,
                Drag::Resizing { handle } => Hit::Handle(handle),
                Drag::PressingConfirm => Hit::ConfirmButton,
                Drag::PressingCancel => Hit::CancelButton,
            };
        }
        if self.mode == EditMode::Free {
            if contains(&self.confirm_button(), p) {
                return Hit::ConfirmButton;
            }
            if contains(&self.cancel_button(), p) {
                return Hit::CancelButton;
            }
        }
        let r = self.rect;
        if self.mode == EditMode::Move {
            return if contains(&r, p) {
                Hit::Inside
            } else {
                Hit::Outside
            };
        }
        let g = HANDLE_GRAB;
        let near_x = p.x >= r.x - g && p.x <= r.right() + g;
        let near_y = p.y >= r.y - g && p.y <= r.bottom() + g;
        if near_x && near_y {
            let l = (p.x - r.x).abs() <= g;
            let rt = (p.x - r.right()).abs() <= g;
            let t = (p.y - r.y).abs() <= g;
            let b = (p.y - r.bottom()).abs() <= g;
            let handle = match (l, rt, t, b) {
                (true, _, true, _) => Some(Handle::NW),
                (_, true, true, _) => Some(Handle::NE),
                (true, _, _, true) => Some(Handle::SW),
                (_, true, _, true) => Some(Handle::SE),
                (true, ..) => Some(Handle::W),
                (_, true, ..) => Some(Handle::E),
                (_, _, true, _) => Some(Handle::N),
                (.., true) => Some(Handle::S),
                _ => None,
            };
            if let Some(h) = handle {
                return Hit::Handle(h);
            }
            if self.mode == EditMode::Free && contains(&r, p) {
                return Hit::Inside;
            }
        }
        Hit::Outside
    }

    pub fn handle(&mut self, input: SelectionInput) -> SelectionOutcome {
        match input {
            SelectionInput::Press(p) => {
                self.drag = match self.hit_test(p) {
                    Hit::ConfirmButton => Some(Drag::PressingConfirm),
                    Hit::CancelButton => Some(Drag::PressingCancel),
                    Hit::Handle(handle) => Some(Drag::Resizing { handle }),
                    Hit::Inside => Some(Drag::Moving {
                        offset: Point::new(p.x - self.rect.x, p.y - self.rect.y),
                    }),
                    Hit::Outside if self.mode == EditMode::Free => Some(Drag::Creating {
                        anchor: p,
                        previous: self.rect,
                    }),
                    Hit::Outside => None,
                };
            }
            SelectionInput::Move(p) => self.drag_to(p),
            SelectionInput::Release(p) => {
                self.drag_to(p);
                match self.drag.take() {
                    // Buttons act on release, and only if still over them (like real buttons).
                    Some(Drag::PressingConfirm) if contains(&self.confirm_button(), p) => {
                        return self.handle(SelectionInput::Confirm);
                    }
                    Some(Drag::PressingCancel) if contains(&self.cancel_button(), p) => {
                        return SelectionOutcome::Cancelled;
                    }
                    // A click or tiny drag outside doesn't throw the current rectangle away.
                    Some(Drag::Creating { previous, .. })
                        if self.rect.width < self.min_size || self.rect.height < self.min_size =>
                    {
                        self.rect = previous;
                    }
                    _ => {}
                }
            }
            SelectionInput::Confirm => {
                let r = self.rect();
                if r.width >= self.min_size && r.height >= self.min_size {
                    return SelectionOutcome::Confirmed(r);
                }
            }
            SelectionInput::Cancel => return SelectionOutcome::Cancelled,
        }
        SelectionOutcome::Pending
    }

    fn drag_to(&mut self, p: Point) {
        let b = self.bounds;
        let p = Point::new(p.x.clamp(b.x, b.right()), p.y.clamp(b.y, b.bottom()));
        match self.drag {
            Some(Drag::Creating { anchor, .. }) => {
                self.rect = Rect::from_corners(anchor, p).clamp_to(&b);
            }
            Some(Drag::Moving { offset }) => {
                let r = self.rect;
                self.rect.x = (p.x - offset.x).clamp(b.x, b.right() - r.width);
                self.rect.y = (p.y - offset.y).clamp(b.y, b.bottom() - r.height);
            }
            Some(Drag::Resizing { handle }) => {
                let m = self.min_size;
                let r = self.rect;
                let (mut l, mut t, mut rt, mut bt) = (r.x, r.y, r.right(), r.bottom());
                if handle.moves_left() {
                    l = p.x.min(rt - m);
                }
                if handle.moves_right() {
                    rt = p.x.max(l + m);
                }
                if handle.moves_top() {
                    t = p.y.min(bt - m);
                }
                if handle.moves_bottom() {
                    bt = p.y.max(t + m);
                }
                self.rect = Rect::new(l, t, rt - l, bt - t).clamp_to(&b);
            }
            Some(Drag::PressingConfirm | Drag::PressingCancel) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Rect = Rect::new(0.0, 0.0, 1000.0, 800.0);

    fn sel(r: Rect) -> Selection {
        Selection::new(B, 20.0, Some(r))
    }

    fn drag(s: &mut Selection, from: (f64, f64), to: (f64, f64)) -> SelectionOutcome {
        s.handle(SelectionInput::Press(Point::new(from.0, from.1)));
        s.handle(SelectionInput::Move(Point::new(to.0, to.1)));
        s.handle(SelectionInput::Release(Point::new(to.0, to.1)))
    }

    #[test]
    fn starts_with_default_rect() {
        let s = Selection::new(B, 20.0, None);
        assert_eq!(s.rect(), Rect::new(250.0, 260.0, 500.0, 281.0));
    }

    #[test]
    fn moves_inside_and_stays_in_bounds() {
        let mut s = sel(Rect::new(100.0, 100.0, 200.0, 100.0));
        assert_eq!(
            drag(&mut s, (150.0, 150.0), (250.0, 200.0)),
            SelectionOutcome::Pending
        );
        assert_eq!(s.rect(), Rect::new(200.0, 150.0, 200.0, 100.0));
        drag(&mut s, (300.0, 200.0), (5000.0, 5000.0));
        assert_eq!(s.rect(), Rect::new(800.0, 700.0, 200.0, 100.0));
    }

    #[test]
    fn resizes_from_corner_with_min_size() {
        let mut s = sel(Rect::new(100.0, 100.0, 200.0, 100.0));
        assert_eq!(
            s.hit_test(Point::new(300.0, 200.0)),
            Hit::Handle(Handle::SE)
        );
        drag(&mut s, (300.0, 200.0), (400.0, 260.0));
        assert_eq!(s.rect(), Rect::new(100.0, 100.0, 300.0, 160.0));
        drag(&mut s, (400.0, 260.0), (0.0, 0.0)); // collapses to the minimum, not inverted
        assert_eq!(s.rect(), Rect::new(100.0, 100.0, 20.0, 20.0));
    }

    #[test]
    fn edge_handle_only_moves_one_side() {
        let mut s = sel(Rect::new(100.0, 100.0, 200.0, 100.0));
        assert_eq!(s.hit_test(Point::new(100.0, 150.0)), Hit::Handle(Handle::W));
        drag(&mut s, (100.0, 150.0), (50.0, 300.0));
        assert_eq!(s.rect(), Rect::new(50.0, 100.0, 250.0, 100.0));
    }

    #[test]
    fn drawing_outside_replaces_rect() {
        let mut s = sel(Rect::new(100.0, 100.0, 200.0, 100.0));
        drag(&mut s, (600.0, 500.0), (500.0, 400.0));
        assert_eq!(s.rect(), Rect::new(500.0, 400.0, 100.0, 100.0));
    }

    #[test]
    fn click_outside_keeps_rect() {
        let r = Rect::new(100.0, 100.0, 200.0, 100.0);
        let mut s = sel(r);
        drag(&mut s, (600.0, 500.0), (603.0, 502.0));
        assert_eq!(s.rect(), r);
    }

    #[test]
    fn confirm_via_button_or_key() {
        let r = Rect::new(100.0, 100.0, 200.0, 100.0);
        let mut s = sel(r);
        let b = s.confirm_button();
        let c = (b.x + 5.0, b.y + 5.0);
        assert_eq!(s.hit_test(Point::new(c.0, c.1)), Hit::ConfirmButton);
        assert_eq!(drag(&mut s, c, c), SelectionOutcome::Confirmed(r));
        assert_eq!(
            s.handle(SelectionInput::Confirm),
            SelectionOutcome::Confirmed(r)
        );
    }

    #[test]
    fn cancel_via_button() {
        let r = Rect::new(100.0, 100.0, 200.0, 100.0);
        let mut s = sel(r);
        let b = s.cancel_button();
        let c = (b.x + 5.0, b.y + 5.0);
        assert_eq!(s.hit_test(Point::new(c.0, c.1)), Hit::CancelButton);
        assert_eq!(drag(&mut s, c, c), SelectionOutcome::Cancelled);
        // Pressing and sliding off the button does nothing.
        let mut s = sel(r);
        assert_eq!(drag(&mut s, c, (900.0, 700.0)), SelectionOutcome::Pending);
        assert_eq!(s.rect(), r);
    }

    #[test]
    fn buttons_sit_side_by_side_without_overlap() {
        let r = Rect::new(100.0, 100.0, 200.0, 100.0);
        let (cancel, confirm) = control_buttons_rect(&r, &B);
        assert!(cancel.right() < confirm.x);
        assert_eq!(confirm.right(), r.right());
        assert_eq!(cancel.y, confirm.y);
    }

    #[test]
    fn buttons_fall_back_when_no_room_below_and_stay_on_screen() {
        let r = Rect::new(100.0, 700.0, 200.0, 100.0);
        let (cancel, confirm) = control_buttons_rect(&r, &B);
        assert!(B.contains_rect(&cancel) && B.contains_rect(&confirm));
        assert!(confirm.bottom() <= r.y);
        // Tiny region at the left edge: the group is pushed right to stay visible.
        let (cancel, _) = control_buttons_rect(&Rect::new(0.0, 100.0, 30.0, 30.0), &B);
        assert!(cancel.x >= 0.0);
    }

    #[test]
    fn move_mode_only_moves() {
        let mut s = sel(Rect::new(100.0, 100.0, 200.0, 100.0)).with_mode(EditMode::Move);
        // Edges move too (no resizing), outside does nothing.
        assert_eq!(s.hit_test(Point::new(300.0, 200.0)), Hit::Inside);
        drag(&mut s, (600.0, 600.0), (700.0, 700.0));
        assert_eq!(s.rect(), Rect::new(100.0, 100.0, 200.0, 100.0));
        drag(&mut s, (300.0, 200.0), (350.0, 250.0));
        assert_eq!(s.rect(), Rect::new(150.0, 150.0, 200.0, 100.0));
        assert!(!s.show_controls());
    }

    #[test]
    fn resize_mode_ignores_inside() {
        let mut s = sel(Rect::new(100.0, 100.0, 200.0, 100.0)).with_mode(EditMode::Resize);
        drag(&mut s, (200.0, 150.0), (250.0, 200.0));
        assert_eq!(s.rect(), Rect::new(100.0, 100.0, 200.0, 100.0));
        drag(&mut s, (300.0, 150.0), (350.0, 150.0));
        assert_eq!(s.rect(), Rect::new(100.0, 100.0, 250.0, 100.0));
        assert_eq!(
            s.handle(SelectionInput::Confirm),
            SelectionOutcome::Confirmed(s.rect())
        );
    }

    #[test]
    fn initial_rect_is_clamped() {
        let s = Selection::new(B, 20.0, Some(Rect::new(900.0, 700.0, 500.0, 500.0)));
        assert_eq!(s.rect(), Rect::new(900.0, 700.0, 100.0, 100.0));
    }
}
