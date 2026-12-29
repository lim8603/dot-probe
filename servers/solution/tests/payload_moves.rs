//! The record of payload instances (ADR-115): the lines read from a fleet say where
//! each unit is and count its uses once, and a person corrects both apart from the
//! registration.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test payload_moves
//! ```
// Integration-test binary: a panic in a fixture helper *is* this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use probe_proto::fleet::PayloadMove;
use probe_solution_server::payload_moves::{Pulled, pull_fleet};
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::{StandIn, spawn_fleet};
use common::{Fixture, fixture, name, send};

/// A wall clock long gone, so what a person does now is later than every line made from it.
const T0: i64 = 1_765_000_000_000;

struct Site {
    fx: Fixture,
    fleet: StandIn,
    addresses: String,
    solution: Uuid,
    /// What the next pull names to the fleet.
    named: Vec<String>,
}

impl Site {
    async fn new() -> Option<Self> {
        let fx = fixture().await?;
        let (fleet, addresses) = spawn_fleet().await;
        Some(Self {
            fx,
            fleet,
            addresses,
            solution: Uuid::new_v4(),
            named: Vec::new(),
        })
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        send(&self.fx.app, method, &format!("/api/v1{path}"), body).await
    }

    /// A unit registered with `more` beside its type and serial number.
    async fn unit(&self, more: Value) -> Value {
        let (status, payload) = self
            .call(
                "POST",
                "/payloads",
                Some(json!({ "name": name("tote"), "instance_tracking": true })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{payload}");
        let mut body = json!({ "payload_id": payload["id"], "serial_number": name("unit") });
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().cloned().unwrap());
        let (status, unit) = self.call("POST", "/payload-instances", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{unit}");
        unit
    }

    async fn read(&self, unit: &Value) -> Value {
        let (status, body) = self.call("GET", &path(unit), None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    /// The fleet holds `lines` and Solution reads it once.
    async fn pull(&mut self, lines: &[PayloadMove]) -> Pulled {
        self.fleet.hold_moves(lines.to_vec());
        let pulled = pull_fleet(&self.fx.pool, &self.addresses, self.solution, &self.named)
            .await
            .expect("read");
        self.named.clone_from(&pulled.kept);
        pulled
    }

    async fn kept(&self, line: &PayloadMove) -> Option<Option<Uuid>> {
        sqlx::query_scalar("SELECT payload_instance_id FROM payload_moves WHERE id = $1::uuid")
            .bind(&line.id)
            .fetch_optional(&self.fx.pool)
            .await
            .unwrap()
    }
}

fn path(unit: &Value) -> String {
    format!("/payload-instances/{}", unit["id"].as_str().unwrap())
}

fn serial(unit: &Value) -> &str {
    unit["serial_number"].as_str().unwrap()
}

fn line(serial: &str, kind: &str, place: (&str, &str), at_ms: i64) -> PayloadMove {
    PayloadMove {
        id: Uuid::new_v4().to_string(),
        payload_id: serial.to_owned(),
        payload_type: "tote".to_owned(),
        kind: kind.to_owned(),
        place_kind: place.0.to_owned(),
        place_id: place.1.to_owned(),
        robot_id: Uuid::new_v4().to_string(),
        order_id: Uuid::new_v4().to_string(),
        solution_id: String::new(),
        at_ms,
        counts: kind == "put_down",
    }
}

/// A robot picks the payload up at `at_ms` and puts it down at `port` a second later.
fn carried(serial: &str, port: &str, at_ms: i64) -> [PayloadMove; 2] {
    let robot = Uuid::new_v4().to_string();
    let mut lines = [
        line(serial, "loaded", ("robot", &robot), at_ms),
        line(serial, "put_down", ("port", port), at_ms + 1_000),
    ];
    for line in &mut lines {
        line.robot_id.clone_from(&robot);
    }
    lines
}

fn place(unit: &Value) -> (&str, Option<&str>) {
    (
        unit["place_kind"].as_str().unwrap(),
        unit["place_id"].as_str(),
    )
}

#[tokio::test]
async fn a_carry_is_one_use_however_often_its_lines_come() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    assert_eq!(place(&unit), ("unknown", None));
    let lines = carried(serial(&unit), "P-1", T0);
    assert_eq!(site.pull(&lines).await.new, 2);
    let after = site.read(&unit).await;
    assert_eq!(after["usage_count"], 1);
    assert_eq!(place(&after), ("port", Some("P-1")));
    assert_eq!(after["place_solution_id"], json!(site.solution));
    assert_eq!(after["last_robot_id"], json!(lines[1].robot_id));
    assert_eq!(after["last_tracked_at"], "2025-12-06T05:46:41Z");
    assert_eq!(
        after["updated_at"], unit["updated_at"],
        "an edit under way is not turned away for it"
    );

    // Told again before the fleet heard that they were kept, and after a restart of it.
    for _ in 0..2 {
        assert_eq!(site.pull(&lines).await.new, 0);
    }
    assert_eq!(site.read(&unit).await["usage_count"], 1);
    let ids: Vec<String> = lines.iter().map(|line| line.id.clone()).collect();
    assert_eq!(site.fleet.moves_taken()[..2], [vec![], ids]);
}

/// A fleet whose database was started over tells lines of its own: they count on.
#[tokio::test]
async fn lines_of_a_fleet_started_over_count_on() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    site.pull(&carried(serial(&unit), "P-1", T0)).await;
    let (fleet, addresses) = spawn_fleet().await;
    (site.fleet, site.addresses) = (fleet, addresses);
    site.pull(&carried(serial(&unit), "P-2", T0 + 60_000)).await;
    let after = site.read(&unit).await;
    assert_eq!(after["usage_count"], 2);
    assert_eq!(place(&after), ("port", Some("P-2")));
}

#[tokio::test]
async fn lines_that_come_backwards_leave_the_newest_place_and_count_all() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let mut lines: Vec<PayloadMove> = carried(serial(&unit), "P-1", T0).into();
    lines.extend(carried(serial(&unit), "P-2", T0 + 60_000));
    for line in lines.iter().rev() {
        site.pull(std::slice::from_ref(line)).await;
    }
    let after = site.read(&unit).await;
    assert_eq!(after["usage_count"], 2);
    assert_eq!(place(&after), ("port", Some("P-2")));
    assert_eq!(after["last_robot_id"], json!(lines[3].robot_id));
}

/// More lines than a page, each page named in the request for the next.
#[tokio::test]
async fn pages_are_read_one_after_the_other() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let lines: Vec<PayloadMove> = (0..5)
        .map(|n| line(serial(&unit), "put_down", ("port", "P-1"), T0 + n))
        .collect();
    site.fleet.hold_moves_page(2);
    let pulled = site.pull(&lines).await;
    assert_eq!(pulled.new, 5);
    assert_eq!(pulled.kept, [lines[4].id.clone()]);
    let named: Vec<usize> = site.fleet.moves_taken().iter().map(Vec::len).collect();
    assert_eq!(named, [0, 2, 2]);
    assert_eq!(site.read(&unit).await["usage_count"], 5);
}

