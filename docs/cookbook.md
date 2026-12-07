# Cookbook

Compiled recipes for WebP, JPEG and AVIF thumbnails, watermarking, animated GIFs, pixel filters, upload limits and Laravel HTTP responses.

Every snippet below is compiled and verified in [tests/cookbook.rs](../crates/laravel-rust-image/tests/cookbook.rs) or [tests/integration.rs](../crates/laravel-rust-image/tests/integration.rs).

## 1. Generate responsive WebP and JPEG thumbnails

Crop a square thumbnail with `cover`, build a proportional preview that never upscales with `scale_down`, and encode both lossy and lossless WebP (`Some(100)`) or JPEG outputs.

```rust
use laravel_rust_image::{Alignment, Color, Error, Format, Image};

fn make_thumbnails() -> Result<(), Error> {
    let source = Image::create(640, 480)?
        .fill(Color::rgb(64, 112, 160))
        .to_png()?;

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

    // WebP quality 100 selects lossless encoding.
    let lossless = square.to_webp(Some(100))?;
    assert!(lossless.size() > 0);
    Ok(())
}
```

## 2. Letterbox an image and composite a semi-transparent watermark

Use `contain` to fit an image inside a fixed canvas with a parsed hex background color, then stamp a corner watermark with `place` at 75% opacity and encode as a base64 data URI.

```rust
use laravel_rust_image::{Alignment, Color, Error, Image};

fn letterbox_and_watermark() -> Result<(), Error> {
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
```

## 3. Transform animated GIFs or extract only the first frame

By default `ImageManager` retains every frame and delay of an animated GIF across transforms and `to_gif()`. Set `decode_animation = false` to decode only frame 0 when producing static previews.

```rust
use std::path::Path;
use laravel_rust_image::{Error, Image, ImageManager, ImageOptions};

fn handle_gif(gif_path: &Path) -> Result<(), Error> {
    // Default manager keeps all GIF frames across scale_down and to_gif.
    let mut animated = Image::manager().read_path(gif_path)?;
    assert!(animated.is_animated());
    let frames = animated.frame_count();
    assert!(animated.frame_delay_ms(0).is_some());

    animated.scale_down(Some(16), None)?;
    let gif_out = animated.to_gif()?;
    let decoded_gif = Image::read(gif_out.to_bytes())?;
    assert_eq!(decoded_gif.frame_count(), frames);

    // Decode only frame 0 when you only need a static thumbnail.
    let mut options = ImageOptions::default();
    options.decode_animation = false;
    let first_only = ImageManager::new(options).read_path(gif_path)?;
    assert!(!first_only.is_animated());
    assert_eq!(first_only.frame_count(), 1);
    assert_eq!(first_only.to_png()?.media_type(), "image/png");
    Ok(())
}
```

## 4. Rotate, filter and flood-fill pixels

Chain `rotate` (counterclockwise degrees), `flip`, `flop`, `greyscale`, `brightness`, `contrast`, `blur` and 4-connected `fill_region`.

```rust
use laravel_rust_image::{Color, Error, Image};

fn apply_filters() -> Result<(), Error> {
    let mut img = Image::create(40, 20)?;
    img.fill(Color::rgb(120, 160, 200));

    // Positive degrees rotate counterclockwise; 90 degrees swaps 40x20 to 20x40.
    img.rotate(90.0, Color::WHITE)?;
    assert_eq!(img.dimensions(), (20, 40));

    img.flip().flop().greyscale().brightness(10).contrast(5).blur(2);
    let pixel = img.pick_color(10, 20).expect("pixel inside bounds");
    assert_eq!(pixel.channels()[0], pixel.channels()[1]);
    assert_eq!(pixel.channels()[1], pixel.channels()[2]);

    // Flood-fill a contiguous region matching the starting pixel.
    let mut flat = Image::create(16, 16)?;
    flat.fill(Color::WHITE);
    flat.fill_region(Color::rgb(10, 20, 30), 0, 0);
    assert_eq!(flat.pick_color(15, 15), Some(Color::rgb(10, 20, 30)));
    Ok(())
}
```

## 5. Enforce upload limits and reject SVGs

Configure tighter `ImageOptions` on a dedicated upload `ImageManager`, stream untrusted bytes through `read_stream`, and reject SVGs with `Error::Svg` and oversized inputs with `Error::LimitExceeded`.

```rust
use std::io::Cursor;
use laravel_rust_image::{Error, Image, ImageManager, ImageOptions, is_svg};

fn guard_uploads() -> Result<(), Error> {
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

    assert!(matches!(manager.create(2048, 16), Err(Error::LimitExceeded)));
    let valid_png = Image::create(16, 16)?.to_png()?;
    let decoded = manager.read_stream(Cursor::new(valid_png.to_bytes()))?;
    assert_eq!(decoded.dimensions(), (16, 16));
    Ok(())
}
```

## 6. Wire `ImageServiceProvider` and return typed HTTP responses in Laravel

Configure `ImageConfig` via `with_config`, resolve the shared `ImageManager` singleton with `app.resolve::<ImageManager>().await` (or `configured_manager(&container).await?` when you hold a `Container`), offload synchronous encoding onto `tokio::task::spawn_blocking`, and wrap the result with `into_image_response` or `image_response`.

```rust
use laravel::Application;
use laravel_rust_image::{
    Color, Error, ImageConfig, ImageManager, ImageServiceProvider, image_response,
    into_image_response,
};

async fn laravel_image_flow() -> Result<(), Error> {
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

    let png_bytes = manager.create(32, 32)?.to_png()?;
    let png_img = manager.read(png_bytes.to_bytes())?;
    let auto_response = image_response(&png_img, None, None)?;
    assert_eq!(auto_response.headers()["content-type"], "image/png");
    Ok(())
}
```

## 7. Encode an AVIF thumbnail response (`avif` feature)

Enable `laravel-rust-image = { version = "0.2", features = ["avif"] }` to encode still RGBA8 AVIF responses in pure Rust without NASM. Reading AVIF input returns `Error::Unsupported(_)` until phase 2 adds decoding, so match `Error::UnsupportedInput | Error::Unsupported(_)` on upload routes.

```rust
use std::io::Cursor;
use laravel::Application;
use laravel_rust_image::{
    Alignment, Color, Error, Format, ImageManager, ImageServiceProvider, into_image_response,
};

async fn avif_thumbnail_response() -> Result<(), Error> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(ImageServiceProvider);
        })
        .with_env("IMAGE_MAX_DIMENSION", "64")
        .create();

    let manager = app.resolve::<ImageManager>().await;
    let input = manager.create(16, 12)?.fill(Color::rgb(63, 133, 201)).to_png()?;
    let mut image = manager.read_stream(Cursor::new(input.to_bytes()))?;
    image.cover(8, 6, Alignment::Center)?;

    let encoded = image.to_avif(Some(90))?;
    assert_eq!(encoded.format(), Format::Avif);
    assert!(matches!(manager.read(encoded.to_bytes()), Err(Error::Unsupported(_))));

    let response = into_image_response(encoded);
    assert_eq!(response.headers()["content-type"], "image/avif");
    Ok(())
}
```

See [AVIF encoding](transforms-and-encoding.md#avif) for quality clamping, metadata behavior, and optional x86-64 `rav1e` assembly acceleration.
