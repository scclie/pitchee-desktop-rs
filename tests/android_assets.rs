use gpui::{Application, AssetSource, Image, ImageFormat};
use pitchee_desktop_rs::assets::{
    AUTHOR_LVY_PATH, AUTHOR_RYO_PATH, AUTHOR_SCCLIE_PATH, EmbeddedAssets, Icon, LOGO_PATH,
};
use roxmltree::{Document, Node};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::BTreeSet};

const ANDROID: &str = "http://schemas.android.com/apk/res/android";
const PIN: &str = "28d5bc57c3461da79d778c4376b5eb223ba5faae";

#[path = "../tools/android-assets/vector.rs"]
mod vector;

#[test]
fn converter_rejects_constructs_outside_the_pinned_grammar() {
    let source = include_str!("fixtures/android-assets/ic_check.xml");
    assert!(vector::convert(source).is_ok());
    for bad in [
        source.replace("translateY=\"960\"", "rotation=\"90\""),
        source.replace("<path", "<clip-path"),
        source.replace("#FF000000", "@color/theme"),
        source.replace("#FF000000", "#80000000"),
        source.replace("<path", "<path android:fillAlpha=\"0.5\""),
        source.replace("<path", "<path android:fillType=\"evenOdd\""),
        source.replace("<path", "<path android:strokeWidth=\"1\""),
        source.replace("<path", "<path other=\"ignored\""),
        source.replace(
            "<path",
            "<path xmlns:x=\"urn:other\" x:fillColor=\"ignored\"",
        ),
        source.replace("m382", "&amp;382"),
        source.replace("m382", "@external"),
        source.replace("</vector>", "text</vector>"),
        source.replace("</vector>", "<!-- ignored --> </vector>"),
        source.replace("</vector>", "<?process data?> </vector>"),
        source.replace("</vector>", ""),
        "<!DOCTYPE vector [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><vector>&x;</vector>".into(),
    ] {
        assert!(vector::convert(&bad).is_err(), "accepted {bad}");
    }
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn a<'a>(node: Node<'a, 'a>, name: &str) -> &'a str {
    node.attribute((ANDROID, name)).unwrap()
}

fn compare(source: Node<'_, '_>, svg: Node<'_, '_>) {
    let expected = match source.tag_name().name() {
        "vector" => "svg",
        "group" => "g",
        "path" => "path",
        other => panic!("unexpected source element {other}"),
    };
    assert_eq!(svg.tag_name().name(), expected);
    assert_eq!(
        svg.tag_name().namespace(),
        Some("http://www.w3.org/2000/svg")
    );
    let attribute_count = match expected {
        "svg" => 3 + usize::from(source.attribute((ANDROID, "autoMirrored")).is_some()),
        "g" => 1,
        "path" => 4,
        _ => unreachable!(),
    };
    assert_eq!(svg.attributes().len(), attribute_count);
    match expected {
        "svg" => {
            assert_eq!(
                svg.attribute("width").unwrap(),
                a(source, "width").trim_end_matches("dp")
            );
            assert_eq!(
                svg.attribute("height").unwrap(),
                a(source, "height").trim_end_matches("dp")
            );
            assert_eq!(
                svg.attribute("viewBox").unwrap(),
                format!(
                    "0 0 {} {}",
                    a(source, "viewportWidth"),
                    a(source, "viewportHeight")
                )
            );
            assert_eq!(
                svg.attribute("data-android-auto-mirrored"),
                source.attribute((ANDROID, "autoMirrored"))
            );
        }
        "g" => assert_eq!(
            svg.attribute("transform").unwrap(),
            format!("translate(0 {})", a(source, "translateY"))
        ),
        "path" => {
            assert_eq!(svg.attribute("d").unwrap(), a(source, "pathData"));
            let fill = match a(source, "fillColor") {
                "#FF000000" => "#000000",
                "@android:color/white" => "#ffffff",
                other => panic!("unexpected source fill {other}"),
            };
            assert_eq!(svg.attribute("fill"), Some(fill));
            assert_eq!(svg.attribute("fill-opacity"), Some("1"));
            assert_eq!(svg.attribute("fill-rule"), Some("nonzero"));
        }
        _ => unreachable!(),
    }
    let sources: Vec<_> = source.children().filter(Node::is_element).collect();
    let outputs: Vec<_> = svg.children().filter(Node::is_element).collect();
    assert_eq!(sources.len(), outputs.len());
    for (source, output) in sources.into_iter().zip(outputs) {
        compare(source, output);
    }
}

#[test]
fn pinned_sources_registry_manifest_and_embedded_bytes_match() {
    let index: Value =
        serde_json::from_str(include_str!("fixtures/android-assets/source-index.json")).unwrap();
    let manifest: Value =
        serde_json::from_slice(include_bytes!("../assets/android-assets.json")).unwrap();
    assert_eq!(index["revision"], PIN);
    assert_eq!(manifest["revision"], PIN);
    let files = manifest["files"].as_array().unwrap();
    let originals = index["files"].as_array().unwrap();
    assert_eq!(originals.len(), 31);
    assert_eq!(files.len(), originals.len());
    assert_eq!(Icon::ALL.len(), 28);
    let paths: BTreeSet<_> = Icon::ALL.iter().map(|icon| icon.path()).collect();
    assert_eq!(paths.len(), 28);
    let assets = EmbeddedAssets;
    for (entry, original) in files.iter().zip(originals) {
        assert_eq!(entry["source"], original["source"]);
        assert_eq!(entry["url"], original["url"]);
        assert_eq!(entry["source_sha256"], original["sha256"]);
        let output = entry["output"].as_str().unwrap();
        let bytes = assets.load(output).unwrap().unwrap();
        assert!(matches!(bytes, Cow::Borrowed(_)));
        assert_eq!(hash(&bytes), entry["output_sha256"].as_str().unwrap());
        let source = original["source"].as_str().unwrap();
        if source.ends_with(".xml") {
            let name = source.rsplit('/').next().unwrap();
            let xml = std::fs::read_to_string(format!(
                "{}/tests/fixtures/android-assets/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            assert_eq!(hash(xml.as_bytes()), original["sha256"].as_str().unwrap());
            assert_eq!(output, format!("icons/{}", name.replace(".xml", ".svg")));
            assert!(paths.contains(output));
            let svg = std::str::from_utf8(&bytes).unwrap();
            compare(
                Document::parse(&xml).unwrap().root_element(),
                Document::parse(svg).unwrap().root_element(),
            );
        } else {
            assert_eq!(hash(&bytes), original["sha256"].as_str().unwrap());
            if output == LOGO_PATH {
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            } else {
                assert!([AUTHOR_LVY_PATH, AUTHOR_RYO_PATH].contains(&output));
                assert!(bytes.starts_with(b"\xff\xd8\xff"));
            }
        }
    }
}

#[test]
fn listings_are_sorted_literal_prefixes_without_fallback_reads() {
    let assets = EmbeddedAssets;
    let mut expected: Vec<_> = Icon::ALL.iter().map(|icon| icon.path()).collect();
    expected.extend([
        LOGO_PATH,
        AUTHOR_LVY_PATH,
        AUTHOR_RYO_PATH,
        AUTHOR_SCCLIE_PATH,
    ]);
    expected.sort();
    for prefix in ["", "icons/", "icons/ic_rewind", "images/", LOGO_PATH] {
        let listed = assets.list(prefix).unwrap();
        let actual: Vec<&str> = listed.iter().map(|path| path.as_ref()).collect();
        assert_eq!(
            actual,
            expected
                .iter()
                .copied()
                .filter(|path| path.starts_with(prefix))
                .collect::<Vec<_>>()
        );
        assert_eq!(listed, assets.list(prefix).unwrap());
    }
    for path in [
        "unknown",
        "/icons/ic_play.svg",
        "../images/pitchee_logo.png",
        "icons/../images/pitchee_logo.png",
        "icons//ic_play.svg",
        "icons/./ic_play.svg",
        "icons\\ic_play.svg",
        "assets/images/pitchee_logo.png",
        "icons/ic_play.svg\0",
    ] {
        assert!(assets.load(path).unwrap().is_none(), "{path}");
        assert!(assets.list(path).unwrap().is_empty(), "{path}");
    }
}

#[test]
fn every_icon_rasterizes_headlessly_with_actual_gpui() {
    assert_eq!(Icon::ALL.len(), 28);
    Application::headless().run(|cx| {
        let assets = EmbeddedAssets;
        let renderer = cx.svg_renderer();
        let port: Value = serde_json::from_str(include_str!("fixtures/port_about.json")).unwrap();
        let provenance: Value =
            serde_json::from_str(include_str!("../assets/port-assets.json")).unwrap();
        let bytes = assets.load(AUTHOR_SCCLIE_PATH).unwrap().unwrap();
        assert_eq!(hash(&bytes), port["sha256"]);
        assert_eq!(hash(&bytes), provenance["files"][0]["sha256"]);
        assert_eq!(provenance["files"][0]["output"], port["image"]);
        assert_eq!(provenance["files"][0]["profile_url"], port["profile"]);
        assert_eq!(provenance["files"][0]["retrieved"], port["retrieved"]);
        let image = Image::from_bytes(ImageFormat::Png, bytes.to_vec())
            .to_image_data(renderer.clone())
            .unwrap();
        assert_eq!((image.size(0).width.0, image.size(0).height.0), (320, 320));
        assert!(!image.as_bytes(0).unwrap().is_empty());
        let fixture: Value =
            serde_json::from_str(include_str!("fixtures/android_about.json")).unwrap();
        for author in fixture["authors"].as_array().unwrap() {
            let bytes = assets.load(author[2].as_str().unwrap()).unwrap().unwrap();
            assert_eq!(hash(&bytes), author[3].as_str().unwrap());
            let image = Image::from_bytes(ImageFormat::Jpeg, bytes.to_vec())
                .to_image_data(renderer.clone())
                .unwrap();
            assert!(image.size(0).width.0 > 52 && image.size(0).height.0 > 52);
            assert!(
                image
                    .as_bytes(0)
                    .unwrap()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == 255)
            );
        }
        let mut sheet = vec![255u8; 7 * 48 * 4 * 48 * 3];
        for (index, icon) in Icon::ALL.iter().enumerate() {
            let bytes = assets.load(icon.path()).unwrap().unwrap();
            // gpui keeps SvgSize private, this public bridge calls render_pixmap at scale 1
            let image = Image::from_bytes(ImageFormat::Svg, bytes.to_vec())
                .to_image_data(renderer.clone())
                .unwrap();
            assert_eq!((image.size(0).width.0, image.size(0).height.0), (24, 24));
            let (pixels, remainder) = image.as_bytes(0).unwrap().as_chunks::<4>();
            assert!(remainder.is_empty());
            let occupied: Vec<_> = pixels
                .iter()
                .enumerate()
                .filter(|(_, p)| p[3] > 0)
                .collect();
            assert!(!occupied.is_empty(), "{}", icon.path());
            assert!(
                occupied
                    .iter()
                    .all(|(i, _)| i % 24 > 0 && i % 24 < 23 && i / 24 > 0 && i / 24 < 23),
                "{}",
                icon.path()
            );
            for (i, pixel) in pixels.iter().enumerate() {
                let x = index % 7 * 48 + 12 + i % 24;
                let y = index / 7 * 48 + 12 + i / 24;
                sheet[(y * 7 * 48 + x) * 3..][..3].fill(255 - pixel[3]);
            }
        }
        // explicit output stays outside the repository and is never needed by normal tests
        if let Some(path) = std::env::var_os("PITCHEE_ASSET_CONTACT_SHEET") {
            let mut ppm = b"P6\n336 192\n255\n".to_vec();
            ppm.extend(sheet);
            std::fs::write(path, ppm).unwrap();
        }
        // linux starts its loop after this callback and resets an early quit signal
        cx.spawn(async |cx| {
            cx.update(|cx| cx.quit()).unwrap();
        })
        .detach();
    });
}
