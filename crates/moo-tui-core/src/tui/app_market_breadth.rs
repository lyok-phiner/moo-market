use super::{App, MarketBreadthState, MarketBreadthWorkflow};

impl App {
    pub fn market_breadth(&self) -> &MarketBreadthWorkflow {
        &self.market_breadth
    }

    pub fn market_breadth_state(&self) -> &MarketBreadthState {
        &self.market_breadth.state
    }

    /// Check if refresh is due and execute.
    ///
    /// P238: returns whether visible breadth state may have changed so the
    /// event loop can schedule a redraw ("visible mutation ⇒ redraw").
    pub(super) fn refresh_market_breadth_if_due(&mut self) -> bool {
        let before = self.market_breadth.state.clone();
        self.market_breadth.refresh_if_due(&self.client);
        before != self.market_breadth.state
    }
}
