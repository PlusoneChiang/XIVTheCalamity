use cpui::{
    Ui,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
};
use objc2::AnyThread;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
use objc2_app_kit::{
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowOrderingMode,
};

#[derive(Default)]
pub struct Blur {
    view: Option<Retained<NSVisualEffectView>>,
    mask_theme: Option<usize>,
}
impl Blur {
    pub fn sync_mask(&mut self, ui: &Ui<'_>, theme: usize, mask: Option<&cpui::Bitmap>) {
        if self.view.is_none() {
            self.install(ui);
        }
        let Some(view) = &self.view else { return };
        let key = Some(if mask.is_some() { theme } else { 0 });
        if self.mask_theme == key {
            return;
        }
        let image = {
            let (w, h) = mask.map_or((1820, 1364), cpui::Bitmap::size);
            // AppKit owns this tightly packed, non-planar RGBA buffer.
            let rep = unsafe {
                NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                    NSBitmapImageRep::alloc(),std::ptr::null_mut(),w as isize,h as isize,8,4,true,false,NSDeviceRGBColorSpace,w as isize*4,32)
            }.expect("seasonal mask allocation");
            assert_eq!(rep.bytesPerRow(), w as isize * 4);
            let ptr = rep.bitmapData();
            assert!(!ptr.is_null());
            // The new representation has exactly width * height pixels and is not shared yet.
            let dst = unsafe { std::slice::from_raw_parts_mut(ptr, (w * h * 4) as usize) };
            if let Some(bitmap) = mask {
                // AppKit expects premultiplied pixels. The mask needs only alpha.
                for (pixel, src) in dst.chunks_exact_mut(4).zip(bitmap.rgba().chunks_exact(4)) {
                    pixel.copy_from_slice(&[0, 0, 0, src[3]]);
                }
            } else {
                dst.fill(255);
            }
            round_corners(dst, w as usize, h as usize);
            let image = NSImage::initWithSize(NSImage::alloc(), view.bounds().size);
            image.addRepresentation(&rep);
            image
        };
        view.setMaskImage(Some(&image));
        self.mask_theme = key;
    }

    fn install(&mut self, ui: &Ui<'_>) {
        let mtm = MainThreadMarker::new().expect("AppKit main thread");
        let handle = ui.window_handle().expect("live window");
        let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
            return;
        };
        // The borrowed AppKit view is valid on this UI thread while the handle is live.
        let content: &NSView = unsafe { raw.ns_view.cast().as_ref() };
        // Keep the effect below the CPUI surface and its Wry child.
        let Some(parent) = (unsafe { content.superview() }) else {
            eprintln!("Missing parent view");
            return;
        };
        let effect =
            NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), content.frame());
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setMaterial(NSVisualEffectMaterial::HUDWindow);
        effect.setState(NSVisualEffectState::Active);
        parent.addSubview_positioned_relativeTo(
            &effect,
            NSWindowOrderingMode::Below,
            Some(content),
        );
        self.view = Some(effect);
    }
}

// The AppKit backdrop is a sibling, outside CPUI's rounded clip.
fn round_corners(pixels: &mut [u8], w: usize, h: usize) {
    let scale = w as f32 / 910.;
    let r = super::RADIUS * scale;
    for y in 0..r.ceil() as usize {
        for x in 0..r.ceil() as usize {
            let distance = (r - x as f32 - 0.5).hypot(r - y as f32 - 0.5);
            let coverage = (r + 0.5 - distance).clamp(0., 1.);
            for row in [y, h - 1 - y] {
                for col in [x, w - 1 - x] {
                    let pixel = &mut pixels[4 * (row * w + col)..][..4];
                    let alpha = (pixel[3] as f32 * coverage).round() as u8;
                    pixel.copy_from_slice(&[0, 0, 0, alpha]);
                }
            }
        }
    }
}

#[test]
fn clip_preserves_mask() {
    let mut pixels = vec![128; 910 * 682 * 4];
    round_corners(&mut pixels, 910, 682);
    for i in [0, 909, 681 * 910, 682 * 910 - 1] {
        assert_eq!(pixels[i * 4 + 3], 0);
    }
    assert_eq!(pixels[(15 * 910 + 15) * 4 + 3], 128);
    assert_eq!(pixels[455 * 4 + 3], 128);
}
