use image::error::DecodingError;
use image::{ImageError, ImageFormat};

use crate::Error;

const METADATA_CAP: u64 = 4 * 1024 * 1024;

fn invalid_chunk() -> Error {
    Error::Codec(ImageError::Decoding(DecodingError::new(
        ImageFormat::WebP.into(),
        "invalid WebP RIFF chunk bounds",
    )))
}

// The image adapter does not forward max_alloc to image-webp's metadata readers.
// Validate the whole container before constructing the decoder, without copying any payload.
pub(crate) fn validate(bytes: &[u8], max_alloc: u64) -> Result<(), Error> {
    let Some((header, chunks)) = bytes.split_first_chunk::<12>() else {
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

    let mut budget = METADATA_CAP.min(max_alloc).min(bytes.len() as u64);
    validate_chunks(chunks, &mut budget, false)
}

fn validate_chunks(mut bytes: &[u8], budget: &mut u64, in_frame: bool) -> Result<(), Error> {
    while !bytes.is_empty() {
        let Some((&[a, b, c, d, l0, l1, l2, l3], rest)) = bytes.split_first_chunk::<8>() else {
            return Err(invalid_chunk());
        };
        let size = u32::from_le_bytes([l0, l1, l2, l3]);
        let padded = u64::from(size) + u64::from(size % 2);
        if padded > rest.len() as u64 {
            return Err(invalid_chunk());
        }
        let payload = &rest[..size as usize];
        match &[a, b, c, d] {
            b"EXIF" | b"ICCP" | b"XMP " => {
                *budget = budget.checked_sub(u64::from(size)).ok_or(Error::LimitExceeded)?;
            }
            b"ANMF" => {
                // ANMF has a 16-byte frame header followed by its own chunk sequence.
                // image-webp can register those subchunks for metadata extraction too.
                if in_frame || size < 24 {
                    return Err(invalid_chunk());
                }
                validate_chunks(&payload[16..], budget, true)?;
            }
            kind if (kind == b"VP8X" && size != 10)
                || (kind == b"ANIM" && size != 6)
                || (kind == b"VP8 " && size < 10)
                || (kind == b"VP8L" && size < 5)
                || (kind == b"ALPH" && size == 0) =>
            {
                return Err(invalid_chunk());
            }
            _ => {}
        }
        bytes = &rest[padded as usize..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Image;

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

    #[test]
    fn checks_metadata_budget_across_riff_and_animation_frame() {
        let mut chunks = Vec::new();
        chunk(&mut chunks, b"EXIF", b"one");
        let mut frame = vec![0; 16];
        chunk(&mut frame, b"ICCP", b"two");
        chunk(&mut chunks, b"ANMF", &frame);
        let bytes = riff(&chunks);
        assert!(validate(&bytes, 6).is_ok());
        assert!(matches!(validate(&bytes, 5), Err(Error::LimitExceeded)));
    }

    #[test]
    fn checks_payload_padding_and_riff_end() {
        let bytes = riff(b"JUNK\x01\0\0\0\xff");
        assert!(validate(&bytes, 0).is_err());
        let mut frame = vec![0; 16];
        frame.extend_from_slice(b"JUNK\x01\0\0\0");
        let mut chunks = Vec::new();
        chunk(&mut chunks, b"ANMF", &frame);
        assert!(validate(&riff(&chunks), 0).is_err());
        let mut padded = riff(b"JUNK\x01\0\0\0\xff\0");
        assert!(validate(&padded, 0).is_ok());
        padded.extend_from_slice(b"JUNK");
        assert!(validate(&padded, 0).is_err());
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
