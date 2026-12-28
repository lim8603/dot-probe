use thiserror::Error;

/// Errors produced by the world model.
#[derive(Debug, Error)]
pub enum WorldError {
    #[error("zone not found: {0}")]
    ZoneNotFound(String),

    #[error("equipment not found: {0}")]
    EquipmentNotFound(String),

    #[error("port not found: {0}")]
    PortNotFound(String),

    #[error("route node not found: {0}")]
    RouteNodeNotFound(String),

    #[error("duplicate zone id: {0}")]
    DuplicateZoneId(String),

    #[error("duplicate equipment id: {0}")]
    DuplicateEquipmentId(String),

    #[error("duplicate port id: {0}")]
    DuplicatePortId(String),

    #[error("port {port} names route node {node}, which this world does not have")]
    PortNodeNotFound { port: String, node: String },

    #[error("duplicate route node id: {0}")]
    DuplicateRouteNodeId(String),

    #[error("self-intersecting polygon in entity: {0}")]
    SelfIntersectingPolygon(String),

    #[error("no path found from {from} to {to}")]
    NoPath { from: String, to: String },

    #[error("invalid world pack: {0}")]
    InvalidWorldPack(String),

    #[error("invalid layout bundle: {0}")]
    InvalidLayoutBundle(String),

    /// A node arrival radius that is not a positive number of metres, or a link
    /// drive whose orientation is not a finite number of radians.
    #[error("invalid route motion: {0}")]
    InvalidRouteMotion(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let cases: Vec<(WorldError, &str)> = vec![
            (WorldError::ZoneNotFound("z1".into()), "zone not found: z1"),
            (
                WorldError::EquipmentNotFound("e1".into()),
                "equipment not found: e1",
            ),
            (WorldError::PortNotFound("p1".into()), "port not found: p1"),
            (
                WorldError::RouteNodeNotFound("N1".into()),
                "route node not found: N1",
            ),
            (
                WorldError::DuplicateZoneId("z1".into()),
                "duplicate zone id: z1",
            ),
            (
                WorldError::DuplicateEquipmentId("e1".into()),
                "duplicate equipment id: e1",
            ),
            (
                WorldError::SelfIntersectingPolygon("z1".into()),
                "self-intersecting polygon in entity: z1",
            ),
            (
                WorldError::DuplicatePortId("p1".into()),
                "duplicate port id: p1",
            ),
            (
                WorldError::PortNodeNotFound {
                    port: "p1".into(),
                    node: "N9".into(),
                },
                "port p1 names route node N9, which this world does not have",
            ),
            (
                WorldError::DuplicateRouteNodeId("N1".into()),
                "duplicate route node id: N1",
            ),
            (
                WorldError::NoPath {
                    from: "A".into(),
                    to: "B".into(),
                },
                "no path found from A to B",
            ),
            (
                WorldError::InvalidWorldPack("bad".into()),
                "invalid world pack: bad",
            ),
            (
                WorldError::InvalidLayoutBundle("bad".into()),
                "invalid layout bundle: bad",
            ),
            (
                WorldError::InvalidRouteMotion("bad".into()),
                "invalid route motion: bad",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected);
        }
    }

    #[test]
    fn from_serde_json_error() {
        let json_err = serde_json::from_str::<serde_json::Value>("NOT JSON").unwrap_err();
        let world_err = WorldError::from(json_err);
        assert!(matches!(world_err, WorldError::Json(_)));
        assert!(world_err.to_string().contains("JSON error"));
    }
}
