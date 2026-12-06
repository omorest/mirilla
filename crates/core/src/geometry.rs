//! Geometry primitives shared by every platform.
//!
//! Two coordinate spaces are used throughout the app:
//! - **Logical points** (`Point`, `Size`, `Rect`, `f64`): what the OS uses for window
//!   positions and what the user sees. A Retina display of 1512x982 points has 3024x1964 pixels.
//! - **Physical pixels** (`PixelRect`, `u32`): what lives in frame buffers.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn from_origin_size(origin: Point, size: Size) -> Self {
        Self::new(origin.x, origin.y, size.width, size.height)
    }

    /// Normalised rectangle spanned by two arbitrary corners (drag start/end).
    pub fn from_corners(a: Point, b: Point) -> Self {
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        Self::new(x, y, (a.x - b.x).abs(), (a.y - b.y).abs())
    }

    pub fn origin(&self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Intersection with `bounds`; empty (zero-sized) if they don't overlap.
    pub fn clamp_to(&self, bounds: &Rect) -> Rect {
        let x = self.x.max(bounds.x);
        let y = self.y.max(bounds.y);
        let r = self.right().min(bounds.right());
        let b = self.bottom().min(bounds.bottom());
        Rect::new(x, y, (r - x).max(0.0), (b - y).max(0.0))
    }

    pub fn translate(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    pub fn scale(&self, factor: f64) -> Rect {
        Rect::new(
            self.x * factor,
            self.y * factor,
            self.width * factor,
            self.height * factor,
        )
    }

    /// Snap to whole logical points so that `points * scale` lands on whole pixels
    /// for integer scale factors (1x, 2x). Avoids blurry half-pixel captures.
    pub fn snap(&self) -> Rect {
        let x = self.x.round();
        let y = self.y.round();
        Rect::new(
            x,
            y,
            (self.right().round() - x).max(0.0),
            (self.bottom().round() - y).max(0.0),
        )
    }

    /// Convert to a pixel rectangle at the given scale factor.
    pub fn to_pixels(&self, scale: f64) -> PixelRect {
        let s = self.scale(scale);
        let x = s.x.round().max(0.0);
        let y = s.y.round().max(0.0);
        PixelRect {
            x: x as u32,
            y: y as u32,
            width: (s.right().round() - x).max(0.0) as u32,
            height: (s.bottom().round() - y).max(0.0) as u32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl PixelRect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Clip to a `width x height` buffer.
    pub fn clip(&self, width: u32, height: u32) -> PixelRect {
        let x = self.x.min(width);
        let y = self.y.min(height);
        PixelRect {
            x,
            y,
            width: self.width.min(width - x),
            height: self.height.min(height - y),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Four thin rectangles framing `region` from the outside (top, bottom, left, right).
/// Used to draw the "you are sharing this" indicator without covering the content.
pub fn border_strips(region: &Rect, thickness: f64) -> [Rect; 4] {
    let t = thickness;
    [
        Rect::new(region.x - t, region.y - t, region.width + 2.0 * t, t),
        Rect::new(region.x - t, region.bottom(), region.width + 2.0 * t, t),
        Rect::new(region.x - t, region.y, t, region.height),
        Rect::new(region.right(), region.y, t, region.height),
    ]
}

/// Largest rectangle with `src`'s aspect ratio that fits centred inside `dst` (letterboxing).
pub fn fit_aspect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> PixelRect {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return PixelRect::default();
    }
    // Compare src_w/src_h with dst_w/dst_h using integer cross-multiplication.
    let (w, h) = if (src_w as u64) * (dst_h as u64) >= (dst_w as u64) * (src_h as u64) {
        let h = ((dst_w as u64 * src_h as u64) / src_w as u64).max(1) as u32;
        (dst_w, h)
    } else {
        let w = ((dst_h as u64 * src_w as u64) / src_h as u64).max(1) as u32;
        (w, dst_h)
    };
    PixelRect::new((dst_w - w) / 2, (dst_h - h) / 2, w, h)
}

/// Size of the output window: the region at 1:1, shrunk (keeping aspect) if it exceeds `max`.
pub fn output_window_size(region: Size, max: Size) -> Size {
    let k = (max.width / region.width)
        .min(max.height / region.height)
        .min(1.0);
    Size::new((region.width * k).round(), (region.height * k).round())
}

/// Where to put the output window so it doesn't cover the shared region.
///
/// Tries right, left, below and above the region (with `gap`), keeping the window inside
/// `screen`. Falls back to the screen corner farthest from the region's centre.
pub fn place_output_window(screen: &Rect, region: &Rect, window: Size, gap: f64) -> Point {
    let candidates = [
        Point::new(region.right() + gap, region.y),
        Point::new(region.x - gap - window.width, region.y),
        Point::new(region.x, region.bottom() + gap),
        Point::new(region.x, region.y - gap - window.height),
    ];
    for p in candidates {
        // Slide along the edge to stay on screen, then check it still avoids the region.
        let x =
            p.x.clamp(screen.x, (screen.right() - window.width).max(screen.x));
        let y =
            p.y.clamp(screen.y, (screen.bottom() - window.height).max(screen.y));
        let r = Rect::from_origin_size(Point::new(x, y), window);
        if screen.contains_rect(&r) && !r.intersects(region) {
            return Point::new(x, y);
        }
    }
    let cx = region.x + region.width / 2.0;
    let cy = region.y + region.height / 2.0;
    let x = if cx > screen.x + screen.width / 2.0 {
        screen.x + gap
    } else {
        screen.right() - window.width - gap
    };
    let y = if cy > screen.y + screen.height / 2.0 {
        screen.y + gap
    } else {
        screen.bottom() - window.height - gap
    };
    Point::new(x.max(screen.x), y.max(screen.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_normalise() {
        let r = Rect::from_corners(Point::new(50.0, 80.0), Point::new(10.0, 20.0));
        assert_eq!(r, Rect::new(10.0, 20.0, 40.0, 60.0));
    }

    #[test]
    fn clamp_outside_is_empty() {
        let b = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert!(Rect::new(200.0, 0.0, 10.0, 10.0).clamp_to(&b).is_empty());
        assert_eq!(
            Rect::new(-10.0, 90.0, 30.0, 30.0).clamp_to(&b),
            Rect::new(0.0, 90.0, 20.0, 10.0)
        );
    }

    #[test]
    fn retina_pixels() {
        let p = Rect::new(10.0, 20.0, 300.0, 200.0).to_pixels(2.0);
        assert_eq!(p, PixelRect::new(20, 40, 600, 400));
    }

    #[test]
    fn letterbox() {
        assert_eq!(
            fit_aspect(200, 100, 400, 400),
            PixelRect::new(0, 100, 400, 200)
        );
        assert_eq!(
            fit_aspect(100, 200, 400, 400),
            PixelRect::new(100, 0, 200, 400)
        );
        assert_eq!(
            fit_aspect(300, 200, 300, 200),
            PixelRect::new(0, 0, 300, 200)
        );
    }

    #[test]
    fn output_size_shrinks_only() {
        let max = Size::new(800.0, 600.0);
        assert_eq!(
            output_window_size(Size::new(400.0, 300.0), max),
            Size::new(400.0, 300.0)
        );
        assert_eq!(
            output_window_size(Size::new(1600.0, 600.0), max),
            Size::new(800.0, 300.0)
        );
    }

    #[test]
    fn placement_avoids_region() {
        let screen = Rect::new(0.0, 0.0, 1500.0, 1000.0);
        let region = Rect::new(100.0, 100.0, 500.0, 400.0);
        let win = Size::new(500.0, 400.0);
        let p = place_output_window(&screen, &region, win, 16.0);
        let r = Rect::from_origin_size(p, win);
        assert!(screen.contains_rect(&r));
        assert!(!r.intersects(&region));
    }

    #[test]
    fn border_is_outside() {
        let region = Rect::new(10.0, 10.0, 100.0, 50.0);
        for s in border_strips(&region, 3.0) {
            assert!(!s.intersects(&region));
        }
    }
}
