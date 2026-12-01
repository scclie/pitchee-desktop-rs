# android assets

these are the original Pitchee Android drawable icons and logo at revision
`28d5bc57c3461da79d778c4376b5eb223ba5faae`

`android-assets.json` records every original source path, immutable raw URL,
source sha-256, virtual output path and output sha-256
`tests/fixtures/android-assets` holds independently copied original XML bytes and
a source-only hash index frozen before the converter and runtime implementation
the import helper does not generate or update that index

## reproduction

with the pinned Android checkout already available, run this explicitly from the
desktop repository root with a fresh output directory outside the repository

```sh
nix develop path:. --command cargo run --example import_android_assets -- /tmp/opencode/android-reference/Pitchee-Android-28d5bc57c3461da79d778c4376b5eb223ba5faae /tmp/opencode/android-assets-reproduced
diff -r assets/icons /tmp/opencode/android-assets-reproduced/icons
cmp assets/images/pitchee_logo.png /tmp/opencode/android-assets-reproduced/images/pitchee_logo.png
cmp assets/android-assets.json /tmp/opencode/android-assets-reproduced/android-assets.json
```

the helper verifies the full source icon set and all frozen hashes before writing
outputs, performs no download and does not change the supplied checkout
normal tests need neither that checkout nor the helper

## conversion scope

the helper supports only the constructs in these pinned sources
24dp square vectors with 24 or 960 square viewports, opaque `#FF000000` or
`@android:color/white` paths, optional `translateY="960"` groups and
`autoMirrored="true"`
it rejects other attributes, elements, dimensions, fills, entities, doctypes,
comments, processing instructions and malformed XML instead of dropping them
path strings, viewports, translations and paint order are retained without
coordinate rewriting or path simplification
default Android path alpha and nonzero winding are explicit in the SVG
original logo PNG bytes are unchanged

`autoMirrored` is retained as `data-android-auto-mirrored` metadata
SVG does not automatically implement Android layout-direction mirroring
future rtl callers must apply that transform when appropriate

## rendering and verification

`Icon::ALL` provides all 28 identities and static virtual paths
`EmbeddedAssets` returns borrowed embedded bytes for those icons and
`images/pitchee_logo.png`, with deterministic sorted literal-prefix listings
there is no filesystem or network fallback and no runtime XML or JSON parsing

GPUI renders SVG colors into an alpha mask for its `Svg` element
source black and white fills stay opaque so future callers can tint the mask
no `currentColor` dependency or selected theme is baked into the assets
the full-color PNG logo is intended for image rendering, not an SVG mask

tests compare the independent source XML trees, exact paths, dimensions,
translations, default alpha and winding, source identities and all output hashes
GPUI 0.2.2 keeps `SvgRenderer` and `SvgSize` private at its crate root
the headless raster test uses the public `Image::to_image_data` bridge with
`App::svg_renderer`, which calls the actual `render_pixmap` at scale 1
no display or audio is opened and application runtime registration is unchanged

an optional `PITCHEE_ASSET_CONTACT_SHEET` path writes a temporary 336 by 192 PPM
alpha-mask contact sheet in `Icon::ALL` order, seven icons per row
leave this variable unset for normal tests
geometry checks and nonempty rasterization do not establish Android UI parity,
device screenshot equivalence, rtl behavior or final theme tint correctness

## provenance

upstream source and legal identifiers remain in `THIRD_PARTY.md` and the manifest
upstream `LICENSE` and README identify GPL-3.0-only
the original XML files have no per-file legal headers to remove
no separate permissive logo license is asserted
