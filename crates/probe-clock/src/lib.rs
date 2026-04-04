//! `SimClock`, `DeterminismLevel`, and Seeded RNG.
//!
//! Provides deterministic time control for simulation and replay.

pub mod types;
pub mod clock;
pub mod rng;
pub mod error;

pub use types::{DeterminismLevel, SimulationFidelity};
pub use clock::SimClock;
pub use rng::SeededRng;
pub use error::ClockError;
