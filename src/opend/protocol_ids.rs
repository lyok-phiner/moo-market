//! OpenD protocol ID canonical mapping.
//!
//! Every constant in this module represents an official MooMoo/OpenD protocol ID.
//! Request-response IDs (Get) and push/callback IDs (Update) are placed in
//! separate sections for audit clarity.
//!
//! Do NOT define local protocol ID copies outside this module for the
//! surfaces listed here. If a new protocol surface is added, add its
//! constant here and reference it from call sites.

#![allow(dead_code)]

// ---------------------------------------------------------------------------
// Get / request-response protocol IDs
// ---------------------------------------------------------------------------

/// Initialise connection (port/TCP).
pub const INIT_CONNECT: u32 = 1001;

/// Subscribe to real-time market data.
pub const QOT_SUB: u32 = 3001;

/// Get real-time quote (BasicQot).
pub const QOT_GET_BASIC_QOT: u32 = 3004;

/// Get real-time (RT) / intraday / timeline data.
pub const QOT_GET_RT: u32 = 3008;

/// Get ticker / time-and-sales data.
pub const QOT_GET_TICKER: u32 = 3010;

/// Get order book depth data.
pub const QOT_GET_ORDER_BOOK: u32 = 3012;

/// Request current subscribed real-time K-line data.
pub const QOT_GET_KL: u32 = 3006;

/// Query current subscription information.
pub const QOT_GET_SUB_INFO: u32 = 3003;

/// Request historical K-line data.
pub const QOT_REQUEST_HISTORY_KL: u32 = 3103;

/// Get market snapshot.
pub const QOT_GET_SECURITY_SNAPSHOT: u32 = 3203;

/// Get market plate list.
pub const QOT_GET_PLATE_SET: u32 = 3204;

/// Get plate constituent security list.
pub const QOT_GET_PLATE_SECURITY: u32 = 3205;

/// Get user security (watchlist item list) for a group.
pub const QOT_GET_USER_SECURITY: u32 = 3213;

/// Modify user security (watchlist add/remove/set).
pub const QOT_MODIFY_USER_SECURITY: u32 = 3214;

/// Get user security group (watchlist group list).
pub const QOT_GET_USER_SECURITY_GROUP: u32 = 3222;

/// Get market state.
pub const GET_MARKET_STATE: u32 = 3223;

/// Get official period change rank.
pub const QOT_GET_PERIOD_CHANGE_RANK: u32 = 3416;

// ---------------------------------------------------------------------------
// Update / callback / push protocol IDs
// ---------------------------------------------------------------------------

/// Update real-time quote (BasicQot push).
pub const QOT_UPDATE_BASIC_QOT: u32 = 3005;

/// Update RT / timeline push.
pub const QOT_UPDATE_RT: u32 = 3009;

/// Update ticker push.
pub const QOT_UPDATE_TICKER: u32 = 3011;

/// Update order book push.
pub const QOT_UPDATE_ORDER_BOOK: u32 = 3013;

/// Update K-line push.
pub const QOT_UPDATE_KL: u32 = 3007;

/// Unsubscribe.
// Note: current codebase does not define a separate unsubscribe constant;
// QOT_SUB is re-used for unsubscribe calls. This constant is included for
// documentation completeness.
#[allow(dead_code)]
pub const QOT_UNSUB: u32 = 3002;
