use std::{thread, time::Duration};

use super::{app::App, ipc::TuiIpcClient};

pub fn run_live_probe(client: TuiIpcClient, group: Option<String>) -> Result<(), String> {
    let load = client.load_watchlist_membership(group.clone(), std::time::Duration::from_secs(30));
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

pub fn run_live_soak(
    client: TuiIpcClient,
    group: Option<String>,
    total_seconds: u64,
) -> Result<(), String> {
    let load = client.load_watchlist_membership(group.clone(), std::time::Duration::from_secs(30));
    let mut app = App::new(client);
    app.apply_membership_result(load, group);

    let start = std::time::Instant::now();
    let report_interval = Duration::from_secs(5);
    let mut next_report = start + report_interval;
    let deadline = start + Duration::from_secs(total_seconds);

    eprintln!(
        "live-soak: running for {total_seconds}s, reporting every {}s",
        report_interval.as_secs()
    );

    while std::time::Instant::now() < deadline {
        app.drain_live_updates_for_probe();
        let now = std::time::Instant::now();
        if now >= next_report {
            let snapshot = app.live_event_diagnostics_snapshot();
            let elapsed = now.saturating_duration_since(start).as_secs();
            eprintln!(
                "live-soak t={elapsed}s: events={} reconnects={} non_monotonic={} health={} \
                 last_age_ms={:?} max_gap_ms={:?} stall_count={} recovery_attempts={}",
                snapshot.total_symbol_updates,
                snapshot.reconnect_count,
                snapshot.non_monotonic_updates,
                snapshot.health.as_str(),
                snapshot.last_event_age_ms,
                snapshot.max_event_gap_ms,
                snapshot.stall_count,
                snapshot.recovery_attempt_count,
            );
            next_report = now + report_interval;
        }
        thread::sleep(Duration::from_millis(100));
    }

    let snapshot = app.live_event_diagnostics_snapshot();
    println!(
        "live-soak complete: events={} reconnects={} non_monotonic={} health={} \
         last_age_ms={:?} max_gap_ms={:?} stall_count={} recovery_attempts={}",
        snapshot.total_symbol_updates,
        snapshot.reconnect_count,
        snapshot.non_monotonic_updates,
        snapshot.health.as_str(),
        snapshot.last_event_age_ms,
        snapshot.max_event_gap_ms,
        snapshot.stall_count,
        snapshot.recovery_attempt_count,
    );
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
