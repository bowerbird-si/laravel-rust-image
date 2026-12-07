# Troubleshooting

Common fixes for LimitExceeded budgets, deferred provider config errors, SVG rejection, JPEG alpha flattening, GIF animation and rotation direction.

## `Error` reference (`laravel_rust_image::Error`)

| Variant | Cause | Fix |
| --- | --- | --- |
| `Error::LimitExceeded` | Input bytes, dimensions, total pixels across frames, frame count, or resampling buffer exceeded `ImageOptions` | Inspect `max_input_bytes`, `max_dimension`, `max_pixels`, and `max_frames`, or disable animation decoding |
| `Error::InvalidGeometry` | Zero width/height or non-finite rotation angle | Pass positive dimensions and finite degrees |
| `Error::UnsupportedInput` | Unrecognized or unsupported input format (TIFF, HEIC, JPEG 2000), invalid base64, or malformed data URI | Validate upload format up front; use JPEG, PNG, GIF, WebP, or BMP |
| `Error::Unsupported(_)` | AVIF decoding is unavailable, or AVIF encoding was requested without its feature | Use a supported input format, or enable `avif` for encoding |
| `Error::Svg` | Input contains SVG markup (never rendered by this raster engine) | Reject SVG uploads with a 415/422 response or handle them separately |
| `Error::InvalidColor` | Color string is not 3/4/6/8-digit hex or `"transparent"` | Pass hex (`#ffffff`) or `Color::rgb(...)` / `Color::rgba(...)` |
| `Error::Codec(_)` | Underlying raster decoder/encoder rejected corrupted or incompatible data | Inspect the wrapped `image::ImageError` and reject invalid uploads |
| `Error::Webp(_)` | WebP encoder rejected the frame or parameters | Check image dimensions and WebP quality (`1..=100`) |
| `Error::Io(_)` | File or stream read/write failed | Check path permissions, disk space, and reader state |

## `Error::LimitExceeded` on dimensions below `max_dimension`

**Symptom:** Decoding a GIF or calling `resize` returns `Error::LimitExceeded` even though both width and height are smaller than `max_dimension`.

**Cause:** Three separate budgets can trigger `Error::LimitExceeded`:
1. `max_pixels` counts total pixels **across all frames** (`width * height * frame_count`), so a 500×500 GIF with 100 frames requires 25,000,000 pixels and exceeds the 24,000,000 default.
2. Two-pass resampling bounds the intermediate horizontal buffer (`new_width * old_height`) and total sample work across frames (`4 * max_pixels / frames`).
3. `read_stream` and `read_base64` enforce `max_input_bytes` before full decoding.

**Fix:** Inspect `options.max_pixels`, `options.max_frames` and `options.max_input_bytes`. For animated uploads where only a still preview is needed, set `options.decode_animation = false` so only frame 0 is decoded.

## `Error::Svg` or `Error::UnsupportedInput` when reading an upload

**Symptom:** `manager.read(...)` or `manager.read_data_uri(...)` fails with `Error::Svg` or `Error::UnsupportedInput`.

**Cause:** The decoder supports JPEG, PNG, GIF, WebP and BMP. SVGs are rejected explicitly (`Error::Svg`); TIFF, HEIC, JPEG 2000, corrupted base64, and data URIs missing the `data:image/<type>;base64,` prefix return `Error::UnsupportedInput`.

**Fix:** Validate supported upload formats up front and return a 422/415 response for `Error::Svg` and `Error::UnsupportedInput`.

## AVIF returns `Error::Unsupported`

- For output, enable the `avif` Cargo feature in the crate you depend on.
- For input, use JPEG, PNG, GIF, WebP or BMP. Phase 2 will add AVIF decoding.
- If the build asks for NASM, check whether another dependency enabled
  `rav1e/asm`. The `avif` feature alone does not require NASM.

## Invalid `IMAGE_BLENDING_COLOR` fails only on the first request

**Symptom:** Starting the app with `IMAGE_BLENDING_COLOR=oops` succeeds, then resolving `ImageManager` fails at request time.

**Cause:** `ServiceProvider::config` cannot return a `Result`, so `ImageServiceProvider` records environment parse failures and surfaces them when `ImageManager` is first resolved from the container.

**Fix:** Use a valid 3/4/6/8-digit hex string (with or without `#`) or `"transparent"`, or validate eagerly at startup by calling `ImageConfig::from_env(&env)?`.

## Transparent PNG turns white when saved as JPEG

**Symptom:** Converting a transparent PNG or `Image::create` canvas to JPEG fills transparent pixels with white (or another unexpected color).

**Cause:** JPEG has no alpha channel, so `to_jpeg` composites each pixel over `options.blending_color` (default `Color::WHITE`, `#ffffff`).

**Fix:** Set `options.blending_color` (or `IMAGE_BLENDING_COLOR`) to match your target page background, or encode to PNG/WebP (`to_png()`, `to_webp(...)`) to preserve transparency.

## Animated GIF stops animating after encoding

**Symptom:** An animated GIF renders as a single static frame after encoding.

**Cause:** Only `Format::Gif` retains multiple frames; `to_png()`, `to_webp()`, `to_jpeg()` and `to_bmp()` encode frame 0. Also, setting `options.decode_animation = false` discards frames after frame 0 on read.

**Fix:** Keep `decode_animation = true` and call `to_gif()` (or `encode_auto(None)` on a GIF source) when you want to preserve animation.

## `image_response(&image, None, None)` returns `image/jpeg` for a generated image

**Symptom:** Calling `image_response(&Image::create(64, 64)?, None, None)` sends `Content-Type: image/jpeg` instead of PNG.

**Cause:** Passing `None` as the format calls `encode_auto`, which uses `image.source_format()` and falls back to `Format::Jpeg` when `source_format()` is `None` (images created in memory with `Image::create`).

**Fix:** Pass an explicit format such as `image_response(&image, Some(Format::Png), None)?`, or encode first and call `into_image_response(image.to_png()?)`.

## `rotate(90.0, ...)` rotates counterclockwise instead of clockwise

**Symptom:** `image.rotate(90.0, Color::WHITE)` turns the image 90 degrees left (counterclockwise) rather than right.

**Cause:** Following Intervention Image v3, positive angles rotate **counterclockwise**.

**Fix:** Pass `-90.0` (or `270.0`) for a 90-degree clockwise rotation.

## `blur(64)` looks identical to `blur(32)`

**Symptom:** Passing blur values higher than 32 has no extra effect.

**Cause:** `Image::blur` caps the 3×3 Gaussian filter at 32 passes to bound worst-case CPU time on large images.

**Fix:** Use values in `1..=32`, or downscale before blurring and upscale if you need a wider soft backdrop.

## Static `Image::read` ignores `ImageServiceProvider` settings

**Symptom:** `IMAGE_MAX_DIMENSION` or `with_config` overrides do not take effect when calling `Image::read(&bytes)`.

**Cause:** Static helpers `Image::read`, `Image::create` and `Image::manager()` always use `ImageOptions::default()` and do not read the Laravel container.

**Fix:** Inject `Inject<ImageManager>` in handlers, call `app.resolve::<ImageManager>().await`, or call `configured_manager(&container).await?` and invoke `manager.read(...)` on that instance.
