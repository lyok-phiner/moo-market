use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::{
    tui::ipc::{TuiIpcClient, TuiMembershipResult},
    MarketBreadthSnapshot, PeriodRankResult, Security, UsIndustryDirectionalRankings,
};

#[derive(Debug)]
pub(crate) enum StartupEvent {
    Membership(Box<Result<TuiMembershipResult, String>>),
    Rank(Result<PeriodRankResult, String>),
    Breadth(Result<MarketBreadthSnapshot, String>),
    Industry(Result<UsIndustryDirectionalRankings, String>),
    EtfMembership(Result<Vec<Security>, String>),
    Complete,
}

#[derive(Debug)]
pub(crate) struct StartupWorker {
    generation: u64,
    rx: mpsc::Receiver<StartupEvent>,
}

impl StartupWorker {
    pub(crate) fn start(generation: u64, client: TuiIpcClient, group: Option<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let started = Instant::now();
            let membership = client.load_watchlist_membership(group);
            let failed = membership.is_err();
            let _ = tx.send(StartupEvent::Membership(Box::new(membership)));
            if failed {
                let _ = tx.send(StartupEvent::Complete);
                record_timing("startup_attempt_failed", started, "background_ipc_wait");
                return;
            }
            let _ = tx.send(StartupEvent::Rank(client.load_us_five_minute_gainers()));
            let _ = tx.send(StartupEvent::Breadth(client.load_market_breadth()));
            let _ = tx.send(StartupEvent::Industry(client.load_us_industry_movers()));
            let etf = client
                .load_watchlist_membership(Some("ETF".to_string()))
                .map(|result| {
                    result
                        .watchlist
                        .groups
                        .into_iter()
                        .flat_map(|group| group.symbols.into_iter().map(|view| view.symbol))
                        .collect()
                });
            let _ = tx.send(StartupEvent::EtfMembership(etf));
            let _ = tx.send(StartupEvent::Complete);
            crate::performance::record(
                crate::performance::Metric::StartupDataReady,
                started.elapsed(),
            );
            record_timing("startup_data_ready", started, "background_ipc_wait");
            tracing::info!(
                generation,
                elapsed_ms = started.elapsed().as_millis(),
                wait_kind = "background_ipc_wait",
                "TUI startup data load completed"
            );
        });
        Self { generation, rx }
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn try_recv(&self) -> Result<StartupEvent, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

pub fn retry_delay(attempt: u32) -> Duration {
    const INITIAL: Duration = Duration::from_millis(250);
    const MAXIMUM: Duration = Duration::from_secs(8);
    let shift = attempt.saturating_sub(1).min(5);
    INITIAL.saturating_mul(1_u32 << shift).min(MAXIMUM)
}

pub(crate) fn record_timing(stage: &str, started: Instant, wait_kind: &str) {
    if std::env::var_os("MOO_STARTUP_TIMING").is_some() {
        eprintln!(
            "MOO_STARTUP stage={stage} elapsed_ms={} wait_kind={wait_kind}",
            started.elapsed().as_millis()
        );
    }
}
