//! World model IR (4-Layer), Zone, and `RouteGraph`.
//!
//! This crate is a WASM build target — keep dependencies `no_std`-compatible
//! where possible.

pub mod binding;
pub mod cell_array;
pub mod entity;
pub mod error;
pub mod interference;
pub mod kernel_identity;
pub mod layer;
pub mod layout_bundle;
pub mod protocol;
pub mod route_graph;
pub mod types;
pub mod world_model;
pub mod world_pack;

#[cfg(any(test, feature = "seeded-protocols"))]
pub mod seeded;
#[cfg(feature = "wasm")]
pub mod wasm;

pub use binding::TaskBinding;
pub use cell_array::{BodyOffset, Cell, CellArray, CellArrayError, CellMode};
pub use entity::{
    ContactOffset, DirectComm, Equipment, LinkDrive, OrientationType, Port, PortDirection,
    ProtocolExecutor, REVERSE_LINK_SUFFIX, RouteLink, RouteNode, Zone, equipment_type,
    node_constraint,
};
pub use error::WorldError;
pub use interference::{
    InterferingPair, LinkNodePair, LinkSpanPair, ModelOutline, SiteLink, SiteNode,
    interfering_link_nodes, interfering_link_spans, interfering_pairs,
};
pub use layer::{
    DEFAULT_NODE_ARRIVAL_RADIUS_M, GeometryLayer, NavigationLayer, Obstacle, OperationalLayer,
    Reservation, SemanticLayer, Structure, WalkableArea,
};
pub use layout_bundle::{
    BUNDLE_KIND_LAYOUT, BundleRef, LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink,
    LayoutNode,
};
/// The curve kernel a link's shape is read with, so every reader of a world
/// judges a curve the same way. See ADR-096.
pub use probe_math::nurbs;
pub use protocol::{PinnedProtocol, ProtocolBody, SignalRole, StageAction};
pub use route_graph::{
    Congestion, Departure, LegTimes, LinkExit, LinkShape, PathResult, RouteGraph, TravelTime,
};
pub use types::{Polygon, Pose, ZoneTaxonomy};
pub use world_model::WorldModel;
pub use world_pack::{WorldPack, WorldPackHash, WorldPackManifest};
