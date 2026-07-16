use std::collections::{BTreeMap, BTreeSet};

use crate::{Market, Security};
use serde::{Deserialize, Serialize};

/// How a resolved benchmark was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BenchmarkSource {
    /// No explicit override; resolved to global default US.QQQ.
    Default,
    /// Subject has an explicitly configured benchmark.
    Explicit,
}

/// Canonical string key for a Security.
pub fn security_key(s: &Security) -> String {
    crate::api::helpers::format_symbol(s)
}

/// Manual benchmark configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkConfig {
    /// Global default benchmark (fixed to US.QQQ for this phase).
    pub default_benchmark: Security,
    /// Per-subject explicit overrides, keyed by canonical subject key.
    pub overrides: BTreeMap<String, Security>,
}

impl Default for BenchmarkConfig {
    fn default() -> Self {
        Self {
            default_benchmark: Security::new(Market::Us, "QQQ"),
            overrides: BTreeMap::new(),
        }
    }
}

/// A resolved benchmark for one subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBenchmark {
    pub subject: Security,
    pub benchmark: Security,
    pub source: BenchmarkSource,
}

/// Errors that can occur during benchmark resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkResolutionError {
    /// The subject Security is invalid.
    InvalidSubject { subject: Security },
    /// The configured benchmark Security is invalid.
    InvalidBenchmark {
        subject: Security,
        benchmark: Security,
    },
    /// Explicit non-default benchmark is not in the authoritative ETF group.
    ExplicitBenchmarkNotInEtfGroup {
        subject: Security,
        benchmark: Security,
    },
    /// ETF membership is unavailable so an explicit non-QQQ benchmark cannot be validated.
    EtfMembershipUnavailable {
        subject: Security,
        benchmark: Security,
    },
    /// Subject and benchmark are identical (self-benchmark).
    SelfBenchmarkNotSupported { subject: Security },
}

impl std::fmt::Display for BenchmarkResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSubject { subject } => {
                write!(
                    f,
                    "invalid benchmark subject: {}",
                    crate::api::helpers::format_symbol(subject)
                )
            }
            Self::InvalidBenchmark { subject, benchmark } => {
                write!(
                    f,
                    "invalid benchmark for subject {}: {}",
                    crate::api::helpers::format_symbol(subject),
                    crate::api::helpers::format_symbol(benchmark)
                )
            }
            Self::ExplicitBenchmarkNotInEtfGroup { subject, benchmark } => {
                write!(
                    f,
                    "explicit benchmark {} for subject {} is not in the ETF group",
                    crate::api::helpers::format_symbol(benchmark),
                    crate::api::helpers::format_symbol(subject)
                )
            }
            Self::EtfMembershipUnavailable { subject, benchmark } => {
                write!(f, "cannot validate explicit benchmark {} for subject {} because ETF membership is unavailable",
                    crate::api::helpers::format_symbol(benchmark),
                    crate::api::helpers::format_symbol(subject))
            }
            Self::SelfBenchmarkNotSupported { subject } => {
                write!(
                    f,
                    "self-benchmark is not supported for subject {}",
                    crate::api::helpers::format_symbol(subject)
                )
            }
        }
    }
}

impl std::error::Error for BenchmarkResolutionError {}

/// View of authoritative ETF membership for validation purposes.
#[derive(Debug, Clone)]
pub enum EtfMembershipView<'a> {
    Available(&'a BTreeSet<Security>),
    Unavailable,
}

