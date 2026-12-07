#![allow(missing_docs)]

use laravel_rust_image_core::{Error, Format, Image, ImageManager};

const DECODE_UNSUPPORTED: &str =
    "AVIF decoding is not yet supported (planned for phase 2); enable the `avif` feature for AVIF encoding";

#[test]
fn avif_format_names_are_available_in_every_build() {
    for name in ["avif", ".AVIF", "IMAGE/AVIF", "image/x-avif"] {
        assert_eq!(Format::parse(name), Some(Format::Avif));
    }
    assert_eq!(Format::Avif.media_type(), "image/avif");
}

#[test]
fn avif_decode_reports_unsupported_in_every_build() {
    let manager = ImageManager::default();
    let fixture = include_bytes!("fixtures/php-intervention.avif");
    let mut compatible_fixture = fixture.to_vec();
    compatible_fixture[8..12].copy_from_slice(b"mif1");
    for bytes in [
        fixture.as_slice(),
        &compatible_fixture,
        b"\0\0\0\x10ftypavif\0\0\0\0",
        b"\0\0\0\x10ftypavis\0\0\0\0",
        b"\0\0\0\x14ftypmif1\0\0\0\0avif",
        b"\0\0\0\x14ftypmif1\0\0\0\0avis",
        b"\0\0\0\0ftypmif1\0\0\0\0avif",
        b"\0\0\0\x01ftyp\0\0\0\0\0\0\0\x18avis\0\0\0\0",
    ] {
        let Err(error) = manager.read(bytes) else {
            panic!("AVIF must not decode");
        };
        assert!(matches!(error, Error::Unsupported(DECODE_UNSUPPORTED)));
        assert_eq!(error.to_string(), DECODE_UNSUPPORTED);
        assert!(std::error::Error::source(&error).is_none());
    }
    assert!(matches!(
        manager.read(b"not an image"),
        Err(Error::UnsupportedInput)
    ));
}

#[test]
fn rejects_malformed_and_unrelated_ftyp_boxes() {
    let manager = ImageManager::default();
    for bytes in [
        b"\0\0\0\x10ftypavif\0\0\0".as_slice(),
        b"\0\0\0\x0cftypavif\0\0\0\0",
        b"\0\0\0\x14ftypavif\0\0\0\0",
        b"\0\0\0\x11ftypavif\0\0\0\0a",
        b"\0\0\0\x18ftypmif1\0\0\0\0xxxavifx",
        b"\0\0\0\x10ftypmif1\0\0\0\0avif",
        b"\0\0\0\x01ftyp\0\0\0\0\0\0\0\x14avif\0\0\0\0",
        b"\0\0\0\x01ftyp\xff\xff\xff\xff\xff\xff\xff\xffavif\0\0\0\0",
        b"\0\0\0\x10ftypheic\0\0\0\0",
        b"\0\0\0\x14ftypmp42\0\0\0\0isom",
    ] {
        assert!(
            matches!(manager.read(bytes), Err(Error::UnsupportedInput)),
            "{bytes:?}"
        );
    }
}

#[cfg(not(feature = "avif"))]
#[test]
fn avif_encoding_reports_missing_feature() -> Result<(), Error> {
    const MESSAGE: &str = "AVIF encoding requires the `avif` Cargo feature";
    let image = Image::create(12, 10)?;
    for result in [
        image.to_avif(None),
        image.encode(Format::Avif, None),
        image.encode_by_path("thumb.avif", None),
    ] {
        assert!(matches!(result, Err(Error::Unsupported(MESSAGE))));
    }
    Ok(())
}

