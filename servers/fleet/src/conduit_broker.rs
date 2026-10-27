//! How much the embedded conduit MQTT broker keeps in memory.
//!
//! rumqttd keeps every message published on a subscribed filter in that
//! filter's in-memory log, whether or not every subscriber has read it. The log
//! is trimmed only by size: once its newest segment holds
//! [`SEGMENT_BYTES`], a new segment starts, and past [`SEGMENT_COUNT`] segments
//! the oldest is dropped. Every robot state report therefore stays in the
//! fleet's memory until its filter reaches that bound, so the bound is the
//! fleet's memory, robot by robot, and not a backlog nobody would ever use.
//!
//! Nothing reads the log back once it is delivered: robots and the fleet's own
//! links connect with a clean session, so a robot that reconnects starts from
//! the newest message and the fleet sends what it still owes it again. The log
//! only has to carry a reader that falls briefly behind.

/// Bytes of one log segment. A robot reports its state at least once a second
/// and more often while it changes, so a segment holds the last stretch of its
/// reports, far more than a reader falls behind; a payload larger than a
/// segment still goes through, in a segment of its own.
pub const SEGMENT_BYTES: usize = 256 * 1024;

/// Segments one filter's log keeps, the one being filled among them. With
/// [`SEGMENT_BYTES`] this bounds a filter at about half a megabyte.
pub const SEGMENT_COUNT: usize = 2;

/// The router settings of the fleet's embedded broker.
#[must_use]
pub fn router_config() -> rumqttd::RouterConfig {
    rumqttd::RouterConfig {
        max_connections: 100,
        max_outgoing_packet_count: 200,
        max_segment_size: SEGMENT_BYTES,
        max_segment_count: SEGMENT_COUNT,
        ..Default::default()
    }
}
