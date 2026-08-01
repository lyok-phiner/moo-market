use crate::tui_rs_data::{CurveSnapshot, VisibleRange};

/// A mapped point in terminal coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MappedPoint {
    pub minute_index: u16,
    pub x: u16,
    pub y: u16,
    pub value: f64,
}

/// Viewport layout describing the terminal area for the curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportLayout {
    pub width: u16,
    pub height: u16,
}

/// Mapping configuration for transforming data coordinates to terminal coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoordinateMapper {
    pub value_min: f64,
    pub value_max: f64,
    pub value_range: f64,
}

impl CoordinateMapper {
    pub fn new(value_min: f64, value_max: f64) -> Self {
        let value_range = if (value_max - value_min).abs() < f64::EPSILON {
            1.0
        } else {
            value_max - value_min
        };
        Self {
            value_min,
            value_max,
            value_range,
        }
    }

    /// Map a data value to a terminal y-coordinate (0 = top, height-1 = bottom).
    pub fn map_y(&self, value: f64, viewport: ViewportLayout) -> u16 {
        if viewport.height == 0 {
            return 0;
        }
        let normalized = (value - self.value_min) / self.value_range;
        let y = ((1.0 - normalized) * (viewport.height - 1) as f64).round() as u16;
        y.min(viewport.height - 1)
    }

    /// Map a minute index to a terminal x-coordinate within a visible range.
    pub fn map_x(minute_index: u16, range: &VisibleRange, viewport: ViewportLayout) -> u16 {
        if range.len() <= 1 || viewport.width == 0 {
            return 0;
        }
        let normalized = (minute_index - range.start_minute) as f64 / (range.len() - 1) as f64;
        let x = (normalized * (viewport.width - 1) as f64).round() as u16;
        x.min(viewport.width - 1)
    }
}

/// Full curve layout with all computed mapping data.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveLayout {
    pub snapshot: CurveSnapshot,
    pub viewport: ViewportLayout,
    pub mapper: CoordinateMapper,
    pub points: Vec<MappedPoint>,
}

impl CurveLayout {
    /// Build a CurveLayout from a snapshot and viewport.
    pub fn from_snapshot(snapshot: CurveSnapshot, viewport: ViewportLayout) -> Self {
        let value_min = snapshot.min_value.unwrap_or(0.0);
        let value_max = snapshot.max_value.unwrap_or(0.0);
        let mapper = CoordinateMapper::new(value_min, value_max);
        let range = snapshot.range;

        let points: Vec<MappedPoint> = snapshot
            .samples
            .iter()
            .enumerate()
            .filter_map(|(i, sample)| {
                let minute_index = range.start_minute + i as u16;
                if let Some(ref s) = sample {
                    s.value.map(|val| {
                        let x = CoordinateMapper::map_x(minute_index, &range, viewport);
                        let y = mapper.map_y(val.as_decimal(), viewport);
                        MappedPoint {
                            minute_index,
                            x,
                            y,
                            value: val.as_decimal(),
                        }
                    })
                } else {
                    None
                }
            })
            .collect();

        Self {
            snapshot,
            viewport,
            mapper,
            points,
        }
    }

