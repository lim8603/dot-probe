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
use probe_solution_server::payload_moves::{Pulled, pull_fleet, solutions_to_read};
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::{StandIn, spawn_fleet};
use common::{Fixture, fixture, name, seed_robot, send};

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

    /// A solution of the site, whose places a unit may be at.
    async fn seed_solution(&self) -> Uuid {
        let map: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
            .bind(name("map"))
            .fetch_one(&self.fx.pool)
            .await
            .unwrap();
        sqlx::query_scalar(
            "INSERT INTO solutions (name, map_id, robot_assignments) VALUES ($1, $2, '[]')
             RETURNING id",
        )
        .bind(name("solution"))
        .bind(map)
        .fetch_one(&self.fx.pool)
        .await
        .unwrap()
    }

    async fn correct(&self, unit: &Value, body: Value) -> (StatusCode, Value) {
        let tracking = format!("{}/tracking", path(unit));
        self.call("PUT", &tracking, Some(body)).await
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

/// A unit is registered under what a robot can read of it: the blanks around its serial
/// number go, whichever way it is registered, and one no label can say is refused.
#[tokio::test]
async fn a_serial_number_is_kept_as_a_reading_would_name_it() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let plain = name("unit");
    let unit = site
        .unit(json!({ "serial_number": format!(" {plain}\r\n") }))
        .await;
    assert_eq!(serial(&unit), plain);
    site.pull(&carried(&plain, "P-1", T0)).await;
    assert_eq!(site.read(&unit).await["usage_count"], 1);

    let of = |serial: &str| json!({ "payload_id": unit["payload_id"], "serial_number": serial });
    let renamed = name("unit");
    let (status, saved) = site
        .call("PUT", &path(&unit), Some(of(&format!("{renamed}  "))))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(serial(&saved), renamed);

    let batch = |prefix: &str| {
        json!({ "payload_id": unit["payload_id"], "serial_prefix": prefix,
                "start_no": 1, "count": 2 })
    };
    let prefix = name("lot");
    let (status, made) = site
        .call(
            "POST",
            "/payload-instances/batch",
            Some(batch(&format!("\u{2}{prefix}-"))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    assert_eq!(serial(&made[0]), format!("{prefix}-1"));

    for bad in ["", "   ", "U\t1", &"7".repeat(101)] {
        for (method, to) in [("POST", "/payload-instances"), ("PUT", &*path(&unit))] {
            let (status, said) = site.call(method, to, Some(of(bad))).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{method} {bad:?}: {said}"
            );
        }
    }
    for bad in ["U\t1-", &"7".repeat(100)] {
        let (status, said) = site
            .call("POST", "/payload-instances/batch", Some(batch(bad)))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad:?}: {said}");
    }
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

    let (status, counted) = site
        .correct(&unit, json!({ "usage_count": 12, "seen_usage_count": 1 }))
        .await;
    assert_eq!(status, StatusCode::OK, "{counted}");
    assert_eq!(counted["usage_count"], 12);
    assert_eq!(place(&counted), ("port", Some("P-1")));
    assert_eq!(counted["last_tracked_at"], "2025-12-06T05:46:41Z");

    let solution = site.seed_solution().await;
    let there = json!({
        "place": { "kind": "port", "id": "P-9", "solution_id": solution },
        "seen_last_tracked_at": counted["last_tracked_at"],
    });
    let (status, moved) = site.correct(&unit, there).await;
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
    let solution = site.seed_solution().await;
    let at = |place: Value| json!({ "place": place, "seen_last_tracked_at": null });
    for body in [
        json!({}),
        json!({ "seen_usage_count": 2, "seen_last_tracked_at": null }),
        json!({ "usage_count": -1, "seen_usage_count": 2 }),
        json!({ "usage_count": 1_000_000_001, "seen_usage_count": 2 }),
        at(json!({ "kind": "shelf", "id": "S-1" })),
        at(json!({ "kind": "port", "solution_id": solution })),
        at(json!({ "kind": "port", "id": "P-1" })),
        at(json!({ "kind": "port", "id": "P-1", "solution_id": Uuid::new_v4() })),
        at(json!({ "kind": "unknown", "solution_id": Uuid::new_v4() })),
        at(json!({ "kind": "robot", "id": "AMR-1" })),
        at(json!({ "kind": "robot", "id": Uuid::new_v4() })),
        // What the person saw is part of the request.
        json!({ "usage_count": 3 }),
        json!({ "usage_count": 3, "seen_last_tracked_at": null }),
        json!({ "place": { "kind": "unknown" } }),
        json!({ "place": { "kind": "unknown" }, "seen_usage_count": 2 }),
    ] {
        let (status, answer) = site.correct(&unit, body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {answer}");
    }
    let after = site.read(&unit).await;
    assert_eq!(after["usage_count"], 2);
    assert_eq!(after["last_tracked_at"], Value::Null);
    let nobodys = format!("/payload-instances/{}/tracking", Uuid::new_v4());
    let (status, _) = site
        .call(
            "PUT",
            &nobodys,
            Some(json!({ "usage_count": 1, "seen_usage_count": 0 })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for uses in [-1, 1_000_000_001] {
        let body = json!({ "payload_id": unit["payload_id"], "serial_number": name("unit"),
                           "usage_count": uses });
        let (status, _) = site.call("POST", "/payload-instances", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uses}");
    }
}

/// At the highest count a person may enter, uses still count on.
#[tokio::test]
async fn a_robot_and_the_highest_count_are_taken() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let (robot, _) = seed_robot(&site.fx.pool).await;
    let body = json!({
        "place": { "kind": "robot", "id": robot }, "seen_last_tracked_at": null,
        "usage_count": 1_000_000_000, "seen_usage_count": 0,
    });
    let (status, corrected) = site.correct(&unit, body).await;
    assert_eq!(status, StatusCode::OK, "{corrected}");
    assert_eq!(corrected["last_robot_id"], json!(robot));
    site.pull(&carried(serial(&unit), "P-1", T0)).await;
    assert_eq!(site.read(&unit).await["usage_count"], 1_000_000_001);
}

/// A robot moved the unit after the person read it: what they correct is no longer so, and
/// neither the use nor the place is lost to them. Read again, it is corrected.
#[tokio::test]
async fn a_correction_of_what_has_changed_since_is_refused() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let solution = site.seed_solution().await;
    site.pull(&carried(serial(&unit), "P-1", T0)).await;
    let seen = site.read(&unit).await;
    site.pull(&carried(serial(&unit), "P-2", T0 + 60_000)).await;
    let now = site.read(&unit).await;
    assert_eq!(now["updated_at"], seen["updated_at"], "no ETag tells of it");

    let there = json!({ "kind": "port", "id": "P-9", "solution_id": solution });
    let of = |count: &Value, at: &Value| {
        json!({ "usage_count": 12, "seen_usage_count": count["usage_count"],
                "place": there, "seen_last_tracked_at": at["last_tracked_at"] })
    };
    for body in [
        json!({ "usage_count": 12, "seen_usage_count": seen["usage_count"] }),
        json!({ "place": there, "seen_last_tracked_at": seen["last_tracked_at"] }),
        json!({ "place": there, "seen_last_tracked_at": null }),
        of(&seen, &now),
        of(&now, &seen),
    ] {
        let (status, answer) = site.correct(&unit, body.clone()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}: {answer}");
        assert_eq!(answer["reason_code"], "payload_instance.tracking_changed");
        assert_eq!(site.read(&unit).await, now, "{body}");
    }
    let (status, corrected) = site.correct(&unit, of(&now, &now)).await;
    assert_eq!(status, StatusCode::OK, "{corrected}");
    assert_eq!(corrected["usage_count"], 12);
    assert_eq!(place(&corrected), ("port", Some("P-9")));
}

/// A fleet whose clock is ahead does not hold the place until that time has come, and neither
/// does a time that was entered while people could enter any.
#[tokio::test]
async fn a_time_still_to_come_does_not_hold_the_place() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let hour_ms = 3_600_000;
    let ahead = chrono::Utc::now().timestamp_millis() + hour_ms;
    site.pull(&[line(serial(&unit), "put_down", ("port", "P-1"), ahead)])
        .await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("port", Some("P-1")));
    let at: chrono::DateTime<chrono::Utc> =
        after["last_tracked_at"].as_str().unwrap().parse().unwrap();
    assert!(at.timestamp_millis() < ahead - hour_ms / 2, "{at}");

    sqlx::query(
        "UPDATE payload_instances SET last_tracked_at = now() + interval '1 year'
          WHERE id = $1::uuid",
    )
    .bind(unit["id"].as_str().unwrap())
    .execute(&site.fx.pool)
    .await
    .unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    site.pull(&[line(serial(&unit), "put_down", ("port", "P-2"), now)])
        .await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("port", Some("P-2")));
}

