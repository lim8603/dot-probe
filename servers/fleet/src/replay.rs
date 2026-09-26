//! Replay read side: manifest scan and server-side seeking over the MCAP
//! segments the recorder writes. See ADR-042.
//!
//! The seek is the thin assembly the `mcap` crate leaves to us: a segment's
//! summary chunk index says which chunks cover a sim-time range, and only
//! those chunks are decompressed. Manifest scans read each file's **footer
//! only** (sans-IO summary reader over a seekable file), never the bytes of
//! the recording itself.
//!
//! ## Runs
//!
//! The sim clock restarts with the server, so segment sim ranges repeat
//! across process runs while numbered files stay ordered. Segments are
//! grouped into **runs** (sim going backwards between consecutive segments =
//! a restart), and a window request resolves within the **latest**
//! run that covers it: the same disambiguation an operator applies when two
//! recordings both claim "sim 00:05".

use std::fs::{self, File};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use probe_event_stream::StreamEvent;

use crate::recorder::RecorderError;

/// Suffix a closed segment file carries (the recorder's naming).
const CLOSED_SUFFIX: &str = ".mcap";

/// One closed segment's metadata, derived from its footer (or a linear scan
/// when a crash-adopted file has no summary).
#[derive(Clone, Debug)]
pub struct SegmentMeta {
    /// File name (manifest id).
    pub file: String,
    /// Absolute path for reads.
    pub path: PathBuf,
    /// Order among segments (from the file name; 0 for the older unnumbered ones).
    pub seq: u64,
    /// Wall-clock open time (from the file name).
    pub wall_start_ms: u64,
    /// First entry sim time (ms).
    pub sim_from_ms: u64,
    /// Last entry sim time (ms).
    pub sim_to_ms: u64,
    /// Entry count.
    pub entries: u64,
    /// Summary present = chunk-seekable.
    pub seekable: bool,
    /// Recording run (0-based, wall order).
    pub run: u32,
}

/// A window read's result: entries oldest-first plus whether the byte budget
/// cut it short.
#[derive(Debug)]
pub struct WindowSlice {
    /// Entries in range, oldest first.
    pub entries: Vec<StreamEvent>,
    /// True when the byte budget stopped the read before range end.
    pub truncated: bool,
}

/// Scan the segment directory: closed segments only, file order, runs
/// assigned. Unreadable files are skipped with a warning — one corrupt
/// segment must not take the whole manifest down.
#[must_use]
pub fn scan(dir: &Path) -> Vec<SegmentMeta> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut segments: Vec<SegmentMeta> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some((seq, wall_start_ms)) = crate::recorder::parse_segment_name(name, CLOSED_SUFFIX)
        else {
            continue;
        };
        match segment_meta(&entry.path(), name, seq, wall_start_ms) {
            Ok(Some(meta)) => segments.push(meta),
            Ok(None) => tracing::warn!("rewind: segment {name} holds no messages — skipped"),
            Err(e) => tracing::warn!("rewind: segment {name} unreadable ({e}) — skipped"),
        }
    }
    // The sequence, not the wall clock, which may have stepped back.
    segments.sort_by_key(|s| (s.seq, s.wall_start_ms));
    let mut run = 0u32;
    for i in 0..segments.len() {
        if i > 0 && segments[i].sim_from_ms < segments[i - 1].sim_to_ms {
            run += 1;
        }
        segments[i].run = run;
    }
    segments
}

/// Read one segment's metadata from its footer; falls back to a linear scan
/// when the summary is absent (crash-adopted file).
fn segment_meta(
    path: &Path,
    name: &str,
    seq: u64,
    wall_start_ms: u64,
) -> Result<Option<SegmentMeta>, RecorderError> {
    let mut meta = SegmentMeta {
        file: name.to_string(),
        path: path.to_path_buf(),
        seq,
        wall_start_ms,
        sim_from_ms: 0,
        sim_to_ms: 0,
        entries: 0,
        seekable: false,
        run: 0,
    };
    // A footer error is not a dead file: a kill-9 leftover has complete
    // flushed chunks and no footer at all — exactly what the linear fallback
    // below replays. Only `Ok(Some)` takes the seekable path.
    if let Some(summary) = read_footer_summary(path).ok().flatten() {
        let (Some(from_ns), Some(to_ns)) = (
            summary
                .chunk_indexes
                .iter()
                .map(|c| c.message_start_time)
                .min(),
            summary
                .chunk_indexes
                .iter()
                .map(|c| c.message_end_time)
                .max(),
        ) else {
            return Ok(None);
        };
        meta.sim_from_ms = from_ns / 1_000_000;
        meta.sim_to_ms = to_ns / 1_000_000;
        meta.entries = summary.stats.as_ref().map_or(0, |s| s.message_count);
        meta.seekable = true;
        return Ok(Some(meta));
    }
    // No summary: read the whole file once (crash leftovers are rare and at
    // most one segment long) and walk it linearly.
    let bytes = fs::read(path)?;
    let mut count = 0u64;
    let (mut from_ns, mut to_ns) = (u64::MAX, 0u64);
    for message in mcap::MessageStream::new(&bytes)? {
        // A crash can truncate the tail mid-record; everything before it is
        // still a recording — keep what parses.
        let Ok(message) = message else { break };
        count += 1;
        from_ns = from_ns.min(message.log_time);
        to_ns = to_ns.max(message.log_time);
    }
    if count == 0 {
        return Ok(None);
    }
    meta.sim_from_ms = from_ns / 1_000_000;
    meta.sim_to_ms = to_ns / 1_000_000;
    meta.entries = count;
    Ok(Some(meta))
}

