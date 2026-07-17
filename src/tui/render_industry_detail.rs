use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use crate::tui::theme::{BorderRole, SelectionRole, StatusRole, SurfaceRole, TextRole};
use crate::{
    api::{IndustryConstituentQuote, IndustryDetailResult},
    tui::{
        app::App,
        model::{IndustryDetailFocus, IndustryDetailLoadState},
    },
};

const TOP_MOVERS_NORMAL_HEIGHT: u16 = 24;
const CONSTITUENT_SYMBOL_WIDTH: u16 = 12;
const PRICE_WIDTH: u16 = 12;
const CHANGE_WIDTH: u16 = 11;

pub(super) fn render_industry_detail_page(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let outer = Block::default()
        .title(
            ratatui::text::Line::from("Industry Detail")
                .style(app.theme().text_style(TextRole::Title)),
        )
        .borders(Borders::ALL)
        .border_style(app.theme().border_style(BorderRole::Focused));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);
    let Some(state) = &app.industry_detail else {
        frame.render_widget(
            Paragraph::new("Industry detail unavailable")
                .style(app.theme().status_style(StatusRole::Error)),
            inner,
        );
        return;
    };
    match &state.load_state {
        IndustryDetailLoadState::Loading => frame.render_widget(
            Paragraph::new(format!(
                "{}\nCode: {}\n\nLoading industry details...\n\nEsc/q Back",
                state.industry_name, state.industry_code
            ))
            .style(app.theme().text_style(TextRole::Primary)),
            inner,
        ),
        IndustryDetailLoadState::Error(error) => frame.render_widget(
            Paragraph::new(format!(
                "{}\nCode: {}\n\nIndustry detail unavailable: {error}\n\nEsc/q Back",
                state.industry_name, state.industry_code
            ))
            .style(app.theme().status_style(StatusRole::Error)),
            inner,
        ),
        IndustryDetailLoadState::Loaded(result) => render_loaded(frame, app, inner, result),
    }
}

fn render_loaded(frame: &mut Frame<'_>, app: &App, area: Rect, result: &IndustryDetailResult) {
    let chunks = detail_layout(area);
    render_header(frame, app, chunks[0], chunks[1], result);
    render_top_movers(frame, app, chunks[2], result);
    render_constituents(frame, app, chunks[3], result);
    let state = app.industry_detail.as_ref().expect("loaded detail state");
    let mut footer =
        "Tab Focus  ↑/↓ Move  PgUp/PgDn Page Constituents  z Add Selected  d Refresh  Esc/q Back"
            .to_string();
    if state.is_refreshing {
        footer.push_str("  Refreshing...");
    }
    if result.stale {
        footer.push_str("  STALE");
    }
    if let Some(error) = &result.refresh_error {
        footer.push_str("  ");
        footer.push_str(&truncate_name(error, 80));
    }
    let footer_style = if result.stale {
        app.theme().status_style(StatusRole::Warning)
    } else {
        app.theme().text_style(TextRole::Secondary)
    };
    frame.render_widget(Paragraph::new(footer).style(footer_style), chunks[4]);
}

fn detail_layout(area: Rect) -> std::rc::Rc<[Rect]> {
    let fixed = 2 + 2 + 1;
    let available = area.height.saturating_sub(fixed);
    let top_height = if available >= TOP_MOVERS_NORMAL_HEIGHT + 4 {
        TOP_MOVERS_NORMAL_HEIGHT
    } else {
        available.saturating_sub(3).min(TOP_MOVERS_NORMAL_HEIGHT)
    };
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(top_height),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(area)
}

fn render_header(
    frame: &mut Frame<'_>,
    app: &App,
    header_area: Rect,
    summary_area: Rect,
    result: &IndustryDetailResult,
) {
    let change = format_optional_change(result.change_pct);
    let stale = if result.stale { "  STALE" } else { "" };
    frame.render_widget(
        Paragraph::new(format!(
            "{}  [{}]  {}{}",
            result.industry_name, result.industry_code, change, stale
        ))
        .style(app.theme().change_style(result.change_pct)),
        header_area,
    );
    let summary = format!(
        "Change: {change}  Up: {}  Down: {}  Flat: {}  Valid: {}  Total: {}",
        result.up_count,
        result.down_count,
        result.flat_count,
        result.valid_count,
        result.constituent_count
    );
    let updated = crate::tui::local_time::format_local_time(result.fetched_at);
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(summary_area);
    frame.render_widget(
        Paragraph::new(summary).style(app.theme().text_style(TextRole::Primary)),
        columns[0],
    );
    frame.render_widget(
        Paragraph::new(format!("Last Updated: {updated}"))
            .style(app.theme().text_style(TextRole::Secondary)),
        columns[1],
    );
    frame.render_widget(
        Paragraph::new("").block(Block::default().borders(Borders::BOTTOM)),
        summary_area,
    );
}

fn render_top_movers(frame: &mut Frame<'_>, app: &App, area: Rect, result: &IndustryDetailResult) {
    let state = app.industry_detail.as_ref().expect("loaded detail state");
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);
    render_mover_table(
        frame,
        app,
        columns[0],
        "Top Gainers",
        &result.top_gainers,
        state.selected_gainer_index,
        state.detail_focus == IndustryDetailFocus::Gainers,
    );
    render_mover_table(
        frame,
        app,
        columns[1],
        "Top Losers",
        &result.top_losers,
        state.selected_loser_index,
        state.detail_focus == IndustryDetailFocus::Losers,
    );
}

