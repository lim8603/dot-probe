//! World model IR (4-Layer), Zone, and `RouteGraph`.
//!
//! This crate is a WASM build target — keep dependencies `no_std`-compatible
//! where possible.

pub mod types;
pub mod entity;
pub mod layer;
pub mod route_graph;
pub mod world_model;
pub mod world_pack;
pub mod error;

#[cfg(feature = "wasm")]
pub mod wasm;

pub use error::WorldError;
pub use types::{Pose, Polygon, ZoneTaxonomy};
pub use entity::{Zone, Equipment, Anchor, RouteNode, RouteLink, Direction, equipment_type, node_constraint};
pub use layer::{GeometryLayer, SemanticLayer, OperationalLayer, NavigationLayer, Structure, Obstacle, WalkableArea, Reservation};
pub use route_graph::{RouteGraph, PathResult};
pub use world_model::WorldModel;
pub use world_pack::{WorldPack, WorldPackManifest, WorldPackHash};