/// Two lines of one page, the later first, from a fleet whose clock is ahead: both are of
/// now, and the place is still the later one's.
#[tokio::test]
async fn a_page_is_taken_in_by_when_its_lines_happened() {
    let Some(mut site) = Site::new().await else {
        return;
    };
    let unit = site.unit(json!({})).await;
    let ahead = chrono::Utc::now().timestamp_millis() + 3_600_000;
    let to = |port, at| line(serial(&unit), "put_down", ("port", port), at);
    site.pull(&[to("P-2", ahead + 5_000), to("P-1", ahead)])
        .await;
    let after = site.read(&unit).await;
    assert_eq!(place(&after), ("port", Some("P-2")));
    assert_eq!(after["usage_count"], 2);
}

/// The last work of a solution that has just stopped is still read: its fleet holds the
/// lines, and nothing else asks for them until it runs again.
#[tokio::test]
async fn the_fleet_of_a_solution_just_stopped_is_still_read() {
    let Some(site) = Site::new().await else {
        return;
    };
    for (state, since, read) in [
        ("Running", "1 day", true),
        ("Stopping", "1 day", true),
        ("Stopped", "0 minutes", true),
        ("Stopped", "10 minutes", false),
    ] {
        let solution = site.seed_solution().await;
        sqlx::query(
            "UPDATE solutions SET state = $2, updated_at = now() - $3::interval WHERE id = $1",
        )
        .bind(solution)
        .bind(state)
        .bind(since)
        .execute(&site.fx.pool)
        .await
        .unwrap();
        let listed = solutions_to_read(&site.fx.pool).await.unwrap();
        // A solution left running by a test holds up the suites that share the database.
        sqlx::query("DELETE FROM solutions WHERE id = $1")
            .bind(solution)
            .execute(&site.fx.pool)
            .await
            .unwrap();
        assert_eq!(listed.contains(&solution), read, "{state} for {since}");
    }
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
