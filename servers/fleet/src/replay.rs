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

use crate::recorder::{RecorderError, SegmentClock};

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
    /// Recording run (0-based, wall order). Not a name: it shifts when
    /// retention deletes the oldest run.
    pub run: u32,
    /// The run's name: the number of the first segment it opened. Stays when
    /// retention deletes earlier segments.
    pub run_id: u64,
    /// Frame wall-clock ms of the first entry.
    pub wall_from_ms: u64,
    /// Frame wall-clock ms of the last entry.
    pub wall_to_ms: u64,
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
        let Some(parsed) = crate::recorder::parse_segment_name(name, CLOSED_SUFFIX) else {
            continue;
        };
        match segment_meta(&entry.path(), name, parsed) {
            Ok(Some(meta)) => segments.push(meta),
            Ok(None) => tracing::warn!("rewind: segment {name} holds no messages — skipped"),
            Err(e) => tracing::warn!("rewind: segment {name} unreadable ({e}) — skipped"),
        }
    }
    // The sequence, not the wall clock, which may have stepped back.
    segments.sort_by_key(|s| (s.seq, s.wall_start_ms));
    // A sealed name carries its run. An older name or a crash leftover joins
    // the run before it unless the sim clock went back, which starts a run
    // named by its first segment.
    let mut run = 0u32;
    for i in 0..segments.len() {
        if segments[i].run_id == 0 {
            segments[i].run_id = match i.checked_sub(1).map(|p| &segments[p]) {
                Some(prev) if segments[i].sim_from_ms >= prev.sim_to_ms => prev.run_id,
                _ => segments[i].seq,
            };
        }
        if i > 0 && segments[i].run_id != segments[i - 1].run_id {
            run += 1;
        }
        segments[i].run = run;
    }
    segments
}

