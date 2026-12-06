# Migrating from PHP

Map Intervention Image v3 operations to their typed Rust counterparts, and use the Laravel adapter when you need app-wide configuration or an HTTP response.

| PHP | Rust |
| --- | --- |
| `Image::read($input)` or v4 `Image::decodeBinary($bytes)` | `Image::read(&bytes)` or an explicit manager input method |
| `Image::create($w, $h)` or v4 `Image::createImage($w, $h)` | `Image::create(w, h)?` |
| `app('intervention.image')` | Resolve or inject the registered `ImageManager` |
| `resize`, `resizeDown`, `scale`, `scaleDown` | `resize`, `resize_down`, `scale`, `scale_down`; use `None` for an unspecified axis |
| `cover`, `coverDown`, `crop`, `pad`, `contain` | Same operations with explicit `Alignment` and `Color` where applicable |
| `flip`, `flop`, `rotate`, `orient` | Same names; positive rotation is counterclockwise |
| `greyscale`, `invert`, `brightness`, `contrast`, `colorize`, `blur` | Same names |
| `fill`, `fill($color, $x, $y)`, `place` | `fill`, `fill_region`, `place` |
| `encode()`, `toPng()`, `toJpeg()`, `toWebp()`, `toGif()`, `toBmp()` | `encode_auto(None)`, `to_png()`, `to_jpeg(None)`, `to_webp(None)`, `to_gif()`, `to_bmp()` |
| `(string) $encoded`, `$encoded->mediaType()`, `$encoded->toDataUri()` | `encoded.to_bytes()`, `encoded.media_type()`, `encoded.to_data_uri()` |
| `Response::image($image)` | `image_response(&image, None, None)?` |
| `vendor:publish` and legacy `config/image.php` | Use a typed `ImageConfig`, not copied PHP config files |

Rust keeps the raster as RGBA8 and uses typed formats and one Rust driver rather than loading GD,
Imagick or Vips. PHP colors outside RGB hex, RGBA hex and `transparent` do not parse as Rust
`Color`. SVG, JPEG 2000, AVIF, TIFF and HEIC are not supported. GIF animations are supported, but
APNG and animated WebP are not retained. The API does not expose PHP native handles, custom
encoders/decoders, or PHP's modifier and analyzer interfaces.

Encoded bytes and file sizes differ. JPEG and WebP accept numeric quality and use different
compressors. WebP quality 100 is lossless. GIF palettes and transparent RGB values may differ.
Oblique rotation uses nearest-neighbor sampling on the full geometric bounding box, which may be larger than GD’s canvas. Partial-opacity placement uses alpha
compositing and can differ on transparent pixels. Blur is capped at 32 passes.

EXIF orientation is applied at most once. EXIF, XMP and resolution metadata are not emitted.
ICC profiles can be passed through in JPEG, PNG and WebP unless stripping is enabled. No PHP
animation builder, advanced drawing, font rendering or colorspace conversion is provided in
this port. The [coverage matrix](https://github.com/bowerbird-si/laravel-rust-image/blob/main/parity.toml)
lists the tested and planned behavior.
