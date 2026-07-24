//! RS1m Phase 4.3.1 — OpenD Callback Adapter.
//!
//! Pure callback adapter that converts OpenD callback signatures into internal
//! callback events. Contains no normalization, no business logic, no RS,
//! SessionCache, or TUI dependency.

pub mod callback_adapter;
pub mod callback_dispatcher;
pub mod callback_event;

pub use callback_adapter::CallbackAdapter;
pub use callback_dispatcher::{CallbackDispatcher, CallbackRegistration, ListenerId};
pub use callback_event::CallbackEvent;
