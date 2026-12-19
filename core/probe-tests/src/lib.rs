//! Cross-crate integration tests for Probe core.
//!
//! Tests the interaction between `probe-world`, `probe-event`, and
//! `probe-clock` as they would be used in a real simulation pipeline.

/// The safety and control loops these suites spawn run under the allocation
/// guard: a heap call inside a guarded cycle aborts the run (ADR-078 P4).
#[cfg(test)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[cfg(test)]
mod fixtures;

#[cfg(test)]
mod world_pipeline;

#[cfg(test)]
mod clock_event;

#[cfg(test)]
mod simulation_lifecycle;

#[cfg(test)]
mod determinism;

#[cfg(test)]
mod adapter_robot;

/// Robot-layer to Fleet-axis translation. This is the only crate that sees both.
#[cfg(test)]
mod robot_fleet_axes;

#[cfg(test)]
mod vda5050_mapping;

#[cfg(test)]
mod adapter_determinism;

#[cfg(test)]
mod kinematics_integration;

#[cfg(test)]
mod safety_bms_integration;

#[cfg(test)]
mod ms010_device_attachment;

#[cfg(test)]
mod plugin_inventory;

#[cfg(test)]
mod dependency_licenses;

#[cfg(test)]
mod virtual_devices_rt;