fn render_mover_table(
    frame: &mut Frame<'_>,
    app: &App,
    area: Rect,
    title: &str,
    entries: &[IndustryConstituentQuote],
    selected_index: Option<usize>,
    focused: bool,
) {
    let block = Block::default()
        .title(ratatui::text::Line::from(title).style(if focused {
            app.theme().text_style(TextRole::Title)
        } else {
            app.theme().text_style(TextRole::Secondary)
        }))
        .borders(Borders::ALL)
        .border_style(detail_border_style(app, focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if entries.is_empty() {
        frame.render_widget(
            Paragraph::new("No securities").style(app.theme().text_style(TextRole::Secondary)),
            inner,
        );
        return;
    }
    let visible = inner.height.saturating_sub(1) as usize;
    let rows = entries
        .iter()
        .take(visible)
        .enumerate()
        .map(|(index, entry)| {
            let selected = selected_index == Some(index);
            let row_style = if selected && focused {
                app.theme().selection_style(SelectionRole::Row)
            } else if selected {
                app.theme().surface_style(SurfaceRole::Panel)
            } else {
                app.theme().text_style(TextRole::Primary)
            };
            Row::new(vec![
                Cell::from(entry.symbol.as_str()).style(app.theme().text_style(TextRole::Symbol)),
                Cell::from(truncate_name(
                    &entry.name,
                    inner.width.saturating_sub(42).max(1) as usize,
                ))
                .style(app.theme().text_style(TextRole::Primary)),
                Cell::from(format_last(entry.last))
                    .style(app.theme().change_style(finite_change(entry.change_rate))),
                Cell::from(format_change(entry.change_rate))
                    .style(app.theme().change_style(finite_change(entry.change_rate))),
            ])
            .style(row_style)
        });
    let header = Row::new(vec!["Sym", "Name", "Last", "Chg%"])
        .style(app.theme().text_style(TextRole::Header));
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Length(10),
                Constraint::Min(5),
                Constraint::Length(10),
                Constraint::Length(10),
            ],
        )
        .header(header),
        inner,
    );
}

fn render_constituents(
    frame: &mut Frame<'_>,
    app: &App,
    area: Rect,
    result: &IndustryDetailResult,
) {
    let state = app.industry_detail.as_ref().expect("loaded detail state");
    let focused = state.detail_focus == IndustryDetailFocus::Constituents;
    let block = Block::default()
        .title(ratatui::text::Line::from("Constituents").style(if focused {
            app.theme().text_style(TextRole::Title)
        } else {
            app.theme().text_style(TextRole::Secondary)
        }))
        .borders(Borders::ALL)
        .border_style(detail_border_style(app, focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let visible_rows = inner.height.saturating_sub(1) as usize;
    app.set_industry_constituent_visible_rows(visible_rows);
    if result.constituents.is_empty() {
        frame.render_widget(
            Paragraph::new("No constituent securities returned for this industry")
                .style(app.theme().text_style(TextRole::Secondary)),
            inner,
        );
        return;
    }
    let max_offset = result
        .constituents
        .len()
        .saturating_sub(visible_rows.max(1));
    let mut offset = state.constituent_scroll_offset.min(max_offset);
    if let Some(selected) = state.selected_constituent_index {
        if selected < offset {
            offset = selected;
        } else if selected >= offset.saturating_add(visible_rows.max(1)) {
            offset = selected + 1 - visible_rows.max(1);
        }
        offset = offset.min(max_offset);
    }
    let rows = result
        .constituents
        .iter()
        .enumerate()
        .skip(offset)
        .take(visible_rows)
        .map(|(index, entry)| {
            let selected = state.selected_constituent_index == Some(index);
            let row_style = if selected && focused {
                app.theme().selection_style(SelectionRole::Row)
            } else if selected {
                app.theme().surface_style(SurfaceRole::Panel)
            } else {
                app.theme().text_style(TextRole::Primary)
            };
            Row::new(vec![
                Cell::from(entry.symbol.as_str()),
                Cell::from(truncate_name(
                    &entry.name,
                    inner
                        .width
                        .saturating_sub(CONSTITUENT_SYMBOL_WIDTH + PRICE_WIDTH + CHANGE_WIDTH + 3)
                        as usize,
                )),
                Cell::from(format_last(entry.last)),
                Cell::from(format_change(entry.change_rate)),
            ])
            .style(row_style)
        });
    let header = Row::new(vec!["Symbol", "Name", "Last", "Change %"])
        .style(app.theme().text_style(TextRole::Header));
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Length(CONSTITUENT_SYMBOL_WIDTH),
                Constraint::Min(1),
                Constraint::Length(PRICE_WIDTH),
                Constraint::Length(CHANGE_WIDTH),
            ],
        )
        .header(header),
        inner,
    );
}

fn detail_border_style(app: &App, focused: bool) -> Style {
    if focused {
        app.theme().border_style(BorderRole::Focused)
    } else {
        app.theme().border_style(BorderRole::Normal)
    }
}

fn truncate_name(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if value.chars().count() <= width {
        return value.to_string();
    }
    if width == 1 {
        return "…".into();
    }
    let mut result: String = value.chars().take(width - 1).collect();
    result.push('…');
    result
}

fn finite_change(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn format_optional_change(value: Option<f64>) -> String {
    value
        .filter(|value| value.is_finite())
        .map_or_else(|| "--".to_string(), format_change)
}

fn format_change(value: f64) -> String {
    if !value.is_finite() {
        "--".to_string()
    } else if value > 0.0 {
        format!("+{value:.2}%")
    } else {
        format!("{value:.2}%")
    }
}

fn format_last(value: f64) -> String {
    if !value.is_finite() {
        "--".to_string()
    } else if value.abs() < 1.0 {
        format!("{value:.4}")
    } else {
        format!("{value:.2}")
    }
}
