//! Property test of the pair's votes: the active fleet A and the standby B on
//! three links (A to the witness, A to B, B to the witness) that drop and come
//! back at random, with a standby whose claim takes a random while to reach the
//! witness. However they fall, B never holds the lease while A still believes it
//! does.
//!
//! B's votes are the real [`PairVotes`] and A's verdict the real [`vote`]; A
//! keeps its lease as the keeper does (a renewal confirmed at `s` lasts until
//! `s + ttl - margin`) and the witness is modelled by its rule: it renews its
//! holder and hands the lease to another run only once the holder has not
//! renewed for a lease length, and to the other host only from a standby the
//! holder last reported synchronous that has heard the holder since it started.
//! B's database falls behind for a while, B may start again and A may die, so
//! the test also asks that B never takes the lease on a database that can be
//! missing commits: one A stopped waiting for, which A does only after a renewal
//! that said so was voted for, as its replication guard does.
//! Time moves in 100 ms steps on one clock, so the test is about the order of
//! events, not about clocks that drift apart.

use std::time::Duration;

use probe_proto::fleetsignal as pb;
use proptest::prelude::*;
use tokio::time::Instant;
use uuid::Uuid;

use super::{PairVotes, Standing, vote};
use crate::lease::LeaseTerms;

const STEP_MS: u64 = 100;
const HORIZON_MS: u64 = 60_000;
const TTL: Duration = Duration::from_secs(10);

/// One link: whether it is up at the start, and when it flips, ms.
#[derive(Debug, Clone)]
struct Link {
    up: bool,
    flips: Vec<u64>,
}

impl Link {
    fn up_at(&self, t: u64) -> bool {
        let flipped = self.flips.iter().filter(|&&f| f <= t).count();
        self.up ^ (flipped % 2 == 1)
    }
}

#[derive(Debug, Clone)]
struct Case {
    a_witness: Link,
    a_b: Link,
    b_witness: Link,
    /// When the standby's loop first runs, ms past the start.
    b_offset: u64,
    /// How long each claim takes to reach the witness, ms, used in turn.
    claim_delays: Vec<u64>,
    /// When B's database is behind: `up` here reads "behind".
    b_behind: Link,
    /// When B's process starts again, forgetting what it heard.
    b_restart: Option<u64>,
    /// When A dies.
    a_dies: Option<u64>,
}

/// When A stops believing it holds the lease, and when B starts to, ms.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    a_until: u64,
    b_from: Option<u64>,
    /// B's database was behind when B took the lease.
    b_took_behind: bool,
}

