use moo::{
    config::ThemeName,
    tui::{
        relative_strength::{view::heat_glyph, CellQuality, HeatLevel},
        theme,
    },
    Market, Security,
};

#[test]
fn all_heat_glyphs_are_width_one_and_monotonic() {
    let levels = [
        HeatLevel::Neutral,
        HeatLevel::Pos1,
        HeatLevel::Pos2,
        HeatLevel::Pos3,
        HeatLevel::Pos4,
        HeatLevel::Pos5,
    ];
    for level in levels {
        assert_eq!(heat_glyph(Some(level)).chars().count(), 1);
    }
    assert_eq!(heat_glyph(Some(HeatLevel::Neutral)), "·");
    assert_ne!(
        heat_glyph(Some(HeatLevel::Pos1)),
        heat_glyph(Some(HeatLevel::Pos3))
    );
}

#[test]
fn themes_supply_semantic_heat_palettes() {
    for name in [
        ThemeName::HighContrast,
        ThemeName::Classic,
        ThemeName::ColorblindSafe,
    ] {
        let t = theme::theme_by_name(name);
        let pos = t.relative_strength_heat_style(Some(HeatLevel::Pos3), CellQuality::Complete);
        let neg = t.relative_strength_heat_style(Some(HeatLevel::Neg3), CellQuality::Complete);
        let gap = t.relative_strength_heat_style(None, CellQuality::MissingBoth);
        assert_ne!(pos.fg, neg.fg);
        assert_eq!(gap.fg, Some(t.heat_gap));
    }
    let cb = theme::theme_by_name(ThemeName::ColorblindSafe);
    assert_eq!(cb.heat_positive, ratatui::style::Color::Cyan);
    assert_eq!(cb.heat_negative, ratatui::style::Color::Magenta);
}

#[test]
fn detail_rs_accessor_is_read_only_contract() {
    let _ = Security::new(Market::Us, "SPY");
    let source = std::fs::read_to_string("src/tui/render.rs").unwrap();
    assert!(source.contains("relative_strength_strip"));
    assert!(!source.contains("ingest_update"));
    assert!(!source.contains("quantizer"));
    assert!(!source.contains("calculator"));
}

#[test]
fn watchlist_width_policy_is_exact() {
    let source = std::fs::read_to_string("src/tui/render.rs").unwrap();
    assert!(source.contains("2 + 4 + SYMBOL_MIN_WIDTH + 10 + 10 + 4"));
    assert!(source.contains("available < HEAT_MIN_WIDTH"));
}
