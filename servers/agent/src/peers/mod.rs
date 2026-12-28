//! The lower axis: the side where the agent talks to the software it manages. See ADR-048.
//!
//! The upper axis is between our own components; this one goes outward. Its contract is
//! `proto/managed_sw.proto`, and the other side may be a third party. That is why it has a
//! file of its own and imports nothing else.
//!
//! The layer is split in two:
//!
//! | Module | What | Feature |
//! |---|---|---|
//! | [`safety`] | Decision: folds answers into proceed or hold, failing closed | none (pure) |
//! | `client` | Calls: the lower-axis RPCs over tonic | `serve` |
//!
//! The hard part is not the call but *what to do when no answer came*, so that part lives
//! on the side without sockets.

pub mod safety;

#[cfg(feature = "serve")]
pub mod book;
#[cfg(feature = "serve")]
pub mod client;
