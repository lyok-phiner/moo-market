use moo::{CandleView, Market, Security};

pub fn security() -> Security {
    Security::new(Market::Us, "AAPL")
}

pub fn candle(timestamp: &str, close: &str, volume: i64) -> CandleView {
    CandleView {
        is_blank: false,
        time: timestamp.into(),
        open: close.into(),
        high: close.into(),
        low: close.into(),
        close: close.into(),
        volume,
        turnover: None,
    }
}

pub fn valid_single_bar() -> Vec<CandleView> {
    vec![candle("2026-07-28 09:30:00", "100", 7)]
}

pub fn valid_multiple_bars() -> Vec<CandleView> {
    vec![
        candle("2026-07-28 09:30:00", "100", 1),
        candle("2026-07-28 09:31:00", "100.5", 2),
        candle("2026-07-28 09:32:00", "100.500000", 3),
    ]
}

pub fn unordered_valid_bars() -> Vec<CandleView> {
    vec![
        candle("2026-07-28 09:32:00", "102", 3),
        candle("2026-07-28 09:30:00", "100", 1),
        candle("2026-07-28 09:31:00", "101", 2),
    ]
}

pub fn duplicate_same_value() -> Vec<CandleView> {
    vec![
        candle("2026-07-28 09:30:00", "100", 1),
        candle("2026-07-28 09:30:00", "100", 1),
    ]
}

pub fn duplicate_different_value() -> Vec<CandleView> {
    vec![
        candle("2026-07-28 09:30:00", "100", 1),
        candle("2026-07-28 09:30:00", "101", 2),
    ]
}

pub fn wrong_date_bar() -> Vec<CandleView> {
    vec![candle("2026-07-27 09:30:00", "100", 1)]
}

pub fn outside_rth_before_open() -> Vec<CandleView> {
    vec![candle("2026-07-28 09:29:00", "100", 1)]
}

pub fn outside_rth_at_close() -> Vec<CandleView> {
    vec![candle("2026-07-28 16:00:00", "100", 1)]
}

pub fn invalid_close() -> Vec<CandleView> {
    vec![candle("2026-07-28 09:30:00", "invalid", 1)]
}

pub fn nan_close() -> Vec<CandleView> {
    vec![candle("2026-07-28 09:30:00", "NaN", 1)]
}

pub fn positive_infinity_close() -> Vec<CandleView> {
    vec![candle("2026-07-28 09:30:00", "inf", 1)]
}

pub fn negative_infinity_close() -> Vec<CandleView> {
    vec![candle("2026-07-28 09:30:00", "-inf", 1)]
}

pub fn full_390_slot_day() -> Vec<CandleView> {
    (0..390)
        .map(|slot| {
            let total = 9 * 60 + 30 + slot;
            candle(
                &format!("2026-07-28 {:02}:{:02}:00", total / 60, total % 60),
                "100",
                slot as i64,
            )
        })
        .collect()
}

pub fn missing_first_slot() -> Vec<CandleView> {
    full_390_slot_day().into_iter().skip(1).collect()
}

pub fn missing_middle_slot() -> Vec<CandleView> {
    full_390_slot_day()
        .into_iter()
        .enumerate()
        .filter_map(|(index, bar)| (index != 150).then_some(bar))
        .collect()
}

pub fn missing_last_slot() -> Vec<CandleView> {
    let mut bars = full_390_slot_day();
    bars.pop();
    bars
}
