//! Motion rules a robot and the console must apply alike.
//!
//! The robot drives by these rules and the console shows their results before
//! anything moves, so both build from this crate rather than each keeping a
//! copy. It stays pure — no I/O, no state, no robot runtime — so it compiles to
//! wasm as it is.

pub mod drive_limits;
