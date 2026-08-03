#[path = "../../support/mod.rs"]
mod support;

use ratatui::layout::Rect;

#[test]
fn production_layout_investigation_matches_required_tree() {
    let area = Rect::new(0, 0, 120, 30);
    let layout = moo_tui_core::tui::watchlist_charts::layout::compute_chart_panel_layout(area, 24);
    assert_eq!(layout.header.height, 3);
    assert_eq!(layout.rows.len(), 4);
    for row in layout.rows {
        assert_eq!(row.info.y, row.rs_chart.y);
        assert_eq!(row.info.y, row.intraday_chart.y);
        assert_eq!(row.info.height, row.rs_chart.height);
        assert_eq!(row.info.height, row.intraday_chart.height);
    }
}

#[test]
fn top4_rects_preserve_one_intraday_target_per_row() {
    let layout = moo_tui_core::tui::watchlist_charts::layout::compute_chart_panel_layout(
        Rect::new(5, 2, 160, 40),
        24,
    );
    let targets = layout
        .rows
        .iter()
        .map(|row| row.intraday_chart)
        .collect::<Vec<_>>();
    assert_eq!(targets.len(), 4);
    for pair in targets.windows(2) {
        assert!(pair[0].y + pair[0].height <= pair[1].y);
    }
    assert!(targets
        .iter()
        .all(|target| target.width > 0 && target.height > 0));
}

#[test]
fn responsive_layouts_keep_intraday_inside_watchlist_rows() {
    for (width, height) in [(80, 24), (120, 30), (160, 40)] {
        let layout = moo_tui_core::tui::watchlist_charts::layout::compute_chart_panel_layout(
            Rect::new(0, 0, width, height),
            24,
        );
        assert!(layout
            .rows
            .iter()
            .all(|row| row.intraday_chart.y >= layout.header.y + layout.header.height));
        assert!(layout
            .rows
            .iter()
            .all(|row| row.intraday_chart.x + row.intraday_chart.width <= width));
    }
}
