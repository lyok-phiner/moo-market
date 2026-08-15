use std::collections::BTreeMap;

use crate::{DomainError, Symbol};

/// Canonical global RS benchmark universe used by configuration and selectors.
pub const RS_BENCHMARK_UNIVERSE: &[&str] = &[
    "QQQ", "SPY", "IWM", "DIA", "IGV", "SOXX", "CIBR", "SKYY", "FDN", "XBI", "IHI", "KBE", "KRE",
    "KIE", "XHB", "XRT", "IYT", "ITA", "XOP", "OIH", "GDX", "XME", "TAN", "ICLN", "PAVE", "MOO",
    "VNQ", "SRVR", "JETS",
];

/// Single owner for ETF25 benchmark selection and symbol overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkRegistry {
    default_benchmark: Symbol,
    overrides: BTreeMap<Symbol, Symbol>,
}

impl Default for BenchmarkRegistry {
    fn default() -> Self {
        Self {
            default_benchmark: Symbol::parse("QQQ").expect("QQQ is a valid benchmark"),
            overrides: BTreeMap::new(),
        }
    }
}

impl BenchmarkRegistry {
    pub fn approved_benchmarks() -> impl Iterator<Item = &'static str> {
        RS_BENCHMARK_UNIVERSE.iter().copied()
    }

    pub fn get_default_benchmark(&self) -> &Symbol {
        &self.default_benchmark
    }

    pub fn set_default_benchmark(&mut self, benchmark: impl AsRef<str>) -> Result<(), DomainError> {
        let benchmark = validate_benchmark(benchmark.as_ref()).map_err(|_| {
            DomainError::InvalidDefaultBenchmark {
                value: benchmark.as_ref().to_string(),
            }
        })?;
        self.default_benchmark = benchmark;
        Ok(())
    }

    pub fn set_override(
        &mut self,
        symbol: impl AsRef<str>,
        benchmark: impl AsRef<str>,
    ) -> Result<(), DomainError> {
        let symbol = Symbol::parse(symbol)?;
        let benchmark = validate_benchmark(benchmark.as_ref())?;
        self.overrides.insert(symbol, benchmark);
        Ok(())
    }

    pub fn remove_override(
        &mut self,
        symbol: impl AsRef<str>,
    ) -> Result<Option<Symbol>, DomainError> {
        Ok(self.overrides.remove(&Symbol::parse(symbol)?))
    }

    pub fn resolve(&self, symbol: impl AsRef<str>) -> Result<Symbol, DomainError> {
        let symbol = Symbol::parse(symbol)?;
        Ok(self
            .overrides
            .get(&symbol)
            .cloned()
            .unwrap_or_else(|| self.default_benchmark.clone()))
    }

    pub fn list_overrides(&self) -> Vec<(Symbol, Symbol)> {
        self.overrides
            .iter()
            .map(|(symbol, benchmark)| (symbol.clone(), benchmark.clone()))
            .collect()
    }
}

fn validate_benchmark(value: &str) -> Result<Symbol, DomainError> {
    let symbol = Symbol::parse(value).map_err(|_| DomainError::InvalidBenchmark {
        value: value.to_string(),
    })?;
    if !RS_BENCHMARK_UNIVERSE
        .iter()
        .any(|candidate| *candidate == symbol.as_str())
    {
        return Err(DomainError::BenchmarkNotInEtf25 {
            value: value.to_string(),
        });
    }
    Ok(symbol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_qqq_and_qqq_is_in_etf25() {
        let registry = BenchmarkRegistry::default();
        assert_eq!(registry.get_default_benchmark().as_str(), "QQQ");
        assert!(crate::etf25::ETF25.contains(&"QQQ"));
    }

    #[test]
    fn normalization_and_override_resolution_work() {
        let mut registry = BenchmarkRegistry::default();
        registry.set_override(" aapl ", " igv ").unwrap();
        assert_eq!(registry.resolve("AAPL").unwrap().as_str(), "IGV");
        registry.set_override("AAPL", "QQQ").unwrap();
        assert_eq!(registry.resolve("aapl").unwrap().as_str(), "QQQ");
        assert_eq!(registry.list_overrides().len(), 1);
    }

    #[test]
    fn removal_restores_default_and_is_idempotent() {
        let mut registry = BenchmarkRegistry::default();
        registry.set_override("AAPL", "IGV").unwrap();
        assert_eq!(
            registry.remove_override("aapl").unwrap().unwrap().as_str(),
            "IGV"
        );
        assert!(registry.remove_override("AAPL").unwrap().is_none());
        assert_eq!(registry.resolve("AAPL").unwrap().as_str(), "QQQ");
    }

    #[test]
    fn invalid_mutations_are_atomic() {
        let mut registry = BenchmarkRegistry::default();
        registry.set_override("AAPL", "IGV").unwrap();
        assert!(registry.set_default_benchmark("AAPL").is_err());
        assert!(registry.set_override("AAPL", "AAPL").is_err());
        assert_eq!(registry.get_default_benchmark().as_str(), "QQQ");
        assert_eq!(registry.resolve("AAPL").unwrap().as_str(), "IGV");
    }

    #[test]
    fn returned_overrides_are_copies() {
        let mut registry = BenchmarkRegistry::default();
        registry.set_override("AAPL", "IGV").unwrap();
        let mut listed = registry.list_overrides();
        listed.clear();
        assert_eq!(registry.list_overrides().len(), 1);
    }
}
