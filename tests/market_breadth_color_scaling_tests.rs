//! Category: Performance + Integration.

use std::{fs, hint::black_box, path::PathBuf, time::Instant};

use ratatui::style::Color;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rgb(color: Color) -> (u8, u8, u8) {
    let Color::Rgb(red, green, blue) = color else {
        panic!("expected RGB color, got {color:?}")
    };
    (red, green, blue)
}

#[test]
fn gradient_terminal_evidence_covers_negative_neutral_and_positive_values() {
    let theme = moo_tui_core::tui::theme::active_theme();
    let samples = [-10.0, -7.0, -3.0, -0.5, 0.0, 0.5, 3.0, 7.0, 10.0];
    let evidence: Vec<_> = samples
        .into_iter()
        .map(|value| (value, rgb(theme.breadth_style(Some(value)).fg.unwrap())))
        .collect();
    println!("market-breadth-gradient={evidence:?}");

    assert_eq!(evidence[0].1, rgb(theme.breadth_negative));
    assert_eq!(evidence[4].1, rgb(theme.breadth_neutral));
    assert_eq!(evidence[8].1, rgb(theme.breadth_positive));
    assert!(evidence.windows(2).all(|pair| pair[0].1 != pair[1].1));
}

#[test]
fn interpolation_is_continuous_not_a_fixed_bucket_ladder() {
    let theme = moo_tui_core::tui::theme::active_theme();
    for (left, right) in [
        (0.1, 0.2),
        (1.0, 1.1),
        (4.9, 5.0),
        (-0.1, -0.2),
        (-4.9, -5.0),
    ] {
        assert_ne!(
            theme.breadth_style(Some(left)).fg,
            theme.breadth_style(Some(right)).fg,
            "adjacent magnitudes {left} and {right} collapsed into a fixed bucket"
        );
    }
}

#[test]
fn scale_limit_and_interpolation_formula_are_explicit() {
    let renderer =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render_market_breadth.rs"))
            .unwrap();
    let theme = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/theme.rs")).unwrap();
    assert!(renderer.contains("BREADTH_COLOR_SCALE_LIMIT_PERCENT: f64 = 10.0"));
    assert!(theme.contains("(value.abs() / 10.0).clamp(0.0, 1.0)"));
    assert!(theme.contains("interpolate_rgb(self.breadth_neutral, endpoint, intensity)"));
    assert!(!renderer.contains("BreadthIntensity"));
}

#[test]
fn data_subscription_and_ipc_surfaces_are_unchanged() {
    let renderer =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render_market_breadth.rs"))
            .unwrap();
    assert!(!renderer.contains("IpcRequest"));
    assert!(!renderer.contains("OpenD"));
    assert!(!renderer.contains("subscribe"));

    let registry = fs::read_to_string(root().join("docs/ipc_contract_registry.toml")).unwrap();
    // R7, S2, and S7 add capability-gated bootstrap/snapshot surfaces; the
    // market-breadth renderer itself still owns no IPC surface.
    // B03 adds SubscribeEventsWithCapabilities request and EventsSubscribedWithCapabilities response.
    // v0.0.6/GOV-002 registers the static-metadata + canonical-candle contracts
    // (RefreshStaticMetadata/GetDaemonHello/GetCanonicalCompletedSeries, their
    // responses, and CanonicalCandleSnapshot/Update events).
    assert_eq!(registry.matches("[[requests]]").count(), 50);
    assert_eq!(registry.matches("[[responses]]").count(), 52);
    assert_eq!(registry.matches("[[events]]").count(), 17);
}

#[test]
fn color_scaling_stays_within_render_hot_path_budget() {
    const ITERATIONS: u32 = 500_000;
    let theme = moo_tui_core::tui::theme::active_theme();
    let started = Instant::now();
    for index in 0..ITERATIONS {
        let value = (index % 20_001) as f64 / 1_000.0 - 10.0;
        black_box(theme.breadth_style(Some(value)));
    }
    let elapsed = started.elapsed();
    let average_ns = elapsed.as_nanos() / ITERATIONS as u128;
    println!(
        "market-breadth-gradient-performance iterations={ITERATIONS} elapsed_us={} average_ns={average_ns}",
        elapsed.as_micros()
    );
    assert!(
        average_ns < 2_000,
        "gradient style average {average_ns}ns exceeded 2us"
    );
}

#[test]
fn visual_evidence_svg_is_current() {
    let document =
        fs::read_to_string(root().join("docs/market-breadth-color-scaling.svg")).unwrap();
    for marker in [
        "Phase-034 Market Breadth Dynamic Color Scaling",
        "BEFORE — fixed 4-level buckets",
        "AFTER — continuous interpolation",
        "#eef0f2",
        "#00844e",
        "#c42c3e",
    ] {
        assert!(
            document.contains(marker),
            "missing visual evidence marker: {marker}"
        );
    }
}

#[test]
fn theme_documentation_declares_neutral_endpoints_and_clamping() {
    let document = fs::read_to_string(root().join("docs/tui-theme.md")).unwrap();
    for marker in [
        "continuous magnitude gradient",
        "Exactly 0% is near-white neutral",
        "clamp(abs(percent) / 10, 0, 1)",
        "without fixed buckets",
        "Limit and infinity ranges clamp",
    ] {
        assert!(document.contains(marker), "missing visual policy: {marker}");
    }
}