    pub fn point_count(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rs_store::RSStore;
    use moo_domain::{MinuteIndex, RS1mSample, RS1mSampleStatus, Rs1mValue, Symbol, UtcMillis};

    fn make_store() -> RSStore {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let bench = Symbol::parse("QQQ").unwrap();

        for i in 0..10u16 {
            let minute = MinuteIndex::try_new(i).unwrap();
            let val = if i % 2 == 0 { 0.010 } else { -0.005 };
            store.insert_sample(
                sym.clone(),
                minute,
                RS1mSample {
                    symbol: sym.clone(),
                    benchmark: bench.clone(),
                    minute_ts: UtcMillis::from_unix_millis(i as i64 * 60_000),
                    value: Some(Rs1mValue::try_new(val).unwrap()),
                    symbol_return: Some(val),
                    benchmark_return: Some(0.0),
                    status: RS1mSampleStatus::Valid,
                    quality: Default::default(),
                },
            );
        }
        store
    }

    #[test]
    fn full_session_mapping() {
        let store = make_store();
        let provider = crate::tui_rs_data::RSCurveDataProvider::new(store);
        let snapshot = provider.query_full(&Symbol::parse("AAPL").unwrap());
        let viewport = ViewportLayout {
            width: 80,
            height: 20,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);

        assert_eq!(layout.viewport, viewport);
        assert_eq!(layout.point_count(), 10);
        assert!(!layout.is_empty());
    }

    #[test]
    fn viewport_mapping() {
        let store = make_store();
        let provider = crate::tui_rs_data::RSCurveDataProvider::new(store);
        let range = VisibleRange::new(2, 5);
        let snapshot = provider.query(&Symbol::parse("AAPL").unwrap(), range);
        let viewport = ViewportLayout {
            width: 40,
            height: 10,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);

        // Only minutes 2-5 have data (min 3 doesn't but should be None)
        // Actually minutes 2 and 4 are even → have data, 3 and 5 are odd → have data
        // Wait - the test uses i%2==0 for 0.010 and else for -0.005
        // So even minutes (0,2,4,6,8) = 0.010, odd minutes (1,3,5,7,9) = -0.005
        // In range 2-5: minute 2=0.010, 3=-0.005, 4=0.010, 5=-0.005
        assert_eq!(layout.point_count(), 4);
        assert!(layout.mapper.value_range > 0.0);
    }

    #[test]
    fn constant_values() {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let bench = Symbol::parse("QQQ").unwrap();

        for i in 0..5u16 {
            let minute = MinuteIndex::try_new(i).unwrap();
            store.insert_sample(
                sym.clone(),
                minute,
                RS1mSample {
                    symbol: sym.clone(),
                    benchmark: bench.clone(),
                    minute_ts: UtcMillis::from_unix_millis(i as i64 * 60_000),
                    value: Some(Rs1mValue::try_new(0.005).unwrap()),
                    symbol_return: Some(0.005),
                    benchmark_return: Some(0.0),
                    status: RS1mSampleStatus::Valid,
                    quality: Default::default(),
                },
            );
        }

        let provider = crate::tui_rs_data::RSCurveDataProvider::new(store);
        let snapshot = provider.query_full(&sym);
        let viewport = ViewportLayout {
            width: 50,
            height: 15,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);

        // All points should map to the same y (center)
        assert_eq!(layout.point_count(), 5);
        // With constant values, range defaults to 1.0, so 0.005 maps to
        // y = (1 - (0.005-0.005)/1.0) * 14 = 14
        assert_eq!(layout.points[0].y, 14);
    }

    #[test]
    fn negative_values() {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let bench = Symbol::parse("QQQ").unwrap();

        store.insert_sample(
            sym.clone(),
            MinuteIndex::try_new(0).unwrap(),
            RS1mSample {
                symbol: sym.clone(),
                benchmark: bench.clone(),
                minute_ts: UtcMillis::from_unix_millis(0),
                value: Some(Rs1mValue::try_new(-0.020).unwrap()),
                symbol_return: Some(-0.020),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
        );
        store.insert_sample(
            sym.clone(),
            MinuteIndex::try_new(1).unwrap(),
            RS1mSample {
                symbol: sym.clone(),
                benchmark: bench.clone(),
                minute_ts: UtcMillis::from_unix_millis(60_000),
                value: Some(Rs1mValue::try_new(0.010).unwrap()),
                symbol_return: Some(0.010),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
        );

        let provider = crate::tui_rs_data::RSCurveDataProvider::new(store);
        let snapshot = provider.query_full(&sym);
        let viewport = ViewportLayout {
            width: 80,
            height: 10,
        };
        let layout = CurveLayout::from_snapshot(snapshot, viewport);

        assert_eq!(layout.point_count(), 2);
        // value_range = 0.010 - (-0.020) = 0.030
        // -0.020 → y = (1 - (-0.020 - (-0.020))/0.030) * 9 = 9 (bottom)
        // 0.010 → y = (1 - (0.010 - (-0.020))/0.030) * 9 = (1 - 1) * 9 = 0 (top)
        assert_eq!(layout.points[0].y, 9); // -0.020 → bottom
        assert_eq!(layout.points[1].y, 0); // 0.010 → top
    }

    #[test]
    fn deterministic_coordinates() {
        let store = make_store();
        let provider = crate::tui_rs_data::RSCurveDataProvider::new(store);
        let snapshot = provider.query_full(&Symbol::parse("AAPL").unwrap());
        let viewport = ViewportLayout {
            width: 80,
            height: 20,
        };

        let layout1 = CurveLayout::from_snapshot(snapshot.clone(), viewport);
        let layout2 = CurveLayout::from_snapshot(snapshot, viewport);

        assert_eq!(layout1.points, layout2.points);
    }

    #[test]
    fn coordinate_mapper_edge_cases() {
        let mapper = CoordinateMapper::new(0.0, 10.0);
        let vp = ViewportLayout {
            width: 100,
            height: 10,
        };

        // value=0 → y=9 (bottom), value=10 → y=0 (top)
        assert_eq!(mapper.map_y(0.0, vp), 9);
        assert_eq!(mapper.map_y(10.0, vp), 0);
        assert_eq!(mapper.map_y(5.0, vp), 5); // midpoint rounds up

        // Single-value range falls back to 1.0, so value maps to bottom (y=height-1)
        let mapper2 = CoordinateMapper::new(5.0, 5.0);
        assert_eq!(mapper2.map_y(5.0, vp), 9);
    }
}