/// The payload looked for and not found is nowhere known, and what a person said of a
/// settled one is kept in their words.
#[tokio::test]
async fn a_payload_not_found_and_one_a_person_put_away() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let carried = carried(serial(&unit), "P-1", T0);
    site.pull(&carried).await;
    let last_robot = site.read(&unit).await["last_robot_id"].clone();
    // Not at a port says nothing of a payload known to be somewhere else.
    let elsewhere = line(serial(&unit), "missing", ("port", "P-9"), T0 + 4_000);
    site.pull(&[elsewhere]).await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("port", Some("P-1")));
    let missing = line(serial(&unit), "missing", ("port", "P-1"), T0 + 5_000);
    site.pull(&[missing]).await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("unknown", None));
    assert_eq!(
        after["last_robot_id"], last_robot,
        "the robot that did not find it had it never"
    );
    let settled = line(
        serial(&unit),
        "settled",
        ("unknown", "the shelf"),
        T0 + 6_000,
    );
    site.pull(&[settled]).await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("unknown", Some("the shelf")));
    assert_eq!(after["usage_count"], 1);
}

/// A line of an identifier nobody registered is kept and registers nothing. The unit
/// registered later starts at the count it is given.
#[tokio::test]
async fn a_payload_not_registered_is_only_kept() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unknown = name("nobodys");
    let lines = carried(&unknown, "P-1", T0);
    assert_eq!(site.pull(&lines).await.new, 2);
    assert_eq!(site.kept(&lines[1]).await, Some(None));
    let query = format!("/payload-instances?filter%5Bserial_number%5D={unknown}");
    let (_, listed) = site.call("GET", &query, None).await;
    assert_eq!(listed["total"], 0, "{listed}");

    let unit = site
        .unit(json!({ "serial_number": unknown, "usage_count": 7 }))
        .await;
    assert_eq!(unit["usage_count"], 7);
    assert_eq!(site.pull(&lines).await.new, 0);
    assert_eq!(site.read(&unit).await["usage_count"], 7);
    let next = carried(&unknown, "P-2", T0 + 60_000);
    site.pull(&next).await;
    assert_eq!(site.read(&unit).await["usage_count"], 8);
    let id = Uuid::parse_str(unit["id"].as_str().unwrap()).unwrap();
    assert_eq!(site.kept(&next[1]).await, Some(Some(id)));
}

