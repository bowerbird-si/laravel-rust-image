`php-intervention.avif` is a synthetic 12 × 10 image encoded by the pinned
Intervention Image v3 package through its GD driver. The test only uses the
container signature to verify that genuine AVIF input is reported as unsupported.

From the repository root, with the conformance Composer dependencies installed
and the PHP GD AVIF feature enabled:

```sh
php -r 'require "conformance/php/vendor/autoload.php";
Intervention\Image\ImageManager::gd()->create(12, 10)->fill("#3f85c9")
    ->toAvif(90)->save("crates/core/tests/fixtures/php-intervention.avif");'
```
