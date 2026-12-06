use image::metadata::{LoopCount, Orientation};
use image::{Delay, DynamicImage, Frame, Pixel, Rgba, RgbaImage, imageops};

use crate::{Color, Error, Format, ImageManager, ImageOptions};

/// Anchor for PHP's `position` argument, e.g. `Alignment::BottomRight` for `'bottom-right'`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Alignment {
    /// PHP `'top-left'`. Example: `Alignment::TopLeft`.
    TopLeft,
    /// PHP `'top'`. Example: `Alignment::Top`.
    Top,
    /// PHP `'top-right'`. Example: `Alignment::TopRight`.
    TopRight,
    /// PHP `'left'`. Example: `Alignment::Left`.
    Left,
    /// PHP `'center'`. Example: `Alignment::Center`.
    #[default]
    Center,
    /// PHP `'right'`. Example: `Alignment::Right`.
    Right,
    /// PHP `'bottom-left'`. Example: `Alignment::BottomLeft`.
    BottomLeft,
    /// PHP `'bottom'`. Example: `Alignment::Bottom`.
    Bottom,
    /// PHP `'bottom-right'`. Example: `Alignment::BottomRight`.
    BottomRight,
}

impl Alignment {
    fn axes(self) -> (u8, u8) {
        use Alignment::*;
        match self {
            TopLeft => (0, 0),
            Top => (1, 0),
            TopRight => (2, 0),
            Left => (0, 1),
            Center => (1, 1),
            Right => (2, 1),
            BottomLeft => (0, 2),
            Bottom => (1, 2),
            BottomRight => (2, 2),
        }
    }

    fn position(self, outer: (u32, u32), inner: (u32, u32), offsets: (i32, i32)) -> (i64, i64) {
        fn axis(outer: u32, inner: u32, direction: u8, offset: i32) -> i64 {
            let outer = i64::from(outer);
            let inner = i64::from(inner);
            let offset = i64::from(offset);
            match direction {
                0 => offset,
                1 => (outer + 1) / 2 - (inner + 1) / 2 + offset,
                _ => outer - inner - offset,
            }
        }
        let (x, y) = self.axes();
        (
            axis(outer.0, inner.0, x, offsets.0),
            axis(outer.1, inner.1, y, offsets.1),
        )
    }
}

/// A mutable raster or GIF frame set, corresponding to PHP's `ImageInterface`.
///
/// Example: `let mut thumbnail = Image::read(&bytes)?;`.
#[derive(Clone)]
pub struct Image {
    pub(crate) first: RgbaImage,
    pub(crate) delay: Delay,
    pub(crate) rest: Vec<Frame>,
    pub(crate) loops: LoopCount,
    pub(crate) options: ImageOptions,
    pub(crate) source: Option<Format>,
    pub(crate) orientation: Orientation,
    pub(crate) icc_profile: Option<Vec<u8>>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Image")
            .field("dimensions", &self.dimensions())
            .field("frame_count", &self.frame_count())
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl Image {
    pub(crate) fn single(first: RgbaImage, options: ImageOptions, source: Option<Format>) -> Self {
        Self {
            first,
            options,
            source,
            rest: Vec::new(),
            delay: Delay::from_numer_denom_ms(0, 1),
            loops: LoopCount::Infinite,
            orientation: Orientation::NoTransforms,
            icc_profile: None,
        }
    }

    pub(crate) fn animated(mut frames: Vec<Frame>, options: ImageOptions, loops: LoopCount) -> Self {
        let first = frames.remove(0);
        let delay = first.delay();
        Self {
            rest: frames,
            delay,
            loops,
            ..Self::single(first.into_buffer(), options, Some(Format::Gif))
        }
    }

    /// Returns a default manager, like the default PHP `Image` facade binding.
    /// Example: `Image::manager().create(24, 16)?`.
    pub fn manager() -> ImageManager {
        ImageManager::default()
    }

    /// Binary counterpart of PHP v3 `Image::read` and v4 `Image::decodeBinary`.
    /// Example: `Image::read(&bytes)?`.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        Self::manager().read(bytes)
    }

