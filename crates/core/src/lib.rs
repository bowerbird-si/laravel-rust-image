//! Pure Rust raster operations corresponding to Intervention Image's v3 `ImageManager`.
//!
//! ```
//! use laravel_rust_image_core::ImageManager;
//! let png = ImageManager::default().create(24, 16)?.to_png()?;
//! assert_eq!(png.media_type(), "image/png");
//! # Ok::<(), laravel_rust_image_core::Error>(())
//! ```

mod color;
mod encoding;
mod raster;
mod webp;

pub use color::Color;
pub use encoding::{EncodedImage, Format};
/// EXIF rotation and mirror operations used by PHP's `Image::orient`.
/// Example: `Orientation::from_exif(6)` is a clockwise quarter-turn.
pub use image::metadata::Orientation;
pub use raster::{Alignment, Image};

use std::io::{Cursor, Read};
use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};

/// Failures corresponding to Intervention's input, decoder, encoder and geometry exceptions.
///
/// Inspect an error with `matches!(error, Error::LimitExceeded)`.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// An input, canvas, decoded frame set, or transform exceeds the configured budget.
    LimitExceeded,
    /// An image dimension is zero or an angle is not finite.
    InvalidGeometry,
    /// The input is not a supported raster source, or invalid base64 was supplied.
    UnsupportedInput,
    /// The format is recognized, but the operation is unavailable.
    /// For example, AVIF decoding returns `Error::Unsupported(_)`.
    Unsupported(&'static str),
    /// The input contains SVG, which this raster engine never renders.
    Svg,
    /// A color is not a supported hexadecimal RGBA or RGB value.
    InvalidColor,
    /// The codec rejected the source or could not encode the result.
    Codec(image::ImageError),
    /// The WebP encoder rejected its input.
    Webp(image_webp::EncodingError),
    /// A reader or filesystem operation failed.
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LimitExceeded => f.write_str("image exceeds the configured limits"),
            Self::InvalidGeometry => f.write_str("invalid image geometry"),
            Self::UnsupportedInput => f.write_str("unsupported raster image input"),
            Self::Unsupported(message) => f.write_str(message),
            Self::Svg => f.write_str("SVG is not a supported raster input"),
            Self::InvalidColor => f.write_str("expected RGB or RGBA hex, or transparent"),
            Self::Codec(error) => error.fmt(f),
            Self::Webp(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Codec(error) => Some(error),
            Self::Webp(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<image::ImageError> for Error {
    fn from(error: image::ImageError) -> Self {
        match error {
            image::ImageError::Limits(_) => Self::LimitExceeded,
            other => Self::Codec(other),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

// Recognize AVIF/AVIS without dispatching to a codec. Inspect only the bounded first box.
fn is_avif_ftyp(bytes: &[u8]) -> bool {
    let Some((&size, rest)) = bytes.split_first_chunk::<4>() else {
        return false;
    };
    let Some((b"ftyp", rest)) = rest.split_first_chunk::<4>() else {
        return false;
    };
    let (header_len, declared_end) = match u32::from_be_bytes(size) {
        0 => (8, bytes.len() as u64),
        1 => {
            let Some((&size, _)) = rest.split_first_chunk::<8>() else {
                return false;
            };
            (16, u64::from_be_bytes(size))
        }
        size => (8, u64::from(size)),
    };
    let Ok(box_end) = usize::try_from(declared_end) else {
        return false;
    };
    let Some(payload) = bytes.get(header_len..box_end) else {
        return false;
    };
    let Some((header, compatible)) = payload.split_first_chunk::<8>() else {
        return false;
    };
    let (brands, remainder) = compatible.as_chunks::<4>();
    remainder.is_empty()
        && (matches!(&header[..4], b"avif" | b"avis")
            || brands.iter().any(|brand| matches!(brand, b"avif" | b"avis")))
}

/// Configuration corresponding to PHP's `Intervention\Image\Config`.
///
/// Start with `ImageOptions::default()` and adjust individual fields.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ImageOptions {
    /// PHP's `autoOrientation`. Set `options.auto_orientation = false` for raw orientation.
    pub auto_orientation: bool,
    /// PHP's `decodeAnimation`. Set `options.decode_animation = false` for the first GIF frame.
    pub decode_animation: bool,
    /// PHP's `blendingColor`. Set `options.blending_color = Color::rgb(0, 0, 0)` for black.
    pub blending_color: Color,
    /// PHP's `strip`. Set `options.strip = true` to discard ICC data too. EXIF is always omitted.
    pub strip: bool,
    /// Maximum width or height, in pixels. For example, `options.max_dimension = 4096`.
    pub max_dimension: u32,
    /// Pixel budget across all frames. For example, `options.max_pixels = 4_000_000`.
    pub max_pixels: u64,
    /// Frame cap for GIFs. For example, `options.max_frames = 60`.
    pub max_frames: usize,
    /// Encoded input cap. For example, `options.max_input_bytes = 8 * 1024 * 1024`.
    pub max_input_bytes: usize,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            auto_orientation: true,
            decode_animation: true,
            blending_color: Color::WHITE,
            strip: false,
            max_dimension: 8192,
            max_pixels: 24_000_000,
            max_frames: 512,
            max_input_bytes: 32 * 1024 * 1024,
        }
    }
}

impl ImageOptions {
    fn check(&self, width: u32, height: u32, frames: usize) -> Result<(), Error> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidGeometry);
        }
        let pixels = u64::from(width) * u64::from(height);
        if frames > self.max_frames
            || width > self.max_dimension
            || height > self.max_dimension
            || pixels > self.max_pixels / u64::try_from(frames.max(1)).unwrap_or(u64::MAX)
        {
            return Err(Error::LimitExceeded);
        }
        Ok(())
    }

    fn codec_limits(&self) -> Limits {
        let mut limits = Limits::default();
        limits.max_image_width = Some(self.max_dimension);
        limits.max_image_height = Some(self.max_dimension);
        // RGBA32 is the largest decoded color type, before conversion to RGBA8.
        limits.max_alloc = Some(
            self.max_pixels
                .saturating_mul(16)
                .saturating_add(16 * 1024 * 1024),
        );
        limits
    }
}

