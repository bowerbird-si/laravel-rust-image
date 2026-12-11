# Getting started

Install laravel-rust-image for Laravel for Rust integration, or laravel-rust-image-core for standalone pure-Rust raster processing.

## Choose a crate

| Crate | Purpose | Framework dependency |
| --- | --- | --- |
| `laravel-rust-image` | `ImageServiceProvider`, `ImageConfig`, `configured_manager`, `into_image_response`, `image_response`, plus re-exports of every core type. | `laravel-rust` 0.3 |
| `laravel-rust-image-core` | Standalone `ImageManager`, `ImageOptions`, `Image`, `Alignment`, `Color`, `Format`, `EncodedImage`, `Orientation`, `Error` and `is_svg`. | None |

Add the crate from crates.io:

```toml
[dependencies]
laravel-rust-image = "0.3"
```

For framework-free usage (CLI tools, background workers, libraries), depend on the core crate instead:

```toml
[dependencies]
laravel-rust-image-core = "0.3"
```

### Enable AVIF output (optional)

Add `features = ["avif"]` to either crate dependency to encode still AVIF:

```toml
[dependencies]
laravel-rust-image = { version = "0.3", features = ["avif"] }
```

Encode an image with `image.to_avif(Some(85))?`. The feature uses the
`image` crate's `avif` encoder, backed by `ravif` and `rav1e`. It stays pure
Rust with no copyleft dependency or NASM requirement and keeps the first-party
`unsafe_code = "forbid"` policy. Phase 1 is encode-only: reading AVIF input
always returns `Error::Unsupported(_)` in both default and `avif` builds until
phase 2 adds decoding (waiting for `rav1d` 1.1.1+).

> **Upgrading from 0.1.0:** AVIF uploads previously returned `Error::UnsupportedInput`
> and now return `Error::Unsupported(_)` in every build. Upload handlers matching
> unsupported formats should match `Error::UnsupportedInput | Error::Unsupported(_)`.
> See [Upgrading from 0.1.0 to 0.2.0](migrating-from-php.md#upgrading-from-010-to-020).

See [AVIF encoding](transforms-and-encoding.md#avif) for quality clamping,
Intervention parity details, metadata behavior, and optional `rav1e` assembly
acceleration on x86-64.

## Quick start: create a WebP thumbnail response

```rust
use laravel_rust_image::{Alignment, Color, Error, Image, into_image_response};

fn main() -> Result<(), Error> {
    let source = Image::create(640, 480)?
        .fill(Color::rgb(80, 120, 150))
        .to_png()?;
    let mut thumbnail = Image::read(source.to_bytes())?;
    thumbnail.cover(160, 160, Alignment::Center)?;
    let response = into_image_response(thumbnail.to_webp(Some(90))?);
    assert_eq!(response.headers()["content-type"], "image/webp");
    Ok(())
}
```

CI runs this exact snippet in [quickstart.rs](../crates/laravel-rust-image/examples/quickstart.rs).

## Choose an explicit input method

Unlike PHP's polymorphic `Image::read($mixed)`, Rust separates each input source into a dedicated method on `ImageManager`. No method fetches remote URLs:

| Method | Input | Notes |
| --- | --- | --- |
| `manager.read(&bytes)` | Encoded `&[u8]` slice | Checks `max_input_bytes`, rejects SVG (`Error::Svg`), detects format from magic bytes. |
| `manager.read_path(path)` | Local filesystem path | Streams the file through `read_stream`; never treats strings as URLs. |
| `manager.read_stream(reader)` | Any `std::io::Read` | Reads at most `max_input_bytes + 1` bytes so oversized streams fail cleanly. |
| `manager.read_base64(text)` | Standard base64 `&str` | Checks encoded length budget before decoding. |
| `manager.read_data_uri(uri)` | `data:image/<type>;base64,...` | Rejects `data:image/svg+xml` with `Error::Svg` before decoding. |
| `manager.create(w, h)` | Width and height (`u32`) | Creates a transparent RGBA8 canvas checked against `max_dimension` and `max_pixels`. |

Static helpers `Image::read(&bytes)`, `Image::create(w, h)` and `Image::manager()` use `ImageOptions::default()` and do not require a Laravel application.

## Register in Laravel for Rust

Add `ImageServiceProvider` to register the typed `ImageConfig` section and a singleton `ImageManager`:

```rust
use laravel::Application;
use laravel_rust_image::ImageServiceProvider;

let _app = Application::configure().with_providers(|providers| {
    providers.add(ImageServiceProvider);
});
```

Resolve the shared manager via `laravel::container::Inject<ImageManager>` in route handlers, `app.resolve::<ImageManager>().await` on an `Application`, or `configured_manager(&container).await` when you hold a `Container`. Override environment defaults in code with `with_config`:

| Environment variable | Default | Purpose |
| --- | --- | --- |
| `IMAGE_AUTO_ORIENTATION` | `true` | Apply EXIF orientation automatically on read. |
| `IMAGE_DECODE_ANIMATION` | `true` | Retain GIF animation frames, or decode only frame 0 when `false`. |
| `IMAGE_BLENDING_COLOR` | `ffffff` | Background RGB color for JPEG alpha flattening. |
| `IMAGE_STRIP` | `false` | Discard ICC profiles on read/encode. EXIF is never emitted. |
| `IMAGE_MAX_DIMENSION` | `8192` | Maximum width or height in pixels. |
| `IMAGE_MAX_PIXELS` | `24000000` | Total pixel budget across all frames. |
| `IMAGE_MAX_FRAMES` | `512` | Maximum GIF frame count. |
| `IMAGE_MAX_INPUT_BYTES` | `33554432` | Maximum encoded input size in bytes (32 MiB). |

Raster work is synchronous. In async handlers, move non-trivial decode/resize/encode work onto `tokio::task::spawn_blocking` or a background job, and always serve the `media_type()` returned by `EncodedImage` rather than trusting an uploaded filename.

## Next steps

- [Transforms and encoding](transforms-and-encoding.md) — every resize, crop, filter, watermark, animation and codec method.
- [Laravel integration](laravel.md) — provider configuration, `image_response`, `into_image_response` and async offloading.
- [Limits and security](limits-and-security.md) — resource budgets, SVG rejection and metadata stripping.
- [Cookbook](cookbook.md) — compiled, test-backed end-to-end recipes.
- [Troubleshooting](troubleshooting.md) — diagnosing `LimitExceeded`, alpha blending, animation and rotation pitfalls.
