use moo::{Market, MooClient, MooConfig, Security, SubType};
use tokio::time::{timeout, Duration};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = MooConfig::from_env()?;
    println!("config={:?}", config);
    let client = MooClient::connect(config).await?;
    let init = client.init_connect().await?;
    println!("init_connect={:?}", init);

    let security = Security {
        market: Market::Hk,
        code: "00700".to_string(),
    };
    client
        .subscribe(vec![security.clone()], vec![SubType::Basic])
        .await?;
    println!(
        "subscribe=ok security={:?} sub_types={:?}",
        security,
        vec![SubType::Basic]
    );

    let mut stream = client.subscribe_push_stream();
    match timeout(Duration::from_secs(30), stream.recv()).await {
        Ok(Ok(quote)) => println!("basic_quote={:?}", quote),
        Ok(Err(err)) => println!("basic_quote_error={err:?}"),
        Err(_) => println!("basic_quote_timeout=30s"),
    }

    println!("waiting_before_unsubscribe=65s");
    tokio::time::sleep(Duration::from_secs(65)).await;
    client
        .unsubscribe(vec![security.clone()], vec![SubType::Basic])
        .await?;
    println!(
        "unsubscribe=ok security={:?} sub_types={:?}",
        security,
        vec![SubType::Basic]
    );
    Ok(())
}
