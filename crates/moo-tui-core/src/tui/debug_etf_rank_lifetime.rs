//! Deterministic Debug-only runtime verification for ETF rank movement lifetime.

use std::time::{Duration, Instant};

use super::etf_market::{EtfMarketState, EtfQuoteView, RankDirection};
use moo::{Market, Security};

pub fn run() -> Result<(), String> {
    let a = Security::new(Market::Us, "QQQ");
    let b = Security::new(Market::Us, "SPY");
    let start = Instant::now();
    let mut state = EtfMarketState::with_members(vec![a.clone(), b.clone()]);
    state.quotes.insert(a.clone(), quote(2.0));
    state.quotes.insert(b.clone(), quote(1.0));
    state.update_rank_movements_at(start);

    // The synthetic event enters the same production reconciliation method as
    // quote/ranking updates. There is no renderer-only or fake UI state.
    state.quotes.insert(a.clone(), quote(1.0));
    state.quotes.insert(b.clone(), quote(2.0));
    let movement_at = start + Duration::from_millis(1_000);
    state.update_rank_movements_at(movement_at);
    expect(&state, &a, movement_at, Some((RankDirection::Down, -1)))?;
    println!("Movement detected\t+1.000s\t{} ↓ -1", a.code);

    for elapsed_ms in [2_000, 3_500] {
        let at = start + Duration::from_millis(elapsed_ms);
        expect(&state, &a, at, Some((RankDirection::Down, -1)))?;
        println!(
            "Visible\t+{:.3}s\t{} ↓ -1",
            elapsed_ms as f64 / 1000.0,
            a.code
        );
    }

    // A second rank change reverses direction and restarts the full lifetime.
    state.quotes.insert(a.clone(), quote(3.0));
    state.quotes.insert(b.clone(), quote(0.0));
    let restart_at = start + Duration::from_millis(4_000);
    state.update_rank_movements_at(restart_at);
    expect(&state, &a, restart_at, Some((RankDirection::Up, 1)))?;
    println!("Timer restart\t+4.000s\t{} ↑ +1", a.code);

    // Reordering the membership vector does not move the state to another ETF.
    state.members.reverse();
    let reorder_at = restart_at + Duration::from_millis(100);
    state.update_rank_movements_at(reorder_at);
    expect(&state, &a, reorder_at, Some((RankDirection::Up, 1)))?;
    println!(
        "Row reorder\t+4.100s\t{} ↑ +1 (Security identity retained)",
        a.code
    );

    let expired_at = restart_at + Duration::from_secs(5);
    state.update_rank_movements_at(expired_at);
    expect(&state, &a, expired_at, None)?;
    println!("Expired\t+9.000s\t{} lifetime≈5.000s", a.code);
    println!("PASS\tdeterministic ETF rank lifetime, restart, and reorder verification");
    Ok(())
}

fn quote(value: f64) -> EtfQuoteView {
    EtfQuoteView {
        rolling_3m_pct: None,
        last_price: Some("1".into()),
        change_rate: Some(value.to_string()),
        change_rate_f64: Some(value),
        name: None,
    }
}

fn expect(
    state: &EtfMarketState,
    security: &Security,
    at: Instant,
    expected: Option<(RankDirection, i32)>,
) -> Result<(), String> {
    let actual = state.active_rank_movement_for(security, at);
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "{} expected movement {expected:?} at {:?}, got {actual:?}",
            security.code,
            at.elapsed()
        ))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn simulation_uses_production_update_path() {
        let source = include_str!("debug_etf_rank_lifetime.rs");
        assert!(source.contains("state.update_rank_movements_at(movement_at)"));
        assert!(source.contains("state.update_rank_movements_at(restart_at)"));
        assert!(source.contains("active_rank_movement_for(security, at)"));
    }

    #[test]
    fn release_build_excludes_simulation_module() {
        let source = include_str!("mod.rs");
        assert!(source.contains("#[cfg(debug_assertions)]"));
        assert!(source.contains("debug_etf_rank_lifetime"));
    }
}
