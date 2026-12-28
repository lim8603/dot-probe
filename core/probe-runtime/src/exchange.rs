//! Lock-free hand-over of the latest value between threads, for the real-time
//! paths.
//!
//! Both primitives carry a `Copy` value from one writer to its readers. The
//! writer never waits for a reader and a reader never waits for the writer:
//! each side does one atomic swap and one copy, with no lock, no allocation and
//! no retry loop, so a real-time thread on either side keeps its deadline
//! whatever the other side's priority. A reader always gets a whole value from
//! one `publish`, never a mix of two, and the newest one published before its
//! read.
//!
//! - [`latest`] — one writer, one reader: a triple buffer.
//! - [`broadcast`] — one writer, up to a fixed number of readers, each on its
//!   own triple buffer. The writer publishes to every slot, so its cost grows
//!   with the slot count chosen at start-up, not with anything at run time.
//!   Occasional non-real-time readers share one extra slot through
//!   [`BroadcastHandle::peek`], which may spin briefly on another peek but
//!   never on the writer.
//!
//! Queues (every value, in order) are not here: those come from `rtrb` or
//! `crossbeam`. See ADR-078.
//!
//! # How the triple buffer works
//!
//! Three slots. The writer owns one, the reader owns one, and the third is the
//! *back* slot, whose index lives in one atomic byte together with a *fresh*
//! bit. `publish` writes the writer's slot, then swaps it in as the back slot
//! with the fresh bit set, taking the old back slot as its next one. `read`,
//! when the fresh bit is set, swaps its own slot in as the back slot and takes
//! the fresh one. No slot is ever touched by both sides at once.

#![allow(
    unsafe_code,
    reason = "slot access is unsynchronised by design; ownership of each slot is handed over through the atomic index"
)]

use sync::{Arc, AtomicBool, AtomicU8, Ordering, UnsafeCell, spin_loop};

#[cfg(loom)]
mod sync {
    pub(super) use loom::cell::UnsafeCell;
    pub(super) use loom::hint::spin_loop;
    pub(super) use loom::sync::Arc;
    pub(super) use loom::sync::atomic::{AtomicBool, AtomicU8, Ordering};
}

#[cfg(not(loom))]
mod sync {
    pub(super) use std::hint::spin_loop;
    pub(super) use std::sync::Arc;
    pub(super) use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

    /// `std`'s `UnsafeCell` behind the closure API `loom` requires, so the same
    /// code runs under both.
    pub(super) struct UnsafeCell<T>(std::cell::UnsafeCell<T>);

    impl<T> UnsafeCell<T> {
        pub(super) fn new(value: T) -> Self {
            Self(std::cell::UnsafeCell::new(value))
        }

        pub(super) fn with<R>(&self, f: impl FnOnce(*const T) -> R) -> R {
            f(self.0.get())
        }

        pub(super) fn with_mut<R>(&self, f: impl FnOnce(*mut T) -> R) -> R {
            f(self.0.get())
        }
    }
}

const INDEX: u8 = 0b011;
const FRESH: u8 = 0b100;

/// Three slots and the back-slot byte.
struct Triple<T> {
    slots: [UnsafeCell<T>; 3],
    back: AtomicU8,
}

// SAFETY: a slot is only ever accessed by the one side that owns its index,
// and ownership moves between sides only through the `AcqRel` swap on `back`,
// which orders the slot's write before the other side's read.
unsafe impl<T: Send> Sync for Triple<T> {}

impl<T: Copy> Triple<T> {
    /// Writer owns slot 0, the back slot is 1, the reader owns slot 2.
    fn new(initial: T) -> Self {
        Self {
            slots: [
                UnsafeCell::new(initial),
                UnsafeCell::new(initial),
                UnsafeCell::new(initial),
            ],
            back: AtomicU8::new(1),
        }
    }

    /// Writes into the writer's slot `write` and hands it over; returns the
    /// writer's next slot.
    fn publish(&self, write: u8, value: T) -> u8 {
        // SAFETY: the writer owns `write` until the swap below.
        self.slots[usize::from(write)].with_mut(|slot| unsafe { slot.write(value) });
        self.back.swap(write | FRESH, Ordering::AcqRel) & INDEX
    }

