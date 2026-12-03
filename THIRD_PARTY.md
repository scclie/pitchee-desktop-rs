# third-party notices

## android voice preference onboarding

- single page layout and English copy follow `OnboardingScreen.kt`, `ScreenTitle.kt`,
  `VoicePreference.kt` and `values-en/strings.xml` at Android revision
  `28d5bc57c3461da79d778c4376b5eb223ba5faae`, GPL-3.0-only
- source https://github.com/Project-Pitchee/Pitchee-Android/tree/28d5bc57c3461da79d778c4376b5eb223ba5faae
- `tests/fixtures/android_onboarding.json` retains independently transcribed source
  values, hashes and role mappings without requiring the upstream checkout at test time
- inherited radio geometry and button colors follow AndroidX Compose Material3
  `material3-android` 1.4.0 `RadioButton.kt`, `Button.kt` and their token files
  copyright 2021–2025 the android open source project, Apache-2.0
- source artifact https://dl.google.com/dl/android/maven2/androidx/compose/material3/material3-android/1.4.0/material3-android-1.4.0-sources.jar
- artifact sha-256 `3e3209422a382566a780e2c1410edd866e4474498098fdbcf942c690ade1ddaa`
- license https://www.apache.org/licenses/LICENSE-2.0
- desktop safe content insets and keyboard focus rings replace Android system bars
  and touch feedback, the source string punctuation and capitalization are retained
- preference storage is private local JSON under the retained `pitchee-desktop` XDG
  identity, the native analyzer profile is unchanged
- serde_json is also used at runtime for voice preference storage with its existing pin

## android navigation shell defaults

- primary destination order, resource associations, layout threshold, content cap and
  role overrides follow `PitcheeApp.kt` at Android revision
  `28d5bc57c3461da79d778c4376b5eb223ba5faae`, GPL-3.0-only
- source https://github.com/Project-Pitchee/Pitchee-Android/tree/28d5bc57c3461da79d778c4376b5eb223ba5faae
- inherited navigation geometry and placement follow AndroidX Compose Material3
  `material3-android` 1.4.0 `NavigationBar.kt`, `NavigationRail.kt` and their token files
  copyright 2021–2024 the android open source project, Apache-2.0
- source artifact https://dl.google.com/dl/android/maven2/androidx/compose/material3/material3-android/1.4.0/material3-android-1.4.0-sources.jar
- artifact sha-256 `3e3209422a382566a780e2c1410edd866e4474498098fdbcf942c690ade1ddaa`
- license https://www.apache.org/licenses/LICENSE-2.0
- the adapted logical geometry omits Android system bar insets and uses desktop
  keyboard focus feedback, no Android animation or ripple implementation is copied
- `tests/fixtures/android_shell.json` records exact source hashes and locations

pitchee desktop is licensed GPL-3.0-only (see `LICENSE`).

## gpui

- crate: `gpui` 0.2.2, published on crates.io; Apache-2.0.
- published crate sha-256:
  `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`.
