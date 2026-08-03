use std::time::Instant;

use moo::ipc::{IpcCodec, IpcMessage, IpcRequest, JsonIpcCodec};
use moo_tui_core::tui::{app::App, ipc::TuiIpcClient};
use ratatui::{backend::TestBackend, Terminal};
use serde::Serialize;

#[derive(Serialize)]
struct Distribution {
    samples: usize,
    median: u64,
    p95: u64,
    maximum: u64,
}

#[derive(Serialize)]
struct BenchmarkOutput {
    schema_version: u32,
    workload: Workload,
    startup_first_frame: Distribution,
    frame_render: Distribution,
    ipc_round_trip_ns: Distribution,
}

#[derive(Serialize)]
struct Workload {
    terminal_width: u16,
    terminal_height: u16,
    render_draws: usize,
    ipc_round_trips: usize,
}

fn distribution(mut samples: Vec<u64>) -> Distribution {
    samples.sort_unstable();
    let percentile = |numerator: usize, denominator: usize| {
        let index = ((samples.len() - 1) * numerator).div_ceil(denominator);
        samples[index]
    };
    Distribution {
        samples: samples.len(),
        median: percentile(1, 2),
        p95: percentile(95, 100),
        maximum: *samples.last().expect("benchmark has samples"),
    }
}

fn main() {
    const WIDTH: u16 = 160;
    const HEIGHT: u16 = 48;
    const RENDER_DRAWS: usize = 300;
    const IPC_ROUND_TRIPS: usize = 2_000;

    let app = App::new(TuiIpcClient::new("/tmp/performance-baseline-missing.sock"));
    let backend = TestBackend::new(WIDTH, HEIGHT);
    let mut terminal = Terminal::new(backend).expect("test terminal");

    let started = Instant::now();
    terminal
        .draw(|frame| moo_tui_core::tui::render::draw(frame, &app))
        .expect("initial frame");
    let startup_first_frame = distribution(vec![started.elapsed().as_micros() as u64]);

    let mut render_samples = Vec::with_capacity(RENDER_DRAWS);
    for _ in 0..RENDER_DRAWS {
        let started = Instant::now();
        terminal
            .draw(|frame| moo_tui_core::tui::render::draw(frame, &app))
            .expect("representative frame");
        render_samples.push(started.elapsed().as_micros() as u64);
    }

    let codec = JsonIpcCodec;
    let request = IpcMessage::Request(IpcRequest::GetStatus {
        request_id: Some(42),
    });
    let mut ipc_samples = Vec::with_capacity(IPC_ROUND_TRIPS);
    for _ in 0..IPC_ROUND_TRIPS {
        let started = Instant::now();
        let bytes = codec.encode(&request).expect("encode request");
        let decoded = codec.decode(&bytes).expect("decode request");
        assert_eq!(decoded, request);
        ipc_samples.push(started.elapsed().as_nanos() as u64);
    }

    let output = BenchmarkOutput {
        schema_version: 1,
        workload: Workload {
            terminal_width: WIDTH,
            terminal_height: HEIGHT,
            render_draws: RENDER_DRAWS,
            ipc_round_trips: IPC_ROUND_TRIPS,
        },
        startup_first_frame,
        frame_render: distribution(render_samples),
        ipc_round_trip_ns: distribution(ipc_samples),
    };
    println!(
        "{}",
        serde_json::to_string(&output).expect("serialize benchmark output")
    );
}
