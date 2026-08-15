//! Opt-in S2 warm bootstrap application with typed legacy fallback.

use super::App;
use crate::tui::ipc_warm_bootstrap::WarmBootstrapResult;

pub(super) fn try_warm_bootstrap(app: &mut App) -> bool {
    if std::env::var_os("MOO_WARM_BOOTSTRAP").is_none() {
        return false;
    }
    let known = app
        .membership
        .snapshot()
        .map(|snapshot| snapshot.generation);
    let Ok(warm): Result<WarmBootstrapResult, String> = app.client.warm_bootstrap(known) else {
        tracing::debug!("warm bootstrap unavailable; using legacy startup");
        return false;
    };
    app.daemon_status = Some(warm.status.clone());
    for view in &warm.symbol_views {
        app.update_core_quote(view);
    }
    let requested = app.current_group.clone();
    app.apply_membership_result(
        Ok(crate::tui::ipc::TuiMembershipResult {
            status: warm.status,
            watchlist: warm.watchlist,
            groups: None,
            groups_error: None,
            requested_group: requested.clone(),
        }),
        requested,
    );
    tracing::info!(
        sequence_fence = warm.sequence_fence,
        payload_bytes = warm.estimated_payload_bytes,
        symbol_views = warm.symbol_views.len(),
        "warm bootstrap applied before legacy startup"
    );
    // The response currently covers service/status/membership/core cached
    // SymbolViews. Typed startup continues for ETF membership, timelines,
    // K_1M, and RS reconstruction until those snapshots are added.
    app.startup_worker = Some(crate::tui::startup::StartupWorker::start(
        app.startup_generation,
        app.client.clone(),
        app.current_group.clone(),
        app.request_timeout,
        app.rs_policy.clone(),
        app.rs_policy_generation,
    ));
    true
}