    /// Counterpart of PHP v3 `Image::create` and v4 `Image::createImage`.
    /// Example: `Image::create(32, 24)?`.
    pub fn create(width: u32, height: u32) -> Result<Self, Error> {
        Self::manager().create(width, height)
    }

    /// Equivalent of PHP `Image::width()`. Example: `image.width()`.
    pub fn width(&self) -> u32 {
        self.first.width()
    }

    /// Equivalent of PHP `Image::height()`. Example: `image.height()`.
    pub fn height(&self) -> u32 {
        self.first.height()
    }

    /// Equivalent of PHP `Image::size()`. Example: `let (w, h) = image.dimensions();`.
    pub fn dimensions(&self) -> (u32, u32) {
        self.first.dimensions()
    }

    /// Equivalent of PHP `Image::size()->aspectRatio()`. Example: `image.aspect_ratio()`.
    pub fn aspect_ratio(&self) -> f64 {
        f64::from(self.width()) / f64::from(self.height())
    }

    /// Equivalent of PHP `Image::origin()->mediaType()`. Example: `image.source_format()`.
    pub const fn source_format(&self) -> Option<Format> {
        self.source
    }

    /// Equivalent of PHP `Image::pickColor` on frame 0. Example: `image.pick_color(0, 0)`.
    pub fn pick_color(&self, x: u32, y: u32) -> Option<Color> {
        self.first.get_pixel_checked(x, y).copied().map(Color)
    }

    /// Equivalent of PHP `Image::isAnimated`. Example: `assert!(!Image::create(1, 1)?.is_animated())`.
    pub fn is_animated(&self) -> bool {
        !self.rest.is_empty()
    }

    /// Number of frames, like counting PHP's `Image` iterator. Example: `image.frame_count()`.
    pub fn frame_count(&self) -> usize {
        self.rest.len() + 1
    }

    /// Returns a frame delay in milliseconds, like PHP's `Frame::delay()` multiplied by 1000.
    /// Example: `image.frame_delay_ms(0)`.
    pub fn frame_delay_ms(&self, index: usize) -> Option<f64> {
        let delay = if index == 0 {
            self.delay
        } else {
            self.rest.get(index - 1)?.delay()
        };
        let (num, den) = delay.numer_denom_ms();
        Some(f64::from(num) / f64::from(den))
    }

    fn frames_mut(&mut self) -> impl Iterator<Item = &mut RgbaImage> {
        std::iter::once(&mut self.first).chain(self.rest.iter_mut().map(Frame::buffer_mut))
    }

    fn transform(&mut self, mut f: impl FnMut(&RgbaImage) -> RgbaImage) -> &mut Self {
        for frame in self.frames_mut() {
            *frame = f(frame);
        }
        self
    }

    fn pixels(&mut self, mut apply: impl FnMut(&mut Rgba<u8>)) -> &mut Self {
        for frame in self.frames_mut() {
            for pixel in frame.pixels_mut() {
                apply(pixel);
            }
        }
        self
    }

    fn check(&self, w: u32, h: u32) -> Result<(), Error> {
        self.options.check(w, h, self.frame_count())
    }

    fn check_resample(&self, (sw, sh): (u32, u32), (w, h): (u32, u32)) -> Result<(), Error> {
        let (sw, sh, w, h) = (u64::from(sw), u64::from(sh), u64::from(w), u64::from(h));
        // Per axis, an output boundary can split a source pixel at most once.
        // Thus a whole row/column visits at most source_len + output_len samples.
        let horizontal = (sw + w).saturating_mul(sh);
        let vertical = (sh + h).saturating_mul(w);
        let work = match (sw == w, sh == h) {
            (true, true) => w * h,
            (true, false) => vertical,
            (false, true) => horizontal,
            (false, false) => {
                // One frame at a time, at most 128 MiB of premultiplied RGBA accumulators.
                const MAX_INTERMEDIATE_PIXELS: u64 = 128 * 1024 * 1024 / size_of::<Sample>() as u64;
                if w * sh > self.options.max_pixels.min(MAX_INTERMEDIATE_PIXELS) {
                    return Err(Error::LimitExceeded);
                }
                horizontal.saturating_add(vertical)
            }
        };
        let frames = u64::try_from(self.frame_count()).unwrap_or(u64::MAX);
        if work > self.options.max_pixels.saturating_mul(4) / frames {
            return Err(Error::LimitExceeded);
        }
        Ok(())
    }

