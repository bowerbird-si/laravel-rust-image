use std::io::Cursor;
use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::codecs::{
    bmp::BmpEncoder,
    gif::{GifEncoder, Repeat},
    jpeg::JpegEncoder,
    png::PngEncoder,
};
use image::metadata::LoopCount;
use image::{ExtendedColorType, Frame, ImageEncoder, ImageFormat, Pixel, RgbImage};

use crate::{Error, Image};

/// Raster formats corresponding to PHP's `Intervention\Image\Format`.
///
/// Example: `Format::Png.media_type()` returns `"image/png"`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Format {
    /// PHP `Format::JPEG`, e.g. `image.encode(Format::Jpeg, Some(85))?`.
    Jpeg,
    /// PHP `Format::PNG`, e.g. `image.encode(Format::Png, None)?`.
    Png,
    /// PHP `Format::GIF`, e.g. `image.encode(Format::Gif, None)?`.
    Gif,
    /// PHP `Format::WEBP`, e.g. `image.encode(Format::Webp, Some(100))?`.
    Webp,
    /// PHP `Format::BMP`, e.g. `image.encode(Format::Bmp, None)?`.
    Bmp,
    /// PHP `Format::AVIF`, e.g. `image.encode(Format::Avif, Some(85))?` with the `avif` feature.
    Avif,
}

impl Format {
    /// MIME type, like PHP's `Format::mediaType`. Example: `Format::Gif.media_type()`.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Bmp => "image/bmp",
            Self::Avif => "image/avif",
        }
    }

    /// Like PHP's `Format::tryCreate`, maps a supported extension or MIME type.
    /// Example: `Format::parse(".jpg") == Some(Format::Jpeg)`.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "image/jpeg" => Some(Self::Jpeg),
            "png" | "image/png" => Some(Self::Png),
            "gif" | "image/gif" => Some(Self::Gif),
            "webp" | "image/webp" => Some(Self::Webp),
            "bmp" | "image/bmp" | "image/x-ms-bmp" => Some(Self::Bmp),
            "avif" | "image/avif" | "image/x-avif" => Some(Self::Avif),
            _ => None,
        }
    }

    pub(crate) const fn codec(self) -> ImageFormat {
        match self {
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Png => ImageFormat::Png,
            Self::Gif => ImageFormat::Gif,
            Self::Webp => ImageFormat::WebP,
            Self::Bmp => ImageFormat::Bmp,
            Self::Avif => ImageFormat::Avif,
        }
    }

    pub(crate) const fn from_codec(codec: ImageFormat) -> Option<Self> {
        match codec {
            ImageFormat::Jpeg => Some(Self::Jpeg),
            ImageFormat::Png => Some(Self::Png),
            ImageFormat::Gif => Some(Self::Gif),
            ImageFormat::WebP => Some(Self::Webp),
            ImageFormat::Bmp => Some(Self::Bmp),
            ImageFormat::Avif => Some(Self::Avif),
            _ => None,
        }
    }
}

/// Encoded raster bytes, corresponding to PHP's `EncodedImage`.
///
/// Example: `let encoded = Image::create(32, 24)?.to_png()?;`.
#[derive(Clone, Debug)]
pub struct EncodedImage {
    bytes: Vec<u8>,
    format: Format,
}

impl EncodedImage {
    /// Borrows bytes, like PHP's `toString`. Example: `encoded.to_bytes().len()`.
    pub fn to_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Transfers bytes, like PHP's binary string cast. Example: `let bytes = encoded.into_bytes();`.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Returns byte length, like PHP's `size`. Example: `encoded.size()`.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// Returns encoding format. Example: `encoded.format() == Format::Png`.
    pub const fn format(&self) -> Format {
        self.format
    }

