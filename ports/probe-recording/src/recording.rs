//! Time-series recording port — [`RecordingSink`] + [`RecordPoint`].
//!
//! TASK-089 (MS-010, ADR-006 §7). A [`RecordPoint`] is a single
//! measurement sample (pose, velocity, a sensor reading) modelled directly
//! on the `InfluxDB` data model — a `measurement` name, string `tags`, typed
//! `fields`, and an optional millisecond `timestamp`. The production
//! driver encodes these to `InfluxDB` line protocol; the runtime batches
//! them through a [`RecordingSink`].

use thiserror::Error;

/// A typed field value on a [`RecordPoint`].
///
/// Mirrors the `InfluxDB` field type set. `Float` / `Int` / `UInt` / `Bool`
/// map to native line-protocol field types; `Str` is emitted as a quoted
/// string field.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum FieldValue {
    /// 64-bit float field.
    Float(f64),
    /// Signed 64-bit integer field (line protocol `i` suffix).
    Int(i64),
    /// Unsigned 64-bit integer field (line protocol `u` suffix).
    UInt(u64),
    /// Boolean field.
    Bool(bool),
    /// Quoted string field.
    Str(String),
}

impl From<f64> for FieldValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}
impl From<i64> for FieldValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}
impl From<u64> for FieldValue {
    fn from(v: u64) -> Self {
        Self::UInt(v)
    }
}
impl From<bool> for FieldValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<&str> for FieldValue {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}
impl From<String> for FieldValue {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

/// A single time-series sample.
///
/// At least one field is required for a meaningful point — an empty
/// `fields` vector is rejected by drivers (see
/// [`RecordingError::EmptyFields`]).
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`new`](Self::new) + [`tag`](Self::tag)/[`field`](Self::field).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RecordPoint {
    /// Measurement name (e.g., `"pose"`, `"battery"`).
    pub measurement: String,
    /// Indexed string tags (e.g., `("robot", "amr-01")`). Order preserved.
    pub tags: Vec<(String, String)>,
    /// Typed field values. Must be non-empty.
    pub fields: Vec<(String, FieldValue)>,
    /// Millisecond timestamp. `None` lets the sink stamp on write
    /// (server-side or local clock).
    pub timestamp_ms: Option<u64>,
}

impl RecordPoint {
    /// Start a point for `measurement` with no tags/fields.
    #[must_use]
    pub fn new(measurement: impl Into<String>) -> Self {
        Self {
            measurement: measurement.into(),
            tags: Vec::new(),
            fields: Vec::new(),
            timestamp_ms: None,
        }
    }

    /// Add an indexed string tag.
    #[must_use]
    pub fn tag(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.tags.push((key.into(), value.into()));
        self
    }

    /// Add a typed field.
    #[must_use]
    pub fn field(mut self, key: impl Into<String>, value: impl Into<FieldValue>) -> Self {
        self.fields.push((key.into(), value.into()));
        self
    }

    /// Set the millisecond timestamp.
    #[must_use]
    pub fn at_ms(mut self, timestamp_ms: u64) -> Self {
        self.timestamp_ms = Some(timestamp_ms);
        self
    }
}

/// Failure writing a batch to a [`RecordingSink`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RecordingError {
    /// A point carried no fields — line protocol requires at least one.
    #[error("record point `{measurement}` has no fields")]
    EmptyFields {
        /// The offending measurement name.
        measurement: String,
    },
    /// The point structure could not be encoded (e.g., an empty
    /// measurement name or a non-finite float field).
    #[error("failed to encode record batch: {0}")]
    Encode(String),
    /// The underlying transport failed (network error, non-2xx HTTP
    /// status, closed connection).
    #[error("recording transport error: {0}")]
    Transport(String),
}

/// A sink that durably records batches of [`RecordPoint`]s.
///
/// Implementations: the `InfluxDB` line-protocol driver
/// (`plugins/adapters/recording`), the in-memory [`MemorySink`] used for
/// tests, and simulation/no-op sinks.
///
/// `write` SHOULD be batch-efficient — the runtime accumulates points and
/// flushes a slice at a time.
#[async_trait::async_trait]
pub trait RecordingSink: Send + Sync {
    /// Durably record a batch of points. An empty slice is a no-op success.
    ///
    /// # Errors
    ///
    /// Returns [`RecordingError`] if any point is malformed
    /// ([`EmptyFields`](RecordingError::EmptyFields) /
    /// [`Encode`](RecordingError::Encode)) or the transport fails
    /// ([`Transport`](RecordingError::Transport)).
    async fn write(&self, points: &[RecordPoint]) -> Result<(), RecordingError>;

