use moo::{etf_manifest::approved_etf_manifest, Market, MooClient, MooConfig, Security};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("validation failed: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), moo::MooError> {
    let client = MooClient::connect(MooConfig::from_env()?).await?;
    client.init_connect().await?;
    for security in approved_etf_manifest() {
        validate(&client, security).await?;
    }
    match client
        .get_market_snapshot(vec![Security::new(Market::Us, "BJK")])
        .await
    {
        Ok(rows) if rows.is_empty() => println!("US.BJK recognized=no error=empty result"),
        Ok(rows) => println!("US.BJK recognized=yes returned_count={}", rows.len()),
        Err(error) => println!("US.BJK recognized=no error={error}"),
    }
    Ok(())
}

async fn validate(client: &MooClient, security: Security) -> Result<(), moo::MooError> {
    let label = moo::api::helpers::format_symbol(&security);
    match client.get_market_snapshot(vec![security.clone()]).await {
        Ok(rows) if rows.iter().any(|row| row.security == security) => {
            println!("{label} recognized=yes returned={label}");
            Ok(())
        }
        Ok(rows) => Err(moo::MooError::UnexpectedResponse(format!(
            "{label} recognized=no returned_count={}",
            rows.len()
        ))),
        Err(error) => Err(moo::MooError::UnexpectedResponse(format!(
            "{label} recognized=no error={error}"
        ))),
    }
}
