//! Anti-aliased vector drawing (icons, rounded buttons, round handles) on top of our
//! `0x00RRGGBB` buffers, using `tiny-skia` + `resvg` (pure Rust, same on every OS).
//!
//! Only the touched area is converted to a tiny-skia pixmap and back, so drawing a small
//! button on a full-screen overlay stays cheap.

use std::cell::RefCell;
use std::collections::HashMap;

use resvg::usvg::Tree;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use crate::geometry::PixelRect;
use crate::render::Color;

/// UI icons from [Lucide](https://lucide.dev) (ISC licence, see `assets/icons/LICENSE-lucide.txt`),
/// embedded as SVG and rendered with resvg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Dots,
    Move,
    Resize,
    Stop,
    Check,
    Pencil,
    Trash,
    Pin,
    Timer,
}

impl Icon {
    fn svg(self) -> &'static str {
        match self {
            Icon::Dots => include_str!("../assets/icons/ellipsis.svg"),
            Icon::Move => include_str!("../assets/icons/move.svg"),
            Icon::Resize => include_str!("../assets/icons/maximize-2.svg"),
            Icon::Stop => include_str!("../assets/icons/x.svg"),
            Icon::Check => include_str!("../assets/icons/check.svg"),
            Icon::Pencil => include_str!("../assets/icons/pencil.svg"),
            Icon::Trash => include_str!("../assets/icons/trash-2.svg"),
            Icon::Pin => include_str!("../assets/icons/pin.svg"),
            Icon::Timer => include_str!("../assets/icons/timer.svg"),
        }
    }
}

thread_local! {
    /// Parsed icons, per colour (icons use `stroke="currentColor"`).
    static ICONS: RefCell<HashMap<(Icon, Color), Option<Tree>>> = RefCell::new(HashMap::new());
}

fn with_icon_tree(icon: Icon, color: Color, f: impl FnOnce(&Tree)) {
    ICONS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let tree = cache.entry((icon, color)).or_insert_with(|| {
            let svg = icon.svg().replace("currentColor", &format!("#{color:06x}"));
            Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()
        });
        if let Some(tree) = tree {
            f(tree);
        }
    });
}

/// Draws in **buffer pixel coordinates** inside [`paint`].
pub struct Painter {
    pixmap: Pixmap,
    transform: Transform,
}

fn paint_of(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
    p.anti_alias = true;
    p
}

/// Append a closed rounded rectangle to `pb` (`r` clamped to half the shortest side).
fn add_round_rect(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // Cubic approximation of a quarter circle.
    let k = r * 0.552_284_8;
    let (x1, y1) = (x + w, y + h);
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
}

/// Rounded rectangle path.
fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    add_round_rect(&mut pb, x, y, w, h, r);
    pb.finish()
}

/// A rounded ring filling a `width x height` image: its outer edge follows the image edges
/// with radius `radius + thickness`, its inner edge is inset by `thickness` with `radius`.
/// Returns premultiplied RGBA (`width * height * 4` bytes), transparent inside and outside.
/// Used for the "you are sharing this" border.
pub fn rounded_frame(
    width: u32,
    height: u32,
    thickness: f64,
    radius: f64,
    color: Color,
) -> Vec<u8> {
    let Some(mut pixmap) = Pixmap::new(width.max(1), height.max(1)) else {
        return vec![0; width as usize * height as usize * 4];
    };
    let (w, h, t, r) = (width as f32, height as f32, thickness as f32, radius as f32);
    let mut pb = PathBuilder::new();
    add_round_rect(&mut pb, 0.0, 0.0, w, h, r + t);
    if w > 2.0 * t && h > 2.0 * t {
        add_round_rect(&mut pb, t, t, w - 2.0 * t, h - 2.0 * t, r);
    }
    if let Some(path) = pb.finish() {
        pixmap.fill_path(
            &path,
            &paint_of(color),
            FillRule::EvenOdd,
            Transform::identity(),
            None,
        );
    }
    pixmap.take()
}

impl Painter {
    pub fn fill_round_rect(&mut self, rect: PixelRect, radius: f64, color: Color) {
        let path = round_rect(
            rect.x as f32,
            rect.y as f32,
            rect.width as f32,
            rect.height as f32,
            radius as f32,
        );
        if let Some(path) = path {
            self.pixmap.fill_path(
                &path,
                &paint_of(color),
                FillRule::Winding,
                self.transform,
                None,
            );
        }
    }

    /// Outline a rounded rectangle; the stroke stays inside `rect`.
    pub fn stroke_round_rect(&mut self, rect: PixelRect, radius: f64, width: f64, color: Color) {
        let half = (width / 2.0) as f32;
        let path = round_rect(
            rect.x as f32 + half,
            rect.y as f32 + half,
            rect.width as f32 - 2.0 * half,
            rect.height as f32 - 2.0 * half,
            (radius as f32 - half).max(0.0),
        );
        if let Some(path) = path {
            self.stroke(&path, width, color);
        }
    }

