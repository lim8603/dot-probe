//! `InfluxDB` v2 line-protocol [`RecordingSink`](probe_recording::RecordingSink)
//! driver (ADR-006 §7).
//!
//! The robot writes pose / velocity / sensor samples to a local `InfluxDB` over
//! the v2 HTTP write API; analysis happens off-robot (Grafana). The crate is
//! split into:
//!
//! - [`line_protocol`] — pure, dependency-free line-protocol encoder.
//! - [`sink`] — [`InfluxSink`], the HTTP-backed `RecordingSink`.

pub mod line_protocol;
pub mod sink;

pub use sink::{InfluxConfig, InfluxSink};
