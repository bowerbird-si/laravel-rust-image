# Migrating from PHP

Map Intervention Image v3 and intervention/image-laravel v4 calls to their typed Rust counterparts and review codec differences.

## Side-by-side example

PHP (`intervention/image-laravel`):

```php
use Intervention\Image\Laravel\Facades\Image;

$thumb = Image::read($bytes)->cover(160, 160)->toWebp(90);
return response((string) $thumb, 200, ['Content-Type' => $thumb->mediaType()]);
```

Rust (`laravel-rust-image`):

```rust
use laravel_rust_image::{Alignment, Image, into_image_response};

let mut thumb = Image::read(&bytes)?;
thumb.cover(160, 160, Alignment::Center)?;
let response = into_image_response(thumb.to_webp(Some(90))?);
```

## API mapping

| PHP (`intervention/image` v3 / `image-laravel` v4) | Rust (`laravel-rust-image`) |
| --- | --- |
| `Image::read($bytes)` / `Image::decodeBinary($bytes)` | `Image::read(&bytes)` or `manager.read(&bytes)` |
| `Image::read($path)` | `manager.read_path(path)` |
| `Image::read($stream)` | `manager.read_stream(reader)` |
| `Image::read($base64)` / `Image::read($dataUri)` | `manager.read_base64(text)` / `manager.read_data_uri(uri)` |
| `Image::create($w, $h)` / `Image::createImage($w, $h)` | `Image::create(w, h)?` or `manager.create(w, h)?` |
| `app('intervention.image')` | `Inject<ImageManager>` or `configured_manager(&container).await?` |
| `resize`, `resizeDown`, `scale`, `scaleDown` | `resize`, `resize_down`, `scale`, `scale_down` (`None` omits an axis) |
| `cover`, `coverDown`, `crop`, `pad`, `contain` | Same names with typed `Alignment` and `Color` arguments |
| `flip`, `flop`, `rotate`, `orient` | Same names (positive `rotate` is counterclockwise) |
| `greyscale`, `invert`, `brightness`, `contrast`, `colorize`, `blur` | Same names (`blur` capped at 32 passes) |
| `fill($color)`, `fill($color, $x, $y)`, `place(...)` | `fill(color)`, `fill_region(color, x, y)`, `place(&stamp, anchor, offset, opacity)` |
| `encode()`, `toPng()`, `toJpeg()`, `toWebp()`, `toGif()`, `toBmp()` | `encode_auto(None)`, `to_png()`, `to_jpeg(q)`, `to_webp(q)`, `to_gif()`, `to_bmp()` |
| `toAvif($quality = 75)`, `Format::AVIF` | `to_avif(quality)`, `Format::Avif` (enable the `avif` Cargo feature) |
| `encodeByMediaType`, `encodeByExtension`, `encodeByPath`, `save` | `encode_by_media_type`, `encode_by_extension`, `encode_by_path`, `save` |
| `(string) $encoded`, `$encoded->mediaType()`, `$encoded->toDataUri()` | `encoded.to_bytes()`, `encoded.media_type()`, `encoded.to_data_uri()` |
| `Response::image($image)` | `image_response(&image, None, None)?` or `into_image_response(encoded)` |
| `vendor:publish` / `config/intervention-image.php` | Typed `ImageConfig` (`with_config`) or `IMAGE_*` env vars |

## Behavioral differences from PHP

- **Single pure-Rust engine:** Images stay in RGBA8 in memory with pure Rust codecs rather than loading GD, Imagick or Vips. Native driver handles, dynamic driver switching, and custom PHP modifier/encoder/decoder classes are not exposed.
- **Supported formats:** JPEG, PNG, GIF, WebP and BMP are supported by default. JPEG 2000, TIFF and HEIC return `Error::UnsupportedInput`, and SVG returns `Error::Svg`. Only GIF retains multi-frame animations.
- **AVIF:** PHP uses the installed GD or Imagick driver's AVIF capability. Rust uses the opt-in `avif` Cargo feature (pure Rust, no NASM) in both the standalone and Laravel crates. Phase 1 is encode-only for still frame 0 with `.avif`, `image/avif`, and `image/x-avif`: quality defaults to `75` and clamps to `1..=100` (whereas PHP GD accepts `0` and raises `ValueError` above `100`), alpha is preserved, and ICC/EXIF metadata are not embedded. AVIF input always returns `Error::Unsupported(_)` until phase 2 adds decoding (waiting for `rav1d` 1.1.1+).
- **Colors:** `Color::from_str` parses 3/4/6/8-digit hex strings (with or without `#`) and `"transparent"`. CSS named colors, `rgb(...)`, HSL and CMYK strings do not parse as `Color`.
- **Codec output:** Encoded bytes and file sizes differ from GD/Imagick. JPEG and WebP accept `Option<u8>` quality (default 75, clamped `1..=100`); WebP quality `Some(100)` encodes lossless WebP. GIF palettes and transparent RGB values can differ.
- **Rotation, placement and blur:** Oblique rotation uses nearest-neighbor sampling on the full geometric bounding box, which can be larger than GD's canvas. Partial-opacity `place` uses standard alpha compositing. `blur` is capped at 32 passes.
- **Metadata:** EXIF orientation is applied at most once and EXIF/XMP/DPI metadata are never emitted. ICC profiles pass through on JPEG, PNG and WebP unless `strip` is enabled.

## Upgrading from 0.1.0 to 0.2.0

`0.2.0` adds opt-in still AVIF encoding (`features = ["avif"]`), `Format::Avif`, `image/avif`, `image/x-avif`, `.avif`, and `Image::to_avif`.

**Breaking change:** Reading AVIF input previously returned `Error::UnsupportedInput` and now returns `Error::Unsupported(_)` in both default and `avif` builds. Update upload error handlers to match both variants:

```rust
// 0.1.0
matches!(error, Error::UnsupportedInput)

// 0.2.0
matches!(error, Error::UnsupportedInput | Error::Unsupported(_))
```

See [Limits and security](limits-and-security.md) for resource budgets, [Troubleshooting](troubleshooting.md) for common surprises, and the [coverage matrix](https://github.com/bowerbird-si/laravel-rust-image/blob/main/parity.toml) for every tested and planned ability.
