//! The slots through the database: what one run writes, the next reads back, and a fleet that
//! knows of no slots reads and overwrites the robot as a whole. Gated as the ledger suites.

use std::time::Duration;

use probe_host_interface::HostSystem;
use sqlx::PgPool;

use super::{Absent, Drop, Pick, Present, Site, Unknown, mark};
use crate::fleet_core::{LedgerOffer, PayloadMark, Uuid};
use crate::host_queue::QueuedHost;
use crate::ledger::{Actor, Ledger};
use crate::ledger_outbox::{self, OutboxHandle, PayloadRow};
use crate::persist::{FleetPersistSnapshot, SlotPayloadRow};
use crate::runtime::Unwritten;

const HOST: &str = "order-sim";
const WRITES: Duration = Duration::from_secs(20);

async fn ledger() -> Option<Ledger> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        let required = std::env::var("PROBE_REQUIRE_DB").is_ok();
        assert!(!required, "TEST_FLEET_DATABASE_URL is not set");
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    let name = url.split('?').next().unwrap_or_default();
    assert!(name.ends_with("_test"), "the test writes for real");
    Some(Ledger::connect(&url).await.expect("the test database"))
}

fn outbox(ledger: &Ledger) -> (ledger_outbox::LedgerHost, OutboxHandle) {
    ledger_outbox::spawn(ledger, QueuedHost::new(HOST, HostSystem::Simulator))
}

async fn write(outbox: &mut OutboxHandle, payload_marks: Vec<PayloadMark>) {
    let offer = LedgerOffer {
        payload_marks,
        ..LedgerOffer::default()
    };
    let unwritten = outbox.settle_stamped(offer, WRITES).await;
    assert_eq!(unwritten, Unwritten::default());
}

/// What a restart reads back of `robot`, and nothing of the others in the database.
async fn read_back(ledger: &Ledger, robot: Uuid) -> FleetPersistSnapshot {
    let (read, _) = crate::ledger_restore::load(ledger, HOST)
        .await
        .expect("read");
    let its = |robots: Vec<Uuid>| robots.into_iter().filter(|r| *r == robot).collect();
    let slots = read.slots.into_iter().filter(|row| row.robot_id == robot);
    FleetPersistSnapshot {
        laden: its(read.laden),
        confirmed_empty: its(read.confirmed_empty),
        slots: slots.collect(),
        ..FleetPersistSnapshot::default()
    }
}

async fn restarted(ledger: &Ledger, robot: Uuid) -> Site {
    let mut site = Site::of(robot);
    site.core.restore(read_back(ledger, robot).await);
    site.tick();
    site
}

/// Whether a fleet that knows of no slots takes `robot` for laden: its own statement.
async fn older_fleet_reads(pool: &PgPool, robot: Uuid) -> bool {
    let laden: Vec<Uuid> = sqlx::query_scalar(
        "SELECT robot_id FROM (SELECT DISTINCT ON (robot_id) robot_id, aboard \
                                 FROM ledger.robot_payload \
                                ORDER BY robot_id, id DESC) latest \
          WHERE aboard ORDER BY robot_id",
    )
    .fetch_all(pool)
    .await
    .expect("read");
    laden.contains(&robot)
}

async fn older_fleet_writes(pool: &PgPool, robot: Uuid, aboard: bool, actor: Option<&str>) {
    sqlx::query(
        "INSERT INTO ledger.robot_payload (robot_id, aboard, order_id, actor_sub, actor_role) \
         VALUES ($1, $2, $3, $4, $4)",
    )
    .bind(robot)
    .bind(aboard)
    .bind(actor.is_none().then(Uuid::new_v4))
    .bind(actor)
    .execute(pool)
    .await
    .expect("written");
}

/// A1 filled, then A2 filled and emptied: a restart has A1 full still, where the robot's last
/// change was a drop. A fleet that knows of no slots reads the robot laden throughout.
#[tokio::test]
async fn a_restart_reads_back_the_slot_that_is_full() {
    let Some(ledger) = ledger().await else { return };
    let (_host, mut outbox) = outbox(&ledger);
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.runs("TWO", vec![(Pick, "M")], "A2", None);
    site.runs("OFF", vec![(Drop, "B")], "A2", None);
    write(&mut outbox, site.core.take_payload_marks()).await;

    assert!(older_fleet_reads(ledger.pool(), site.robot).await);
    let mut again = restarted(&ledger, site.robot).await;
    assert_eq!(again.judged(), [Present, Unknown]);
    assert!(again.core.remembers_payload(site.robot));

    again.runs("LAST", vec![(Drop, "B")], "A1", None);
    write(&mut outbox, again.core.take_payload_marks()).await;
    assert!(!older_fleet_reads(ledger.pool(), site.robot).await);
    let last = restarted(&ledger, site.robot).await;
    assert!(!last.core.remembers_payload(site.robot));
}

/// A person's word on an empty robot is one on each of its slots, and outlives a restart.
#[tokio::test]
async fn a_person_says_every_slot_empty_and_a_restart_knows_it() {
    let Some(ledger) = ledger().await else { return };
    let (_host, mut outbox) = outbox(&ledger);
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    let marks = site.core.take_payload_marks();
    let slots = site.core.settle_payload(site.robot, false).expect("idle");
    for mark in marks {
        outbox.payload(mark.into());
    }
    outbox.payload(PayloadRow {
        robot_id: site.robot,
        aboard: false,
        slots,
        order_id: None,
        actor: Some(Actor {
            sub: "person-1".to_owned(),
            role: "Operator".to_owned(),
        }),
        of_slots: false,
        done: None,
    });
    write(&mut outbox, Vec::new()).await;
    let again = restarted(&ledger, site.robot).await;
    assert_eq!(again.judged(), [Absent, Absent]);
    assert!(!older_fleet_reads(ledger.pool(), site.robot).await);
}

