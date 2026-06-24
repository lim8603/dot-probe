//! Virtual device drivers (TASK-087, ADR-017).
//!
//! Simulation-First needs device Port implementations that produce *plausible
//! behaviour* without real hardware — ADR-017's "행동, 물리 아님" (behaviour,
//! not physics) principle. These are richer than the bare `Stub*` test doubles
//! in [`probe_device`] / [`probe_attachment`]: they evolve over time (a lift
//! raises at a rate and latches at its end-stop; a battery drains as it is
//! polled), so a robot booted entirely on virtual devices exercises the real
//! control / attachment runtimes end-to-end.
//!
//! # Provided devices
//!
//! - [`VirtualLift`] — [`LiftPort`](probe_attachment::LiftPort) with
//!   time-integrated height and end-stop latching. The reference Direct-Control
//!   attachment for the [`AttachmentRuntime`] demo (TASK-085).
//! - [`VirtualBattery`] — [`PowerStatePort`](probe_device::PowerStatePort)
//!   with a state-of-charge that drains (or charges) each driver cycle. A
//!   [`Connectable`](probe_device::Connectable) device managed by the
//!   `DeviceManager`.
//!
//! # Pattern for the rest
//!
//! Other categories (scanner, IMU, `IoMap`, vision, BMS telemetry, conveyor,
//! gripper) follow the same shape — implement the category Port over an
//! internal behavioural model advanced either on each `DeviceDriver::read`
//! (Connectable devices) or computed from a command timestamp (attachments
//! driven by a sub-runtime). They are added as Simulation needs them
//! (richer fidelity converges with the MS-006 simulator).

pub mod battery;
pub mod lift;

pub use battery::VirtualBattery;
pub use lift::VirtualLift;
