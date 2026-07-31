use std::process::ExitCode;

use moo::diagnostics::{parse, services, Command, DiagnosticExitCode, DiagnosticStatus};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match parse(&args) {
        Ok(Command::Help) => {
            print_help();
            ExitCode::SUCCESS
        }
        Ok(Command::Doctor(options)) => run_doctor(options),
        Ok(Command::Probe {
            target, options, ..
        }) => run_probe(target, options),
        Err((code, message)) => {
            eprintln!("error: {message}");
            ExitCode::from(code.code() as u8)
        }
    }
}

fn run_doctor(options: moo::diagnostics::GlobalOptions) -> ExitCode {
    println!("CONFIG        BLOCKED");
    println!("OPEND         BLOCKED");
    println!("HISTORY       BLOCKED");
    println!("TIMELINE      BLOCKED");
    println!("IPC           BLOCKED");
    println!("STORE         BLOCKED");
    println!("RENDERER      BLOCKED");
    eprintln!("FIRST FAILURE: CONFIGURATION/DIAGNOSTIC EXECUTION NOT IMPLEMENTED");
    let _ = options;
    ExitCode::from(DiagnosticExitCode::Unsupported.code() as u8)
}

fn run_probe(
    target: moo::diagnostics::ProbeTarget,
    options: moo::diagnostics::GlobalOptions,
) -> ExitCode {
    let name = match target {
        moo::diagnostics::ProbeTarget::Opend => "opend",
        moo::diagnostics::ProbeTarget::History => "history",
        moo::diagnostics::ProbeTarget::Kl => "kl",
        moo::diagnostics::ProbeTarget::Rt => "rt",
        moo::diagnostics::ProbeTarget::Subscription => "subscription",
        moo::diagnostics::ProbeTarget::Timeline => "timeline",
        moo::diagnostics::ProbeTarget::Ipc => "ipc",
        moo::diagnostics::ProbeTarget::Store => "store",
        moo::diagnostics::ProbeTarget::Renderer => "renderer",
    };
    if matches!(target, moo::diagnostics::ProbeTarget::Opend) {
        let result = moo::diagnostics::output::result(
            "probe opend",
            DiagnosticStatus::Blocked,
            DiagnosticExitCode::Unsupported,
            serde_json::json!({}),
            vec![services::error(
                "unsupported",
                13,
                "service execution not wired",
            )],
        );
        if options.output_json {
            println!("{}", serde_json::to_string(&result).unwrap());
        } else {
            println!("PROBE opend: BLOCKED");
        }
        return ExitCode::from(result.exit_code as u8);
    }
    if options.output_json {
        println!(
            r#"{{"schema_version":1,"command":"probe {name}","status":"BLOCKED","exit_code":13,"started_at":"","finished_at":"","duration_ms":0,"evidence":{{}},"errors":[{{"category":"unsupported","code":13,"message":"service execution not wired","source_layer":"diagnostics","retryable":false}}]}}"#
        );
    } else {
        println!("PROBE {name}: BLOCKED");
    }
    ExitCode::from(DiagnosticExitCode::Unsupported.code() as u8)
}

fn print_help() {
    println!(
        "moo doctor | moo probe <opend|history|kl|rt|subscription|timeline|ipc|store|renderer>"
    );
    println!("global options: --config <path> --output human|json --timeout-ms <integer>");
}
