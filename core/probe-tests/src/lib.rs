//! Cross-crate integration tests for Probe core.
//!
//! Tests the interaction between `probe-world`, `probe-event`, and
//! `probe-clock` as they would be used in a real simulation pipeline.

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

/// 로봇 층 ↔ Fleet 축 번역 (TASK-168). 두 크레이트가 다 보이는 유일한 자리다.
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