/// Raster manager corresponding to PHP's `ImageManager`.
///
/// Use `ImageManager::default().create(32, 24)` for an empty canvas.
#[derive(Clone, Debug, Default)]
pub struct ImageManager {
    options: ImageOptions,
}

impl ImageManager {
    /// Configures the engine, like PHP's `new ImageManager(...$options)`.
    /// Example: `ImageManager::new(ImageOptions::default())`.
    pub const fn new(options: ImageOptions) -> Self {
        Self { options }
    }

    /// Returns PHP `driver()->config()` equivalents, e.g. `manager.options().strip`.
    pub const fn options(&self) -> &ImageOptions {
        &self.options
    }

    /// Creates a transparent canvas, like PHP's `$manager->create(32, 24)`.
    /// Example: `manager.create(32, 24)?`.
    pub fn create(&self, width: u32, height: u32) -> Result<Image, Error> {
        self.options.check(width, height, 1)?;
        Ok(Image::single(
            RgbaImage::new(width, height),
            self.options.clone(),
            None,
        ))
    }

    /// Decodes raster bytes, the binary form of PHP's `read`. Example: `manager.read(&bytes)?`.
    pub fn read(&self, bytes: &[u8]) -> Result<Image, Error> {
        if bytes.len() > self.options.max_input_bytes {
            return Err(Error::LimitExceeded);
        }
        if is_svg(bytes) {
            return Err(Error::Svg);
        }
        if is_avif_ftyp(bytes) {
            return Err(Error::Unsupported(
                "AVIF decoding is not yet supported (planned for phase 2); enable the `avif` feature for AVIF encoding",
            ));
        }
        let format = image::guess_format(bytes)
            .ok()
            .and_then(Format::from_codec)
            // The generic signature guesser does not validate box bounds.
            .filter(|&format| format != Format::Avif)
            .ok_or(Error::UnsupportedInput)?;
        if format == Format::Gif {
            return self.read_gif(bytes);
        }
        let limits = self.options.codec_limits();
        if format == Format::Webp {
            webp::validate(bytes, &self.options, limits.max_alloc.unwrap_or(u64::MAX))?;
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format.codec());
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let (width, height) = decoder.dimensions();
        self.options.check(width, height, 1)?;
        let orientation = decoder.orientation()?;
        let profile = if self.options.strip {
            None
        } else {
            decoder.icc_profile()?
        };
        let raster = DynamicImage::from_decoder(decoder)?.into_rgba8();
        let mut img = Image::single(raster, self.options.clone(), Some(format));
        img.orientation = orientation;
        img.icc_profile = profile;
        if self.options.auto_orientation {
            img.orient();
        }
        Ok(img)
    }

