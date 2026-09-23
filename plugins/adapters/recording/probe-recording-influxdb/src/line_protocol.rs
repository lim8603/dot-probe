//! `InfluxDB` v2 line-protocol encoder.
//!
//! Pure, dependency-free encoding of [`RecordPoint`]s to the
//! [line protocol](https://docs.influxdata.com/influxdb/v2/reference/syntax/line-protocol/):
//!
//! ```text
//! measurement,tag=value field=value,field2=value2 1700000000000
//! ```
//!
//! Escaping follows the spec:
//! - measurement: escape `,` and ` `
//! - tag keys / tag values / field keys: escape `,`, `=`, ` `
//! - string field values: wrapped in `"`, escaping `"` and `\`
//!
//! Field type suffixes: integer `i`, unsigned `u`, boolean `t`/`f`,
//! float none, string quoted. The timestamp is emitted verbatim, so it must
//! match the sink's write precision — [`InfluxConfig::new`](crate::InfluxConfig::new)
//! defaults to `precision=ms`, which matches the millisecond `timestamp_ms`.

use probe_recording::{FieldValue, RecordPoint, RecordingError};

/// Encode a batch of points to a newline-delimited line-protocol payload.
///
/// An empty slice yields an empty string. Each point is validated:
/// an empty measurement or field key, an empty `fields` vector, or a
/// non-finite float field is rejected.
///
/// # Errors
///
/// Returns [`RecordingError::EmptyFields`] for a point with no fields, or
/// [`RecordingError::Encode`] for an empty measurement / field key or a
/// non-finite float field.
pub fn encode_batch(points: &[RecordPoint]) -> Result<String, RecordingError> {
    let mut out = String::new();
    for p in points {
        encode_point_into(&mut out, p)?;
        out.push('\n');
    }
    Ok(out)
}

/// Encode a single point (no trailing newline).
///
/// # Errors
///
/// See [`encode_batch`].
pub fn encode_point(point: &RecordPoint) -> Result<String, RecordingError> {
    let mut out = String::new();
    encode_point_into(&mut out, point)?;
    Ok(out)
}

fn encode_point_into(out: &mut String, p: &RecordPoint) -> Result<(), RecordingError> {
    if p.measurement.is_empty() {
        return Err(RecordingError::Encode("empty measurement name".to_owned()));
    }
    // Newlines / carriage returns cannot be escaped in line protocol — they
    // terminate a line — so a component containing one would split or corrupt
    // the batch. Reject the whole point instead (the sink skips it).
    reject_line_breaks(&p.measurement, "measurement", &p.measurement)?;
    if p.fields.is_empty() {
        return Err(RecordingError::EmptyFields {
            measurement: p.measurement.clone(),
        });
    }

    escape_into(out, &p.measurement, Escaping::Measurement);

    // Tags — skip any with an empty key or value (line protocol rejects
    // empty tag components; dropping them keeps a valid line).
    for (k, v) in &p.tags {
        if k.is_empty() || v.is_empty() {
            continue;
        }
        reject_line_breaks(k, "tag key", &p.measurement)?;
        reject_line_breaks(v, "tag value", &p.measurement)?;
        out.push(',');
        escape_into(out, k, Escaping::Tag);
        out.push('=');
        escape_into(out, v, Escaping::Tag);
    }

    out.push(' ');
    for (i, (k, v)) in p.fields.iter().enumerate() {
        if k.is_empty() {
            return Err(RecordingError::Encode(format!(
                "empty field key in measurement `{}`",
                p.measurement
            )));
        }
        reject_line_breaks(k, "field key", &p.measurement)?;
        if i > 0 {
            out.push(',');
        }
        escape_into(out, k, Escaping::Tag);
        out.push('=');
        encode_field_value(out, v, &p.measurement)?;
    }

    if let Some(ts) = p.timestamp_ms {
        out.push(' ');
        // u64 has no escaping concerns.
        out.push_str(&ts.to_string());
    }

    Ok(())
}