    pub fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: Color) {
        if let Some(path) = PathBuilder::from_circle(cx as f32, cy as f32, r as f32) {
            self.pixmap.fill_path(
                &path,
                &paint_of(color),
                FillRule::Winding,
                self.transform,
                None,
            );
        }
    }

    pub fn stroke_circle(&mut self, cx: f64, cy: f64, r: f64, width: f64, color: Color) {
        if let Some(path) = PathBuilder::from_circle(cx as f32, cy as f32, r as f32) {
            self.stroke(&path, width, color);
        }
    }

    fn stroke(&mut self, path: &Path, width: f64, color: Color) {
        let stroke = Stroke {
            width: width as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(path, &paint_of(color), &stroke, self.transform, None);
    }

    /// Draw `icon` centred in `rect` (pixels), sized to 60% of the rect.
    pub fn icon(&mut self, rect: PixelRect, icon: Icon, color: Color) {
        let size = rect.width.min(rect.height) as f32 * 0.6;
        let ox = rect.x as f32 + (rect.width as f32 - size) / 2.0;
        let oy = rect.y as f32 + (rect.height as f32 - size) / 2.0;
        with_icon_tree(icon, color, |tree| {
            let k = size / tree.size().width();
            let t = self.transform.pre_translate(ox, oy).pre_scale(k, k);
            resvg::render(tree, t, &mut self.pixmap.as_mut());
        });
    }
}

/// Run `draw` over `area` of `dst` (a `width x height` buffer). Coordinates passed to the
/// painter are buffer pixels; anything outside `area` is clipped.
pub fn paint(
    dst: &mut [Color],
    width: u32,
    height: u32,
    area: PixelRect,
    draw: impl FnOnce(&mut Painter),
) {
    let a = area.clip(width, height);
    let Some(mut pixmap) = Pixmap::new(a.width, a.height) else {
        return;
    };
    // Load the background (opaque, so premultiplied == straight).
    for (y, row) in pixmap
        .data_mut()
        .chunks_exact_mut(a.width as usize * 4)
        .enumerate()
    {
        let start = (a.y as usize + y) * width as usize + a.x as usize;
        for (px, &c) in row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&dst[start..start + a.width as usize])
        {
            *px = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
        }
    }
    let mut painter = Painter {
        pixmap,
        transform: Transform::from_translate(-(a.x as f32), -(a.y as f32)),
    };
    draw(&mut painter);
    for (y, row) in painter
        .pixmap
        .data()
        .chunks_exact(a.width as usize * 4)
        .enumerate()
    {
        let start = (a.y as usize + y) * width as usize + a.x as usize;
        for (c, px) in dst[start..start + a.width as usize]
            .iter_mut()
            .zip(row.as_chunks::<4>().0)
        {
            *c = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | px[2] as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_is_antialiased() {
        let mut dst = vec![0u32; 20 * 20];
        paint(&mut dst, 20, 20, PixelRect::new(0, 0, 20, 20), |p| {
            p.fill_circle(10.0, 10.0, 6.0, 0xFFFFFF)
        });
        assert_eq!(dst[10 * 20 + 10], 0xFFFFFF); // centre fully covered
        assert_eq!(dst[0], 0); // corner untouched
        // Some edge pixel is partially covered (grey), i.e. smooth edges.
        assert!(dst.iter().any(|&c| c != 0 && c != 0xFFFFFF));
    }

    #[test]
    fn all_icons_parse_and_draw() {
        for icon in [
            Icon::Dots,
            Icon::Move,
            Icon::Resize,
            Icon::Stop,
            Icon::Check,
        ] {
            let mut dst = vec![0u32; 32 * 32];
            paint(&mut dst, 32, 32, PixelRect::new(0, 0, 32, 32), |p| {
                p.icon(PixelRect::new(0, 0, 32, 32), icon, 0xFFFFFF)
            });
            assert!(dst.iter().any(|&c| c != 0), "{icon:?} drew nothing");
        }
    }

    #[test]
    fn only_area_is_touched() {
        let mut dst = vec![7u32; 10 * 10];
        paint(&mut dst, 10, 10, PixelRect::new(2, 2, 3, 3), |p| {
            p.fill_round_rect(PixelRect::new(0, 0, 10, 10), 0.0, 1)
        });
        assert_eq!(dst[0], 7);
        assert_eq!(dst[3 * 10 + 3], 1);
    }

    #[test]
    fn rounded_frame_is_a_ring() {
        let (w, h) = (40u32, 30u32);
        let img = rounded_frame(w, h, 3.0, 6.0, 0xFF0000);
        let alpha = |x: u32, y: u32| img[((y * w + x) * 4 + 3) as usize];
        assert_eq!(alpha(20, 1), 255); // top edge
        assert_eq!(alpha(20, 15), 0); // inside is see-through
        assert_eq!(alpha(0, 0), 0); // rounded outer corner
        assert_eq!(alpha(1, 15), 255); // left edge
    }
}