    /// Takes the fresh slot if there is one; returns the reader's slot and
    /// the value in it.
    fn read(&self, mut read: u8) -> (u8, T) {
        if self.back.load(Ordering::Relaxed) & FRESH != 0 {
            read = self.back.swap(read, Ordering::AcqRel) & INDEX;
        }
        // SAFETY: the reader owns `read`; the `Acquire` half of the swap that
        // handed it over orders the writer's write before this read.
        let value = self.slots[usize::from(read)].with(|slot| unsafe { *slot });
        (read, value)
    }

    fn has_fresh(&self) -> bool {
        self.back.load(Ordering::Relaxed) & FRESH != 0
    }
}

// ── latest: one writer, one reader ─────────────────────────────────────

/// The writing half of a [`latest`] pair.
pub struct LatestWriter<T> {
    triple: Arc<Triple<T>>,
    write: u8,
}

/// The reading half of a [`latest`] pair.
pub struct LatestReader<T> {
    triple: Arc<Triple<T>>,
    read: u8,
}

/// A one-writer, one-reader hand-over of the latest value, starting at
/// `initial`. Allocates once, here.
#[must_use]
pub fn latest<T: Copy + Send>(initial: T) -> (LatestWriter<T>, LatestReader<T>) {
    let triple = Arc::new(Triple::new(initial));
    (
        LatestWriter {
            triple: triple.clone(),
            write: 0,
        },
        LatestReader { triple, read: 2 },
    )
}

impl<T: Copy> LatestWriter<T> {
    /// Replaces the value readers will see. Wait-free.
    pub fn publish(&mut self, value: T) {
        self.write = self.triple.publish(self.write, value);
    }
}

impl<T: Copy> LatestReader<T> {
    /// The newest published value (or the initial one). Wait-free.
    pub fn read(&mut self) -> T {
        let (read, value) = self.triple.read(self.read);
        self.read = read;
        value
    }

    /// Whether a value newer than the last [`read`](Self::read) is waiting.
    #[must_use]
    pub fn has_fresh(&self) -> bool {
        self.triple.has_fresh()
    }
}

// ── broadcast: one writer, a fixed number of readers ────────────────────

/// One reader's triple buffer and whether a reader holds it.
struct Slot<T> {
    triple: Triple<T>,
    claimed: AtomicBool,
    /// The reader's slot index, kept here while no reader holds the slot.
    read: AtomicU8,
}

/// The reader slots, then one shared slot for [`BroadcastHandle::peek`].
struct Hub<T> {
    slots: Box<[Slot<T>]>,
}

impl<T> Hub<T> {
    fn reader_slots(&self) -> &[Slot<T>] {
        &self.slots[..self.slots.len() - 1]
    }

    fn peek_slot(&self) -> &Slot<T> {
        &self.slots[self.slots.len() - 1]
    }
}

/// The writing half of a [`broadcast`].
pub struct BroadcastWriter<T> {
    hub: Arc<Hub<T>>,
    /// The writer's slot index in each reader slot.
    write: Box<[u8]>,
}

/// A way to reach a [`broadcast`] without holding a slot: take a reader slot
/// with [`subscribe`](Self::subscribe), or read once with
/// [`peek`](Self::peek).
pub struct BroadcastHandle<T> {
    hub: Arc<Hub<T>>,
}

impl<T> Clone for BroadcastHandle<T> {
    fn clone(&self) -> Self {
        Self {
            hub: self.hub.clone(),
        }
    }
}

/// One reader of a [`broadcast`]. Dropping it frees its slot for another.
pub struct Subscriber<T> {
    hub: Arc<Hub<T>>,
    slot: usize,
    read: u8,
}

/// A one-writer hand-over of the latest value to at most `readers` readers at
/// a time, starting at `initial`. Allocates once, here.
///
/// # Panics
/// Panics if `readers` is zero.
#[must_use]
pub fn broadcast<T: Copy + Send>(initial: T, readers: usize) -> BroadcastWriter<T> {
    assert!(readers > 0, "a broadcast needs at least one reader slot");
    let slots = (0..=readers)
        .map(|_| Slot {
            triple: Triple::new(initial),
            claimed: AtomicBool::new(false),
            read: AtomicU8::new(2),
        })
        .collect();
    BroadcastWriter {
        hub: Arc::new(Hub { slots }),
        write: vec![0; readers + 1].into_boxed_slice(),
    }
}

