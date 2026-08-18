//! Canonical Product Registry adapters (000R.3).
//!
//! The registry is a dual-run domain mirror only. It neither serves runtime
//! requests nor replaces legacy daemon/TUI caches; callers explicitly adapt a
//! legacy value and may compare the resulting envelope in tests.

use std::collections::{BTreeMap, HashMap};

use crate::{
    BasicQuote, CalculationIdentity, GetCandlesResult, KlinePeriod, Market, OneMinuteBar,
    ProductEnvelope, ProductId, ProductKind, ProductLayer, ProductQuality, ProductState,
    ProductValidationError, RS1mSample, ResourceRevision, RevisionComparison,
    TimelineAcquisitionState, TimelineDataset, WatchlistSnapshot,
};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum CanonicalProductPayload {
    Quote(BasicQuote),
    Timeline(TimelineDataset),
    Kline(GetCandlesResult),
    MinuteBar(OneMinuteBar),
    Rs1m(RS1mSample),
    Membership(WatchlistSnapshot),
}

#[derive(Debug, Default, Clone)]
pub struct CanonicalProductRegistry {
    entries: HashMap<ProductId, ProductEnvelope<CanonicalProductPayload>>,
}

impl CanonicalProductRegistry {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: &ProductId) -> Option<&ProductEnvelope<CanonicalProductPayload>> {
        self.entries.get(id)
    }

    /// Maps an existing legacy BasicQuote without changing it or its owner.
    pub fn adapt_quote(
        &mut self,
        quote: &BasicQuote,
        service_epoch: u64,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let id = product_id(
            ProductKind::CanonicalQuote,
            &quote.security.market,
            &quote.security.code,
            None,
            None,
            BTreeMap::new(),
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(service_epoch, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: quote.update_time.clone(),
            provenance: BTreeMap::from([("adapter".into(), "legacy_basic_quote".into())]),
            payload: Some(CanonicalProductPayload::Quote(quote.clone())),
        })
    }

    /// Maps an existing legacy BasicQuote to an explicit resident session date.
    /// The older date-less adapter remains for R3 compatibility mirrors.
    pub fn adapt_quote_for_date(
        &mut self,
        quote: &BasicQuote,
        represented_date: &str,
        service_epoch: u64,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let id = product_id(
            ProductKind::CanonicalQuote,
            &quote.security.market,
            &quote.security.code,
            Some(represented_date.into()),
            None,
            BTreeMap::new(),
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(service_epoch, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: quote.update_time.clone(),
            provenance: BTreeMap::from([("adapter".into(), "legacy_basic_quote".into())]),
            payload: Some(CanonicalProductPayload::Quote(quote.clone())),
        })
    }

    /// Maps an existing keyed legacy timeline dataset without changing it.
    pub fn adapt_timeline(
        &mut self,
        timeline: &TimelineDataset,
        service_epoch: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let key = &timeline.key;
        let id = product_id(
            ProductKind::CanonicalTimeline,
            &key.symbol.market,
            &key.symbol.code,
            Some(key.requested_trading_date.clone()),
            Some("1m".into()),
            BTreeMap::from([("session".into(), "regular".into())]),
        )?;
        let state = match timeline.acquisition_state {
            TimelineAcquisitionState::Loading => ProductState::Loading,
            TimelineAcquisitionState::Ready | TimelineAcquisitionState::Empty => {
                ProductState::Ready
            }
            TimelineAcquisitionState::Unavailable => ProductState::Unavailable {
                reason: "legacy timeline unavailable".into(),
            },
            TimelineAcquisitionState::PermissionDenied
            | TimelineAcquisitionState::InvalidTradingDate
            | TimelineAcquisitionState::Failed => ProductState::Error {
                reason: format!("legacy timeline state: {:?}", timeline.acquisition_state),
            },
        };
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(
                service_epoch,
                timeline.generation,
                0,
                timeline.revision,
                None,
                1,
                None,
            ),
            state,
            quality: ProductQuality::default(),
            freshness_label: timeline.last_timestamp.clone(),
            provenance: BTreeMap::from([("adapter".into(), "legacy_timeline_dataset".into())]),
            payload: Some(CanonicalProductPayload::Timeline(timeline.clone())),
        })
    }

    /// Maps an already-validated legacy completed minute bar without changing
    /// the SessionCache or any RS1m behavior.
    pub fn adapt_minute_bar(
        &mut self,
        bar: &OneMinuteBar,
        represented_date: &str,
        service_epoch: u64,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let (market, code) = bar.symbol.as_str().split_once('.').ok_or_else(|| {
            ProductValidationError::InvalidComponent {
                field: "subject",
                value: bar.symbol.as_str().to_string(),
            }
        })?;
        let market = match market {
            "US" => Market::Us,
            "HK" => Market::Hk,
            "CN" => Market::Cn,
            other => Market::Unknown(other.to_string()),
        };
        let id = product_id(
            ProductKind::CanonicalMinuteBar,
            &market,
            code,
            Some(represented_date.into()),
            Some("1m".into()),
            BTreeMap::from([
                (
                    "minute_ts".into(),
                    bar.minute_ts.as_unix_millis().to_string(),
                ),
                ("session_id".into(), bar.session_id.clone()),
            ]),
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(service_epoch, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: Some(bar.minute_ts.as_unix_millis().to_string()),
            provenance: BTreeMap::from([("adapter".into(), "legacy_one_minute_bar".into())]),
            payload: Some(CanonicalProductPayload::MinuteBar(bar.clone())),
        })
    }

    /// Maps a Product-derived RS1m sample. This adapter is used only by the
    /// R11 shadow engine; it never alters the legacy RSStore.
    pub fn adapt_rs1m_shadow(
        &mut self,
        sample: &RS1mSample,
        represented_date: &str,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let (market, _) = sample.symbol.as_str().split_once('.').ok_or_else(|| {
            ProductValidationError::InvalidComponent {
                field: "subject",
                value: sample.symbol.as_str().to_string(),
            }
        })?;
        let market = match market {
            "US" => Market::Us,
            "HK" => Market::Hk,
            "CN" => Market::Cn,
            other => Market::Unknown(other.to_string()),
        };
        let id = ProductId::new(
            "derived",
            ProductKind::Rs1m,
            ProductLayer::Derived,
            Some(market_label(&market).into()),
            format!("{}:{}", sample.symbol, sample.benchmark),
            Some(represented_date.into()),
            Some("1m".into()),
            BTreeMap::from([(
                "minute_ts".into(),
                sample.minute_ts.as_unix_millis().to_string(),
            )]),
            1,
            Some(CalculationIdentity::new("rs1m", "shadow-product-v1")?),
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(1, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: Some(sample.minute_ts.as_unix_millis().to_string()),
            provenance: BTreeMap::from([("engine".into(), "canonical_minutebar_shadow".into())]),
            payload: Some(CanonicalProductPayload::Rs1m(sample.clone())),
        })
    }

    /// Maps legacy K-line data to its explicit date/period Product identity.
    pub fn adapt_kline(
        &mut self,
        candles: &GetCandlesResult,
        represented_date: &str,
        service_epoch: u64,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let id = product_id(
            ProductKind::CanonicalKline,
            &candles.security.market,
            &candles.security.code,
            Some(represented_date.into()),
            Some(period_label(candles.period).into()),
            BTreeMap::new(),
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(service_epoch, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: candles.update_time.clone(),
            provenance: BTreeMap::from([("adapter".into(), "legacy_get_candles_result".into())]),
            payload: Some(CanonicalProductPayload::Kline(candles.clone())),
        })
    }

    /// Maps a legacy CUSTOM watchlist snapshot to canonical membership data.
    pub fn adapt_membership(
        &mut self,
        group_name: &str,
        membership: &WatchlistSnapshot,
        service_epoch: u64,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let id = ProductId::new(
            "canonical",
            ProductKind::CanonicalMembership,
            ProductLayer::Canonical,
            None,
            format!("group={group_name}"),
            None,
            None,
            BTreeMap::new(),
            1,
            None,
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(service_epoch, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: None,
            provenance: BTreeMap::from([("adapter".into(), "legacy_watchlist_snapshot".into())]),
            payload: Some(CanonicalProductPayload::Membership(membership.clone())),
        })
    }

    /// Maps a legacy membership snapshot to an explicit resident session date.
    pub fn adapt_membership_for_date(
        &mut self,
        group_name: &str,
        membership: &WatchlistSnapshot,
        represented_date: &str,
        service_epoch: u64,
        product_revision: u64,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        let id = ProductId::new(
            "canonical",
            ProductKind::CanonicalMembership,
            ProductLayer::Canonical,
            None,
            format!("group={group_name}"),
            Some(represented_date.into()),
            None,
            BTreeMap::new(),
            1,
            None,
        )?;
        self.insert_noop_if_equal(ProductEnvelope {
            product_id: id,
            revision: ResourceRevision::new(service_epoch, 0, 0, product_revision, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: None,
            provenance: BTreeMap::from([("adapter".into(), "legacy_watchlist_snapshot".into())]),
            payload: Some(CanonicalProductPayload::Membership(membership.clone())),
        })
    }

    fn insert_noop_if_equal(
        &mut self,
        candidate: ProductEnvelope<CanonicalProductPayload>,
    ) -> Result<ProductEnvelope<CanonicalProductPayload>, ProductValidationError> {
        if let Some(existing) = self.entries.get(&candidate.product_id) {
            // Registry is dual-run validation state, so an out-of-order legacy
            // observation must not replace its newer mirrored envelope.
            if existing == &candidate
                || matches!(
                    candidate.revision.compare(&existing.revision),
                    RevisionComparison::NoOp | RevisionComparison::Older
                )
            {
                return Ok(existing.clone());
            }
        }
        self.entries
            .insert(candidate.product_id.clone(), candidate.clone());
        Ok(candidate)
    }
}