/// Read a file's summary section without loading the recording itself — the
/// sans-IO reader asks for the footer ranges it needs and nothing else.
fn read_footer_summary(path: &Path) -> Result<Option<mcap::Summary>, RecorderError> {
    use mcap::sans_io::summary_reader::{SummaryReadEvent, SummaryReader, SummaryReaderOptions};
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut reader =
        SummaryReader::new_with_options(SummaryReaderOptions::default().with_file_size(len));
    while let Some(event) = reader.next_event() {
        match event? {
            SummaryReadEvent::ReadRequest(n) => {
                let read = file.read(reader.insert(n))?;
                reader.notify_read(read);
            }
            SummaryReadEvent::SeekRequest(to) => {
                let pos = file.seek(to)?;
                reader.notify_seeked(pos);
            }
        }
    }
    Ok(reader.finish())
}

/// Resolve which run a window request means: the **latest** run whose sim
/// coverage intersects `[at_ms, end_ms]`, or the latest run overall when none
/// does (the caller may still have a live tail to serve from).
#[must_use]
pub fn resolve_run(segments: &[SegmentMeta], at_ms: u64, end_ms: u64) -> Option<u32> {
    let covering = segments
        .iter()
        .filter(|s| s.sim_from_ms <= end_ms && s.sim_to_ms >= at_ms)
        .map(|s| s.run)
        .max();
    covering.or_else(|| segments.iter().map(|s| s.run).max())
}

/// Latest run index in the catalog (`None` when it is empty).
#[must_use]
pub fn latest_run(segments: &[SegmentMeta]) -> Option<u32> {
    segments.iter().map(|s| s.run).max()
}