    /// Returns MIME type, like PHP's `mediaType`. Example: `encoded.media_type()`.
    pub const fn media_type(&self) -> &'static str {
        self.format.media_type()
    }

    /// Returns a base64 data URL, like PHP's `toDataUri`. Example: `encoded.to_data_uri()`.
    pub fn to_data_uri(&self) -> String {
        format!(
            "data:{};base64,{}",
            self.media_type(),
            STANDARD.encode(&self.bytes)
        )
    }

    /// Writes bytes to a local path, like PHP's `EncodedImage::save`. Example: `encoded.save("thumb.png")?`.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        Ok(std::fs::write(path, &self.bytes)?)
    }
}

impl Image {
    /// Selects a codec, like PHP's `encode`. A quality of 100 selects lossless WebP.
    /// Example: `image.encode(Format::Jpeg, Some(85))?`.
    pub fn encode(&self, format: Format, quality: Option<u8>) -> Result<EncodedImage, Error> {
        let mut bytes = Vec::new();
        let (w, h) = self.dimensions();
        let profile = self.icc_profile.as_deref().filter(|_| !self.options.strip);
        let quality = quality.unwrap_or(75).clamp(1, 100);
        match format {
            Format::Jpeg => {
                let rgb = RgbImage::from_fn(w, h, |x, y| {
                    let mut bg = self.options.blending_color.0;
                    bg.blend(self.first.get_pixel(x, y));
                    bg.to_rgb()
                });
                let mut encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
                if let Some(profile) = profile {
                    encoder
                        .set_icc_profile(profile.to_vec())
                        .map_err(image::ImageError::Unsupported)?;
                }
                encoder.encode(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)?;
            }
            Format::Png => {
                let mut encoder = PngEncoder::new(&mut bytes);
                if let Some(profile) = profile {
                    encoder
                        .set_icc_profile(profile.to_vec())
                        .map_err(image::ImageError::Unsupported)?;
                }
                encoder.write_image(self.first.as_raw(), w, h, ExtendedColorType::Rgba8)?;
            }
            Format::Gif => {
                let mut encoder = GifEncoder::new(&mut bytes);
                if self.is_animated() {
                    let repeat = match self.loops {
                        LoopCount::Infinite => Repeat::Infinite,
                        LoopCount::Finite(n) => Repeat::Finite(u16::try_from(n.get()).unwrap_or(u16::MAX)),
                    };
                    encoder.set_repeat(repeat)?;
                }
                encoder.encode_frame(Frame::from_parts(self.first.clone(), 0, 0, self.delay))?;
                for frame in &self.rest {
                    encoder.encode_frame(frame.clone())?;
                }
            }
            Format::Webp => {
                let mut encoder = image_webp::WebPEncoder::new(&mut bytes);
                if let Some(profile) = profile {
                    encoder.set_icc_profile(profile.to_vec());
                }
                let mut params = image_webp::EncoderParams::default();
                params.use_lossy = quality < 100;
                params.lossy_quality = quality;
                encoder.set_params(params);
                encoder
                    .encode(self.first.as_raw(), w, h, image_webp::ColorType::Rgba8)
                    .map_err(Error::Webp)?;
            }
            #[cfg(feature = "avif")]
            Format::Avif => {
                image::codecs::avif::AvifEncoder::new_with_speed_quality(&mut bytes, 6, quality)
                    .with_num_threads(Some(2))
                    .write_image(self.first.as_raw(), w, h, ExtendedColorType::Rgba8)?;
            }
            #[cfg(not(feature = "avif"))]
            Format::Avif => {
                return Err(Error::Unsupported(
                    "AVIF encoding requires the `avif` Cargo feature",
                ));
            }
            Format::Bmp => {
                let rgb = RgbImage::from_fn(w, h, |x, y| self.first.get_pixel(x, y).to_rgb());
                BmpEncoder::new(&mut Cursor::new(&mut bytes)).encode(
                    rgb.as_raw(),
                    w,
                    h,
                    ExtendedColorType::Rgb8,
                )?;
            }
        }
        Ok(EncodedImage { bytes, format })
    }

    /// Encodes in the source format or falls back to JPEG, like PHP's `AutoEncoder`.
    /// Example: `image.encode_auto(None)?`.
    pub fn encode_auto(&self, quality: Option<u8>) -> Result<EncodedImage, Error> {
        self.encode(self.source.unwrap_or(Format::Jpeg), quality)
    }

