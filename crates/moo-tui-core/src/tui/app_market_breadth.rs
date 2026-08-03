use super::{App, MarketBreadthState, MarketBreadthWorkflow};

impl App {
    pub fn market_breadth(&self) -> &MarketBreadthWorkflow {
        &self.market_breadth
    }

    pub fn market_breadth_state(&self) -> &MarketBreadthState {
        &self.market_breadth.state
    }

    /// Check if refresh is due and execute.
    pub(super) fn refresh_market_breadth_if_due(&mut self) {
        self.market_breadth.refresh_if_due(&self.client);
    }
}
