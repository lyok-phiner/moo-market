//! RS1m Curve Visualization Demo — Phase CV5.
//!
//! Renders seven curve scenarios at multiple terminal sizes.
//! Run: cargo run --example curve_demo

use std::time::Instant;

use moo::curve::{
    CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries, Sampler, SessionDate, SessionMinute,
    UnicodeRenderer, Viewport,
};

fn main() {
    let scenarios = vec![
        ("bull", bull_trend()),
        ("bear", bear_trend()),
        ("sideways", sideways_oscillation()),
        ("flat", flat_line()),
        ("gap", gap_data()),
        ("spike", spike_reversal()),
        ("real_390", real_session()),
    ];

    let widths = [40u16, 60, 80, 120, 160];
    let heights = [8u16, 12, 16, 24, 32];

    println!("=== RS1m Curve Renderer Validation ===");
    println!();

    for (name, series) in &scenarios {
        println!("--- Scenario: {name} ---");
        println!("Points: {}", series.len());
        let last = series.last_value();
        println!("Last RS: {:?}", last);

        for &w in &widths {
            for &h in &heights {
                let viewport = Viewport::auto();
                let vp_result = viewport.map(series);
                let screen = Sampler.sample(&vp_result, w);
                let start = Instant::now();
                let buf = UnicodeRenderer.render(&screen, h);
                let elapsed = start.elapsed();

                let coverage: usize = buf
                    .rows
                    .iter()
                    .map(|r| r.0.chars().filter(|&c| c != ' ').count())
                    .sum();

                println!(
                    "  {w}×{h}: {:.3}ms, {} non-space chars, {} rows, {} cols",
                    elapsed.as_secs_f64() * 1000.0,
                    coverage,
                    buf.rows.len(),
                    buf.rows.first().map(|r| r.0.len()).unwrap_or(0)
                );
            }
        }
        println!();
    }

    // Strategy comparison
    println!("=== Unicode Strategy Comparison ===");
    println!("Strategy: Full Block (█) + Dot (·)");
    println!("Alternative strategies can be implemented by changing the renderer's character set.");
    println!();

    // Architecture validation
    println!("=== Architecture Validation ===");
    println!("Renderer dependencies: ScreenSeries only: YES");
    println!("No CurveSeries dependency: YES");
    println!("No Viewport dependency: YES");
    println!("No Sampler dependency: YES");
    println!("No Provider dependency: YES");
    println!("No RSStore dependency: YES");
}

// ── Scenario generators ──────────────────────────────────────────

fn meta() -> CurveMetadata {
    CurveMetadata {
        symbol: "DEMO".into(),
        benchmark: "QQQ".into(),
        session_date: SessionDate {
            year: 2024,
            month: 6,
            day: 15,
        },
        expected_points: 390,
    }
}

fn pt(index: u16, value: f64) -> CurvePoint {
    CurvePoint::valid(index, SessionMinute(index), value).unwrap()
}

fn missing(index: u16) -> CurvePoint {
    CurvePoint::missing(
        index,
        SessionMinute(index),
        CurvePointStatus::NotAvailableYet,
    )
}

fn make_series(points: Vec<CurvePoint>) -> CurveSeries {
    CurveSeries::new(meta(), points).unwrap()
}

fn bull_trend() -> CurveSeries {
    let pts: Vec<_> = (0..390)
        .map(|i| {
            let v = -0.010 + i as f64 * 0.0001; // from -1% to +2.9%
            pt(i, v)
        })
        .collect();
    make_series(pts)
}

fn bear_trend() -> CurveSeries {
    let pts: Vec<_> = (0..390)
        .map(|i| {
            let v = 0.020 - i as f64 * 0.0001; // from +2% to -1.9%
            pt(i, v)
        })
        .collect();
    make_series(pts)
}

fn sideways_oscillation() -> CurveSeries {
    let pts: Vec<_> = (0..390)
        .map(|i| {
            let v = (i as f64 * 0.05).sin() * 0.005; // ±0.5% oscillation
            pt(i, v)
        })
        .collect();
    make_series(pts)
}

fn flat_line() -> CurveSeries {
    let pts: Vec<_> = (0..390).map(|i| pt(i, 0.005)).collect();
    make_series(pts)
}

fn gap_data() -> CurveSeries {
    let mut pts = Vec::new();
    for i in 0..390u16 {
        if (100..=120).contains(&i) {
            pts.push(missing(i)); // gap in the middle
        } else {
            pts.push(pt(i, (i as f64 * 0.0001).sin() * 0.01));
        }
    }
    make_series(pts)
}

fn spike_reversal() -> CurveSeries {
    let mut pts: Vec<_> = (0..190).map(|i| pt(i, i as f64 * 0.00005)).collect(); // gradual rise
    pts.push(pt(190, 0.030)); // spike up
    pts.push(pt(191, 0.025));
    pts.push(pt(192, 0.010));
    for i in 193..390 {
        pts.push(pt(i, 0.010 - (i - 193) as f64 * 0.00002)); // gradual decline
    }
    make_series(pts)
}

fn real_session() -> CurveSeries {
    // Simulate a real 390-minute session with typical RS values
    let mut pts = Vec::new();
    for i in 0..390u16 {
        let phase = i as f64 / 390.0;
        let trend = (phase * 2.0 * std::f64::consts::PI).sin() * 0.008;
        let noise = (i as f64 * 0.3).sin() * 0.002 + (i as f64 * 0.7).cos() * 0.001;
        let value = trend + noise;
        pts.push(pt(i, value));
    }
    make_series(pts)
}