- source: https://github.com/zed-industries/zed.
- copyright zed industries and contributors. upstream license and notices remain
  in the original crate source (cargo's registry cache), including `LICENSE-APACHE`.
- the bootstrap follows this exact crate's `examples/hello_world.rs` and
  `examples/on_window_close_quit.rs`. this release includes linux platform code
  in `src/platform/linux`; it does not use a separate `gpui_platform` crate.
- the crate's `.cargo_vcs_info.json` identifies zed revision
  `69e2130295c2649963eb639fc70b4f2ee8ea1624` with `dirty: true`; the published
  archive and its registry checksum, not a purported clean git revision, are
  the authoritative source pin.
- `Cargo.lock` records exact transitive versions, registry sources and checksums.
  their individual licenses/notices remain in their upstream source packages;
  this document is not a substitute for collecting them when distributing a
  binary or source bundle.

## libc compatibility constraint

`libc` 0.2.186 (MIT OR Apache-2.0), https://github.com/rust-lang/libc, is
explicitly constrained because gpui's transitive `xattr` 0.2.3 still references
linux's removed `ENOATTR` alias. this release retains the alias while meeting
the resolved `rustix` minimum version. the lockfile also captures the compatible
`mio` resolution. recording persistence uses `close` directly to report a file
close error before replacing retained audio

## native development dependencies

the pinned nixpkgs revision in `flake.lock` supplies rust/cargo, pkg-config,
fontconfig/freetype (fonts), libxkbcommon (keyboard), wayland and libxcb (window
systems), the vulkan loader (gpui's blade renderer), and alsa-lib development
headers and runtime libraries for microphone capture
the running nixos system supplies its graphics driver, installed fonts and
existing audio services, the development shell does not change those services

## pitchee core and offline models

- source: https://github.com/Project-Pitchee/Core, version 0.5.0, full revision
  `cbee33f53f9730171d191dc377b4db03cec94071`.
- fixed archive url and unpacked sha-256 are in `nix/core.nix` (no git fetch).
  archive byte sha-256:
  `14e8795331636b91711095a1bd1da80248d74f7c743cf5cb05af9e0f7216d2d9`.
- core and project-trained models: GPL-3.0-only. core's original `LICENSE` is
  installed at `share/pitchee/LICENSE`, its unmodified readme (including upstream
  model attributions and license table) at `share/doc/pitchee-core/README.md`.
- swiftf0 model/algorithm: MIT, copyright (c) 2025 lars nieradzik.
  original full notice is installed as `share/pitchee/models/SWIFT_F0_LICENSE`.
- per core's original readme: silero vad is MIT; speechbrain (ecapa frontend and
  pretrained speaker encoder) is Apache-2.0. their original model bytes remain
  unchanged. `nix/models.sha256` records all six onnx model hashes, independently
  checked against core's bundled `manifest.json`; these are actual weights,
  not git lfs pointer text. no model is downloaded at application runtime.
- `nix/core-shared-tests.patch` adjusts only private vad unit-test build wiring
  for shared-library builds; it changes no inference code or exported abi.
- onnx runtime 1.27.1, MIT, is supplied by the existing pinned nixpkgs input.
  its package source is `microsoft/onnxruntime` tag `v1.27.1`, fixed recursive
  hash `sha256-i2u/JnfbJ/srsZY3ATb2YsBBXEhTGhatsr3+9eHVV3M=`. both headers and
  shared library come from this same derivation. core's readme recommends
  1.24.2; 1.27.1 was validated here by all upstream ctests, real six-model
  initialization, and silent-wav rejection, not successful speech inference.
  this nixpkgs build also links openvino, though core requests cpu sessions.
  the resulting core runtime closure contains no python interpreter.
- redistribution still requires collection of complete onnx runtime and
  transitive native/model notices (including silero and speechbrain). the core
  archive includes swiftf0's notice but not separate full notices for every
  referenced model project. do not treat this provenance summary as a complete
  distribution license bundle; retain original licenses in all source packages.

## rust ffi and test dependencies

- `libloading` 0.8.9, ISC, https://github.com/nagisa/rust_libloading.
  registry sha-256:
  `d7c4b02199fee7c5d21a5ae7d8cfa79a6ef5bb2fc834d6e9058e89c825efdc55`.
- `serde_json` 1.0.154, MIT OR Apache-2.0, is an exact-pinned test-only direct
  dependency for inspecting actual core json when an explicit speech wav exists.
  `Cargo.lock` retains its registry checksum and all transitive pins/notices.

## local wav persistence

- `hound` 3.5.1, Apache-2.0, https://github.com/ruuda/hound, writes IEEE Float32
  wav files without changing native sample rates or channel counts
- `tempfile` 3.27.0, MIT OR Apache-2.0, https://github.com/Stebalien/tempfile,
  provides uniquely created private scratch files and cleanup on failed saves
  this version was already present transitively and is now an exact-pinned direct
  dependency. `Cargo.lock` retains both crates' registry checksums, and upstream
  license files remain in their crate sources

## microphone capture

- `cpal` 0.16.0, Apache-2.0, https://github.com/RustAudio/cpal, opens the
  default input device at its native rate and channel count through alsa on linux
- published crate sha-256:
  `cbd307f43cc2a697e2d1f8bc7a1d824b5269e052209e28883e5bc04d095aaa3f`
- `Cargo.lock` records transitive pins and checksums, upstream license files
  remain in the original crate sources
- microphone access starts only through an explicit `Capture::start` call
  the window does not call the capture backend yet

no telemetry, remote inference, or medical assessment ui is implemented

## pitchee android design tokens

- source: https://github.com/Project-Pitchee/Pitchee-Android at full revision
  `28d5bc57c3461da79d778c4376b5eb223ba5faae`
- license: GPL-3.0-only per upstream README, GNU General Public License,
  Version 3 in upstream `LICENSE`
  https://github.com/Project-Pitchee/Pitchee-Android/blob/28d5bc57c3461da79d778c4376b5eb223ba5faae/LICENSE
  original legal notices remain in the upstream source and license
- `src/design` ports literal palette seeds, PitcheeColorTokens, typography,
  shape radii and shell/title/piano dimensions from `PitcheeThemes.kt`,
  `PitcheeTheme.kt`, `PitcheeApp.kt`, `ScreenTitle.kt` and `PianoKeysScreen.kt`
- `tests/fixtures/android_design_tokens.json` records the full pinned URLs,
  per-file SHA-256 and independently source-extracted values
  tests use this self-contained fixture without depending on ignored docs
- `themeColorScheme` derived roles are now finite tables in `src/design/theme_tables.rs`
  active theme application and rendering remain outside this port

## android derived theme oracle

- the same GPL-3.0-only Android source pin above supplies unchanged base schemes,
  tokens, palette seeds, `themeColorScheme` and `contrastingContent` expressions
  `tools/android-theme/source.sha256` verifies the two Kotlin files and version catalog
  the extracted ranges have no file-header copyright or license notices to remove
  original upstream legal notices and `LICENSE` remain applicable
- `tests/fixtures/android_theme_roles.csv` is the independently generated output of
  these expressions calling published Android Compose bytecode on a host JVM
  its sha-256 is `41f938ef10518e0eced30837783797f73e7021dc23e46ab365770d82b5338082`
- Compose BOM `2026.09.00` selects Android ui-graphics, ui-util and runtime `1.12.1`
  and Android Material3 `1.4.0`, AndroidX collection-jvm `1.4.2` supports this call path
  AndroidX is Apache-2.0, copyright the Android Open Source Project
  source and original notices: https://android.googlesource.com/platform/frameworks/support/
  license: https://www.apache.org/licenses/LICENSE-2.0
- the opt-in oracle downloads Kotlin compiler/support `2.2.10`, kotlin-reflect `1.6.10`,
  kotlinx-coroutines-core-jvm `1.8.0` and JetBrains annotations `13.0`
  these JetBrains projects are Apache-2.0, their original notices remain in the
  upstream artifacts at https://repo.maven.apache.org/maven2/org/jetbrains/
- `tools/android-theme` retains exact artifact URLs, hashes and source extraction
  no jars, AARs, compiler binaries or generated oracle build artifacts are checked in
  these oracle artifacts are neither Cargo dependencies nor application runtime code
  this provenance summary is not a binary redistribution notice bundle
- the output covers BOM-selected published expressions, not a fully resolved Android
  APK, device instrumentation or screenshot comparison

## pitchee android icons and logo

- source: https://github.com/Project-Pitchee/Pitchee-Android at full revision
  `28d5bc57c3461da79d778c4376b5eb223ba5faae`
- `assets/icons` converts all 28 original `app/src/main/res/drawable/ic_*.xml`
  vectors without changing path strings, viewports, paint order or translations
  `assets/images/pitchee_logo.png` retains the original drawable-nodpi PNG bytes
- `assets/android-assets.json` records complete immutable source URLs and source
  and converted-output sha-256 identities
  `tests/fixtures/android-assets` retains independently copied source XML and hashes
- license: GPL-3.0-only per upstream README and GNU General Public License,
  Version 3 in the original upstream `LICENSE`
  https://github.com/Project-Pitchee/Pitchee-Android/blob/28d5bc57c3461da79d778c4376b5eb223ba5faae/LICENSE
  original legal notices remain applicable and the original XML files have no
  file-header notices to remove
  no separate permissive license for the logo or source graphics is asserted
- the opt-in importer uses exact test-only `roxmltree` 0.20.0 (MIT OR Apache-2.0)
  and `sha2` 0.10.9 (MIT OR Apache-2.0), already resolved in `Cargo.lock`
  upstream sources: https://github.com/RazrFalcon/roxmltree and
  https://github.com/RustCrypto/hashes
  crate license files and registry checksums remain in their original sources