#[cfg(feature = "avif")]
#[test]
fn to_avif_encodes_opaque_and_translucent_images() -> Result<(), Error> {
    use laravel_rust_image_core::Color;

    let manager = ImageManager::default();
    for color in [Color::rgb(63, 133, 201), Color::rgba(63, 133, 201, 127)] {
        let mut image = Image::create(16, 12)?;
        image.fill(color);
        let default = image.to_avif(None)?;
        assert_eq!(default.to_bytes(), image.to_avif(Some(75))?.to_bytes());
        assert_eq!(
            image.to_avif(Some(0))?.to_bytes(),
            image.to_avif(Some(1))?.to_bytes()
        );
        assert_eq!(
            image.to_avif(Some(255))?.to_bytes(),
            image.to_avif(Some(100))?.to_bytes()
        );

        let explicit = image.encode(Format::Avif, Some(80))?;
        for encoded in [
            image.encode_by_media_type("image/avif", Some(80))?,
            image.encode_by_media_type("image/x-avif", Some(80))?,
            image.encode_by_extension(".AVIF", Some(80))?,
            image.encode_by_path("thumb.avif", Some(80))?,
        ] {
            assert_eq!(encoded.to_bytes(), explicit.to_bytes());
        }
        assert_eq!(explicit.format(), Format::Avif);
        assert_eq!(explicit.media_type(), "image/avif");
        assert_eq!(explicit.to_bytes().get(4..12), Some(b"ftypavif".as_slice()));
        assert_avif_properties(explicit.to_bytes(), (16, 12), color.channels()[3] != 255)?;
        assert!(matches!(
            manager.read(explicit.to_bytes()),
            Err(Error::Unsupported(DECODE_UNSUPPORTED))
        ));
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("thumb.avif");
        image.save(&path, Some(80))?;
        assert_eq!(std::fs::read(path)?, explicit.to_bytes());
    }
    Ok(())
}

#[cfg(feature = "avif")]
fn properties<'a>(mut bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    while let Some((&length, rest)) = bytes.split_first_chunk::<4>() {
        let (tag, rest) = rest.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_be_bytes(length)).ok()?.checked_sub(8)?;
        let (payload, tail) = rest.split_at_checked(length)?;
        if tag == kind {
            return Some(payload);
        }
        bytes = tail;
    }
    None
}

#[cfg(feature = "avif")]
fn assert_avif_properties(bytes: &[u8], (width, height): (u32, u32), alpha: bool) -> Result<(), Error> {
    let props = properties(bytes, b"meta")
        .and_then(|meta| properties(meta.get(4..)?, b"iprp"))
        .and_then(|iprp| properties(iprp, b"ipco"))
        .ok_or(Error::UnsupportedInput)?;
    let ispe = properties(props, b"ispe").ok_or(Error::UnsupportedInput)?;
    assert_eq!(ispe.get(4..8), Some(width.to_be_bytes().as_slice()));
    assert_eq!(ispe.get(8..12), Some(height.to_be_bytes().as_slice()));
    assert_eq!(properties(props, b"auxC").is_some(), alpha);
    Ok(())
}

#[cfg(feature = "avif")]
#[test]
fn to_avif_handles_edge_canvases_and_animated_gif() -> Result<(), Error> {
    use laravel_rust_image_core::Color;

    for (width, height, color) in [
        (1, 1, Color::rgb(10, 20, 30)),
        (7, 5, Color::rgba(10, 20, 30, 128)),
        (7, 5, Color::TRANSPARENT),
    ] {
        let encoded = Image::create(width, height)?.fill(color).to_avif(None)?;
        assert_avif_properties(encoded.to_bytes(), (width, height), color.channels()[3] != 255)?;
    }

    let gif = include_bytes!("../../../conformance/fixtures/checker-animated.bin");
    let animation = Image::read(gif)?;
    assert!(animation.is_animated());
    let mut options = ImageManager::default().options().clone();
    options.decode_animation = false;
    let first = ImageManager::new(options).read(gif)?;
    assert!(!first.is_animated());
    assert_eq!(
        animation.to_avif(None)?.to_bytes(),
        first.to_avif(None)?.to_bytes()
    );
    Ok(())
}
