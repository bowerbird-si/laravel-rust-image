# Threat model

This document describes the security boundaries, threats, and mitigations for `laravel-rust-image` (`security_sensitive = true`). An image processing library decodes attacker-controlled raster uploads (JPEG, PNG, GIF, WebP, BMP, EXIF metadata, ICC profiles) inside web application processes. Malformed headers, oversized chunk lengths, decompression bombs, or quadratic resampling can exhaust memory or CPU and bring down application workers.

## 1. Assets and security goals

- **Memory and CPU availability:** Decoding, reading metadata (EXIF orientation, ICC profiles, animation headers), resizing, compositing, and re-encoding untrusted bytes must strictly respect configured input-size, dimension, pixel-count, frame-count, and work budgets without panicking or allocating unbounded memory.
- **Format safety:** Never interpret SVG/XML markup as a raster image or pass unsanitized active SVG content where a raster image is expected.
- **Filesystem confinement:** Path-based `read` and `save` APIs operate only on explicit paths supplied by application code; errors never leak unrelated memory or filesystem contents.

## 2. Trust boundaries and entry points

1. **Untrusted image bytes** passed to `ImageManager::read`, `Image::read`, EXIF/orientation readers, and format encoders (HTTP multipart uploads, base64 data URIs, object storage blobs). Inputs may be truncated, corrupted, polyglot, deeply animated, or carry spoofed chunk sizes.
2. **Untrusted dimension/transform parameters** (when applications forward crop/resize query parameters): width, height, offsets, blur radius, and padding dimensions must be validated against configured maximum canvas bounds before allocating output buffers.
3. **Trusted configuration:** The application sets `ImageOptions` input, dimension, pixel, and frame limits for GIF and WebP. Before constructing the WebP decoder, the preflight validates every declared animation frame and its embedded bitstream dimensions, and enforces the cumulative canvas-pixel budget. Metadata and resampling limits are derived from these settings and capped separately.

## 3. Threats and mitigations

### T1. Metadata / chunk-length OOM before full decode (e.g., WebP RIFF, PNG ancillary chunks, EXIF/ICC)

- **Risk:** A tiny crafted file can declare a multi-gigabyte metadata chunk (such as a WebP `EXIF` or `ICCP` RIFF chunk) whose declared length exceeds the actual payload size. Decoders that pre-allocate from the declared chunk length before bounds-checking against the input buffer or an explicit metadata limit can trigger immediate OOM.
- **Mitigation:**
  - Check WebP RIFF chunk lengths and padding against their parent slice before creating the decoder, including chunks inside animation frames. The cumulative EXIF, ICC, and XMP payload cap is the smallest of 4 MiB, the codec allocation limit, and the input length.
  - Supply explicit `image::Limits` to the raster decoders and enforce input byte-length bounds before decode begins. Codec allocation limits are best-effort where not implemented by a dependency, which is why the WebP metadata check runs separately.

### T2. Decompression bombs and animation frame amplification

- **Risk:** Small compressed PNG, GIF, WebP, or JPEG files can expand to tens of thousands of pixels per side or thousands of animation frames, exhausting RAM in milliseconds.
- **Mitigation:**
  - Inspect image dimensions from the decoder before decoding full pixel buffers, enforcing configured `max_dimension` and `max_pixels` limits.
  - Reject oversized transform targets (`resize`, `scale`, `cover`, `pad`, `create`) that would allocate buffers exceeding configured limits.
  - Decode only the first GIF frame when `decode_animation = false`, and bound retained GIF frames when animation decoding is enabled. WebP decoding only returns the first frame.

### T3. Algorithmic CPU exhaustion during resampling and filters

- **Risk:** A non-separable 2D resampler can multiply the work along both axes. With a wide, short image resized to a narrow, tall image, for example, it can average the same long row once for each output row.
- **Mitigation:**
  - Perform resizing as two separable 1D passes, horizontal then vertical. Before processing any frame, cap the intermediate buffer at the configured pixel limit and 128 MiB, and bound total sampling work by four times the configured pixel limit. A single-axis resize needs no intermediate buffer.
  - Cap blur at 32 passes of a fixed 3×3 kernel.

### T4. Format confusion and active SVG smuggling

- **Risk:** Attackers upload SVG files disguised with `.png` or `.jpg` extensions containing `<script>` tags.
- **Mitigation:**
  - Inspect magic bytes rather than trusting filenames or HTTP `Content-Type` headers.
  - AVIF encoding is opt-in and operates on the first frame of an already
    bounded raster. Reads reject recognized AVIF and AVIF sequence brands with
    a fixed-size signature check and `Error::Unsupported`. Phase 1 has no AVIF
    container parser or decoder, does not embed ICC or EXIF in AVIF output, and
    does not enable NASM or add copyleft dependencies. Phase 2 must address
    container and pixel allocation limits before decoding untrusted AVIF.
  - Provide explicit SVG detection (`is_svg`) and never silently rasterize or pass through raw SVG bytes as a decoded raster image.

### T5. Memory safety, panics, and supply chain

- **Mitigation:**
  - `#![forbid(unsafe_code)]`, `clippy::unwrap_used = "deny"`, `clippy::expect_used = "deny"` across all library crates.
  - Pure-Rust decoding/encoding stack (zero C `libgd`, `libjpeg`, `libpng`, or `ImageMagick` bindings).
  - `cargo-deny` runs in `scripts/kit ci` and daily fleet checks.
- The HTTP adapter depends on Laravel for Rust 0.3. The framework-free raster
  crate does not depend on Laravel, and the adapter uses the same decoding and
  transformation limits as the core.
  - Maintain `cargo-fuzz` targets with committed seed corpora covering:
    1. Untrusted raster decoding + metadata/orientation extraction (`ImageManager::read` with strict limits).
    2. Transform pipeline (`resize`, `scale_down`, `cover`, `crop`, `pad`, `rotate`, `blur`) on decoded synthetic buffers.
    3. WebP/container header pre-validation parser.

## 4. Residual risks and non-goals

- `laravel-rust-image` omits EXIF on re-encode and discards ICC profiles when `strip = true`. Callers serving original uploads remain responsible for `Content-Type`, `Content-Disposition`, and `X-Content-Type-Options: nosniff` headers.
- Strict dimension and allocation limits protect individual requests; applications should also enforce HTTP body size limits and concurrency/rate limits at the web layer.
