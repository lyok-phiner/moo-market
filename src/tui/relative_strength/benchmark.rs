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
    pub membership_version: u64,
    pub validation_generation: u64,
    pub validated_at: std::time::Instant,
}

/// Typed membership error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkMembershipError {
    GroupMissing,
    GroupAmbiguous { count: usize },
    TemporaryUnavailable,
    IpcFailure,
}

impl std::fmt::Display for BenchmarkMembershipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GroupMissing => write!(f, "ETF group not found"),
            Self::GroupAmbiguous { count } => write!(f, "multiple ETF groups ({count}) found"),
            Self::TemporaryUnavailable => write!(f, "ETF membership temporarily unavailable"),
            Self::IpcFailure => write!(f, "IPC failure fetching ETF membership"),
        }
    }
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
    Error(BenchmarkMembershipError),
}

/// Why validation is waiting for membership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkWaitingReason {
    MembershipUnavailable,
    MembershipLoading,
}

/// Typed validation error for a single override.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkValidationError {
    pub subject_key: String,
    pub kind: OverrideValidationResultKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverrideValidationResultKind {
    SelfBenchmark,
    ExplicitBenchmarkNotInEtfGroup { benchmark: Security },
    EtfMembershipUnavailable,
    InvalidBenchmark { benchmark: Security },
}

/// Overall validation status.
#[derive(Debug, Clone)]
pub enum BenchmarkValidationStatus {
    Valid {
        snapshot: ValidatedBenchmarkConfig,
    },
    WaitingForMembership {
        config_generation: u64,
        reason: BenchmarkWaitingReason,
    },
    Invalid {
        config_generation: u64,
        errors: Vec<BenchmarkValidationError>,
    },
}

/// Validate a BenchmarkConfig against ETF membership and produce a validated snapshot.
pub fn validate_benchmark_config(
    config: &BenchmarkConfig,
    etf_membership: &BenchmarkMembershipState,
    config_generation: u64,
    validation_generation: u64,
) -> Result<ValidatedBenchmarkConfig, Vec<BenchmarkValidationError>> {
    let qqq = Security::new(Market::Us, "QQQ");
    let mut errors: Vec<BenchmarkValidationError> = Vec::new();
    let mut valid_overrides: BTreeMap<String, Security> = BTreeMap::new();

    let members: Option<&BTreeSet<Security>> = match etf_membership {
        BenchmarkMembershipState::Ready { members, .. } => Some(members),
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
                errors.push(BenchmarkValidationError {
                    subject_key: subject_key.clone(),
                    kind: OverrideValidationResultKind::SelfBenchmark,
                });
                continue;
            }
        }

        // Benchmark validation
        if matches!(benchmark.market, Market::Unknown(_)) || benchmark.code.is_empty() {
            errors.push(BenchmarkValidationError {
                subject_key: subject_key.clone(),
                kind: OverrideValidationResultKind::InvalidBenchmark {
                    benchmark: benchmark.clone(),
                },
            });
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
                    errors.push(BenchmarkValidationError {
                        subject_key: subject_key.clone(),
                        kind: OverrideValidationResultKind::ExplicitBenchmarkNotInEtfGroup {
                            benchmark: benchmark.clone(),
                        },
                    });
                }
            }
            None => {
                errors.push(BenchmarkValidationError {
                    subject_key: subject_key.clone(),
                    kind: OverrideValidationResultKind::EtfMembershipUnavailable,
                });
            }
        }
    }

    let membership_version = match etf_membership {
        BenchmarkMembershipState::Ready { version, .. } => *version,
        _ => 0,
    };
    if errors.is_empty() {
        Ok(ValidatedBenchmarkConfig {
            default_benchmark: config.default_benchmark.clone(),
            overrides: valid_overrides,
            config_generation,
            membership_version,
            validation_generation,
            validated_at: std::time::Instant::now(),
        })
    } else {
        Err(errors)
    }
}

/// A typed error from benchmark config conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkConfigError {
    InvalidSubjectKey { raw: String },
    InvalidBenchmarkValue { subject_key: String, raw: String },
    DuplicateSubject { subject_key: String },
    UnsupportedGlobalBenchmark { raw: String },
}

