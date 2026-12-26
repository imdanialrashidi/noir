# Preset format v1

A custom preset contains one object. Run `noir preset export noir-signature --output look.json`, change the identifier and name, then validate and import it. The bundled library holds an array of the same objects.

```json
{
  "version": 1,
  "id": "noir-signature",
  "name": "NOIR Signature",
  "category": "Editorial",
  "description": "Charcoal shadows and restrained color",
  "scenes": "portrait street lifestyle",
  "intensity": 100,
  "adaptive_limit": 0.6,
  "settings": {
    "exposure": -0.15,
    "contrast": 15,
    "highlights": -35,
    "shadows": 15,
    "whites": 5,
    "blacks": -10,
    "temperature": 4,
    "tint": 2,
    "vibrance": -8,
    "saturation": -5,
    "texture": 5,
    "clarity": 4,
    "dehaze": 3,
    "grain": 18,
    "vignette": -10,
    "orange_hue": -3,
    "orange_sat": -5,
    "orange_lum": 10,
    "yellow_hue": -15,
    "yellow_sat": -25,
    "yellow_lum": -5,
    "green_hue": -15,
    "green_sat": -30,
    "green_lum": -10,
    "blue_hue": -8,
    "blue_sat": -20,
    "blue_lum": -10,
    "skin": 65,
    "shadow_angle": 210,
    "shadow_color": 10,
    "light_angle": 40,
    "light_color": 9,
    "master_high": -4
  }
}
```

All header fields and settings are required. The unique ID accepts 1–99 ASCII letters, digits or hyphens. Scenes are whitespace-separated tags. Intensity is 0–150. adaptive_limit is the fraction removed from an adjustment when a matching condition is detected, between 0 and 1. Settings are sparse numeric keys. Missing adjustments are zero. Unknown keys and out-of-range values are rejected.

- **Light** — `exposure`, `contrast`, `brightness`, `highlights`, `shadows`, `whites`, `blacks`, `gamma`, `black_point`, `white_point`
- **Portrait and film** — `subject_pop`, `cinematic_skin`, `adaptive_hdr`, `depth_blur`, `smart_sharpen`, `film` (0–100)
- **Color** — `temperature`, `tint`, `saturation`, `vibrance`
- **Tone curve** — `master_low`, `master_mid`, `master_high`, `red_low`, `red_mid`, `red_high`, `green_low`, `green_mid`, `green_high`, `blue_low`, `blue_mid`, `blue_high`
- **Color mixer** — `red_hue`, `red_sat`, `red_lum`, `orange_hue`, `orange_sat`, `orange_lum`, `yellow_hue`, `yellow_sat`, `yellow_lum`, `green_hue`, `green_sat`, `green_lum`, `aqua_hue`, `aqua_sat`, `aqua_lum`, `blue_hue`, `blue_sat`, `blue_lum`, `purple_hue`, `purple_sat`, `purple_lum`, `magenta_hue`, `magenta_sat`, `magenta_lum`
- **Color grading** — `shadow_angle`, `shadow_color`, `shadow_level`, `shadow_balance`, `shadow_blend`, `mid_angle`, `mid_color`, `mid_level`, `mid_balance`, `mid_blend`, `light_angle`, `light_color`, `light_level`, `light_balance`, `light_blend`
- **Detail** — `texture`, `clarity`, `dehaze`, `sharpen`, `masking`
- **Noise reduction** — `luma`, `chroma`, `dark_noise`, `edge`, `detail`
- **Skin protection** — `skin`
- **Film effects** — `grain`, `size`, `roughness`, `vignette`, `feather`, `bloom`, `halation`, `fade`, `mono`

See [slider units](IMAGE_PIPELINE.md). Creative intensity scales the requested settings before bounding. Angles retain their direction and zero intensity removes the whole creative layer. Fixed mode ignores adaptation. Adaptive mode attenuates selected adjustments for dark frames, wide contrast, noise, dominant greens, yellow areas, warm casts and strong highlights. Natural Enhance adds 40% of the automatic estimates in adaptive mode. Manual and Auto Enhance corrections remain separate. The editor lists adjusted preset settings and reasons.
