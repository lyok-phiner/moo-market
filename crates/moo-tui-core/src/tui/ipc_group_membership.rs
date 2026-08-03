use moo::{client::send_recv, JsonIpcCodec, WatchlistGroupName, WatchlistView};

pub(super) async fn load_group(
    socket: &str,
    codec: &JsonIpcCodec,
    group: &str,
    request_id: u64,
) -> Result<WatchlistView, String> {
    let name = WatchlistGroupName::new(group.to_string())
        .map_err(|_| format!("invalid Watchlist group: {group}"))?;
    tracing::info!(
        target: "watchlist_source_trace",
        stage = "request",
        group = group,
        "WATCHLIST_SOURCE_STAGE"
    );
    match send_recv(
        socket,
        codec,
        moo::IpcRequest::GetWatchlistSecurities {
            request_id: Some(request_id),
            group_name: name,
        },
    )
    .await?
    {
        moo::IpcResponse::WatchlistSecurities {
            group_name,
            securities,
            ..
        } => {
            let symbols = securities
                .iter()
                .map(|item| moo::api::helpers::format_symbol(&item.security))
                .collect::<Vec<_>>();
            tracing::info!(
                target: "watchlist_source_trace",
                stage = "daemon_response",
                group = group_name.as_str(),
                symbols = ?symbols,
                "WATCHLIST_SOURCE_STAGE"
            );
            Ok(view(group_name.as_str(), securities))
        }
        moo::IpcResponse::WatchlistError { message, .. } => Err(message),
        other => Err(format!(
            "unexpected GetWatchlistSecurities response: {other:?}"
        )),
    }
}

pub(super) fn view(group: &str, items: Vec<moo::WatchlistItem>) -> WatchlistView {
    let symbols: Vec<_> = items
        .into_iter()
        .map(|item| moo::WatchlistSymbolView {
            symbol: item.security.clone(),
            display: moo::SymbolDisplay {
                market: market_label(&item.security.market),
                code: item.security.code.clone(),
                name: item.name,
                label: moo::api::helpers::format_symbol(&item.security),
            },
            subscribed: false,
            quote_status: moo::FeedDataStatus::NotRequested,
            freshness: None,
        })
        .collect();
    let count = symbols.len();
    WatchlistView {
        source: moo::WatchlistSource::SelectedCustomGroups,
        load_status: if symbols.is_empty() {
            moo::WatchlistLoadStatus::Empty
        } else {
            moo::WatchlistLoadStatus::Complete
        },
        groups: vec![moo::WatchlistGroupView {
            name: group.to_string(),
            group_type: moo::WatchlistGroupType::Custom,
            symbols,
            symbol_count: count,
        }],
        total_symbols: count,
        subscribed_count: 0,
        warnings: Vec::new(),
    }
}

fn market_label(market: &moo::Market) -> String {
    match market {
        moo::Market::Us => "US".into(),
        moo::Market::Hk => "HK".into(),
        moo::Market::Cn => "CN".into(),
        moo::Market::Unknown(value) => value.clone(),
    }
}

/// Lightweight status-only probe used by the launcher.
pub(super) async fn probe_status(socket: &str, codec: &moo::JsonIpcCodec) -> Result<(), String> {
    let resp = send_recv(
        socket,
        codec,
        moo::IpcRequest::GetStatus {
            request_id: Some(9999),
        },
    )
    .await?;
    match resp {
        moo::IpcResponse::Status { .. } => Ok(()),
        other => Err(format!("unexpected GetStatus response: {other:?}")),
    }
}