/// Resolve the effective benchmark for a subject.
///
/// # Rules
///
/// - No override: returns default US.QQQ with source `Default`.
/// - Explicit US.QQQ: succeeds without ETF membership, source `Explicit`.
/// - Explicit non-QQQ in ETF group: succeeds, source `Explicit`.
/// - Explicit non-QQQ not in ETF group: returns typed error.
/// - Explicit non-QQQ with unavailable ETF membership: returns typed error.
/// - Self-benchmark (subject == benchmark): returns typed error.
pub fn resolve_benchmark(
    config: &BenchmarkConfig,
    subject: &Security,
    etf_membership: EtfMembershipView<'_>,
) -> Result<ResolvedBenchmark, BenchmarkResolutionError> {
    let default_qqq = Security::new(Market::Us, "QQQ");

    // Validate subject
    if matches!(subject.market, Market::Unknown(_)) || subject.code.is_empty() {
        return Err(BenchmarkResolutionError::InvalidSubject {
            subject: subject.clone(),
        });
    }

    // Find explicit override for this subject by canonical key
    let explicit = config.overrides.get(&security_key(subject));

    match explicit {
        None => {
            // No override -> default QQQ
            Ok(ResolvedBenchmark {
                subject: subject.clone(),
                benchmark: default_qqq,
                source: BenchmarkSource::Default,
            })
        }
        Some(benchmark) => {
            // Validate benchmark
            if matches!(benchmark.market, Market::Unknown(_)) || benchmark.code.is_empty() {
                return Err(BenchmarkResolutionError::InvalidBenchmark {
                    subject: subject.clone(),
                    benchmark: benchmark.clone(),
                });
            }

            // Self-benchmark check
            if benchmark == subject {
                return Err(BenchmarkResolutionError::SelfBenchmarkNotSupported {
                    subject: subject.clone(),
                });
            }

            // Explicit QQQ always succeeds
            if benchmark == &default_qqq {
                return Ok(ResolvedBenchmark {
                    subject: subject.clone(),
                    benchmark: default_qqq,
                    source: BenchmarkSource::Explicit,
                });
            }

            // Explicit non-QQQ requires ETF membership validation
            match etf_membership {
                EtfMembershipView::Available(members) => {
                    if members.contains(benchmark) {
                        Ok(ResolvedBenchmark {
                            subject: subject.clone(),
                            benchmark: benchmark.clone(),
                            source: BenchmarkSource::Explicit,
                        })
                    } else {
                        Err(BenchmarkResolutionError::ExplicitBenchmarkNotInEtfGroup {
                            subject: subject.clone(),
                            benchmark: benchmark.clone(),
                        })
                    }
                }
                EtfMembershipView::Unavailable => {
                    Err(BenchmarkResolutionError::EtfMembershipUnavailable {
                        subject: subject.clone(),
                        benchmark: benchmark.clone(),
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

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
        let mut map: std::collections::BTreeMap<String, Security> =
            std::collections::BTreeMap::new();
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
}

/// A validated snapshot of benchmark configuration.
#[derive(Debug, Clone)]
pub struct ValidatedBenchmarkConfig {
    pub default_benchmark: Security,
    pub overrides: BTreeMap<String, Security>,
    pub config_generation: u64,
    pub validated_at: std::time::Instant,
}

/// Membership state for benchmark validation.
#[derive(Debug, Clone)]
pub enum BenchmarkMembershipState {
    Unavailable,
    Loading,
    Ready {
        members: BTreeSet<Security>,
        version: u64,
    },
    Error(String),
}

/// Validation result for a single override entry.
#[derive(Debug, Clone)]
pub enum OverrideValidationResult {
    Valid,
    ExplicitQqqWithoutMembership,
    ExplicitBenchmarkNotInEtfGroup { benchmark: Security },
    EtfMembershipUnavailable,
    InvalidBenchmark { benchmark: Security },
    SelfBenchmark,
}

/// Validate a BenchmarkConfig against ETF membership and produce a validated snapshot.
pub fn validate_benchmark_config(
    config: &BenchmarkConfig,
    etf_membership: &BenchmarkMembershipState,
    config_generation: u64,
) -> Result<ValidatedBenchmarkConfig, Vec<(String, OverrideValidationResult)>> {
    use std::collections::BTreeSet as BSet;
    let qqq = Security::new(Market::Us, "QQQ");
    let mut errors: Vec<(String, OverrideValidationResult)> = Vec::new();
    let mut valid_overrides: BTreeMap<String, Security> = BTreeMap::new();

    let members: Option<BSet<Security>> = match etf_membership {
        BenchmarkMembershipState::Ready { members, .. } => Some(members.clone()),
        _ => None,
    };

    for (subject_key, benchmark) in &config.overrides {
        // Self-benchmark check
        let subject_parts: Vec<&str> = subject_key.splitn(2, '.').collect();
        if subject_parts.len() == 2 {
            let market = match subject_parts[0] {
                "US" => Market::Us,
                "HK" => Market::Hk,
                "CN" => Market::Cn,
                _ => Market::Unknown(subject_parts[0].to_string()),
            };
            let subj = Security::new(market, subject_parts[1]);
            if subj == *benchmark {
                errors.push((subject_key.clone(), OverrideValidationResult::SelfBenchmark));
                continue;
            }
        }

        // Benchmark validation
        if matches!(benchmark.market, Market::Unknown(_)) || benchmark.code.is_empty() {
            errors.push((
                subject_key.clone(),
                OverrideValidationResult::InvalidBenchmark {
                    benchmark: benchmark.clone(),
                },
            ));
            continue;
        }

        // Explicit QQQ
        if *benchmark == qqq {
            valid_overrides.insert(subject_key.clone(), benchmark.clone());
            continue;
        }

        // Explicit non-QQQ requires membership
        match &members {
            Some(m) => {
                if m.contains(benchmark) {
                    valid_overrides.insert(subject_key.clone(), benchmark.clone());
                } else {
                    errors.push((
                        subject_key.clone(),
                        OverrideValidationResult::ExplicitBenchmarkNotInEtfGroup {
                            benchmark: benchmark.clone(),
                        },
                    ));
                }
            }
            None => {
                errors.push((
                    subject_key.clone(),
                    OverrideValidationResult::EtfMembershipUnavailable,
                ));
            }
        }
    }

    if errors.is_empty() {
        Ok(ValidatedBenchmarkConfig {
            default_benchmark: config.default_benchmark.clone(),
            overrides: valid_overrides,
            config_generation,
            validated_at: std::time::Instant::now(),
        })
    } else {
        Err(errors)
    }
}

/// Check if an unsupported global benchmark is configured (only US.QQQ accepted).
pub fn check_global_benchmark(config: &BenchmarkConfig) -> Result<(), String> {
    let qqq = Security::new(Market::Us, "QQQ");
    if config.default_benchmark != qqq {
        return Err(format!(
            "unsupported global benchmark: expected US.QQQ, got {}",
            crate::api::helpers::format_symbol(&config.default_benchmark)
        ));
    }
    Ok(())
}
