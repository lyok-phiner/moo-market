use super::model::HeatLevel;

/// Glyph for a heat cell — density-based block characters.
pub fn heat_glyph(level: Option<HeatLevel>) -> &'static str {
    match level {
        Some(HeatLevel::Neg5) | Some(HeatLevel::Pos5) => "\u{2588}",
        Some(HeatLevel::Neg4) | Some(HeatLevel::Pos4) => "\u{2587}",
        Some(HeatLevel::Neg3) | Some(HeatLevel::Pos3) => "\u{2586}",
        Some(HeatLevel::Neg2) | Some(HeatLevel::Pos2) => "\u{2592}",
        Some(HeatLevel::Neg1) | Some(HeatLevel::Pos1) => "\u{2591}",
        Some(HeatLevel::Neutral) => "\u{00B7}",
        None => "\u{00B7}",
    }
}

/// ASCII-safe fallback glyph for terminals that can't render block chars.
pub fn heat_glyph_ascii(level: Option<HeatLevel>) -> &'static str {
    match level {
        Some(HeatLevel::Neg5) => "E",
        Some(HeatLevel::Neg4) => "D",
        Some(HeatLevel::Neg3) => "C",
        Some(HeatLevel::Neg2) => "B",
        Some(HeatLevel::Neg1) => "A",
        Some(HeatLevel::Neutral) => ".",
        Some(HeatLevel::Pos1) => "a",
        Some(HeatLevel::Pos2) => "b",
        Some(HeatLevel::Pos3) => "c",
        Some(HeatLevel::Pos4) => "d",
        Some(HeatLevel::Pos5) => "e",
        None => ".",
    }
}
