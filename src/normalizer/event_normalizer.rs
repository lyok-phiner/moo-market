use std::time::{SystemTime, UNIX_EPOCH};

/// Normalized market event produced by the EventNormalizer.
/// Contains validated, canonical data ready for pipeline processing.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedMarketEvent {
    pub security: String,
    pub sub_type: String,
    pub timestamp_ms: u64,
    pub payload: NormalizedPayload,
}

/// Canonical payload types after normalization.
#[derive(Debug, Clone, PartialEq)]
pub enum NormalizedPayload {
    SubscriptionAck {
        success: bool,
    },
    QuoteData {
        last_price: Option<String>,
        volume: Option<i64>,
        change_rate: Option<String>,
    },
    TradeData {
        price: Option<String>,
        volume: Option<i64>,
        direction: Option<String>,
    },
    ConnectionStatus {
        connected: bool,
    },
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NormalizerError {
    InvalidSecurity { value: String },
    InvalidSubType { value: String },
    EmptyPayload,
    ParsingFailed { field: String, message: String },
    TimestampOutOfRange { timestamp_ms: u64 },
}

impl std::fmt::Display for NormalizerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSecurity { value } => write!(f, "invalid security identifier: {value:?}"),
            Self::InvalidSubType { value } => write!(f, "invalid subscription type: {value:?}"),
            Self::EmptyPayload => write!(f, "payload is empty"),
            Self::ParsingFailed { field, message } => {
                write!(f, "failed to parse {field}: {message}")
            }
            Self::TimestampOutOfRange { timestamp_ms } => {
                write!(f, "timestamp {timestamp_ms}ms is out of valid range")
            }
        }
    }
}

/// Pure normalizer that converts raw callback events into normalized market events.
/// Contains no business logic, no SessionCache, no RS, no Calculator dependency.
#[derive(Debug, Clone)]
pub struct EventNormalizer;

impl EventNormalizer {
    /// Current system time as milliseconds since epoch (UTC).
    /// Used for assigning timestamps when the callback data doesn't carry one.
    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    /// Normalize a security string: trim, uppercase, reject empty.
    pub fn normalize_security(value: &str) -> Result<String, NormalizerError> {
        let normalized = value.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return Err(NormalizerError::InvalidSecurity {
                value: value.to_string(),
            });
        }
        if normalized.len() > 20 {
            return Err(NormalizerError::InvalidSecurity {
                value: value.to_string(),
            });
        }
        Ok(normalized)
    }

    /// Normalize a sub_type string: trim, lowercase, reject empty.
    pub fn normalize_sub_type(value: &str) -> Result<String, NormalizerError> {
        let normalized = value.trim().to_lowercase();
        match normalized.as_str() {
            "basicquote" | "kline" | "ticker" | "orderbook" | "timeline" => Ok(normalized),
            _ => Err(NormalizerError::InvalidSubType {
                value: value.to_string(),
            }),
        }
    }

    /// Normalize a callback event into a normalized market event.
    pub fn normalize(
        &self,
        security: &str,
        sub_type: &str,
        payload_data: &[u8],
    ) -> Result<NormalizedMarketEvent, NormalizerError> {
        let security = Self::normalize_security(security)?;
        let sub_type = Self::normalize_sub_type(sub_type)?;
        let timestamp_ms = Self::now_ms();

        let payload = if payload_data.is_empty() {
            NormalizedPayload::Empty
        } else {
            // Minimal attempt to parse as UTF-8 key=value pairs for demonstration.
            // Real implementations would decode protobuf or JSON per sub_type.
            let text = String::from_utf8_lossy(payload_data);
            if text.starts_with("ack:") {
                let success = text.trim_start_matches("ack:").trim() == "true";
                NormalizedPayload::SubscriptionAck { success }
            } else if text.starts_with("quote:") {
                let parts: Vec<&str> = text.trim_start_matches("quote:").split('|').collect();
                NormalizedPayload::QuoteData {
                    last_price: parts
                        .first()
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    volume: parts.get(1).and_then(|s| s.parse::<i64>().ok()),
                    change_rate: parts
                        .get(2)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                }
            } else if text.starts_with("trade:") {
                let parts: Vec<&str> = text.trim_start_matches("trade:").split('|').collect();
                NormalizedPayload::TradeData {
                    price: parts
                        .first()
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    volume: parts.get(1).and_then(|s| s.parse::<i64>().ok()),
                    direction: parts
                        .get(2)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                }
            } else {
                NormalizedPayload::Empty
            }
        };

        Ok(NormalizedMarketEvent {
            security,
            sub_type,
            timestamp_ms,
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_security_is_normalized() {
        assert_eq!(
            EventNormalizer::normalize_security(" aapl ").unwrap(),
            "AAPL"
        );
    }

    #[test]
    fn empty_security_rejected() {
        assert!(matches!(
            EventNormalizer::normalize_security(""),
            Err(NormalizerError::InvalidSecurity { .. })
        ));
    }

    #[test]
    fn valid_sub_type_is_normalized() {
        assert_eq!(
            EventNormalizer::normalize_sub_type(" BasicQuote ").unwrap(),
            "basicquote"
        );
    }

    #[test]
    fn invalid_sub_type_rejected() {
        assert!(matches!(
            EventNormalizer::normalize_sub_type("unknown"),
            Err(NormalizerError::InvalidSubType { .. })
        ));
    }

    #[test]
    fn empty_payload_produces_empty_event() {
        let normalizer = EventNormalizer;
        let event = normalizer.normalize("AAPL", "BasicQuote", &[]).unwrap();
        assert_eq!(event.payload, NormalizedPayload::Empty);
        assert_eq!(event.security, "AAPL");
    }

    #[test]
    fn quote_payload_parsed() {
        let normalizer = EventNormalizer;
        let event = normalizer
            .normalize("AAPL", "BasicQuote", b"quote:150.25|1000000|+1.5%")
            .unwrap();
        assert_eq!(
            event.payload,
            NormalizedPayload::QuoteData {
                last_price: Some("150.25".into()),
                volume: Some(1000000),
                change_rate: Some("+1.5%".into()),
            }
        );
    }

    #[test]
    fn subscription_ack_payload_parsed() {
        let normalizer = EventNormalizer;
        let event = normalizer.normalize("QQQ", "Ticker", b"ack:true").unwrap();
        assert_eq!(
            event.payload,
            NormalizedPayload::SubscriptionAck { success: true }
        );
    }

    #[test]
    fn missing_fields_handled() {
        let normalizer = EventNormalizer;
        let event = normalizer
            .normalize("SPY", "BasicQuote", b"quote:|")
            .unwrap();
        assert_eq!(
            event.payload,
            NormalizedPayload::QuoteData {
                last_price: None,
                volume: None,
                change_rate: None,
            }
        );
    }

    #[test]
    fn deterministic_output() {
        let normalizer = EventNormalizer;
        let a = normalizer
            .normalize("AAPL", "BasicQuote", b"quote:150|100|+0.5%")
            .unwrap();
        let b = normalizer
            .normalize("AAPL", "BasicQuote", b"quote:150|100|+0.5%")
            .unwrap();
        assert_eq!(a.security, b.security);
        assert_eq!(a.sub_type, b.sub_type);
        assert_eq!(a.payload, b.payload);
    }
}
