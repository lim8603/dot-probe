use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::WorldError;
use crate::world_model::WorldModel;

/// SHA-256 hash of the world pack content.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorldPackHash(pub String);

impl WorldPackHash {
    /// Compute from raw bytes.
    #[must_use]
    pub fn from_bytes(data: &[u8]) -> Self {
        let hash = Sha256::digest(data);
        Self(hex::encode(hash))
    }
}

impl std::fmt::Display for WorldPackHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// World pack manifest metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldPackManifest {
    pub version: String,
    pub layout_id: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A world pack: manifest + IR + optional meta mapping.
///
/// Structure: `manifest.json + world.ir.json + meta_mapping.json`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldPack {
    pub manifest: WorldPackManifest,
    pub world_ir_json: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta_mapping_json: Option<String>,
}

impl WorldPack {
    /// Compute the deterministic hash of the pack content.
    ///
    /// Uses length-prefixed fields and presence markers to prevent
    /// hash collisions from field boundary ambiguity.
    ///
    /// # Panics
    ///
    /// Panics if `WorldPackManifest` serialization fails, which it cannot:
    /// every field is a `String` or `Option<String>`, and `serde_json` fails
    /// only on non-string map keys, non-finite floats, or a custom `Serialize`
    /// that errors — none of which this struct can produce. A hash that can
    /// fail is a worse contract than one that cannot, so the signature stays
    /// total (RSK-014 (3) / TASK-140).
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "unreachable: the manifest is all String fields, so serde_json cannot fail. RSK-014 (3) / TASK-140"
    )]
    pub fn compute_hash(&self) -> WorldPackHash {
        let mut hasher = Sha256::new();

        // Manifest — length-prefixed to avoid boundary ambiguity.
        let manifest_bytes = serde_json::to_string(&self.manifest)
            .expect("WorldPackManifest serialization must not fail");
        hasher.update((manifest_bytes.len() as u64).to_le_bytes());
        hasher.update(manifest_bytes.as_bytes());

        // World IR — length-prefixed.
        hasher.update((self.world_ir_json.len() as u64).to_le_bytes());
        hasher.update(self.world_ir_json.as_bytes());

        // Meta mapping — presence marker + optional content.
        match &self.meta_mapping_json {
            Some(meta) => {
                hasher.update([1u8]); // present
                hasher.update((meta.len() as u64).to_le_bytes());
                hasher.update(meta.as_bytes());
            }
            None => {
                hasher.update([0u8]); // absent
            }
        }

        WorldPackHash(hex::encode(hasher.finalize()))
    }

    /// Parse the embedded IR JSON into a `WorldModel`.
    ///
    /// # Errors
    ///
    /// Returns `WorldError::Json` on parse failure, or a validation error.
    pub fn load_world_model(&self) -> Result<WorldModel, WorldError> {
        WorldModel::from_json(&self.world_ir_json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_deterministic() {
        let pack = WorldPack {
            manifest: WorldPackManifest {
                version: "1.0".into(),
                layout_id: "layout-1".into(),
                created_at: "2026-04-04T00:00:00Z".into(),
                description: None,
            },
            world_ir_json: r#"{"geometry":{}}"#.into(),
            meta_mapping_json: None,
        };
        let h1 = pack.compute_hash();
        let h2 = pack.compute_hash();
        assert_eq!(h1, h2);
        assert_eq!(h1.0.len(), 64); // SHA-256 hex = 64 chars.
    }

    #[test]
    fn hash_with_meta_mapping() {
        let pack_without = WorldPack {
            manifest: WorldPackManifest {
                version: "1.0".into(),
                layout_id: "layout-1".into(),
                created_at: "2026-04-04T00:00:00Z".into(),
                description: None,
            },
            world_ir_json: "{}".into(),
            meta_mapping_json: None,
        };
        let pack_with = WorldPack {
            manifest: WorldPackManifest {
                version: "1.0".into(),
                layout_id: "layout-1".into(),
                created_at: "2026-04-04T00:00:00Z".into(),
                description: None,
            },
            world_ir_json: "{}".into(),
            meta_mapping_json: Some(r#"{"key":"value"}"#.into()),
        };
        // meta_mapping changes the hash.
        assert_ne!(pack_without.compute_hash(), pack_with.compute_hash());
    }

    #[test]
    fn load_world_model_invalid_json() {
        let pack = WorldPack {
            manifest: WorldPackManifest {
                version: "1.0".into(),
                layout_id: "layout-1".into(),
                created_at: "2026-04-04T00:00:00Z".into(),
                description: None,
            },
            world_ir_json: "NOT VALID JSON".into(),
            meta_mapping_json: None,
        };
        assert!(pack.load_world_model().is_err());
    }

    #[test]
    fn world_pack_hash_display() {
        let hash = WorldPackHash("abc123".into());
        assert_eq!(format!("{hash}"), "abc123");
    }

    #[test]
    fn world_pack_hash_from_bytes() {
        let h1 = WorldPackHash::from_bytes(b"hello");
        let h2 = WorldPackHash::from_bytes(b"hello");
        assert_eq!(h1, h2);
        assert_eq!(h1.0.len(), 64);
        // Different input → different hash.
        let h3 = WorldPackHash::from_bytes(b"world");
        assert_ne!(h1, h3);
    }

    #[test]
    fn different_content_different_hash() {
        let pack_a = WorldPack {
            manifest: WorldPackManifest {
                version: "1.0".into(),
                layout_id: "layout-1".into(),
                created_at: "2026-04-04T00:00:00Z".into(),
                description: None,
            },
            world_ir_json: r#"{"geometry":{"a":1}}"#.into(),
            meta_mapping_json: None,
        };
        let pack_b = WorldPack {
            manifest: WorldPackManifest {
                version: "1.0".into(),
                layout_id: "layout-1".into(),
                created_at: "2026-04-04T00:00:00Z".into(),
                description: None,
            },
            world_ir_json: r#"{"geometry":{"a":2}}"#.into(),
            meta_mapping_json: None,
        };
        assert_ne!(pack_a.compute_hash(), pack_b.compute_hash());
    }
}