/// Read one segment's metadata from its name and footer; falls back to a
/// linear scan when the summary is absent (crash-adopted file).
///
/// A sealed name gives the run and the wall span. Without one the run is left
/// `0` for [`scan`] to assign, and the wall span is the entries' own frame
/// wall clock on a linear scan, or, from a footer, the opening time plus the
/// sim span (an older segment, gone within the retention period).
fn segment_meta(
    path: &Path,
    name: &str,
    parsed: crate::recorder::SegmentName,
) -> Result<Option<SegmentMeta>, RecorderError> {
    let mut meta = SegmentMeta {
        file: name.to_string(),
        path: path.to_path_buf(),
        seq: parsed.seq,
        wall_start_ms: parsed.opened_ms,
        sim_from_ms: 0,
        sim_to_ms: 0,
        entries: 0,
        seekable: false,
        run: 0,
        run_id: parsed.sealed.map_or(0, |s| s.run_id),
        wall_from_ms: parsed.sealed.map_or(parsed.opened_ms, |s| s.wall_from_ms),
        wall_to_ms: parsed.sealed.map_or(0, |s| s.wall_to_ms),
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
        if parsed.sealed.is_none() {
            meta.wall_to_ms = meta
                .wall_from_ms
                .saturating_add(meta.sim_to_ms.saturating_sub(meta.sim_from_ms));
        }
        return Ok(Some(meta));
    }
    // No summary: read the whole file once (crash leftovers are rare and at
    // most one segment long) and walk it linearly.
    let bytes = fs::read(path)?;
    let mut count = 0u64;
    let (mut from_ns, mut to_ns) = (u64::MAX, 0u64);
    let (mut wall_from_ns, mut wall_to_ns) = (u64::MAX, 0u64);
    for message in mcap::MessageStream::new(&bytes)? {
        // A crash can truncate the tail mid-record; everything before it is
        // still a recording — keep what parses.
        let Ok(message) = message else { break };
        count += 1;
        from_ns = from_ns.min(message.log_time);
        to_ns = to_ns.max(message.log_time);
        wall_from_ns = wall_from_ns.min(message.publish_time);
        wall_to_ns = wall_to_ns.max(message.publish_time);
    }
    if count == 0 {
        return Ok(None);
    }
    meta.sim_from_ms = from_ns / 1_000_000;
    meta.sim_to_ms = to_ns / 1_000_000;
    meta.entries = count;
    if parsed.sealed.is_none() {
        meta.wall_from_ms = wall_from_ns / 1_000_000;
        meta.wall_to_ms = wall_to_ns / 1_000_000;
    }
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

/// What a window request reads: sealed segments of one run, and whether this
/// run's live tail goes on from them.
#[derive(Debug)]
pub struct WindowSource {
    /// The run's sealed segments, in order.
    pub segments: Vec<SegmentMeta>,
    /// The window is this run's, so the live tail continues the segments.
    pub live_tail: bool,
}

/// Resolve which run a window request `[at_ms, end_ms]` means.
///
/// The sim clock starts over with each run, so a sim time alone is ambiguous.
/// It names this run wherever this run has reached it: this run's sealed
/// segments are those numbered `first_seq` on (the recorder numbers on from
/// the segments already there, whatever the wall clock says), and `reached_ms`
/// is the furthest sim time its loop has ticked to, sealed or not. Only past
/// that does a window fall to an earlier run: the latest one whose sealed
/// coverage meets it, with no live tail, or nothing when none does.
///
/// Sealed coverage alone cannot tell: right after a restart this run has sealed
/// nothing yet, and past its last seal it is still running, while an earlier
/// run's segments cover the same sim times.
#[must_use]
pub fn window_source(
    segments: &[SegmentMeta],
    first_seq: u64,
    reached_ms: u64,
    at_ms: u64,
    end_ms: u64,
) -> WindowSource {
    let (this, earlier): (Vec<SegmentMeta>, Vec<SegmentMeta>) =
        segments.iter().cloned().partition(|s| s.seq >= first_seq);
    let sealed_to = this.iter().map(|s| s.sim_to_ms).max().unwrap_or(0);
    if at_ms <= reached_ms.max(sealed_to) {
        return WindowSource {
            segments: this,
            live_tail: true,
        };
    }
    let run = earlier
        .iter()
        .filter(|s| s.sim_from_ms <= end_ms && s.sim_to_ms >= at_ms)
        .map(|s| s.run)
        .max();
    WindowSource {
        segments: earlier.into_iter().filter(|s| Some(s.run) == run).collect(),
        live_tail: false,
    }
}

/// Pairs [`RunClock`] keeps: a quarter of an hour at one a second, past the
/// longest a segment stays open.
const RUN_CLOCK_KEEP: usize = 900;

/// This run's wall-to-sim clock, for the wall times its sealed segments do not
/// hold yet: the run's first frame and the latest pairs, one a second at most.
/// The tick loop notes every frame; the replay routes read it.
#[derive(Debug, Default)]
pub struct RunClock {
    inner: std::sync::Mutex<RunClockInner>,
}

#[derive(Debug, Default)]
struct RunClockInner {
    first: Option<(u64, u64)>,
    recent: SegmentClock,
}

/// This run's clock as a replay route reads it: `(sim ms, wall ms)` pairs.
#[derive(Clone, Debug)]
pub struct RunClockView {
    /// The run's first frame.
    pub first: (u64, u64),
    /// The latest frame.
    pub latest: (u64, u64),
    /// The kept pairs, oldest first, the latest last.
    pub recent: SegmentClock,
}

impl RunClock {
    /// Notes one frame's sim and frame wall time.
    pub fn note(&self, sim_ms: u64, wall_ms: u64) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        inner.first.get_or_insert((sim_ms, wall_ms));
        inner.recent.note(sim_ms, wall_ms);
        let kept = inner.recent.0.len();
        if kept > 2 * RUN_CLOCK_KEEP {
            inner.recent.0.drain(..kept - RUN_CLOCK_KEEP);
        }
    }

    /// The clock so far; `None` before the first frame.
    #[must_use]
    pub fn view(&self) -> Option<RunClockView> {
        let inner = self.inner.lock().ok()?;
        Some(RunClockView {
            first: inner.first?,
            latest: *inner.recent.0.last()?,
            recent: inner.recent.clone(),
        })
    }
}

/// This run as a wall-time seek sees it.
#[derive(Clone, Debug)]
pub struct CurrentRun {
    /// Its name: the number of the first segment it opens.
    pub run_id: u64,
    /// Its clock so far.
    pub clock: RunClockView,
}

/// Where a wall time falls in the recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallSeek {
    /// The run that was recording then.
    pub run_id: u64,
    /// The sim time that run had reached then.
    pub sim_ms: u64,
    /// The run is this one, whose live tail goes on from its segments.
    pub current: bool,
}

