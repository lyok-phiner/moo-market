use ratatui::{
    layout::Constraint,
    text::Span,
    widgets::{Cell, Row, Table},
    Frame,
};

use crate::tui::model::MainPanelFocus;
use crate::tui::theme::{BorderRole, StatusRole, TextRole};
use crate::tui::{app::App, components::panel_block, formatter::format_signed_percent};

pub(crate) fn render_etf_market_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let state = &app.etf_market;
    let focused = app.main_panel_focus() == MainPanelFocus::EtfBenchmark;
    let total_etf = state.members.len();
    if total_etf == 0 {
        let block = panel_block(
            app.theme(),
            etf_title("ETF Benchmark (loading...)", focused, false),
            if focused {
                BorderRole::Focused
            } else {
                BorderRole::Normal
            },
        );
        let message = if focused {
            "Loading ETF group"
        } else {
            "Loading ETF group..."
        };
        frame.render_widget(
            ratatui::widgets::Paragraph::new(message)
                .style(app.theme().status_style(StatusRole::Pending))
                .block(block),
            area,
        );
        return;
    }
    let title = format!("ETF Benchmark ({total_etf})");
    let block = panel_block(
        app.theme(),
        etf_title(title, focused, true),
        if focused {
            BorderRole::Focused
        } else {
            BorderRole::Normal
        },
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = state.unified();
    if rows.is_empty() {
        let message = "No ETF quote data";
        frame.render_widget(
            ratatui::widgets::Paragraph::new(message)
                .style(app.theme().text_style(TextRole::Secondary)),
            inner,
        );
        return;
    }

    // R3MCOL-002 — no header row: all interior rows are data rows (capacity
    // grows by the former header row).
    let visible = inner.height as usize;
    let selected = state.selected_index_for_len(rows.len());

    // R3MCOL-001 — final Benchmark surface: Symbol | Change% | 3m%.
    // Last/Price and Name are deliberately not rendered on this surface.
    use crate::tui::presentation::rolling_3m::{format_rolling_3m, rolling_3m_style};

    const CHANGE_COL_W: usize = 9; // "+12.34%" + padding
    const R3M_COL_W: usize = 7; // "+1.23%" + padding

    // Very narrow panels: drop the 3m% column first (never the symbol).
    let r3m_visible = inner.width as usize >= R3M_COL_W + 8; // sym floor + chg col + r3m

    let table_rows = rows.iter().take(visible).enumerate().map(|(index, entry)| {
        let selected_row = selected == Some(index);
        let marker_span = Span::styled(
            crate::tui::presentation::selection::marker(selected_row, focused),
            app.theme()
                .selection_style(crate::tui::theme::SelectionRole::Marker),
        );
        let symbol_span = Span::styled(
            entry.symbol.as_str(),
            app.theme().text_style(TextRole::Symbol),
        );
        let change_span = Span::styled(
            format_signed_percent(entry.change_rate_f64),
            app.theme().change_style(Some(entry.change_rate_f64)),
        );
        let mut cells = vec![
            Cell::from(ratatui::text::Line::from(vec![marker_span, symbol_span])),
            Cell::from(change_span),
        ];
        if r3m_visible {
            // Shared directional styling — identical to the Watchlist cell.
            let style = rolling_3m_style(app.theme(), entry.rolling_3m_pct);
            cells.push(Cell::from(format_rolling_3m(entry.rolling_3m_pct)).style(style));
        }
        Row::new(cells)
    });

    let widths = if r3m_visible {
        vec![
            Constraint::Min(6),
            Constraint::Length(CHANGE_COL_W as u16),
            Constraint::Length(R3M_COL_W as u16),
        ]
    } else {
        vec![Constraint::Min(6), Constraint::Length(CHANGE_COL_W as u16)]
    };

    frame.render_widget(Table::new(table_rows, widths).column_spacing(1), inner);
}
fn etf_title(base: impl Into<String>, focused: bool, rows_available: bool) -> String {
    let mut title = base.into();
    if focused && rows_available {
        title.push_str(" · Focus ↑/↓");
    } else if focused {
        title.push_str(" · Focus");
    }
    title
}
