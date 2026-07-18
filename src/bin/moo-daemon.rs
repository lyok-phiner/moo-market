use moo::MooError;
#[path = "moo-daemon/bootstrap.rs"]
mod bootstrap;
#[path = "moo-daemon/runtime.rs"]
mod runtime;
#[path = "moo-daemon/supervisor.rs"]
mod supervisor;
#[path = "moo-daemon/support.rs"]
mod support;

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{}", moo::release::version_line("moo-daemon"));
        return;
    }
    if let Err(err) = run().await {
        eprintln!("moo-daemon failed: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), MooError> {
    let startup = runtime::DaemonStartup::resolve()?;
    startup.run().await
}
