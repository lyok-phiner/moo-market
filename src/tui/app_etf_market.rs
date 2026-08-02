//! ETF benchmark presentation hydration from daemon cache.
//!
//! Membership is independent of the active CUSTOM watchlist. Cached reads do
//! not subscribe, call OpenD, or alter daemon/TUI lifecycle ownership.

use super::App;

impl App {
    /// Hydrate independent ETF members from cached daemon SymbolViews once
    /// after membership loads. Missing cache data remains explicit/empty.
    pub(super) fn hydrate_etf_cached_quotes(&mut self) {
        let members = self.etf_market.members.clone();
        for security in members {
            match self.client.load_cached_symbol_view(security.clone()) {
                Ok(view) => {
                    let available = view.quote.is_some();
                    self.etf_market.apply_cached_quote(&view);
                    tracing::info!(
                        symbol = %crate::api::helpers::format_symbol(&security),
                        cache_source = "legacy_symbol_view",
                        quote_available = available,
                        "ETF_BENCHMARK_DIAG stage=cached_quote_hydrated"
                    );
                }
                Err(error) => tracing::warn!(
                    symbol = %crate::api::helpers::format_symbol(&security),
                    error = %error,
                    "ETF_BENCHMARK_DIAG stage=cached_quote_unavailable"
                ),
            }
        }
    }
}
