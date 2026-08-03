//! 000S.20 — narrow daemon capability contracts (bootstrap).
//!
//! Only `ResidentManifestCapability` is implemented this phase; all other S19
//! capability clusters remain planned.

use std::pin::Pin;

use moo_domain::{CanonicalProductPayload, ResidentManifest, ResidentReplay};

/// The resident manifest snapshot result (registered domain contracts).
pub type ResidentManifestSnapshot = (
    ResidentManifest<CanonicalProductPayload>,
    u64,
    ResidentReplay<CanonicalProductPayload>,
);

/// The resident manifest snapshot capability: one cohesive method family
/// returning only registered domain contracts. Implemented by the market-data
/// service adapter.
pub trait ResidentManifestCapability: Send + Sync {
    fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> Pin<Box<dyn std::future::Future<Output = ResidentManifestSnapshot> + Send + '_>>;
}
