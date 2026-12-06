#![no_main]

use laravel_rust_image_core::{Alignment, Color, Format, Image, ImageManager, ImageOptions};
use libfuzzer_sys::fuzz_target;

const MAX_DIMENSION: u32 = 64;
const MAX_PIXELS: u64 = 4_096;
const MAX_FRAMES: usize = 4;
const MAX_INPUT_BYTES: usize = 32 * 1024;

const ALIGNMENTS: [Alignment; 9] = [
    Alignment::TopLeft,
    Alignment::Top,
    Alignment::TopRight,
    Alignment::Left,
    Alignment::Center,
    Alignment::Right,
    Alignment::BottomLeft,
    Alignment::Bottom,
    Alignment::BottomRight,
];

const FORMATS: [Format; 5] = [Format::Png, Format::Jpeg, Format::Gif, Format::Webp, Format::Bmp];

fn byte(data: &[u8], idx: usize) -> u8 {
    data.get(idx).copied().unwrap_or(0)
}

fn opt_dim(b: u8) -> Option<u32> {
    if b == 0xff { None } else { Some(u32::from(b % 81)) }
}

fn assert_bounded(img: &Image) {
    let (w, h) = img.dimensions();
    let frames = img.frame_count();
    assert!(w > 0 && w <= MAX_DIMENSION);
    assert!(h > 0 && h <= MAX_DIMENSION);
    assert!((1..=MAX_FRAMES).contains(&frames));
    assert!(u64::from(w) * u64::from(h) * (frames as u64) <= MAX_PIXELS);
}

fn synthetic_image(manager: &ImageManager, data: &[u8]) -> Option<Image> {
    let w = u32::from(byte(data, 0) % 24) + 1;
    let h = u32::from(byte(data, 1) % 24) + 1;
    let mut img = manager.create(w, h).ok()?;
    let fill = Color::rgba(byte(data, 2), byte(data, 3), byte(data, 4), byte(data, 5));
    img.fill(fill);
    let accent = Color::rgba(byte(data, 6), byte(data, 7), byte(data, 8), byte(data, 9).max(1));
    img.fill_region(
        accent,
        u32::from(byte(data, 10)) % w,
        u32::from(byte(data, 11)) % h,
    );
    Some(img)
}

fuzz_target!(|data: &[u8]| {
    let mut options = ImageOptions::default();
    options.max_dimension = MAX_DIMENSION;
    options.max_pixels = MAX_PIXELS;
    options.max_frames = MAX_FRAMES;
    options.max_input_bytes = MAX_INPUT_BYTES;
    let manager = ImageManager::new(options);

    let base = manager
        .read(data)
        .ok()
        .or_else(|| data.get(16..).and_then(|tail| manager.read(tail).ok()))
        .or_else(|| synthetic_image(&manager, data));

    let Some(base) = base else {
        return;
    };
    assert_bounded(&base);

    let bg = Color::rgba(byte(data, 0), byte(data, 1), byte(data, 2), byte(data, 3));
    let anchor = ALIGNMENTS[usize::from(byte(data, 4)) % ALIGNMENTS.len()];
    let offset = (i32::from(byte(data, 5) as i8), i32::from(byte(data, 6) as i8));
    let rw = opt_dim(byte(data, 7));
    let rh = opt_dim(byte(data, 8));
    let cw = u32::from(byte(data, 9) % 81);
    let ch = u32::from(byte(data, 10) % 81);
    let pw = u32::from(byte(data, 11) % 81);
    let ph = u32::from(byte(data, 12) % 81);
    let angle = match byte(data, 13) % 8 {
        0 => 0.0,
        1 => 90.0,
        2 => 180.0,
        3 => 270.0,
        4 => f64::NAN,
        5 => f64::INFINITY,
        6 => -f64::from(byte(data, 14)),
        _ => f64::from(byte(data, 14)) * 1.5,
    };
    let blur_passes = u32::from(byte(data, 15) % 40);
    let format = FORMATS[usize::from(byte(data, 16)) % FORMATS.len()];
    let quality = if byte(data, 17) == 0xff {
        None
    } else {
        Some(byte(data, 17))
    };

    let mut img = base.clone();
    let _ = img.resize(rw, rh);
    assert_bounded(&img);

    let _ = img.scale_down(rh, rw);
    assert_bounded(&img);

    let _ = img.cover_down(cw, ch, anchor);
    assert_bounded(&img);

    let _ = img.crop(cw, ch, offset, bg, anchor);
    assert_bounded(&img);

    let _ = img.pad(pw, ph, bg, anchor);
    assert_bounded(&img);

    let _ = img.rotate(angle, bg);
    assert_bounded(&img);

    img.flip().flop().blur(blur_passes);
    assert_bounded(&img);

    let mut fx = base;
    let _ = fx.scale(rw, rh);
    let _ = fx.resize_down(rw, rh);
    let _ = fx.cover(cw, ch, anchor);
    let _ = fx.contain(pw, ph, bg, anchor);
    fx.greyscale()
        .invert()
        .brightness(i32::from(byte(data, 18) as i8))
        .contrast(i32::from(byte(data, 19) as i8))
        .colorize(
            i32::from(byte(data, 20) as i8),
            i32::from(byte(data, 21) as i8),
            i32::from(byte(data, 22) as i8),
        );
    if let Ok(stamp) = manager.create(
        u32::from(byte(data, 23) % 8) + 1,
        u32::from(byte(data, 24) % 8) + 1,
    ) {
        fx.place(&stamp, anchor, offset, byte(data, 25));
    }
    assert_bounded(&fx);

    if let Ok(encoded) = img.encode(format, quality) {
        let _ = manager.read(encoded.to_bytes());
    }
    if let Ok(encoded) = fx.to_png() {
        let _ = manager.read(encoded.to_bytes());
    }
});
