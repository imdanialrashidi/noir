# Validation

Run from the checkout with stable Rust, rustfmt and Clippy.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
desktop-file-validate packaging/noir.desktop
sh tests/install.sh
```

Generate a fresh 4000 × 3000 chart and run a release comparison with unused paths.

```sh
d=$(mktemp -d)
NOIR_FIXTURE="$d/chart.jpg" cargo test fixture -- --ignored
time target/release/noir apply "$d/chart.jpg" --preset noir-signature --adaptive --output "$d/result.jpg"
time target/release/noir contact-sheet "$d/chart.jpg" --output "$d/sheet.jpg"
time target/release/noir export "$d/chart.jpg" --preset american-90s --profile instagram-portrait --output "$d/post.jpg"
```

Single wall-clock runs on the EndeavourOS development machine with 16 logical CPUs and Rust 1.100.1 took 4.575 s for Signature, 2.860 s for the 19-tile sheet and 3.038 s for the portrait export. These include startup, decoding and encoding. The portrait measured 1080 × 1350. Timing varies with workload and CPU power state.

Automated tests cover transfer functions, hue wrap, skin mask, curve identity, gray exposure, detail, alpha, seeded noise, bounds, auto estimates, pairwise preset separation, profile geometry, EXIF orientation and retention, codec round trips, sessions and overwrite refusal. The GUI worker test exercises thumbnail generation and preview versus export on a small cropped image. The headless integration test uses Persian paths, a broken file, preset import and command-line batch recovery. The ignored fixture writer is run separately.

The native window was smoke-tested with a generated input. The synthetic contact sheet and before/after pair were visually checked at reduced size. Visible tone, palette, contrast and monochrome differences are apparent. No personal photographs were available. Real portrait skin, night noise, wide-gamut display behavior, very large files, disk-full recovery, high-DPI scaling, all dialog interactions and separate X11/Wayland desktop sessions still need manual QA.