/// The solution a line names is the one its place belongs to, whichever solution's round
/// read it.
#[tokio::test]
async fn a_line_names_the_solution_of_its_place() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let before = Uuid::new_v4();
    let mut lines = carried(serial(&unit), "P-1", T0);
    lines[1].solution_id = before.to_string();
    site.pull(&lines).await;
    assert_eq!(site.read(&unit).await["place_solution_id"], json!(before));
}

/// The console sends back the count and the place it read: neither is stored, and the
/// save is no failure. Registering a unit takes the uses it had so far, and no place.
#[tokio::test]
async fn an_edit_of_the_registration_leaves_the_count_and_the_place() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site
        .unit(json!({ "usage_count": 3, "last_known_zone_id": "Z-1",
                      "last_tracked_at": "2030-01-01T00:00:00Z" }))
        .await;
    assert_eq!(unit["usage_count"], 3);
    assert_eq!(unit["last_known_zone_id"], Value::Null);
    assert_eq!(unit["last_tracked_at"], Value::Null);
    site.pull(&carried(serial(&unit), "P-1", T0)).await;
    let body = json!({
        "payload_id": unit["payload_id"], "serial_number": unit["serial_number"],
        "max_usage": 9, "usage_count": 3, "last_known_zone_id": "Z-1",
        "last_robot_id": Uuid::new_v4(), "last_tracked_at": "2030-01-01T00:00:00Z",
    });
    let (status, saved) = site.call("PUT", &path(&unit), Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["max_usage"], 9);
    assert_eq!(saved["usage_count"], 4);
    assert_eq!(place(&saved), ("port", Some("P-1")));
    assert_eq!(saved["last_known_zone_id"], Value::Null);
    assert_eq!(saved["last_tracked_at"], "2025-12-06T05:46:41Z");
}

