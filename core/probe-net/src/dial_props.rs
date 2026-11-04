//! Property tests of the attempt loop against a model of the rule in the crate
//! documentation, on a paused clock: peers that refuse, stay silent or fail at
//! once until they come up at some moment, and a name lookup that takes its time.
//!
//! How a peer answers one attempt is the environment, shared by the fake
//! connector and the model. The rule itself (one-second slots, a refusal from
//! every address ends at once, the deadline counts from the call) is stated again
//! in the model, so the loop and the model can disagree.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use proptest::prelude::*;
use tokio::time::Instant;

use super::{ATTEMPT, DialError, dial_with};

/// What a peer does while it is not up yet.
#[derive(Debug, Clone, Copy)]
enum Before {
    /// The host answers that nothing listens.
    Refuse,
    /// Nothing answers: the attempt waits out its time.
    Silent,
    /// The attempt fails at once without a refusal (an unreachable network).
    Unreachable,
}

#[derive(Debug, Clone, Copy)]
struct Peer {
    before: Before,
    /// When it starts to take connections, from the call; never if `None`.
    up_at: Option<Duration>,
}

#[derive(Debug, Clone)]
struct Case {
    deadline: Duration,
    lookup: Duration,
    peers: Vec<Peer>,
}

/// How one attempt made `at` (from the call) and given `wait` ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// Connects this long after the attempt began.
    Connects(Duration),
    Refused,
    Unreachable,
    /// No answer within `wait`.
    Silent,
}

fn answer(peer: Peer, at: Duration, wait: Duration) -> Answer {
    match peer.up_at {
        Some(up) if up <= at => Answer::Connects(Duration::ZERO),
        // A silent host that comes up while the SYN waits takes it then; one that
        // refused or failed has already answered this attempt.
        Some(up) if matches!(peer.before, Before::Silent) && up < at + wait => {
            Answer::Connects(up.saturating_sub(at))
        }
        _ => match peer.before {
            Before::Refuse => Answer::Refused,
            Before::Silent => Answer::Silent,
            Before::Unreachable => Answer::Unreachable,
        },
    }
}

/// How a dial ends: its kind, how long after the call, and the attempts made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Connected,
    Refused,
    NoAnswer,
    Unresolved,
}

/// The outcome the rule gives `case`.
fn model(case: &Case) -> (Kind, Duration, u32) {
    let deadline = case.deadline;
    if case.lookup > deadline {
        return (Kind::Unresolved, deadline, 0);
    }
    let mut slot = case.lookup;
    let mut attempts = 0u32;
    loop {
        if slot >= deadline {
            return (Kind::NoAnswer, deadline, attempts);
        }
        let wait = deadline.saturating_sub(slot).min(ATTEMPT);
        attempts += u32::try_from(case.peers.len()).unwrap();
        let answers: Vec<Answer> = case.peers.iter().map(|&p| answer(p, slot, wait)).collect();
        let first = answers
            .iter()
            .filter_map(|a| match a {
                Answer::Connects(after) => Some(*after),
                _ => None,
            })
            .min();
        if let Some(after) = first {
            return (Kind::Connected, slot + after, attempts);
        }
        if answers.iter().all(|a| *a == Answer::Refused) {
            return (Kind::Refused, slot, attempts);
        }
        slot = (slot + ATTEMPT).min(deadline);
    }
}

fn address(i: usize) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 1000 + u16::try_from(i).unwrap()))
}

/// The outcome of the real loop on `case`, on a paused clock.
fn run(case: &Case) -> (Kind, Duration, u32, Result<SocketAddr, DialError>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    runtime.block_on(async {
        let origin = Instant::now();
        let peers = case.peers.clone();
        let addresses: Vec<SocketAddr> = (0..peers.len()).map(address).collect();
        let lookup_takes = case.lookup;
        let lookup = async move {
            tokio::time::sleep(lookup_takes).await;
            Ok(addresses.into_iter())
        };
        let connect = move |to: SocketAddr, wait: Duration| {
            let peer = peers[usize::from(to.port() - 1000)];
            let at = Instant::now() - origin;
            async move {
                match answer(peer, at, wait) {
                    Answer::Connects(after) => {
                        tokio::time::sleep(after).await;
                        Ok(to)
                    }
                    Answer::Refused => Err(io::ErrorKind::ConnectionRefused.into()),
                    Answer::Unreachable => Err(io::ErrorKind::NetworkUnreachable.into()),
                    Answer::Silent => {
                        tokio::time::sleep(wait).await;
                        Err(io::ErrorKind::TimedOut.into())
                    }
                }
            }
        };
        let outcome = dial_with("peer", case.deadline, lookup, connect).await;
        let took = Instant::now() - origin;
        let (kind, attempts) = match &outcome {
            Ok(_) => (Kind::Connected, None),
            Err(DialError::Refused { .. }) => (Kind::Refused, None),
            Err(DialError::NoAnswer { attempts, .. }) => (Kind::NoAnswer, Some(*attempts)),
            Err(DialError::Unresolved { .. }) => (Kind::Unresolved, None),
        };
        (kind, took, attempts.unwrap_or(u32::MAX), outcome)
    })
}

fn peer() -> impl Strategy<Value = Peer> {
    let before = prop_oneof![
        Just(Before::Refuse),
        Just(Before::Silent),
        Just(Before::Unreachable),
    ];
    let up_at = prop::option::weighted(0.5, (0u64..7_000).prop_map(Duration::from_millis));
    (before, up_at).prop_map(|(before, up_at)| Peer { before, up_at })
}

fn case() -> impl Strategy<Value = Case> {
    (
        (0u64..=5_000).prop_map(Duration::from_millis),
        prop_oneof![
            Just(Duration::ZERO),
            (0u64..6_000).prop_map(Duration::from_millis)
        ],
        prop::collection::vec(peer(), 1..4),
    )
        .prop_map(|(deadline, lookup, peers)| Case {
            deadline,
            lookup,
            peers,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// The loop ends as the rule says, when it says, after as many attempts, and
    /// never past the caller's deadline.
    #[test]
    fn the_attempt_loop_follows_the_rule(case in case()) {
        // A lookup that ends the moment the deadline does could go either way.
        prop_assume!(case.lookup != case.deadline);
        let (kind, took, attempts, outcome) = run(&case);
        let (want, at, want_attempts) = model(&case);
        prop_assert!(took <= case.deadline, "took {took:?} past {:?}", case.deadline);
        prop_assert_eq!(kind, want, "{:?}", outcome);
        prop_assert_eq!(took, at, "{:?}", outcome);
        if kind == Kind::NoAnswer {
            prop_assert_eq!(attempts, want_attempts, "{:?}", outcome);
        }
        if let Ok(to) = outcome {
            let p = case.peers[usize::from(to.port() - 1000)];
            prop_assert!(p.up_at.is_some_and(|up| up <= took), "{to} was not up");
        }
    }
}
