use std::{error::Error, io, io::IsTerminal};

use crossterm::{
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use moo_tui_core::tui::{
    app::App,
    ipc::TuiIpcClient,
    preferences::{load_preferences, resolve_prefs_path, save_preferences, TuiUiPreferences},
};
use ratatui::{backend::CrosstermBackend, Terminal};

#[derive(Debug)]
struct TuiLaunchOptions {
    socket_path: Option<String>,
    initial_group: Option<String>,
    live_probe: bool,
    live_soak_seconds: Option<u64>,
    probe_only: bool,
    skip_health_check: bool,
    mode: String,
}

fn print_usage() {
    eprintln!(
        "\
moo-tui [doctor] [--socket PATH] [--group NAME] [--live-probe] [--version]

Launch options:
  --socket PATH  daemon IPC socket path (overrides env/default)
  --mode MODE    runtime compatibility mode: debug or live (default: live)
  --group NAME   initial custom watchlist group name
  --live-probe   non-interactive live-first probe using membership + BasicQuote events
  --skip-health-check  developer-only startup override
  --verify-etf-rank-lifetime  Debug-only deterministic ETF movement verification
  --version      print release/build identity
  --help         print this usage message

Safety boundary:
  No direct OpenD access. No trading. Rank-panel add is explicit only.

Examples:
  moo-tui
  moo-tui --socket /tmp/moo.sock
  moo-tui --group Tech
  moo-tui --live-probe
  moo-tui --help"
    );
}

fn parse_launch_options() -> Result<Option<TuiLaunchOptions>, String> {
    let args: Vec<String> = std::env::args().collect();
    let flags: Vec<&str> = args.iter().skip(1).map(|s| s.as_str()).collect();
    parse_flags(&flags)
}

fn parse_flags(flags: &[&str]) -> Result<Option<TuiLaunchOptions>, String> {
    if flags.is_empty() {
        return Ok(None);
    }

    let mut socket_path: Option<String> = None;
    let mut initial_group: Option<String> = None;
    let mut live_probe = false;
    let mut live_soak_seconds: Option<u64> = None;
    let mut probe_only = false;
    let mut skip_health_check = false;
    let mut mode = "live".to_string();
    let mut i = 0;

    while i < flags.len() {
        match flags[i] {
            "--version" => {
                return Ok(None);
            }
            "--help" => {
                print_usage();
                return Ok(Some(TuiLaunchOptions {
                    socket_path: None,
                    initial_group: None,
                    live_probe: false,
                    live_soak_seconds: None,
                    probe_only: false,
                    skip_health_check: false,
                    mode: "live".into(),
                }));
            }
            "--mode" => {
                i += 1;
                let value = flags
                    .get(i)
                    .ok_or_else(|| "error: --mode requires debug or live".to_string())?;
                if *value != "debug" && *value != "live" {
                    return Err(format!(
                        "error: invalid --mode value '{value}'; expected debug or live"
                    ));
                }
                mode = (*value).to_string();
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
            "--live-probe" => {
                live_probe = true;
            }
            "--probe" => {
                probe_only = true;
            }
            "--skip-health-check" => {
                skip_health_check = true;
            }
            "--live-soak-seconds" => {
                i += 1;
                let v = flags.get(i).ok_or_else(|| {
                    "error: --live-soak-seconds requires a numeric argument".to_string()
                })?;
                live_soak_seconds = Some(
                    v.parse::<u64>()
                        .map_err(|_| format!("error: invalid --live-soak-seconds value: '{v}'"))?,
                );
            }
            other => {
                return Err(format!("error: unknown flag or value '{other}'"));
            }
        }
        i += 1;
    }

    Ok(Some(TuiLaunchOptions {
        socket_path,
        initial_group,
        live_probe,
        live_soak_seconds,
        probe_only,
        skip_health_check,
        mode,
    }))
}

fn main() -> Result<(), Box<dyn Error>> {
    let trace_enabled = std::env::var("MOO_TIMELINE_REFRESH_TRACE").as_deref() == Ok("1")
        || std::env::var("MOO_STDOUT_TRACE").as_deref() == Ok("1")
        || std::env::var("MOO_ACCEPTANCE_TRACE").as_deref() == Ok("1");
    if trace_enabled {
        eprintln!("MOO_TRACE_STDERR_PROBE process_id={}", std::process::id());
    }
    let mut filter = tracing_subscriber::EnvFilter::from_default_env();
    if trace_enabled {
        filter = filter
            .add_directive("timeline_refresh=info".parse()?)
            .add_directive("timeline_handoff=info".parse()?)
            .add_directive("tui_startup=info".parse()?)
            .add_directive("p003_milestone=info".parse()?)
            .add_directive("rs_trace=info".parse()?)
            .add_directive("p072_acceptance=info".parse()?);
    }
    if std::env::var("MOO_INPUT_TRACE").as_deref() == Ok("1") {
        filter = filter
            .add_directive("tui_input_trace=info".parse()?)
            .add_directive("rs_benchmark_transaction=info".parse()?);
    }
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
    if trace_enabled {
        tracing::info!(
            target: "timeline_refresh",
            stage = "TRACE_SESSION_BEGIN",
            process_id = std::process::id(),
            package_version = env!("CARGO_PKG_VERSION"),
            timestamp = ?std::time::SystemTime::now(),
            stdout_is_terminal = io::stdout().is_terminal(),
            stderr_is_terminal = io::stderr().is_terminal(),
            timeline_refresh_trace_enabled = std::env::var("MOO_TIMELINE_REFRESH_TRACE").as_deref() == Ok("1"),
            stdout_trace_enabled = std::env::var("MOO_STDOUT_TRACE").as_deref() == Ok("1"),
            trace_log_path = std::env::var("MOO_TRACE_LOG").unwrap_or_default(),
            launch_mode = "startup",
            "TIMELINE_REFRESH_TRACE"
        );
    }

    if std::env::args().any(|argument| argument == "--version") {
        println!("{}", moo::release::version_line("moo-tui"));
        return Ok(());
    }
    if std::env::args().any(|argument| argument == "doctor") {
        let socket =
            std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".into());
        if !moo::runtime_health::doctor(&socket) {
            std::process::exit(1);
        }
        return Ok(());
    }
    let process_started = std::time::Instant::now();
    moo_tui_core::tui::startup_trace::startup_begin();
    moo_tui_core::tui::startup_trace::milestone("TUI_EXEC");
    if std::env::var_os("MOO_STARTUP_TIMING").is_some() {
        eprintln!("MOO_STARTUP stage=process_start elapsed_ms=0 wait_kind=synchronous");
    }
    // Check for --help first (must not read preferences)
    if std::env::args().any(|a| a == "--help") {
        print_usage();
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--verify-etf-rank-lifetime") {
        return moo_tui_core::tui::debug_etf_rank_lifetime::run().map_err(Into::into);
    }

    let options = match parse_launch_options() {
        Ok(Some(opts)) => opts,
        Ok(None) => TuiLaunchOptions {
            socket_path: None,
            initial_group: None,
            live_probe: false,
            live_soak_seconds: None,
            probe_only: false,
            skip_health_check: false,
            mode: "live".into(),
        },
        Err(msg) => {
            eprintln!("{msg}");
            print_usage();
            std::process::exit(1);
        }
    };

    let app_config = moo::load_app_config()?;
    if !options.skip_health_check && !options.probe_only && !options.live_probe {
        println!("Checking runtime...");
        let socket = options.socket_path.as_deref().unwrap_or("/tmp/moo.sock");
        if !moo::runtime_health::startup_gate(socket, &options.mode) {
            return Ok(());
        }
        println!("Launching TUI...");
        moo_tui_core::tui::startup_trace::emit("daemon_ready", None, None, None);
    }
    if std::env::var_os("MOO_STARTUP_TIMING").is_some() {
        eprintln!(
            "MOO_STARTUP stage=config_loaded elapsed_ms={} wait_kind=synchronous_file_io",
            process_started.elapsed().as_millis()
        );
    }

    // Load preferences
    let prefs_path = resolve_prefs_path();
    let prefs_load_outcome = load_preferences(&prefs_path);
    let prefs = match &prefs_load_outcome {
        moo_tui_core::tui::preferences::TuiPreferencesLoadOutcome::Loaded(p) => p.clone(),
        _ => TuiUiPreferences::default(),
    };
    if let moo_tui_core::tui::preferences::TuiPreferencesLoadOutcome::DefaultsWithWarning(msg) =
        &prefs_load_outcome
    {
        eprintln!("WARNING: {msg}");
    }

    tracing::info!(
        stdin_is_terminal = io::stdin().is_terminal(),
        stdout_is_terminal = io::stdout().is_terminal(),
        stderr_is_terminal = io::stderr().is_terminal(),
        "INTERACTIVE_TTY_DIAG"
    );
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return run_non_interactive(options);
    }

    let client = match &options.socket_path {
        Some(path) => TuiIpcClient::new(path.clone()),
        None => TuiIpcClient::default(),
    };
    if std::env::var_os("MOO_STARTUP_TIMING").is_some() {
        eprintln!(
            "MOO_STARTUP stage=ipc_client_created elapsed_ms={} wait_kind=synchronous",
            process_started.elapsed().as_millis()
        );
    }

    let terminal_enter = moo_tui_core::tui::startup_trace::milestone_begin("TERMINAL_ENTER");
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    terminal_enter.end();
    let backend = CrosstermBackend::new(moo_tui_core::tui::output_trace::TraceWriter::new(
        stdout,
        moo_tui_core::tui::output_trace::enabled(),
    ));
    let mut terminal = Terminal::new(backend)?;
    if std::env::var_os("MOO_STARTUP_TIMING").is_some() {
        eprintln!(
            "MOO_STARTUP stage=terminal_ready elapsed_ms={} wait_kind=synchronous_terminal_setup",
            process_started.elapsed().as_millis()
        );
    }

    let semantic_path = moo::resolve_semantic_settings_path();
    if let Some(raw) = prefs.rs_benchmark.as_deref() {
        if let Err(error) = moo::migrate_legacy_rs_benchmark(Some(raw), &semantic_path) {
            eprintln!("WARNING: legacy RS benchmark migration failed: {error}");
        }
    }
    let semantic_settings = moo::load_semantic_settings(&semantic_path).unwrap_or_default();
    let rs_policy = moo::resolve_rs_policy(&app_config, &semantic_settings)?;
    let mut app = App::with_benchmark_timeout_and_policy(
        client,
        std::time::Duration::from_millis(app_config.daemon.request_timeout_ms),
        rs_policy,
    );
    app.initialize_graphics();

    // Determine CLI group override
    let cli_group_override: Option<Option<String>> = if std::env::args().any(|a| a == "--group") {
        Some(options.initial_group.clone())
    } else {
        None
    };

    app.apply_preferences(&prefs, cli_group_override);

    let result = app.run(&mut terminal);
    if trace_enabled {
        tracing::info!(
            target: "timeline_refresh",
            stage = "TRACE_SESSION_END",
            process_id = std::process::id(),
            exit_reason = if result.is_ok() { "normal" } else { "error" },
            elapsed_ms = process_started.elapsed().as_millis(),
            "TIMELINE_REFRESH_TRACE"
        );
    }

    // Save preferences on clean exit
    if result.is_ok() {
        let semantic_path = moo::resolve_semantic_settings_path();
        let mut semantic_settings = moo::load_semantic_settings(&semantic_path).unwrap_or_default();
        semantic_settings.version = moo::config::CURRENT_SEMANTIC_SETTINGS_VERSION;
        semantic_settings.rs_benchmark = None;
        semantic_settings
            .relative_strength
            .get_or_insert_with(Default::default)
            .default_benchmark = Some(app.rs_benchmark().to_string());
        if let Err(error) = moo::save_semantic_settings(&semantic_path, &semantic_settings) {
            eprintln!("WARNING: cannot persist semantic RS policy: {error}");
        }
        let prefs_to_save = app.current_ui_preferences();
        if let moo_tui_core::tui::preferences::TuiPreferencesSaveOutcome::SkippedWithWarning(msg) =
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
    if options.probe_only {
        return client.probe_status().map_err(Into::into);
    }
    if let Some(secs) = options.live_soak_seconds {
        return moo_tui_core::tui::live_probe::run_live_soak(client, options.initial_group, secs)
            .map_err(Into::into);
    }
    if options.live_probe {
        return moo_tui_core::tui::live_probe::run_live_probe(client, options.initial_group)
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
    fn live_probe_option_parses() {
        let result = parse_args_inner(&["binary", "--live-probe"]);
        let opts = result.unwrap().unwrap();
        assert!(opts.live_probe);
    }

    #[test]
    fn live_soak_seconds_option_parses() {
        let opts = parse_flags(&["--live-soak-seconds", "60"])
            .unwrap()
            .unwrap();
        assert_eq!(opts.live_soak_seconds, Some(60));
        assert!(parse_flags(&["--live-soak-seconds", "abc"]).is_err());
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
        parse_flags(&args[1..])
    }
}