/// A person corrects the place and the count, each by itself, and it is kept who did.
#[tokio::test]
async fn a_person_corrects_the_place_and_the_count() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    site.pull(&carried(serial(&unit), "P-1", T0)).await;
    let tracking = format!("{}/tracking", path(&unit));

    let (status, counted) = site
        .call("PUT", &tracking, Some(json!({ "usage_count": 12 })))
        .await;
    assert_eq!(status, StatusCode::OK, "{counted}");
    assert_eq!(counted["usage_count"], 12);
    assert_eq!(place(&counted), ("port", Some("P-1")));
    assert_eq!(counted["last_tracked_at"], "2025-12-06T05:46:41Z");

    let solution = Uuid::new_v4();
    let there = json!({ "place": { "kind": "port", "id": "P-9", "solution_id": solution } });
    let (status, moved) = site.call("PUT", &tracking, Some(there)).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(place(&moved), ("port", Some("P-9")));
    assert_eq!(moved["place_solution_id"], json!(solution));
    assert_eq!(moved["usage_count"], 12);

    // A line from before that comes only now: a use, and no news of where the unit is.
    let late = line(serial(&unit), "put_down", ("port", "P-2"), T0 + 60_000);
    site.pull(&[late]).await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("port", Some("P-9")));
    assert_eq!(after["usage_count"], 13);

    let soon = chrono::Utc::now().timestamp_millis() + 60_000;
    let newer = line(serial(&unit), "put_down", ("port", "P-3"), soon);
    site.pull(&[newer]).await;
    assert_eq!(place(&site.read(&unit).await), ("port", Some("P-3")));

    let trail: Vec<(Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT user_id, detail FROM audit_log
          WHERE target_id = $1::uuid AND action = 'payload_instance.tracking' ORDER BY id",
    )
    .bind(unit["id"].as_str().unwrap())
    .fetch_all(&site.fx.pool)
    .await
    .unwrap();
    assert_eq!(trail.len(), 2);
    assert_eq!(trail[0].1["usage_count"], json!({ "from": 1, "to": 12 }));
    assert_eq!(trail[0].1.get("place"), None);
    assert_eq!(trail[1].1["place"]["from"]["id"], "P-1");
    assert_eq!(trail[1].1["place"]["to"]["id"], "P-9");
}

#[tokio::test]
async fn a_correction_that_says_nothing_or_no_place_is_refused() {
    let Some(site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({ "usage_count": 2 })).await;
    let tracking = format!("{}/tracking", path(&unit));
    for body in [
        json!({}),
        json!({ "usage_count": -1 }),
        json!({ "place": { "kind": "shelf", "id": "S-1" } }),
        json!({ "place": { "kind": "port", "solution_id": Uuid::new_v4() } }),
        json!({ "place": { "kind": "port", "id": "P-1" } }),
        json!({ "place": { "kind": "robot", "id": "AMR-1" } }),
        json!({ "place": { "kind": "unknown" }, "usage_count": -1 }),
    ] {
        let (status, answer) = site.call("PUT", &tracking, Some(body.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {answer}");
    }
    let after = site.read(&unit).await;
    assert_eq!(after["usage_count"], 2);
    assert_eq!(after["last_tracked_at"], Value::Null);
    let nobodys = format!("/payload-instances/{}/tracking", Uuid::new_v4());
    let (status, _) = site
        .call("PUT", &nobodys, Some(json!({ "usage_count": 1 })))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let negative = json!({ "payload_id": unit["payload_id"], "serial_number": name("unit"),
                           "usage_count": -1 });
    let (status, _) = site
        .call("POST", "/payload-instances", Some(negative))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// The list and the unit say that the highest number of uses is reached; nothing stops.
#[tokio::test]
async fn a_unit_at_its_highest_number_of_uses_says_so() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({ "usage_count": 1, "max_usage": 2 })).await;
    assert_eq!(unit["max_usage_reached"], false);
    for (n, uses) in [(1, 2), (2, 3)] {
        site.pull(&carried(serial(&unit), "P-1", T0 + n * 60_000))
            .await;
        let query = format!(
            "/payload-instances?filter%5Bserial_number%5D={}",
            serial(&unit)
        );
        let (_, listed) = site.call("GET", &query, None).await;
        assert_eq!(listed["items"][0]["max_usage_reached"], true, "{listed}");
        assert_eq!(site.read(&unit).await["usage_count"], uses);
    }
}
