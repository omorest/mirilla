//! Frame types and the hand-off between the capture thread and the UI thread.
//!
//! All frames are **BGRA8** (byte order B, G, R, A). That's the native format of
//! ScreenCaptureKit, Windows Graphics Capture and most PipeWire/X11 setups, so backends
//! can hand us their buffers without converting.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::geometry::PixelRect;

/// Borrowed view of a BGRA8 image, possibly with row padding (`stride >= width * 4`).
/// Backends pass this straight from their locked OS buffer: zero copies until the sink.
#[derive(Clone, Copy)]
pub struct FrameView<'a> {
    pub width: u32,
    pub height: u32,
    /// Bytes per row.
    pub stride: usize,
    pub data: &'a [u8],
}

impl<'a> FrameView<'a> {
    pub fn row(&self, y: u32) -> &'a [u8] {
        let start = y as usize * self.stride;
        &self.data[start..start + self.width as usize * 4]
    }

    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.stride >= self.width as usize * 4
            && self.data.len() >= (self.height as usize - 1) * self.stride + self.width as usize * 4
    }
}

/// Owned, tightly packed BGRA8 image.
#[derive(Clone, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), width as usize * height as usize * 4);
        Self {
            width,
            height,
            data,
        }
    }

    pub fn view(&self) -> FrameView<'_> {
        FrameView {
            width: self.width,
            height: self.height,
            stride: self.width as usize * 4,
            data: &self.data,
        }
    }

    /// Overwrite this frame with `src`, reusing the allocation when the size is unchanged.
    pub fn copy_from(&mut self, src: &FrameView<'_>) {
        let row_bytes = src.width as usize * 4;
        self.width = src.width;
        self.height = src.height;
        let len = row_bytes * src.height as usize;
        self.data.resize(len, 0);
        if src.stride == row_bytes {
            self.data.copy_from_slice(&src.data[..len]);
        } else {
            for (y, dst) in self.data.chunks_exact_mut(row_bytes).enumerate() {
                dst.copy_from_slice(src.row(y as u32));
            }
        }
    }

    pub fn crop(&self, rect: PixelRect) -> Frame {
        let r = rect.clip(self.width, self.height);
        let mut data = Vec::with_capacity(r.width as usize * r.height as usize * 4);
        let view = self.view();
        for y in r.y..r.y + r.height {
            let row = view.row(y);
            data.extend_from_slice(&row[r.x as usize * 4..(r.x + r.width) as usize * 4]);
        }
        Frame::new(r.width, r.height, data)
    }
}

/// Where capture backends deliver frames. Called on the backend's own thread.
pub trait FrameSink: Send + Sync {
    fn push(&self, frame: FrameView<'_>);
}

/// "Mailbox" sink: keeps only the most recent frame and wakes the UI once per batch.
///
/// The capture thread may produce frames faster than the UI draws them; old frames are
/// simply overwritten (never queued), so latency stays at one frame.
pub struct LatestFrame {
    slot: Mutex<Frame>,
    seq: AtomicU64,
    pending: AtomicBool,
    notify: Box<dyn Fn() + Send + Sync>,
}

impl LatestFrame {
    /// `notify` is called (from the capture thread) when a new frame is available and the
    /// UI hasn't been woken yet. Typically it posts an event to the UI event loop.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            slot: Mutex::new(Frame::default()),
            seq: AtomicU64::new(0),
            pending: AtomicBool::new(false),
            notify: Box::new(notify),
        }
    }

    /// Number of frames received so far.
    pub fn seq(&self) -> u64 {
        self.seq.load(Ordering::Acquire)
    }

    /// Run `f` with the latest frame (if any) and re-arm the wake-up notification.
    pub fn with_latest<R>(&self, f: impl FnOnce(Option<&Frame>) -> R) -> R {
        self.pending.store(false, Ordering::Release);
        let frame = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        f((frame.width > 0).then_some(&*frame))
    }
}

impl FrameSink for LatestFrame {
    fn push(&self, frame: FrameView<'_>) {
        if !frame.is_valid() {
            return;
        }
        self.slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .copy_from(&frame);
        self.seq.fetch_add(1, Ordering::Release);
        if !self.pending.swap(true, Ordering::AcqRel) {
            (self.notify)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn copy_strips_padding() {
        // 2x2 image, stride 12 (4 bytes padding per row).
        let data: Vec<u8> = (0..24).collect();
        let view = FrameView {
            width: 2,
            height: 2,
            stride: 12,
            data: &data,
        };
        let mut f = Frame::default();
        f.copy_from(&view);
        assert_eq!(
            f.data,
            [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]
        );
    }

    #[test]
    fn crop_takes_subrect() {
        let data: Vec<u8> = (0..36).collect(); // 3x3
        let f = Frame::new(3, 3, data);
        let c = f.crop(PixelRect::new(1, 1, 2, 2));
        assert_eq!(c.width, 2);
        assert_eq!(&c.data[..4], &[16, 17, 18, 19]);
    }

    #[test]
    fn mailbox_coalesces_notifications() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let sink = LatestFrame::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        });
        let px = [0u8; 4];
        let v = FrameView {
            width: 1,
            height: 1,
            stride: 4,
            data: &px,
        };
        sink.push(v);
        sink.push(v);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        sink.with_latest(|f| assert!(f.is_some()));
        sink.push(v);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(sink.seq(), 3);
    }
}