    /// Resizes axes independently, like PHP's `resize`. Example: `image.resize(Some(32), None)?`.
    pub fn resize(&mut self, w: Option<u32>, h: Option<u32>) -> Result<&mut Self, Error> {
        self.resize_exact(w.unwrap_or(self.width()), h.unwrap_or(self.height()))
    }

    /// Never enlarges an axis, like PHP's `resizeDown`. Example: `image.resize_down(Some(32), None)?`.
    pub fn resize_down(&mut self, w: Option<u32>, h: Option<u32>) -> Result<&mut Self, Error> {
        self.resize_exact(
            w.unwrap_or(self.width()).min(self.width()),
            h.unwrap_or(self.height()).min(self.height()),
        )
    }

    /// Fits within a box, like PHP's `scale`. Example: `image.scale(Some(32), Some(24))?`.
    pub fn scale(&mut self, w: Option<u32>, h: Option<u32>) -> Result<&mut Self, Error> {
        let (w, h) = fitted(self.dimensions(), w, h);
        self.resize_exact(w, h)
    }

    /// Fits without enlargement, like PHP's `scaleDown`. Example: `image.scale_down(Some(32), None)?`.
    pub fn scale_down(&mut self, w: Option<u32>, h: Option<u32>) -> Result<&mut Self, Error> {
        let (w, h) = fitted(self.dimensions(), w, h);
        self.resize_exact(w.min(self.width()), h.min(self.height()))
    }

    fn resize_exact(&mut self, w: u32, h: u32) -> Result<&mut Self, Error> {
        self.check(w, h)?;
        if self.dimensions() == (w, h) {
            return Ok(self);
        }
        self.check_resample(self.dimensions(), (w, h))?;
        Ok(self.transform(|f| resample(f, w, h, (0, 0, f.width(), f.height()))))
    }

    /// Crops then resizes, like PHP's `cover`. Example: `image.cover(32, 24, Alignment::Center)?`.
    pub fn cover(&mut self, w: u32, h: u32, anchor: Alignment) -> Result<&mut Self, Error> {
        self.cover_impl(w, h, anchor, false)
    }

    /// Covers without enlarging, like PHP's `coverDown`.
    /// Example: `image.cover_down(32, 24, Alignment::Center)?`.
    pub fn cover_down(&mut self, w: u32, h: u32, anchor: Alignment) -> Result<&mut Self, Error> {
        self.cover_impl(w, h, anchor, true)
    }

    fn cover_impl(&mut self, w: u32, h: u32, anchor: Alignment, down: bool) -> Result<&mut Self, Error> {
        if w == 0 || h == 0 {
            return Err(Error::InvalidGeometry);
        }
        let (cw, ch) = fitted((w, h), Some(self.width()), Some(self.height()));
        let (x, y) = anchor.position(self.dimensions(), (cw, ch), (0, 0));
        let (w, h) = if down { (w.min(cw), h.min(ch)) } else { (w, h) };
        self.check(w, h)?;
        self.check_resample((cw, ch), (w, h))?;
        Ok(self.transform(|f| resample(f, w, h, (x as u32, y as u32, cw, ch))))
    }

