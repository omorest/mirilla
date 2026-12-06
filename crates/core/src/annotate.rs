//! Freehand annotations drawn over the shared region.
//!
//! Strokes are stored in **region-local logical points**, so they follow the region when it
//! moves. They're rasterised with tiny-skia into a transparent, premultiplied RGBA image
//! that each platform shows in a see-through window (which the capture includes, so the
//! call sees exactly what you draw).
//!
//! While drawing, only the new segment is rasterised; the full image is rebuilt only on
//! undo/clear/resize and while strokes are fading out.
//!
//! [`Persistence`] decides whether strokes stay until cleared or fade away a while after
//! they're drawn. Time is passed in (`now`), so the logic is deterministic and testable;
//! the UI calls [`Annotations::tick`] and sleeps until [`Annotations::next_wakeup`].

use std::time::{Duration, Instant};

use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke as SkStroke, Transform};

use crate::geometry::{Point, Size};
use crate::render::Color;

/// Ignore mouse samples closer than this (points) to the previous one.
const MIN_STEP: f64 = 1.0;
/// How long a stroke takes to fade out once its time is up.
pub const FADE_OUT: Duration = Duration::from_millis(600);
/// Redraw interval while something is fading (~60 fps).
const FADE_FRAME: Duration = Duration::from_millis(16);

