#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConnectionState {
    Idle,
    Connecting,
    Connected,
    Disconnected,
    Reconnecting,
}

impl ConnectionState {
    pub fn can_connect(self) -> bool {
        matches!(self, Self::Idle | Self::Disconnected)
    }

    pub fn can_disconnect(self) -> bool {
        matches!(self, Self::Connected)
    }

    pub fn is_connected(self) -> bool {
        self == Self::Connected
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Connected | Self::Reconnecting)
    }
}

impl std::fmt::Display for ConnectionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Idle => write!(f, "Idle"),
            Self::Connecting => write!(f, "Connecting"),
            Self::Connected => write!(f, "Connected"),
            Self::Disconnected => write!(f, "Disconnected"),
            Self::Reconnecting => write!(f, "Reconnecting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_can_connect() {
        assert!(ConnectionState::Idle.can_connect());
    }

    #[test]
    fn connected_cannot_connect() {
        assert!(!ConnectionState::Connected.can_connect());
    }

    #[test]
    fn connecting_cannot_connect() {
        assert!(!ConnectionState::Connecting.can_connect());
    }

    #[test]
    fn disconnected_can_connect() {
        assert!(ConnectionState::Disconnected.can_connect());
    }

    #[test]
    fn reconnecting_cannot_connect() {
        assert!(!ConnectionState::Reconnecting.can_connect());
    }

    #[test]
    fn only_connected_can_disconnect() {
        assert!(ConnectionState::Connected.can_disconnect());
        assert!(!ConnectionState::Idle.can_disconnect());
        assert!(!ConnectionState::Connecting.can_disconnect());
        assert!(!ConnectionState::Disconnected.can_disconnect());
        assert!(!ConnectionState::Reconnecting.can_disconnect());
    }

    #[test]
    fn is_connected_only_when_connected() {
        assert!(ConnectionState::Connected.is_connected());
        assert!(!ConnectionState::Idle.is_connected());
        assert!(!ConnectionState::Reconnecting.is_connected());
    }

    #[test]
    fn display_matches_variant_name() {
        assert_eq!(ConnectionState::Idle.to_string(), "Idle");
        assert_eq!(ConnectionState::Connected.to_string(), "Connected");
    }
}
