use thiserror::Error;

/// Errors produced by the world model.
#[derive(Debug, Error)]
pub enum WorldError {
    #[error("zone not found: {0}")]
    ZoneNotFound(String),

    #[error("equipment not found: {0}")]
    EquipmentNotFound(String),

    #[error("anchor not found: {0}")]
    AnchorNotFound(String),

    #[error("route node not found: {0}")]
    RouteNodeNotFound(String),

    #[error("duplicate zone id: {0}")]
    DuplicateZoneId(String),

    #[error("duplicate equipment id: {0}")]
    DuplicateEquipmentId(String),

    #[error("self-intersecting polygon")]
    SelfIntersectingPolygon,

    #[error("no path found from {from} to {to}")]
    NoPath { from: String, to: String },

    #[error("invalid world pack: {0}")]
    InvalidWorldPack(String),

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
            (WorldError::EquipmentNotFound("e1".into()), "equipment not found: e1"),
            (WorldError::AnchorNotFound("a1".into()), "anchor not found: a1"),
            (WorldError::RouteNodeNotFound("N1".into()), "route node not found: N1"),
            (WorldError::DuplicateZoneId("z1".into()), "duplicate zone id: z1"),
            (WorldError::DuplicateEquipmentId("e1".into()), "duplicate equipment id: e1"),
            (WorldError::SelfIntersectingPolygon, "self-intersecting polygon"),
            (
                WorldError::NoPath { from: "A".into(), to: "B".into() },
                "no path found from A to B",
            ),
            (WorldError::InvalidWorldPack("bad".into()), "invalid world pack: bad"),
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