/// Claims a free reader slot of `hub`. Lock-free: one pass over the slots.
fn claim<T: Copy>(hub: &Arc<Hub<T>>) -> Option<Subscriber<T>> {
    hub.reader_slots()
        .iter()
        .enumerate()
        .find_map(|(index, slot)| {
            slot.claimed
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .ok()
                .map(|_| Subscriber {
                    hub: hub.clone(),
                    slot: index,
                    read: slot.read.load(Ordering::Relaxed),
                })
        })
}

impl<T: Copy> BroadcastWriter<T> {
    /// Replaces the value every reader will see. Wait-free; one swap per slot.
    pub fn publish(&mut self, value: T) {
        for (slot, write) in self.hub.slots.iter().zip(self.write.iter_mut()) {
            *write = slot.triple.publish(*write, value);
        }
    }

    /// A new reader, or `None` when every slot is taken.
    #[must_use]
    pub fn subscribe(&self) -> Option<Subscriber<T>> {
        claim(&self.hub)
    }

    /// A handle for readers that come and go.
    #[must_use]
    pub fn handle(&self) -> BroadcastHandle<T> {
        BroadcastHandle {
            hub: self.hub.clone(),
        }
    }
}

impl<T: Copy> BroadcastHandle<T> {
    /// A new reader, or `None` when every reader slot is taken.
    #[must_use]
    pub fn subscribe(&self) -> Option<Subscriber<T>> {
        claim(&self.hub)
    }

    /// Reads the newest value once through the shared peek slot.
    ///
    /// For non-real-time readers: it spins while another peek holds the slot
    /// (a copy's length), never on the writer.
    #[must_use]
    pub fn peek(&self) -> T {
        let slot = self.hub.peek_slot();
        while slot
            .claimed
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }
        let (read, value) = slot.triple.read(slot.read.load(Ordering::Relaxed));
        slot.read.store(read, Ordering::Relaxed);
        slot.claimed.store(false, Ordering::Release);
        value
    }
}

impl<T: Copy> Subscriber<T> {
    /// The newest published value (or the initial one). Wait-free.
    pub fn read(&mut self) -> T {
        let (read, value) = self.hub.slots[self.slot].triple.read(self.read);
        self.read = read;
        value
    }

    /// The newest value if one was published since the last read, so a large value is
    /// copied only when it changed. Wait-free.
    pub fn read_fresh(&mut self) -> Option<T> {
        self.hub.slots[self.slot]
            .triple
            .has_fresh()
            .then(|| self.read())
    }

    /// Another reader of the same writer, or `None` when every slot is taken.
    #[must_use]
    pub fn subscribe(&self) -> Option<Subscriber<T>> {
        claim(&self.hub)
    }
}

