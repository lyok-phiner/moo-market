use moo::MooError;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

pub fn init_logging(log_level: &str) -> Result<(), MooError> {
    let filter = EnvFilter::try_new(log_level)
        .map_err(|err| MooError::InvalidConfig(format!("invalid log filter {log_level}: {err}")))?;
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_ansi(false))
        .try_init()
        .map_err(|err| MooError::Internal(format!("failed to initialize logging: {err}")))
}

pub async fn shutdown_signal() -> Result<(), MooError> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .map_err(|err| {
                MooError::Internal(format!("failed to install SIGTERM handler: {err}"))
            })?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                result.map_err(|err| MooError::Internal(format!("failed to wait for ctrl-c: {err}")))?;
            }
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c()
        .await
        .map_err(|err| MooError::Internal(format!("failed to wait for ctrl-c: {err}")))?;
    Ok(())
}
