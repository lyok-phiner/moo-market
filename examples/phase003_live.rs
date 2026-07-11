use std::{sync::Arc, time::Duration};

use moo::{DaemonService, Market, MooClient, MooConfig, Security, SubType};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = MooConfig::from_env()?;
    println!("config={:?}", config);
    let client = Arc::new(MooClient::connect(config).await?);
    let init = client.init_connect().await?;
    println!("init_connect={:?}", init);

    let service = DaemonService::new(Arc::clone(&client), "data/phase003-live-subscriptions.json");
    let _push_routers = service.start_push_routers().await.expect("push routers");

    let security = Security::new(Market::Hk, "00700");

    let mut lease1 = service.subscribe_basic(security.clone()).await?;
    println!(
        "subscriber1_subscribed={:?} initial_snapshot={:?} stats={:?}",
        lease1.subscriber_id,
        lease1.initial_snapshot,
        service.stats().await
    );

    let first_event = tokio::time::timeout(Duration::from_secs(30), lease1.receiver.recv()).await?;
    println!("subscriber1_first_event={:?}", first_event);
    println!(
        "snapshot_after_first_push={:?}",
        service.snapshot(&security).await
    );

    let mut lease2 = service.subscribe_basic(security.clone()).await?;
    println!(
        "subscriber2_subscribed={:?} initial_snapshot={:?} stats={:?}",
        lease2.subscriber_id,
        lease2.initial_snapshot,
        service.stats().await
    );
    println!(
        "subscribers_for={:?}",
        service.subscribers_for(&security, SubType::Basic).await
    );
    println!("persisted_entries={:?}", service.persisted_entries().await);
    let loaded =
        DaemonService::load_persisted_subscriptions("data/phase003-live-subscriptions.json")?;
    println!("loaded_persisted_entries={:?}", loaded);

    service
        .unsubscribe(lease1.subscriber_id, &security, SubType::Basic)
        .await?;
    println!(
        "after_unsubscribe_subscriber1 subscribers_for={:?} pending_unsubscribes={} stats={:?}",
        service.subscribers_for(&security, SubType::Basic).await,
        service.pending_unsubscribe_count().await,
        service.stats().await
    );

    if let Ok(Some(event)) =
        tokio::time::timeout(Duration::from_secs(5), lease2.receiver.recv()).await
    {
        println!("subscriber2_received_after_join={:?}", event);
    }

    service
        .unsubscribe(lease2.subscriber_id, &security, SubType::Basic)
        .await?;
    println!(
        "after_unsubscribe_subscriber2 subscribers_for={:?} pending_unsubscribes={} stats={:?}",
        service.subscribers_for(&security, SubType::Basic).await,
        service.pending_unsubscribe_count().await,
        service.stats().await
    );

    println!("waiting_for_delayed_unsubscribe=65s");
    tokio::time::sleep(Duration::from_secs(65)).await;
    println!(
        "after_delay pending_unsubscribes={} stats={:?}",
        service.pending_unsubscribe_count().await,
        service.stats().await
    );
    println!(
        "final_persisted_entries={:?}",
        service.persisted_entries().await
    );

    Ok(())
}
