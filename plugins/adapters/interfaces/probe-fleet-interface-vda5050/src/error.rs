use thiserror::Error;

/// Errors produced by the VDA5050 adapter layer.
#[derive(Debug, Error)]
pub enum Vda5050AdapterError {
    #[error("MQTT not connected")]
    NotConnected,

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("invalid VDA5050 message: {0}")]
    InvalidMessage(String),

    #[error("unknown operating mode: {0}")]
    UnknownOperatingMode(String),

    #[error("VDA5050 adapter error: {0}")]
    Other(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let cases: Vec<(Vda5050AdapterError, &str)> = vec![
            (Vda5050AdapterError::NotConnected, "MQTT not connected"),
            (
                Vda5050AdapterError::InvalidMessage("bad header".into()),
                "invalid VDA5050 message: bad header",
            ),
            (
                Vda5050AdapterError::UnknownOperatingMode("UNKNOWN".into()),
                "unknown operating mode: UNKNOWN",
            ),
            (
                Vda5050AdapterError::Other("test".into()),
                "VDA5050 adapter error: test",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected);
        }
    }
}
