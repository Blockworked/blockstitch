//! Pictures on blocks: app icons and captures held as `data:` URIs.
use std::{cell::RefCell, collections::HashMap, hash::Hasher as _, sync::Arc};

use gpui::{
    App, Bounds, Corners, Image, ImageFormat, Pixels, RenderImage, Window, point, px, size,
};

/// Decoded URIs kept before starting over.
const KEPT: usize = 256;

thread_local! {
    static IMAGES: RefCell<HashMap<u64, Option<Arc<Image>>>> = RefCell::default();
    /// Shrunk copies, by image and how many times it was halved.
    static SMALL: RefCell<HashMap<(u64, u32), Arc<RenderImage>>> = RefCell::default();
}

/// `data` halved `times`: GPUI samples too few pixels to shrink it far itself.
fn shrunk(id: u64, data: Arc<RenderImage>, times: u32) -> Arc<RenderImage> {
    if times == 0 {
        return data;
    }
    SMALL.with_borrow_mut(|small| {
        if small.len() >= KEPT && !small.contains_key(&(id, times)) {
            small.clear();
        }
        small
            .entry((id, times))
            .or_insert_with(|| {
                let size = data.size(0);
                let (w, h) = (size.width.0 as usize, size.height.0 as usize);
                let mut picture = (w, h, data.as_bytes(0).unwrap_or_default().to_vec());
                for _ in 0..times {
                    picture = halve(&picture);
                }
                let (w, h, bytes) = picture;
                image::RgbaImage::from_raw(w as u32, h as u32, bytes).map_or(data, |buffer| {
                    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
                })
            })
            .clone()
    })
}

/// Averages each two by two pixels, weighing colors by their opacity.
fn halve((w, h, bytes): &(usize, usize, Vec<u8>)) -> (usize, usize, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = ((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4;
                let alpha = u32::from(bytes[at + 3]);
                for (total, byte) in sum.iter_mut().zip(&bytes[at..at + 3]) {
                    *total += u32::from(*byte) * alpha;
                }
                sum[3] += alpha;
            }
            let alpha = sum[3].max(1);
            out.extend(sum[..3].iter().map(|c| (c / alpha) as u8));
            out.push((sum[3] / 4) as u8);
        }
    }
    (nw, nh, out)
}

/// The image in `uri`, whose bytes are only read the first time.
fn image(uri: &str) -> Option<Arc<Image>> {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    hash.write(uri.as_bytes());
    let key = hash.finish();
    IMAGES.with_borrow_mut(|images| {
        if images.len() >= KEPT && !images.contains_key(&key) {
            images.clear();
        }
        images
            .entry(key)
            .or_insert_with(|| {
                let (mime, bytes) = blockstitch_view::picture::decode(uri)?;
                let format = ImageFormat::from_mime_type(mime)?;
                Some(Arc::new(Image::from_bytes(format, bytes)))
            })
            .clone()
    })
}

/// Draws `uri` whole and centered in `bounds` (`Image.PreserveAspectFit`).
pub(crate) fn paint(uri: &str, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    // It decodes in the background, and the view draws again when it's done.
    let Some(image) = image(uri) else {
        return;
    };
    let id = image.id();
    let Some(data) = image.use_render_image(window, cx) else {
        return;
    };
    let natural = data.size(0);
    let (w, h) = (natural.width.0 as f32, natural.height.0 as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let k = (bw / w).min(bh / h);
    let fit = Bounds::new(
        bounds.origin + point(px((bw - w * k) / 2.0), px((bh - h * k) / 2.0)),
        size(px(w * k), px(h * k)),
    );
    let device = k * window.scale_factor();
    let data = shrunk(id, data, (1.0 / device).log2().floor().max(0.0) as u32);
    let _ = window.paint_image(fit, fit, Corners::default(), data, 0, false);
}

#[cfg(test)]
mod tests {
    #[test]
    fn halving_keeps_colors_beside_clear_pixels() {
        // One red pixel among three clear ones, then a column one pixel wide.
        let bytes = [[9, 0, 200, 255], [0; 4], [0; 4], [0; 4]].concat();
        assert_eq!(super::halve(&(2, 2, bytes)), (1, 1, vec![9, 0, 200, 63]));
        let bytes = [[0, 80, 0, 255], [0, 80, 0, 255]].concat();
        assert_eq!(super::halve(&(1, 2, bytes)), (1, 1, vec![0, 80, 0, 255]));
    }
}
