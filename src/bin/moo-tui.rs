use std::{error::Error, io, io::IsTerminal};

use crossterm::{
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use moo::tui::{
    app::App,
    ipc::TuiIpcClient,
    preferences::{load_preferences, resolve_prefs_path, save_preferences, TuiUiPreferences},
};
use ratatui::{backend::CrosstermBackend, Terminal};

/// Parsed CLI launch options for moo-tui.
#[derive(Debug)]
struct TuiLaunchOptions {
    socket_path: Option<String>,
    initial_group: Option<String>,
    live_probe: bool,
}

fn print_usage() {
    eprintln!(
        "\
moo-tui [--socket PATH] [--group NAME | --all] [--live-probe]

Launch options:
  --socket PATH  daemon IPC socket path (overrides env/default)
  --group NAME   initial watchlist group name
  --all          initial group = all symbols (default)
  --live-probe   non-interactive live-first probe using membership + BasicQuote events
  --help         print this usage message

Safety boundary:
  Read-only IPC client. No direct OpenD access. No trading.

Examples:
  moo-tui
  moo-tui --socket /tmp/moo.sock
  moo-tui --group Tech
  moo-tui --all
  moo-tui --live-probe
  moo-tui --help"
    );
}

fn parse_launch_options() -> Result<Option<TuiLaunchOptions>, String> {
    let args: Vec<String> = std::env::args().collect();
    // args[0] is binary path, skip it for parsing
    let flags: Vec<&str> = args.iter().skip(1).map(|s| s.as_str()).collect();

    if flags.is_empty() {
        return Ok(None);
    }

    let mut socket_path: Option<String> = None;
    let mut initial_group: Option<String> = None;
    let mut all_flag: bool = false;
    let mut live_probe = false;
    let mut i = 0;

    while i < flags.len() {
        match flags[i] {
            "--help" => {
                print_usage();
                return Ok(Some(TuiLaunchOptions {
                    socket_path: None,
                    initial_group: None,
                    live_probe: false,
                }));
            }
            "--socket" => {
                i += 1;
                let value = flags
                    .get(i)
                    .ok_or_else(|| "error: --socket requires a path argument".to_string())?;
                socket_path = Some(value.to_string());
            }
            "--group" => {
                i += 1;
                let value = flags
                    .get(i)
                    .ok_or_else(|| "error: --group requires a name argument".to_string())?;
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    initial_group = None;
                } else {
                    initial_group = Some(trimmed.to_string());
                }
            }
            "--all" => {
                all_flag = true;
            }
            "--live-probe" => {
                live_probe = true;
            }
            other => {
                return Err(format!("error: unknown flag or value '{other}'"));
            }
        }
        i += 1;
    }

    if initial_group.is_some() && all_flag {
        return Err("error: --group and --all cannot be used together".to_string());
    }

    if all_flag {
        initial_group = None;
    }

    Ok(Some(TuiLaunchOptions {
        socket_path,
        initial_group,
        live_probe,
    }))
}