/// Read the closed-segment part of one window: entries of `run` with sim time
/// in `[at_ms, end_ms]`, oldest first, stopping at `max_bytes` of payload.
///
/// Seekable segments decompress only the chunks the summary index says cover
/// the range; an adopted (summary-less) segment falls back to a linear walk.
///
/// # Errors
/// On filesystem or MCAP parse failure of a segment that was expected to be
/// readable (the scan already skipped unreadable ones).
pub fn read_closed_window(
    segments: &[SegmentMeta],
    run: u32,
    at_ms: u64,
    end_ms: u64,
    max_bytes: usize,
) -> Result<WindowSlice, RecorderError> {
    let (range_from_ns, range_to_ns) = (
        at_ms.saturating_mul(1_000_000),
        end_ms.saturating_mul(1_000_000),
    );
    let mut out = WindowSlice {
        entries: Vec::new(),
        truncated: false,
    };
    let mut budget = max_bytes;
    for meta in segments
        .iter()
        .filter(|s| s.run == run && s.sim_from_ms <= end_ms && s.sim_to_ms >= at_ms)
    {
        let bytes = fs::read(&meta.path)?;
        if meta.seekable {
            // The file changed between scan and read (or lost its footer):
            // fall back to the linear walk rather than failing the window.
            let Some(summary) = mcap::Summary::read(&bytes).ok().flatten() else {
                collect_linear(&bytes, range_from_ns, range_to_ns, &mut budget, &mut out)?;
                continue;
            };
            for index in summary.chunk_indexes.iter().filter(|c| {
                c.message_start_time <= range_to_ns && c.message_end_time >= range_from_ns
            }) {
                for message in summary.stream_chunk(&bytes, index)? {
                    let message = message?;
                    if !push_in_range(&message, range_from_ns, range_to_ns, &mut budget, &mut out) {
                        return Ok(out);
                    }
                }
            }
        } else {
            collect_linear(&bytes, range_from_ns, range_to_ns, &mut budget, &mut out)?;
            if out.truncated {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

/// Linear-walk fallback for summary-less files.
fn collect_linear(
    bytes: &[u8],
    at_ns: u64,
    end_ns: u64,
    budget: &mut usize,
    out: &mut WindowSlice,
) -> Result<(), RecorderError> {
    for message in mcap::MessageStream::new(bytes)? {
        let Ok(message) = message else { break };
        if !push_in_range(&message, at_ns, end_ns, budget, out) {
            return Ok(());
        }
    }
    Ok(())
}

/// Append one message when it falls in range; `false` stops the read (budget
/// exhausted — `out.truncated` is set).
fn push_in_range(
    message: &mcap::Message<'_>,
    at_ns: u64,
    end_ns: u64,
    budget: &mut usize,
    out: &mut WindowSlice,
) -> bool {
    if message.log_time < at_ns || message.log_time > end_ns {
        return true;
    }
    let payload = String::from_utf8_lossy(&message.data).into_owned();
    if payload.len() > *budget {
        out.truncated = true;
        return false;
    }
    *budget -= payload.len();
    out.entries.push(StreamEvent::new(
        message.log_time / 1_000_000,
        message.channel.topic.clone(),
        payload,
    ));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::{Now, RecorderConfig, SegmentRecorder};

    fn at(ms: u64) -> Now {
        Now {
            wall_ms: ms,
            mono_ms: ms,
        }
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("probe-replay-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn frame(sim_ms: u64, body: &str) -> StreamEvent {
        StreamEvent::new(sim_ms, "Frame", body)
    }

    /// Two runs on disk: run 0 (sim 0..100), then a "restart" whose sim range
    /// overlaps it (sim 0..80). The manifest must split them and a window at
    /// an ambiguous sim time must resolve to the newer run.
    fn two_runs(dir: &Path) {
        let cfg = |d: &Path| RecorderConfig {
            dir: d.to_path_buf(),
            segment_ms: u64::MAX,
            retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        };
        let mut run0 = SegmentRecorder::new(cfg(dir)).expect("run0");
        run0.append(&[frame(0, "{\"run\":0,\"t\":0}")], at(1_000))
            .expect("r0 a");
        run0.append(&[frame(100, "{\"run\":0,\"t\":100}")], at(1_500))
            .expect("r0 b");
        run0.close_segment().expect("seal r0");
        let mut run1 = SegmentRecorder::new(cfg(dir)).expect("run1");
        run1.append(&[frame(0, "{\"run\":1,\"t\":0}")], at(9_000))
            .expect("r1 a");
        run1.append(&[frame(80, "{\"run\":1,\"t\":80}")], at(9_500))
            .expect("r1 b");
        run1.close_segment().expect("seal r1");
    }

    #[test]
    fn scan_orders_by_wall_and_splits_runs_at_sim_restart() {
        let dir = scratch("runs");
        two_runs(&dir);

        let segments = scan(&dir);
        assert_eq!(segments.len(), 2);
        assert_eq!(
            (
                segments[0].run,
                segments[0].sim_from_ms,
                segments[0].sim_to_ms
            ),
            (0, 0, 100)
        );
        assert_eq!(
            (
                segments[1].run,
                segments[1].sim_from_ms,
                segments[1].sim_to_ms
            ),
            (1, 0, 80)
        );
        assert_eq!(segments[0].entries, 2);
        assert!(segments[0].seekable && segments[1].seekable);
    }

    /// A wall clock stepped back an hour mid-run leaves the run whole and in
    /// order: segments are ordered by their number, not their wall stamp.
    #[test]
    fn a_wall_clock_stepped_back_keeps_one_run_in_order() {
        let dir = scratch("stepback");
        let mut rec = SegmentRecorder::new(RecorderConfig {
            dir: dir.clone(),
            segment_ms: 1_000,
            retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        })
        .expect("new");
        rec.append(&[frame(0, "{\"t\":0}")], at(10_000_000))
            .expect("a");
        rec.append(
            &[frame(100, "{\"t\":100}")],
            Now {
                wall_ms: 10_000_000 - 3_600_000,
                mono_ms: 10_000_000 + 1_500,
            },
        )
        .expect("b");
        rec.close_segment().expect("seal");
        let segments = scan(&dir);
        assert_eq!(segments.len(), 2);
        assert_eq!((segments[0].sim_from_ms, segments[1].sim_from_ms), (0, 100));
        assert_eq!((segments[0].run, segments[1].run), (0, 0), "one run");
    }

    #[test]
    fn ambiguous_sim_time_resolves_to_the_latest_run() {
        let dir = scratch("resolve");
        two_runs(&dir);
        let segments = scan(&dir);

        // sim 50 exists in both runs — the newer recording wins.
        assert_eq!(resolve_run(&segments, 50, 60), Some(1));
        // sim 90..100 only ever happened in run 0.
        assert_eq!(resolve_run(&segments, 90, 100), Some(0));

        let window = read_closed_window(&segments, 1, 0, 60, usize::MAX).expect("window");
        assert_eq!(window.entries.len(), 1);
        assert!(window.entries[0].payload.contains("\"run\":1"));
        assert!(!window.truncated);
    }

    #[test]
    fn window_spans_a_segment_joint_within_one_run() {
        let dir = scratch("joint");
        let mut rec = SegmentRecorder::new(RecorderConfig {
            dir: dir.clone(),
            segment_ms: 1_000,
            retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        })
        .expect("new");
        rec.append(&[frame(10, "{\"n\":1}")], at(1_000)).expect("a");
        rec.append(&[frame(20, "{\"n\":2}")], at(1_200)).expect("b");
        // Wall crosses the rotation boundary — same run, next segment.
        rec.append(&[frame(30, "{\"n\":3}")], at(2_100)).expect("c");
        rec.close_segment().expect("seal");

        let segments = scan(&dir);
        assert_eq!(segments.len(), 2);
        assert_eq!(latest_run(&segments), Some(0), "one run, two segments");

        let window = read_closed_window(&segments, 0, 15, 35, usize::MAX).expect("window");
        let sims: Vec<u64> = window.entries.iter().map(|e| e.sim_time_ms).collect();
        assert_eq!(sims, vec![20, 30], "joint crossed, range respected");
    }

    #[test]
    fn byte_budget_truncates_and_says_so() {
        let dir = scratch("budget");
        let mut rec = SegmentRecorder::new(RecorderConfig {
            dir: dir.clone(),
            segment_ms: u64::MAX,
            retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        })
        .expect("new");
        let big = format!("{{\"pad\":\"{}\"}}", "x".repeat(300));
        rec.append(
            &[frame(10, &big), frame(20, &big), frame(30, &big)],
            at(1_000),
        )
        .expect("append");
        rec.close_segment().expect("seal");

        let segments = scan(&dir);
        let window = read_closed_window(&segments, 0, 0, 100, 700).expect("window");
        assert_eq!(window.entries.len(), 2, "third entry exceeds the budget");
        assert!(window.truncated, "truncation must be declared, not silent");
    }

    /// A kill-9 leftover has complete flushed chunks and **no footer** — a
    /// dropped `Writer` still finishes (its `Drop` calls `finish()`), so the
    /// fixture is built by sealing a segment and cutting it after its last
    /// chunk, which is byte-for-byte what a crash leaves behind.
    #[test]
    fn adopted_summaryless_segment_is_scanned_and_replayed_linearly() {
        let dir = scratch("adopted");
        let mut rec = SegmentRecorder::new(RecorderConfig {
            dir: dir.clone(),
            segment_ms: u64::MAX,
            retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
        })
        .expect("new");
        rec.append(&[frame(10, "{\"n\":1}"), frame(20, "{\"n\":2}")], at(1_000))
            .expect("append");
        rec.close_segment().expect("seal");

        let path = dir.join("rewind-0000000001-0000000001000.mcap");
        let bytes = fs::read(&path).expect("read sealed");
        let summary = mcap::Summary::read(&bytes)
            .expect("parse")
            .expect("summary");
        let cut = summary
            .chunk_indexes
            .iter()
            .map(|c| c.chunk_start_offset + c.chunk_length)
            .max()
            .expect("has chunks");
        fs::write(&path, &bytes[..usize::try_from(cut).expect("offset fits")])
            .expect("truncate after last chunk");

        let segments = scan(&dir);
        assert_eq!(segments.len(), 1);
        assert!(!segments[0].seekable, "no summary — linear replay");
        assert_eq!(
            (
                segments[0].sim_from_ms,
                segments[0].sim_to_ms,
                segments[0].entries
            ),
            (10, 20, 2)
        );

        let window = read_closed_window(&segments, 0, 0, 100, usize::MAX).expect("window");
        assert_eq!(window.entries.len(), 2);
        assert_eq!(window.entries[1].kind, "Frame");
    }
}
