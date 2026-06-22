use std::collections::HashMap;

use crate::api::{BasicQuote, Security};

#[derive(Debug, Default, Clone)]
pub struct SnapshotCache {
    quotes: HashMap<Security, BasicQuote>,
}

impl SnapshotCache {
    pub fn update(&mut self, quote: BasicQuote) {
        self.quotes.insert(quote.security.clone(), quote);
    }

    pub fn get(&self, security: &Security) -> Option<&BasicQuote> {
        self.quotes.get(security)
    }

    pub fn len(&self) -> usize {
        self.quotes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.quotes.is_empty()
    }
}
