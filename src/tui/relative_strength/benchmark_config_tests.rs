use super::benchmark::*;
use crate::{Market, Security};
use std::collections::BTreeSet;

fn etf_set() -> BTreeSet<Security> {
    let mut set = BTreeSet::new();
    set.insert(Security::new(Market::Us, "IGV"));
    set.insert(Security::new(Market::Us, "SOXX"));
    set.insert(Security::new(Market::Us, "QQQ"));
    set
}

fn key(s: &Security) -> String {
    security_key(s)
}

fn qqq() -> Security {
    Security::new(Market::Us, "QQQ")
}
fn aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}
fn igv() -> Security {
    Security::new(Market::Us, "IGV")
}

#[test]
fn default_config_resolves_us_qqq() {
    let config = BenchmarkConfig::default();
    let subject = aapl();
    let result = resolve_benchmark(&config, &subject, EtfMembershipView::Available(&etf_set()));
    assert!(result.is_ok());
    let resolved = result.unwrap();
    assert_eq!(resolved.benchmark, qqq());
    assert_eq!(resolved.source, BenchmarkSource::Default);
    assert_eq!(resolved.subject, aapl());
}

#[test]
fn default_source_is_default() {
    let config = BenchmarkConfig::default();
    let subject = aapl();
    let result = resolve_benchmark(&config, &subject, EtfMembershipView::Unavailable);
    assert!(result.is_ok());
    assert_eq!(result.unwrap().source, BenchmarkSource::Default);
}

#[test]
fn explicit_qqq_source_is_explicit() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&aapl()), qqq());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Unavailable);
    assert!(result.is_ok());
    let resolved = result.unwrap();
    assert_eq!(resolved.benchmark, qqq());
    assert_eq!(resolved.source, BenchmarkSource::Explicit);
}

#[test]
fn explicit_qqq_succeeds_without_etf_membership() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&aapl()), qqq());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Unavailable);
    assert!(result.is_ok());
    assert_eq!(result.unwrap().benchmark, qqq());
}

#[test]
fn explicit_non_qqq_etf_member_succeeds() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&aapl()), igv());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Available(&etf_set()));
    assert!(result.is_ok());
    assert_eq!(result.unwrap().benchmark, igv());
}

#[test]
fn explicit_non_qqq_not_in_etf_fails() {
    let mut config = BenchmarkConfig::default();
    let spy = Security::new(Market::Us, "SPY");
    config.overrides.insert(key(&aapl()), spy.clone());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Available(&etf_set()));
    assert!(matches!(
        result,
        Err(BenchmarkResolutionError::ExplicitBenchmarkNotInEtfGroup { .. })
    ));
}

#[test]
fn explicit_non_qqq_membership_unavailable_fails() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&aapl()), igv());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Unavailable);
    assert!(matches!(
        result,
        Err(BenchmarkResolutionError::EtfMembershipUnavailable { .. })
    ));
}

#[test]
fn invalid_subject_fails() {
    let config = BenchmarkConfig::default();
    let invalid = Security::new(Market::Unknown("unknown".to_string()), "QQQ");
    let result = resolve_benchmark(&config, &invalid, EtfMembershipView::Available(&etf_set()));
    assert!(matches!(
        result,
        Err(BenchmarkResolutionError::InvalidSubject { .. })
    ));
}

#[test]
fn empty_code_subject_fails() {
    let config = BenchmarkConfig::default();
    let invalid = Security::new(Market::Us, "");
    let result = resolve_benchmark(&config, &invalid, EtfMembershipView::Available(&etf_set()));
    assert!(matches!(
        result,
        Err(BenchmarkResolutionError::InvalidSubject { .. })
    ));
}

#[test]
fn invalid_benchmark_fails() {
    let mut config = BenchmarkConfig::default();
    let invalid = Security::new(Market::Us, "");
    config.overrides.insert(key(&aapl()), invalid.clone());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Available(&etf_set()));
    assert!(matches!(
        result,
        Err(BenchmarkResolutionError::InvalidBenchmark { .. })
    ));
}

#[test]
fn self_benchmark_fails() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&igv()), igv());
    let result = resolve_benchmark(&config, &igv(), EtfMembershipView::Available(&etf_set()));
    assert!(matches!(
        result,
        Err(BenchmarkResolutionError::SelfBenchmarkNotSupported { .. })
    ));
}

#[test]
fn non_etf_subject_may_use_etf_benchmark() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&aapl()), igv());
    let result = resolve_benchmark(&config, &aapl(), EtfMembershipView::Available(&etf_set()));
    assert!(result.is_ok());
    assert_eq!(result.unwrap().benchmark, igv());
}

#[test]
fn deterministic_override_ordering() {
    let mut map: std::collections::BTreeMap<String, Security> = std::collections::BTreeMap::new();
    map.insert(key(&aapl()), igv());
    map.insert(
        key(&Security::new(Market::Us, "NVDA")),
        Security::new(Market::Us, "SOXX"),
    );
    let serialized = serde_json::to_string(&map).unwrap();
    let deserialized: std::collections::BTreeMap<String, Security> =
        serde_json::from_str(&serialized).unwrap();
    assert_eq!(map, deserialized);
}

#[test]
fn serialize_round_trip() {
    let config = BenchmarkConfig::default();
    let json = serde_json::to_string(&config).unwrap();
    let decoded: BenchmarkConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(config, decoded);
}

#[test]
fn resolver_uses_configured_default_and_explicit_assignment() {
    let mut config = BenchmarkConfig {
        default_benchmark: Security::new(Market::Us, "SPY"),
        ..Default::default()
    };
    config.overrides.insert(key(&aapl()), igv());
    assert_eq!(config.resolve(&aapl()).0, igv());
    assert_eq!(
        config.resolve(&Security::new(Market::Us, "MSFT")).0,
        config.default_benchmark
    );
}

#[test]
fn config_with_overrides_round_trip() {
    let mut config = BenchmarkConfig::default();
    config.overrides.insert(key(&aapl()), igv());
    config.overrides.insert(
        key(&Security::new(Market::Us, "MSFT")),
        Security::new(Market::Us, "SOXX"),
    );
    let json = serde_json::to_string(&config).unwrap();
    let decoded: BenchmarkConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(config, decoded);
}
