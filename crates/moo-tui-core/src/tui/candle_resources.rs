use std::sync::mpsc;

use moo::{IpcRequest, MarketDataFeed, Security};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CandleResourceRequest {
    pub(crate) symbol: Security,
    pub(crate) generation: u64,
    pub(crate) reason: &'static str,
    pub(crate) live_session_active: bool,
}

#[allow(dead_code)]
pub(crate) fn reconcile_added(
    symbols: &[Security],
    generation: u64,
    live_session_active: bool,
) -> Vec<CandleResourceRequest> {
    symbols
        .iter()
        .cloned()
        .map(|symbol| CandleResourceRequest {
            symbol,
            generation,
            reason: "added_to_candle_universe",
            live_session_active,
        })
        .collect()
}

#[allow(dead_code)]
pub(crate) fn to_ipc_request(request: &CandleResourceRequest, index: usize) -> IpcRequest {
    IpcRequest::EnsureSymbolFeeds {
        request_id: Some(5000 + index as u64),
        symbol: request.symbol.clone(),
        feeds: vec![MarketDataFeed::Kline {
            period: moo::KlinePeriod::Min3,
        }],
    }
}

#[allow(dead_code)]
pub(crate) fn dispatch_added(
    requests: Vec<CandleResourceRequest>,
    socket_path: String,
) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let client = crate::tui::ipc::TuiIpcClient::new(socket_path);
        for (index, request) in requests.iter().enumerate() {
            tracing::info!(target = "candle.runtime", symbol = %moo::api::helpers::format_symbol(&request.symbol), chart_generation = request.generation, reason = request.reason, live_session_active = request.live_session_active, "candle.runtime.resource_request");
            let result = client.ensure_candle_resource(request, index);
            let _ = tx.send(result);
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{CandleChartUniverse, Market};

    #[test]
    fn active_session_added_top4_emits_four_min3_requests_without_restart() {
        let mut universe = CandleChartUniverse::new(Vec::new());
        let symbols = ["GTLB", "NOW", "PATH", "ORCL"]
            .into_iter()
            .map(|code| Security::new(Market::Us, code))
            .collect::<Vec<_>>();
        let diff = universe.transition(symbols.clone());
        let requests = reconcile_added(&diff.added, universe.generation, true);
        assert_eq!(requests.len(), 4);
        assert!(requests.iter().all(|request| request.live_session_active));
        assert!(requests
            .iter()
            .all(|request| request.reason == "added_to_candle_universe"));
        assert!(
            matches!(to_ipc_request(&requests[0], 0), IpcRequest::EnsureSymbolFeeds { feeds, .. } if feeds == vec![MarketDataFeed::Kline { period: moo::KlinePeriod::Min3 }])
        );
    }
}