    /// Extracts an anchored rectangle, like PHP's `crop`. Uncovered areas use `background`.
    /// Example: `image.crop(32, 24, (5, 0), Color::WHITE, Alignment::TopLeft)?`.
    pub fn crop(
        &mut self,
        w: u32,
        h: u32,
        offset: (i32, i32),
        background: Color,
        anchor: Alignment,
    ) -> Result<&mut Self, Error> {
        self.check(w, h)?;
        let (x, y) = anchor.position(self.dimensions(), (w, h), (0, 0));
        let (x, y) = (x + i64::from(offset.0), y + i64::from(offset.1));
        Ok(self.transform(|f| {
            RgbaImage::from_fn(w, h, |dx, dy| {
                let src_x = u32::try_from(x + i64::from(dx)).ok();
                let src_y = u32::try_from(y + i64::from(dy)).ok();
                src_x
                    .zip(src_y)
                    .and_then(|(sx, sy)| f.get_pixel_checked(sx, sy))
                    .copied()
                    .unwrap_or(background.0)
            })
        }))
    }

    /// Fits into a canvas without enlarging, like PHP's `pad`.
    /// Example: `image.pad(32, 24, Color::WHITE, Alignment::Center)?`.
    pub fn pad(&mut self, w: u32, h: u32, background: Color, anchor: Alignment) -> Result<&mut Self, Error> {
        self.contain_impl(w, h, background, anchor, true)
    }

    /// Fits into a canvas, like PHP's `contain`. Example: `image.contain(32, 24, Color::WHITE, Alignment::Center)?`.
    pub fn contain(
        &mut self,
        w: u32,
        h: u32,
        background: Color,
        anchor: Alignment,
    ) -> Result<&mut Self, Error> {
        self.contain_impl(w, h, background, anchor, false)
    }

    fn contain_impl(
        &mut self,
        w: u32,
        h: u32,
        background: Color,
        anchor: Alignment,
        down: bool,
    ) -> Result<&mut Self, Error> {
        self.check(w, h)?;
        let (iw, ih) = self.dimensions();
        let (rw, rh) = fitted((iw, ih), Some(w), Some(h));
        let (rw, rh) = if down { (rw.min(iw), rh.min(ih)) } else { (rw, rh) };
        self.check_resample((iw, ih), (rw, rh))?;
        let (x, y) = anchor.position((w, h), (rw, rh), (0, 0));
        Ok(self.transform(|f| {
            let mut canvas = RgbaImage::from_pixel(w, h, background.0);
            let resized = resample(f, rw, rh, (0, 0, iw, ih));
            imageops::replace(&mut canvas, &resized, x, y);
            canvas
        }))
    }

    /// Mirrors top to bottom, like PHP's `flip`. Example: `image.flip().to_png()?`.
    pub fn flip(&mut self) -> &mut Self {
        for frame in self.frames_mut() {
            imageops::flip_vertical_in_place(frame);
        }
        self
    }

    /// Mirrors left to right, like PHP's `flop`. Example: `image.flop().to_png()?`.
    pub fn flop(&mut self) -> &mut Self {
        for frame in self.frames_mut() {
            imageops::flip_horizontal_in_place(frame);
        }
        self
    }

    /// Rotates counterclockwise in degrees, like PHP's `rotate`.
    /// Example: `image.rotate(90.0, Color::WHITE)?`.
    pub fn rotate(&mut self, degrees: f64, background: Color) -> Result<&mut Self, Error> {
        if !degrees.is_finite() {
            return Err(Error::InvalidGeometry);
        }
        let degrees = degrees.rem_euclid(360.0);
        if degrees == 0.0 {
            return Ok(self);
        }
        if degrees == 90.0 {
            return Ok(self.transform(imageops::rotate270));
        }
        if degrees == 180.0 {
            return Ok(self.transform(imageops::rotate180));
        }
        if degrees == 270.0 {
            return Ok(self.transform(imageops::rotate90));
        }

        let (sin, cos) = degrees.to_radians().sin_cos();
        let (sw, sh) = (f64::from(self.width()), f64::from(self.height()));
        let (w, h) = (
            (sw * cos.abs() + sh * sin.abs()).ceil() as u32,
            (sw * sin.abs() + sh * cos.abs()).ceil() as u32,
        );
        self.check(w, h)?;
        Ok(self.transform(|f| {
            RgbaImage::from_fn(w, h, |x, y| {
                let (x, y) = (
                    f64::from(x) + 0.5 - f64::from(w) / 2.0,
                    f64::from(y) + 0.5 - f64::from(h) / 2.0,
                );
                let (sx, sy) = (x * cos - y * sin + sw / 2.0, x * sin + y * cos + sh / 2.0);
                if sx >= 0.0 && sy >= 0.0 && sx < sw && sy < sh {
                    *f.get_pixel(sx as u32, sy as u32)
                } else {
                    background.0
                }
            })
        }))
    }

