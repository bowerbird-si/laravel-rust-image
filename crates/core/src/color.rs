use std::str::FromStr;

use image::Rgba;

use crate::Error;

/// An 8-bit RGBA color, corresponding to PHP's `Colors\Rgb\Color`.
///
/// Example: `"#6040a0".parse::<laravel_rust_image_core::Color>()?`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Color(pub(crate) Rgba<u8>);

impl Color {
    /// PHP's `'transparent'`, for example `image.fill(Color::TRANSPARENT)`.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// PHP's `'ffffff'`, for example `image.fill(Color::WHITE)`.
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    /// Opaque RGB corresponding to PHP's RGB color decoder. Example: `Color::rgb(20, 40, 60)`.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self::rgba(red, green, blue, 255)
    }

    /// RGBA corresponding to PHP's RGB color with alpha. Example: `Color::rgba(20, 40, 60, 128)`.
    pub const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self(Rgba([red, green, blue, alpha]))
    }

    /// RGBA channels corresponding to PHP's `Color::toArray`. Example: `color.channels()[3]`.
    pub const fn channels(self) -> [u8; 4] {
        self.0.0
    }
}

impl FromStr for Color {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.eq_ignore_ascii_case("transparent") {
            return Ok(Self::TRANSPARENT);
        }
        let hex = value.strip_prefix('#').unwrap_or(value).as_bytes();
        let (step, count) = match hex.len() {
            3 | 4 => (1, hex.len()),
            6 | 8 => (2, hex.len() / 2),
            _ => return Err(Error::InvalidColor),
        };
        let mut channels = [0, 0, 0, 255];
        let digit = |n: u8| {
            char::from(n)
                .to_digit(16)
                .map(|d| d as u8)
                .ok_or(Error::InvalidColor)
        };
        for (index, out) in channels.iter_mut().take(count).enumerate() {
            let first = digit(hex[index * step])?;
            *out = if step == 1 {
                first * 17
            } else {
                first * 16 + digit(hex[index * step + 1])?
            };
        }
        Ok(Self(Rgba(channels)))
    }
}
