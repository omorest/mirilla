//! Software rendering into `u32` pixel buffers (`0x00RRGGBB`), the format used by
//! `softbuffer` on every platform. Pure functions, no OS or GPU dependencies.

use crate::frame::{Frame, FrameView};
use crate::geometry::{PixelRect, fit_aspect};
pub use crate::vector::Icon;
use crate::vector::paint;

pub type Color = u32;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// BGRA8 bytes → one `0x00RRGGBB` pixel. Little-endian load of [B,G,R,A] gives 0xAARRGGBB.
#[inline(always)]
fn bgra_px(px: &[u8; 4]) -> Color {
    u32::from_le_bytes([px[0], px[1], px[2], 0])
}

/// A pre-converted image ready to be blitted repeatedly.
#[derive(Clone, Default)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Color>,
}

impl Image {
    pub fn from_frame(frame: &Frame) -> Self {
        let pixels = frame.data.as_chunks::<4>().0.iter().map(bgra_px).collect();
        Self {
            width: frame.width,
            height: frame.height,
            pixels,
        }
    }

    /// Darken by `factor` (0.0 = black, 1.0 = unchanged).
    pub fn dimmed(&self, factor: f32) -> Self {
        let k = (factor.clamp(0.0, 1.0) * 256.0) as u32;
        let pixels = self
            .pixels
            .iter()
            .map(|&p| {
                let r = (((p >> 16) & 0xFF) * k) >> 8;
                let g = (((p >> 8) & 0xFF) * k) >> 8;
                let b = ((p & 0xFF) * k) >> 8;
                (r << 16) | (g << 8) | b
            })
            .collect();
        Self {
            width: self.width,
            height: self.height,
            pixels,
        }
    }

