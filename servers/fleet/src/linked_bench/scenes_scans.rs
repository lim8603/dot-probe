//! The scenes of a payload a robot reads as it takes it on: what its state says it read is
//! what the fleet judges by.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{
    HostEndReason, HostIdentityState, HostOrder, HostOrderState, HostOrderStep, HostStepKind,
};

use super::scenes::crossing;
use super::vda::{VdaRobot, VdaSpec};
use super::{Bench, Log, SOLUTION};
use crate::drive_settings::{Catalog, CatalogPayload};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);

/// The transport `T-1` of the payload `C-1`, whose robot reads what it takes on as `read`:
/// a virtual robot reads a load as the pick calls it, and that the order's extra data does.
async fn carries(read: &'static str) -> Bench {
    let log = Log::new();
    let robot = VdaRobot::new(&VdaSpec::new("VDA-01", (-20.0, 0.0)), &log);
    let mut bench = Bench::new(crossing(), vec![Arc::new(robot)], log);
    bench.start_fleet().await;
    let tracked = CatalogPayload {
        instance_tracking: true,
        label_rule: Some("barcode".to_owned()),
        ..CatalogPayload::default()
    };
    let catalog = Catalog::from([("tote".to_owned(), tracked)]);
    bench.fleet().set_payload_catalog(SOLUTION, catalog);
    let order = HostOrder::new("T-1", "M", "K", "tote")
        .with_steps(vec![
            HostOrderStep::new(HostStepKind::Pick, "M"),
            HostOrderStep::new(HostStepKind::Drop, "K"),
        ])
        .with_payload_id(Some("C-1".to_owned()))
        .with_extra_json(serde_json::json!({"loadId": read}));
    bench.submit(order);
    bench
}

/// What the upstream was told last of which payload it is.
fn identity(bench: &Bench) -> (Option<String>, Option<HostIdentityState>) {
    let told = bench.orders["T-1"].as_ref().expect("it was taken in");
    let identity = told.payload_identity.clone().expect("it names one");
    (identity.scanned, identity.state)
}

#[tokio::test(start_paused = true)]
async fn the_payload_its_order_names_is_carried_to_its_end() {
    let mut bench = carries("C-1").await;
    bench
        .until(PATIENCE, "it is done", |b| b.is_completed("T-1"))
        .await;
    let read = Some("C-1".to_owned());
    assert_eq!(identity(&bench), (read, Some(HostIdentityState::Match)));
}

/// Another payload waits aboard until the upstream says where it goes; put down there, the
/// order it was not for fails.
#[tokio::test(start_paused = true)]
async fn another_payload_than_its_order_names_waits_to_be_told_where_it_goes() {
    let mut bench = carries("C-9").await;
    bench.may_give_up = true;
    bench
        .until(PATIENCE, "it is held", |b| !b.held().is_empty())
        .await;
    assert_eq!(bench.held()[0].cause, "payload_mismatch");
    let read = Some("C-9".to_owned());
    assert_eq!(identity(&bench), (read, Some(HostIdentityState::Mismatch)));
    bench.send_elsewhere("T-1", "K").expect("it is taken");
    bench
        .until(PATIENCE, "it ended", |b| {
            b.state_of("T-1") == Some(HostOrderState::Failed)
        })
        .await;
    let told = bench.orders["T-1"].as_ref().expect("it was taken in");
    assert_eq!(told.end_reason, Some(HostEndReason::PayloadMismatch));
}
