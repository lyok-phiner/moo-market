use moo::{Market, MooClient, MooConfig, Security};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = MooConfig::default();
    let client = MooClient::connect(config).await?;

    let targets = vec![
        ("US", "IGV", "Software & IT Services"),
        ("US", "FDN", "Internet"),
        ("US", "GDX", "Gold Miners"),
        ("US", "XBI", "Biotech"),
        ("US", "ARKK", "Innovation"),
        ("US", "SPY", "S&P 500"),
    ];

    println!("{:<8} | {:<20} | {:<15}", "Ticker", "Stock Type", "Notes");
    println!("{:-<50}", "");

    for (market_str, code, desc) in targets {
        let market = match market_str {
            "US" => Market::Us,
            _ => Market::Unknown("Unknown".into()),
        };
        let sec = Security::new(market, code);

        let mut stock_type = "Unknown".to_string();
        if let Ok(snapshots) = client.get_market_snapshot(vec![sec.clone()]).await {
            if let Some(snap) = snapshots.first() {
                if let Some(quote) = &snap.quote {
                    stock_type = format!("{:?}", quote.security.security_type);
                }
            }
        }

        println!("{:<8} | {:<20} | {}", code, stock_type, desc);
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    Ok(())
}
