//! Focused async graphics runtime tests.

#[cfg(test)]
mod tests {
    use super::super::palette::ChartTheme;
    use super::super::rasterizer::ChartPixelPoint;
    use super::super::runtime::GraphicsRuntime;
    use std::thread;
    use std::time::Duration;

    fn points() -> Vec<ChartPixelPoint> {
        (0..60)
            .map(|i| ChartPixelPoint {
                session_index: i as u16,
                price: 100.0 + i as f64 * 0.1,
            })
            .collect()
    }

    #[test]
    fn worker_produces_ready_rgba_for_fixture_points() {
        let mut runtime = GraphicsRuntime::new();
        let points = points();
        assert!(
            runtime.request_render(0, "FIXTURE", 1, &points, None, 20, 8, 440, 140, 390, 20260726)
        );
        for _ in 0..100 {
            if runtime.poll_results() > 0 {
                let (key, frame) = runtime.ready_frame(0).expect("ready frame");
                assert_eq!(key.symbol, "FIXTURE");
                assert_eq!(frame.point_count, 60);
                assert!(frame
                    .rgba
                    .pixels()
                    .any(|pixel| pixel[3] > 0 && *pixel != ChartTheme::dark().background));
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!("graphics worker did not return a result");
    }
}
