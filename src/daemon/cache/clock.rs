use tokio::time::Instant;

pub trait Clock: Clone + Send + Sync + 'static {
    fn now(&self) -> Instant;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub struct ManualClock(std::sync::Arc<std::sync::Mutex<Instant>>);

#[cfg(test)]
impl ManualClock {
    pub fn new(now: Instant) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(now)))
    }

    pub fn advance(&self, duration: std::time::Duration) {
        let mut now = self.0.lock().expect("manual clock");
        *now = now.checked_add(duration).unwrap_or(*now);
    }
}

#[cfg(test)]
impl Clock for ManualClock {
    fn now(&self) -> Instant {
        *self.0.lock().expect("manual clock")
    }
}
