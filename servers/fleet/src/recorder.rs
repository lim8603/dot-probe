//! MCAP segment recorder: Live Rewind's write side. See ADR-042.
//!
//! The tick loop's fanout batch (domain events plus one full-frame snapshot) is
//! appended to an open MCAP segment. Segments rotate on a period of monotonic
//! time, and closing one writes the summary section (chunk index) that makes it seekable;
//! the replay read side ([`crate::replay`]) picks chunks by time from exactly that
//! index. Closed segments open directly in Foxglove Studio.
//!
//! Not behind a port: the contract is the file format, so there is no second
//! implementation to abstract over. File IO is synchronous by nature, so the
//! recorder owns a dedicated OS thread fed by a bounded channel, and the tick
//! loop only ever `try_send`s: recording must never stall control.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

use probe_event_stream::StreamEvent;

/// File-name prefix of every segment this recorder owns. Retention only ever
/// deletes files matching this shape — anything else in the directory is not
/// ours to touch.
const SEGMENT_PREFIX: &str = "rewind-";
/// Suffix of a closed, summary-bearing (= seekable) segment.
const CLOSED_SUFFIX: &str = ".mcap";
/// Suffix while the segment is still being appended to (no summary yet).
const OPEN_SUFFIX: &str = ".mcap.part";
/// How far the wall clock may run ahead of the monotonic clock before retention
/// stops trusting it.
const CLOCK_JUMP_TOLERANCE_MS: u64 = 60_000;

/// The wall clock as far as a retention sweep trusts it: no further ahead of
/// `anchor` (the first reading) than the monotonic time since. A clock stepped
/// forward would otherwise age everything at once and delete it; one stepped
/// back only postpones deletion. `what` names the sweep in the warning.
pub(crate) fn trusted_wall_ms(anchor: Now, now: Now, what: &str) -> u64 {
    let bound = anchor
        .wall_ms
        .saturating_add(now.mono_ms.saturating_sub(anchor.mono_ms))
        .saturating_add(CLOCK_JUMP_TOLERANCE_MS);
    if now.wall_ms > bound {
        tracing::warn!(
            ahead_ms = now.wall_ms - bound,
            "{what}: the wall clock ran ahead of monotonic time; retention holds back"
        );
    }
    now.wall_ms.min(bound)
}
/// Buffer between the tick loop and the recorder thread. At the default 5
/// frames/s this holds nearly a minute; a disk that lags longer than that gets
/// ticks dropped from the recording (and the loop says so), never a stalled
/// fleet.
const RECORD_BUFFER: usize = 256;

