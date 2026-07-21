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
    /// Global default benchmark.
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

impl BenchmarkConfig {
    pub fn resolve(&self, subject: &Security) -> (Security, BenchmarkSource) {
        self.overrides
            .get(&security_key(subject))
            .cloned()
            .map(|benchmark| (benchmark, BenchmarkSource::Explicit))
            .unwrap_or_else(|| (self.default_benchmark.clone(), BenchmarkSource::Default))
    }

    pub fn set_override(&mut self, subject: Security, benchmark: Security) {
        self.overrides.insert(security_key(&subject), benchmark);
    }

    pub fn clear_override(&mut self, subject: &Security) {
        self.overrides.remove(&security_key(subject));
    }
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
    let default_qqq = config.default_benchmark.clone();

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
