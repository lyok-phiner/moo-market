use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::opend_callback::callback_event::CallbackEvent;

static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListenerId(u64);

impl ListenerId {
    pub fn next() -> Self {
        Self(NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed))
    }
}

pub trait CallbackRegistration: Send + Sync {
    fn on_event(&self, event: &CallbackEvent);
}

struct ListenerEntry {
    listener: Box<dyn CallbackRegistration>,
}

impl fmt::Debug for ListenerEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListenerEntry").finish()
    }
}

#[derive(Clone)]
pub struct CallbackDispatcher {
    listeners: Arc<Mutex<HashMap<ListenerId, ListenerEntry>>>,
}

impl fmt::Debug for CallbackDispatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallbackDispatcher")
            .field("listener_count", &self.len())
            .finish()
    }
}

impl Default for CallbackDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl CallbackDispatcher {
    pub fn new() -> Self {
        Self {
            listeners: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn register(&self, listener: Box<dyn CallbackRegistration>) -> ListenerId {
        let id = ListenerId::next();
        if let Ok(mut listeners) = self.listeners.lock() {
            listeners.insert(id, ListenerEntry { listener });
        }
        id
    }

    pub fn unregister(&self, id: ListenerId) {
        if let Ok(mut listeners) = self.listeners.lock() {
            listeners.remove(&id);
        }
    }

    pub fn dispatch(&self, event: &CallbackEvent) {
        if let Ok(listeners) = self.listeners.lock() {
            for entry in listeners.values() {
                entry.listener.on_event(event);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.listeners.lock().map(|l| l.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct CountingListener {
        count: Arc<AtomicU32>,
    }

    impl CountingListener {
        fn new(count: Arc<AtomicU32>) -> Self {
            Self { count }
        }
    }

    impl CallbackRegistration for CountingListener {
        fn on_event(&self, _event: &CallbackEvent) {
            self.count.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn register_and_dispatch() {
        let dispatcher = CallbackDispatcher::new();
        let count = Arc::new(AtomicU32::new(0));
        let _id = dispatcher.register(Box::new(CountingListener::new(count.clone())));
        assert_eq!(dispatcher.len(), 1);

        let event = CallbackEvent::ConnectionStatus {
            connected: true,
            message: "ready".into(),
        };
        dispatcher.dispatch(&event);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn unregister_stops_dispatch() {
        let dispatcher = CallbackDispatcher::new();
        let count = Arc::new(AtomicU32::new(0));
        let id = dispatcher.register(Box::new(CountingListener::new(count.clone())));
        dispatcher.unregister(id);
        assert!(dispatcher.is_empty());

        let event = CallbackEvent::Error {
            message: "test".into(),
        };
        dispatcher.dispatch(&event);
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn duplicate_unregister_is_safe() {
        let dispatcher = CallbackDispatcher::new();
        let count = Arc::new(AtomicU32::new(0));
        let id = dispatcher.register(Box::new(CountingListener::new(count.clone())));
        dispatcher.unregister(id);
        dispatcher.unregister(id);
        assert!(dispatcher.is_empty());
    }

    #[test]
    fn multiple_listeners_all_receive() {
        let dispatcher = CallbackDispatcher::new();
        let c1 = Arc::new(AtomicU32::new(0));
        let c2 = Arc::new(AtomicU32::new(0));
        let _ = dispatcher.register(Box::new(CountingListener::new(c1.clone())));
        let _ = dispatcher.register(Box::new(CountingListener::new(c2.clone())));

        let event = CallbackEvent::ConnectionStatus {
            connected: false,
            message: "lost".into(),
        };
        dispatcher.dispatch(&event);
        assert_eq!(c1.load(Ordering::SeqCst), 1);
        assert_eq!(c2.load(Ordering::SeqCst), 1);
    }
}