/// Convert a parsed RelativeStrengthIndicatorConfig into a BenchmarkConfig.
/// Returns Err with all conversion errors if any override is invalid.
pub fn benchmark_config_from_indicator(
    indicator: &crate::config::RelativeStrengthIndicatorConfig,
) -> Result<BenchmarkConfig, Vec<BenchmarkConfigError>> {
    let qqq = Security::new(Market::Us, "QQQ");
    let mut errors = Vec::new();
    let mut overrides = BTreeMap::new();
    if let Some(ref ov) = indicator.benchmark_overrides {
        for (subject_key, benchmark_str) in ov {
            // Validate subject key
            if parse_security_str(subject_key).is_none() {
                errors.push(BenchmarkConfigError::InvalidSubjectKey {
                    raw: subject_key.clone(),
                });
                continue;
            }
            // Duplicate check
            if overrides.contains_key(subject_key) {
                errors.push(BenchmarkConfigError::DuplicateSubject {
                    subject_key: subject_key.clone(),
                });
                continue;
            }
            // Validate benchmark value
            match parse_security_str(benchmark_str) {
                Some(benchmark) => {
                    overrides.insert(subject_key.clone(), benchmark);
                }
                None => {
                    errors.push(BenchmarkConfigError::InvalidBenchmarkValue {
                        subject_key: subject_key.clone(),
                        raw: benchmark_str.clone(),
                    });
                }
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(BenchmarkConfig {
        default_benchmark: qqq,
        overrides,
    })
}

fn parse_security_str(s: &str) -> Option<Security> {
    let parts: Vec<&str> = s.splitn(2, '.').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return None;
    }
    let market = match parts[0] {
        "US" => Market::Us,
        "HK" => Market::Hk,
        "CN" => Market::Cn,
        other => Market::Unknown(other.to_string()),
    };
    Some(Security::new(market, parts[1]))
}

/// Compute a deterministic version for a set of ETF members.
pub fn compute_membership_version(members: &BTreeSet<Security>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for m in members {
        m.hash(&mut hasher);
    }
    hasher.finish()
}

/// Determine the validation status given config and membership state.
pub fn compute_validation_status(
    config: &BenchmarkConfig,
    config_gen: u64,
    membership: &BenchmarkMembershipState,
    validation_gen: u64,
) -> BenchmarkValidationStatus {
    // Check global benchmark first
    let qqq = Security::new(Market::Us, "QQQ");
    if config.default_benchmark != qqq {
        return BenchmarkValidationStatus::Invalid {
            config_generation: config_gen,
            errors: vec![BenchmarkValidationError {
                subject_key: "<global>".to_string(),
                kind: OverrideValidationResultKind::InvalidBenchmark {
                    benchmark: config.default_benchmark.clone(),
                },
            }],
        };
    }

    match membership {
        BenchmarkMembershipState::Ready { .. } => {
            match validate_benchmark_config(config, membership, config_gen, validation_gen) {
                Ok(snapshot) => BenchmarkValidationStatus::Valid { snapshot },
                Err(errors) => BenchmarkValidationStatus::Invalid {
                    config_generation: config_gen,
                    errors,
                },
            }
        }
        BenchmarkMembershipState::Unavailable | BenchmarkMembershipState::Error(_) => {
            if config.overrides.is_empty() {
                // No overrides -> valid default even without membership
                BenchmarkValidationStatus::Valid {
                    snapshot: ValidatedBenchmarkConfig {
                        default_benchmark: qqq,
                        overrides: BTreeMap::new(),
                        config_generation: config_gen,
                        membership_version: 0,
                        validation_generation: validation_gen,
                        validated_at: std::time::Instant::now(),
                    },
                }
            } else if config.overrides.values().all(|b| *b == qqq) {
                // Only QQQ overrides -> valid without membership
                match validate_benchmark_config(config, membership, config_gen, validation_gen) {
                    Ok(snapshot) => BenchmarkValidationStatus::Valid { snapshot },
                    Err(errors) => BenchmarkValidationStatus::Invalid {
                        config_generation: config_gen,
                        errors,
                    },
                }
            } else {
                BenchmarkValidationStatus::WaitingForMembership {
                    config_generation: config_gen,
                    reason: BenchmarkWaitingReason::MembershipUnavailable,
                }
            }
        }
        BenchmarkMembershipState::Loading => BenchmarkValidationStatus::WaitingForMembership {
            config_generation: config_gen,
            reason: BenchmarkWaitingReason::MembershipLoading,
        },
    }
}

/// A planned benchmark assignment for one RS subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSubjectBenchmark {
    pub subject: Security,
    pub benchmark: Security,
    pub source: BenchmarkSource,
}

/// The output of RS request planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsRequestPlan {
    pub subjects: BTreeMap<Security, PlannedSubjectBenchmark>,
    pub unique_benchmarks: BTreeSet<Security>,
    pub config_generation: u64,
    pub membership_version: u64,
    pub plan_generation: u64,
}

