//! Identifier value objects for the orchestration aggregates.
//!
//! All ids are Probe-issued UUIDs (BR-007) wrapped in distinct newtypes so the
//! compiler rejects passing a [`TaskId`] where a [`MissionId`] is expected.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Define a UUID newtype with the conventions shared by every Fleet id.
macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Generate a fresh, random (v4) identifier.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// Wrap an existing UUID (e.g. when rehydrating from storage).
            #[must_use]
            pub fn from_uuid(id: Uuid) -> Self {
                Self(id)
            }

            /// The underlying UUID.
            #[must_use]
            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl From<Uuid> for $name {
            fn from(id: Uuid) -> Self {
                Self(id)
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                core::fmt::Display::fmt(&self.0, f)
            }
        }
    };
}

define_id! {
    /// Identifier for a [`Mission`](crate::mission::Mission).
    MissionId
}

define_id! {
    /// Identifier for a [`Task`](crate::task::Task).
    TaskId
}

define_id! {
    /// Identifier for an [`Order`](crate::order::Order).
    OrderId
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_per_call() {
        assert_ne!(TaskId::new(), TaskId::new());
    }

    #[test]
    fn round_trips_through_uuid() {
        let raw = Uuid::new_v4();
        let id = MissionId::from_uuid(raw);
        assert_eq!(id.as_uuid(), raw);
        assert_eq!(MissionId::from(raw), id);
    }

    #[test]
    fn display_matches_inner_uuid() {
        let raw = Uuid::new_v4();
        let id = OrderId::from_uuid(raw);
        assert_eq!(id.to_string(), raw.to_string());
    }

    #[test]
    fn serde_is_transparent() {
        let id = TaskId::new();
        let json = serde_json::to_string(&id).unwrap();
        // Transparent: serializes as a bare UUID string, not a wrapper object.
        assert_eq!(json, format!("\"{}\"", id.as_uuid()));
        let parsed: TaskId = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, id);
    }
}
