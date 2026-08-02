//! Vendor-neutral Product core types (000R.2).
//!
//! These are pure domain envelopes. They deliberately have no daemon, IPC,
//! cache, indicator, or TUI behavior; later phases attach adapters to them.

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductLayer {
    Raw,
    Canonical,
    Derived,
    Presentation,
}

impl ProductLayer {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Canonical => "canonical",
            Self::Derived => "derived",
            Self::Presentation => "presentation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductKind {
    RawQuotePayload,
    RawTimelinePayload,
    RawKlinePayload,
    CanonicalSecurity,
    CanonicalSession,
    CanonicalQuote,
    CanonicalTimeline,
    CanonicalKline,
    CanonicalMinuteBar,
    CanonicalMembership,
    CanonicalSubscriptionState,
    Rs1m,
    Ema,
    Vwap,
    Atr,
    Ranking,
    ScannerResult,
    StrategySignal,
    Custom(String),
}

impl ProductKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::RawQuotePayload => "quote_payload",
            Self::RawTimelinePayload => "timeline_payload",
            Self::RawKlinePayload => "kline_payload",
            Self::CanonicalSecurity => "security",
            Self::CanonicalSession => "session",
            Self::CanonicalQuote => "quote",
            Self::CanonicalTimeline => "timeline",
            Self::CanonicalKline => "kline",
            Self::CanonicalMinuteBar => "minute_bar",
            Self::CanonicalMembership => "membership",
            Self::CanonicalSubscriptionState => "subscription_state",
            Self::Rs1m => "rs1m",
            Self::Ema => "ema",
            Self::Vwap => "vwap",
            Self::Atr => "atr",
            Self::Ranking => "ranking",
            Self::ScannerResult => "scanner_result",
            Self::StrategySignal => "strategy_signal",
            Self::Custom(value) => value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CalculationIdentity {
    pub calculation_id: String,
    pub calculation_version: String,
}

