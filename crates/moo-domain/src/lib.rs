#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    WatchlistInvalidGroupName,
    InvalidSymbol {
        value: String,
    },
    SymbolNotCanonical {
        value: String,
    },
    InvalidBar {
        reason: &'static str,
    },
    InvalidOneMinuteBar {
        reason: &'static str,
    },
    InvalidBenchmark {
        value: String,
    },
    BenchmarkNotInEtf25 {
        value: String,
    },
    InvalidDefaultBenchmark {
        value: String,
    },
    MismatchedMinute {
        tracked: crate::UtcMillis,
        benchmark: crate::UtcMillis,
    },
    SameTrackedAndBenchmarkSymbol {
        symbol: crate::Symbol,
    },
    NonFiniteRs1mValue,
    InvalidMinuteIndex {
        value: u16,
    },
    OutsideRegularSession {
        timestamp: crate::UtcMillis,
    },
    BarSessionMismatch,
    MissingBothBars,
    InvalidCandleInterval {
        value: u16,
    },
    InvalidCandle {
        reason: &'static str,
    },
    CandleSessionMismatch,
    DuplicateCandleMinute {
        minute: u16,
    },
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WatchlistInvalidGroupName => write!(f, "watchlist group name must not be empty"),
            Self::InvalidSymbol { value } => write!(f, "invalid symbol: {value:?}"),
            Self::SymbolNotCanonical { value } => write!(
                f,
                "symbol is not canonical market-qualified <MARKET>.<CODE>: {value:?}"
            ),
            Self::InvalidBar { reason } => write!(f, "invalid one-minute bar: {reason}"),
            Self::InvalidOneMinuteBar { reason } => write!(f, "invalid one-minute bar: {reason}"),
            Self::InvalidBenchmark { value } => write!(f, "invalid benchmark symbol: {value:?}"),
            Self::BenchmarkNotInEtf25 { value } => {
                write!(f, "benchmark is not in ETF25: {value:?}")
            }
            Self::InvalidDefaultBenchmark { value } => {
                write!(f, "invalid default benchmark: {value:?}")
            }
            Self::MismatchedMinute { tracked, benchmark } => write!(
                f,
                "mismatched minute: tracked={} benchmark={}",
                tracked.as_unix_millis(),
                benchmark.as_unix_millis()
            ),
            Self::SameTrackedAndBenchmarkSymbol { symbol } => {
                write!(f, "tracked and benchmark symbols are identical: {symbol}")
            }
            Self::NonFiniteRs1mValue => write!(f, "RS1m value is not finite"),
            Self::InvalidMinuteIndex { value } => {
                write!(f, "invalid session minute index: {value}")
            }
            Self::OutsideRegularSession { timestamp } => write!(
                f,
                "timestamp is outside regular session: {}",
                timestamp.as_unix_millis()
            ),
            Self::BarSessionMismatch => write!(f, "bar belongs to a different session"),
            Self::MissingBothBars => write!(f, "both bars are missing"),
            Self::InvalidCandleInterval { value } => write!(
                f,
                "unsupported candle interval: {value} minutes (must be 1..=30 and divide 390)"
            ),
            Self::InvalidCandle { reason } => write!(f, "invalid canonical candle: {reason}"),
            Self::CandleSessionMismatch => write!(f, "candles belong to different sessions"),
            Self::DuplicateCandleMinute { minute } => {
                write!(f, "duplicate canonical candle minute: {minute}")
            }
        }
    }
}
impl std::error::Error for DomainError {}

mod benchmark_registry;
pub mod candle_transport;
pub mod candles;
pub mod canonical_minute;
#[cfg(test)]
mod canonical_minute_tests;
mod etf25;
mod product;
mod product_bootstrap;
mod product_cache;
mod product_registry;
mod resident_session_cache;
mod rs1m;
mod rs1m_calculator;
mod rs_benchmark_policy;
mod rs_intraday_snapshot;
mod session_cache;
pub mod timeline;
pub mod timeline_repository;
pub mod timeline_service;
mod types;
mod types_candles;
mod types_quotes;
mod types_us_industry;
mod types_watchlist;
mod watchlist_publication;

