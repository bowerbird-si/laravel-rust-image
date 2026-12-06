//! Compare every checked-in PHP case with the Rust raster engine and HTTP adapter.

use std::{fs, path::PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::axum::body::to_bytes;
use laravel_rust_image::{Alignment, Color, Error, Format, Image, ImageConfig, ImageManager, image_response};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
struct Cases<T> {
    cases: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct Input {
    id: String,
    op: String,
    #[serde(default)]
    args: Vec<Value>,
    input: Option<String>,
    pattern: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
    #[serde(default)]
    tolerance: u8,
    auto_orientation: Option<bool>,
    decode_animation: Option<bool>,
    rust_dimensions: Option<(u32, u32)>,
}

#[derive(Debug, Deserialize)]
struct Output {
    id: String,
    out: Value,
}

#[derive(Debug, Deserialize)]
struct Facts {
    width: u32,
    height: u32,
    aspect: f64,
    mime: String,
    samples: Vec<[u8; 4]>,
}

trait FixtureValue<T> {
    fn checked(self) -> T;
}

impl<T> FixtureValue<T> for Option<T> {
    #[track_caller]
    fn checked(self) -> T {
        self.unwrap_or_else(|| panic!("missing fixture value"))
    }
}

impl<T, E: std::fmt::Display> FixtureValue<T> for Result<T, E> {
    #[track_caller]
    fn checked(self) -> T {
        self.unwrap_or_else(|error| panic!("invalid fixture value: {error}"))
    }
}

fn conformance_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance")
}

fn get_cases(group: &str) -> Vec<(Input, Output)> {
    let path = conformance_path();
    let input: Cases<Input> =
        serde_json::from_slice(&fs::read(path.join(format!("cases/{group}.json"))).checked()).checked();
    let output: Cases<Output> =
        serde_json::from_slice(&fs::read(path.join(format!("fixtures/{group}.json"))).checked()).checked();
    assert_eq!(input.cases.len(), output.cases.len(), "{group}");
    input
        .cases
        .into_iter()
        .zip(output.cases)
        .map(|(input, output)| {
            assert_eq!(input.id, output.id, "{group}");
            (input, output)
        })
        .collect()
}

fn source(pattern: &str, format: &str) -> Vec<u8> {
    fs::read(conformance_path().join(format!("fixtures/{pattern}-{format}.bin"))).checked()
}

fn webp_image_chunk(bytes: &[u8]) -> Option<[u8; 4]> {
    let mut chunks = bytes.get(12..)?;
    while let Some((&[a, b, c, d, l0, l1, l2, l3], rest)) = chunks.split_first_chunk::<8>() {
        let kind = [a, b, c, d];
        if matches!(&kind, b"VP8 " | b"VP8L") {
            return Some(kind);
        }
        let size = usize::try_from(u32::from_le_bytes([l0, l1, l2, l3])).ok()?;
        chunks = rest.get(size.checked_add(size % 2)?..)?;
    }
    None
}

fn match_facts(case: &Input, bytes: &[u8], mime: &str, value: &Value) {
    let (id, tolerance) = (case.id.as_str(), case.tolerance);
    let want: Facts = serde_json::from_value(value.clone()).checked();
    let image = Image::read(bytes).unwrap_or_else(|error| panic!("{id}: decode output: {error}"));
    let (w, h) = image.dimensions();
    let php_dimensions = (want.width, want.height);
    if let Some(rust_dimensions) = case.rust_dimensions {
        assert_ne!(
            rust_dimensions, php_dimensions,
            "{id}: documented size difference"
        );
        assert_eq!((w, h), rust_dimensions, "{id}: Rust dimensions");
    } else {
        assert_eq!((w, h), php_dimensions, "{id}: dimensions");
        assert!((image.aspect_ratio() - want.aspect).abs() < 1e-12, "{id}: aspect");
    }
    assert_eq!(mime, want.mime, "{id}: output MIME");
    assert_eq!(
        image.source_format().checked().media_type(),
        mime,
        "{id}: detected MIME"
    );
    let points = [(0, 0), (w - 1, 0), (w / 2, h / 2), (0, h - 1), (w - 1, h - 1)];
    assert_eq!(points.len(), want.samples.len(), "{id}: sample count");
    for ((x, y), expected) in points.into_iter().zip(want.samples) {
        let actual = image.pick_color(x, y).checked().channels();
        for channel in 0..4 {
            if channel < 3 && expected[3] == 0 && actual[3] == 0 {
                continue;
            }
            assert!(
                actual[channel].abs_diff(expected[channel]) <= tolerance,
                "{id}: pixel ({x},{y}) got {actual:?}, expected {expected:?} (tolerance {tolerance})",
            );
        }
    }
}

fn anchor(input: &str) -> Alignment {
    match input {
        "center" => Alignment::Center,
        "left" => Alignment::Left,
        "right" => Alignment::Right,
        "top-left" => Alignment::TopLeft,
        _ => panic!("unknown anchor {input}"),
    }
}

fn apply_operation(img: &mut Image, case: &Input) -> Result<(), Error> {
    let a = &case.args;
    let u32opt = |i: usize| a[i].as_u64().map(|n| u32::try_from(n).checked());
    let u = |i: usize| u32opt(i).checked();
    let i = |index: usize| i32::try_from(a[index].as_i64().checked()).checked();
    let s = |i: usize| a[i].as_str().checked();
    let c = |i: usize| s(i).parse::<Color>().checked();
    match case.op.as_str() {
        "create" | "read" | "encode" => return Ok(()),
        "resize" => img.resize(u32opt(0), u32opt(1))?,
        "resizeDown" => img.resize_down(u32opt(0), u32opt(1))?,
        "scale" => img.scale(u32opt(0), u32opt(1))?,
        "scaleDown" => img.scale_down(u32opt(0), u32opt(1))?,
        "cover" => img.cover(u(0), u(1), anchor(s(2)))?,
        "coverDown" => img.cover_down(u(0), u(1), anchor(s(2)))?,
        "crop" => img.crop(u(0), u(1), (i(2), i(3)), c(4), anchor(s(5)))?,
        "pad" => img.pad(u(0), u(1), c(2), anchor(s(3)))?,
        "contain" => img.contain(u(0), u(1), c(2), anchor(s(3)))?,
        "flip" => img.flip(),
        "flop" => img.flop(),
        "rotate" => img.rotate(a[0].as_f64().checked(), c(1))?,
        "orient" => img.orient(),
        "greyscale" => img.greyscale(),
        "invert" => img.invert(),
        "brightness" => img.brightness(i(0)),
        "contrast" => img.contrast(i(0)),
        "colorize" => img.colorize(i(0), i(1), i(2)),
        "blur" => img.blur(u(0)),
        "fill" if a.len() == 3 => img.fill_region(c(0), u(1), u(2)),
        "fill" => img.fill(c(0)),
        "place" => {
            let mut stamp = Image::create(6, 4)?;
            stamp.fill(Color::rgb(224, 32, 64));
            img.place(&stamp, anchor(s(0)), (i(1), i(2)), u8::try_from(u(3)).checked())
        }
        op => panic!("{}: unknown op {op}", case.id),
    };
    Ok(())
}

#[test]
fn image_fixtures() {
    for (case, expected) in get_cases("image") {
        let id = case.id.as_str();
        let options = ImageManager::default().options().clone();
        let mut options = options;
        if let Some(value) = case.auto_orientation {
            options.auto_orientation = value;
        }
        if let Some(value) = case.decode_animation {
            options.decode_animation = value;
        }
        let manager = ImageManager::new(options);
        let fixture = &expected.out;
        if case.op == "defaults" {
            let o = manager.options();
            assert_eq!(o.auto_orientation, fixture["auto_orientation"], "{id}");
            assert_eq!(o.decode_animation, fixture["decode_animation"], "{id}");
            assert_eq!(
                o.blending_color,
                fixture["blending_color"].as_str().checked().parse().checked(),
                "{id}"
            );
            assert_eq!(o.strip, fixture["strip"], "{id}");
            assert_eq!(
                fixture["driver"], "Intervention\\Image\\Drivers\\Gd\\Driver",
                "{id}"
            );
            continue;
        }

        let mut image = if case.op == "create" {
            manager.create(24, 16)
        } else {
            let input_format = case.input.as_deref().unwrap_or("png");
            let input = source(case.pattern.as_deref().unwrap_or("checker"), input_format);
            manager.read(&input)
        }
        .unwrap_or_else(|error| panic!("{id}: source: {error}"));
        apply_operation(&mut image, &case).unwrap_or_else(|error| panic!("{id}: {error}"));
        if let Some(input_mime) = fixture["input_mime"].as_str() {
            assert_eq!(image.source_format().checked().media_type(), input_mime, "{id}");
            assert_eq!(
                image.frame_count() as u64,
                fixture["frame_count"].as_u64().checked(),
                "{id}"
            );
            assert_eq!(image.is_animated(), fixture["animated"], "{id}");
        }
        let output = match case.format.as_deref().unwrap_or("png") {
            "png" => image.to_png(),
            "jpeg" => image.to_jpeg(case.quality),
            "gif" => image.to_gif(),
            "webp" => image.to_webp(case.quality),
            "bmp" => image.to_bmp(),
            "auto" => image.encode_auto(case.quality),
            format => panic!("{id}: unknown output {format}"),
        }
        .unwrap_or_else(|error| panic!("{id}: encode: {error}"));
        match_facts(&case, output.to_bytes(), output.media_type(), fixture);

        if let Some(delays) = fixture["encoded_delays_ms"].as_array() {
            let animation = Image::read(output.to_bytes()).checked();
            let got: Vec<_> = (0..animation.frame_count())
                .map(|n| animation.frame_delay_ms(n).checked())
                .collect();
            let want: Vec<_> = delays.iter().map(|d| d.as_f64().checked()).collect();
            assert_eq!(got, want, "{id}: frame delay");
        }
        if let Some(prefix) = fixture["data_uri_prefix"].as_str() {
            assert!(fixture["byte_size"].as_u64().checked() > 0, "{id}");
            let uri = output.to_data_uri();
            assert_eq!(
                STANDARD.decode(uri.strip_prefix(prefix).checked()).checked(),
                output.to_bytes(),
                "{id}"
            );
            assert_eq!(output.size(), output.to_bytes().len(), "{id}");
            assert_eq!(output.clone().into_bytes(), output.to_bytes(), "{id}");
            assert_eq!(
                manager.read_data_uri(&uri).checked().dimensions(),
                image.dimensions(),
                "{id}"
            );
            assert_eq!(
                manager
                    .read_base64(uri.strip_prefix(prefix).checked())
                    .checked()
                    .dimensions(),
                image.dimensions(),
                "{id}"
            );
            if let Some(quality) = case.quality
                && output.format() == Format::Webp
            {
                assert_eq!(
                    webp_image_chunk(output.to_bytes()),
                    Some(if quality == 100 { *b"VP8L" } else { *b"VP8 " }),
                    "{id}: WebP quality mode"
                );
            }
        }
    }
}

#[test]
fn higher_lossy_quality_preserves_more_texture() {
    let original = Image::read(&source("textured", "png")).checked();
    let (width, height) = original.dimensions();
    let rgb_error = |decoded: &Image| {
        let mut sum = 0_u64;
        for y in 0..height {
            for x in 0..width {
                let expected = original.pick_color(x, y).checked().channels();
                let actual = decoded.pick_color(x, y).checked().channels();
                sum += (0..3)
                    .map(|c| u64::from(expected[c].abs_diff(actual[c])))
                    .sum::<u64>();
            }
        }
        sum
    };

    for (name, webp) in [("jpeg", false), ("webp", true)] {
        let encode = |quality| {
            if webp {
                original.to_webp(Some(quality))
            } else {
                original.to_jpeg(Some(quality))
            }
            .checked()
        };
        let low = encode(35);
        let high = encode(95);
        assert!(
            low.size() < high.size(),
            "{name}: higher quality should retain more data"
        );
        let low_error = rgb_error(&Image::read(low.to_bytes()).checked());
        let high_error = rgb_error(&Image::read(high.to_bytes()).checked());
        assert!(
            high_error < low_error,
            "{name}: RGB error {low_error} at 35, {high_error} at 95"
        );
    }
}

#[tokio::test]
async fn laravel_fixtures() {
    for (case, expected) in get_cases("laravel") {
        let id = case.id.as_str();
        let fixture = &expected.out;
        if case.op == "defaults" {
            let o = ImageConfig::default().options;
            assert_eq!(
                fixture["driver"], "Intervention\\Image\\Drivers\\Gd\\Driver",
                "{id}"
            );
            assert_eq!(o.auto_orientation, fixture["options"]["autoOrientation"], "{id}");
            assert_eq!(o.decode_animation, fixture["options"]["decodeAnimation"], "{id}");
            assert_eq!(
                o.blending_color,
                fixture["options"]["backgroundColor"]
                    .as_str()
                    .checked()
                    .parse()
                    .checked(),
                "{id}"
            );
            assert_eq!(o.strip, fixture["options"]["strip"], "{id}");
            continue;
        }
        let source = source("flat", "png");
        let manager = Image::manager();
        let image = match case.args[0].as_str().checked() {
            "source" => Image::read(&source).checked(),
            "path" | "file-info" => manager
                .read_path(conformance_path().join("fixtures/flat-png.bin"))
                .checked(),
            "stream" => manager.read_stream(std::io::Cursor::new(source)).checked(),
            "base64" => manager.read_base64(&STANDARD.encode(source)).checked(),
            "data-uri" => manager
                .read_data_uri(&format!("data:image/png;base64,{}", STANDARD.encode(source)))
                .checked(),
            "created" => {
                let mut image = Image::create(24, 16).checked();
                image.fill(Color::rgb(80, 120, 150));
                image
            }
            _ => panic!("{id}: unknown source kind"),
        };
        let response = image_response(&image, case.args[1].as_str().and_then(Format::parse), None).checked();
        assert_eq!(
            u64::from(response.status().as_u16()),
            fixture["status"].as_u64().checked(),
            "{id}"
        );
        let mime = response.headers()["content-type"].to_str().checked().to_owned();
        let bytes = to_bytes(response.into_body(), 50_000).await.checked();
        match_facts(&case, &bytes, &mime, fixture);
    }
}
