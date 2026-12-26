# NOIR

NOIR is a local Rust photo editor for Linux. It opens JPEG, PNG, WebP and supported TIFF images, analyzes color and tone, suggests three looks, and exports JPEG, 16-bit PNG or lossless WebP. The native app and headless CLI share the same CPU renderer. There are no accounts, network calls or automatic uploads.

![The first 18 presets applied to the synthetic test chart](docs/comparison.jpg)

## Install on Linux

Run this from the extracted NOIR archive or the source checkout as your normal user.

```sh
./install.sh
```

Open **NOIR** from the applications menu or select **Open With → NOIR** on a photo. To run it directly, use `~/.local/bin/noir gui`. For the shorter `noir` command, include `~/.local/bin` in your PATH.

Run the same installer again to update. To remove the app, run `./install.sh --uninstall`. Photos, presets and settings stay in place. The launcher and icons use `$XDG_DATA_HOME` (defaults to `~/.local/share`).

### Prebuilt archive

The archive includes a native binary for the build machine's architecture and requires compatible Linux shared libraries. No Rust toolchain or Cargo download is needed. On Arch or EndeavourOS, install any missing runtime dependencies with

```sh
sudo pacman -S --needed gtk3 lcms2 libxkbcommon wayland libx11 libglvnd desktop-file-utils
```

### From source

Install the runtime dependencies above plus build tools and recent stable Rust. On Arch or EndeavourOS, skip rustup and its setup if stable Rust is already installed.

```sh
sudo pacman -S --needed base-devel pkgconf rustup
rustup default stable
./install.sh
```

On Debian or Ubuntu, use stable Rust with `build-essential pkg-config libgtk-3-dev liblcms2-dev libxkbcommon-dev libwayland-dev libx11-dev libgl-dev desktop-file-utils`. Build locally if the archive requires a newer glibc.

The source installer runs a locked release build every time. Cargo downloads missing crates on the first build. Use `./packaging/bundle.sh` to create a local archive under `target/` for compatible machines.

From the checkout use `cargo run --release -- gui` or `./target/release/noir gui "my photo.jpg"`. A working Wayland or X11 session and OpenGL driver are required for the window. CLI commands need the shared libraries but no display.

## Edit a photograph

1. Drag one or more photos anywhere onto the window, or use Open or Folder. Drops append photos or the supported files directly inside dropped folders. An existing path is selected again without duplicating its tile. Open and Folder replace the list. An amber dot marks a photo with edits. Select a thumbnail in the bottom strip to navigate. Hover to see the filename. The checkboxes select photos for batch export.
2. Hover over any built-in look for a Persian guide to the subject, lighting, effect and when to lower the intensity. Click the thumbnail or name to apply it and keep its guide visible in Develop. Search by name or scene, filter by category, star favorites or choose a scene tag. Suggestions use color and light heuristics. The Looks button hides or shows the panel.
3. Adjust intensity and enable Adaptive to see input-specific changes. Auto enhance is separate. Use Enhance all or click individual estimates to apply them as manual corrections.
4. Drag sliders or click numeric values to type. Double-click a slider track to zero it. Manual adjustments offset the active look. Negative grain or skin offsets can cancel a preset's contribution. Drag the picture to pan, scroll to zoom, or use Compare and drag the dividing line. Settings includes clipping and grid overlays.
5. Under Crop and transform, use edge percentages to reframe, then select an aspect ratio. Export settings controls the final frame. Select Export and choose an unused filename. The filename extension selects the encoder. Source files are reopened for export, so keep them available and unchanged.
6. Save edits stores the recipe and export settings as JSON. Restore applies that recipe to the current photo. Copy and Paste transfer edits within the app. Save current look records the resolved color settings as a reusable preset.

On Linux the app uses X11 or XWayland when DISPLAY is set, because the current native Wayland backend does not deliver file drops. For native Wayland use `NOIR_NATIVE_WAYLAND=1 noir gui` and open photos with Open or Folder.

### Portrait and film

In Develop, expand **Portrait and film**. Subject pop and depth blur use soft face regions and fall back to the center of the image. Check off-center subjects and busy backgrounds. Cinematic skin adjusts warm colors, including similarly colored objects. Adaptive HDR balances local shadows and highlights in one exposure. Film adds grain and split tones. Smart sharpen favors edges while limiting sharpening of skin and shadows.

### Instagram Studio

Open the **Instagram Studio** tab next to Develop. The studio uses the photo as edited in Develop, including any crop already made there. For the most room to reframe, leave the Develop crop on Free.

| Frame | Pixels | CLI profile |
|---|---|---|
| Tall post | 1080 × 1440 | instagram-tall |
| Portrait | 1080 × 1350 | instagram-portrait |
| Square | 1080 × 1080 | instagram-square |
| Story | 1080 × 1920 | story |
| Reel cover | 1080 × 1920 | reel-cover |

Auto shifts the frame to include detected faces and fits the entire photo if they are too far apart. The local PICO detector works best with upright frontal faces. Check the preview for misses. Fill centers the crop. Drag the photo or scroll to zoom for manual positioning. Turn off Compare to drag the picture. Fit adds black borders where needed. Each format remembers its own framing.

