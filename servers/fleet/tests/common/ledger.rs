//! What the ledger suites that boot a fleet over the test database share.

use std::time::Duration;

use probe_proto::common::MessageEnvelope;
use probe_proto::order::{OrderKind, SubmitOrderRequest};
use uuid::Uuid;

/// How long a suite waits for something the fleet does on its own.
pub const WAIT: Duration = Duration::from_secs(20);

/// An external id no other test, or earlier run of this one, used: `prefix` marks
/// the suite so it can sweep its own rows.
pub fn external_id(prefix: &str) -> String {
    format!("{prefix}{}", Uuid::new_v4().simple())
}

/// A transport order from `A` to `destination`, correlated by `external_id`.
pub fn transport(external_id: &str, destination: &str) -> SubmitOrderRequest {
    SubmitOrderRequest {
        envelope: Some(MessageEnvelope {
            correlation_id: external_id.to_owned(),
            ..Default::default()
        }),
        kind: OrderKind::Transport as i32,
        source_zone_id: "A".to_owned(),
        dest_zone_id: destination.to_owned(),
        payload_type: "tote".to_owned(),
        ..Default::default()
    }
}

/// Polls `done` until it holds, or fails after [`WAIT`].
pub async fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    tokio::time::timeout(WAIT, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}
