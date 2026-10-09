//! The robot control server's library: the parts that run one robot, shared by the
//! `robot-serve` binary and anything that runs many robots in one process.

pub mod factory;
#[cfg(feature = "virtual")]
pub mod port_demo;
pub mod port_work;