Instagram compression preview simulates a JPEG quality 78 round trip on the preview only. Actual upload processing varies. Phone preview and safe areas approximate the viewing context and stay out of the saved file. Export saves the selected format. **Export post + story** writes the last selected post format and the Story frame to a folder as separate sRGB files without EXIF. New Studio settings default to lossless 16-bit PNG. Choose JPEG for smaller files. Existing saved Studio settings retain JPEG. The initial post is 3:4. Reel cover has its own frame and uses the single Export button. No files are uploaded.

### Resume work

NOIR autosaves photo paths, edits, output settings, Studio frames, the current selection and batch checkboxes to `$XDG_CONFIG_HOME/noir/project.json` (normally `~/.config/noir/project.json`). The footer shows save status. Launch `noir gui` without paths to resume. Opening files explicitly replaces the active list and recalls edits for known paths. Keep originals at the same paths. The project contains no image pixels, face boxes or undo history. Close the app before removing this file to clear the saved project and per-photo edits.

### Keyboard

| Keys | Action |
|---|---|
| Ctrl+O / E / S | Open / export / save edits |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo |
| Ctrl+C / V | Copy / paste edits |
| Hold Space | Show original with the same crop |
| F / 1 | Fit / full-resolution inspection |
| R / Escape | Toggle crop / leave crop and comparison, stop batch after current file |
| Left / Right | Previous / next file |
| + / - | Zoom |

### Profiles and batches

Maximum Quality keeps cropped dimensions. Archive defaults to 16-bit PNG. Instagram Portrait uses 1080 × 1350 with light output sharpening. Instagram Square and Profile Photo use 1080 × 1080. Profile Photo shows a circular guide. Story uses 1080 × 1920. Custom accepts both dimensions or a long-edge ceiling. Fixed frames may enlarge small sources. Choose center fill or fit with black padding. Export defaults to sRGB with metadata stripped. **Keep EXIF can disclose GPS coordinates and the original embedded thumbnail.**

Check the desired photos in the filmstrip. **Apply edits to selected** replaces their color and detail settings with the active photo’s settings while preserving their own crops. **Copy output settings** copies Develop output settings and the Studio format, keeping each Studio layout. **Export selected** snapshots each checked photo’s own edits. In Studio it uses each photo’s selected Studio format and frame. In Develop it uses each photo’s export settings. An export requested during preview waits for the latest edit. Keep the originals available and unchanged. The output directory is chosen once. The template supports {name} and {n}. Existing paths fail individually. Stop batch takes effect between images. Settings → Contact sheet produces a labeled comparison.

## CLI

```sh
noir list-presets
noir info photo.jpg
noir analyze photo.jpg --scene forest --json
noir apply photo.jpg --preset noir-signature --adaptive --intensity 85 --output result.jpg
noir apply photo.jpg --preset dark-masculine --exposure 0.15 --set contrast=5 --output dark.png
noir auto photo.jpg --output enhanced.webp
noir export photo.jpg --preset american-90s --profile instagram-portrait --crop center --output post.jpg
noir export photo.jpg --session session.json --output edit.jpg
noir batch ./photos --preset outdoor-explorer --adaptive --template '{n}-{name}' --output-dir ./exports
noir contact-sheet photo.jpg --presets all --columns 4 --output comparison.jpg
noir compare photo.jpg --preset noir-signature --output pair.jpg
noir preset export noir-signature --output signature.json
noir preset validate custom.json
noir preset import custom.json
```

Use `--help` on any command. The global `--json` flag includes full histograms for analysis. Use `--format` for batch filenames and `--icc` for an RGB output profile. Batch is non-recursive and reports progress to stderr. Exit codes are 0 for success, 1 for processing errors including partial batches, and 2 for CLI syntax errors.

## Structure and limitations

- [Architecture](docs/ARCHITECTURE.md) covers the single Cargo package and worker lifecycle.
- [Image pipeline](docs/IMAGE_PIPELINE.md) explains color management, slider ranges and preview behavior.
- [Preset guide](docs/PRESETS.md) and [JSON schema guide](docs/PRESET_FORMAT.md) describe all 21 looks and custom files.
- [Tests and benchmarks](docs/TESTING.md) cover reproducible validation and remaining risks.

Use release builds for editing. A large image can require multiple full floating-point buffers. Close other memory-heavy applications for 50 MP files. Full-resolution inspection rerenders the source and depends on the GPU texture limit. Use Fit for faster edits. Image dimensions are limited to 32,000 per axis and 50 MP. RAW, HDR workflows and monitor soft proofing are outside this version. Some TIFF encodings and non-RGB profiles require external conversion. Untagged files are assumed sRGB. Noise, scene and skin estimates can be wrong. Check real skin and shadows at 100% before publishing.

If a window fails to open, check the desktop session and graphics driver. If export fails, check the extension, available space and directory permissions, then use a new name. An invalid installed preset is skipped with a terminal diagnostic. Validate the file with the CLI.