fn encode_field_value(
    out: &mut String,
    value: &FieldValue,
    measurement: &str,
) -> Result<(), RecordingError> {
    match value {
        FieldValue::Float(f) => {
            if !f.is_finite() {
                return Err(RecordingError::Encode(format!(
                    "non-finite float field in measurement `{measurement}`"
                )));
            }
            // `to_string` renders integral floats without a decimal (e.g.
            // `1`), which line protocol still parses as a float field.
            out.push_str(&f.to_string());
        }
        FieldValue::Int(i) => {
            out.push_str(&i.to_string());
            out.push('i');
        }
        FieldValue::UInt(u) => {
            out.push_str(&u.to_string());
            out.push('u');
        }
        FieldValue::Bool(b) => {
            out.push(if *b { 't' } else { 'f' });
        }
        FieldValue::Str(s) => {
            reject_line_breaks(s, "string field value", measurement)?;
            out.push('"');
            for c in s.chars() {
                if c == '"' || c == '\\' {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        }
        // `FieldValue` is `#[non_exhaustive]` (ADR-019 semver): silently
        // dropping or mis-typing an unknown value would corrupt the series,
        // so refuse to encode it.
        other => {
            return Err(RecordingError::Encode(format!(
                "unsupported field value {other:?} in measurement `{measurement}`"
            )));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Escaping {
    /// Measurement names escape `,` and space.
    Measurement,
    /// Tag keys / values and field keys escape `,`, `=`, and space.
    Tag,
}

/// Reject a component that contains a `\n` or `\r` — these terminate a line
/// in line protocol and cannot be escaped, so they would split or corrupt the
/// batch. `what` / `measurement` are for the error message.
fn reject_line_breaks(s: &str, what: &str, measurement: &str) -> Result<(), RecordingError> {
    if s.contains('\n') || s.contains('\r') {
        return Err(RecordingError::Encode(format!(
            "{what} in measurement `{measurement}` contains a line break"
        )));
    }
    Ok(())
}

fn escape_into(out: &mut String, s: &str, kind: Escaping) {
    for c in s.chars() {
        let needs_escape = match kind {
            Escaping::Measurement => c == ',' || c == ' ',
            Escaping::Tag => c == ',' || c == '=' || c == ' ',
        };
        if needs_escape {
            out.push('\\');
        }
        out.push(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_basic_point_with_timestamp() {
        let p = RecordPoint::new("pose")
            .tag("robot", "amr-01")
            .field("x", 1.5_f64)
            .field("y", -2.0_f64)
            .at_ms(1_700_000_000_000);
        let line = encode_point(&p).unwrap();
        assert_eq!(line, "pose,robot=amr-01 x=1.5,y=-2 1700000000000");
    }

    #[test]
    fn encodes_all_field_types() {
        let p = RecordPoint::new("m")
            .field("f", 3.25_f64)
            .field("i", -7_i64)
            .field("u", 9_u64)
            .field("b", true)
            .field("s", "hi");
        let line = encode_point(&p).unwrap();
        assert_eq!(line, r#"m f=3.25,i=-7i,u=9u,b=t,s="hi""#);
    }

    #[test]
    fn escapes_measurement_tags_and_field_keys() {
        let p = RecordPoint::new("a b,c")
            .tag("t,1", "v=1")
            .field("k 1", 1.0_f64);
        let line = encode_point(&p).unwrap();
        // measurement: space + comma escaped; tag key/value: comma/equals
        // escaped; field key: space escaped.
        assert_eq!(line, r"a\ b\,c,t\,1=v\=1 k\ 1=1");
    }

    #[test]
    fn escapes_string_field_quotes_and_backslashes() {
        let p = RecordPoint::new("m").field("s", r#"a"b\c"#);
        let line = encode_point(&p).unwrap();
        assert_eq!(line, r#"m s="a\"b\\c""#);
    }

    #[test]
    fn skips_empty_tag_components() {
        let p = RecordPoint::new("m")
            .tag("", "v")
            .tag("k", "")
            .tag("ok", "yes")
            .field("f", 1.0_f64);
        let line = encode_point(&p).unwrap();
        assert_eq!(line, "m,ok=yes f=1");
    }

    #[test]
    fn batch_is_newline_delimited() {
        let batch = vec![
            RecordPoint::new("a").field("x", 1_i64),
            RecordPoint::new("b").field("y", 2_i64),
        ];
        let payload = encode_batch(&batch).unwrap();
        assert_eq!(payload, "a x=1i\nb y=2i\n");
    }

    #[test]
    fn rejects_empty_measurement() {
        let p = RecordPoint::new("").field("x", 1.0_f64);
        assert!(matches!(encode_point(&p), Err(RecordingError::Encode(_)),));
    }

    #[test]
    fn rejects_empty_fields() {
        let p = RecordPoint::new("m");
        assert!(matches!(
            encode_point(&p),
            Err(RecordingError::EmptyFields { .. }),
        ));
    }

    #[test]
    fn rejects_non_finite_float() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let p = RecordPoint::new("m").field("x", bad);
            assert!(matches!(encode_point(&p), Err(RecordingError::Encode(_)),));
        }
    }

    #[test]
    fn rejects_empty_field_key() {
        let p = RecordPoint::new("m").field("", 1.0_f64);
        assert!(matches!(encode_point(&p), Err(RecordingError::Encode(_)),));
    }

    #[test]
    fn empty_batch_is_empty_string() {
        assert_eq!(encode_batch(&[]).unwrap(), "");
    }

    #[test]
    fn rejects_line_breaks_in_any_component() {
        // measurement
        assert!(matches!(
            encode_point(&RecordPoint::new("a\nb").field("x", 1.0_f64)),
            Err(RecordingError::Encode(_)),
        ));
        // tag value
        assert!(matches!(
            encode_point(&RecordPoint::new("m").tag("k", "v\nw").field("x", 1.0_f64)),
            Err(RecordingError::Encode(_)),
        ));
        // field key
        assert!(matches!(
            encode_point(&RecordPoint::new("m").field("k\ry", 1.0_f64)),
            Err(RecordingError::Encode(_)),
        ));
        // string field value
        assert!(matches!(
            encode_point(&RecordPoint::new("m").field("s", "a\nb")),
            Err(RecordingError::Encode(_)),
        ));
    }
}