/// What an older fleet wrote of the robot since leaves every slot unknown, and stays so for a
/// slot no row has spoken of since, however many of the others are written after it.
#[tokio::test]
async fn an_older_fleets_word_on_the_robot_leaves_its_slots_unknown() {
    let Some(ledger) = ledger().await else { return };
    let (_host, mut outbox) = outbox(&ledger);
    for (aboard, actor) in [(true, None), (false, None), (false, Some("person-1"))] {
        let mut site = Site::new();
        site.runs("ONE", vec![(Pick, "M")], "A1", None);
        write(&mut outbox, site.core.take_payload_marks()).await;
        older_fleet_writes(ledger.pool(), site.robot, aboard, actor).await;

        let mut again = restarted(&ledger, site.robot).await;
        assert_eq!(again.judged(), [Unknown, Unknown], "{aboard} {actor:?}");
        assert_eq!(again.core.remembers_payload(site.robot), aboard);

        again.runs("TWO", vec![(Pick, "M")], "A2", None);
        write(&mut outbox, again.core.take_payload_marks()).await;
        let last = restarted(&ledger, site.robot).await;
        assert_eq!(last.judged(), [Unknown, Present], "{aboard} {actor:?}");
    }
}

/// The row of A1 is refused at first and written once A2 has a newer one: both are read back,
/// and the robot's own row stays the newer.
#[tokio::test]
async fn a_slots_row_written_late_overtakes_no_other_slot() {
    let Some(ledger) = ledger().await else { return };
    let robot = Uuid::new_v4();
    let refuse = format!("refuse_{}", robot.simple());
    let pool = ledger.pool();
    // The database refuses the change of A1 for as long as the trigger stands.
    sqlx::raw_sql(&format!(
        "CREATE FUNCTION ledger.{refuse}() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN IF NEW.robot_id = '{robot}' AND NEW.slot = 'A1' THEN \
             RAISE EXCEPTION 'refused by the test'; END IF; RETURN NEW; END $$; \
         CREATE TRIGGER {refuse} BEFORE INSERT ON ledger.slot_payload \
             FOR EACH ROW EXECUTE FUNCTION ledger.{refuse}()"
    ))
    .execute(pool)
    .await
    .expect("the trigger");
    let (_host, mut outbox) = outbox(&ledger);
    let marked = |slot: &str, aboard, summary| PayloadMark {
        robot,
        aboard: summary,
        order: Some(Uuid::new_v4()),
        slots: vec![mark(slot, aboard)],
    };
    let offer = LedgerOffer {
        payload_marks: vec![marked("A1", true, true), marked("A2", false, true)],
        ..LedgerOffer::default()
    };
    let unwritten = outbox
        .settle_stamped(offer, Duration::from_millis(1_500))
        .await;
    let held = unwritten.robots.contains(&robot);
    let first = read_back(&ledger, robot).await.slots;
    sqlx::raw_sql(&format!("DROP FUNCTION ledger.{refuse}() CASCADE"))
        .execute(pool)
        .await
        .expect("dropped");
    let written = tokio::time::timeout(WRITES, async {
        while read_back(&ledger, robot).await.slots.len() < 2 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    written.await.expect("the row refused before");

    assert!(held, "no work goes to the robot meanwhile");
    let row = |slot: &str, aboard| SlotPayloadRow {
        robot_id: robot,
        slot: Some(slot.to_owned()),
        aboard,
        said: false,
        payload_type: None,
        payload_id: None,
    };
    assert_eq!(first, [row("A2", false)]);
    let last = read_back(&ledger, robot).await;
    assert_eq!(last.slots, [row("A1", true), row("A2", false)]);
    assert!(older_fleet_reads(pool, robot).await);
    let summaries: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger.robot_payload WHERE robot_id = $1")
            .bind(robot)
            .fetch_one(pool)
            .await
            .expect("read");
    assert_eq!(summaries, 1, "the older summary is not written after it");
    write(&mut outbox, Vec::new()).await;
}

/// A person's word that one slot is empty is none on the robot: with the other laden an older
/// fleet reads it laden, and with the other not known it does not take it to be known empty.
#[tokio::test]
async fn a_word_on_one_slot_is_no_word_on_the_whole_robot() {
    let Some(ledger) = ledger().await else { return };
    let (_host, mut outbox) = outbox(&ledger);
    for laden in [true, false] {
        let mut site = Site::new();
        site.tick();
        if laden {
            site.runs("ONE", vec![(Pick, "M")], "A1", None);
        }
        for mark in site.core.take_payload_marks() {
            outbox.payload(mark.into());
        }
        let slots = site.core.settle_slot(site.robot, "A2", false);
        outbox.payload(PayloadRow {
            robot_id: site.robot,
            aboard: site.core.remembers_payload(site.robot),
            slots: slots.expect("no work there"),
            order_id: None,
            actor: Some(Actor {
                sub: "person-1".to_owned(),
                role: "Operator".to_owned(),
            }),
            of_slots: true,
            done: None,
        });
        write(&mut outbox, Vec::new()).await;
        assert_eq!(older_fleet_reads(ledger.pool(), site.robot).await, laden);
        let empty = ledger.confirmed_empty_robots().await.expect("read");
        assert!(!empty.contains(&site.robot), "laden: {laden}");
        let again = restarted(&ledger, site.robot).await;
        let one = if laden { Present } else { Unknown };
        assert_eq!(again.judged(), [one, Absent]);
    }
}
