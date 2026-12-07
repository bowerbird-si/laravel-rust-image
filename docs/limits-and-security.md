# Limits and security

Configure ImageOptions budgets to defend against decompression bombs, animated GIF amplification, SVG uploads and metadata leaks.

## Resource budgets (`ImageOptions`)

Every decode, canvas creation and resize validates dimensions, total pixels across frames, frame count and encoded input length before allocating or mutating buffers:

| Field | Default | Protects against |
| --- | --- | --- |
| `max_input_bytes` | `33_554_432` (32 MiB) | Oversized uploads, streams (`read_stream`) and base64 payloads (`read_base64`). |
| `max_dimension` | `8_192` px | Extreme single-axis dimensions (`8192 × 1` or huge aspect ratios). |
| `max_pixels` | `24_000_000` | Decompression bombs and multi-frame GIF memory blow-ups (`width * height * frames <= max_pixels`). |
| `max_frames` | `512` | High-frame-count GIFs exhausting CPU or memory during transforms. |

Resampling also caps intermediate horizontal buffers (at most `max_pixels` and at most 128 MiB of premultiplied accumulators) and total resampling work across frames (`4 × max_pixels / frames`). If a transform exceeds a budget, `Image` returns `Error::LimitExceeded` and leaves its existing frames untouched.

For public avatar or thumbnail endpoints, tighten these defaults explicitly:

```rust
use laravel_rust_image::{ImageManager, ImageOptions};

let mut options = ImageOptions::default();
options.max_dimension = 2048;
options.max_pixels = 4_000_000;
options.max_frames = 60;
options.max_input_bytes = 5 * 1024 * 1024;
options.strip = true;
let manager = ImageManager::new(options);
```

## Explicit SVG rejection

SVG files can contain scripts, external references and XML entities. This crate is strictly a raster engine:

- `manager.read(&bytes)` inspects the leading bytes with `is_svg(bytes)` (handling UTF-8 BOMs, `<?xml ...?>` declarations, XML comments, `<svg ...>` and `<!DOCTYPE svg ...>`) and rejects SVG with `Error::Svg`.
- `manager.read_data_uri(uri)` explicitly rejects `data:image/svg+xml...` with `Error::Svg` before base64 decoding.
- Even if an SVG is obfuscated past the prefix hint, the decoder only accepts JPEG, PNG, GIF, WebP and BMP. Recognized AVIF returns `Error::Unsupported`, and unrecognized formats return `Error::UnsupportedInput`.

## Local-only inputs (no URL fetching)

`ImageManager` never fetches HTTP or HTTPS URLs. `read_path` opens a local file via `std::fs::File::open` and streams it through `read_stream` with the `max_input_bytes` cap. If your application accepts remote URLs, fetch and validate them yourself (including SSRF checks and response size caps) before passing the bytes to `manager.read(&bytes)`.

## Metadata: EXIF, XMP and ICC profiles

- **EXIF and XMP:** Never re-emitted on encode, regardless of `options.strip`. When `auto_orientation` is `true` (default), EXIF orientation is applied to the pixels on read and discarded.
- **ICC color profiles:** Preserved on JPEG, PNG and WebP output when `options.strip` is `false` (default). Set `options.strip = true` (or `IMAGE_STRIP=true`) to discard ICC profiles on untrusted uploads as well. Opt-in AVIF output never embeds ICC profiles or EXIF/XMP metadata.

## Safe content types and filenames

Never derive HTTP `Content-Type` headers or storage extensions from an uploaded filename. Always use `encoded.media_type()` or `into_image_response(encoded)` / `image_response(...)`, which set `Content-Type` from the actual encoded `Format`.
