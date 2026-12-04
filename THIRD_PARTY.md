# third-party notices

this project is licensed GPL-3.0-only, see [LICENSE](LICENSE)

## Pitchee sources

the design, copy, icons and logo come from [Pitchee-Android at revision 28d5bc57c3461da79d778c4376b5eb223ba5faae](https://github.com/Project-Pitchee/Pitchee-Android/tree/28d5bc57c3461da79d778c4376b5eb223ba5faae), licensed GPL-3.0-only under its [original license](https://github.com/Project-Pitchee/Pitchee-Android/blob/28d5bc57c3461da79d778c4376b5eb223ba5faae/LICENSE)
original notices remain applicable, including the unchanged author portraits, with no separate permissive license asserted for the graphics or logo

the native engine and project-trained models come from [Pitchee Core 0.5.0 at revision cbee33f53f9730171d191dc377b4db03cec94071](https://github.com/Project-Pitchee/Core/tree/cbee33f53f9730171d191dc377b4db03cec94071), licensed GPL-3.0-only under its [original license](https://github.com/Project-Pitchee/Core/blob/cbee33f53f9730171d191dc377b4db03cec94071/LICENSE)
Core's license is installed at `share/pitchee/LICENSE`, and its original README with model attributions at `share/doc/pitchee-core/README.md`

## interface libraries

AndroidX Compose and Material3 supply adapted interface geometry and theme calculations
copyright 2021–2025 The Android Open Source Project, licensed [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0)
the [AndroidX source and notices](https://android.googlesource.com/platform/frameworks/support/) include the [Material3 1.4.0 sources](https://dl.google.com/dl/android/maven2/androidx/compose/material3/material3-android/1.4.0/material3-android-1.4.0-sources.jar)

GPUI 0.2.2 is copyright Zed Industries and contributors, licensed [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0)
the [published crate](https://crates.io/crates/gpui/0.2.2) is the source pin, with original notices in its `LICENSE-APACHE`; upstream development is in [Zed](https://github.com/zed-industries/zed)

the optional theme tooling uses JetBrains Kotlin, kotlinx.coroutines and annotations, licensed [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), with original notices in the [upstream artifacts](https://repo.maven.apache.org/maven2/org/jetbrains/)

## models and inference

Core's upstream README attributes these model families

| component | license and credit |
| --- | --- |
| SwiftF0 | [MIT](https://opensource.org/license/mit), copyright (c) 2025 Lars Nieradzik |
| Silero VAD | [MIT](https://opensource.org/license/mit) |
| SpeechBrain ECAPA frontend and pretrained speaker encoder | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.27.1 | [MIT](https://opensource.org/license/mit), copyright Microsoft Corporation |

the original SwiftF0 notice is installed at `share/pitchee/models/SWIFT_F0_LICENSE`

## other direct Rust dependencies

versions are recorded in `Cargo.lock`, with original licenses and notices in each source package

| dependency | license |
| --- | --- |
| [libc](https://github.com/rust-lang/libc) | MIT OR Apache-2.0 |
| [libloading](https://github.com/nagisa/rust_libloading) | ISC |
| [serde_json](https://github.com/serde-rs/json) | MIT OR Apache-2.0 |
| [hound](https://github.com/ruuda/hound) | Apache-2.0 |
| [tempfile](https://github.com/Stebalien/tempfile) | MIT OR Apache-2.0 |
| [cpal](https://github.com/RustAudio/cpal) | Apache-2.0 |
| [unicode-segmentation](https://github.com/unicode-rs/unicode-segmentation) | MIT OR Apache-2.0 |
| [roxmltree](https://github.com/RazrFalcon/roxmltree), development only | MIT OR Apache-2.0 |
| [sha2](https://github.com/RustCrypto/hashes), development only | MIT OR Apache-2.0 |

license texts: [MIT](https://opensource.org/license/mit), [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), [ISC](https://opensource.org/license/isc)

## redistribution

this is an attribution summary, not a complete bundled notice set or transitive license inventory
binary distributors must collect the required licenses, copyright notices and corresponding source, including those for native dependencies, ONNX Runtime and the models
Core includes SwiftF0's notice but not separate full notices for every referenced model project, including Silero and SpeechBrain