/// Find the run that was recording at `wall_ms` and the sim time it had
/// reached then; `None` where none was (between runs, before what retention
/// kept, ahead of now). Wall time does not repeat across runs as sim time
/// does, so a wall time names one run; where a clock stepped back makes two
/// claim it, the later run answers.
///
/// The sim time comes from a clock table, not a straight line: this run's own
/// latest pairs where they reach, else the sealed segment holding the wall time
/// (or the next one, across the joint between two), else, for this run, its
/// first frame and its latest pairs.
#[must_use]
pub fn seek_wall(
    segments: &[SegmentMeta],
    current: Option<&CurrentRun>,
    wall_ms: u64,
) -> Option<WallSeek> {
    let mut spans: std::collections::BTreeMap<u64, (u64, u64)> = std::collections::BTreeMap::new();
    let mut widen = |run_id: u64, from: u64, to: u64| {
        let span = spans.entry(run_id).or_insert((from, to));
        *span = (span.0.min(from), span.1.max(to));
    };
    for s in segments {
        widen(s.run_id, s.wall_from_ms, s.wall_to_ms);
    }
    if let Some(c) = current {
        widen(c.run_id, c.clock.first.1, c.clock.latest.1);
    }
    let run_id = spans
        .iter()
        .rev()
        .find(|(_, (from, to))| *from <= wall_ms && wall_ms <= *to)
        .map(|(run_id, _)| *run_id)?;
    let current = current.filter(|c| c.run_id == run_id);
    let seek = |sim_ms| WallSeek {
        run_id,
        sim_ms,
        current: current.is_some(),
    };
    if let Some(c) = current
        && c.clock
            .recent
            .0
            .first()
            .is_some_and(|&(_, wall)| wall <= wall_ms)
    {
        return c.clock.recent.sim_at(wall_ms).map(seek);
    }
    if let Some(segment) = segments
        .iter()
        .filter(|s| s.run_id == run_id)
        .find(|s| s.wall_to_ms >= wall_ms)
    {
        return segment_clock(segment)
            .sim_at(wall_ms.max(segment.wall_from_ms))
            .map(seek);
    }
    let c = current?;
    let mut joined = SegmentClock(vec![c.clock.first]);
    joined.0.extend(c.clock.recent.0.iter().copied());
    joined.sim_at(wall_ms).map(seek)
}

/// A sealed segment's wall-to-sim table from its [metadata
/// record](crate::recorder::SEGMENT_METADATA); a straight line across its sim
/// and wall spans for one written before the table (gone within the retention
/// period) or one that cannot be read.
fn segment_clock(segment: &SegmentMeta) -> SegmentClock {
    let line = || {
        SegmentClock(vec![
            (segment.sim_from_ms, segment.wall_from_ms),
            (segment.sim_to_ms, segment.wall_to_ms),
        ])
    };
    let Ok(bytes) = fs::read(&segment.path) else {
        return line();
    };
    let Some(summary) = mcap::Summary::read(&bytes).ok().flatten() else {
        return line();
    };
    summary
        .metadata_indexes
        .iter()
        .find(|m| m.name == crate::recorder::SEGMENT_METADATA)
        .and_then(|index| mcap::read::metadata(&bytes, index).ok())
        .and_then(|record| SegmentClock::decode(record.metadata.get("clock")?))
        .filter(|clock| !clock.0.is_empty())
        .unwrap_or_else(line)
}

/// How a window request names its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowStart {
    /// A sim time, within the run [`window_source`] resolves.
    Sim(u64),
    /// A frame wall-clock time, which names one run ([`seek_wall`]).
    Wall(u64),
}

/// What a window request reads: the source, the sim time it starts at, and,
/// for a wall-clock start, where that fell. A wall time no run was recording
/// at reads nothing.
#[must_use]
pub fn resolve_window(
    segments: &[SegmentMeta],
    first_seq: u64,
    reached_ms: u64,
    current: Option<&CurrentRun>,
    start: WindowStart,
    span_ms: u64,
) -> (WindowSource, u64, Option<WallSeek>) {
    let wall_ms = match start {
        WindowStart::Sim(at_ms) => {
            let end_ms = at_ms.saturating_add(span_ms);
            let source = window_source(segments, first_seq, reached_ms, at_ms, end_ms);
            return (source, at_ms, None);
        }
        WindowStart::Wall(wall_ms) => wall_ms,
    };
    match seek_wall(segments, current, wall_ms) {
        // This run has reached the sim time its own clock gave.
        Some(seek) if seek.current => {
            let end_ms = seek.sim_ms.saturating_add(span_ms);
            let reached = reached_ms.max(seek.sim_ms);
            let source = window_source(segments, first_seq, reached, seek.sim_ms, end_ms);
            (source, seek.sim_ms, Some(seek))
        }
        Some(seek) => (run_source(segments, seek.run_id), seek.sim_ms, Some(seek)),
        None => (run_source(&[], 0), 0, None),
    }
}

