//! The standard protocols as the Solution's migrations ship them, for tests
//! that run them. Built only for tests and with the `seeded-protocols`
//! feature: it embeds the migrations' text.

use crate::protocol::{ProtocolBody, seeded_body};

/// The Solution's migrations that write the standard protocols, in order. A
/// migration that changes a standard protocol is added here, and a Solution
/// test fails while one is missing.
pub const SOLUTION_MIGRATIONS: &str = concat!(
    include_str!("../../../servers/solution/migrations/0001_baseline.sql"),
    include_str!("../../../servers/solution/migrations/0002_standard_door_v2.sql"),
    include_str!("../../../servers/solution/migrations/0003_system_rows_in_english.sql"),
);

/// The body of the standard protocol `name` as the migrations leave it.
///
/// # Panics
/// When no migration writes a protocol by that name.
#[must_use]
pub fn standard_body(name: &str) -> ProtocolBody {
    seeded_body(SOLUTION_MIGRATIONS, name)
        .unwrap_or_else(|| panic!("no standard protocol named {name}"))
}