/// Recording parameters, resolved by the `fleet-serve` binary from `REWIND_DIR`,
/// `REWIND_SEGMENT_SECS`, and the retention config ([`crate::retention_config`]).
#[derive(Clone, Debug)]
pub struct RecorderConfig {
    /// Segment directory (created if absent).
    pub dir: PathBuf,
    /// Length of one segment before rotation, in monotonic time.
    pub segment_ms: u64,
    /// Wall-clock age (ms) past which a closed segment is deleted. Shared and
    /// runtime-mutable: the sweep reads it live, so the settings page can change
    /// rewind retention without a restart ([`crate::retention_config`]).
    pub retention_ms: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

/// Failure opening, writing, or closing a segment.
#[derive(Debug, thiserror::Error)]
pub enum RecorderError {
    /// Filesystem failure (create/rename/flush).
    #[error("rewind segment io: {0}")]
    Io(#[from] std::io::Error),
    /// MCAP encoding failure.
    #[error("rewind segment encode: {0}")]
    Mcap(#[from] mcap::McapError),
}

/// One segment currently being written.
struct OpenSegment {
    writer: mcap::Writer<BufWriter<File>>,
    part_path: PathBuf,
    /// `rewind-<seq>-<opened>`: the sealed name adds the run and wall span.
    stem: String,
    opened_mono_ms: u64,
    /// Frame wall-clock ms of the first and last entry.
    wall_span: Option<(u64, u64)>,
    clock: SegmentClock,
    /// kind → channel id, so repeated kinds don't re-negotiate with the writer.
    channels: HashMap<String, u16>,
    sequence: u32,
}

/// A reading of both clocks: the wall clock names and ages segments, the
/// monotonic one (ms since the recorder started) times rotation and checks the
/// wall clock did not jump.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// Unix epoch ms: the batch's frame wall clock, so the recording and the
    /// frames it holds tell one time.
    pub wall_ms: u64,
    /// Monotonic ms since the recorder started.
    pub mono_ms: u64,
}

/// Name of the MCAP metadata record a sealed segment carries: its run, its
/// wall-clock span and its wall-to-sim clock table (see [`SegmentClock`]).
pub(crate) const SEGMENT_METADATA: &str = "probe.rewind";
/// Least wall time (ms) between two pairs of a segment's clock table.
pub(crate) const CLOCK_SAMPLE_MS: u64 = 1_000;

/// What a segment file's name says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SegmentName {
    /// Order among segments; 0 for the older unnumbered ones.
    pub seq: u64,
    /// Wall-clock ms the segment was opened, which retention ages it by.
    pub opened_ms: u64,
    /// The run and the frame wall-clock span, written when the segment was
    /// sealed; `None` for an older name or a crash leftover.
    pub sealed: Option<SealedSpan>,
}

/// The run and wall-clock span a sealed segment's name carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SealedSpan {
    /// The run: the number of the first segment it opened.
    pub run_id: u64,
    /// Frame wall-clock ms of its first entry.
    pub wall_from_ms: u64,
    /// Frame wall-clock ms of its last entry.
    pub wall_to_ms: u64,
}

/// A segment file's name: `rewind-<seq>-<opened>-r<run>-<wall from>-<wall
/// to>.mcap` once sealed, `rewind-<seq>-<opened>.mcap` before this recorder
/// named runs or for a crash leftover, or the older `rewind-<opened>.mcap`,
/// read as sequence 0 (every such file predates the numbered ones).
#[must_use]
pub(crate) fn parse_segment_name(name: &str, suffix: &str) -> Option<SegmentName> {
    let stem = name.strip_prefix(SEGMENT_PREFIX)?.strip_suffix(suffix)?;
    let parts: Vec<&str> = stem.split('-').collect();
    let number = |s: &str| s.parse::<u64>().ok();
    match parts.as_slice() {
        [opened] => Some(SegmentName {
            seq: 0,
            opened_ms: number(opened)?,
            sealed: None,
        }),
        [seq, opened] => Some(SegmentName {
            seq: number(seq)?,
            opened_ms: number(opened)?,
            sealed: None,
        }),
        [seq, opened, run, from, to] => Some(SegmentName {
            seq: number(seq)?,
            opened_ms: number(opened)?,
            sealed: Some(SealedSpan {
                run_id: number(run.strip_prefix('r')?)?,
                wall_from_ms: number(from)?,
                wall_to_ms: number(to)?,
            }),
        }),
        _ => None,
    }
}

/// A segment's wall-to-sim clock table: `(sim ms, frame wall ms)` pairs, at
/// least [`CLOCK_SAMPLE_MS`] of wall time apart, the last entry's pair last.
///
/// The sim clock advances by fixed ticks, so under load or while paused it
/// drifts from the wall clock: a wall time is turned into the sim time a
/// window reads by this table, not by a straight line across the segment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SegmentClock(pub Vec<(u64, u64)>);