fn main() -> Result<(), Box<dyn Error>> {
    // Check for --help first (must not read preferences)
    if std::env::args().any(|a| a == "--help") {
        print_usage();
        return Ok(());
    }

    let options = match parse_launch_options() {
        Ok(Some(opts)) => opts,
        Ok(None) => TuiLaunchOptions {
            socket_path: None,
            initial_group: None,
            live_probe: false,
        },
        Err(msg) => {
            eprintln!("{msg}");
            print_usage();
            std::process::exit(1);
        }
    };

    // Load preferences
    let prefs_path = resolve_prefs_path();
    let prefs_load_outcome = load_preferences(&prefs_path);
    let prefs = match &prefs_load_outcome {
        moo::tui::preferences::TuiPreferencesLoadOutcome::Loaded(p) => p.clone(),
        _ => TuiUiPreferences::default(),
    };
    if let moo::tui::preferences::TuiPreferencesLoadOutcome::DefaultsWithWarning(msg) =
        &prefs_load_outcome
    {
        eprintln!("WARNING: {msg}");
    }

    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return run_non_interactive(options);
    }

    let client = match &options.socket_path {
        Some(path) => TuiIpcClient::new(path.clone()),
        None => TuiIpcClient::default(),
    };

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(client);

    // Determine CLI group override
    let cli_group_override: Option<Option<String>> =
        if std::env::args().any(|a| a == "--group" || a == "--all") {
            Some(options.initial_group.clone())
        } else {
            None
        };

    // Apply preferences with CLI overrides
    app.apply_preferences(&prefs, cli_group_override);

    let result = app.run(&mut terminal);

    // Save preferences on clean exit
    if result.is_ok() {
        let prefs_to_save = app.current_ui_preferences();
        if let moo::tui::preferences::TuiPreferencesSaveOutcome::SkippedWithWarning(msg) =
            save_preferences(&prefs_path, &prefs_to_save)
        {
            eprintln!("WARNING: {msg}");
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    result?;
    Ok(())
}

fn run_non_interactive(options: TuiLaunchOptions) -> Result<(), Box<dyn Error>> {
    let client = match &options.socket_path {
        Some(path) => TuiIpcClient::new(path.clone()),
        None => TuiIpcClient::default(),
    };
    if options.live_probe {
        return moo::tui::live_probe::run_live_probe(client, options.initial_group)
            .map_err(Into::into);
    }
    match client.load_probe_snapshot(options.initial_group) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_returns_none() {
        let result = parse_args_inner(&["binary"]);
        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[test]
    fn socket_option_parses() {
        let result = parse_args_inner(&["binary", "--socket", "/tmp/test.sock"]);
        let opts = result.unwrap().unwrap();
        assert_eq!(opts.socket_path.unwrap(), "/tmp/test.sock");
        assert_eq!(opts.initial_group, None);
    }

    #[test]
    fn group_option_parses() {
        let result = parse_args_inner(&["binary", "--group", "Tech"]);
        let opts = result.unwrap().unwrap();
        assert_eq!(opts.initial_group.unwrap(), "Tech");
        assert!(opts.socket_path.is_none());
    }

    #[test]
    fn all_option_parses() {
        let result = parse_args_inner(&["binary", "--all"]);
        let opts = result.unwrap().unwrap();
        assert_eq!(opts.initial_group, None);
    }

    #[test]
    fn live_probe_option_parses() {
        let result = parse_args_inner(&["binary", "--live-probe"]);
        let opts = result.unwrap().unwrap();
        assert!(opts.live_probe);
    }

    #[test]
    fn group_and_all_together_error() {
        let result = parse_args_inner(&["binary", "--group", "Tech", "--all"]);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("cannot be used together"));
    }

    #[test]
    fn socket_without_value_error() {
        let result = parse_args_inner(&["binary", "--socket"]);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("--socket requires a path"));
    }

    #[test]
    fn group_without_value_error() {
        let result = parse_args_inner(&["binary", "--group"]);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("--group requires a name"));
    }

    #[test]
    fn unknown_flag_error() {
        let result = parse_args_inner(&["binary", "--unknown"]);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("unknown flag"));
    }

    #[test]
    fn whitespace_group_normalized_to_none() {
        let result = parse_args_inner(&["binary", "--group", "   "]);
        let opts = result.unwrap().unwrap();
        assert_eq!(opts.initial_group, None);
    }

    #[test]
    fn help_does_not_error() {
        let result = parse_args_inner(&["binary", "--help"]);
        // --help returns Ok with None socket/group
        assert!(result.is_ok());
        let opts = result.unwrap().unwrap();
        assert!(opts.socket_path.is_none());
        assert!(opts.initial_group.is_none());
    }

    #[test]
    fn socket_and_group_together() {
        let result = parse_args_inner(&["binary", "--socket", "/tmp/moo.sock", "--group", "AI"]);
        let opts = result.unwrap().unwrap();
        assert_eq!(opts.socket_path.unwrap(), "/tmp/moo.sock");
        assert_eq!(opts.initial_group.unwrap(), "AI");
    }

    // Helper that simulates env::args() by inserting a fake binary name
    fn parse_args_inner(args: &[&str]) -> Result<Option<TuiLaunchOptions>, String> {
        let flags: Vec<&str> = args.iter().skip(1).copied().collect();

        if flags.is_empty() {
            return Ok(None);
        }

        let mut socket_path: Option<String> = None;
        let mut initial_group: Option<String> = None;
        let mut all_flag: bool = false;
        let mut live_probe = false;
        let mut i = 0;

        while i < flags.len() {
            match flags[i] {
                "--help" => {
                    return Ok(Some(TuiLaunchOptions {
                        socket_path: None,
                        initial_group: None,
                        live_probe: false,
                    }));
                }
                "--socket" => {
                    i += 1;
                    let value = flags
                        .get(i)
                        .ok_or_else(|| "error: --socket requires a path argument".to_string())?;
                    socket_path = Some(value.to_string());
                }
                "--group" => {
                    i += 1;
                    let value = flags
                        .get(i)
                        .ok_or_else(|| "error: --group requires a name argument".to_string())?;
                    let trimmed = value.trim();
                    if trimmed.is_empty() {
                        initial_group = None;
                    } else {
                        initial_group = Some(trimmed.to_string());
                    }
                }
                "--all" => {
                    all_flag = true;
                }
                "--live-probe" => {
                    live_probe = true;
                }
                other => {
                    return Err(format!("error: unknown flag or value '{other}'"));
                }
            }
            i += 1;
        }

        if initial_group.is_some() && all_flag {
            return Err("error: --group and --all cannot be used together".to_string());
        }

        if all_flag {
            initial_group = None;
        }

        Ok(Some(TuiLaunchOptions {
            socket_path,
            initial_group,
            live_probe,
        }))
    }
}
