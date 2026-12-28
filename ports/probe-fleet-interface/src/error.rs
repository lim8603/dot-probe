use thiserror::Error;

/// Errors produced by the adapter layer.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AdapterError {
    #[error("adapter not connected: {0}")]
    NotConnected(String),

    #[error("dispatch failed: {0}")]
    DispatchFailed(String),

    #[error("interrupt failed: {0}")]
    InterruptFailed(String),

    #[error("unsupported capability: {0}")]
    UnsupportedCapability(String),

    #[error("channel closed")]
    ChannelClosed,

    #[error("adapter error: {0}")]
    Other(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let cases: Vec<(AdapterError, &str)> = vec![
            (
                AdapterError::NotConnected("sim-01".into()),
                "adapter not connected: sim-01",
            ),
            (
                AdapterError::DispatchFailed("timeout".into()),
                "dispatch failed: timeout",
            ),
            (
                AdapterError::InterruptFailed("busy".into()),
                "interrupt failed: busy",
            ),
            (
                AdapterError::UnsupportedCapability("manipulation".into()),
                "unsupported capability: manipulation",
            ),
            (AdapterError::ChannelClosed, "channel closed"),
            (
                AdapterError::Other("unknown".into()),
                "adapter error: unknown",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected);
        }
    }
}
