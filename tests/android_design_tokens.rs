use pitchee_desktop_rs::design::{
    colors::{self, Argb, SEMANTIC_COLORS},
    layout::{LAYOUT_DP, SHAPES_DP},
    palette::Palette,
    typography::{METRIC_STYLES, TYPE_STYLES, TypeStyle},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/android_design_tokens.json")).unwrap()
}

fn hex(color: Argb) -> Value {
    json!(format!("{:08X}", color.to_argb()))
}

#[test]
fn all_palette_seeds_match_the_pinned_source() {
    let expected = fixture();
    assert_eq!(Palette::ALL.len(), 6);
    assert_eq!(expected["palettes"].as_array().unwrap().len(), 6);
    for (palette, entry) in Palette::ALL
        .into_iter()
        .zip(expected["palettes"].as_array().unwrap())
    {
        assert_eq!(palette.storage_id(), entry["storage_id"]);
        assert_eq!(palette.storage_id().to_uppercase(), entry["name"]);
        let c = palette.colors();
        assert_eq!(
            json!({
                "lightPrimary":hex(c.light_primary), "darkPrimary":hex(c.dark_primary),
                "lightSecondary":hex(c.light_secondary), "darkSecondary":hex(c.dark_secondary),
                "lightTertiary":hex(c.light_tertiary), "darkTertiary":hex(c.dark_tertiary),
                "lightBackground":hex(c.light_background), "darkBackground":hex(c.dark_background),
            }),
            entry["colors"]
        );
    }
}

#[test]
fn storage_ids_roundtrip_and_missing_or_unknown_ids_fall_back_exactly() {
    for palette in Palette::ALL {
        assert_eq!(
            Palette::from_storage_id(Some(palette.storage_id())),
            palette
        );
    }
    assert_eq!(
        Palette::default().storage_id(),
        fixture()["default_palette"]
    );
    for id in [
        None,
        Some(""),
        Some("unknown"),
        Some("ROSE"),
        Some(" rose"),
        Some("ocean "),
    ] {
        assert_eq!(Palette::from_storage_id(id), Palette::Coral);
    }
}

#[test]
fn all_fifty_semantic_argb_literals_match_without_extra_or_missing_roles() {
    assert_eq!(SEMANTIC_COLORS.len(), 50);
    let actual: BTreeMap<_, _> = SEMANTIC_COLORS
        .into_iter()
        .map(|(name, c)| (name, hex(c)))
        .collect();
    assert_eq!(actual.len(), 50);
    assert_eq!(json!(actual), fixture()["semantic_colors"]);
}

#[test]
fn color_conversion_keeps_source_argb_separate_from_renderer_rgba() {
    for (color, rgba) in [
        (colors::FEMININE, 0xFFB6C1FF),
        (colors::MASCULINE, 0x6495EDFF),
        (colors::SPECTRUM_PINK, 0xE75480FF),
        (colors::SPECTRUM_BACKGROUND, 0x111827FF),
        (Argb::from_argb(0x00123456), 0x12345600),
        (Argb::from_argb(0x80123456), 0x12345680),
        (Argb::from_argb(0xFFFFFFFF), 0xFFFFFFFF),
        (Argb::from_argb(0), 0),
    ] {
        assert_eq!(color.to_rgba(), rgba);
        assert_eq!(color.rgba_bytes(), rgba.to_be_bytes());
    }
    for argb in [0, 0x00123456, 0x80123456, 0xFFFFFFFF] {
        assert_eq!(Argb::from_argb(argb).to_argb(), argb);
    }
}

fn assert_style(style: TypeStyle, expected: &Value) {
    assert_eq!(expected.as_object().unwrap().len(), 4);
    assert_eq!(
        u64::from(style.font_size_sp),
        expected["fontSize"].as_u64().unwrap()
    );
    assert_eq!(
        u64::from(style.line_height_sp),
        expected["lineHeight"].as_u64().unwrap()
    );
    assert_eq!(
        style.letter_spacing_sp,
        expected["letterSpacing"].as_f64().unwrap()
    );
    assert_eq!(
        u64::from(style.weight),
        expected["fontWeight"].as_u64().unwrap()
    );
}

#[test]
fn fifteen_explicit_styles_preserve_sp_metrics_and_weights() {
    assert_eq!(TYPE_STYLES.len(), 15);
    let expected = fixture();
    let actual: BTreeMap<_, _> = TYPE_STYLES.into_iter().collect();
    assert_eq!(actual.len(), 15);
    assert_eq!(
        actual.keys().copied().collect::<BTreeSet<_>>(),
        expected["typography"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
    );
    for (name, style) in actual {
        assert_style(style, &expected["typography"][name]);
    }
}

#[test]
fn metric_variants_override_only_the_actual_inherited_fields() {
    let expected = fixture();
    assert_eq!(METRIC_STYLES.len(), 3);
    let actual: BTreeMap<_, _> = METRIC_STYLES.into_iter().collect();
    assert_eq!(actual.len(), 3);
    assert_eq!(
        actual.keys().copied().collect::<BTreeSet<_>>(),
        expected["metric_variants"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
    );
    for (name, style) in actual {
        let variant = &expected["metric_variants"][name];
        let mut inherited = expected["typography"][variant["base"].as_str().unwrap()].clone();
        for (field, value) in variant["overrides"].as_object().unwrap() {
            inherited[field] = value.clone();
        }
        assert_style(style, &inherited);
    }
}

#[test]
fn shapes_and_callsite_scoped_layout_match_source_dp_without_a_spacing_scale() {
    let expected = fixture();
    let shapes: BTreeMap<_, _> = SHAPES_DP.into_iter().collect();
    assert_eq!(SHAPES_DP.len(), 8);
    assert_eq!(shapes.len(), SHAPES_DP.len());
    assert_eq!(json!(shapes), expected["shapes"]);
    let layout: BTreeMap<_, _> = LAYOUT_DP.into_iter().collect();
    assert_eq!(LAYOUT_DP.len(), 24);
    assert_eq!(layout.len(), LAYOUT_DP.len());
    let expected_layout: BTreeMap<_, _> = expected["layout"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, entry)| (name, entry["dp"].clone()))
        .collect();
    assert_eq!(json!(layout), json!(expected_layout));
}