impl SegmentClock {
    /// Notes the pair of an appended batch. The last pair always stands for
    /// the latest batch; it is kept, and a new last pair begun, once it lies
    /// [`CLOCK_SAMPLE_MS`] past the pair before it.
    pub(crate) fn note(&mut self, sim_ms: u64, wall_ms: u64) {
        let n = self.0.len();
        if n >= 2 && self.0[n - 1].1 < self.0[n - 2].1.saturating_add(CLOCK_SAMPLE_MS) {
            self.0[n - 1] = (sim_ms, wall_ms);
        } else {
            self.0.push((sim_ms, wall_ms));
        }
    }

    /// The table as the metadata record holds it: `sim:wall` pairs joined by
    /// `;`.
    #[must_use]
    pub(crate) fn encode(&self) -> String {
        self.0
            .iter()
            .map(|(sim, wall)| format!("{sim}:{wall}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Reads [`Self::encode`]'s text; `None` when any pair does not parse.
    #[must_use]
    pub(crate) fn decode(text: &str) -> Option<Self> {
        if text.is_empty() {
            return Some(Self::default());
        }
        text.split(';')
            .map(|pair| {
                let (sim, wall) = pair.split_once(':')?;
                Some((sim.parse().ok()?, wall.parse().ok()?))
            })
            .collect::<Option<Vec<_>>>()
            .map(Self)
    }

    /// The sim time at `wall_ms`: interpolated between the pairs around it,
    /// held at the nearest end outside them. `None` for an empty table.
    #[must_use]
    pub(crate) fn sim_at(&self, wall_ms: u64) -> Option<u64> {
        let first = *self.0.first()?;
        let i = self.0.partition_point(|&(_, wall)| wall <= wall_ms);
        if i == 0 {
            return Some(first.0);
        }
        let (sim0, wall0) = self.0[i - 1];
        let Some(&(sim1, wall1)) = self.0.get(i) else {
            return Some(sim0);
        };
        let span = wall1.saturating_sub(wall0).max(1);
        let into = wall_ms.saturating_sub(wall0).min(span);
        let sim = u128::from(sim1.saturating_sub(sim0)) * u128::from(into) / u128::from(span);
        Some(sim0.saturating_add(u64::try_from(sim).unwrap_or(u64::MAX)))
    }
}

/// Synchronous segment writer — rotation, retention, and crash recovery.
///
/// Time is always passed in (never read here) so rotation and retention are
/// unit-testable without waiting. Files are ordered by a sequence number that
/// carries on across restarts, never by the wall clock, which may step back.
pub struct SegmentRecorder {
    cfg: RecorderConfig,
    open: Option<OpenSegment>,
    next_seq: u64,
    /// This run's name: the number of the first segment it opens.
    run_id: u64,
    /// The first reading, which retention measures the wall clock against.
    anchor: Option<Now>,
}

impl SegmentRecorder {
    /// Create the segment directory and adopt any crash leftovers.
    ///
    /// # Errors
    /// When the directory cannot be created — the caller decides whether a
    /// fleet without recording may start (it may; the banner says so).
    pub fn new(cfg: RecorderConfig) -> Result<Self, RecorderError> {
        fs::create_dir_all(&cfg.dir)?;
        Self::adopt_orphans(&cfg.dir);
        let next_seq = Self::last_seq(&cfg.dir).map_or(1, |seq| seq + 1);
        Ok(Self {
            cfg,
            open: None,
            next_seq,
            run_id: next_seq,
            anchor: None,
        })
    }

    /// The highest sequence number among the segments already in `dir`.
    fn last_seq(dir: &Path) -> Option<u64> {
        fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name();
                parse_segment_name(name.to_str()?, CLOSED_SUFFIX)
            })
            .map(|name| name.seq)
            .max()
    }

    /// A `.mcap.part` left by a crash still holds every fully-written chunk
    /// (MCAP is append-only) — readable linearly, just not seekable (no
    /// summary). Adopt it as closed rather than deleting the minutes before
    /// the crash; the replay side falls back to a linear scan when the
    /// summary is absent.
    fn adopt_orphans(dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !(name.starts_with(SEGMENT_PREFIX) && name.ends_with(OPEN_SUFFIX)) {
                continue;
            }
            let adopted = format!("{}{CLOSED_SUFFIX}", &name[..name.len() - OPEN_SUFFIX.len()]);
            match fs::rename(entry.path(), dir.join(&adopted)) {
                Ok(()) => tracing::info!("rewind: adopted crash leftover {name} as {adopted}"),
                Err(e) => tracing::warn!("rewind: could not adopt {name}: {e}"),
            }
        }
    }

