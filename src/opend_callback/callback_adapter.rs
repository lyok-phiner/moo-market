use crate::opend_callback::callback_dispatcher::CallbackDispatcher;
use crate::opend_callback::callback_event::CallbackEvent;

/// Pure callback adapter that converts raw callback data into internal CallbackEvents.
/// Contains no normalization, no business logic, and no OpenD SDK types in its public API.
#[derive(Debug, Clone)]
pub struct CallbackAdapter {
    dispatcher: CallbackDispatcher,
}

impl Default for CallbackAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl CallbackAdapter {
    pub fn new() -> Self {
        Self {
            dispatcher: CallbackDispatcher::new(),
        }
    }

    /// Access the underlying dispatcher for registering/unregistering listeners.
    pub fn dispatcher(&self) -> &CallbackDispatcher {
        &self.dispatcher
    }

    /// Handle a subscription acknowledgement.
    pub fn on_subscription_ack(
        &self,
        security: impl Into<String>,
        sub_type: impl Into<String>,
        success: bool,
    ) {
        self.dispatcher.dispatch(&CallbackEvent::SubscriptionAck {
            security: security.into(),
            sub_type: sub_type.into(),
            success,
        });
    }

    /// Handle incoming push data.
    pub fn on_push_data(
        &self,
        security: impl Into<String>,
        sub_type: impl Into<String>,
        data: Vec<u8>,
    ) {
        self.dispatcher.dispatch(&CallbackEvent::PushData {
            security: security.into(),
            sub_type: sub_type.into(),
            data,
        });
    }

    /// Handle connection status change.
    pub fn on_connection_status(&self, connected: bool, message: impl Into<String>) {
        self.dispatcher.dispatch(&CallbackEvent::ConnectionStatus {
            connected,
            message: message.into(),
        });
    }

    /// Handle a callback error.
    pub fn on_error(&self, message: impl Into<String>) {
        self.dispatcher.dispatch(&CallbackEvent::Error {
            message: message.into(),
        });
    }

    pub fn listener_count(&self) -> usize {
        self.dispatcher.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opend_callback::callback_dispatcher::CallbackRegistration;
    use std::sync::Arc;

    struct EventCollector {
        events: Arc<std::sync::Mutex<Vec<CallbackEvent>>>,
    }

    impl CallbackRegistration for EventCollector {
        fn on_event(&self, event: &CallbackEvent) {
            if let Ok(mut events) = self.events.lock() {
                events.push(event.clone());
            }
        }
    }

    #[test]
    fn adapter_dispatches_subscription_ack() {
        let adapter = CallbackAdapter::new();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        adapter.dispatcher().register(Box::new(EventCollector {
            events: events.clone(),
        }));

        adapter.on_subscription_ack("AAPL", "BasicQuote", true);
        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(
            matches!(&captured[0], CallbackEvent::SubscriptionAck { security, success, .. }
            if security == "AAPL" && *success)
        );
    }

    #[test]
    fn adapter_dispatches_push_data() {
        let adapter = CallbackAdapter::new();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        adapter.dispatcher().register(Box::new(EventCollector {
            events: events.clone(),
        }));

        adapter.on_push_data("QQQ", "Kline", vec![1, 2, 3]);
        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(
            matches!(&captured[0], CallbackEvent::PushData { security, .. }
            if security == "QQQ")
        );
    }

    #[test]
    fn adapter_dispatches_connection_status() {
        let adapter = CallbackAdapter::new();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        adapter.dispatcher().register(Box::new(EventCollector {
            events: events.clone(),
        }));

        adapter.on_connection_status(false, "connection lost");
        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(
            matches!(&captured[0], CallbackEvent::ConnectionStatus { connected, .. }
            if !connected)
        );
    }

    #[test]
    fn adapter_dispatches_error() {
        let adapter = CallbackAdapter::new();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        adapter.dispatcher().register(Box::new(EventCollector {
            events: events.clone(),
        }));

        adapter.on_error("something went wrong");
        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(
            matches!(&captured[0], CallbackEvent::Error { message } if message == "something went wrong")
        );
    }

    #[test]
    fn null_payload_handling() {
        let adapter = CallbackAdapter::new();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        adapter.dispatcher().register(Box::new(EventCollector {
            events: events.clone(),
        }));

        adapter.on_push_data("SPY", "Ticker", vec![]);
        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(matches!(&captured[0], CallbackEvent::PushData { data, .. }
            if data.is_empty()));
    }

    #[test]
    fn deterministic_callback_order() {
        let adapter = CallbackAdapter::new();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        adapter.dispatcher().register(Box::new(EventCollector {
            events: events.clone(),
        }));

        adapter.on_subscription_ack("AAPL", "BasicQuote", true);
        adapter.on_push_data("AAPL", "BasicQuote", vec![0x01]);
        adapter.on_connection_status(true, "ready");
        adapter.on_error("none");

        let captured = events.lock().unwrap();
        assert_eq!(captured.len(), 4);
        assert!(matches!(
            &captured[0],
            CallbackEvent::SubscriptionAck { .. }
        ));
        assert!(matches!(&captured[1], CallbackEvent::PushData { .. }));
        assert!(matches!(
            &captured[2],
            CallbackEvent::ConnectionStatus { .. }
        ));
        assert!(matches!(&captured[3], CallbackEvent::Error { .. }));
    }
}
