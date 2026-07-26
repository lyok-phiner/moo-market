//! RS-TUI Phase 003 — Presentation Model Contract
//!
//! Immutable view-models between App/Store and future chart renderers.
//!
//! # Architecture Rules
//! - Presentation owns ordering — rows come from visible_rows()[0..4]
//! - Layout owns geometry — no Rect references in this module
//! - Adapters own translation — no chart data in this module
//! - No dual authority — top4 slicing lives here and only here

use crate::api::Security;
use crate::tui::model::WatchlistTableRow;

// ──────────────────────────────────────────────
// SeriesState — shared by all chart types
// ──────────────────────────────────────────────

/// Universal series state enum. All chart types (RS, Intraday, Volume, etc.)
/// MUST reuse this enum. No chart-specific state types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeriesState {
    /// Data is being loaded or is pending.
    Loading,
    /// Data is available and current.
    Ready,
    /// No data exists for this symbol.
    Empty,
    /// Previous data is still displayed but may be outdated.
    Stale,
    /// Series data is in an error state.
    Error,
}

impl Default for SeriesState {
    fn default() -> Self {
        Self::Empty
    }
}

// ──────────────────────────────────────────────
// Row state — one per symbol row
// ──────────────────────────────────────────────

/// The presentation view-model for one chart row.
///
/// Carries only what the renderer needs to draw the Info column:
/// symbol display text, last price, change rate, and live state.
/// Chart data (RS series, intraday points) is provided separately
/// by adapters and NOT stored here.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WatchlistChartRowView {
    /// Full market-qualified security identity (used for data lookup).
    pub security: Security,
    /// Display symbol string (e.g. "AAPL").
    pub symbol: String,
    /// Last price as display string.
    pub last: String,
    /// Change percentage as display string (signed).
    pub change_rate: String,
    /// Live data state (pending/live/unavailable/error).
    pub live_state: String,
}

impl WatchlistChartRowView {
    /// Build a row view from a `WatchlistTableRow`.
    pub fn from_watchlist_row(row: &WatchlistTableRow) -> Self {
        Self {
            security: row.security.clone(),
            symbol: row.symbol.clone(),
            last: row.last.clone(),
            change_rate: row.change_rate.clone(),
            live_state: row.live_state.as_str().to_string(),
        }
    }
}

/// A single row in the chart panel — either a real symbol or a placeholder.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RowView {
    /// A real symbol with data.
    Real(WatchlistChartRowView),
    /// An empty placeholder slot (used when fewer than 4 symbols exist).
    Placeholder,
}

// ──────────────────────────────────────────────
// Panel view — exactly 4 rows
// ──────────────────────────────────────────────

/// The complete presentation model for the watchlist chart panel.
///
/// Always contains exactly 4 rows. Rows for non-existent symbols
/// are `RowView::Placeholder`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WatchlistChartPanelView {
    /// Exactly 4 rows, top to bottom.
    pub rows: [RowView; 4],
}

