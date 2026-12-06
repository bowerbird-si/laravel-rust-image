use image::error::DecodingError;
use image::{ImageError, ImageFormat};

use crate::{Error, ImageOptions};

const METADATA_CAP: u64 = 4 * 1024 * 1024;

fn invalid_webp(message: &'static str) -> Error {
    Error::Codec(ImageError::Decoding(DecodingError::new(
        ImageFormat::WebP.into(),
        message,
    )))
}

fn invalid_chunk() -> Error {
    invalid_webp("invalid WebP RIFF chunk bounds or layout")
}

// The image adapter does not forward max_alloc to image-webp's metadata readers.
// Validate the whole container before constructing the decoder, without copying any payload.
pub(crate) fn validate(bytes: &[u8], options: &ImageOptions, max_alloc: u64) -> Result<(), Error> {
    let Some((header, mut chunks)) = bytes.split_first_chunk::<12>() else {
        return Err(invalid_chunk());
    };
    let &[_, _, _, _, a, b, c, d, _, _, _, _] = header;
    if &header[..4] != b"RIFF"
        || &header[8..] != b"WEBP"
        || u64::from(u32::from_le_bytes([a, b, c, d])) + 8 != bytes.len() as u64
        || !bytes.len().is_multiple_of(2)
    {
        return Err(invalid_chunk());
    }

    match take_chunk(&mut chunks)? {
        (kind @ (b"VP8 " | b"VP8L"), payload) if chunks.is_empty() => {
            validate_bitstream(kind, payload, None, options)
        }
        (b"VP8X", [flags, _, _, _, w0, w1, w2, h0, h1, h2]) => {
            let canvas = (le24([*w0, *w1, *w2]) + 1, le24([*h0, *h1, *h2]) + 1);
            let budget = METADATA_CAP.min(max_alloc).min(bytes.len() as u64);
            options.check(canvas.0, canvas.1, 1)?;
            validate_extended(chunks, canvas, flags & 2 != 0, options, budget)
        }
        _ => Err(invalid_chunk()),
    }
}

fn take_chunk<'a>(bytes: &mut &'a [u8]) -> Result<(&'a [u8; 4], &'a [u8]), Error> {
    let Some((kind, rest)) = bytes.split_first_chunk::<4>() else {
        return Err(invalid_chunk());
    };
    let Some((&size, rest)) = rest.split_first_chunk::<4>() else {
        return Err(invalid_chunk());
    };
    let size = u32::from_le_bytes(size);
    let padded = u64::from(size) + u64::from(size % 2);
    if padded > rest.len() as u64 {
        return Err(invalid_chunk());
    }
    *bytes = &rest[padded as usize..];
    Ok((kind, &rest[..size as usize]))
}

fn le24([a, b, c]: [u8; 3]) -> u32 {
    u32::from_le_bytes([a, b, c, 0])
}

fn validate_extended(
    mut chunks: &[u8],
    canvas: (u32, u32),
    animated: bool,
    options: &ImageOptions,
    mut budget: u64,
) -> Result<(), Error> {
    // image-webp 0.2.5 calculates the animation canvas allocation in u32.
    if animated && u64::from(canvas.0) * u64::from(canvas.1) * 4 > u64::from(u32::MAX) {
        return Err(Error::LimitExceeded);
    }

    let mut anim_header = false;
    let mut frames = 0;
    let mut still = false;
    let mut alpha = false;
    while !chunks.is_empty() {
        let (kind, payload) = take_chunk(&mut chunks)?;
        match kind {
            b"EXIF" | b"ICCP" | b"XMP " => {
                budget = budget
                    .checked_sub(payload.len() as u64)
                    .ok_or(Error::LimitExceeded)?;
            }
            b"ANIM" if animated && !anim_header && payload.len() == 6 => anim_header = true,
            b"ANMF" if anim_header => {
                validate_frame(payload, canvas, frames == 0, options)?;
                frames += 1;
                // The animation budget counts composited canvases, not just frame rectangles.
                options.check(canvas.0, canvas.1, frames)?;
            }
            b"ALPH" if !animated && !alpha && !still && !payload.is_empty() => {
                alpha = true;
            }
            b"VP8 " | b"VP8L" if !animated && !still && (!alpha || kind == b"VP8 ") => {
                validate_bitstream(kind, payload, Some(canvas), options)?;
                still = true;
            }
            b"VP8X" | b"ANIM" | b"ANMF" | b"ALPH" | b"VP8 " | b"VP8L" | b"RIFF" | b"WEBP" => {
                return Err(invalid_chunk());
            }
            // The decoder's top-level scan seeks over the full padded payload of unknown chunks.
            _ => {}
        }
    }

    if frames == 0 && !still {
        return Err(invalid_chunk());
    }
    Ok(())
}

