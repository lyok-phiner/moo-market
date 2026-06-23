//! GUI-facing state model for the moo GUI shell.
//!
//! This module contains pure data types for representing daemon connection
//! state and view model summaries. It does NOT access OpenD, tokio, IPC
//! codecs, or daemon internals.
//!
//! All types are `Clone` + `Debug` and serialization-friendly.

use crate::{Market, Security};

// ---------------------------------------------------------------------------
// Connection state
// ---------------------------------------------------------------------------

/// The high-level connection status of the GUI shell.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GuiConnectionState {
    /// Not yet attempted to connect.
    #[default]
    Disconnected,
    /// Connection attempt is in progress.
    Connecting,
    /// Connected and data has been loaded.
    Connected(Box<GuiViewData>),
    /// Connection or data load failed.
    Error(String),
}

// ---------------------------------------------------------------------------
// View data
// ---------------------------------------------------------------------------

/// A summary snapshot of daemon state displayed in the GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiViewData {
    // Meta
    pub socket_path: String,

    // Daemon status
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,

    // Watchlist
    pub watchlist_source: String,
    pub watchlist_group_count: usize,
    pub watchlist_total_symbols: usize,

    // Selected symbol
    pub selected_symbol: String,

    // Symbol view
    pub symbol_quote_status: String,
    pub symbol_quote_present: bool,

    // Order book
    pub order_book_status: String,
    pub order_book_bids: usize,
    pub order_book_asks: usize,

    // Ticker
    pub ticker_status: String,
    pub ticker_items: usize,

    // Candles
    pub candles_status: String,
    pub candles_period: String,
    pub candles_items: usize,

    // Timeline
    pub timeline_status: String,
    pub timeline_items: usize,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Format a security for display (e.g. "US.AAPL").
pub fn format_symbol(symbol: &Security) -> String {
    let market_str = match &symbol.market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(s) => s.as_str(),
    };
    format!("{market_str}.{}", symbol.code)
}

/// Select the first symbol from the first non-empty watchlist group.
/// Falls back to `US.AAPL` if the watchlist is empty.
pub fn select_symbol(watchlist_view: &crate::WatchlistView) -> Security {
    for group in &watchlist_view.groups {
        if !group.symbols.is_empty() {
            return group.symbols[0].symbol.clone();
        }
    }
    Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FeedDataStatus, SymbolDisplay, WatchlistGroupType, WatchlistGroupView, WatchlistLoadStatus,
        WatchlistSource, WatchlistSymbolView,
    };

    fn us_aapl() -> Security {
        Security {
            market: Market::Us,
            code: "AAPL".to_string(),
        }
    }

    fn us_nvda() -> Security {
        Security {
            market: Market::Us,
            code: "NVDA".to_string(),
        }
    }

    fn make_watchlist_view(groups: Vec<WatchlistGroupView>) -> crate::WatchlistView {
        let count: usize = groups.iter().map(|g| g.symbols.len()).sum();
        crate::WatchlistView {
            source: WatchlistSource::CustomGroupsOnly,
            load_status: WatchlistLoadStatus::Complete,
            groups,
            total_symbols: count,
            subscribed_count: 0,
            warnings: vec![],
        }
    }

    fn symbol_view(sym: Security) -> WatchlistSymbolView {
        let label = match &sym.market {
            Market::Us => format!("US.{}", sym.code),
            Market::Hk => format!("HK.{}", sym.code),
            Market::Cn => format!("CN.{}", sym.code),
            Market::Unknown(s) => format!("{}.{}", s, sym.code),
        };
        WatchlistSymbolView {
            display: SymbolDisplay {
                market: format!("{:?}", sym.market),
                code: sym.code.clone(),
                name: None,
                label,
            },
            subscribed: false,
            quote_status: FeedDataStatus::NotRequested,
            freshness: None,
            symbol: sym,
        }
    }

    // --- Symbol selection tests ---

    #[test]
    fn select_symbol_returns_first_from_first_non_empty_group() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "EmptyGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "TechGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_aapl()), symbol_view(us_nvda())],
                symbol_count: 2,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_skips_empty_groups() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Stocks".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_nvda())],
                symbol_count: 1,
            },
        ]);
        assert_eq!(select_symbol(&view), us_nvda());
    }

    #[test]
    fn select_symbol_falls_back_when_watchlist_empty() {
        let view = make_watchlist_view(vec![]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_falls_back_when_all_groups_empty() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty1".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Empty2".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    // --- Connection state tests ---

    #[test]
    fn gui_connection_state_default_is_disconnected() {
        let state = GuiConnectionState::default();
        assert_eq!(state, GuiConnectionState::Disconnected);
    }

    #[test]
    fn gui_connection_state_can_represent_error() {
        let state = GuiConnectionState::Error("daemon not found".into());
        assert_eq!(state, GuiConnectionState::Error("daemon not found".into()));
    }

    #[test]
    fn gui_connection_state_can_represent_connected() {
        let data = GuiViewData {
            socket_path: "/tmp/test.sock".into(),
            subscriber_count: 1,
            subscription_count: 5,
            pending_unsubscribe_count: 0,
            watchlist_source: "CustomGroupsOnly".into(),
            watchlist_group_count: 2,
            watchlist_total_symbols: 3,
            selected_symbol: "US.AAPL".into(),
            symbol_quote_status: "Live".into(),
            symbol_quote_present: true,
            order_book_status: "SubscribedNoData".into(),
            order_book_bids: 0,
            order_book_asks: 0,
            ticker_status: "NotRequested".into(),
            ticker_items: 0,
            candles_status: "NotRequested".into(),
            candles_period: "Min1".into(),
            candles_items: 0,
            timeline_status: "NotRequested".into(),
            timeline_items: 0,
        };
        let state = GuiConnectionState::Connected(Box::new(data.clone()));
        assert!(
            matches!(&state, GuiConnectionState::Connected(d) if d.socket_path == "/tmp/test.sock")
        );
    }

    // --- format_symbol tests ---

    #[test]
    fn format_symbol_formats_market_correctly() {
        assert_eq!(
            format_symbol(&Security {
                market: Market::Us,
                code: "AAPL".into()
            }),
            "US.AAPL"
        );
        assert_eq!(
            format_symbol(&Security {
                market: Market::Hk,
                code: "00700".into()
            }),
            "HK.00700"
        );
        assert_eq!(
            format_symbol(&Security {
                market: Market::Cn,
                code: "000001".into()
            }),
            "CN.000001"
        );
    }
}