    fn read_gif(&self, bytes: &[u8]) -> Result<Image, Error> {
        let mut decoder = GifDecoder::new(Cursor::new(bytes))?;
        let (w, h) = decoder.dimensions();
        self.options.check(w, h, 1)?;
        decoder.set_limits(self.options.codec_limits())?;
        let loops = decoder.loop_count();
        let mut frames = Vec::new();
        for frame in decoder.into_frames() {
            // The decoder can have allocated this one frame. Do not retain it past the budget.
            self.options.check(w, h, frames.len() + 1)?;
            let frame = frame?;
            if !self.options.decode_animation {
                return Ok(Image::single(
                    frame.into_buffer(),
                    self.options.clone(),
                    Some(Format::Gif),
                ));
            }
            frames.push(frame);
        }
        if frames.is_empty() {
            return Err(Error::UnsupportedInput);
        }
        Ok(Image::animated(frames, self.options.clone(), loops))
    }

    /// Reads a bounded stream, like PHP's `read($resource)`. Example: `manager.read_stream(file)?`.
    pub fn read_stream(&self, stream: impl Read) -> Result<Image, Error> {
        let limit = u64::try_from(self.options.max_input_bytes).unwrap_or(u64::MAX);
        let mut bytes = Vec::new();
        stream.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
        self.read(&bytes)
    }

    /// Reads a local path, like PHP's `read($path)`. Example: `manager.read_path("sample.png")?`.
    pub fn read_path(&self, path: impl AsRef<Path>) -> Result<Image, Error> {
        self.read_stream(std::fs::File::open(path)?)
    }

    /// Reads standard base64, like PHP's `read($base64)`. Example: `manager.read_base64(text)?`.
    pub fn read_base64(&self, text: &str) -> Result<Image, Error> {
        if text.len() > (self.options.max_input_bytes.saturating_add(2) / 3).saturating_mul(4) {
            return Err(Error::LimitExceeded);
        }
        let bytes = STANDARD.decode(text).map_err(|_| Error::UnsupportedInput)?;
        self.read(&bytes)
    }

    /// Reads base64 data URLs, like PHP's `read($dataUri)`. Example: `manager.read_data_uri(uri)?`.
    pub fn read_data_uri(&self, uri: &str) -> Result<Image, Error> {
        let (header, data) = uri.split_once(',').ok_or(Error::UnsupportedInput)?;
        if !header.starts_with("data:image/") || !header.ends_with(";base64") {
            return Err(Error::UnsupportedInput);
        }
        if header.starts_with("data:image/svg+xml") {
            return Err(Error::Svg);
        }
        self.read_base64(data)
    }
}

/// Identifies common SVG prefixes without parsing or rendering XML. No PHP v3 equivalent.
///
/// ```
/// use laravel_rust_image_core::is_svg;
/// assert!(is_svg(b"\xef\xbb\xbf <!-- example --> <svg />"));
/// ```
pub fn is_svg(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    // This is a hint, not an allowlist. The decoder independently accepts only raster signatures.
    let prefix = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(prefix);
    let mut remaining = text.trim_start();
    loop {
        if let Some(after) = remaining.strip_prefix("<?xml").and_then(|s| s.split_once("?>")) {
            remaining = after.1.trim_start();
        } else if let Some(after) = remaining.strip_prefix("<!--").and_then(|s| s.split_once("-->")) {
            remaining = after.1.trim_start();
        } else {
            break;
        }
    }
    remaining
        .strip_prefix("<svg")
        .is_some_and(|s| s.starts_with([' ', '\n', '\r', '\t', '/', '>']))
        || remaining
            .strip_prefix("<!DOCTYPE svg")
            .is_some_and(|s| s.starts_with([' ', '\n', '\r', '\t', '>']))
}