fn validate_frame(
    payload: &[u8],
    canvas: (u32, u32),
    first_frame: bool,
    options: &ImageOptions,
) -> Result<(), Error> {
    let Some((&[x0, x1, x2, y0, y1, y2, w0, w1, w2, h0, h1, h2, ..], mut chunks)) =
        payload.split_first_chunk::<16>()
    else {
        return Err(invalid_chunk());
    };
    let frame = (le24([w0, w1, w2]) + 1, le24([h0, h1, h2]) + 1);
    options.check(frame.0, frame.1, 1)?;
    if le24([x0, x1, x2]) * 2 + frame.0 > canvas.0 || le24([y0, y1, y2]) * 2 + frame.1 > canvas.1 {
        return Err(invalid_chunk());
    }

    let (mut kind, mut data) = take_chunk(&mut chunks)?;
    if kind == b"ALPH" {
        if first_frame {
            // image-webp 0.2.5's first-frame scan advances its logical position but
            // doesn't seek past ALPH before probing the bitstream header.
            return Err(invalid_webp(
                "unsupported WebP alpha chunk in first animation frame",
            ));
        }
        if data.is_empty() {
            return Err(invalid_chunk());
        }
        (kind, data) = take_chunk(&mut chunks)?;
        if kind != b"VP8 " {
            return Err(invalid_chunk());
        }
    }
    if !chunks.is_empty() {
        return Err(invalid_chunk());
    }
    validate_bitstream(kind, data, Some(frame), options)
}

