//! A winit window with a CPU pixel buffer (softbuffer). Works the same on every OS.

use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;

use softbuffer::{Context, Surface};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId};

pub struct PixelWindow {
    pub window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
}

impl PixelWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        attrs: WindowAttributes,
    ) -> Result<Self, Box<dyn Error>> {
        let window = Rc::new(event_loop.create_window(attrs)?);
        let context = Context::new(window.clone())?;
        let surface = Surface::new(&context, window.clone())?;
        Ok(Self { window, surface })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn scale(&self) -> f64 {
        self.window.scale_factor()
    }

    /// Paint the whole window. `paint` receives the buffer and its physical size.
    pub fn draw(&mut self, paint: impl FnOnce(&mut [u32], u32, u32)) {
        let size = self.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if self.surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return;
        };
        paint(&mut buffer, w.get(), h.get());
        self.window.pre_present_notify();
        let _ = buffer.present();
    }
}
