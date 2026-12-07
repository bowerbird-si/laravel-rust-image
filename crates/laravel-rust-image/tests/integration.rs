//! Package integration behavior outside the PHP oracle.

use laravel::{Application, config::Env};
use laravel_rust_image::{Error, Format, Image, ImageConfig, ImageManager, ImageServiceProvider};
use std::io::Cursor;

#[tokio::test]
async fn provider_registers_configured_singleton() {
    let app = Application::configure()
        .with_env("IMAGE_AUTO_ORIENTATION", "false")
        .with_env("IMAGE_MAX_DIMENSION", "64")
        .with_providers(|providers| {
            providers.add(ImageServiceProvider);
        })
        .create();
    let first = app.resolve::<ImageManager>().await;
    let second = app.resolve::<ImageManager>().await;
    assert!(std::ptr::eq(&*first, &*second));
    assert!(!first.options().auto_orientation);
    assert_eq!(first.options().max_dimension, 64);
}

#[test]
fn environment_configuration() {
    let env = Env::from_iter([("IMAGE_BLENDING_COLOR", "#6040a0"), ("IMAGE_STRIP", "true")]);
    let config = ImageConfig::from_env(&env).unwrap();
    assert_eq!(config.options.blending_color.channels(), [96, 64, 160, 255]);
    assert!(config.options.strip);
    assert!(ImageConfig::from_env(&Env::from_iter([("IMAGE_BLENDING_COLOR", "oops")])).is_err());
}

#[test]
fn capped_dimensions_pixels_frames_and_input() {
    let mut options = ImageManager::default().options().clone();
    options.max_dimension = 12;
    options.max_pixels = 64;
    let manager = ImageManager::new(options.clone());
    let img = Image::create(12, 12).unwrap();
    let encoded = img.to_png().unwrap();

    assert!(matches!(
        manager.read(encoded.to_bytes()),
        Err(Error::LimitExceeded)
    ));
    assert!(matches!(manager.create(13, 1), Err(Error::LimitExceeded)));
    assert!(matches!(manager.create(2, 0), Err(Error::InvalidGeometry)));
    let mut tiny = manager.create(4, 4).unwrap();
    assert!(matches!(tiny.resize(Some(9), Some(9)), Err(Error::LimitExceeded)));
    assert_eq!(tiny.dimensions(), (4, 4));

    options.max_input_bytes = encoded.size() - 1;
    let manager = ImageManager::new(options);
    assert!(matches!(
        manager.read_stream(Cursor::new(encoded.to_bytes())),
        Err(Error::LimitExceeded)
    ));

    let mut options = ImageManager::default().options().clone();
    options.max_frames = 1;
    let manager = ImageManager::new(options);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/fixtures/checker-animated.bin");
    assert!(matches!(manager.read_path(path), Err(Error::LimitExceeded)));
}

#[test]
fn svg_and_non_raster_inputs_are_rejected() {
    assert!(matches!(
        Image::read(b"<?xml version='1.0'?><!-- synthetic --><svg/>"),
        Err(Error::Svg)
    ));
    assert!(matches!(
        Image::read(b"not an image"),
        Err(Error::UnsupportedInput)
    ));
    assert!(matches!(
        Image::manager().read_data_uri("data:image/svg+xml;base64,PHN2Zy8+"),
        Err(Error::Svg)
    ));
    assert_eq!(Format::parse("image/jpeg"), Some(Format::Jpeg));
}

#[cfg(feature = "avif")]
#[tokio::test]
async fn provider_creates_an_avif_thumbnail_response() -> Result<(), Error> {
    use laravel_rust_image::{Alignment, Color, into_image_response};

    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(ImageServiceProvider);
        })
        .with_env("IMAGE_MAX_DIMENSION", "64")
        .create();
    let manager = app.resolve::<ImageManager>().await;
    let input = manager.create(16, 12)?.fill(Color::rgb(63, 133, 201)).to_png()?;
    let mut image = manager.read_stream(Cursor::new(input.to_bytes()))?;
    image.cover(8, 6, Alignment::Center)?;
    let encoded = image.to_avif(Some(90))?;
    assert_eq!(encoded.format(), Format::Avif);
    assert_eq!(encoded.to_bytes().get(4..12), Some(b"ftypavif".as_slice()));
    assert!(matches!(
        manager.read(encoded.to_bytes()),
        Err(Error::Unsupported(_))
    ));
    assert_eq!(
        into_image_response(encoded).headers()["content-type"],
        "image/avif"
    );
    Ok(())
}