fn validate_bitstream(
    kind: &[u8; 4],
    payload: &[u8],
    expected: Option<(u32, u32)>,
    options: &ImageOptions,
) -> Result<(), Error> {
    let dimensions = match (kind, payload) {
        (b"VP8 ", [tag, _, _, 0x9d, 0x01, 0x2a, w0, w1, h0, h1, ..]) if tag & 1 == 0 => (
            u32::from(u16::from_le_bytes([*w0, *w1]) & 0x3fff),
            u32::from(u16::from_le_bytes([*h0, *h1]) & 0x3fff),
        ),
        (b"VP8L", [0x2f, a, b, c, d, ..]) if d >> 5 == 0 => {
            let bits = u32::from_le_bytes([*a, *b, *c, *d]);
            ((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1)
        }
        _ => return Err(invalid_chunk()),
    };
    options.check(dimensions.0, dimensions.1, 1)?;
    if expected.is_some_and(|expected| dimensions != expected) {
        return Err(invalid_webp(
            "WebP bitstream dimensions do not match the canvas or frame",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Image, ImageManager};

    fn chunk(bytes: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(payload);
        if !payload.len().is_multiple_of(2) {
            bytes.push(0);
        }
    }

    fn riff(chunks: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&((chunks.len() as u32) + 4).to_le_bytes());
        bytes.extend_from_slice(b"WEBP");
        bytes.extend_from_slice(chunks);
        bytes
    }

    #[test]
    fn rejects_metadata_lengths_that_exceed_the_input() {
        for (kind, flags) in [(b"EXIF", 8), (b"ICCP", 32)] {
            let mut chunks = Vec::new();
            chunk(&mut chunks, b"VP8X", &[flags, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            chunk(&mut chunks, b"VP8L", &[0x2f, 0, 0, 0, 0]);
            chunks.extend_from_slice(kind);
            chunks.extend_from_slice(&u32::MAX.to_le_bytes());
            let bytes = riff(&chunks);
            assert!(matches!(
                Image::read(&bytes),
                Err(Error::Codec(ImageError::Decoding(error)))
                    if error.to_string().contains("invalid WebP RIFF chunk bounds")
            ));
        }
    }

    fn extended(flags: u8) -> Vec<u8> {
        let mut chunks = Vec::new();
        chunk(&mut chunks, b"VP8X", &[flags, 0, 0, 0, 3, 0, 0, 3, 0, 0]);
        if flags & 2 != 0 {
            chunk(&mut chunks, b"ANIM", &[0; 6]);
        }
        chunks
    }

    fn frame_header() -> Vec<u8> {
        vec![0, 0, 0, 0, 0, 0, 3, 0, 0, 3, 0, 0, 0, 0, 0, 0]
    }

    const VP8: [u8; 10] = [0, 0, 0, 0x9d, 1, 0x2a, 4, 0, 4, 0];
    const VP8L: [u8; 5] = [0x2f, 3, 0xc0, 0, 0];

    fn rejects_before_decode(chunks: &[u8], message: &str) {
        assert!(matches!(
            ImageManager::default().read(&riff(chunks)),
            Err(Error::Codec(ImageError::Decoding(error)))
                if error.to_string().contains(message)
        ));
    }

    #[test]
    fn checks_metadata_budget_across_top_level_chunks() {
        let mut chunks = extended(40);
        chunk(&mut chunks, b"ICCP", b"one");
        chunk(&mut chunks, b"VP8L", &VP8L);
        chunk(&mut chunks, b"EXIF", b"two");
        let bytes = riff(&chunks);
        let options = ImageOptions::default();
        assert!(validate(&bytes, &options, 6).is_ok());
        assert!(matches!(validate(&bytes, &options, 5), Err(Error::LimitExceeded)));
    }

    #[test]
    fn checks_payload_padding_and_riff_end() {
        let options = ImageOptions::default();
        let mut chunks = extended(0);
        chunk(&mut chunks, b"VP8L", &VP8L);
        chunk(&mut chunks, b"JUNK", &[0xff]);
        assert!(validate(&riff(&chunks), &options, 0).is_ok());
        let mut padded = riff(&chunks);
        padded.extend_from_slice(b"JUNK");
        assert!(validate(&padded, &options, 0).is_err());
        chunks.truncate(chunks.len() - 3);
        assert!(validate(&riff(&chunks), &options, 0).is_err());
    }

    #[test]
    fn rejects_bitstream_dimensions_that_disagree_with_the_canvas_or_frame() {
        let mut lossy = VP8;
        lossy[6] = 5;
        let mut lossless = VP8L;
        lossless[1] = 4;
        for (kind, data) in [(b"VP8 ", lossy.as_slice()), (b"VP8L", lossless.as_slice())] {
            let mut still = extended(0);
            chunk(&mut still, kind, data);
            rejects_before_decode(&still, "WebP bitstream dimensions do not match");

            let mut animation = extended(2);
            let mut frame = frame_header();
            chunk(&mut frame, kind, data);
            chunk(&mut animation, b"ANMF", &frame);
            rejects_before_decode(&animation, "WebP bitstream dimensions do not match");
        }
    }

    #[test]
    fn rejects_bitstreams_over_the_configured_budget() {
        let options = ImageOptions {
            max_dimension: 4,
            max_pixels: 16,
            ..ImageOptions::default()
        };
        let mut lossy = VP8;
        lossy[6] = 5;
        let mut lossless = VP8L;
        lossless[1] = 4;
        for (kind, data) in [(b"VP8 ", lossy.as_slice()), (b"VP8L", lossless.as_slice())] {
            let mut still = extended(0);
            chunk(&mut still, kind, data);
            assert!(matches!(
                validate(&riff(&still), &options, 0),
                Err(Error::LimitExceeded)
            ));

            let mut animation = extended(2);
            let mut frame = frame_header();
            chunk(&mut frame, kind, data);
            chunk(&mut animation, b"ANMF", &frame);
            assert!(matches!(
                validate(&riff(&animation), &options, 0),
                Err(Error::LimitExceeded)
            ));
        }
    }

    #[test]
    fn rejects_unsafe_first_frame_alpha_scan() {
        let mut frame = frame_header();
        chunk(&mut frame, b"ALPH", &[0; 17]);
        chunk(&mut frame, b"VP8 ", &VP8);
        let mut animation = extended(0x12);
        chunk(&mut animation, b"ANMF", &frame);
        rejects_before_decode(
            &animation,
            "unsupported WebP alpha chunk in first animation frame",
        );
    }

    #[test]
    fn rejects_extra_or_misplaced_frame_subchunks() {
        for kind in [b"EXIF", b"ICCP", b"XMP ", b"JUNK", b"VP8L", b"ALPH"] {
            let mut frame = frame_header();
            chunk(&mut frame, b"VP8L", &VP8L);
            chunk(&mut frame, kind, &VP8L);
            let mut animation = extended(2);
            chunk(&mut animation, b"ANMF", &frame);
            rejects_before_decode(&animation, "invalid WebP RIFF chunk bounds or layout");
        }
        let mut frame = frame_header();
        chunk(&mut frame, b"VP8L", &VP8L);
        frame.extend_from_slice(&[0; 2]);
        let mut animation = extended(2);
        chunk(&mut animation, b"ANMF", &frame);
        rejects_before_decode(&animation, "invalid WebP RIFF chunk bounds or layout");
    }

    #[test]
    fn validates_later_frames_and_checks_the_aggregate_canvas_budget() {
        let mut animation = extended(2);
        let mut first = frame_header();
        chunk(&mut first, b"VP8L", &VP8L);
        chunk(&mut animation, b"ANMF", &first);
        let mut second = frame_header();
        chunk(&mut second, b"ALPH", &[0; 17]);
        chunk(&mut second, b"VP8 ", &VP8);
        chunk(&mut animation, b"ANMF", &second);
        let options = ImageOptions {
            max_pixels: 32,
            ..ImageOptions::default()
        };
        let bytes = riff(&animation);
        assert!(validate(&bytes, &options, 0).is_ok());
        let options = ImageOptions {
            max_pixels: 31,
            ..options
        };
        assert!(matches!(validate(&bytes, &options, 0), Err(Error::LimitExceeded)));
    }

    #[test]
    fn decodes_an_animated_lossless_first_frame() -> Result<(), Error> {
        let mut still = Vec::new();
        image_webp::WebPEncoder::new(&mut still)
            .encode(&[10; 48], 4, 4, image_webp::ColorType::Rgb8)
            .map_err(Error::Webp)?;
        let mut frame = frame_header();
        frame.extend_from_slice(&still[12..]);
        let mut animation = extended(2);
        chunk(&mut animation, b"ANMF", &frame);
        let image = ImageManager::default().read(&riff(&animation))?;
        assert_eq!((image.width(), image.height()), (4, 4));
        Ok(())
    }

    #[test]
    fn reads_in_budget_webp_metadata() -> Result<(), Error> {
        let profile = b"synthetic ICC payload";
        let mut bytes = Vec::new();
        let mut encoder = image_webp::WebPEncoder::new(&mut bytes);
        encoder.set_icc_profile(profile.to_vec());
        encoder
            .encode(&[10, 20, 30], 1, 1, image_webp::ColorType::Rgb8)
            .map_err(Error::Webp)?;
        assert_eq!(
            Image::read(&bytes)?.icc_profile.as_deref(),
            Some(profile.as_slice())
        );
        Ok(())
    }
}
