use std::{thread, time::Duration};

use super::{app::App, ipc::TuiIpcClient};

pub fn run_live_probe(client: TuiIpcClient, group: Option<String>) -> Result<(), String> {
    let load = client.load_watchlist_membership(group.clone());
    let mut app = App::new(client);
    app.apply_membership_result(load, group);
    for _ in 0..50 {
        app.drain_live_updates_for_probe();
        let snapshot = app.live_event_diagnostics_snapshot();
        if snapshot.total_symbol_updates > 0 {
            print_live_probe_summary(&snapshot);
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    let snapshot = app.live_event_diagnostics_snapshot();
    print_live_probe_summary(&snapshot);
    Ok(())
}

fn print_live_probe_summary(snapshot: &super::live_diagnostics::LiveEventDiagnosticsSnapshot) {
    println!(
        "moo-tui live-probe: live_events={} reconnects={} non_monotonic={} last_age_ms={:?} max_gap_ms={:?}",
        snapshot.total_symbol_updates,
        snapshot.reconnect_count,
        snapshot.non_monotonic_updates,
        snapshot.last_event_age_ms,
        snapshot.max_event_gap_ms,
    );
}