/// Slice the first 4 symbols from the watchlist and produce the panel view.
///
/// Order is preserved from the source. Placeholders fill slots 0..4
/// when fewer than 4 symbols exist. Symbols beyond index 3 are ignored.
pub(crate) fn top4_from(watchlist_rows: &[WatchlistTableRow]) -> WatchlistChartPanelView {
    let mut rows: [RowView; 4] = [
        RowView::Placeholder,
        RowView::Placeholder,
        RowView::Placeholder,
        RowView::Placeholder,
    ];

    for (i, row) in watchlist_rows.iter().enumerate().take(4) {
        rows[i] = RowView::Real(WatchlistChartRowView::from_watchlist_row(row));
    }

    WatchlistChartPanelView { rows }
}

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::model::LiveRowState;
    use crate::{Market, Security};

    fn make_row(symbol: &str) -> WatchlistTableRow {
        WatchlistTableRow {
            symbol: symbol.to_string(),
            security: Security::new(Market::Us, symbol),
            last: "150.00".to_string(),
            change: "150.00".to_string(),
            change_rate: "+1.23%".to_string(),
            snapshot_source: String::new(),
            min3: String::new(),
            min15: String::new(),
            min60: String::new(),
            errors: String::new(),
            live_state: LiveRowState::Live,
        }
    }

    // ── Top4 slicing ──

    #[test]
    fn top4_returns_4_rows_with_4_symbols() {
        let rows = vec![
            make_row("AAPL"),
            make_row("NVDA"),
            make_row("TSLA"),
            make_row("META"),
        ];
        let panel = top4_from(&rows);
        assert_eq!(panel.rows.len(), 4);
        assert!(matches!(panel.rows[0], RowView::Real(_)));
        assert!(matches!(panel.rows[1], RowView::Real(_)));
        assert!(matches!(panel.rows[2], RowView::Real(_)));
        assert!(matches!(panel.rows[3], RowView::Real(_)));
    }

    #[test]
    fn top4_preserves_order() {
        let rows = vec![make_row("AAPL"), make_row("NVDA"), make_row("TSLA")];
        let panel = top4_from(&rows);
        if let RowView::Real(r) = &panel.rows[0] {
            assert_eq!(r.symbol, "AAPL");
        } else {
            panic!("expected Real");
        }
        if let RowView::Real(r) = &panel.rows[1] {
            assert_eq!(r.symbol, "NVDA");
        } else {
            panic!("expected Real");
        }
        if let RowView::Real(r) = &panel.rows[2] {
            assert_eq!(r.symbol, "TSLA");
        } else {
            panic!("expected Real");
        }
        assert!(matches!(panel.rows[3], RowView::Placeholder));
    }

    #[test]
    fn top4_fills_placeholders_when_fewer_than_4() {
        let panel = top4_from(&[make_row("AAPL")]);
        assert!(matches!(panel.rows[0], RowView::Real(_)));
        assert!(matches!(panel.rows[1], RowView::Placeholder));
        assert!(matches!(panel.rows[2], RowView::Placeholder));
        assert!(matches!(panel.rows[3], RowView::Placeholder));
    }

    #[test]
    fn top4_empty_input() {
        let panel = top4_from(&[]);
        for row in &panel.rows {
            assert!(matches!(row, RowView::Placeholder));
        }
    }

    #[test]
    fn top4_ignores_symbols_beyond_index_3() {
        let rows = vec![
            make_row("A"),
            make_row("B"),
            make_row("C"),
            make_row("D"),
            make_row("E"), // fifth — should be ignored
            make_row("F"), // sixth — should be ignored
        ];
        let panel = top4_from(&rows);
        assert!(matches!(panel.rows[3], RowView::Real(_)));
        // No fifth row exists — panel always has exactly 4
        assert_eq!(panel.rows.len(), 4);
        // Verify it's D, not E
        if let RowView::Real(r) = &panel.rows[3] {
            assert_eq!(r.symbol, "D");
        }
    }

    #[test]
    fn top4_preserves_security_identity() {
        let rows = vec![make_row("AAPL")];
        let panel = top4_from(&rows);
        if let RowView::Real(r) = &panel.rows[0] {
            assert_eq!(r.security, Security::new(Market::Us, "AAPL"));
        } else {
            panic!("expected Real");
        }
    }

    // ── RowView construction ──

    #[test]
    fn row_view_contains_expected_fields() {
        let row = make_row("NVDA");
        let view = WatchlistChartRowView::from_watchlist_row(&row);
        assert_eq!(view.symbol, "NVDA");
        assert_eq!(view.last, "150.00");
        assert_eq!(view.change_rate, "+1.23%");
        assert_eq!(view.live_state, "live");
    }

    // ── SeriesState ──

    #[test]
    fn series_state_defaults_to_empty() {
        assert_eq!(SeriesState::default(), SeriesState::Empty);
    }

    #[test]
    fn series_state_transitions_are_equality_checked() {
        assert_ne!(SeriesState::Loading, SeriesState::Ready);
        assert_ne!(SeriesState::Ready, SeriesState::Stale);
        assert_ne!(SeriesState::Empty, SeriesState::Error);
    }

    // ── Placeholder ──

    #[test]
    fn placeholder_is_distinct_from_real() {
        let ph = RowView::Placeholder;
        let real = RowView::Real(WatchlistChartRowView {
            security: Security::new(Market::Us, "TEST"),
            symbol: "TEST".into(),
            last: "1.00".into(),
            change_rate: "0.00%".into(),
            live_state: "live".into(),
        });
        assert_ne!(ph, real);
    }
}
