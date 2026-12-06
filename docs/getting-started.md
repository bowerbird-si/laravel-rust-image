# Getting started

Use the default manager to process a raster image, or register the service provider to share one configured manager across your Laravel application.

The package is pre-release. Add it from Git while evaluating it.

```toml
[dependencies]
laravel-rust-image = { git = "https://github.com/bowerbird-si/laravel-rust-image" }
```

## Generate a thumbnail

```rust
use laravel_rust_image::{Alignment, Image, into_image_response};

let manager = Image::manager();
let mut thumbnail = manager.read_path("source.png")?;
thumbnail.cover(160, 160, Alignment::Center)?;
let response = into_image_response(thumbnail.to_webp(Some(90))?);
```

Use `read(&bytes)`, `read_path`, `read_stream`, `read_base64` or `read_data_uri` to choose an input
explicitly. A path is always local and no method fetches a URL. JPEG, PNG, GIF, WebP and BMP are
supported by the core crate without Laravel.

## Configure the app

```rust
use laravel::Application;
use laravel_rust_image::ImageServiceProvider;

let _app = Application::configure().with_providers(|providers| {
    providers.add(ImageServiceProvider);
});
```

Resolve `ImageManager` through the container or inject it into a handler with
`laravel::container::Inject<ImageManager>`. The helper `configured_manager(&container).await` uses that
same singleton. The static `Image::read`, `Image::create` and `Image::manager` use defaults and do not
depend on an application. To override the environment-backed section, set your own `ImageConfig` in
the app's `with_config` hook.

| Environment variable | Default | Purpose |
| --- | --- | --- |
| `IMAGE_AUTO_ORIENTATION` | `true` | Apply EXIF orientation on read. |
| `IMAGE_DECODE_ANIMATION` | `true` | Retain GIF frames, or decode only the first frame if false. |
| `IMAGE_BLENDING_COLOR` | `ffffff` | RGB background for JPEG transparency. |
| `IMAGE_STRIP` | `false` | Also strip ICC profiles where supported. EXIF is never emitted. |
| `IMAGE_MAX_DIMENSION` | `8192` | Max width or height. |
| `IMAGE_MAX_PIXELS` | `24000000` | Total pixel budget across frames. |
| `IMAGE_MAX_FRAMES` | `512` | Maximum GIF frame count. |
| `IMAGE_MAX_INPUT_BYTES` | `33554432` | Maximum encoded input size in bytes. |

Use the binary MIME type returned by the encoder, not the name of the uploaded file. If you have not
encoded the image yet, use `image_response(&image, None, None)` to use the original format or JPEG
when the image has no source. PNG, JPEG, BMP and WebP outputs use the first frame of an animation.

Raster work is synchronous. In an async handler, hand off substantial image work to a blocking
pool or a job, and choose limits appropriate for the app's workload.