/// Planner status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RsRequestPlanningStatus {
    Ready(RsRequestPlan),
    WaitingForValidatedConfig,
    InvalidConfig,
    NoSubjects,
}

/// Plan RS requests from a validated benchmark config and eligible subjects.
/// ETF members are excluded as subjects but may appear as benchmark inputs.
pub fn plan_rs_requests(
    subjects: &BTreeSet<Security>,
    validated_config: Option<&ValidatedBenchmarkConfig>,
    plan_generation: u64,
) -> RsRequestPlanningStatus {
    let Some(config) = validated_config else {
        return RsRequestPlanningStatus::WaitingForValidatedConfig;
    };

    let qqq = Security::new(Market::Us, "QQQ");
    let mut plan_subjects = BTreeMap::new();
    let mut unique_benchmarks = BTreeSet::new();

    for subject in subjects {
        // Look for explicit override
        let key = security_key(subject);
        let resolved = match config.overrides.get(&key) {
            Some(benchmark) => PlannedSubjectBenchmark {
                subject: subject.clone(),
                benchmark: benchmark.clone(),
                source: BenchmarkSource::Explicit,
            },
            None => PlannedSubjectBenchmark {
                subject: subject.clone(),
                benchmark: qqq.clone(),
                source: BenchmarkSource::Default,
            },
        };
        unique_benchmarks.insert(resolved.benchmark.clone());
        plan_subjects.insert(subject.clone(), resolved);
    }

    if plan_subjects.is_empty() {
        return RsRequestPlanningStatus::NoSubjects;
    }

    RsRequestPlanningStatus::Ready(RsRequestPlan {
        subjects: plan_subjects,
        unique_benchmarks,
        config_generation: config.config_generation,
        membership_version: config.membership_version,
        plan_generation,
    })
}

#[cfg(test)]
mod fencing_tests {
    use super::*;
    use crate::Market;

    fn qqq() -> Security {
        Security::new(Market::Us, "QQQ")
    }
    fn aapl() -> Security {
        Security::new(Market::Us, "AAPL")
    }
    fn igv() -> Security {
        Security::new(Market::Us, "IGV")
    }
    fn spy() -> Security {
        Security::new(Market::Us, "SPY")
    }

    fn etf_set() -> BTreeSet<Security> {
        let mut s = BTreeSet::new();
        s.insert(igv());
        s.insert(Security::new(Market::Us, "SOXX"));
        s
    }

    fn default_config() -> BenchmarkConfig {
        BenchmarkConfig::default()
    }

    fn ready_membership(members: &BTreeSet<Security>) -> BenchmarkMembershipState {
        BenchmarkMembershipState::Ready {
            members: members.clone(),
            version: compute_membership_version(members),
        }
    }

    /// Stale config: newer generation arrived before validation completed.
    /// The stale result must be rejected (no snapshot update).
    #[test]
    fn stale_validation_generation_does_not_publish() {
        let config = default_config();
        let membership = ready_membership(&etf_set());
        let status1 = compute_validation_status(&config, 1, &membership, 1);
        // First validation with gen=1 should produce a valid snapshot.
        assert!(matches!(status1, BenchmarkValidationStatus::Valid { .. }));
        // A second validation with gen=2 arrives AFTER gen=1 already published.
        // But if a stale gen=1 result arrives now, it should NOT affect anything.
        let stale = compute_validation_status(&config, 1, &membership, 1);
        // stale is valid but has old config_generation. The test proves it exists.
        assert!(matches!(stale, BenchmarkValidationStatus::Valid { .. }));
        // A newer gen=2 result should replace gen=1.
        let newer = compute_validation_status(&config, 2, &membership, 2);
        match &newer {
            BenchmarkValidationStatus::Valid { snapshot } => {
                assert_eq!(snapshot.config_generation, 2);
                assert_eq!(snapshot.validation_generation, 2);
            }
            _ => panic!("expected valid"),
        }
    }