impl CalculationIdentity {
    pub fn new(
        calculation_id: impl Into<String>,
        calculation_version: impl Into<String>,
    ) -> Result<Self, ProductValidationError> {
        let calculation_id = calculation_id.into();
        let calculation_version = calculation_version.into();
        validate_component("calculation_id", &calculation_id)?;
        validate_component("calculation_version", &calculation_version)?;
        Ok(Self {
            calculation_id,
            calculation_version,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProductId {
    pub namespace: String,
    pub kind: ProductKind,
    pub layer: ProductLayer,
    pub market: Option<String>,
    pub subject: String,
    pub represented_date: Option<String>,
    pub interval: Option<String>,
    pub parameters: BTreeMap<String, String>,
    pub schema_version: u32,
    pub calculation: Option<CalculationIdentity>,
}

impl ProductId {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        namespace: impl Into<String>,
        kind: ProductKind,
        layer: ProductLayer,
        market: Option<String>,
        subject: impl Into<String>,
        represented_date: Option<String>,
        interval: Option<String>,
        parameters: BTreeMap<String, String>,
        schema_version: u32,
        calculation: Option<CalculationIdentity>,
    ) -> Result<Self, ProductValidationError> {
        let namespace = namespace.into();
        let subject = subject.into();
        validate_component("namespace", &namespace)?;
        validate_component("subject", &subject)?;
        if schema_version == 0 {
            return Err(ProductValidationError::ZeroSchemaVersion);
        }
        if layer == ProductLayer::Derived && calculation.is_none() {
            return Err(ProductValidationError::MissingCalculationIdentity);
        }
        if layer != ProductLayer::Derived && calculation.is_some() {
            return Err(ProductValidationError::UnexpectedCalculationIdentity);
        }
        for (key, value) in &parameters {
            validate_component("parameter key", key)?;
            if value.is_empty() {
                return Err(ProductValidationError::EmptyComponent("parameter value"));
            }
        }
        Ok(Self {
            namespace,
            kind,
            layer,
            market,
            subject,
            represented_date,
            interval,
            parameters,
            schema_version,
            calculation,
        })
    }
}

impl fmt::Display for ProductId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{}{}",
            self.namespace,
            self.kind.as_str(),
            format_args!("/{}", self.subject)
        )?;
        if let Some(date) = &self.represented_date {
            write!(f, "/date={date}")?;
        }
        if let Some(interval) = &self.interval {
            write!(f, "/interval={interval}")?;
        }
        for (key, value) in &self.parameters {
            write!(f, "/{key}={value}")?;
        }
        if let Some(calculation) = &self.calculation {
            write!(
                f,
                "/calc={}-{}",
                calculation.calculation_id, calculation.calculation_version
            )?;
        }
        write!(f, "/schema={}", self.schema_version)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductValidationError {
    EmptyComponent(&'static str),
    InvalidComponent { field: &'static str, value: String },
    ZeroSchemaVersion,
    MissingCalculationIdentity,
    UnexpectedCalculationIdentity,
}

impl fmt::Display for ProductValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyComponent(field) => write!(f, "product {field} must not be empty"),
            Self::InvalidComponent { field, value } => {
                write!(f, "invalid product {field}: {value:?}")
            }
            Self::ZeroSchemaVersion => write!(f, "product schema version must be non-zero"),
            Self::MissingCalculationIdentity => {
                write!(f, "derived product requires calculation identity")
            }
            Self::UnexpectedCalculationIdentity => {
                write!(f, "only derived product may carry calculation identity")
            }
        }
    }
}
impl std::error::Error for ProductValidationError {}

fn validate_component(field: &'static str, value: &str) -> Result<(), ProductValidationError> {
    if value.is_empty() {
        return Err(ProductValidationError::EmptyComponent(field));
    }
    if value.chars().any(|c| c.is_control() || c == '/') {
        return Err(ProductValidationError::InvalidComponent {
            field,
            value: value.into(),
        });
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResourceRevision {
    pub service_epoch: u64,
    pub source_generation: u64,
    pub session_revision: u64,
    pub product_revision: u64,
    pub sequence: Option<u64>,
    pub schema_version: u32,
    pub calculation_version: Option<String>,
}

impl ResourceRevision {
    pub fn new(
        service_epoch: u64,
        source_generation: u64,
        session_revision: u64,
        product_revision: u64,
        sequence: Option<u64>,
        schema_version: u32,
        calculation_version: Option<String>,
    ) -> Self {
        Self {
            service_epoch,
            source_generation,
            session_revision,
            product_revision,
            sequence,
            schema_version,
            calculation_version,
        }
    }
    pub fn compare(&self, known: &Self) -> RevisionComparison {
        if self.service_epoch != known.service_epoch {
            return RevisionComparison::DifferentEpoch;
        }
        if self.schema_version != known.schema_version
            || self.calculation_version != known.calculation_version
        {
            return RevisionComparison::Incompatible;
        }
        let candidate = (
            self.source_generation,
            self.session_revision,
            self.product_revision,
        );
        let prior = (
            known.source_generation,
            known.session_revision,
            known.product_revision,
        );
        if candidate > prior {
            RevisionComparison::Newer
        } else if candidate < prior {
            RevisionComparison::Older
        } else {
            RevisionComparison::NoOp
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevisionComparison {
    NoOp,
    Newer,
    Older,
    DifferentEpoch,
    Incompatible,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProductState {
    Loading,
    Ready,
    Stale { reason: String },
    Partial { reason: String },
    Unavailable { reason: String },
    Invalid { reason: String },
    Error { reason: String },
    Superseded { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Validity {
    Valid,
    Invalid,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Completeness {
    Complete,
    Partial,
    Empty,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FreshnessState {
    Fresh,
    Delayed,
    Stale,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceConfidence {
    High,
    Medium,
    Low,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CorrectionStatus {
    Original,
    Corrected,
    PendingCorrection,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionConsistency {
    Consistent,
    Mismatch,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimestampConfidence {
    Exchange,
    Source,
    ReceiveTime,
    Fallback,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProductQuality {
    pub validity: Validity,
    pub completeness: Completeness,
    pub freshness: FreshnessState,
    pub source_confidence: SourceConfidence,
    pub correction_status: CorrectionStatus,
    pub session_consistency: SessionConsistency,
    pub timestamp_confidence: TimestampConfidence,
}

impl Default for ProductQuality {
    fn default() -> Self {
        Self {
            validity: Validity::Unknown,
            completeness: Completeness::Unknown,
            freshness: FreshnessState::Unknown,
            source_confidence: SourceConfidence::Unknown,
            correction_status: CorrectionStatus::Original,
            session_consistency: SessionConsistency::Unknown,
            timestamp_confidence: TimestampConfidence::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductEnvelope<T> {
    pub product_id: ProductId,
    pub revision: ResourceRevision,
    pub state: ProductState,
    pub quality: ProductQuality,
    pub freshness_label: Option<String>,
    pub provenance: BTreeMap<String, String>,
    pub payload: Option<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SnapshotKind {
    Full,
    Partial,
    Paged,
    Summary,
    MetadataOnly,
    NotModified,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductSnapshot<T> {
    pub envelope: ProductEnvelope<T>,
    pub snapshot_kind: SnapshotKind,
    pub generated_at_unix_ms: i64,
    pub sequence_fence: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProductEventType {
    ProductCreated,
    ProductUpdated,
    ProductCorrected,
    ProductReset,
    ProductStale,
    ProductUnavailable,
    ProductDeleted,
    ResyncRequired,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductEvent<T> {
    pub event_type: ProductEventType,
    pub product_id: ProductId,
    pub previous_revision: Option<ResourceRevision>,
    pub new_revision: ResourceRevision,
    pub event_sequence: u64,
    pub changed_range_or_key: Option<String>,
    pub payload_or_delta: Option<T>,
    pub reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn derived_identity_requires_calculation_and_serializes_stably() {
        let id = ProductId::new(
            "derived",
            ProductKind::Rs1m,
            ProductLayer::Derived,
            None,
            "US.A:US.Q",
            Some("2026-08-03".into()),
            Some("1m".into()),
            BTreeMap::new(),
            1,
            Some(CalculationIdentity::new("rs1m", "v1").unwrap()),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<ProductId>(&serde_json::to_string(&id).unwrap()).unwrap(),
            id
        );
        assert!(ProductId::new(
            "derived",
            ProductKind::Rs1m,
            ProductLayer::Derived,
            None,
            "US.A",
            None,
            None,
            BTreeMap::new(),
            1,
            None
        )
        .is_err());
    }
    #[test]
    fn revision_comparison_is_explicit() {
        let old = ResourceRevision::new(1, 1, 1, 1, None, 1, None);
        assert_eq!(
            ResourceRevision::new(1, 1, 1, 2, None, 1, None).compare(&old),
            RevisionComparison::Newer
        );
        assert_eq!(
            ResourceRevision::new(2, 1, 1, 1, None, 1, None).compare(&old),
            RevisionComparison::DifferentEpoch
        );
    }
}
