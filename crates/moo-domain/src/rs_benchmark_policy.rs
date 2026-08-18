//! Versioned, canonical benchmark policy for relative strength.

use crate::{DomainError, Market, Security, Symbol};
use std::collections::BTreeMap;

pub const CURRENT_RS_BENCHMARK_POLICY_VERSION: u32 = 1;
pub const CUMULATIVE_RS_FORMULA_VERSION: u32 = 2;
pub use crate::benchmark_registry::RS_BENCHMARK_UNIVERSE as APPROVED_RS_BENCHMARKS;

#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct BenchmarkId(Symbol);

impl BenchmarkId {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, DomainError> {
        let raw = value.as_ref().to_string();
        let symbol = Symbol::parse_qualified(&raw)?;
        let (market, code) = symbol.as_str().split_once('.').expect("qualified symbol");
        if market != "US" || !APPROVED_RS_BENCHMARKS.contains(&code) {
            return Err(DomainError::BenchmarkNotInEtf25 { value: raw });
        }
        Ok(Self(symbol))
    }

    pub fn us(code: impl AsRef<str>) -> Result<Self, DomainError> {
        Self::parse(format!("US.{}", code.as_ref()))
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        Self::parse(self.as_str()).map(|_| ())
    }
    pub fn symbol(&self) -> &Symbol {
        &self.0
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
    pub fn security(&self) -> Security {
        Security::new(Market::Us, self.0.as_str().split_once('.').unwrap().1)
    }

    pub fn candidates() -> Vec<Self> {
        crate::benchmark_registry::BenchmarkRegistry::approved_benchmarks()
            .filter_map(|code| Self::us(code).ok())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RsBenchmarkPolicy {
    pub version: u32,
    pub default: BenchmarkId,
    #[serde(default)]
    pub market_overrides: BTreeMap<String, BenchmarkId>,
    #[serde(default)]
    pub symbol_overrides: BTreeMap<Symbol, BenchmarkId>,
}

impl Default for RsBenchmarkPolicy {
    fn default() -> Self {
        Self {
            version: CURRENT_RS_BENCHMARK_POLICY_VERSION,
            default: BenchmarkId::us("QQQ").expect("QQQ is approved"),
            market_overrides: BTreeMap::new(),
            symbol_overrides: BTreeMap::new(),
        }
    }
}

impl RsBenchmarkPolicy {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.version != CURRENT_RS_BENCHMARK_POLICY_VERSION {
            return Err(DomainError::InvalidBenchmark {
                value: format!("unsupported policy version {}", self.version),
            });
        }
        self.default.validate()?;
        for benchmark in self
            .market_overrides
            .values()
            .chain(self.symbol_overrides.values())
        {
            benchmark.validate()?;
        }
        Ok(())
    }

    pub fn resolve_benchmark_for(&self, subject: &Symbol) -> BenchmarkId {
        self.resolve(subject)
    }

    pub fn resolve(&self, subject: &Symbol) -> BenchmarkId {
        self.symbol_overrides
            .get(subject)
            .cloned()
            .or_else(|| {
                subject
                    .as_str()
                    .split_once('.')
                    .and_then(|(market, _)| self.market_overrides.get(market).cloned())
            })
            .unwrap_or_else(|| self.default.clone())
    }

    pub fn context_for(&self, subject: &Symbol) -> RsComputationContext {
        RsComputationContext {
            benchmark: self.resolve(subject),
            formula_version: CUMULATIVE_RS_FORMULA_VERSION,
            benchmark_policy_version: self.version,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RsComputationContext {
    pub benchmark: BenchmarkId,
    pub formula_version: u32,
    pub benchmark_policy_version: u32,
}

impl RsComputationContext {
    pub fn compatible_with(&self, other: &Self) -> bool {
        self == other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_is_qualified_qqq() {
        assert_eq!(RsBenchmarkPolicy::default().default.as_str(), "US.QQQ");
    }
    #[test]
    fn resolution_precedence_is_future_safe() {
        let mut p = RsBenchmarkPolicy::default();
        p.market_overrides
            .insert("US".into(), BenchmarkId::us("SPY").unwrap());
        let subject = Symbol::parse_qualified("US.AAPL").unwrap();
        assert_eq!(p.resolve(&subject).as_str(), "US.SPY");
        p.symbol_overrides
            .insert(subject.clone(), BenchmarkId::us("IWM").unwrap());
        assert_eq!(p.resolve(&subject).as_str(), "US.IWM");
    }
    #[test]
    fn rejects_non_us_or_unapproved_benchmark() {
        assert!(BenchmarkId::parse("HK.00700").is_err());
        assert!(BenchmarkId::parse("US.AAPL").is_err());
    }
    #[test]
    fn symbol_override_resolves_independently_from_default() {
        let mut p = RsBenchmarkPolicy::default();
        let gtlb = Symbol::parse_qualified("US.GTLB").unwrap();
        let now = Symbol::parse_qualified("US.NOW").unwrap();
        p.symbol_overrides
            .insert(gtlb.clone(), BenchmarkId::us("SPY").unwrap());
        assert_eq!(p.resolve_benchmark_for(&gtlb).as_str(), "US.SPY");
        assert_eq!(p.resolve_benchmark_for(&now).as_str(), "US.QQQ");
    }

    #[test]
    fn context_compatibility_includes_policy_and_formula() {
        let p = RsBenchmarkPolicy::default();
        let s = Symbol::parse_qualified("US.AAPL").unwrap();
        assert!(p.context_for(&s).compatible_with(&p.context_for(&s)));
    }
}
