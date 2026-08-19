//! Development-only native K_1M/K_3M comparison runner.
use chrono::Datelike;
use moo::{
    app::runtime::hydration::candle_to_canonical_candle, config::load_app_config,
    CandleIntervalMinutes, KlinePeriod, MooClient, Security,
};
use moo_domain::{aggregate_session, compare_aggregated_candles, MarketDate, SessionId};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let symbol = args
        .next()
        .ok_or("usage: candle-oracle <US.SYMBOL> <YYYY-MM-DD>")?;
    let date = args
        .next()
        .ok_or("usage: candle-oracle <US.SYMBOL> <YYYY-MM-DD>")?;
    let (market, code) = symbol.split_once('.').ok_or("symbol must be MARKET.CODE")?;
    let security = Security::new(
        match market.to_ascii_uppercase().as_str() {
            "US" => moo::Market::Us,
            other => moo::Market::Unknown(other.to_string()),
        },
        code,
    );
    let parsed = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d")?;
    let session = SessionId::new(MarketDate::new(
        parsed.year(),
        parsed.month() as u8,
        parsed.day() as u8,
    ));
    let config = load_app_config()?;
    let client = MooClient::connect(moo_config_foundation::MooConfig {
        opend_host: config.daemon.opend_host,
        opend_port: config.daemon.opend_port,
        connect_timeout_ms: config.daemon.connect_timeout_ms,
        request_timeout_ms: config.daemon.request_timeout_ms,
    })
    .await?;
    client
        .init_connect()
        .await
        .map_err(|error| format!("OpenD initialization failed: {error}"))?;
    let begin = format!("{date} 09:30:00");
    let end = format!("{date} 16:00:00");
    let one = client
        .request_history_kline(security.clone(), KlinePeriod::Min1, &begin, &end, 500)
        .await?;
    let three = client
        .request_history_kline(security.clone(), KlinePeriod::Min3, &begin, &end, 200)
        .await?;
    let canonical = one
        .candles
        .iter()
        .filter_map(|candle| candle_to_canonical_candle(&security, candle, session).ok())
        .collect::<Vec<_>>();
    let local = aggregate_session(&canonical, CandleIntervalMinutes::DEFAULT)?;
    let native = three
        .candles
        .iter()
        .filter_map(|candle| candle_to_canonical_candle(&security, candle, session).ok())
        .collect::<Vec<_>>();
    let native_3m = aggregate_session(&native, CandleIntervalMinutes::DEFAULT)?;
    let diffs = compare_aggregated_candles(&local, &native_3m, 1e-7);
    let mismatches = diffs
        .iter()
        .filter(|diff| !diff.matches)
        .collect::<Vec<_>>();
    println!("symbol={symbol} session={date} native_1m_raw_count={} canonical_1m_count={} native_3m_count={} local_3m_count={} matched_count={} mismatched_count={}", one.candles.len(), canonical.len(), three.candles.len(), local.len(), diffs.iter().filter(|diff| diff.matches).count(), mismatches.len());
    println!(
        "native_3m_first3={:?}",
        three
            .candles
            .iter()
            .take(3)
            .map(|c| c.time.as_str())
            .collect::<Vec<_>>()
    );
    println!(
        "native_1m_first6={:?}",
        one.candles
            .iter()
            .take(6)
            .map(|c| c.time.as_str())
            .collect::<Vec<_>>()
    );
    println!(
        "native_1m_first6_ohlc={:?}",
        one.candles
            .iter()
            .take(6)
            .map(|c| (&c.time, &c.open, &c.high, &c.low, &c.close))
            .collect::<Vec<_>>()
    );
    println!(
        "native_3m_first3_ohlc={:?}",
        three
            .candles
            .iter()
            .take(3)
            .map(|c| (&c.time, &c.open, &c.high, &c.low, &c.close))
            .collect::<Vec<_>>()
    );
    if let Some(diff) = mismatches.first() {
        println!(
            "first_mismatch bucket={} local={:?} native={:?}",
            diff.bucket,
            diff.local
                .as_ref()
                .map(|c| (c.open, c.high, c.low, c.close)),
            diff.native
                .as_ref()
                .map(|c| (c.open, c.high, c.low, c.close))
        );
    }
    Ok(())
}