impl<T> Drop for Subscriber<T> {
    fn drop(&mut self) {
        let slot = &self.hub.slots[self.slot];
        slot.read.store(self.read, Ordering::Relaxed);
        // Release: the next claimer's `Acquire` sees the index stored above.
        slot.claimed.store(false, Ordering::Release);
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;

    #[test]
    fn a_reader_sees_the_initial_value_then_the_newest() {
        let (mut w, mut r) = latest(0_u32);
        assert_eq!(r.read(), 0);
        assert!(!r.has_fresh());
        w.publish(1);
        w.publish(2);
        assert!(r.has_fresh());
        assert_eq!(r.read(), 2, "unread values are overwritten");
        assert!(!r.has_fresh());
        assert_eq!(r.read(), 2, "reading again returns the same value");
    }

    #[test]
    fn broadcast_readers_each_see_the_newest_and_slots_are_reused() {
        let mut w = broadcast(0_u32, 2);
        let mut a = w.subscribe().expect("slot");
        let mut b = a.subscribe().expect("slot");
        assert!(w.subscribe().is_none(), "both slots are taken");

        w.publish(7);
        assert_eq!(a.read(), 7);
        assert_eq!(b.read(), 7);

        drop(b);
        w.publish(8);
        let mut c = w.subscribe().expect("the freed slot");
        assert_eq!(c.read(), 8, "a late reader starts at the newest value");
        assert_eq!(a.read(), 8);
        assert_eq!(w.handle().peek(), 8, "a peek does not need a reader slot");
    }

    /// A value whose two halves must always match: a torn read shows up as a
    /// mismatch.
    #[derive(Clone, Copy)]
    struct Pair(u64, u64);

    /// Real threads, many rounds: every read is whole and never goes back in
    /// time.
    #[test]
    fn reads_are_whole_and_monotonic_under_contention() {
        const ROUNDS: u64 = 200_000;
        let (mut w, mut r) = latest(Pair(0, 0));
        let writer = std::thread::spawn(move || {
            for i in 1..=ROUNDS {
                w.publish(Pair(i, i));
            }
        });
        let mut last = 0;
        loop {
            let Pair(a, b) = r.read();
            assert_eq!(a, b, "torn read");
            assert!(a >= last, "went back from {last} to {a}");
            last = a;
            if a == ROUNDS {
                break;
            }
        }
        writer.join().expect("writer");
    }

    #[test]
    fn broadcast_reads_are_whole_under_contention() {
        const ROUNDS: u64 = 100_000;
        let mut w = broadcast(Pair(0, 0), 3);
        let readers: Vec<_> = (0..3)
            .map(|_| {
                let mut s = w.subscribe().expect("slot");
                std::thread::spawn(move || {
                    let mut last = 0;
                    while last < ROUNDS {
                        let Pair(a, b) = s.read();
                        assert_eq!(a, b, "torn read");
                        assert!(a >= last, "went back");
                        last = a;
                    }
                })
            })
            .collect();
        for i in 1..=ROUNDS {
            w.publish(Pair(i, i));
        }
        for r in readers {
            r.join().expect("reader");
        }
    }
}

/// Exhaustive interleavings under `loom`:
/// `RUSTFLAGS="--cfg loom" cargo test -p probe-runtime --lib --release exchange`.
#[cfg(all(test, loom))]
mod loom_tests {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Pair(u8, u8);

    #[test]
    fn latest_is_whole_monotonic_and_ends_at_the_last_publish() {
        loom::model(|| {
            let (mut w, mut r) = latest(Pair(0, 0));
            let writer = loom::thread::spawn(move || {
                w.publish(Pair(1, 1));
                w.publish(Pair(2, 2));
            });
            let first = r.read();
            let second = r.read();
            assert_eq!(first.0, first.1);
            assert_eq!(second.0, second.1);
            assert!(second.0 >= first.0);
            writer.join().unwrap();
            assert_eq!(r.read(), Pair(2, 2));
        });
    }

    #[test]
    fn two_peeks_and_a_publish_never_tear() {
        loom::model(|| {
            let mut w = broadcast(Pair(0, 0), 1);
            let handle = w.handle();
            let other = handle.clone();
            let peeker = loom::thread::spawn(move || {
                let v = other.peek();
                assert_eq!(v.0, v.1);
            });
            w.publish(Pair(1, 1));
            let v = handle.peek();
            assert_eq!(v.0, v.1);
            peeker.join().unwrap();
            assert_eq!(handle.peek(), Pair(1, 1));
        });
    }

    #[test]
    fn broadcast_reclaims_a_slot_while_the_writer_publishes() {
        loom::model(|| {
            let mut w = broadcast(Pair(0, 0), 1);
            let first = w.subscribe().unwrap();
            let hub = first.subscribe();
            assert!(hub.is_none());
            let reader = loom::thread::spawn(move || {
                let mut first = first;
                let v = first.read();
                assert_eq!(v.0, v.1);
                drop(first);
            });
            w.publish(Pair(1, 1));
            reader.join().unwrap();
            let mut again = w.subscribe().unwrap();
            assert_eq!(again.read(), Pair(1, 1));
        });
    }
}
