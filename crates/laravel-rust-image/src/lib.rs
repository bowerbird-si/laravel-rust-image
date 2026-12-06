//! Rust port of intervention/image-laravel: rust port of intervention/image-laravel: image manipulation, resizing, encoding and Laravel integration. Community package, not affiliated with Laravel.
//!
//! Upstream: <https://github.com/Intervention/image-laravel>
//!
//! ```
//! assert_eq!(laravel_rust_image::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_image::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
