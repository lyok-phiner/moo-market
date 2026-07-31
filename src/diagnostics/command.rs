use super::exit::DiagnosticExitCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalOptions {
    pub config: Option<String>,
    pub output_json: bool,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeTarget {
    Opend,
    History,
    Kl,
    Rt,
    Subscription,
    Timeline,
    Ipc,
    Store,
    Renderer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Doctor(GlobalOptions),
    Probe {
        target: ProbeTarget,
        options: GlobalOptions,
        symbol: Option<String>,
        date: Option<String>,
        session: Option<String>,
        kl_type: Option<String>,
        fixture: Option<String>,
        width: Option<u16>,
        height: Option<u16>,
    },
    Help,
}

pub fn parse(args: &[String]) -> Result<Command, (DiagnosticExitCode, String)> {
    if args.len() <= 1 {
        return Ok(Command::Help);
    }
    let mut index = 1;
    let first = args[index].as_str();
    if first == "--help" || first == "help" {
        return Ok(Command::Help);
    }
    let mut options = GlobalOptions {
        config: None,
        output_json: false,
        timeout_ms: 10_000,
    };
    let target = if first == "doctor" {
        None
    } else if first == "probe" {
        index += 1;
        let Some(name) = args.get(index) else {
            return Err((
                DiagnosticExitCode::InvalidArgument,
                "probe requires a target".into(),
            ));
        };
        Some(match name.as_str() {
            "opend" => ProbeTarget::Opend,
            "history" => ProbeTarget::History,
            "kl" => ProbeTarget::Kl,
            "rt" => ProbeTarget::Rt,
            "subscription" => ProbeTarget::Subscription,
            "timeline" => ProbeTarget::Timeline,
            "ipc" => ProbeTarget::Ipc,
            "store" => ProbeTarget::Store,
            "renderer" => ProbeTarget::Renderer,
            _ => {
                return Err((
                    DiagnosticExitCode::InvalidArgument,
                    format!("unknown probe target: {name}"),
                ))
            }
        })
    } else {
        return Err((
            DiagnosticExitCode::InvalidArgument,
            format!("unknown command: {first}"),
        ));
    };
    index += 1;
    let mut symbol = None;
    let mut date = None;
    let mut session = None;
    let mut kl_type = None;
    let mut fixture = None;
    let mut width = None;
    let mut height = None;
    while let Some(arg) = args.get(index) {
        match arg.as_str() {
            "--output" => {
                index += 1;
                options.output_json = args.get(index).map(String::as_str) == Some("json");
                if !options.output_json && args.get(index).map(String::as_str) != Some("human") {
                    return Err((
                        DiagnosticExitCode::InvalidArgument,
                        "output must be human or json".into(),
                    ));
                }
            }
            "--config" => {
                index += 1;
                options.config = args.get(index).cloned();
                if options.config.is_none() {
                    return Err((
                        DiagnosticExitCode::InvalidArgument,
                        "--config requires a path".into(),
                    ));
                }
            }
            "--timeout-ms" => {
                index += 1;
                options.timeout_ms = args.get(index).and_then(|v| v.parse().ok()).ok_or((
                    DiagnosticExitCode::InvalidArgument,
                    "invalid timeout".into(),
                ))?;
            }
            "--symbol" => {
                index += 1;
                symbol = args.get(index).cloned();
            }
            "--date" => {
                index += 1;
                date = args.get(index).cloned();
            }
            "--session" => {
                index += 1;
                session = args.get(index).cloned();
            }
            "--kl-type" => {
                index += 1;
                kl_type = args.get(index).cloned();
            }
            "--fixture" => {
                index += 1;
                fixture = args.get(index).cloned();
            }
            "--width" => {
                index += 1;
                width = args.get(index).and_then(|v| v.parse().ok());
            }
            "--height" => {
                index += 1;
                height = args.get(index).and_then(|v| v.parse().ok());
            }
            _ => {
                return Err((
                    DiagnosticExitCode::InvalidArgument,
                    format!("unknown argument: {arg}"),
                ))
            }
        }
        index += 1;
    }
    if let Some(target) = target {
        Ok(Command::Probe {
            target,
            options,
            symbol,
            date,
            session,
            kl_type,
            fixture,
            width,
            height,
        })
    } else {
        Ok(Command::Doctor(options))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_probe_history() {
        let args = vec![
            "moo".into(),
            "probe".into(),
            "history".into(),
            "--symbol".into(),
            "US.AAPL".into(),
            "--output".into(),
            "json".into(),
        ];
        assert!(matches!(
            parse(&args),
            Ok(Command::Probe {
                target: ProbeTarget::History,
                ..
            })
        ));
    }
    #[test]
    fn rejects_unknown_probe() {
        let args = vec!["moo".into(), "probe".into(), "bad".into()];
        assert!(parse(&args).is_err());
    }
}