    /// Applies EXIF orientation once, like PHP's `orient`. Example: `image.orient().to_png()?`.
    pub fn orient(&mut self) -> &mut Self {
        let orientation = std::mem::replace(&mut self.orientation, Orientation::NoTransforms);
        if orientation != Orientation::NoTransforms {
            for frame in self.frames_mut() {
                let mut raster = DynamicImage::ImageRgba8(std::mem::take(frame));
                raster.apply_orientation(orientation);
                *frame = raster.into_rgba8();
            }
        }
        self
    }

    /// Converts RGB to luminance, like PHP's `greyscale`. Example: `image.greyscale().to_png()?`.
    pub fn greyscale(&mut self) -> &mut Self {
        self.pixels(|Rgba([r, g, b, _])| {
            let luma = (f64::from(*r) * 0.299 + f64::from(*g) * 0.587 + f64::from(*b) * 0.114) as u8;
            (*r, *g, *b) = (luma, luma, luma);
        })
    }

    /// Inverts RGB, like PHP's `invert`. Example: `image.invert().to_png()?`.
    pub fn invert(&mut self) -> &mut Self {
        self.pixels(|p| p.0[..3].iter_mut().for_each(|c| *c = 255 - *c))
    }

    /// Adjusts brightness as a signed percentage, like PHP's `brightness`. Example: `image.brightness(20)`.
    pub fn brightness(&mut self, level: i32) -> &mut Self {
        let shift = (f64::from(level.clamp(-100, 100)) * 2.55) as i32;
        self.pixels(|p| {
            p.0[..3]
                .iter_mut()
                .for_each(|c| *c = (i32::from(*c) + shift).clamp(0, 255) as u8)
        })
    }

    /// Adjusts contrast, like PHP's `contrast`. Example: `image.contrast(-20)`.
    pub fn contrast(&mut self, level: i32) -> &mut Self {
        let factor = (1.0 + f64::from(level.clamp(-100, 100)) / 100.0).powi(2);
        self.pixels(|p| {
            p.0[..3]
                .iter_mut()
                .for_each(|c| *c = ((f64::from(*c) - 127.5) * factor + 127.5) as u8)
        })
    }

    /// Shifts individual RGB channels, like PHP's `colorize`. Example: `image.colorize(20, -10, 5)`.
    pub fn colorize(&mut self, red: i32, green: i32, blue: i32) -> &mut Self {
        let shifts = [red, green, blue].map(|n| (f64::from(n.clamp(-100, 100)) * 2.55).round() as i32);
        self.pixels(|p| {
            for (c, shift) in p.0.iter_mut().zip(shifts) {
                *c = (i32::from(*c) + shift).clamp(0, 255) as u8;
            }
        })
    }

    /// Repeats a 3×3 Gaussian filter, like PHP's `blur`, with at most 32 passes.
    /// Example: `image.blur(2).to_png()?`.
    pub fn blur(&mut self, passes: u32) -> &mut Self {
        for _ in 0..passes.min(32) {
            self.transform(|f| {
                RgbaImage::from_fn(f.width(), f.height(), |x, y| {
                    let mut sum = [0_u32; 4];
                    for (sy, wy) in [(y.saturating_sub(1), 1), (y, 2), ((y + 1).min(f.height() - 1), 1)] {
                        for (sx, wx) in [(x.saturating_sub(1), 1), (x, 2), ((x + 1).min(f.width() - 1), 1)] {
                            for (dst, src) in sum.iter_mut().zip(f.get_pixel(sx, sy).0) {
                                *dst += wx * wy * u32::from(src);
                            }
                        }
                    }
                    Rgba(sum.map(|value| (value / 16) as u8))
                })
            });
        }
        self
    }

