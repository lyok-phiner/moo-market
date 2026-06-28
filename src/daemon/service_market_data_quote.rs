use crate::{
    BasicQuote, MarketDataQuoteDisplay, MarketDataQuoteSource, MarketDataViewError,
    MarketDataViewErrorScope, MarketSnapshotQuote, Security,
};

use crate::daemon::service_helpers::{
    market_data_quote_display, market_snapshot_is_usable, market_snapshot_quote_display,
};

use super::DaemonQuoteClient;

pub(super) struct LatestQuoteDecision {
    pub quote_display: Option<MarketDataQuoteDisplay>,
    pub quote_source: Option<MarketDataQuoteSource>,
    pub quote_time: Option<String>,
    pub market_snapshot: Option<MarketSnapshotQuote>,
    pub errors: Vec<MarketDataViewError>,
}

impl LatestQuoteDecision {
    fn empty() -> Self {
        Self {
            quote_display: None,
            quote_source: None,
            quote_time: None,
            market_snapshot: None,
            errors: Vec::new(),
        }
    }

    fn has_usable_quote(&self) -> bool {
        self.quote_display
            .as_ref()
            .and_then(|quote| quote.last.as_ref())
            .is_some()
    }
}

pub(super) async fn decide_latest_quote(
    client: &dyn DaemonQuoteClient,
    security: &Security,
    basic_quote: Option<&BasicQuote>,
    basic_quote_missing_subscription_hint: bool,
    market_state_label: String,
    market_state_source_label: String,
) -> LatestQuoteDecision {
    let mut decision = LatestQuoteDecision::empty();

    if basic_quote_missing_subscription_hint {
        decision.errors.push(MarketDataViewError {
            scope: MarketDataViewErrorScope::Snapshot,
            message: "basic_quote_empty_or_subscription_required: Qot_GetBasicQot requires prior Basic subscription; trying MarketSnapshot".into(),
        });
    }

    decision.quote_display = basic_quote.and_then(market_data_quote_display);
    if decision.has_usable_quote() {
        decision.quote_source = Some(MarketDataQuoteSource::BasicQuote);
        decision.quote_time = basic_quote.and_then(|quote| {
            quote.update_time.clone().or_else(|| {
                quote
                    .update_timestamp
                    .map(|timestamp| timestamp.to_string())
            })
        });
        return decision;
    }

    match client.get_market_snapshot(vec![security.clone()]).await {
        Ok(mut snapshot_results) => {
            if let Some(result) = snapshot_results.pop() {
                if let Some(quote) = result.quote {
                    if market_snapshot_is_usable(&quote) {
                        decision.quote_display = market_snapshot_quote_display(&quote);
                        decision.quote_source = Some(MarketDataQuoteSource::MarketSnapshot);
                        decision.quote_time = quote.update_time.clone();
                        decision.market_snapshot = Some(quote);
                    } else {
                        decision.market_snapshot = Some(quote);
                        decision.errors.push(MarketDataViewError {
                            scope: MarketDataViewErrorScope::Snapshot,
                            message: "snapshot_quote_unusable".to_string(),
                        });
                    }
                } else {
                    decision.errors.push(MarketDataViewError {
                        scope: MarketDataViewErrorScope::Snapshot,
                        message: "snapshot_quote_empty".to_string(),
                    });
                }
            } else {
                decision.errors.push(MarketDataViewError {
                    scope: MarketDataViewErrorScope::Snapshot,
                    message: "snapshot_quote_empty: no result".to_string(),
                });
            }
        }
        Err(error) => {
            decision.errors.push(MarketDataViewError {
                scope: MarketDataViewErrorScope::Snapshot,
                message: format!("snapshot_quote_failed: {error}"),
            });
        }
    }

    if !decision.has_usable_quote() {
        decision.errors.push(MarketDataViewError {
            scope: MarketDataViewErrorScope::Snapshot,
            message: format!(
                "latest_quote_unavailable: source=MarketSnapshot market_state={market_state_label} market_state_source={market_state_source_label}; no history quote substitution performed"
            ),
        });
    }

    decision
}
