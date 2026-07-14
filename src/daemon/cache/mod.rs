#![allow(dead_code)]

mod clock;
pub(super) mod metrics;
mod store;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub use clock::ManualClock;
#[allow(unused_imports)]
pub use clock::SystemClock;
#[allow(unused_imports)]
pub use store::{CachePolicy, CacheValue, TtlCache};
