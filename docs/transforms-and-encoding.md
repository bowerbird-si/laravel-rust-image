# Transforms and encoding

Resize, crop, frame, orient, filter, watermark and encode RGBA8 images and animated GIFs with Intervention Image v3 semantics.

## Sizing, cropping and framing

Every sizing method mutates `Image` in place, checks `ImageOptions` limits before mutating (so a failed call leaves the image unchanged), and applies across every frame of an animated GIF:

| Method | Aspect ratio | Enlarges? | Behavior |
| --- | --- | --- | --- |
| `resize(w, h)` | Independent axes | Yes | Sets each `Some` axis; `None` keeps the current axis length. |
| `resize_down(w, h)` | Independent axes | No | Same as `resize`, clamped to the current width and height. |
| `scale(w, h)` | Preserved | Yes | Fits proportionally inside the supplied `Some` axis bounds. |
| `scale_down(w, h)` | Preserved | No | Fits proportionally without enlarging either axis. |
| `cover(w, h, anchor)` | Preserved (crops) | Yes | Crops to match the target aspect ratio at `anchor`, then resizes to `(w, h)`. |
| `cover_down(w, h, anchor)` | Preserved (crops) | No | Same as `cover`, without enlarging past the cropped size. |
| `crop(w, h, offset, bg, anchor)` | Exact `(w, h)` | Pads with `bg` | Extracts a `(w, h)` rectangle at `anchor` plus `(dx, dy)`; uncovered pixels use `bg`. |
| `contain(w, h, bg, anchor)` | Preserved (pads) | Yes | Fits inside `(w, h)` and fills leftover canvas margins with `bg`. |
| `pad(w, h, bg, anchor)` | Preserved (pads) | No | Same as `contain`, without enlarging images smaller than `(w, h)`. |

Resampling uses a two-pass premultiplied area sampler so transparent RGB channels never bleed into neighboring opaque pixels.

### Alignment anchors

`Alignment` replaces Intervention's string positions with a typed enum (`Alignment::Center` is the `Default`):

`TopLeft`, `Top`, `TopRight`, `Left`, `Center`, `Right`, `BottomLeft`, `Bottom`, `BottomRight`.

## Orientation, mirroring and rotation

- `flip()` mirrors top-to-bottom (vertical).
- `flop()` mirrors left-to-right (horizontal).
- `rotate(degrees, background)` rotates **counterclockwise** in degrees (matching Intervention Image v3). Non-finite angles return `Error::InvalidGeometry`. Exact multiples of 90 degrees (`90.0`, `180.0`, `270.0`) use exact pixel transposition; oblique angles expand the canvas to the full geometric bounding box filled with `background` using nearest-neighbor sampling.
- `orient()` applies the decoded EXIF orientation at most once and resets the pending orientation to `Orientation::NoTransforms`. When `ImageOptions::auto_orientation` is `true` (default), `read` already calls `orient()`.

## Colors, pixel filters and watermarks

Construct `Color` with `Color::rgb(r, g, b)`, `Color::rgba(r, g, b, a)`, `Color::WHITE`, `Color::TRANSPARENT`, or `FromStr` parsing for 3/4/6/8-digit hex strings (with or without `#`) and `"transparent"` (case-insensitive):

```rust
use laravel_rust_image::Color;

let hex: Color = "#205080".parse()?;
let translucent: Color = "20508080".parse()?;
let clear: Color = "transparent".parse()?;
assert_eq!(hex.channels(), [32, 80, 128, 255]);
assert_eq!(translucent.channels()[3], 128);
assert_eq!(clear, Color::TRANSPARENT);
```

Filter and painting methods return `&mut Image` for chaining:

- `greyscale()` — converts RGB to luminance while preserving alpha.
- `invert()` — inverts RGB channels while preserving alpha.
- `brightness(level)` — signed percentage clamped to `-100..=100`.
- `contrast(level)` — signed percentage clamped to `-100..=100`.
- `colorize(red, green, blue)` — shifts each RGB channel by a percentage clamped to `-100..=100`.
- `blur(passes)` — repeats a 3×3 Gaussian filter, capped at **32 passes**.
- `fill(color)` — alpha-blends `color` over the entire canvas.
- `fill_region(color, x, y)` — 4-connected flood-fill starting at `(x, y)` on pixels matching the starting pixel.
- `place(&watermark, anchor, offset, opacity)` — composites frame 0 of `watermark` onto every frame of `self` at `anchor` plus `offset` with `opacity` clamped to `0..=100`.