/// What happens to strokes after they're drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Persistence {
    /// Stay until cleared.
    Permanent,
    /// Fade out `after` this long since the stroke was finished.
    Fade { after: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pen {
    pub color: Color,
    /// Stroke width in points.
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub pen: Pen,
    pub points: Vec<Point>,
    /// When the stroke was finished (`None` while drawing).
    pub ended_at: Option<Instant>,
}

/// A finished image: premultiplied RGBA8, `width * height * 4` bytes.
pub struct RgbaView<'a> {
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

pub struct Annotations {
    pen: Pen,
    persistence: Persistence,
    /// Strokes finished before this instant start their countdown from here (so switching
    /// to Fade doesn't make old strokes vanish at once).
    fade_since: Instant,
    /// Last known time, used when re-rendering outside `tick`.
    now: Instant,
    strokes: Vec<Stroke>,
    current: Option<Stroke>,
    size: Size,
    scale: f64,
    pixmap: Option<Pixmap>,
}

fn sk_paint(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
    p.anti_alias = true;
    p
}

fn sk_stroke(width: f64) -> SkStroke {
    SkStroke {
        width: width as f32,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..SkStroke::default()
    }
}

impl Annotations {
    pub fn new(pen: Pen) -> Self {
        let now = Instant::now();
        Self {
            pen,
            persistence: Persistence::Permanent,
            fade_since: now,
            now,
            strokes: Vec::new(),
            current: None,
            size: Size::default(),
            scale: 1.0,
            pixmap: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.current.is_none()
    }

    pub fn is_drawing(&self) -> bool {
        self.current.is_some()
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    pub fn persistence(&self) -> Persistence {
        self.persistence
    }

    /// Switch between permanent and fading strokes. Existing strokes start their countdown
    /// now when switching to Fade; switching to Permanent keeps whatever is visible.
    pub fn set_persistence(&mut self, persistence: Persistence, now: Instant) {
        if persistence == self.persistence {
            return;
        }
        self.persistence = persistence;
        self.fade_since = now;
        self.now = now;
        self.rerender();
    }

    /// Opacity (0..=1) of a finished stroke at `now`.
    fn opacity(&self, stroke: &Stroke, now: Instant) -> f32 {
        let (Persistence::Fade { after }, Some(ended)) = (self.persistence, stroke.ended_at) else {
            return 1.0;
        };
        let deadline = ended.max(self.fade_since) + after;
        if now <= deadline {
            return 1.0;
        }
        let t = (now - deadline).as_secs_f32() / FADE_OUT.as_secs_f32();
        (1.0 - t).clamp(0.0, 1.0)
    }

    /// Advance time: drop strokes that have faded out and re-render fading ones.
    /// Returns whether the image changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        self.now = now;
        if matches!(self.persistence, Persistence::Permanent) || self.strokes.is_empty() {
            return false;
        }
        let before = self.strokes.len();
        let fading = self.strokes.iter().any(|s| self.opacity(s, now) < 1.0);
        let strokes = std::mem::take(&mut self.strokes);
        self.strokes = strokes
            .into_iter()
            .filter(|s| self.opacity(s, now) > 0.0)
            .collect();
        let changed = fading || self.strokes.len() != before;
        if changed {
            self.rerender();
        }
        changed
    }

    /// When `tick` next needs to run, if ever (nothing to fade → `None`).
    pub fn next_wakeup(&self, now: Instant) -> Option<Instant> {
        let Persistence::Fade { after } = self.persistence else {
            return None;
        };
        self.strokes
            .iter()
            .filter_map(|s| s.ended_at)
            .map(|ended| {
                let deadline = ended.max(self.fade_since) + after;
                if now >= deadline {
                    now + FADE_FRAME
                } else {
                    deadline
                }
            })
            .min()
    }

    /// Canvas size (region size in points) and pixel density. Re-renders if changed.
    pub fn resize(&mut self, size: Size, scale: f64) {
        if size != self.size || scale != self.scale || self.pixmap.is_none() {
            self.size = size;
            self.scale = scale;
            self.rerender();
        }
    }

    pub fn begin(&mut self, p: Point) {
        self.current = Some(Stroke {
            pen: self.pen,
            points: vec![p],
            ended_at: None,
        });
        // A click without movement still leaves a dot.
        self.draw_segment(p, p);
    }

    /// Continue the current stroke. Returns whether the image changed.
    pub fn extend(&mut self, p: Point) -> bool {
        let Some(last) = self.current.as_ref().and_then(|s| s.points.last().copied()) else {
            return false;
        };
        if (p.x - last.x).hypot(p.y - last.y) < MIN_STEP {
            return false;
        }
        if let Some(s) = &mut self.current {
            s.points.push(p);
        }
        self.draw_segment(last, p);
        true
    }

    pub fn end(&mut self, now: Instant) {
        self.now = now;
        if let Some(mut s) = self.current.take() {
            s.ended_at = Some(now);
            self.strokes.push(s);
        }
    }

    /// Remove the last stroke. Returns whether anything changed.
    pub fn undo(&mut self) -> bool {
        self.current = None;
        let changed = self.strokes.pop().is_some();
        if changed {
            self.rerender();
        }
        changed
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
        self.current = None;
        self.rerender();
    }

    /// The current image (transparent where nothing is drawn).
    pub fn image(&self) -> Option<RgbaView<'_>> {
        self.pixmap.as_ref().map(|p| RgbaView {
            width: p.width(),
            height: p.height(),
            data: p.data(),
        })
    }

    fn transform(&self) -> Transform {
        Transform::from_scale(self.scale as f32, self.scale as f32)
    }

    fn draw_segment(&mut self, a: Point, b: Point) {
        let (pen, t) = (self.pen, self.transform());
        let Some(pixmap) = &mut self.pixmap else {
            return;
        };
        let mut pb = PathBuilder::new();
        pb.move_to(a.x as f32, a.y as f32);
        // A zero-length segment renders as a round dot thanks to the round cap.
        pb.line_to(b.x as f32 + 0.001, b.y as f32);
        if let Some(path) = pb.finish() {
            pixmap.stroke_path(&path, &sk_paint(pen.color), &sk_stroke(pen.width), t, None);
        }
    }

    fn rerender(&mut self) {
        let w = (self.size.width * self.scale).round().max(1.0) as u32;
        let h = (self.size.height * self.scale).round().max(1.0) as u32;
        self.pixmap = Pixmap::new(w, h);
        let t = self.transform();
        let now = self.now;
        let opacities: Vec<f32> = self
            .strokes
            .iter()
            .chain(&self.current)
            .map(|s| self.opacity(s, now))
            .collect();
        let Some(pixmap) = &mut self.pixmap else {
            return;
        };
        for (s, &alpha) in self.strokes.iter().chain(&self.current).zip(&opacities) {
            if alpha <= 0.0 {
                continue;
            }
            let mut pb = PathBuilder::new();
            let first = s.points[0];
            pb.move_to(first.x as f32, first.y as f32);
            if s.points.len() == 1 {
                pb.line_to(first.x as f32 + 0.001, first.y as f32);
            }
            for p in &s.points[1..] {
                pb.line_to(p.x as f32, p.y as f32);
            }
            if let Some(path) = pb.finish() {
                let mut paint = sk_paint(s.pen.color);
                paint.set_color_rgba8(
                    (s.pen.color >> 16) as u8,
                    (s.pen.color >> 8) as u8,
                    s.pen.color as u8,
                    (alpha * 255.0).round() as u8,
                );
                pixmap.stroke_path(&path, &paint, &sk_stroke(s.pen.width), t, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ann() -> Annotations {
        let mut a = Annotations::new(Pen {
            color: 0xFF0000,
            width: 4.0,
        });
        a.resize(Size::new(100.0, 50.0), 2.0);
        a
    }

    fn alpha_at(a: &Annotations, x: u32, y: u32) -> u8 {
        let img = a.image().unwrap();
        img.data[((y * img.width + x) * 4 + 3) as usize]
    }

    #[test]
    fn starts_transparent_at_pixel_size() {
        let a = ann();
        let img = a.image().unwrap();
        assert_eq!((img.width, img.height), (200, 100));
        assert!(img.data.iter().all(|&b| b == 0));
        assert!(a.is_empty());
    }

    #[test]
    fn drawing_paints_pixels() {
        let mut a = ann();
        a.begin(Point::new(10.0, 10.0));
        assert!(a.extend(Point::new(50.0, 10.0)));
        assert!(!a.extend(Point::new(50.2, 10.0))); // too close, ignored
        a.end(Instant::now());
        assert_eq!(alpha_at(&a, 60, 20), 255); // on the line (x=30pt,y=10pt)
        assert_eq!(alpha_at(&a, 60, 80), 0); // far below
        assert_eq!(a.strokes().len(), 1);
    }

    #[test]
    fn undo_and_clear() {
        let mut a = ann();
        for y in [10.0, 30.0] {
            a.begin(Point::new(10.0, y));
            a.extend(Point::new(90.0, y));
            a.end(Instant::now());
        }
        assert!(a.undo());
        assert_eq!(alpha_at(&a, 100, 60), 0); // second line gone
        assert_eq!(alpha_at(&a, 100, 20), 255); // first remains
        a.clear();
        assert!(a.is_empty());
        assert_eq!(alpha_at(&a, 100, 20), 0);
        assert!(!a.undo());
    }

    #[test]
    fn fade_mode_removes_strokes_after_timeout() {
        let t0 = Instant::now();
        let after = Duration::from_secs(10);
        let mut a = ann();
        a.set_persistence(Persistence::Fade { after }, t0);
        a.begin(Point::new(10.0, 10.0));
        a.extend(Point::new(90.0, 10.0));
        a.end(t0);

        assert_eq!(a.next_wakeup(t0), Some(t0 + after));
        assert!(!a.tick(t0 + Duration::from_secs(5))); // still fully visible
        assert_eq!(alpha_at(&a, 100, 20), 255);

        let mid = t0 + after + FADE_OUT / 2;
        assert!(a.tick(mid)); // fading
        let alpha = alpha_at(&a, 100, 20);
        assert!(alpha > 0 && alpha < 255, "alpha {alpha}");
        assert_eq!(a.next_wakeup(mid), Some(mid + FADE_FRAME));

        assert!(a.tick(t0 + after + FADE_OUT)); // gone
        assert!(a.is_empty());
        assert_eq!(alpha_at(&a, 100, 20), 0);
        assert_eq!(a.next_wakeup(t0 + after + FADE_OUT), None);
    }

    #[test]
    fn permanent_never_fades_and_switching_restarts_countdown() {
        let t0 = Instant::now();
        let mut a = ann();
        a.begin(Point::new(10.0, 10.0));
        a.extend(Point::new(90.0, 10.0));
        a.end(t0);
        assert_eq!(a.next_wakeup(t0), None);
        assert!(!a.tick(t0 + Duration::from_secs(3600)));
        assert!(!a.is_empty());

        // Switching to Fade an hour later: the old stroke gets the full 10 s from now.
        let t1 = t0 + Duration::from_secs(3600);
        let after = Duration::from_secs(10);
        a.set_persistence(Persistence::Fade { after }, t1);
        assert_eq!(a.next_wakeup(t1), Some(t1 + after));
        assert!(!a.tick(t1 + Duration::from_secs(9)));
        assert!(!a.is_empty());
    }

    #[test]
    fn resize_keeps_strokes() {
        let mut a = ann();
        a.begin(Point::new(10.0, 10.0));
        a.extend(Point::new(40.0, 10.0));
        a.end(Instant::now());
        a.resize(Size::new(200.0, 100.0), 2.0);
        assert_eq!(a.image().unwrap().width, 400);
        assert_eq!(alpha_at(&a, 50, 20), 255);
    }
}