    /// Blends a color over the entire image, like PHP's positionless `fill`.
    /// Example: `image.fill(Color::rgb(20, 40, 60))`.
    pub fn fill(&mut self, color: Color) -> &mut Self {
        self.pixels(|p| p.blend(&color.0))
    }

    /// Flood-fills equal, 4-connected pixels, like PHP's `fill($color, $x, $y)`.
    /// Example: `image.fill_region(Color::WHITE, 0, 0)`.
    pub fn fill_region(&mut self, color: Color, x: u32, y: u32) -> &mut Self {
        for frame in self.frames_mut() {
            let Some(&replaced) = frame.get_pixel_checked(x, y) else {
                continue;
            };
            let mut painted = replaced;
            painted.blend(&color.0);
            if replaced == painted {
                continue;
            }
            let mut queue = vec![(x, y)];
            frame.put_pixel(x, y, painted);
            while let Some((x, y)) = queue.pop() {
                for (x, y) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if let Some(pixel) = frame.get_pixel_mut_checked(x, y)
                        && *pixel == replaced
                    {
                        *pixel = painted;
                        queue.push((x, y));
                    }
                }
            }
        }
        self
    }

    /// Composites the first watermark frame, like PHP's `place`.
    /// Example: `image.place(&stamp, Alignment::BottomRight, (4, 4), 80)`.
    pub fn place(
        &mut self,
        watermark: &Self,
        anchor: Alignment,
        offset: (i32, i32),
        opacity: u8,
    ) -> &mut Self {
        let (x, y) = anchor.position(self.dimensions(), watermark.dimensions(), offset);
        let opacity = u16::from(opacity.min(100));
        for frame in self.frames_mut() {
            let left = x.max(0);
            let top = y.max(0);
            let right = (x + i64::from(watermark.width())).min(i64::from(frame.width()));
            let bottom = (y + i64::from(watermark.height())).min(i64::from(frame.height()));
            for dy in top..bottom {
                for dx in left..right {
                    let mut src = *watermark.first.get_pixel((dx - x) as u32, (dy - y) as u32);
                    src.0[3] = ((u16::from(src.0[3]) * opacity + 50) / 100) as u8;
                    frame.get_pixel_mut(dx as u32, dy as u32).blend(&src);
                }
            }
        }
        self
    }
}

fn fitted((w, h): (u32, u32), tw: Option<u32>, th: Option<u32>) -> (u32, u32) {
    fn proportion(target: u32, input: u32, divisor: u32) -> u32 {
        if target == 0 {
            return 0;
        }
        let numerator = u64::from(target) * u64::from(input);
        u32::try_from(((numerator + u64::from(divisor) / 2) / u64::from(divisor)).max(1)).unwrap_or(u32::MAX)
    }
    match (tw, th) {
        (Some(tw), Some(th)) => (tw.min(proportion(th, w, h)), th.min(proportion(tw, h, w))),
        (Some(tw), None) => (tw, proportion(tw, h, w)),
        (None, Some(th)) => (proportion(th, w, h), th),
        (None, None) => (w, h),
    }
}

type Sample = [f64; 4];

fn premultiply(Rgba([r, g, b, a]): Rgba<u8>) -> Sample {
    let alpha = f64::from(a);
    [
        f64::from(r) * alpha,
        f64::from(g) * alpha,
        f64::from(b) * alpha,
        alpha,
    ]
}

fn finish([r, g, b, alpha]: Sample, area: f64) -> Rgba<u8> {
    if alpha == 0.0 {
        return Color::TRANSPARENT.0;
    }
    let [r, g, b] = [r, g, b].map(|v| (v / alpha).round() as u8);
    Rgba([r, g, b, (alpha / area).round() as u8])
}

