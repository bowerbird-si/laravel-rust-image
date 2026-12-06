//! Turn a synthetic image into a WebP thumbnail and a Laravel HTTP response.

use laravel_rust_image::{Alignment, Color, Error, Image, into_image_response};

fn main() -> Result<(), Error> {
    let source = Image::create(640, 480)?.fill(Color::rgb(80, 120, 150)).to_png()?;
    let mut thumbnail = Image::read(source.to_bytes())?;
    thumbnail.cover(160, 160, Alignment::Center)?;
    let response = into_image_response(thumbnail.to_webp(Some(90))?);
    assert_eq!(response.headers()["content-type"], "image/webp");
    Ok(())
}