pub use benchmark_registry::BenchmarkRegistry;
pub use candle_transport::{
    aggregate_snapshot, compare_aggregated_candles, CandleChartUniverse, CandleDataStatus,
    CandleResourceDiff, CanonicalCandleSnapshot, CanonicalCandleUpdate,
};
pub use candles::{
    aggregate_session, AggregatedCandle, CandleCompleteness, CandleIntervalMinutes, CanonicalCandle,
};
pub use canonical_minute::{
    CanonicalCompletedSeries, CanonicalFormingBar, CanonicalMinuteProvenance,
    CanonicalMinuteRevision, CanonicalMinuteSeriesMeta, CanonicalOhlcvBar,
    CanonicalProvenanceTrust, CanonicalSeriesKey, CanonicalSessionState, RsCanonicalProvenance,
};
pub use etf25::ETF25;
pub use product::{
    CalculationIdentity, Completeness, CorrectionStatus, FreshnessState, ProductEnvelope,
    ProductEvent, ProductEventType, ProductId, ProductKind, ProductLayer, ProductQuality,
    ProductSnapshot, ProductState, ProductValidationError, ResourceRevision, RevisionComparison,
    SessionConsistency, SnapshotKind, SourceConfidence, TimestampConfidence, Validity,
};
pub use product_bootstrap::{
    IpcEventCapability, ProductBootstrapError, ProductBootstrapMetadata, ProductBundleEntry,
    ProductCapability, ProductDeliveryMode, ProductInterest, ProductInterestMetrics,
    ProductInterestRegistry, ProductInterestWrite, ProductManifest, ProductManifestEntry,
    SnapshotBundle,
};
pub use product_cache::{
    CanonicalProductCache, CanonicalProductCacheMetrics, ProductCacheScope, ProductCacheWrite,
};
pub use product_registry::{CanonicalProductPayload, CanonicalProductRegistry};
pub use resident_session_cache::{
    ResidentCacheWrite, ResidentManifest, ResidentReplay, ResidentReplayEntry,
    ResidentReplayJournal, ResidentSessionCache, ResidentSessionCacheMetrics,
};
pub use rs1m::*;
pub use rs1m_calculator::{
    calculate_cumulative_rs1m, calculate_cumulative_rs1m_append, calculate_rs1m, Rs1mCalculator,
};
pub use rs_benchmark_policy::{
    BenchmarkId, RsBenchmarkPolicy, RsComputationContext, CUMULATIVE_RS_FORMULA_VERSION,
    CURRENT_RS_BENCHMARK_POLICY_VERSION,
};
pub use rs_intraday_snapshot::RSIntradaySnapshot;
pub use session_cache::{
    AlignmentResult, BarStore, DaySeries, InsertOutcome, MarketDate, MinuteAligner, MinuteIndex,
    RsStore, SessionCache, SessionId, REGULAR_SESSION_MINUTES,
};
pub use timeline::{
    TimelineAcquisitionState, TimelineAggregate, TimelineDataset, TimelineDatasetKey,
    TimelineDatasetSource, TimelineInterval, TimelineKeyResetRequired, TimelineKeySnapshot,
    TimelineKeyStatusUpdate, TimelineResetRequired, TimelineSessionScope, TimelineSnapshot,
    TimelineStatus, TimelineStatusUpdate,
};
pub use timeline_repository::{
    TimelineDatasetRequest, TimelineRefreshPolicy, TimelineRepository, TimelineRepositoryError,
};
pub use timeline_service::{ActiveTimelineIndex, TimelineService, TimelineUpdateResult};
pub use types::*;
pub use types_us_industry::*;
pub use watchlist_publication::{
    today_date_string, WatchlistMembershipPublication, WatchlistPublicationSource,
};
