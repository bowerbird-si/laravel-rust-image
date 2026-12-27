# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.6.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.5

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-image = "0.5"
```

After:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-image = "0.6"
```

If you use only `laravel-rust-image-core`, update it to `"0.6"`. The core crate remains independent of Laravel.

## [0.5.0] - 2026-12-22

Requires `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The docs site's install command names the current version.

### Migration from 0.4

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-image = "0.4"
```

After:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-image = "0.5"
```

If you use only `laravel-rust-image-core`, update it to `"0.5"`. The core crate remains independent of Laravel.

## [0.4.0] - 2026-12-17

Requires `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `laravel-rust` 0.4 (was 0.3).

### Migration from 0.3

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-image = "0.3"
```

After:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-image = "0.4"
```

If you use only `laravel-rust-image-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-11

Requires `laravel-rust` 0.3 (was 0.2).

### Changed

- **Breaking:** requires `laravel-rust` 0.3 (was 0.2).

### Security

- Updated the locked `serde_json` dependency for RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

### Migration from 0.2

Before

```toml
[dependencies]
laravel-rust = { version = "0.2", default-features = false }
laravel-rust-image = "0.2"
```

After

```toml
[dependencies]
laravel-rust = { version = "0.3", default-features = false }
laravel-rust-image = "0.3"
```

The package API and feature flags are unchanged.

## [0.2.0] - 2026-12-07

### Added

- Opt-in still AVIF encoding in both crates, including `Format::Avif`, `image/avif`, `image/x-avif`, `.avif`, and `Image::to_avif`. AVIF decoding remains unavailable and returns `Error::Unsupported`.

### Changed

- **Breaking:** In 0.1.0, AVIF input returned `Error::UnsupportedInput`. It now returns
  `Error::Unsupported(_)` with or without the `avif` feature. Callers handling
  unsupported uploads should match both variants.

### Migration from 0.1.0

Before:

```rust
matches!(error, Error::UnsupportedInput)
```

After:

```rust
matches!(error, Error::UnsupportedInput | Error::Unsupported(_))
```

## [0.1.0] - 2026-12-06

### Added

- `laravel-rust-image-core` decodes JPEG, PNG, GIF, WebP and BMP, and provides raster transforms, GIF animation and encoding without a framework dependency.
- `laravel-rust-image` adds a Laravel for Rust 0.2 service provider, image configuration and typed image HTTP responses.
- PHP conformance fixtures cover Intervention Image 3.11.10 and Intervention Image Laravel 4.1.1.

### Security

- Bound image input, dimensions, frames and resampling work. Validate WebP container bounds and frame dimensions before constructing the decoder.
