use std::sync::Arc;

use super::{service_market_data_quote::decide_latest_quote, DaemonService};

impl DaemonService {
    /// Read-only aggregate market-data view.
    /// Returns per-symbol snapshot + candles for requested periods.
    /// Does not mutate subscription state, feed ownership, or refresh state.
    pub async fn get_market_data_view(
        &self,
        symbols: Vec<crate::Security>,
        periods: Vec<crate::KlinePeriod>,
    ) -> crate::MarketDataView {
        use crate::daemon::runtime_policy::OpenDMarketSessionProvider;
        use crate::GetSnapshotSource;
        let mut results = Vec::with_capacity(symbols.len());

        let session_provider = OpenDMarketSessionProvider::new(
            Arc::clone(&self.client),
            crate::daemon::runtime_policy::MarketSessionPolicy::default(),
        );
        let session_decisions = session_provider.decide_for_symbols(&symbols).await;

        // Step 0: Ensure Basic subscription for view symbols and populate cache.
        // This is daemon-owned acquisition so `get_snapshot` below can find
        // BasicQot data instead of falling through to subscription-required
        // diagnostics + snapshot fallback.
        for sym in &symbols {
            self.ensure_basic_quote_opend_subscription(sym).await;
            self.refresh_basic_quote_cache_if_missing(sym).await;
        }

        for (index, sym) in symbols.iter().enumerate() {
            let mut errors: Vec<crate::MarketDataViewError> = Vec::new();
            let mut snapshot: Option<crate::BasicQuote> = None;
            let mut snapshot_source: Option<GetSnapshotSource> = None;
            let mut basic_quote_missing_subscription_hint = false;

            // Snapshot (cache will be populated from Step 0 if BasicQot succeeded)
            match self.get_snapshot(vec![sym.clone()]).await {
                Ok(mut snap_results) => {
                    if let Some(entry) = snap_results.pop() {
                        if let Some(quote) = entry.quote {
                            snapshot = Some(quote);
                        }
                        // Always expose the source, even if quote is None
                        snapshot_source = Some(entry.source);
                        if snapshot.is_none() {
                            basic_quote_missing_subscription_hint = true;
                        }
                    } else {
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Snapshot,
                            message: "no snapshot result".into(),
                        });
                    }
                }
                Err(e) => {
                    errors.push(crate::MarketDataViewError {
                        scope: crate::MarketDataViewErrorScope::Snapshot,
                        message: format!("snapshot error: {e}"),
                    });
                }
            }

            // K-line/candle periods are explicit daemon-owned request/response
            // acquisition for this aggregate view. They do not depend on TUI-owned
            // OpenD access or active streaming leases.
            let mut candles: Vec<crate::CandlesView> = Vec::new();
            for period in &periods {
                let cv = self
                    .explicit_kline_request_view(sym.clone(), *period, 100)
                    .await;
                match cv.status {
                    crate::FeedDataStatus::Live
                    | crate::FeedDataStatus::SubscribedNoData
                    | crate::FeedDataStatus::Stale => {
                        if cv.items.is_empty() {
                            errors.push(crate::MarketDataViewError {
                                scope: crate::MarketDataViewErrorScope::Candle(*period),
                                message: "kline request returned no data; quota/permission/session possible".into(),
                            });
                        }
                        candles.push(cv);
                    }
                    crate::FeedDataStatus::Failed => {
                        candles.push(cv);
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Candle(*period),
                            message: "kline request failed; quota/permission/session possible"
                                .into(),
                        });
                    }
                    crate::FeedDataStatus::NotRequested => {
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Candle(*period),
                            message: "kline request not attempted".into(),
                        });
                    }
                    crate::FeedDataStatus::Subscribing => {
                        candles.push(cv);
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Candle(*period),
                            message: "kline request pending".into(),
                        });
                    }
                }
            }

            let (state_label, source_label) = session_decisions
                .get(index)
                .map(|decision| {
                    (
                        format!("{:?}", decision.decision.state),
                        format!("{:?}", decision.source),
                    )
                })
                .unwrap_or_else(|| ("Unavailable".to_string(), "Unknown".to_string()));
            let quote_decision = decide_latest_quote(
                self.client.as_ref(),
                sym,
                snapshot.as_ref(),
                basic_quote_missing_subscription_hint,
                state_label,
                source_label,
            )
            .await;
            errors.extend(quote_decision.errors);

            results.push(crate::MarketDataViewEntry {
                security: sym.clone(),
                snapshot,
                snapshot_source,
                quote_display: quote_decision.quote_display,
                quote_source: quote_decision.quote_source,
                quote_time: quote_decision.quote_time,
                market_snapshot: quote_decision.market_snapshot,
                fallback_source: None,
                fallback_reason: None,
                fallback_time: None,
                candles,
                errors,
            });
        }

        crate::MarketDataView { results }
    }
}
