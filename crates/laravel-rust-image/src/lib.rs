//! Laravel for Rust integration for Intervention's image manager and image HTTP responses.
//!
//! ```
//! use laravel_rust_image::{Image, into_image_response};
//! let response = into_image_response(Image::create(32, 24)?.to_png()?);
//! assert_eq!(response.headers()["content-type"], "image/png");
//! # Ok::<(), laravel_rust_image::Error>(())
//! ```

use std::sync::Arc;

use laravel::axum::http::header::{CONTENT_TYPE, HeaderValue};
use laravel::axum::response::{IntoResponse, Response};
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

pub use laravel_rust_image_core::{
    Alignment, Color, EncodedImage, Error, Format, Image, ImageManager, ImageOptions, Orientation, is_svg,
};

/// Typed Laravel config, corresponding to PHP's `config/intervention-image.php`.
///
/// Example: `let mut config = ImageConfig::default(); config.options.auto_orientation = false;`.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct ImageConfig {
    /// PHP's `options` configuration, e.g. `config.options.strip = true`.
    pub options: ImageOptions,
}

impl ImageConfig {
    /// Loads environment overrides for PHP's image config. The driver is always the Rust codec set.
    /// Example: `let config = ImageConfig::from_env(env)?;`.
    pub fn from_env(env: &Env) -> Result<Self, Error> {
        let mut config = Self::default();
        let options = &mut config.options;
        if let Some(value) = env.get("IMAGE_AUTO_ORIENTATION") {
            options.auto_orientation = value;
        }
        if let Some(value) = env.get("IMAGE_DECODE_ANIMATION") {
            options.decode_animation = value;
        }
        if let Some(value) = env.get("IMAGE_STRIP") {
            options.strip = value;
        }
        if let Some(value) = env.get("IMAGE_MAX_DIMENSION") {
            options.max_dimension = value;
        }
        if let Some(value) = env.get("IMAGE_MAX_PIXELS") {
            options.max_pixels = value;
        }
        if let Some(value) = env.get("IMAGE_MAX_FRAMES") {
            options.max_frames = value;
        }
        if let Some(value) = env.get("IMAGE_MAX_INPUT_BYTES") {
            options.max_input_bytes = value;
        }
        if let Some(color) = env.get::<String>("IMAGE_BLENDING_COLOR") {
            options.blending_color = color.parse()?;
        }
        Ok(config)
    }

    /// Identifies the fixed codec engine, corresponding to PHP's `intervention-image.driver`.
    /// Example: `assert_eq!(ImageConfig::default().driver(), "rust")`.
    pub const fn driver(&self) -> &'static str {
        "rust"
    }

    /// Builds the manager analogous to PHP's `app(ImageManager::class)`.
    /// Example: `let manager = ImageConfig::default().manager();`.
    pub fn manager(&self) -> ImageManager {
        ImageManager::new(self.options.clone())
    }
}

/// Registers the typed config and singleton manager, like PHP's Laravel `ServiceProvider`.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_image::ImageServiceProvider;
/// let _builder = Application::configure().with_providers(|providers| {
///     providers.add(ImageServiceProvider);
/// });
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageServiceProvider;

impl ServiceProvider for ImageServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        if config.get::<ImageConfig>().is_none() {
            // Config hooks cannot return errors. Defer invalid config to service resolution.
            match ImageConfig::from_env(env) {
                Ok(section) => {
                    config.set(section);
                }
                Err(error) => {
                    config.set(InvalidImageConfig(error.to_string()));
                }
            }
        }
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.singleton(|app: Container| async move {
            if let Some(config) = app.config().get::<ImageConfig>() {
                return Ok(config.manager());
            }
            match app.config().get::<InvalidImageConfig>() {
                Some(InvalidImageConfig(message)) => Err(laravel::Error::msg(message.clone())),
                None => Ok(ImageManager::default()),
            }
        });
    }
}

#[derive(Clone)]
struct InvalidImageConfig(String);

/// Resolves the configured singleton, like PHP's `app('intervention.image')`.
/// Example: `let manager = configured_manager(&container).await?;`.
pub async fn configured_manager(container: &Container) -> laravel::Result<Arc<ImageManager>> {
    container.resolve::<ImageManager>().await
}

/// Creates an HTTP response from encoded bytes, like PHP's `Response::image`.
/// Example: `into_image_response(image.to_png()?)`.
pub fn into_image_response(encoded: EncodedImage) -> Response {
    let content_type = HeaderValue::from_static(encoded.media_type());
    let mut response = encoded.into_bytes().into_response();
    response.headers_mut().insert(CONTENT_TYPE, content_type);
    response
}

/// Encodes and returns an HTTP response, like PHP's `ImageResponseFactory::make`.
///
/// Passing `None` preserves the input format or uses JPEG for a generated canvas.
/// Example: `image_response(&image, Some(Format::Webp), Some(90))?`.
pub fn image_response(image: &Image, format: Option<Format>, quality: Option<u8>) -> Result<Response, Error> {
    let encoded = match format {
        Some(format) => image.encode(format, quality)?,
        None => image.encode_auto(quality)?,
    };
    Ok(into_image_response(encoded))
}