    /// Encodes by MIME type, like PHP's `encodeByMediaType`.
    /// Example: `image.encode_by_media_type("image/png", None)?`.
    pub fn encode_by_media_type(&self, mime: &str, quality: Option<u8>) -> Result<EncodedImage, Error> {
        if !mime.starts_with("image/") {
            return Err(Error::UnsupportedInput);
        }
        self.encode(Format::parse(mime).ok_or(Error::UnsupportedInput)?, quality)
    }

    /// Encodes by file extension, like PHP's `encodeByExtension`.
    /// Example: `image.encode_by_extension("jpg", Some(88))?`.
    pub fn encode_by_extension(&self, extension: &str, quality: Option<u8>) -> Result<EncodedImage, Error> {
        if extension.contains('/') {
            return Err(Error::UnsupportedInput);
        }
        self.encode(Format::parse(extension).ok_or(Error::UnsupportedInput)?, quality)
    }

    /// Encodes by the extension of a path without writing it, like PHP's `encodeByPath`.
    /// Example: `image.encode_by_path("thumbnail.webp", Some(90))?`.
    pub fn encode_by_path(&self, path: impl AsRef<Path>, quality: Option<u8>) -> Result<EncodedImage, Error> {
        let extension = path
            .as_ref()
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .ok_or(Error::UnsupportedInput)?;
        self.encode_by_extension(extension, quality)
    }

    /// Encodes and writes a local file, like PHP's `Image::save`.
    /// Example: `image.save("thumbnail.jpg", Some(85))?`.
    pub fn save(&self, path: impl AsRef<Path>, quality: Option<u8>) -> Result<(), Error> {
        let path = path.as_ref();
        self.encode_by_path(path, quality)?.save(path)
    }

    /// Like PHP's `toJpeg`. Example: `image.to_jpeg(Some(85))?`.
    pub fn to_jpeg(&self, quality: Option<u8>) -> Result<EncodedImage, Error> {
        self.encode(Format::Jpeg, quality)
    }

    /// Like PHP's `toPng`. Example: `image.to_png()?`.
    pub fn to_png(&self) -> Result<EncodedImage, Error> {
        self.encode(Format::Png, None)
    }

    /// Like PHP's `toGif`. Example: `image.to_gif()?`.
    pub fn to_gif(&self) -> Result<EncodedImage, Error> {
        self.encode(Format::Gif, None)
    }

    /// Like PHP's `toWebp`. Example: `image.to_webp(Some(90))?`.
    pub fn to_webp(&self, quality: Option<u8>) -> Result<EncodedImage, Error> {
        self.encode(Format::Webp, quality)
    }

    /// Like PHP's `toAvif`. Example: `image.to_avif(Some(85))?`.
    ///
    /// Requires the `avif` feature. Encodes the first frame and does not embed ICC or EXIF data.
    /// A missing quality defaults to 75. Values outside 1–100 are clamped.
    pub fn to_avif(&self, quality: Option<u8>) -> Result<EncodedImage, Error> {
        self.encode(Format::Avif, quality)
    }

    /// Like PHP's `toBitmap`. Example: `image.to_bmp()?`.
    pub fn to_bmp(&self) -> Result<EncodedImage, Error> {
        self.encode(Format::Bmp, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, ImageManager};

    #[test]
    fn encoded_save_round_trips() -> Result<(), Error> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("saved.png");
        let color = Color::rgb(23, 45, 67);
        let encoded = Image::create(7, 5)?.fill(color).to_png()?;
        encoded.save(&path)?;
        assert_eq!(std::fs::read(&path)?, encoded.to_bytes());
        let decoded = ImageManager::default().read_path(path)?;
        assert_eq!(decoded.dimensions(), (7, 5));
        assert_eq!(decoded.source_format(), Some(Format::Png));
        assert_eq!(decoded.pick_color(4, 3), Some(color));
        Ok(())
    }
}