fn product_id(
    kind: ProductKind,
    market: &Market,
    code: &str,
    date: Option<String>,
    interval: Option<String>,
    parameters: BTreeMap<String, String>,
) -> Result<ProductId, ProductValidationError> {
    ProductId::new(
        "canonical",
        kind,
        ProductLayer::Canonical,
        Some(market_label(market).into()),
        format!("{}.{}", market_label(market), code),
        date,
        interval,
        parameters,
        1,
        None,
    )
}

fn market_label(market: &Market) -> &str {
    match market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(value) => value,
    }
}

fn period_label(period: KlinePeriod) -> &'static str {
    match period {
        KlinePeriod::Min1 => "1m",
        KlinePeriod::Min3 => "3m",
        KlinePeriod::Min5 => "5m",
        KlinePeriod::Min10 => "10m",
        KlinePeriod::Min15 => "15m",
        KlinePeriod::Min30 => "30m",
        KlinePeriod::Min60 => "60m",
        KlinePeriod::Min120 => "120m",
        KlinePeriod::Min180 => "180m",
        KlinePeriod::Min240 => "240m",
        KlinePeriod::Day => "1d",
        KlinePeriod::Week => "1w",
        KlinePeriod::Month => "1mo",
        KlinePeriod::Quarter => "1q",
        KlinePeriod::Year => "1y",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, Security};

    #[test]
    fn quote_identity_is_vendor_neutral_and_canonical() {
        let quote = BasicQuote {
            security: Security::new(Market::Us, "AAPL"),
            name: None,
            is_suspended: false,
            cur_price: 1.0,
            last_close_price: 1.0,
            open_price: 1.0,
            high_price: 1.0,
            low_price: 1.0,
            volume: 0,
            turnover: 0.0,
            turnover_rate: 0.0,
            amplitude: 0.0,
            update_time: None,
            update_timestamp: None,
        };
        let product = CanonicalProductRegistry::default().clone();
        let mut registry = product;
        let result = registry.adapt_quote(&quote, 1, 2).unwrap();
        assert_eq!(
            result.product_id.to_string(),
            "canonical.quote/US.AAPL/schema=1"
        );
        assert_eq!(registry.len(), 1);
    }
}
