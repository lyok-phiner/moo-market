#[test]
fn watchlist_column_priority_is_last_change_symbol_then_rs() {
    let source = include_str!("render.rs");
    let header_start = source.find("let mut header_cells = vec![").unwrap();
    let header = &source[header_start..source.find("let header =").unwrap()];
    assert!(header.contains("Cell::from(\"Last\")"));
    assert!(header.contains("Cell::from(\"Change%\")"));
    assert!(header.contains("Cell::from(\"Symbol\")"));
    assert!(header.find("Cell::from(\"Last\")") < header.find("Cell::from(\"Change%\")"));
    assert!(header.find("Cell::from(\"Change%\")") < header.find("Cell::from(\"Symbol\")"));
    assert!(header.contains("header_cells.extend(rs_columns.iter()"));
}

#[test]
fn watchlist_constraints_match_the_display_priority() {
    let source = include_str!("render.rs");
    let constraints_start = source.find("let mut constraints = vec![").unwrap();
    let constraints = &source[constraints_start..source.find("constraints.extend(").unwrap()];
    assert!(
        constraints.find("Constraint::Length(LAST_WIDTH as u16)")
            < constraints.find("Constraint::Length(CHANGE_RATE_WIDTH as u16)")
    );
    assert!(
        constraints.find("Constraint::Length(CHANGE_RATE_WIDTH as u16)")
            < constraints.find("Constraint::Min(SYMBOL_MIN_WIDTH)")
    );
}

#[test]
fn watchlist_density_keeps_symbol_flexible_after_compact_market_columns() {
    let layout = include_str!("render_layout.rs");
    assert!(layout.contains("pub(super) const LAST_WIDTH: usize = 9;"));
    assert!(layout.contains("pub(super) const CHANGE_RATE_WIDTH: usize = 9;"));
    assert!(layout.contains("pub(super) const SYMBOL_MIN_WIDTH: u16 = 16;"));
    assert!(layout.contains("const fn required_watchlist_width"));
}