/// The sealed segments of an earlier run, which a window there reads with no
/// live tail.
#[must_use]
pub fn run_source(segments: &[SegmentMeta], run_id: u64) -> WindowSource {
    WindowSource {
        segments: segments
            .iter()
            .filter(|s| s.run_id == run_id)
            .cloned()
            .collect(),
        live_tail: false,
    }
}

/// Read the closed-segment part of one window: entries of `segments` (one
/// run's, from [`window_source`]) with sim time in `[at_ms, end_ms]`, oldest
/// first, stopping at `max_bytes` of payload.
///
/// Seekable segments decompress only the chunks the summary index says cover
/// the range; an adopted (summary-less) segment falls back to a linear walk.
///
/// # Errors
/// On filesystem or MCAP parse failure of a segment that was expected to be
/// readable (the scan already skipped unreadable ones).
pub fn read_closed_window(
    segments: &[SegmentMeta],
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
        .filter(|s| s.sim_from_ms <= end_ms && s.sim_to_ms >= at_ms)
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

    /// Run 1 (segment 2) is this run, reached to sim 80: a sim time it has
    /// reached is its own, and only past that does run 0 answer.
    #[test]
    fn a_sim_time_this_run_reached_is_this_runs() {
        let dir = scratch("resolve");
        two_runs(&dir);
        let segments = scan(&dir);
        let this_run = segments[1].seq;

        // sim 50 exists in both runs — this run has reached it.
        let source = window_source(&segments, this_run, 80, 50, 60);
        assert!(source.live_tail);
        let window = read_closed_window(&source.segments, 0, 60, usize::MAX).expect("window");
        assert_eq!(window.entries.len(), 1);
        assert!(window.entries[0].payload.contains("\"run\":1"));
        assert!(!window.truncated);
        // sim 90..100 only ever happened in run 0.
        let source = window_source(&segments, this_run, 80, 90, 100);
        assert!(!source.live_tail, "an earlier run has no live tail");
        let window = read_closed_window(&source.segments, 90, 100, usize::MAX).expect("window");
        assert_eq!(window.entries.len(), 1);
        assert!(window.entries[0].payload.contains("\"run\":0"));
    }

    fn sealed(seq: u64, run: u32, sim_from_ms: u64, sim_to_ms: u64) -> SegmentMeta {
        SegmentMeta {
            file: format!("rewind-{seq}.mcap"),
            path: PathBuf::from(format!("rewind-{seq}.mcap")),
            seq,
            wall_start_ms: seq,
            sim_from_ms,
            sim_to_ms,
            entries: 1,
            seekable: true,
            run,
            run_id: u64::from(run) + 1,
            wall_from_ms: sim_from_ms,
            wall_to_ms: sim_to_ms,
        }
    }

    fn seqs(source: &WindowSource) -> Vec<u64> {
        source.segments.iter().map(|s| s.seq).collect()
    }

    /// Right after a restart this run has sealed nothing, and the previous run
    /// covers the sim times it is ticking through: the window is this run's
    /// live tail alone.
    #[test]
    fn right_after_a_restart_the_window_is_this_runs_tail_alone() {
        let earlier = [sealed(1, 0, 0, 300_000), sealed(2, 0, 300_000, 600_000)];
        let source = window_source(&earlier, 3, 20_000, 0, 30_000);
        assert!(source.live_tail);
        assert!(source.segments.is_empty(), "{:?}", seqs(&source));
    }

    /// Past this run's last seal it is still running: a window there is its
    /// live tail, not the earlier run that covers the same sim times.
    #[test]
    fn past_this_runs_last_seal_the_window_is_still_this_runs() {
        let segments = [sealed(1, 0, 0, 600_000), sealed(2, 1, 0, 300_000)];
        let source = window_source(&segments, 2, 400_000, 350_000, 380_000);
        assert!(source.live_tail);
        assert_eq!(seqs(&source), [2]);
    }

    /// Past every sim time this run has reached, the latest earlier run that
    /// covers the window answers, and nothing does where none covers it.
    #[test]
    fn past_what_this_run_reached_an_earlier_run_answers_or_nothing() {
        let segments = [
            sealed(1, 0, 0, 900_000),
            sealed(2, 1, 0, 600_000),
            sealed(3, 2, 0, 100_000),
        ];
        let source = window_source(&segments, 3, 120_000, 500_000, 530_000);
        assert!(!source.live_tail);
        assert_eq!(seqs(&source), [2], "the latest earlier run covering it");
        let source = window_source(&segments, 3, 120_000, 700_000, 730_000);
        assert_eq!(seqs(&source), [1]);
        let source = window_source(&segments, 3, 120_000, 950_000, 980_000);
        assert!(!source.live_tail);
        assert!(source.segments.is_empty(), "no run covers it");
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
        assert_eq!(
            (segments[0].run, segments[1].run),
            (0, 0),
            "one run, two segments"
        );

        let window = read_closed_window(&segments, 15, 35, usize::MAX).expect("window");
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
        let window = read_closed_window(&segments, 0, 100, 700).expect("window");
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

        // A crash leaves the name the segment was opened under.
        let sealed = dir
            .join("rewind-0000000001-0000000001000-r0000000001-0000000001000-0000000001000.mcap");
        let path = dir.join("rewind-0000000001-0000000001000.mcap");
        let bytes = fs::read(&sealed).expect("read sealed");
        fs::remove_file(&sealed).expect("unseal");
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

        let window = read_closed_window(&segments, 0, 100, usize::MAX).expect("window");
        assert_eq!(window.entries.len(), 2);
        assert_eq!(window.entries[1].kind, "Frame");
        assert_eq!(
            (segments[0].wall_from_ms, segments[0].wall_to_ms),
            (1_000, 1_000),
            "the wall span from the entries themselves"
        );
        assert_eq!(segments[0].run_id, 1);
    }

    /// A wall time names the run recording then and the sim time it had
    /// reached, by its clock table; between runs there is nothing.
    #[test]
    fn a_wall_time_names_its_run_and_sim_time() {
        let dir = scratch("seek");
        two_runs(&dir);
        let segments = scan(&dir);
        assert_eq!(
            segments.iter().map(|s| s.run_id).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(
            (segments[1].wall_from_ms, segments[1].wall_to_ms),
            (9_000, 9_500)
        );

        let seek = seek_wall(&segments, None, 9_200).expect("run 2");
        assert_eq!((seek.run_id, seek.sim_ms, seek.current), (2, 32, false));
        let seek = seek_wall(&segments, None, 1_200).expect("run 1");
        assert_eq!((seek.run_id, seek.sim_ms), (1, 40));
        assert_eq!(seek_wall(&segments, None, 5_000), None, "between runs");
        assert_eq!(
            seek_wall(&segments, None, 20_000),
            None,
            "ahead of the recording"
        );

        // Sim 40 happened in both runs; the wall time read run 1's.
        let source = run_source(&segments, 1);
        let window = read_closed_window(&source.segments, 0, 100, usize::MAX).expect("window");
        assert!(
            window
                .entries
                .iter()
                .all(|e| e.payload.contains("\"run\":0"))
        );
    }

    /// This run's own latest pairs answer a wall time past its sealed segments,
    /// though the sim clock fell behind the wall clock there.
    #[test]
    fn this_runs_latest_pairs_answer_past_its_seals() {
        let earlier = [sealed(1, 0, 0, 300_000)];
        let clock = RunClock::default();
        clock.note(0, 1_000_000);
        clock.note(1_000, 1_002_000);
        clock.note(2_000, 1_004_000);
        let current = CurrentRun {
            run_id: 2,
            clock: clock.view().expect("noted"),
        };
        let seek = seek_wall(&earlier, Some(&current), 1_003_000).expect("this run");
        assert_eq!((seek.run_id, seek.sim_ms, seek.current), (2, 1_500, true));
        assert_eq!(
            seek_wall(&earlier, Some(&current), 1_005_000),
            None,
            "ahead of now"
        );
    }
}
