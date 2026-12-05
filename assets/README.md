# android assets

the icons and logo come from [Pitchee-Android at revision 28d5bc57c3461da79d778c4376b5eb223ba5faae](https://github.com/Project-Pitchee/Pitchee-Android/tree/28d5bc57c3461da79d778c4376b5eb223ba5faae)

`assets/icons` contains 28 SVGs converted from the Android vectors with the same geometry
`assets/images/pitchee_logo.png` is the original PNG, unchanged
`assets/images/author_lvy_zhan.jpg` and `author_ryo_feng.jpg` are the original Android author portraits, unchanged
`assets/port-assets.json` separately records scclie's authorized public GitHub avatar and its hash, with no permissive license asserted
`assets/android-assets.json` records the source paths, pinned URLs and file identities
`assets/knowledge` contains the ten original English Voice Library articles, unchanged from the same revision

## importing

from the desktop repository root, use the pinned Android checkout and a fresh output directory outside this repository

```sh
nix develop path:. --command cargo run --example import_android_assets -- /path/to/Android /path/to/output
```

the importer checks the pinned sources before writing the icons, logo, portraits and manifest to the output directory

SVGs retain Android's mirroring metadata, but right-to-left layouts must apply mirroring themselves

see [third-party notices](../THIRD_PARTY.md) for attribution and GPL-3.0-only licensing, including the logo