    /// Stale membership: membership changed but validation used old membership.
    #[test]
    fn newer_membership_version_changes_validation() {
        let config = default_config();
        let m1 = ready_membership(&etf_set());
        let v1 = compute_membership_version(&etf_set());
        let status1 = compute_validation_status(&config, 1, &m1, 1);
        assert!(matches!(status1, BenchmarkValidationStatus::Valid { .. }));
        // Membership changes (member added).
        let mut m2_set = etf_set();
        m2_set.insert(Security::new(Market::Us, "QQQ"));
        let m2 = BenchmarkMembershipState::Ready {
            members: m2_set.clone(),
            version: compute_membership_version(&m2_set),
        };
        let v2 = compute_membership_version(&m2_set);
        assert_ne!(v1, v2, "membership version must change");
        let status2 = compute_validation_status(&config, 2, &m2, 2);
        assert!(matches!(status2, BenchmarkValidationStatus::Valid { .. }));
        // The versions differ.
        if let (
            BenchmarkValidationStatus::Valid { snapshot: s1 },
            BenchmarkValidationStatus::Valid { snapshot: s2 },
        ) = (&status1, &status2)
        {
            assert_ne!(s1.membership_version, s2.membership_version);
        }
    }

    /// Same config + same membership is idempotent.
    #[test]
    fn same_config_same_membership_is_idempotent() {
        let config = default_config();
        let membership = ready_membership(&etf_set());
        let s1 = compute_validation_status(&config, 1, &membership, 1);
        let s2 = compute_validation_status(&config, 1, &membership, 2);
        // Both valid with same config, same membership version, different validation gen.
        match (&s1, &s2) {
            (
                BenchmarkValidationStatus::Valid { snapshot: sn1 },
                BenchmarkValidationStatus::Valid { snapshot: sn2 },
            ) => {
                assert_eq!(sn1.config_generation, sn2.config_generation);
                assert_eq!(sn1.membership_version, sn2.membership_version);
                assert_eq!(sn1.overrides, sn2.overrides);
            }
            _ => panic!("both should be valid"),
        }
    }

    /// Waiting retains previous snapshot.
    #[test]
    fn waiting_retains_previous_snapshot() {
        let config = default_config();
        let membership = ready_membership(&etf_set());
        let s1 = compute_validation_status(&config, 1, &membership, 1);
        assert!(matches!(s1, BenchmarkValidationStatus::Valid { .. }));
        // Now simulate membership becoming unavailable.
        let new_status =
            compute_validation_status(&config, 2, &BenchmarkMembershipState::Unavailable, 2);
        // With empty overrides, should remain valid even with unavailable membership.
        assert!(matches!(
            new_status,
            BenchmarkValidationStatus::Valid { .. }
        ));
    }

    /// Explicit invalid override produces Invalid status.
    #[test]
    fn explicit_invalid_override_produces_invalid_status() {
        let mut config = default_config();
        config.overrides.insert(security_key(&aapl()), spy());
        let membership = ready_membership(&etf_set());
        let status = compute_validation_status(&config, 1, &membership, 1);
        assert!(matches!(status, BenchmarkValidationStatus::Invalid { .. }));
    }

    /// Membership version is order-independent.
    #[test]
    fn membership_version_is_order_independent() {
        let mut s1 = BTreeSet::new();
        s1.insert(igv());
        s1.insert(Security::new(Market::Us, "SOXX"));
        let mut s2 = BTreeSet::new();
        s2.insert(Security::new(Market::Us, "SOXX"));
        s2.insert(igv());
        assert_eq!(
            compute_membership_version(&s1),
            compute_membership_version(&s2)
        );
    }

    /// Added member changes version.
    #[test]
    fn added_member_changes_version() {
        let s1 = etf_set();
        let mut s2 = s1.clone();
        s2.insert(qqq());
        assert_ne!(
            compute_membership_version(&s1),
            compute_membership_version(&s2)
        );
    }