    /// Flush any buffered points. The default is a no-op for sinks that
    /// write through synchronously.
    ///
    /// # Errors
    ///
    /// Returns [`RecordingError::Transport`] if a buffered flush fails.
    async fn flush(&self) -> Result<(), RecordingError> {
        Ok(())
    }
}

/// In-memory [`RecordingSink`] that appends every written point to a shared
/// vector — for tests and simulation.
#[derive(Debug, Default)]
pub struct MemorySink {
    points: std::sync::Mutex<Vec<RecordPoint>>,
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and the inherent accessors are infallible. RSK-014 (3) / TASK-140"
)]
impl MemorySink {
    /// Create an empty sink.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot of every point written so far.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn points(&self) -> Vec<RecordPoint> {
        self.points
            .lock()
            .expect("MemorySink mutex poisoned")
            .clone()
    }

    /// Number of points recorded so far.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.points.lock().expect("MemorySink mutex poisoned").len()
    }

    /// Whether no points have been recorded.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points
            .lock()
            .expect("MemorySink mutex poisoned")
            .is_empty()
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it — there is no consistent state left to report and the trait method's error type describes storage failures, not that. RSK-014 (3) / TASK-140"
)]
#[async_trait::async_trait]
impl RecordingSink for MemorySink {
    async fn write(&self, points: &[RecordPoint]) -> Result<(), RecordingError> {
        for p in points {
            if p.fields.is_empty() {
                return Err(RecordingError::EmptyFields {
                    measurement: p.measurement.clone(),
                });
            }
        }
        self.points
            .lock()
            .expect("MemorySink mutex poisoned")
            .extend_from_slice(points);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_point_builder() {
        let p = RecordPoint::new("pose")
            .tag("robot", "amr-01")
            .field("x", 1.5_f64)
            .field("y", -2.0_f64)
            .field("seq", 7_u64)
            .at_ms(1_000);
        assert_eq!(p.measurement, "pose");
        assert_eq!(p.tags, vec![("robot".to_owned(), "amr-01".to_owned())]);
        assert_eq!(p.fields.len(), 3);
        assert_eq!(p.timestamp_ms, Some(1_000));
        assert_eq!(p.fields[2], ("seq".to_owned(), FieldValue::UInt(7)));
    }

    #[test]
    fn field_value_conversions() {
        assert_eq!(FieldValue::from(1.5_f64), FieldValue::Float(1.5));
        assert_eq!(FieldValue::from(-3_i64), FieldValue::Int(-3));
        assert_eq!(FieldValue::from(4_u64), FieldValue::UInt(4));
        assert_eq!(FieldValue::from(true), FieldValue::Bool(true));
        assert_eq!(FieldValue::from("hi"), FieldValue::Str("hi".to_owned()));
    }

    #[tokio::test]
    async fn memory_sink_records_points() {
        let sink = MemorySink::new();
        assert!(sink.is_empty());
        let batch = vec![
            RecordPoint::new("pose").field("x", 1.0_f64),
            RecordPoint::new("battery").field("soc", 0.9_f64),
        ];
        sink.write(&batch).await.unwrap();
        assert_eq!(sink.len(), 2);
        assert_eq!(sink.points()[1].measurement, "battery");
        // Empty batch is a no-op.
        sink.write(&[]).await.unwrap();
        assert_eq!(sink.len(), 2);
    }

    #[tokio::test]
    async fn memory_sink_rejects_empty_fields() {
        let sink = MemorySink::new();
        let bad = vec![RecordPoint::new("pose")];
        assert_eq!(
            sink.write(&bad).await,
            Err(RecordingError::EmptyFields {
                measurement: "pose".to_owned(),
            }),
        );
        assert!(sink.is_empty());
    }

    #[tokio::test]
    async fn memory_sink_flush_is_noop() {
        let sink = MemorySink::new();
        sink.flush().await.unwrap();
    }
}
