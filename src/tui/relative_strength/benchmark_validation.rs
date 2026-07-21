use super::benchmark_config::BenchmarkConfig;
use crate::{Market, Security};
use std::collections::{BTreeMap, BTreeSet};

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

fn members_for_validation(membership: &BenchmarkMembershipState) -> Option<&BTreeSet<Security>> {
    match membership {
        BenchmarkMembershipState::Ready { members, .. } => Some(members),
        _ => None,
    }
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

    if matches!(config.default_benchmark.market, Market::Unknown(_))
        || config.default_benchmark.code.is_empty()
    {
        errors.push(BenchmarkValidationError {
            subject_key: "<global>".to_string(),
            kind: OverrideValidationResultKind::InvalidBenchmark {
                benchmark: config.default_benchmark.clone(),
            },
        });
    } else if config.default_benchmark != qqq {
        match members_for_validation(etf_membership) {
            Some(members) if members.contains(&config.default_benchmark) => {}
            Some(_) => errors.push(BenchmarkValidationError {
                subject_key: "<global>".to_string(),
                kind: OverrideValidationResultKind::ExplicitBenchmarkNotInEtfGroup {
                    benchmark: config.default_benchmark.clone(),
                },
            }),
            None => errors.push(BenchmarkValidationError {
                subject_key: "<global>".to_string(),
                kind: OverrideValidationResultKind::EtfMembershipUnavailable,
            }),
        }
    }

    let members: Option<&BTreeSet<Security>> = members_for_validation(etf_membership);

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
    let default_benchmark = parse_security_str(&indicator.benchmark).ok_or_else(|| {
        vec![BenchmarkConfigError::UnsupportedGlobalBenchmark {
            raw: indicator.benchmark.clone(),
        }]
    })?;
    Ok(BenchmarkConfig {
        default_benchmark,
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
            let qqq = Security::new(Market::Us, "QQQ");
            let only_qqq =
                config.default_benchmark == qqq && config.overrides.values().all(|b| *b == qqq);
            if only_qqq {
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