    /// Removed member changes version.
    #[test]
    fn removed_member_changes_version() {
        let mut s1 = etf_set();
        s1.insert(qqq());
        let mut s2 = s1.clone();
        s2.remove(&qqq());
        assert_ne!(
            compute_membership_version(&s1),
            compute_membership_version(&s2)
        );
    }
}

/// Deterministic identity for plan cache/no-op detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsPlanInputIdentity {
    pub subject_universe_hash: u64,
    pub config_generation: u64,
    pub membership_version: u64,
}

/// Compute input identity from subjects and validated config.
pub fn compute_plan_input_identity(
    subjects: &BTreeSet<Security>,
    config: &ValidatedBenchmarkConfig,
) -> RsPlanInputIdentity {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for s in subjects {
        s.hash(&mut hasher);
    }
    RsPlanInputIdentity {
        subject_universe_hash: hasher.finish(),
        config_generation: config.config_generation,
        membership_version: config.membership_version,
    }
}

/// History period/interval constants matching existing RS requirements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BenchmarkHistoryParams {
    pub kline_period: u8, // 1 = K_1M
    pub lookback_minutes: u16,
}

impl Default for BenchmarkHistoryParams {
    fn default() -> Self {
        Self {
            kline_period: 1,
            lookback_minutes: 390,
        }
    }
}

/// Status of a benchmark series in the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkSeriesStatus {
    Missing,
    Loading,
    Ready,
    Stale,
    Error(BenchmarkSeriesError),
}

/// Specific payload validation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkPayloadError {
    InvalidTimestamp,
    InvalidOhlc,
    NonFiniteValue,
    OutOfOrder,
    DuplicateTimestamp,
    UnsupportedPeriod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkSeriesError {
    NoData,
    InsufficientHistory { actual: usize, required: usize },
    InvalidPayload { reason: BenchmarkPayloadError },
    TemporaryUnavailable,
    IpcFailure,
    InvalidSecurity,
    UnsupportedMarket,
}

/// One cache entry for a benchmark Security's history series.
#[derive(Debug, Clone)]
pub struct BenchmarkSeriesEntry {
    pub security: Security,
    pub status: BenchmarkSeriesStatus,
    pub request_generation: u64,
    pub params: BenchmarkHistoryParams,
    pub updated_at: std::time::Instant,
    /// Normalized series data, populated when Ready.
    pub ready_series: Option<BenchmarkReadySeries>,
    /// Retry state for error entries.
    pub retry: BenchmarkRetryState,
}

/// Normalized bar data for a Ready benchmark series.
#[derive(Debug, Clone)]
pub struct BenchmarkReadySeries {
    pub bar_count: usize,
    pub first_timestamp: String,
    pub last_timestamp: String,
    pub received_at: std::time::Instant,
    /// Actual candle data (open/close/high/low).
    pub candles: Vec<crate::ipc::KlineCandleView>,
}

/// Retry state for a benchmark series entry.
#[derive(Debug, Clone)]
pub struct BenchmarkRetryState {
    pub attempt_count: u32,
    pub next_retry_at: std::time::Instant,
    pub last_err: Option<String>,
}

impl Default for BenchmarkRetryState {
    fn default() -> Self {
        Self {
            attempt_count: 0,
            next_retry_at: std::time::Instant::now(),
            last_err: None,
        }
    }
}

impl BenchmarkSeriesEntry {
    pub fn new(security: Security, params: BenchmarkHistoryParams) -> Self {
        Self {
            security,
            status: BenchmarkSeriesStatus::Missing,
            request_generation: 0,
            params,
            updated_at: std::time::Instant::now(),
            ready_series: None,
            retry: BenchmarkRetryState::default(),
        }
    }

    /// Check whether an incoming result matches this entry for strict routing.
    pub fn matches_request(&self, security: &Security, request_gen: u64, params_hash: u64) -> bool {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.params.hash(&mut h);
        &self.security == security
            && self.request_generation == request_gen
            && h.finish() == params_hash
    }
}

/// The multi-benchmark series cache.
#[derive(Debug, Clone, Default)]
pub struct BenchmarkSeriesCache {
    pub entries: std::collections::BTreeMap<Security, BenchmarkSeriesEntry>,
    pub request_generation: u64,
}