## Inspection and animated GIFs

Inspect dimensions, metadata and frames at any point:

- `width()`, `height()`, `dimensions()`, `aspect_ratio()`
- `source_format() -> Option<Format>` (`None` for synthetic `Image::create` canvases)
- `pick_color(x, y) -> Option<Color>` (frame 0)
- `is_animated()`, `frame_count()`, `frame_delay_ms(index)`

GIF is the only format that retains multiple frames across decode and encode. Set `options.decode_animation = false` when you only need frame 0 from uploaded GIFs. Encoding an animated image to PNG, JPEG, WebP or BMP encodes frame 0.

## Encoding and `EncodedImage`

| Method | Output format | Quality parameter |
| --- | --- | --- |
| `encode(format, quality)` | Explicit `Format` | `Option<u8>`, defaults to `75`, clamped `1..=100`. |
| `encode_auto(quality)` | `source_format()`, or `Format::Jpeg` if `None` | Applied when format is JPEG or WebP. |
| `encode_by_media_type(mime, quality)` | Parsed from `"image/*"` MIME type | Rejects non-`image/` strings with `Error::UnsupportedInput`. |
| `encode_by_extension(ext, quality)` | Parsed from `"jpg"`, `".png"`, `"webp"`, etc. | Rejects strings containing `'/'`. |
| `encode_by_path(path, quality)` | Parsed from `path.extension()` | Encodes in memory without writing to disk. |
| `save(path, quality)` | Same as `encode_by_path` | Encodes and writes directly to a local file. |
| `to_jpeg(quality)` | `Format::Jpeg` | Alpha flattened over `options.blending_color`. |
| `to_png()` | `Format::Png` | RGBA8 lossless; preserves ICC profile unless `strip` is true. |
| `to_gif()` | `Format::Gif` | Preserves animation frames, delays and loop count. |
| `to_webp(quality)` | `Format::Webp` | **`Some(100)` encodes lossless WebP**; `1..=99` (default `75`) encodes lossy WebP. |
| `to_avif(quality)` | `Format::Avif` | Encode the first frame when the `avif` feature is enabled. |
| `to_bmp()` | `Format::Bmp` | RGB8 bitmap. |

`EncodedImage` provides:

- `to_bytes(&self) -> &[u8]` and `into_bytes(self) -> Vec<u8>`
- `size(&self) -> usize`
- `format(&self) -> Format` and `media_type(&self) -> &'static str`
- `to_data_uri(&self) -> String` (`data:<mime>;base64,...`)
- `save(&self, path) -> Result<(), Error>`


## AVIF

With the `avif` Cargo feature, `image.to_avif(Some(85))?` encodes the first frame
as a still AVIF image and preserves its alpha channel. Quality defaults to 75
and is clamped to 1–100. PHP's GD driver accepts quality 0 and raises
`ValueError` above 100. AVIF output does not embed ICC or EXIF.

Use `Format::Avif`, `image/avif`, `image/x-avif`, or a path ending in `.avif` to
choose AVIF output. Format names are recognized even without the feature, but an
encode then returns `Error::Unsupported`. AVIF decoding always returns
`Error::Unsupported` in phase 1. Phase 2 will add decoding.

### Optional assembly acceleration

The encoder does not enable assembly and does not require NASM. If your x86-64
application build already has NASM, you can opt into `rav1e` 0.8's assembly
through Cargo feature unification:

```toml
[target.'cfg(target_arch = "x86_64")'.dependencies]
rav1e = { version = "0.8", default-features = false, features = ["asm"] }
```

Cargo applies this to the shared `rav1e` 0.8 dependency used by `ravif`. Neither
image crate exposes an `avif-asm` feature.
