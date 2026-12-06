//! Renders the floating menu (collapsed / expanded with a tool active) and the selection
//! controls to a PNG, to check the look without running the app.
//! `cargo run -p mirilla-core --example preview -- out.png`

use mirilla_core::render::{
    Image, OverlayScene, ToolbarStyle, compose_overlay, render_toolbar, rgb,
};
use mirilla_core::selection::Selection;
use mirilla_core::toolbar::{Toolbar, ToolbarItem};
use mirilla_core::{PixelRect, Rect, ShareConfig};

const SCALE: f64 = 2.0;

fn blit(canvas: &mut [u32], cw: u32, src: &[u32], sw: u32, sh: u32, x: u32, y: u32) {
    for row in 0..sh {
        let d = ((y + row) * cw + x) as usize;
        canvas[d..d + sw as usize]
            .copy_from_slice(&src[(row * sw) as usize..((row + 1) * sw) as usize]);
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or("preview.png".into());
    let cfg = ShareConfig::default();
    let style = ToolbarStyle {
        background: cfg.surface,
        accent: cfg.accent,
        danger: rgb(0xF4, 0x3F, 0x5E),
        icon: rgb(255, 255, 255),
    };

    // Overlay background: a fake desktop gradient, 400x260 pt.
    let (w, h) = ((400.0 * SCALE) as u32, (260.0 * SCALE) as u32);
    let bg: Vec<u32> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            rgb((x * 255 / w) as u8, 120, (y * 255 / h) as u8)
        })
        .collect();
    let bright = Image {
        width: w,
        height: h,
        pixels: bg,
    };
    let dimmed = bright.dimmed(cfg.overlay_dim);
    let sel = Selection::new(
        Rect::new(0.0, 0.0, 400.0, 260.0),
        24.0,
        Some(Rect::new(60.0, 40.0, 220.0, 150.0)),
    );
    let scene = OverlayScene {
        selection: sel.rect().to_pixels(SCALE),
        handles: sel
            .handle_rects()
            .iter()
            .map(|r| r.to_pixels(SCALE))
            .collect(),
        button: Some(sel.confirm_button().to_pixels(SCALE)),
        cancel_button: Some(sel.cancel_button().to_pixels(SCALE)),
        accent: cfg.accent,
        secondary: cfg.surface,
        tint: cfg.selection_tint,
        scale: SCALE,
        radius: cfg.corner_radius,
    };
    let mut canvas = vec![0u32; (w * h) as usize];
    compose_overlay(&bright, &dimmed, &scene, &mut canvas);

    // Toolbars pasted on the right side.
    let mut t = Toolbar::default();
    for (i, setup) in [0, 1].iter().enumerate() {
        if *setup == 1 {
            t.click(ToolbarItem::Toggle);
            t.click(ToolbarItem::Move);
        }
        let s = t.size();
        let (tw, th) = ((s.width * SCALE) as u32, (s.height * SCALE) as u32);
        let mut buf = vec![0u32; (tw * th) as usize];
        render_toolbar(&mut buf, tw, th, &t, &style, SCALE);
        blit(
            &mut canvas,
            w,
            &buf,
            tw,
            th,
            w - tw - 20,
            20 + i as u32 * (th + 20),
        );
    }
    let _ = PixelRect::default();

    // An annotation squiggle inside the selection, composited like the overlay window.
    let region = sel.rect();
    let mut ann = mirilla_core::annotate::Annotations::new(cfg.pen);
    ann.resize(region.size(), SCALE);
    ann.begin(mirilla_core::Point::new(20.0, 100.0));
    for i in 1..=60 {
        let x = 20.0 + i as f64 * 3.0;
        ann.extend(mirilla_core::Point::new(x, 70.0 - 30.0 * (x / 25.0).sin()));
    }
    ann.end(std::time::Instant::now());
    let img = ann.image().unwrap();
    let (ox, oy) = ((region.x * SCALE) as u32, (region.y * SCALE) as u32);
    for y in 0..img.height {
        for x in 0..img.width {
            let i = ((y * img.width + x) * 4) as usize;
            let a = img.data[i + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = &mut canvas[((oy + y) * w + ox + x) as usize];
            let mix = |src: u8, shift: u32| {
                (src as u32 + ((*d >> shift) & 0xFF) * (255 - a) / 255) << shift
            };
            *d = mix(img.data[i], 16) | mix(img.data[i + 1], 8) | mix(img.data[i + 2], 0);
        }
    }

    let mut pm = tiny_skia::Pixmap::new(w, h).unwrap();
    for (px, c) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(&canvas) {
        px.copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]);
    }
    pm.save_png(&out).unwrap();
    println!("wrote {out}");
}
