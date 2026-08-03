#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubscriptionState {
    Idle,
    Pending,
    Active,
    Unsubscribing,
    Released,
    Failed,
}

impl SubscriptionState {
    pub fn can_subscribe(self) -> bool {
        matches!(self, Self::Idle | Self::Released | Self::Failed)
    }

    pub fn can_unsubscribe(self) -> bool {
        self == Self::Active
    }

    pub fn is_active(self) -> bool {
        self == Self::Active
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Released | Self::Failed)
    }
}

impl std::fmt::Display for SubscriptionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Idle => write!(f, "Idle"),
            Self::Pending => write!(f, "Pending"),
            Self::Active => write!(f, "Active"),
            Self::Unsubscribing => write!(f, "Unsubscribing"),
            Self::Released => write!(f, "Released"),
            Self::Failed => write!(f, "Failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_can_subscribe() {
        assert!(SubscriptionState::Idle.can_subscribe());
    }
    #[test]
    fn active_cannot_subscribe() {
        assert!(!SubscriptionState::Active.can_subscribe());
    }
    #[test]
    fn unsubscribing_cannot_subscribe() {
        assert!(!SubscriptionState::Unsubscribing.can_subscribe());
    }
    #[test]
    fn only_active_can_unsubscribe() {
        assert!(SubscriptionState::Active.can_unsubscribe());
        assert!(!SubscriptionState::Idle.can_unsubscribe());
    }
    #[test]
    fn terminal_states() {
        assert!(SubscriptionState::Released.is_terminal());
        assert!(SubscriptionState::Failed.is_terminal());
        assert!(!SubscriptionState::Active.is_terminal());
    }
    #[test]
    fn display_matches() {
        assert_eq!(SubscriptionState::Pending.to_string(), "Pending");
    }
}
