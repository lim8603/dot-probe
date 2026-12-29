//! The robot control server's library: the parts that run one robot, shared by the
//! `robot-serve` binary and anything that runs many robots in one process.

pub mod alarm_params;
pub mod assembly;
pub mod boot;
pub mod bundle_fetch;
#[cfg(feature = "virtual")]
pub mod causes;
pub mod counters;
pub mod data_dir;
pub mod deck;
pub mod dock_marker;
pub mod door_work;
pub mod factory;
pub mod fleet_link;
pub mod host_memory;
pub mod kept_file;
pub mod kept_frontier;
pub mod kept_settings;
pub mod layout_store;
pub mod lifetime;
pub mod log_queue;
pub mod payload_scan;
#[cfg(feature = "virtual")]
pub mod port_demo;
pub mod port_work;
pub mod rt_late;
pub mod sampler;
#[cfg(feature = "virtual")]
pub mod sim_doors;
#[cfg(feature = "virtual")]
pub mod sim_equipment;
pub mod sim_localization;
pub mod tick_report;
