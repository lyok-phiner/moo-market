//! Pure RS rebind validation (GOV-046).
//!
//! This module owns no runtime state and performs no store, relationship,
//! revision, cache, IO, or task mutation. `RSPipelineRuntime` remains the sole
//! commit owner.

use crate::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate;
use moo_domain::Symbol;

/// Validate immutable candidate/current values before the mutable rebind
/// transaction begins. Error text and validation order match the former
/// `RSPipelineRuntime::commit_symbol_rs_rebind` prefix.
pub(super) fn validate_rebind_candidate(
    candidate: &SymbolRsRebindCandidate,
    policy_generation: u64,
    current_benchmark: Option<&Symbol>,
    current_store_revision: u64,
) -> Result<(), String> {
    if !candidate.validate() {
        return Err("invalid RS rebind candidate".into());
    }
    if !candidate.ownership_acquired {
        return Err("target benchmark dependency was not acquired".into());
    }
    if candidate.expected_policy_generation != policy_generation.wrapping_add(1).max(1) {
        return Err("RS policy generation changed while candidate was prepared".into());
    }
    let current =
        current_benchmark.ok_or_else(|| "tracked symbol is no longer installed".to_string())?;
    if current != candidate.old_benchmark.symbol() {
        return Err("installed RS benchmark changed while candidate was prepared".into());
    }
    if current_store_revision != candidate.expected_store_revision {
        return Err("RSStore revision changed while candidate was prepared".into());
    }
    Ok(())
}
