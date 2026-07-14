use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::{Security, WatchlistMoveDirection, WatchlistReorderResult};

#[derive(Debug, Clone)]
pub(super) struct ReorderCommand {
    pub request_id: u64,
    pub mutation_id: u64,
    pub base_membership_generation: u64,
    pub base_connection_generation: u64,
    pub socket_path: String,
    pub group_name: String,
    pub security: Security,
    pub direction: WatchlistMoveDirection,
}

#[derive(Debug, Clone)]
pub(super) struct PendingReorder {
    pub request_id: u64,
    pub mutation_id: u64,
    pub base_membership_generation: u64,
    pub base_connection_generation: u64,
    pub security: Security,
    pub base_order: Vec<Security>,
    pub target_order: Vec<Security>,
    pub started_at: Instant,
}

#[derive(Debug)]
pub(super) struct ReorderOutcome {
    pub request_id: u64,
    pub result: Result<WatchlistReorderResult, String>,
    pub duration: Duration,
}

pub(super) fn start_worker() -> (mpsc::Sender<ReorderCommand>, mpsc::Receiver<ReorderOutcome>) {
    let (command_tx, command_rx) = mpsc::channel::<ReorderCommand>();
    let (outcome_tx, outcome_rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(command) = command_rx.recv() {
            let started = Instant::now();
            let client = crate::tui::ipc::TuiIpcClient::new(command.socket_path);
            let result = client.move_watchlist_item(
                command.mutation_id,
                command.base_membership_generation,
                command.base_connection_generation,
                &command.group_name,
                command.security,
                command.direction,
            );
            if outcome_tx
                .send(ReorderOutcome {
                    request_id: command.request_id,
                    result,
                    duration: started.elapsed(),
                })
                .is_err()
            {
                break;
            }
        }
    });
    (command_tx, outcome_rx)
}
