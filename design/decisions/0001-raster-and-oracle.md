# 0001. Raster engine and PHP oracles

Use a framework-free RGBA8 raster engine with bounded input and output sizes. The `image` CPU
codecs provide the supported formats and EXIF orientation, and `image-webp` provides numerical
lossy quality control. The framework adapter registers a per-app singleton and supplies HTTP
headers without accepting a user-supplied content type.

Intervention Image Laravel 4.1.1 requires Intervention Image ^4.0. Keep one unmodified
Composer lock for Laravel integration and a second one for the v3 raster contract. Tests use
generated flat colors, checkerboards, a gradient, alpha and a synthetic EXIF record. They check
dimensions and pixel samples but do not require byte-identical compression.

The only accepted binary formats are JPEG, PNG, GIF, WebP and BMP. SVG detection is a hint that
allows a clearer error, not the format authorization mechanism. Limit bytes before decode,
dimensions and total pixels before rasterization and geometry allocation, and cap retained GIF
frames. Some codec internals allocate while reading headers and their scratch-space limits are
best-effort, so these checks do not replace process-level memory or request limits.
