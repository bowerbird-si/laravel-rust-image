# Laravel integration

Register ImageServiceProvider in Laravel for Rust to configure a shared ImageManager singleton and return typed image HTTP responses.

## Registering the service provider

Add `ImageServiceProvider` in `Application::configure()`:

```rust
use laravel::Application;
use laravel_rust_image::ImageServiceProvider;

let app = Application::configure()
    .with_providers(|providers| {
        providers.add(ImageServiceProvider);
    })
    .create();
```

On boot, `ImageServiceProvider` populates `ImageConfig` from environment variables (unless your app already set `ImageConfig` in `with_config`) and registers `ImageManager` as an application singleton.

## Configuring via environment vs Rust code

Set environment variables in `.env` or your deployment config:

```dotenv
IMAGE_AUTO_ORIENTATION=true
IMAGE_DECODE_ANIMATION=true
IMAGE_BLENDING_COLOR=#ffffff
IMAGE_STRIP=true
IMAGE_MAX_DIMENSION=4096
IMAGE_MAX_PIXELS=12000000
IMAGE_MAX_FRAMES=120
IMAGE_MAX_INPUT_BYTES=10485760
```

Or override `ImageConfig` explicitly in Rust with `with_config` (which takes precedence over environment loading):

```rust
use laravel::Application;
use laravel_rust_image::{ImageConfig, ImageServiceProvider};

let mut custom = ImageConfig::default();
custom.options.max_dimension = 2048;
custom.options.blending_color = "#102030".parse()?;
custom.options.strip = true;

let app = Application::configure()
    .with_config(move |config, _| {
        config.set(custom.clone());
    })
    .with_providers(|providers| {
        providers.add(ImageServiceProvider);
    })
    .create();
```

> **Note:** Because `ServiceProvider::config` cannot return a `Result`, an invalid environment value such as `IMAGE_BLENDING_COLOR=not-a-color` is recorded and surfaced as an error when `ImageManager` is first resolved. Call `ImageConfig::from_env(&env)?` directly if you want to fail eagerly during startup.

## Resolving `ImageManager`

Inside an application or test, resolve the singleton through `configured_manager` or route handler injection:

```rust
use std::sync::Arc;
use laravel::container::{Container, Inject};
use laravel_rust_image::{ImageManager, configured_manager};

// From an Application:
let manager: Arc<ImageManager> = app.resolve::<ImageManager>().await;

// From a &Container (for example inside another service or provider):
async fn from_container(container: &Container) -> laravel::Result<Arc<ImageManager>> {
    configured_manager(container).await
}

// Or injected directly into an Axum / Laravel route handler:
async fn handle(Inject(manager): Inject<ImageManager>) {
    let _options = manager.options();
}
```

The static helpers `Image::read`, `Image::create` and `Image::manager` always use `ImageOptions::default()` and ignore `ImageConfig`. Use the resolved `ImageManager` whenever you want your app's configured limits and blending color applied.

## Returning HTTP responses

Convert encoded or in-memory images to `laravel::axum::response::Response` with the encoder's verified `Content-Type` header:

- **`into_image_response(encoded: EncodedImage) -> Response`** — zero-copy move of already-encoded bytes with `Content-Type: <encoded.media_type()>`.
- **`image_response(image: &Image, format: Option<Format>, quality: Option<u8>) -> Result<Response, Error>`** — encodes and builds the response in one step. When `format` is `None`, it calls `image.encode_auto(quality)`, preserving `source_format()` or falling back to JPEG for images created with `Image::create`.

## Offloading synchronous work in async handlers

Decoding, resampling and encoding images are CPU-bound and synchronous. In async route handlers, clone the `Arc<ImageManager>` and run the transform inside `tokio::task::spawn_blocking` so Tokio worker threads stay responsive:

```rust
let manager = manager.clone();
let encoded = tokio::task::spawn_blocking(move || -> Result<_, laravel_rust_image::Error> {
    let mut img = manager.read(&upload_bytes)?;
    img.cover(320, 320, laravel_rust_image::Alignment::Center)?;
    img.to_webp(Some(85))
})
.await
.expect("blocking task panicked")?;

let response = laravel_rust_image::into_image_response(encoded);
```