    /// Append one tick's batch, rotating first when the open segment's
    /// monotonic age has reached the configured period.
    ///
    /// # Errors
    /// On filesystem or encoding failure; the open segment should be
    /// considered lost after an error.
    pub fn append(&mut self, batch: &[StreamEvent], now: Now) -> Result<(), RecorderError> {
        let anchor = *self.anchor.get_or_insert(now);
        let due = self
            .open
            .as_ref()
            .is_some_and(|o| now.mono_ms.saturating_sub(o.opened_mono_ms) >= self.cfg.segment_ms);
        if due {
            self.close_segment()?;
            self.sweep_retention(trusted_wall_ms(anchor, now, "rewind"));
        }
        if batch.is_empty() {
            return Ok(());
        }
        if self.open.is_none() {
            self.open_segment(now)?;
        }
        let wall_now_ms = now.wall_ms;
        let Some(seg) = self.open.as_mut() else {
            return Ok(());
        };
        for entry in batch {
            let channel_id = if let Some(&id) = seg.channels.get(entry.kind.as_str()) {
                id
            } else {
                let id = seg
                    .writer
                    .add_channel(0, &entry.kind, "json", &BTreeMap::new())?;
                seg.channels.insert(entry.kind.clone(), id);
                id
            };
            let header = mcap::records::MessageHeader {
                channel_id,
                sequence: seg.sequence,
                // The stream ordering key, in MCAP's nanoseconds; the replay side
                // seeks by it through the chunk index's message time range.
                log_time: entry.sim_time_ms.saturating_mul(1_000_000),
                publish_time: wall_now_ms.saturating_mul(1_000_000),
            };
            seg.sequence = seg.sequence.wrapping_add(1);
            seg.writer
                .write_to_known_channel(&header, entry.payload.as_bytes())?;
        }
        seg.wall_span = Some(
            seg.wall_span
                .map_or((wall_now_ms, wall_now_ms), |(from, to)| {
                    (from, to.max(wall_now_ms))
                }),
        );
        if let Some(last) = batch.last() {
            seg.clock.note(last.sim_time_ms, wall_now_ms);
        }
        Ok(())
    }

    /// Seal the open segment: write its run, wall span and clock table (the
    /// [`SEGMENT_METADATA`] record), the summary (the chunk index that makes it
    /// seekable), flush, and rename `.part` → `.mcap` under a name that carries
    /// the run and the wall span. The rename is the "closed" declaration the
    /// replay side keys on.
    ///
    /// # Errors
    /// On encoding or filesystem failure.
    pub fn close_segment(&mut self) -> Result<(), RecorderError> {
        let Some(seg) = self.open.take() else {
            return Ok(());
        };
        let mut writer = seg.writer;
        let (wall_from, wall_to) = seg.wall_span.unwrap_or_default();
        writer.write_metadata(&mcap::records::Metadata {
            name: SEGMENT_METADATA.to_string(),
            metadata: BTreeMap::from([
                ("run_id".to_string(), self.run_id.to_string()),
                ("wall_from_ms".to_string(), wall_from.to_string()),
                ("wall_to_ms".to_string(), wall_to.to_string()),
                ("clock".to_string(), seg.clock.encode()),
            ]),
        })?;
        writer.finish()?;
        let mut inner = writer.into_inner();
        inner.flush()?;
        drop(inner);
        let final_path = self.cfg.dir.join(format!(
            "{}-r{:010}-{wall_from:013}-{wall_to:013}{CLOSED_SUFFIX}",
            seg.stem, self.run_id
        ));
        fs::rename(&seg.part_path, &final_path)?;
        Ok(())
    }

