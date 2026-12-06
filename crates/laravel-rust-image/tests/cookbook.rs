//! Verified recipes from `docs/cookbook.md`.

use std::io::Cursor;
use std::path::Path;

use laravel::Application;
use laravel_rust_image::{
    Alignment, Color, Error, Format, Image, ImageConfig, ImageManager, ImageOptions, ImageServiceProvider,
    image_response, into_image_response, is_svg,
};

#[test]
fn recipe_responsive_webp_and_jpeg_thumbnails() -> Result<(), Error> {
    let source = Image::create(640, 480)?.fill(Color::rgb(64, 112, 160)).to_png()?;

    let mut square = Image::read(source.to_bytes())?;
    square.cover(160, 160, Alignment::Center)?;
    assert_eq!(square.dimensions(), (160, 160));
    let webp = square.to_webp(Some(85))?;
    assert_eq!(webp.media_type(), "image/webp");
    assert_eq!(webp.format(), Format::Webp);

    let mut preview = Image::read(source.to_bytes())?;
    preview.scale_down(Some(320), None)?;
    assert_eq!(preview.dimensions(), (320, 240));
    let jpeg = preview.to_jpeg(Some(82))?;
    assert_eq!(jpeg.media_type(), "image/jpeg");

    let lossless = square.to_webp(Some(100))?;
    assert!(lossless.size() > 0);
    Ok(())
}

#[test]
fn recipe_contain_and_watermark() -> Result<(), Error> {
    let bg: Color = "#f4f6f8".parse()?;
    let accent: Color = "#205080".parse()?;
    let stamp_color: Color = "#ffffff".parse()?;

    let mut card = Image::create(200, 100)?;
    card.fill(accent);
    card.contain(240, 240, bg, Alignment::Center)?;
    assert_eq!(card.dimensions(), (240, 240));
    assert_eq!(card.pick_color(0, 0), Some(bg));

    let mut stamp = Image::create(32, 16)?;
    stamp.fill(stamp_color);
    card.place(&stamp, Alignment::BottomRight, (12, 12), 75);

    let encoded = card.to_png()?;
    assert!(encoded.to_data_uri().starts_with("data:image/png;base64,"));
    Ok(())
}

#[test]
fn recipe_animated_gif_and_first_frame() -> Result<(), Error> {
    let gif_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/fixtures/checker-animated.bin");

    // Default manager retains all GIF frames.
    let mut animated = Image::manager().read_path(&gif_path)?;
    assert!(animated.is_animated());
    let frames = animated.frame_count();
    assert!(frames > 1);
    assert!(animated.frame_delay_ms(0).is_some());

    animated.scale_down(Some(16), None)?;
    let gif_out = animated.to_gif()?;
    let decoded_gif = Image::read(gif_out.to_bytes())?;
    assert_eq!(decoded_gif.frame_count(), frames);

    // Static formats use frame 0; decode_animation = false decodes only frame 0 up front.
    let mut options = ImageOptions::default();
    options.decode_animation = false;
    let first_only = ImageManager::new(options).read_path(&gif_path)?;
    assert!(!first_only.is_animated());
    assert_eq!(first_only.frame_count(), 1);
    assert_eq!(first_only.to_png()?.media_type(), "image/png");
    Ok(())
}

#[test]
fn recipe_orientation_rotation_and_filters() -> Result<(), Error> {
    let mut img = Image::create(40, 20)?;
    img.fill(Color::rgb(120, 160, 200));

    // Positive degrees rotate counterclockwise; 90 degrees swaps 40x20 to 20x40.
    img.rotate(90.0, Color::WHITE)?;
    assert_eq!(img.dimensions(), (20, 40));

    img.flip().flop().greyscale().brightness(10).contrast(5).blur(2);
    let pixel = img.pick_color(10, 20).expect("pixel inside bounds");
    assert_eq!(pixel.channels()[0], pixel.channels()[1]);
    assert_eq!(pixel.channels()[1], pixel.channels()[2]);

    // Flood-fill a contiguous flat region with a new color.
    let mut flat = Image::create(16, 16)?;
    flat.fill(Color::WHITE);
    flat.fill_region(Color::rgb(10, 20, 30), 0, 0);
    assert_eq!(flat.pick_color(15, 15), Some(Color::rgb(10, 20, 30)));
    Ok(())
}

#[test]
fn recipe_upload_limits_and_svg_rejection() -> Result<(), Error> {
    let mut options = ImageOptions::default();
    options.max_dimension = 1024;
    options.max_pixels = 1_000_000;
    options.max_frames = 30;
    options.max_input_bytes = 2 * 1024 * 1024;
    options.strip = true;
    let manager = ImageManager::new(options);

    let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><rect width='10' height='10'/></svg>";
    assert!(is_svg(svg));
    assert!(matches!(manager.read(svg), Err(Error::Svg)));
    assert!(matches!(
        manager.read_data_uri("data:image/svg+xml;base64,PHN2Zy8+"),
        Err(Error::Svg)
    ));

    // Oversized canvas or stream is rejected before allocating unbounded memory.
    assert!(matches!(manager.create(2048, 16), Err(Error::LimitExceeded)));
    let valid_png = Image::create(16, 16)?.to_png()?;
    let decoded = manager.read_stream(Cursor::new(valid_png.to_bytes()))?;
    assert_eq!(decoded.dimensions(), (16, 16));
    Ok(())
}

#[tokio::test]
async fn recipe_laravel_provider_and_responses() -> Result<(), Error> {
    let mut custom = ImageConfig::default();
    custom.options.max_dimension = 2048;
    custom.options.blending_color = "#102030".parse()?;
    custom.options.strip = true;

    let app = Application::configure()
        .with_config(move |config, _| {
            config.set(custom.clone());
        })
        .with_providers(|providers| {
            providers.add(ImageServiceProvider);
        })
        .create();

    let manager = app.resolve::<ImageManager>().await;
    assert_eq!(manager.options().max_dimension, 2048);
    assert!(manager.options().strip);

    // Offload synchronous raster work onto a blocking thread in async handlers.
    let manager_for_task = manager.clone();
    let encoded = tokio::task::spawn_blocking(move || -> Result<_, Error> {
        let mut canvas = manager_for_task.create(120, 80)?;
        canvas.fill(Color::rgba(40, 120, 200, 128));
        canvas.to_jpeg(Some(85))
    })
    .await
    .expect("blocking task completed")?;

    let jpeg_response = into_image_response(encoded);
    assert_eq!(jpeg_response.headers()["content-type"], "image/jpeg");

    // Or encode and wrap in one call, using source format (or JPEG for new canvases).
    let png_bytes = manager.create(32, 32)?.to_png()?;
    let png_img = manager.read(png_bytes.to_bytes())?;
    let auto_response = image_response(&png_img, None, None)?;
    assert_eq!(auto_response.headers()["content-type"], "image/png");
    Ok(())
}