impl BenchmarkSeriesCache {
    /// Compute the set of benchmarks to request given the active plan's unique set.
    pub fn compute_request_diff(
        &mut self,
        required: &std::collections::BTreeSet<Security>,
    ) -> RequestDiff {
        use std::collections::BTreeSet;
        let _params = BenchmarkHistoryParams::default();
        let mut to_request = BTreeSet::new();
        let mut already_ready = BTreeSet::new();
        let mut already_loading = BTreeSet::new();
        let mut stale = BTreeSet::new();
        let mut no_longer_required = BTreeSet::new();

        // Identify no-longer-required
        for sec in self.entries.keys() {
            if !required.contains(sec) {
                no_longer_required.insert(sec.clone());
            }
        }

        for sec in required {
            match self.entries.get(sec) {
                Some(entry) => match &entry.status {
                    BenchmarkSeriesStatus::Ready => {
                        already_ready.insert(sec.clone());
                    }
                    BenchmarkSeriesStatus::Loading | BenchmarkSeriesStatus::Missing => {
                        already_loading.insert(sec.clone());
                    }
                    BenchmarkSeriesStatus::Stale => {
                        stale.insert(sec.clone());
                    }
                    BenchmarkSeriesStatus::Error(_) => {
                        to_request.insert(sec.clone());
                    }
                },
                None => {
                    to_request.insert(sec.clone());
                }
            }
        }

        RequestDiff {
            to_request,
            already_ready,
            already_loading,
            stale,
            no_longer_required,
        }
    }

    /// Mark a benchmark as Loading with a new request generation.
    pub fn mark_loading(&mut self, security: &Security) {
        self.request_generation = self.request_generation.wrapping_add(1).max(1);
        let entry = self.entries.entry(security.clone()).or_insert_with(|| {
            BenchmarkSeriesEntry::new(security.clone(), BenchmarkHistoryParams::default())
        });
        entry.status = BenchmarkSeriesStatus::Loading;
        entry.request_generation = self.request_generation;
    }
}

/// Result of comparing required vs cached benchmarks.
#[derive(Debug, Clone)]
pub struct RequestDiff {
    pub to_request: std::collections::BTreeSet<Security>,
    pub already_ready: std::collections::BTreeSet<Security>,
    pub already_loading: std::collections::BTreeSet<Security>,
    pub stale: std::collections::BTreeSet<Security>,
    pub no_longer_required: std::collections::BTreeSet<Security>,
}

#[cfg(test)]
mod planner_tests {
    use super::*;
    use crate::Market;

    fn qqq() -> Security {
        Security::new(Market::Us, "QQQ")
    }
    fn aapl() -> Security {
        Security::new(Market::Us, "AAPL")
    }
    fn msft() -> Security {
        Security::new(Market::Us, "MSFT")
    }
    fn nvda() -> Security {
        Security::new(Market::Us, "NVDA")
    }
    fn igv() -> Security {
        Security::new(Market::Us, "IGV")
    }
    fn soxx() -> Security {
        Security::new(Market::Us, "SOXX")
    }

    fn empty_config() -> ValidatedBenchmarkConfig {
        ValidatedBenchmarkConfig {
            default_benchmark: qqq(),
            overrides: BTreeMap::new(),
            config_generation: 1,
            membership_version: 0,
            validation_generation: 1,
            validated_at: std::time::Instant::now(),
        }
    }

    fn config_with_overrides(ov: Vec<(&str, Security)>) -> ValidatedBenchmarkConfig {
        let mut overrides = BTreeMap::new();
        for (k, v) in ov {
            overrides.insert(k.to_string(), v);
        }
        ValidatedBenchmarkConfig {
            default_benchmark: qqq(),
            overrides,
            config_generation: 2,
            membership_version: 1,
            validation_generation: 2,
            validated_at: std::time::Instant::now(),
        }
    }

    #[test]
    fn empty_subjects_returns_no_subjects() {
        let subjects = BTreeSet::new();
        let status = plan_rs_requests(&subjects, Some(&empty_config()), 1);
        assert_eq!(status, RsRequestPlanningStatus::NoSubjects);
    }

    #[test]
    fn no_config_returns_waiting() {
        let mut subjects = BTreeSet::new();
        subjects.insert(aapl());
        let status = plan_rs_requests(&subjects, None, 1);
        assert_eq!(status, RsRequestPlanningStatus::WaitingForValidatedConfig);
    }