    fn open_segment(&mut self, now: Now) -> Result<(), RecorderError> {
        // Zero-padded: lexicographic file order = sequence order. The wall ms
        // is for people reading the directory.
        let stem = format!("{SEGMENT_PREFIX}{:010}-{:013}", self.next_seq, now.wall_ms);
        self.next_seq += 1;
        let part_path = self.cfg.dir.join(format!("{stem}{OPEN_SUFFIX}"));
        let writer = mcap::WriteOptions::new()
            .compression(Some(mcap::Compression::Zstd))
            .create(BufWriter::new(File::create(&part_path)?))?;
        self.open = Some(OpenSegment {
            writer,
            part_path,
            stem,
            opened_mono_ms: now.mono_ms,
            wall_span: None,
            clock: SegmentClock::default(),
            channels: HashMap::new(),
            sequence: 0,
        });
        Ok(())
    }

    /// Delete closed segments older than the retention period. Only files this
    /// recorder plausibly named ([`parse_segment_name`]) are candidates — an
    /// unparseable name is somebody else's file and is left alone.
    fn sweep_retention(&self, wall_now_ms: u64) {
        let Ok(entries) = fs::read_dir(&self.cfg.dir) else {
            return;
        };
        let mut deleted = 0usize;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(SegmentName { opened_ms, .. }) = parse_segment_name(name, CLOSED_SUFFIX)
            else {
                continue;
            };
            let retention_ms = self
                .cfg
                .retention_ms
                .load(std::sync::atomic::Ordering::Relaxed);
            if opened_ms.saturating_add(retention_ms) <= wall_now_ms {
                match fs::remove_file(entry.path()) {
                    Ok(()) => deleted += 1,
                    Err(e) => tracing::warn!("rewind: retention could not delete {name}: {e}"),
                }
            }
        }
        if deleted > 0 {
            tracing::info!("rewind: retention deleted {deleted} expired segment(s)");
        }
    }
}

/// One tick's batch and the wall clock its frame carries.
type Batch = (Vec<StreamEvent>, u64);

/// Handle the tick loop records through — a bounded, non-blocking send.
pub struct RecorderHandle {
    tx: tokio::sync::mpsc::Sender<Batch>,
    sealed: tokio::sync::oneshot::Receiver<()>,
    first_seq: u64,
}

impl RecorderHandle {
    /// The number this run's first segment takes: the recorder numbers on from
    /// the segments already in its directory, so those from it on are this
    /// run's.
    #[must_use]
    pub fn first_seq(&self) -> u64 {
        self.first_seq
    }

    /// Offer one tick's batch with its frame's wall clock (`wall_ms`); `false`
    /// means the recorder is backed up or gone and this tick will be missing
    /// from the recording.
    #[must_use]
    pub fn try_record(&self, batch: Vec<StreamEvent>, wall_ms: u64) -> bool {
        self.tx.try_send((batch, wall_ms)).is_ok()
    }

    /// Stop recording and wait until the open segment is sealed.
    pub async fn closed(self) {
        let Self { tx, sealed, .. } = self;
        drop(tx);
        let _ = sealed.await;
    }
}

