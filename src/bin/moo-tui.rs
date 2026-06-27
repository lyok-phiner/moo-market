use std::{error::Error, io, io::IsTerminal};

use crossterm::{
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use moo::tui::{app::App, ipc::TuiIpcClient};
use ratatui::{backend::CrosstermBackend, Terminal};

fn main() -> Result<(), Box<dyn Error>> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return run_non_interactive();
    }

    let client = TuiIpcClient::default();
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = {
        let mut app = App::new(client);
        app.run(&mut terminal)
    };

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    result?;
    Ok(())
}

fn run_non_interactive() -> Result<(), Box<dyn Error>> {
    let client = TuiIpcClient::default();
    match client.load_watchlist(None) {
        Ok(load) => {
            println!(
                "moo-tui non-interactive: connected rows={} subscriptions={} subscribers={}",
                load.watchlist.view.results.len(),
                load.status.subscription_count,
                load.status.subscriber_count,
            );
            Ok(())
        }
        Err(message) => Err(message.into()),
    }
}