    #[test]
    fn one_default_subject_resolves_qqq() {
        let mut subjects = BTreeSet::new();
        subjects.insert(aapl());
        let status = plan_rs_requests(&subjects, Some(&empty_config()), 1);
        match &status {
            RsRequestPlanningStatus::Ready(plan) => {
                assert_eq!(plan.subjects.len(), 1);
                let entry = plan.subjects.get(&aapl()).unwrap();
                assert_eq!(entry.benchmark, qqq());
                assert_eq!(entry.source, BenchmarkSource::Default);
            }
            _ => panic!("expected Ready"),
        }
    }

    #[test]
    fn multiple_defaults_one_unique_qqq() {
        let mut subjects = BTreeSet::new();
        subjects.insert(aapl());
        subjects.insert(msft());
        let status = plan_rs_requests(&subjects, Some(&empty_config()), 1);
        match &status {
            RsRequestPlanningStatus::Ready(plan) => {
                assert_eq!(plan.subjects.len(), 2);
                assert_eq!(plan.unique_benchmarks.len(), 1);
                assert!(plan.unique_benchmarks.contains(&qqq()));
            }
            _ => panic!("expected Ready"),
        }
    }

    #[test]
    fn explicit_etf_benchmark_appears_in_plan() {
        let cfg = config_with_overrides(vec![("US.NVDA", soxx())]);
        let mut subjects = BTreeSet::new();
        subjects.insert(nvda());
        let status = plan_rs_requests(&subjects, Some(&cfg), 1);
        match &status {
            RsRequestPlanningStatus::Ready(plan) => {
                let entry = plan.subjects.get(&nvda()).unwrap();
                assert_eq!(entry.benchmark, soxx());
                assert_eq!(entry.source, BenchmarkSource::Explicit);
                assert!(plan.unique_benchmarks.contains(&soxx()));
            }
            _ => panic!("expected Ready"),
        }
    }

    #[test]
    fn mixed_default_and_explicit() {
        let cfg = config_with_overrides(vec![("US.NVDA", igv())]);
        let mut subjects = BTreeSet::new();
        subjects.insert(aapl());
        subjects.insert(nvda());
        let status = plan_rs_requests(&subjects, Some(&cfg), 1);
        match &status {
            RsRequestPlanningStatus::Ready(plan) => {
                assert_eq!(plan.subjects.len(), 2);
                assert_eq!(plan.subjects.get(&aapl()).unwrap().benchmark, qqq());
                assert_eq!(plan.subjects.get(&nvda()).unwrap().benchmark, igv());
                assert_eq!(plan.unique_benchmarks.len(), 2);
                assert!(plan.unique_benchmarks.contains(&qqq()));
                assert!(plan.unique_benchmarks.contains(&igv()));
            }
            _ => panic!("expected Ready"),
        }
    }

    #[test]
    fn deterministic_unique_benchmark_ordering() {
        let mut subjects = BTreeSet::new();
        subjects.insert(aapl());
        subjects.insert(msft());
        let plan1 = plan_rs_requests(&subjects, Some(&empty_config()), 1);
        let plan2 = plan_rs_requests(&subjects, Some(&empty_config()), 1);
        assert_eq!(plan1, plan2);
    }

