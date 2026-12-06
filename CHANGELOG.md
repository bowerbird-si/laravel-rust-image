# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.1.0] - 2026-12-06

### Added

- `laravel-rust-image-core` decodes JPEG, PNG, GIF, WebP and BMP, and provides raster transforms, GIF animation and encoding without a framework dependency.
- `laravel-rust-image` adds a Laravel for Rust 0.2 service provider, image configuration and typed image HTTP responses.
- PHP conformance fixtures cover Intervention Image 3.11.10 and Intervention Image Laravel 4.1.1.

### Security

- Bound image input, dimensions, frames and resampling work. Validate WebP container bounds and frame dimensions before constructing the decoder.
