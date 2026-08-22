#[path = "moo-daemon/bootstrap.rs"]
mod bootstrap;
#[path = "moo-daemon/command.rs"]
mod command;
#[path = "moo-daemon/command_ops.rs"]
mod command_ops;
#[path = "moo-daemon/probe.rs"]
mod probe;
#[path = "moo-daemon/runtime.rs"]
mod runtime;
#[path = "moo-daemon/state.rs"]
mod state;
#[path = "moo-daemon/supervisor.rs"]
mod supervisor;
#[path = "moo-daemon/support.rs"]
mod support;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("{}", moo::release::version_line("moo-daemon"));
        return;
    }
    match command::parse(&args) {
        Ok(command::Dispatch::Completed(code)) => std::process::exit(code),
        Ok(command::Dispatch::VerifyStaticCache) => {
            if let Err(err) = command::run_static_verification() {
                eprintln!("moo-daemon static verification failed: {err}");
                std::process::exit(1);
            }
        }
        Ok(command::Dispatch::Daemon) => {
            if let Err(err) = command::run_daemon() {
                eprintln!("moo-daemon failed: {err}");
                std::process::exit(1);
            }
        }
        Err(err) => {
            eprintln!("moo-daemon: {err}");
            eprintln!(
                "usage: moo-daemon [start [--foreground]|run|status|stop|restart|logs|--version]"
            );
            std::process::exit(2);
        }
    }
}