// Use integer edge coordinates in units of 1/dst_len source pixels. The
// weights for each output sum to src_len, with no floating-point boundary drift.
fn area_sample(src_len: u32, dst_len: u32, dst: u32, mut sample: impl FnMut(u32) -> Sample) -> Sample {
    let step = u64::from(dst_len);
    let start = u64::from(dst) * u64::from(src_len);
    let end = start + u64::from(src_len);
    let mut sum = [0.0; 4];
    for i in start / step..end.div_ceil(step) {
        let weight = (end.min((i + 1) * step) - start.max(i * step)) as f64;
        for (total, value) in sum.iter_mut().zip(sample(i as u32)) {
            *total += weight * value;
        }
    }
    sum
}

// Average fractional source-pixel areas in two passes. Keep premultiplied
// channels unrounded until the end so transparent RGB cannot bleed into a neighbor.
fn resample(src: &RgbaImage, w: u32, h: u32, (x0, y0, sw, sh): (u32, u32, u32, u32)) -> RgbaImage {
    if (w, h) == (sw, sh) {
        return imageops::crop_imm(src, x0, y0, sw, sh).to_image();
    }
    let pixel = |x, y| premultiply(*src.get_pixel(x0 + x, y0 + y));
    if w == sw {
        return RgbaImage::from_fn(w, h, |x, y| {
            finish(area_sample(sh, h, y, |sy| pixel(x, sy)), f64::from(sh))
        });
    }
    let row_sample = |x, y| area_sample(sw, w, x, |sx| pixel(sx, y));
    if h == sh {
        return RgbaImage::from_fn(w, h, |x, y| finish(row_sample(x, y), f64::from(sw)));
    }

    let stride = w as usize;
    let mut horizontal = Vec::with_capacity(stride * sh as usize);
    for y in 0..sh {
        for x in 0..w {
            horizontal.push(row_sample(x, y));
        }
    }
    let area = f64::from(sw) * f64::from(sh);
    RgbaImage::from_fn(w, h, |x, y| {
        let sum = area_sample(sh, h, y, |sy| horizontal[sy as usize * stride + x as usize]);
        finish(sum, area)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_shrinks_one_axis_and_expands_the_other_without_color_bleed() -> Result<(), Error> {
        let source = RgbaImage::from_fn(4096, 2, |x, y| match (x % 2, y) {
            (0, 0) => Rgba([200, 0, 0, 255]),
            (1, 0) => Rgba([0, 255, 0, 0]),
            (_, _) => Rgba([0, 0, 200, 255]),
        });
        let mut image = Image::single(source, ImageOptions::default(), None);
        image.resize(Some(2), Some(4095))?;
        assert_eq!(image.dimensions(), (2, 4095));
        assert_eq!(image.pick_color(0, 0), Some(Color(Rgba([200, 0, 0, 128]))));
        assert_eq!(image.pick_color(1, 2047), Some(Color(Rgba([67, 0, 133, 191]))));
        assert_eq!(image.pick_color(1, 4094), Some(Color(Rgba([0, 0, 200, 255]))));
        Ok(())
    }

    #[test]
    fn resize_rejects_an_oversized_intermediate_before_mutation() -> Result<(), Error> {
        let mut image = Image::create(2, 4096)?;
        assert!(matches!(
            image.resize(Some(4096), Some(2)),
            Err(Error::LimitExceeded)
        ));
        assert_eq!(image.dimensions(), (2, 4096));
        Ok(())
    }

    #[test]
    fn resize_caps_total_work_across_frames_before_mutation() {
        let source = RgbaImage::new(2, 32);
        let options = ImageOptions {
            max_pixels: 2048,
            ..ImageOptions::default()
        };
        let frames = vec![Frame::new(source); 3];
        let mut image = Image::animated(frames, options, LoopCount::Infinite);
        assert!(matches!(
            image.resize(Some(48), Some(1)),
            Err(Error::LimitExceeded)
        ));
        assert_eq!(image.dimensions(), (2, 32));
        assert!(
            image
                .rest
                .iter()
                .all(|frame| frame.buffer().dimensions() == (2, 32))
        );
    }
}
