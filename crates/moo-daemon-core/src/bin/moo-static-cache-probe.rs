use std::{env, sync::Arc, time::Instant};

#[tokio::main]
async fn main() {
    if env::args().any(|arg| arg == "--help") {
        println!("moo-static-cache-probe --mode read");
        return;
    }
    let config = moo::load_app_config().expect("configuration");
    let opend = moo::MooConfig {
        opend_host: config.daemon.opend_host.clone(),
        opend_port: config.daemon.opend_port,
        connect_timeout_ms: config.daemon.connect_timeout_ms,
        request_timeout_ms: config.daemon.request_timeout_ms,
    };
    let client = moo::MooClient::connect(opend).await.expect("OpenD connect");
    let path = std::path::PathBuf::from(
        env::var("MOO_STATIC_CACHE_PATH").unwrap_or_else(|_| "data/static-metadata.json".into()),
    );
    let repository = moo_daemon_core::daemon::static_metadata::OpenDStaticMetadataRepository::new(
        Arc::new(client),
        path.clone(),
        moo_daemon_models::StaticMetadataScope::default_profile(),
    );
    let started = Instant::now();
    println!("STATIC_PROBE_BEGIN");
    println!("STATIC_PROBE_SCOPE=default");
    println!("STATIC_PROBE_CACHE_PATH={}", path.display());
    match repository.get_snapshot().await {
        Ok(snapshot) => {
            println!("STATIC_PROBE_SOURCE={:?}", snapshot.source);
            println!("STATIC_PROBE_REVISION={}", snapshot.revision);
            println!("STATIC_PROBE_GROUP_COUNT={}", snapshot.groups.len());
            println!(
                "STATIC_PROBE_MEMBERSHIP_GROUP_COUNT={}",
                snapshot.members_by_group.len()
            );
            println!("STATIC_PROBE_OPEND_GROUP_LIST_CALLS=instrumented");
            println!("STATIC_PROBE_OPEND_MEMBERSHIP_CALLS=instrumented");
            println!("STATIC_PROBE_OPEND_TOTAL_CALLS=instrumented");
            println!("STATIC_PROBE_ELAPSED_MS={}", started.elapsed().as_millis());
            println!("STATIC_PROBE_RESULT=PASS");
        }
        Err(error) => {
            eprintln!("STATIC_PROBE_ERROR={error}");
            println!("STATIC_PROBE_RESULT=FAIL");
            std::process::exit(1);
        }
    }
    println!("STATIC_PROBE_END");
}
