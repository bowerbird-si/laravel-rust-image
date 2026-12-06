#![no_main]

use laravel_rust_image_core::{Image, ImageManager, ImageOptions, is_svg};
use libfuzzer_sys::fuzz_target;

const MAX_DIMENSION: u32 = 128;
const MAX_PIXELS: u64 = 16_384;
const MAX_FRAMES: usize = 8;
const MAX_INPUT_BYTES: usize = 64 * 1024;

fn tight_options(auto_orientation: bool, decode_animation: bool, strip: bool) -> ImageOptions {
    let mut options = ImageOptions::default();
    options.auto_orientation = auto_orientation;
    options.decode_animation = decode_animation;
    options.strip = strip;
    options.max_dimension = MAX_DIMENSION;
    options.max_pixels = MAX_PIXELS;
    options.max_frames = MAX_FRAMES;
    options.max_input_bytes = MAX_INPUT_BYTES;
    options
}

fn assert_bounded(img: &Image) {
    let (w, h) = img.dimensions();
    let frames = img.frame_count();
    assert!(w > 0 && w <= MAX_DIMENSION);
    assert!(h > 0 && h <= MAX_DIMENSION);
    assert!((1..=MAX_FRAMES).contains(&frames));
    assert!(u64::from(w) * u64::from(h) * (frames as u64) <= MAX_PIXELS);
    let _ = img.aspect_ratio();
    let _ = img.source_format();
    let _ = img.is_animated();
    let _ = img.frame_delay_ms(0);
    let _ = img.pick_color(0, 0);
}

fuzz_target!(|data: &[u8]| {
    let svg = is_svg(data);

    let default_manager = ImageManager::new(tight_options(true, true, false));
    if let Ok(img) = default_manager.read(data) {
        assert!(!svg);
        assert_bounded(&img);
    }

    let raw_manager = ImageManager::new(tight_options(false, false, true));
    if let Ok(mut img) = raw_manager.read(data) {
        assert_bounded(&img);
        assert_eq!(img.frame_count(), 1);
        img.orient();
        assert_bounded(&img);
    }

    if let Ok(text) = std::str::from_utf8(data) {
        let _ = default_manager.read_base64(text);
        let _ = default_manager.read_data_uri(text);
    }
});
