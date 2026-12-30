//! Fixtures shared by the fleet integration tests.
//!
//! Each test binary pulls in the parts it needs with `mod common;`, so any one
//! binary leaves most of this unused.
// Integration-test helpers: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixtures they call, and a panic in setup *is* the
// suite failing.
#![allow(dead_code, clippy::expect_used, clippy::unwrap_used)]

#[cfg(feature = "serve")]
pub mod auth;
pub mod conduit;
#[cfg(feature = "serve")]
pub mod db;
#[cfg(feature = "serve")]
pub mod ledger;
pub mod reports;
pub mod scripted;
pub mod sync_fleet;
pub mod world;
