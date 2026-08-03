use moo_tui_core::curve::{
    CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries, Sampler, SessionDate, SessionMinute,
    UnicodeRenderer, Viewport,
};

fn meta() -> CurveMetadata {
    CurveMetadata {
        symbol: "SNAP".into(),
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

fn make_series(points: Vec<CurvePoint>) -> CurveSeries {
    CurveSeries::new(meta(), points).unwrap()
}

fn check_snapshot(name: &str, series: &CurveSeries) {
    let path = format!(
        "{}/tests/snapshots/{}.txt",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let vp = Viewport::auto().map(series);
    let screen = Sampler.sample(&vp, 80);
    let buf = UnicodeRenderer.render(&screen, 20);
    let output: String = buf
        .rows
        .iter()
        .map(|r| {
            format!(
                "{}
",
                r.0
            )
        })
        .collect();
    if std::path::Path::new(&path).exists() {
        let existing = std::fs::read_to_string(&path).unwrap();
        assert_eq!(existing, output, "Snapshot {} changed", name);
    } else {
        std::fs::write(&path, &output).unwrap();
        panic!("Snapshot {} created", name);
    }
}

#[test]
fn snap_bull() {
    let pts: Vec<_> = (0..390)
        .map(|i| pt(i, -0.010 + i as f64 * 0.0001))
        .collect();
    check_snapshot("snap_bull", &make_series(pts));
}
#[test]
fn snap_bear() {
    let pts: Vec<_> = (0..390).map(|i| pt(i, 0.020 - i as f64 * 0.0001)).collect();
    check_snapshot("snap_bear", &make_series(pts));
}
#[test]
fn snap_flat() {
    let pts: Vec<_> = (0..390).map(|i| pt(i, 0.005)).collect();
    check_snapshot("snap_flat", &make_series(pts));
}
#[test]
fn snap_gap() {
    let mut pts = Vec::new();
    for i in 0..390u16 {
        if (100..=120).contains(&i) {
            pts.push(CurvePoint::missing(
                i,
                SessionMinute(i),
                CurvePointStatus::NotAvailableYet,
            ));
        } else {
            pts.push(pt(i, (i as f64 * 0.0001).sin() * 0.01));
        }
    }
    check_snapshot("snap_gap", &make_series(pts));
}