    /// Nearest-neighbour resize (no-op clone when sizes match).
    pub fn resized(&self, width: u32, height: u32) -> Self {
        if width == self.width && height == self.height {
            return self.clone();
        }
        let mut pixels = vec![0; width as usize * height as usize];
        let xmap = axis_map(self.width, width);
        for y in 0..height {
            let sy = (y as u64 * self.height as u64 / height as u64) as usize;
            let src = &self.pixels[sy * self.width as usize..][..self.width as usize];
            let dst = &mut pixels[y as usize * width as usize..][..width as usize];
            for (d, &sx) in dst.iter_mut().zip(&xmap) {
                *d = src[sx];
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

fn axis_map(src_len: u32, dst_len: u32) -> Vec<usize> {
    (0..dst_len)
        .map(|i| (i as u64 * src_len as u64 / dst_len as u64) as usize)
        .collect()
}

pub fn fill(dst: &mut [Color], color: Color) {
    dst.fill(color);
}

/// Draw `src` into `dst` scaled to fit (aspect preserved, centred, `background` around it).
/// Fast path: a straight row copy when sizes match, which is the normal case since the
/// output window is created at the region's exact pixel size.
pub fn blit_fit(src: &FrameView<'_>, dst: &mut [Color], dst_w: u32, dst_h: u32, background: Color) {
    if dst_w == 0 || dst_h == 0 || !src.is_valid() {
        return;
    }
    let area = fit_aspect(src.width, src.height, dst_w, dst_h);
    if area.width != dst_w || area.height != dst_h {
        dst.fill(background);
    }
    let xmap = axis_map(src.width, area.width);
    for y in 0..area.height {
        let sy = (y as u64 * src.height as u64 / area.height as u64) as u32;
        let row = src.row(sy);
        let start = (area.y + y) as usize * dst_w as usize + area.x as usize;
        let out = &mut dst[start..start + area.width as usize];
        if area.width == src.width {
            for (d, px) in out.iter_mut().zip(row.as_chunks::<4>().0) {
                *d = bgra_px(px);
            }
        } else {
            for (d, &sx) in out.iter_mut().zip(&xmap) {
                *d = bgra_px(row[sx * 4..sx * 4 + 4].try_into().unwrap());
            }
        }
    }
}

/// Copy `rect` from `src` into the same position in `dst` (both `width` wide).
pub fn copy_rect(src: &[Color], dst: &mut [Color], width: u32, height: u32, rect: PixelRect) {
    let r = rect.clip(width, height);
    for y in r.y..r.y + r.height {
        let s = y as usize * width as usize + r.x as usize;
        dst[s..s + r.width as usize].copy_from_slice(&src[s..s + r.width as usize]);
    }
}

/// Outline `rect` with a `thickness`-pixel stroke drawn just inside it.
pub fn stroke_rect(
    dst: &mut [Color],
    width: u32,
    height: u32,
    rect: PixelRect,
    thickness: u32,
    color: Color,
) {
    let r = rect.clip(width, height);
    if r.is_empty() {
        return;
    }
    let t = thickness.min(r.width / 2).min(r.height / 2).max(1);
    let mut fill_rect = |x: u32, y: u32, w: u32, h: u32| {
        for yy in y..y + h {
            let s = yy as usize * width as usize + x as usize;
            dst[s..s + w as usize].fill(color);
        }
    };
    fill_rect(r.x, r.y, r.width, t);
    fill_rect(r.x, r.y + r.height - t, r.width, t);
    fill_rect(r.x, r.y, t, r.height);
    fill_rect(r.x + r.width - t, r.y, t, r.height);
}

pub const WHITE: Color = rgb(0xFF, 0xFF, 0xFF);

/// Mix `color` over `base` with opacity `alpha` (0..=256 fixed point).
#[inline(always)]
fn mix(base: Color, color: Color, alpha: u32) -> Color {
    let inv = 256 - alpha;
    let ch = |shift: u32| {
        ((((base >> shift) & 0xFF) * inv + ((color >> shift) & 0xFF) * alpha) >> 8) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// Copy `rect` from `src` into `dst` tinted with `color` at `opacity` (0..1).
pub fn copy_rect_tinted(
    src: &[Color],
    dst: &mut [Color],
    width: u32,
    height: u32,
    rect: PixelRect,
    color: Color,
    opacity: f32,
) {
    let alpha = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
    let r = rect.clip(width, height);
    for y in r.y..r.y + r.height {
        let s = y as usize * width as usize + r.x as usize;
        let range = s..s + r.width as usize;
        for (d, &p) in dst[range.clone()].iter_mut().zip(&src[range]) {
            *d = mix(p, color, alpha);
        }
    }
}

/// Fill `rect` (clipped) with a solid colour.
pub fn fill_rect(dst: &mut [Color], width: u32, height: u32, rect: PixelRect, color: Color) {
    let r = rect.clip(width, height);
    for y in r.y..r.y + r.height {
        let s = y as usize * width as usize + r.x as usize;
        dst[s..s + r.width as usize].fill(color);
    }
}

/// Everything the selection overlay shows, already in **pixels**.
pub struct OverlayScene {
    pub selection: PixelRect,
    /// Resize handles; empty while drawing a new rectangle.
    pub handles: Vec<PixelRect>,
    /// The ✓ (confirm) button, if visible.
    pub button: Option<PixelRect>,
    /// The ✕ (cancel) button, if visible.
    pub cancel_button: Option<PixelRect>,
    pub accent: Color,
    /// Background of secondary buttons (cancel), matching the floating menu.
    pub secondary: Color,
    /// Opacity of the accent fill inside the selection.
    pub tint: f32,
    /// Device pixels per point, to size strokes.
    pub scale: f64,
    /// Corner radius of the selection, in logical points.
    pub radius: f64,
}

/// Put `background` back in the corners of `rect` that fall outside a rounded rectangle of
/// `radius` pixels, blending along the arc so the edge is anti-aliased.
fn restore_corners(background: &Image, dst: &mut [Color], rect: PixelRect, radius: f64) {
    let (w, h) = (background.width, background.height);
    let r = radius
        .min(rect.width as f64 / 2.0)
        .min(rect.height as f64 / 2.0);
    if r <= 0.0 {
        return;
    }
    let n = r.ceil() as u32;
    let (x0, y0) = (rect.x as f64, rect.y as f64);
    let (x1, y1) = (x0 + rect.width as f64, y0 + rect.height as f64);
    // Arc centres and the corner square each one governs.
    let corners = [
        (x0 + r, y0 + r, rect.x, rect.y),
        (
            x1 - r,
            y0 + r,
            (rect.x + rect.width).saturating_sub(n),
            rect.y,
        ),
        (
            x0 + r,
            y1 - r,
            rect.x,
            (rect.y + rect.height).saturating_sub(n),
        ),
        (
            x1 - r,
            y1 - r,
            (rect.x + rect.width).saturating_sub(n),
            (rect.y + rect.height).saturating_sub(n),
        ),
    ];
    for (cx, cy, sx, sy) in corners {
        for y in sy..(sy + n).min(h) {
            for x in sx..(sx + n).min(w) {
                let dx = (x as f64 + 0.5 - cx).abs();
                let dy = (y as f64 + 0.5 - cy).abs();
                // Only the part beyond the arc's centre is rounded.
                if (x as f64 + 0.5 - cx) * (sx as f64 + 0.5 - cx) <= 0.0
                    || (y as f64 + 0.5 - cy) * (sy as f64 + 0.5 - cy) <= 0.0
                {
                    continue;
                }
                let inside = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
                if inside >= 1.0 {
                    continue;
                }
                let i = (y * w + x) as usize;
                dst[i] = blend(background.pixels[i], dst[i], inside as f32);
            }
        }
    }
}

/// `a * (1 - t) + b * t`, per channel.
fn blend(a: Color, b: Color, t: f32) -> Color {
    let ch = |s: u32| {
        let (ca, cb) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((ca + (cb - ca) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// Round white handles with an accent ring, anti-aliased.
fn draw_handles(
    dst: &mut [Color],
    w: u32,
    h: u32,
    handles: &[PixelRect],
    accent: Color,
    scale: f64,
) {
    for &hr in handles {
        let r = hr.width.max(hr.height) as f64 / 2.0 + 1.0 * scale;
        let (cx, cy) = (
            hr.x as f64 + hr.width as f64 / 2.0,
            hr.y as f64 + hr.height as f64 / 2.0,
        );
        let pad = (r + 2.0 * scale).ceil() as u32;
        let area = PixelRect::new(
            (cx as u32).saturating_sub(pad),
            (cy as u32).saturating_sub(pad),
            pad * 2,
            pad * 2,
        );
        paint(dst, w, h, area, |p| {
            p.fill_circle(cx, cy, r, WHITE);
            p.stroke_circle(cx, cy, r, 1.5 * scale, accent);
        });
    }
}

/// Selection overlay: dimmed screenshot everywhere, bright + tinted inside the selection,
/// outlined, with round resize handles, a ✕ cancel and a ✓ confirm button.
pub fn compose_overlay(bright: &Image, dimmed: &Image, scene: &OverlayScene, dst: &mut [Color]) {
    let (w, h) = (bright.width, bright.height);
    let px = |pt: f64| (pt * scene.scale).round().max(1.0) as u32;
    dst.copy_from_slice(&dimmed.pixels);
    copy_rect_tinted(
        &bright.pixels,
        dst,
        w,
        h,
        scene.selection,
        scene.accent,
        scene.tint,
    );
    let radius = scene.radius * scene.scale;
    restore_corners(dimmed, dst, scene.selection, radius);
    let outline = scene.selection;
    paint(dst, w, h, outline, |p| {
        p.stroke_round_rect(outline, radius, px(2.0) as f64, scene.accent)
    });
    draw_handles(dst, w, h, &scene.handles, scene.accent, scene.scale);

    let scale = scene.scale;
    let buttons = [
        (scene.cancel_button, scene.secondary, Icon::Stop),
        (scene.button, scene.accent, Icon::Check),
    ];
    for (rect, bg, icon) in buttons {
        if let Some(b) = rect {
            paint(dst, w, h, b, |p| {
                p.fill_round_rect(b, 8.0 * scale, bg);
                p.icon(b, icon, WHITE);
            });
        }
    }
}

/// Colours for the floating toolbar.
#[derive(Debug, Clone, Copy)]
pub struct ToolbarStyle {
    pub background: Color,
    pub accent: Color,
    pub danger: Color,
    pub icon: Color,
}

/// Render the toolbar into a buffer the size of `toolbar.size() * scale`.
pub fn render_toolbar(
    dst: &mut [Color],
    width: u32,
    height: u32,
    toolbar: &crate::toolbar::Toolbar,
    style: &ToolbarStyle,
    scale: f64,
) {
    use crate::toolbar::ToolbarItem;
    // Collapsed, the whole (rounded) window is the violet button; expanded, a dark bar.
    let collapsed = !toolbar.is_expanded();
    fill(
        dst,
        if collapsed {
            style.accent
        } else {
            style.background
        },
    );
    paint(
        dst,
        width,
        height,
        PixelRect::new(0, 0, width, height),
        |p| {
            for (item, r) in toolbar.layout() {
                let px = r.to_pixels(scale);
                let bg = match item {
                    ToolbarItem::Toggle if collapsed => None,
                    ToolbarItem::Stop => Some(style.danger),
                    _ if toolbar.is_active(item) => Some(style.accent),
                    _ => None,
                };
                if let Some(bg) = bg {
                    p.fill_round_rect(px, 8.0 * scale, bg);
                }
                let icon = match item {
                    ToolbarItem::Toggle => Icon::Dots,
                    ToolbarItem::Draw => Icon::Pencil,
                    ToolbarItem::Clear => Icon::Trash,
                    ToolbarItem::Fade if toolbar.fade() => Icon::Timer,
                    ToolbarItem::Fade => Icon::Pin,
                    ToolbarItem::Move => Icon::Move,
                    ToolbarItem::Resize => Icon::Resize,
                    ToolbarItem::Stop => Icon::Stop,
                };
                p.icon(px, icon, style.icon);
            }
        },
    );
}

/// Region editor (shown translucent over the region while a tool is active): accent fill,
/// a white outline and, for resizing, round handles.
#[allow(clippy::too_many_arguments)]
pub fn render_editor(
    dst: &mut [Color],
    width: u32,
    height: u32,
    region: PixelRect,
    handles: &[PixelRect],
    accent: Color,
    scale: f64,
    radius: f64,
) {
    fill(dst, accent);
    let px = (2.0 * scale).round().max(1.0);
    paint(dst, width, height, region, |p| {
        p.stroke_round_rect(region, radius * scale, px, WHITE)
    });
    draw_handles(dst, width, height, handles, accent, scale);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_to_xrgb() {
        let f = Frame::new(1, 1, vec![0x11, 0x22, 0x33, 0xFF]);
        assert_eq!(Image::from_frame(&f).pixels, [0x00332211]);
    }

    #[test]
    fn blit_same_size_is_exact() {
        let f = Frame::new(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        let mut dst = [0u32; 2];
        blit_fit(&f.view(), &mut dst, 2, 1, 0);
        assert_eq!(dst, [0x030201, 0x060504]);
    }

    #[test]
    fn blit_letterboxes() {
        let f = Frame::new(2, 1, vec![255; 8]);
        let mut dst = [7u32; 4]; // 2x2 target → image occupies one row
        blit_fit(&f.view(), &mut dst, 2, 2, 0);
        assert_eq!(dst.iter().filter(|&&p| p == 0).count(), 2);
        assert_eq!(dst.iter().filter(|&&p| p == 0xFFFFFF).count(), 2);
    }

    #[test]
    fn tint_blends_towards_colour() {
        let src = [rgb(0, 0, 0), rgb(200, 200, 200)];
        let mut dst = [0u32; 2];
        copy_rect_tinted(
            &src,
            &mut dst,
            2,
            1,
            PixelRect::new(0, 0, 2, 1),
            rgb(200, 0, 0),
            0.5,
        );
        assert_eq!(dst, [rgb(100, 0, 0), rgb(200, 100, 100)]);
    }

    #[test]
    fn dim_halves() {
        let img = Image {
            width: 1,
            height: 1,
            pixels: vec![rgb(200, 100, 50)],
        };
        assert_eq!(img.dimmed(0.5).pixels, [rgb(100, 50, 25)]);
    }

    #[test]
    fn stroke_draws_frame() {
        let mut dst = vec![0u32; 25];
        stroke_rect(&mut dst, 5, 5, PixelRect::new(0, 0, 5, 5), 1, 9);
        assert_eq!(dst.iter().filter(|&&p| p == 9).count(), 16);
        assert_eq!(dst[12], 0); // centre untouched
    }
}
