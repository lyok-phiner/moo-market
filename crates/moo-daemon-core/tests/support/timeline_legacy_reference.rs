use moo::{CandleView, TimelinePointView};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyTimelineOutput {
    pub points: Vec<TimelinePointView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyTimelineError {
    InvalidClose { index: usize, value: String },
}

/// Frozen from the historical daemon inline Timeline baseline conversion.
/// Source provenance: pre-076E `src/daemon/service_market_data_candles.rs`.
/// This function is intentionally not specification-corrected.
pub fn legacy_convert_candles(
    candles: &[CandleView],
) -> Result<LegacyTimelineOutput, LegacyTimelineError> {
    let points = candles
        .iter()
        .filter_map(|candle| {
            let close = candle.close.parse::<f64>().ok()?;
            if !close.is_finite() {
                return None;
            }
            Some(TimelinePointView {
                time: candle.time.clone(),
                price: candle.close.clone(),
                volume: Some(candle.volume),
                avg_price: None,
                previous_close: None,
            })
        })
        .collect();
    Ok(LegacyTimelineOutput { points })
}
