use crate::ipc::JsonIpcCodec;
use crate::{IpcRequest, IpcResponse, Security, WatchlistGroupsView, WatchlistView};

use super::send_recv;

pub async fn get_watchlist_view(
    socket_path: &str,
    codec: &JsonIpcCodec,
) -> Result<WatchlistView, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistView failed: {e}"))?;
    match resp {
        IpcResponse::WatchlistView { view, .. } => Ok(view),
        other => Err(format!("unexpected watchlist response: {other:?}")),
    }
}

pub async fn get_watchlist_groups(
    socket_path: &str,
    codec: &JsonIpcCodec,
) -> Result<WatchlistGroupsView, String> {
    let resp = send_recv(
        socket_path,
        codec,
        IpcRequest::GetWatchlistGroups {
            request_id: Some(3),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistGroups failed: {e}"))?;
    match resp {
        IpcResponse::WatchlistGroupsResult { view, .. } => Ok(view),
        other => Err(format!("unexpected watchlist groups response: {other:?}")),
    }
}

// ---------------------------------------------------------------------------
// Custom group helpers (server-backed add/delete)
// ---------------------------------------------------------------------------

/// List all custom groups available on the server.
pub async fn list_custom_groups(
    socket_path: &str,
) -> Result<Vec<crate::api::WatchlistGroup>, String> {
    let codec = JsonIpcCodec;
    let resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::ListCustomGroups {
            request_id: Some(60),
            force_refresh: Some(true),
        },
    )
    .await
    .map_err(|e| format!("ListCustomGroups failed: {e}"))?;
    match resp {
        IpcResponse::CustomGroups { groups, .. } => Ok(groups),
        IpcResponse::CustomGroupError { message, .. } => Err(message),
        other => Err(format!("unexpected ListCustomGroups response: {other:?}")),
    }
}

/// Add symbols to a custom group on the server.
/// Returns the mutation result indicating what was added/changed/missing.
pub async fn add_symbols_to_custom_group(
    socket_path: &str,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<crate::api::CustomGroupMutationResult, String> {
    let codec = JsonIpcCodec;
    let resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::AddSymbolsToCustomGroup {
            request_id: Some(61),
            group_name: group_name.to_string(),
            securities: symbols,
        },
    )
    .await
    .map_err(|e| format!("AddSymbolsToCustomGroup failed: {e}"))?;
    match resp {
        IpcResponse::CustomGroupMutation { result, .. } => Ok(result),
        IpcResponse::CustomGroupError { message, .. } => Err(message),
        IpcResponse::WatchlistError { message, .. } => Err(message),
        other => Err(format!(
            "unexpected AddSymbolsToCustomGroup response: {other:?}"
        )),
    }
}

/// Remove symbols from a custom group on the server.
/// Returns the mutation result indicating what was removed/changed/missing.
pub async fn remove_symbols_from_custom_group(
    socket_path: &str,
    group_name: &str,
    symbols: Vec<Security>,
) -> Result<crate::api::CustomGroupMutationResult, String> {
    let codec = JsonIpcCodec;
    let resp = send_recv(
        socket_path,
        &codec,
        IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id: Some(62),
            group_name: group_name.to_string(),
            securities: symbols,
        },
    )
    .await
    .map_err(|e| format!("RemoveSymbolsFromCustomGroup failed: {e}"))?;
    match resp {
        IpcResponse::CustomGroupMutation { result, .. } => Ok(result),
        IpcResponse::CustomGroupError { message, .. } => Err(message),
        IpcResponse::WatchlistError { message, .. } => Err(message),
        other => Err(format!(
            "unexpected RemoveSymbolsFromCustomGroup response: {other:?}"
        )),
    }
}

/// Remove a symbol from a server custom group, then refresh and return the
/// updated watchlist view.
pub async fn remove_symbol_and_refresh_watchlist(
    socket_path: &str,
    group_name: &str,
    symbol: &Security,
) -> Result<WatchlistView, String> {
    let codec = JsonIpcCodec;

    let remove_result =
        remove_symbols_from_custom_group(socket_path, group_name, vec![symbol.clone()]).await?;

    use crate::api::CustomGroupMutationStatus;
    match remove_result.status {
        CustomGroupMutationStatus::Failed => {
            let msg = remove_result
                .warnings
                .first()
                .map(|w| w.message.as_str())
                .unwrap_or("Remove from custom group failed");
            return Err(msg.to_string());
        }
        CustomGroupMutationStatus::PartialFailure => {
            let msg = remove_result
                .warnings
                .first()
                .map(|w| w.message.as_str())
                .unwrap_or("Partial failure removing from custom group");
            return Err(msg.to_string());
        }
        CustomGroupMutationStatus::NoOp | CustomGroupMutationStatus::Complete => {}
    }

    let watchlist = get_watchlist_view(socket_path, &codec).await?;
    Ok(watchlist)
}