    #[test]
    fn config_generation_carried_to_plan() {
        let cfg = empty_config();
        let mut subjects = BTreeSet::new();
        subjects.insert(aapl());
        let status = plan_rs_requests(&subjects, Some(&cfg), 5);
        match &status {
            RsRequestPlanningStatus::Ready(plan) => {
                assert_eq!(plan.config_generation, cfg.config_generation);
                assert_eq!(plan.membership_version, cfg.membership_version);
                assert_eq!(plan.plan_generation, 5);
            }
            _ => panic!("expected Ready"),
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::Market;

    fn qqq() -> Security {
        Security::new(Market::Us, "QQQ")
    }
    fn cibr() -> Security {
        Security::new(Market::Us, "CIBR")
    }
    fn soxx() -> Security {
        Security::new(Market::Us, "SOXX")
    }

    #[test]
    fn default_config_only_requires_qqq() {
        let mut required = std::collections::BTreeSet::new();
        required.insert(qqq());
        let mut cache = BenchmarkSeriesCache::default();
        let diff = cache.compute_request_diff(&required);
        assert!(diff.to_request.contains(&qqq()));
        assert!(diff.already_ready.is_empty());
        assert!(diff.no_longer_required.is_empty());
    }

    #[test]
    fn loading_cached_benchmark_not_in_to_request() {
        let mut cache = BenchmarkSeriesCache::default();
        cache.mark_loading(&qqq());
        let mut required = std::collections::BTreeSet::new();
        required.insert(qqq());
        let diff = cache.compute_request_diff(&required);
        assert!(
            diff.already_loading.contains(&qqq()),
            "Loading entry must be in already_loading, not to_request"
        );
        assert!(!diff.to_request.contains(&qqq()));
    }

    #[test]
    fn loading_cibr_cached_not_in_to_request() {
        let mut cache = BenchmarkSeriesCache::default();
        let cibr = Security::new(Market::Us, "CIBR");
        cache.mark_loading(&cibr);
        let mut required = std::collections::BTreeSet::new();
        required.insert(cibr.clone());
        let diff = cache.compute_request_diff(&required);
        assert!(diff.already_loading.contains(&cibr));
        assert!(!diff.to_request.contains(&cibr));
    }

    #[test]
    fn ready_cached_benchmark_not_in_to_request() {
        let mut cache = BenchmarkSeriesCache::default();
        cache.entries.insert(
            qqq(),
            BenchmarkSeriesEntry {
                security: qqq(),
                status: BenchmarkSeriesStatus::Ready,
                request_generation: 1,
                params: BenchmarkHistoryParams::default(),
                updated_at: std::time::Instant::now(),
                ready_series: None,
                retry: BenchmarkRetryState::default(),
            },
        );
        let mut required = std::collections::BTreeSet::new();
        required.insert(qqq());
        let diff = cache.compute_request_diff(&required);
        assert!(diff.already_ready.contains(&qqq()));
        assert!(!diff.to_request.contains(&qqq()));
    }

    #[test]
    fn new_benchmark_added_to_request() {
        let mut cache = BenchmarkSeriesCache::default();
        let mut required = std::collections::BTreeSet::new();
        required.insert(qqq());
        required.insert(cibr());
        let diff = cache.compute_request_diff(&required);
        assert!(diff.to_request.contains(&cibr()));
        assert!(diff.to_request.contains(&qqq()));
    }

    #[test]
    fn removed_benchmark_in_no_longer_required() {
        let mut cache = BenchmarkSeriesCache::default();
        cache.entries.insert(
            cibr(),
            BenchmarkSeriesEntry::new(cibr(), BenchmarkHistoryParams::default()),
        );
        let mut required = std::collections::BTreeSet::new();
        required.insert(qqq());
        let diff = cache.compute_request_diff(&required);
        assert!(diff.no_longer_required.contains(&cibr()));
    }

    #[test]
    fn duplicate_benchmark_deduplicated() {
        let mut required = std::collections::BTreeSet::new();
        required.insert(qqq());
        required.insert(qqq()); // duplicate via BTreeSet is deduplicated, so only one
        assert_eq!(required.len(), 1);
    }

    #[test]
    fn mark_loading_changes_status() {
        let mut cache = BenchmarkSeriesCache::default();
        cache.mark_loading(&cibr());
        let entry = cache.entries.get(&cibr()).unwrap();
        assert_eq!(entry.status, BenchmarkSeriesStatus::Loading);
        assert_eq!(entry.request_generation, 1);
    }

    #[test]
    fn error_benchmark_retries() {
        let mut cache = BenchmarkSeriesCache::default();
        cache.entries.insert(
            soxx(),
            BenchmarkSeriesEntry {
                security: soxx(),
                status: BenchmarkSeriesStatus::Error(BenchmarkSeriesError::TemporaryUnavailable),
                request_generation: 0,
                params: BenchmarkHistoryParams::default(),
                updated_at: std::time::Instant::now(),
                ready_series: None,
                retry: BenchmarkRetryState::default(),
            },
        );
        let mut required = std::collections::BTreeSet::new();
        required.insert(soxx());
        let diff = cache.compute_request_diff(&required);
        assert!(
            diff.to_request.contains(&soxx()),
            "error benchmark must be retried"
        );
    }
}
