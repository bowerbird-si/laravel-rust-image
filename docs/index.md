# laravel-rust-image guide

Read, transform and encode JPEG, PNG, GIF, WebP and BMP images in pure Rust, with optional Laravel for Rust container and HTTP response integration.

Use `laravel-rust-image-core` in any Rust program with zero web framework dependencies, or add `laravel-rust-image` to configure a shared `ImageManager` through `ImageServiceProvider` and return typed HTTP responses.

## Start here

- [Getting started](getting-started.md) — install the adapter or core crate, read images explicitly, and register `ImageServiceProvider`.
- [Migrating from PHP](migrating-from-php.md) — map Intervention Image v3 and `intervention/image-laravel` v4 calls to Rust and review codec differences.

## Working with images

- [Transforms and encoding](transforms-and-encoding.md) — resizing, cropping, framing, orientation, pixel filters, watermarks, GIF frames and output codecs.
- [Laravel integration](laravel.md) — `ImageServiceProvider`, `ImageConfig`, environment variables, HTTP responses and offloading async work.
- [Limits and security](limits-and-security.md) — dimension, pixel, frame and byte budgets, SVG rejection, EXIF/ICC metadata handling and local-only inputs.

## Recipes and reference

- [Cookbook](cookbook.md) — compiled, test-backed recipes for thumbnails, watermarks, animated GIFs, filters, upload limits and Laravel handlers.
- [Troubleshooting](troubleshooting.md) — common fixes for `LimitExceeded`, deferred config errors, JPEG alpha blending, GIF animation and rotation direction.

Community package, not affiliated with Laravel.