/// Start the recorder thread. Fails only on setup (directory); a write
/// failure later stops recording (with an error log), never the fleet.
///
/// Dropping every [`RecorderHandle`] closes the channel and the thread seals
/// the open segment — a graceful shutdown keeps the last minutes seekable. A
/// killed process leaves a `.part` instead, adopted on the next start.
///
/// # Errors
/// When the segment directory cannot be created or the thread cannot spawn.
pub fn spawn(cfg: RecorderConfig) -> Result<RecorderHandle, RecorderError> {
    let mut recorder = SegmentRecorder::new(cfg)?;
    let first_seq = recorder.next_seq;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Batch>(RECORD_BUFFER);
    let (sealed_tx, sealed) = tokio::sync::oneshot::channel();
    let started = std::time::Instant::now();
    std::thread::Builder::new()
        .name("rewind-recorder".into())
        .spawn(move || {
            while let Some((batch, wall_ms)) = rx.blocking_recv() {
                let now = Now {
                    wall_ms,
                    mono_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                };
                if let Err(e) = recorder.append(&batch, now) {
                    tracing::error!("rewind recording stopped: {e}");
                    return;
                }
            }
            if let Err(e) = recorder.close_segment() {
                tracing::warn!("rewind: sealing final segment failed: {e}");
            }
            let _ = sealed_tx.send(());
        })?;
    Ok(RecorderHandle {
        tx,
        sealed,
        first_seq,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fresh, empty scratch dir. Cleaned at the *start*: a panicked run
    /// must not poison the next one, and teardown never runs on panic.
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("probe-rewind-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn cfg(dir: &Path, segment_ms: u64, retention_ms: u64) -> RecorderConfig {
        RecorderConfig {
            dir: dir.to_path_buf(),
            segment_ms,
            retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(retention_ms)),
        }
    }

    fn entry(sim_ms: u64, kind: &str, payload: &str) -> StreamEvent {
        StreamEvent::new(sim_ms, kind, payload)
    }

    /// Both clocks at `ms`: a machine whose wall clock does not jump.
    fn at(ms: u64) -> Now {
        Now {
            wall_ms: ms,
            mono_ms: ms,
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .expect("scratch dir")
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn rotation_seals_the_previous_segment() {
        let dir = scratch("rotate");
        let mut rec = SegmentRecorder::new(cfg(&dir, 1_000, u64::MAX)).expect("new");

        rec.append(&[entry(10, "Frame", "{\"a\":1}")], at(1_000))
            .expect("first");
        rec.append(&[entry(20, "Frame", "{\"a\":2}")], at(1_500))
            .expect("same segment");
        rec.append(&[entry(30, "Frame", "{\"a\":3}")], at(2_100))
            .expect("rotates");

        let names = names(&dir);
        assert_eq!(
            names,
            vec![
                "rewind-0000000001-0000000001000-r0000000001-0000000001000-0000000001500.mcap"
                    .to_string(),
                "rewind-0000000002-0000000002100.mcap.part".to_string(),
            ]
        );

        // The sealed file has a summary (chunk index): that is what "closed
        // = seekable" means, and the replay side depends on it.
        let bytes = fs::read(dir.join(&names[0])).expect("read sealed");
        let summary = mcap::Summary::read(&bytes)
            .expect("parse")
            .expect("summary present");
        assert!(!summary.chunk_indexes.is_empty());
        let stats = summary.stats.expect("statistics");
        assert_eq!(stats.message_count, 2);
    }

    #[test]
    fn sealed_segment_replays_kinds_payloads_and_times() {
        let dir = scratch("roundtrip");
        let mut rec = SegmentRecorder::new(cfg(&dir, u64::MAX, u64::MAX)).expect("new");

        rec.append(
            &[
                entry(100, "MissionStarted", "{\"mission\":\"m1\"}"),
                entry(100, "Frame", "{\"robots\":[]}"),
                entry(150, "Frame", "{\"robots\":[1]}"),
            ],
            at(5_000),
        )
        .expect("append");
        rec.close_segment().expect("seal");

        let bytes =
            fs::read(dir.join(
                "rewind-0000000001-0000000005000-r0000000001-0000000005000-0000000005000.mcap",
            ))
            .expect("read");
        let messages: Vec<_> = mcap::MessageStream::new(&bytes)
            .expect("stream")
            .collect::<Result<_, _>>()
            .expect("messages");

        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0].channel.topic, "MissionStarted");
        assert_eq!(messages[1].channel.topic, "Frame");
        assert_eq!(messages[1].data.as_ref(), b"{\"robots\":[]}");
        // Sim ms rides in MCAP nanoseconds: the replay side's seek axis.
        assert_eq!(messages[2].log_time, 150 * 1_000_000);
    }

    #[test]
    fn retention_deletes_only_expired_own_segments() {
        let dir = scratch("retention");
        let rec = SegmentRecorder::new(cfg(&dir, 1_000, 10_000)).expect("new");

        fs::write(dir.join("rewind-0000000001000.mcap"), b"old").expect("old");
        fs::write(dir.join("rewind-0000000002-0000000009000.mcap"), b"fresh").expect("fresh");
        // Not ours to delete: foreign name, unparseable stamp, open segment.
        fs::write(dir.join("notes.txt"), b"keep").expect("foreign");
        fs::write(dir.join("rewind-abc.mcap"), b"keep").expect("unparseable");
        fs::write(dir.join("rewind-0000000001000.mcap.part"), b"keep").expect("open");

        rec.sweep_retention(11_500);

        assert_eq!(
            names(&dir),
            vec![
                "notes.txt".to_string(),
                "rewind-0000000001000.mcap.part".to_string(),
                "rewind-0000000002-0000000009000.mcap".to_string(),
                "rewind-abc.mcap".to_string(),
            ]
        );
    }

    /// The wall clock stepping back (a daylight-saving change handled wrong, a
    /// clock set by hand) neither stops rotation nor puts the new segment
    /// before the old one.
    #[test]
    fn a_wall_clock_stepped_back_still_rotates_and_orders() {
        let dir = scratch("stepback");
        let mut rec = SegmentRecorder::new(cfg(&dir, 1_000, u64::MAX)).expect("new");
        rec.append(&[entry(10, "Frame", "{}")], at(10_000_000))
            .expect("first");
        let back = Now {
            wall_ms: 10_000_000 - 3_600_000,
            mono_ms: 10_000_000 + 1_500,
        };
        rec.append(&[entry(20, "Frame", "{}")], back)
            .expect("rotates on monotonic time");
        rec.close_segment().expect("seal");
        assert_eq!(
            names(&dir),
            vec![
                "rewind-0000000001-0000010000000-r0000000001-0000010000000-0000010000000.mcap"
                    .to_string(),
                "rewind-0000000002-0000006400000-r0000000001-0000006400000-0000006400000.mcap"
                    .to_string(),
            ],
            "sequence order, although the second wall stamp is an hour earlier"
        );
    }

    /// The wall clock stepping a day forward does not age every segment at once.
    #[test]
    fn a_wall_clock_stepped_forward_does_not_delete_the_recording() {
        let dir = scratch("stepforward");
        let mut rec = SegmentRecorder::new(cfg(&dir, 1_000, 3_600_000)).expect("new");
        rec.append(&[entry(10, "Frame", "{}")], at(100_000_000))
            .expect("first");
        rec.append(&[entry(20, "Frame", "{}")], at(100_001_500))
            .expect("second");
        let ahead = Now {
            wall_ms: 100_003_000 + 86_400_000,
            mono_ms: 100_003_000,
        };
        rec.append(&[entry(30, "Frame", "{}")], ahead)
            .expect("rotates and sweeps");
        assert_eq!(
            names(&dir)
                .iter()
                .filter(|n| n.ends_with(CLOSED_SUFFIX))
                .count(),
            2,
            "both closed segments kept"
        );
    }

    /// Numbering carries on after a restart, past older unnumbered files.
    #[test]
    fn numbering_carries_on_across_a_restart() {
        let dir = scratch("renumber");
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("rewind-0000000001000.mcap"), b"legacy").expect("legacy");
        fs::write(dir.join("rewind-0000000007-0000000002000.mcap"), b"seven").expect("seven");
        let mut rec = SegmentRecorder::new(cfg(&dir, 1_000, u64::MAX)).expect("new");
        rec.append(&[entry(10, "Frame", "{}")], at(500))
            .expect("append");
        assert!(names(&dir).contains(&"rewind-0000000008-0000000000500.mcap.part".to_string()));
        assert_eq!(
            parse_segment_name("rewind-0000000001000.mcap", CLOSED_SUFFIX),
            Some(SegmentName {
                seq: 0,
                opened_ms: 1_000,
                sealed: None,
            })
        );
    }

    #[test]
    fn crash_leftover_part_is_adopted_on_start() {
        let dir = scratch("adopt");
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("rewind-0000000000123.mcap.part"), b"partial").expect("leftover");

        let _rec = SegmentRecorder::new(cfg(&dir, 1_000, u64::MAX)).expect("new");

        assert_eq!(names(&dir), vec!["rewind-0000000000123.mcap".to_string()]);
    }

    /// A sealed segment names its run and the frame wall span of its entries,
    /// and carries the wall-to-sim table: one pair a second at most, the last
    /// batch's pair last, though the sim clock fell behind the wall clock.
    #[test]
    fn a_sealed_segment_carries_its_run_wall_span_and_clock_table() {
        let dir = scratch("clock");
        let mut rec = SegmentRecorder::new(cfg(&dir, u64::MAX, u64::MAX)).expect("new");
        for (sim, wall) in [(0, 10_000), (200, 10_200), (400, 11_100), (500, 12_500)] {
            rec.append(&[entry(sim, "Frame", "{}")], at(wall))
                .expect("append");
        }
        rec.close_segment().expect("seal");

        let name = &names(&dir)[0];
        let parsed = parse_segment_name(name, CLOSED_SUFFIX).expect("parses");
        assert_eq!(parsed.seq, 1);
        assert_eq!(
            parsed.sealed,
            Some(SealedSpan {
                run_id: 1,
                wall_from_ms: 10_000,
                wall_to_ms: 12_500,
            })
        );
        let bytes = fs::read(dir.join(name)).expect("read");
        let summary = mcap::Summary::read(&bytes)
            .expect("parse")
            .expect("summary");
        let index = summary
            .metadata_indexes
            .iter()
            .find(|m| m.name == SEGMENT_METADATA)
            .expect("metadata index");
        let record = mcap::read::metadata(&bytes, index).expect("metadata");
        let clock = SegmentClock::decode(&record.metadata["clock"]).expect("clock");
        assert_eq!(clock.0, vec![(0, 10_000), (400, 11_100), (500, 12_500)]);
        assert_eq!(clock.sim_at(10_550), Some(200));
        assert_eq!(clock.sim_at(9_000), Some(0), "held at the first pair");
        assert_eq!(clock.sim_at(20_000), Some(500), "held at the last pair");
    }

    /// A recorder started again opens a new run, named by its first segment.
    #[test]
    fn a_restarted_recorder_names_a_new_run() {
        let dir = scratch("runs");
        let mut first = SegmentRecorder::new(cfg(&dir, u64::MAX, u64::MAX)).expect("first");
        first
            .append(&[entry(0, "Frame", "{}")], at(1_000))
            .expect("append");
        first.close_segment().expect("seal");
        let mut second = SegmentRecorder::new(cfg(&dir, u64::MAX, u64::MAX)).expect("second");
        second
            .append(&[entry(0, "Frame", "{}")], at(9_000))
            .expect("append");
        second.close_segment().expect("seal");
        let runs: Vec<u64> = names(&dir)
            .iter()
            .filter_map(|n| parse_segment_name(n, CLOSED_SUFFIX)?.sealed)
            .map(|s| s.run_id)
            .collect();
        assert_eq!(runs, vec![1, 2]);
    }
}
