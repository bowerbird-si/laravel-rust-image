#![no_main]

use laravel_rust_image_core::{Format, ImageManager, ImageOptions};
use libfuzzer_sys::fuzz_target;

const MAX_DIMENSION: u32 = 128;
const MAX_PIXELS: u64 = 16_384;
const MAX_FRAMES: usize = 4;
const MAX_INPUT_BYTES: usize = 64 * 1024;

fn tight_manager(strip: bool) -> ImageManager {
    let mut options = ImageOptions::default();
    options.strip = strip;
    options.max_dimension = MAX_DIMENSION;
    options.max_pixels = MAX_PIXELS;
    options.max_frames = MAX_FRAMES;
    options.max_input_bytes = MAX_INPUT_BYTES;
    ImageManager::new(options)
}

fn check_webp(manager: &ImageManager, bytes: &[u8]) {
    if let Ok(img) = manager.read(bytes) {
        let (w, h) = img.dimensions();
        assert!(w > 0 && w <= MAX_DIMENSION);
        assert!(h > 0 && h <= MAX_DIMENSION);
        assert!(u64::from(w) * u64::from(h) <= MAX_PIXELS);
        if img.source_format() == Some(Format::Webp) {
            let _ = img.to_webp(Some(80));
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let keeping_meta = tight_manager(false);
    let stripping_meta = tight_manager(true);

    // Exercise raw RIFF/WEBP header, length, and odd-size validation.
    check_webp(&keeping_meta, data);
    check_webp(&stripping_meta, data);

    // Wrap bytes in a length-matched RIFF/WEBP container to directly fuzz chunk bounds,
    // EXIF/ICCP/XMP metadata budgets, and nested ANMF animation frame subchunks.
    if data.len() <= MAX_INPUT_BYTES.saturating_sub(13) {
        let padded_len = data.len() + (data.len() % 2);
        let riff_size = (padded_len + 4) as u32;
        let mut framed = Vec::with_capacity(12 + padded_len);
        framed.extend_from_slice(b"RIFF");
        framed.extend_from_slice(&riff_size.to_le_bytes());
        framed.extend_from_slice(b"WEBP");
        framed.extend_from_slice(data);
        if !data.len().is_multiple_of(2) {
            framed.push(0);
        }
        check_webp(&keeping_meta, &framed);
        check_webp(&stripping_meta, &framed);
    }
});
