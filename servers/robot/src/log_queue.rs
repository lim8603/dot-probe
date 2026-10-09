//! Log output that never blocks the thread that logs.
//!
//! The safety, control and device threads log only on their rare paths, but a
//! write to stdout can block on a slow terminal or a full pipe, and a real-time
//! thread must not wait on I/O. Each line goes into a bounded queue instead, and
//! one ordinary thread writes the queue out. A full queue drops the line and counts
//! it; the writer reports the count with the next line it writes. See ADR-078.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use tracing_subscriber::fmt::MakeWriter;

/// Lines that may wait for the writer before new ones are dropped.
const CAPACITY: usize = 4096;

/// How long [`Flush`] waits, all told, to queue its request and for the writer
/// to empty the queue.
const FLUSH_WAIT: Duration = Duration::from_secs(2);

/// How often [`Flush`] tries again to queue its request while the queue is full.
const FLUSH_RETRY: Duration = Duration::from_millis(5);

enum Message {
    Line(Vec<u8>),
    /// Answered once every line queued before it is written.
    Flush(SyncSender<()>),
}

/// A [`MakeWriter`] whose writers hand each log line to the queue.
#[derive(Clone)]
pub struct QueuedStdout {
    tx: SyncSender<Message>,
    dropped: Arc<AtomicU64>,
}

/// Empties the queue when dropped, so a process about to exit loses no line.
pub struct Flush {
    tx: SyncSender<Message>,
}

/// Starts the writer thread.
///
/// # Errors
/// The operating system refused the thread.
pub fn start() -> std::io::Result<(QueuedStdout, Flush)> {
    let (tx, rx) = sync_channel(CAPACITY);
    let dropped = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&dropped);
    std::thread::Builder::new()
        .name("log-writer".into())
        .spawn(move || write_out(&rx, &counted))?;
    Ok((
        QueuedStdout {
            tx: tx.clone(),
            dropped,
        },
        Flush { tx },
    ))
}

fn write_out(rx: &Receiver<Message>, dropped: &AtomicU64) {
    let mut out = std::io::stdout().lock();
    for message in rx {
        match message {
            Message::Line(line) => {
                let lost = dropped.swap(0, Ordering::Relaxed);
                if lost > 0 {
                    let _ = writeln!(out, "({lost} log lines dropped: the queue was full)");
                }
                let _ = out.write_all(&line);
                let _ = out.flush();
            }
            Message::Flush(done) => {
                let _ = out.flush();
                let _ = done.send(());
            }
        }
    }
}

impl Drop for Flush {
    /// Waits at most [`FLUSH_WAIT`]: a writer stuck on stdout must not keep the
    /// process from ending, nor from saying why.
    fn drop(&mut self) {
        let deadline = Instant::now() + FLUSH_WAIT;
        let (done, wait) = sync_channel(1);
        let mut request = Message::Flush(done);
        loop {
            match self.tx.try_send(request) {
                Ok(()) => break,
                Err(TrySendError::Full(back)) if Instant::now() < deadline => {
                    request = back;
                    std::thread::sleep(FLUSH_RETRY);
                }
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => return,
            }
        }
        let _ = wait.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    }
}

/// One log line on its way to the queue: collected as it is written, queued
/// when dropped.
pub struct LineWriter<'a> {
    queue: &'a QueuedStdout,
    line: Vec<u8>,
}

impl Write for LineWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.line.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for LineWriter<'_> {
    fn drop(&mut self) {
        if self.line.is_empty() {
            return;
        }
        let line = std::mem::take(&mut self.line);
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) =
            self.queue.tx.try_send(Message::Line(line))
        {
            self.queue.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl<'a> MakeWriter<'a> for QueuedStdout {
    type Writer = LineWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        LineWriter {
            queue: self,
            line: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_drops_the_line_instead_of_waiting() {
        // No writer thread: nothing drains the queue.
        let (tx, _rx) = sync_channel(1);
        let queue = QueuedStdout {
            tx,
            dropped: Arc::new(AtomicU64::new(0)),
        };
        for _ in 0..3 {
            let mut w = queue.make_writer();
            w.write_all(b"line\n").unwrap();
        }
        assert_eq!(queue.dropped.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_flush_gives_up_on_a_full_queue_nobody_drains_within_its_wait() {
        let (tx, rx) = sync_channel(1);
        tx.send(Message::Line(b"full\n".to_vec())).unwrap();
        let flush = Flush { tx };
        let (done, ended) = sync_channel(1);
        let worker = std::thread::spawn(move || {
            drop(flush);
            done.send(()).unwrap();
        });
        let bounded = ended
            .recv_timeout(FLUSH_WAIT + Duration::from_millis(500))
            .is_ok();
        // Unblocks the worker should the flush still be waiting.
        drop(rx);
        worker.join().unwrap();
        assert!(bounded, "queueing and draining share the one wait");
    }

    #[test]
    fn a_flush_returns_once_the_writer_has_written_what_came_before() {
        let (queue, flush) = start().unwrap();
        let mut w = queue.make_writer();
        w.write_all(b"before the flush\n").unwrap();
        drop(w);
        let started = std::time::Instant::now();
        drop(flush);
        assert!(started.elapsed() < FLUSH_WAIT, "the writer answered");
    }
}