#[allow(
    clippy::too_many_lines,
    reason = "one step of the three parties in order; split, the order of a step would hide across calls"
)]
fn simulate(case: &Case) -> Outcome {
    let terms = LeaseTerms::for_ttl(TTL);
    let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    let (ttl, renew, held_for) = (
        ms(terms.ttl),
        ms(terms.renew_every),
        ms(terms.ttl.saturating_sub(terms.margin)),
    );
    let t0 = Instant::now();
    let at = |t: u64| t0 + Duration::from_millis(t);
    let pair = Uuid::new_v4();
    let mut votes = PairVotes::new_at(pair, "host-b".to_owned(), at(0));
    let a_epoch = Uuid::new_v4().to_string();
    let beat = |behind: bool| pb::BeatRequest {
        envelope: None,
        pair_id: pair.to_string(),
        fleet_epoch: a_epoch.clone(),
        host: "host-a".to_owned(),
        generation: 1,
        standby_db: if behind {
            pb::StandbyDb::Behind
        } else {
            pb::StandbyDb::Synchronous
        }
        .into(),
        ttl_ms: u32::try_from(ttl).unwrap_or(u32::MAX),
    };

    // The witness: who holds the lease, when it last heard the holder, and
    // whether the holder last reported B's database synchronous.
    let mut b_holds = false;
    let mut a_last_seen = 0;
    let mut reported_synchronous = !case.b_behind.up_at(0);
    let mut b_took_behind = false;
    // A no longer waits for B's database to confirm commits.
    let mut a_dropped_sync = false;
    // A took the lease at 0.
    let mut a_valid_until = held_for;
    let mut a_stopped: Option<u64> = None;
    let mut b_from = None;
    let mut b_next = case.b_offset;
    let mut claim: Option<(u64, u64, bool)> = None; // (asked, arrives, unheard)
    let mut delays = case.claim_delays.iter().copied().cycle();

    let mut t = 0;
    while t <= HORIZON_MS && b_from.is_none() {
        if case.a_dies == Some(t) && a_stopped.is_none() {
            a_stopped = Some(t);
        }
        if case.b_restart == Some(t) {
            votes = PairVotes::new_at(pair, "host-b".to_owned(), at(t));
            claim = None;
            b_next = t;
        }
        // The witness answers a claim that arrives now.
        if let Some((asked, arrives, unheard)) = claim
            && arrives <= t
        {
            claim = None;
            let lapsed = t.saturating_sub(a_last_seen) >= ttl;
            if case.b_witness.up_at(t) && lapsed && reported_synchronous && !unheard {
                b_holds = true;
                b_from = Some(t);
                b_took_behind = a_dropped_sync;
                votes.set_active();
            }
            b_next = b_next.max(asked + renew).max(t);
        }
        // A renews every period while it believes it holds the lease.
        let a_runs = a_stopped.is_none() && t < a_valid_until;
        if a_runs && t % renew == 0 {
            let witness = if !case.a_witness.up_at(t) {
                Err("unreachable".to_owned())
            } else if b_holds {
                Ok(false)
            } else {
                a_last_seen = t;
                reported_synchronous = !case.b_behind.up_at(t);
                Ok(true)
            };
            let peer = if case.a_b.up_at(t) {
                let answer = votes.answer(&beat(case.b_behind.up_at(t)), at(t));
                if answer.granted {
                    Ok(true)
                } else if answer.reason == "active" {
                    Ok(false)
                } else {
                    Err(answer.reason)
                }
            } else {
                Err("unreachable".to_owned())
            };
            match vote(witness, Some(peer)) {
                Ok(true) => {
                    a_valid_until = t + held_for;
                    a_dropped_sync = case.b_behind.up_at(t);
                }
                Ok(false) => a_stopped = Some(t),
                Err(_) => {}
            }
        }
        // B judges the silence and claims, one claim at a time.
        if claim.is_none() && t >= b_next {
            if votes.begin_claim(at(t), terms.ttl) == Standing::Quiet {
                claim = Some((t, t + delays.next().unwrap_or(0), votes.unheard()));
            } else {
                b_next = t + renew;
            }
        }
        t += STEP_MS;
    }
    Outcome {
        a_until: a_stopped.unwrap_or(a_valid_until).min(a_valid_until),
        b_from,
        b_took_behind,
    }
}

fn link() -> impl Strategy<Value = Link> {
    (
        prop::bool::weighted(0.8),
        prop::collection::vec((0..HORIZON_MS / STEP_MS).prop_map(|s| s * STEP_MS), 0..6),
    )
        .prop_map(|(up, mut flips)| {
            flips.sort_unstable();
            Link { up, flips }
        })
}

fn case() -> impl Strategy<Value = Case> {
    let renew = 2_000 / STEP_MS;
    (
        link(),
        link(),
        link(),
        (0..renew).prop_map(|s| s * STEP_MS),
        prop::collection::vec((0u64..60).prop_map(|s| s * STEP_MS), 1..8),
        link().prop_map(|l| Link { up: !l.up, ..l }),
        prop::option::weighted(0.5, (0..HORIZON_MS / STEP_MS).prop_map(|s| s * STEP_MS)),
        prop::option::weighted(0.5, (0..HORIZON_MS / STEP_MS).prop_map(|s| s * STEP_MS)),
    )
        .prop_map(
            |(a_witness, a_b, b_witness, b_offset, claim_delays, b_behind, b_restart, a_dies)| {
                Case {
                    a_witness,
                    a_b,
                    b_witness,
                    b_offset,
                    claim_delays,
                    b_behind,
                    b_restart,
                    a_dies,
                }
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// The standby takes the lease only once the active fleet has stopped
    /// believing it holds it.
    #[test]
    fn the_two_fleets_never_both_hold_the_lease(case in case()) {
        let outcome = simulate(&case);
        if let Some(b_from) = outcome.b_from {
            prop_assert!(
                outcome.a_until <= b_from,
                "A held it until {} ms, B from {b_from} ms",
                outcome.a_until
            );
            prop_assert!(
                !outcome.b_took_behind,
                "B took the lease at {b_from} ms on a database A had stopped waiting for"
            );
        }
    }
}
