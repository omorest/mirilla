//! Shows a premultiplied RGBA image with transparency in a (transparent) window, via a
//! `CALayer` whose contents is a `CGImage`. Used for the drawing overlay.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use mirilla_core::RawWindowHandle;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_quartz_core::{CAAutoresizingMask, CALayer, CATransaction, kCAGravityResize};

pub struct ImageLayer {
    layer: Retained<CALayer>,
    color_space: CFRetained<CGColorSpace>,
}

impl ImageLayer {
    /// Add the image layer to the window's view. Main thread only.
    pub fn attach(handle: RawWindowHandle) -> Option<Self> {
        let RawWindowHandle::AppKit(h) = handle else {
            return None;
        };
        let view = h.ns_view.as_ptr().cast::<AnyObject>();
        // SAFETY: live NSView from winit, main thread.
        unsafe {
            let _: () = msg_send![view, setWantsLayer: true];
            let root: Option<Retained<CALayer>> = msg_send![view, layer];
            let root = root?;
            let layer = CALayer::new();
            // The image is rendered at the window's exact pixel size.
            layer.setContentsGravity(kCAGravityResize);
            layer.setFrame(root.bounds());
            layer.setAutoresizingMask(
                CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
            );
            root.addSublayer(&layer);
            let color_space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
            Some(Self { layer, color_space })
        }
    }

    /// Display `rgba` (premultiplied, `width * height * 4` bytes). Main thread only.
    pub fn show(&self, width: u32, height: u32, rgba: &[u8]) {
        let len = width as usize * height as usize * 4;
        if width == 0 || height == 0 || rgba.len() < len {
            return;
        }

        unsafe extern "C-unwind" fn release(
            _info: *mut c_void,
            data: NonNull<c_void>,
            size: usize,
        ) {
            let slice = ptr::slice_from_raw_parts_mut(data.as_ptr().cast::<u8>(), size);
            // SAFETY: same allocation leaked with `Box::into_raw` below.
            drop(unsafe { Box::from_raw(slice) });
        }

        // CGImage keeps referencing the bytes after this call, so hand it an owned copy.
        let data: *mut [u8] = Box::into_raw(rgba[..len].to_vec().into_boxed_slice());
        // SAFETY: valid pointer/len; freed exactly once by `release`.
        let Some(provider) = (unsafe {
            CGDataProvider::with_data(ptr::null_mut(), data.cast(), len, Some(release))
        }) else {
            // Provider not created, so `release` will never run: free the copy here.
            // SAFETY: `data` came from `Box::into_raw` above and wasn't handed out.
            drop(unsafe { Box::from_raw(data) });
            return;
        };
        let info = CGBitmapInfo(
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::OrderDefault.0,
        );
        // SAFETY: parameters describe the buffer above (8-bit RGBA, tightly packed).
        let image = unsafe {
            CGImage::new(
                width as usize,
                height as usize,
                8,
                32,
                width as usize * 4,
                Some(&self.color_space),
                info,
                Some(&provider),
                ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        };
        let Some(image) = image else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: a CGImage is a valid `contents` value.
        unsafe { self.layer.setContents(Some(image.as_ref())) };
        CATransaction::commit();
    }
}
