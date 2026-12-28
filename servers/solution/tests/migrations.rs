//! Migrations run on tables that already hold rows.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::borrow::Cow;

use probe_solution_server::MIGRATOR;
use sqlx::migrate::Migrator;

/// The migration that drops the robot model columns nothing reads, by its file name.
const UNREAD_MODEL_COLUMNS: &str = "robot model unread columns go";

/// Dropping the unread columns takes nothing else of a model with it, and the
/// view a console reads models through still counts the model's robots.
#[tokio::test]
async fn a_model_filled_before_the_unread_columns_go_keeps_the_rest() {
    let Some(scratch) = common::scratch_database().await else {
        return;
    };
    let pool = &scratch.pool;
    sqlx::raw_sql("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
        .execute(pool)
        .await
        .expect("empty the database");
    let before: Vec<_> = MIGRATOR
        .iter()
        .take_while(|m| m.description != UNREAD_MODEL_COLUMNS)
        .cloned()
        .collect();
    assert!(before.len() < MIGRATOR.iter().count(), "no such migration");
    Migrator {
        migrations: Cow::Owned(before),
        ..Migrator::DEFAULT
    }
    .run(pool)
    .await
    .expect("migrate up to the drop");
    sqlx::raw_sql(
        "WITH m AS (
             INSERT INTO robot_models (name, robot_type, kinematics_model, localization_strategy,
                                       robot_kind, drive, width_mm)
             VALUES ('filled', 'AMR', 'Differential', 'SLAM2D', 'forklift', 'steering', 900)
             RETURNING id)
         INSERT INTO robot_instances (model_id, serial_number) SELECT id, 'filled-1' FROM m",
    )
    .execute(pool)
    .await
    .expect("a model with every column filled");
    let models: i64 = sqlx::query_scalar("SELECT count(*) FROM robot_models")
        .fetch_one(pool)
        .await
        .unwrap();

    MIGRATOR.run(pool).await.expect("migrate the rest");

    let left: Vec<String> = sqlx::query_scalar(
        "SELECT table_name || '.' || column_name FROM information_schema.columns
          WHERE table_schema = 'public' AND table_name IN ('robot_models', 'robot_model_rows')
            AND column_name IN ('robot_type', 'kinematics_model', 'localization_strategy')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(left.is_empty(), "still there: {left:?}");
    let row: (String, Option<String>, Option<i32>, i64) = sqlx::query_as(
        "SELECT robot_kind, drive, width_mm, instance_count FROM robot_model_rows
          WHERE name = 'filled'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "forklift".to_owned(),
            Some("steering".to_owned()),
            Some(900),
            1
        )
    );
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM robot_models")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(after, models, "no model is lost");
}

/// The migration that fills the robot models of the charger types in use, by
/// its file name.
const CHARGE_MODELS: &str = "charger charge models";

/// A charger type that some solution stands a charger of takes the models
/// assigned to those solutions, however their ids are written; one no solution
/// uses, one that a solution with no roster uses too, one already listed and
/// another kind say nothing new.
#[tokio::test]
#[allow(clippy::too_many_lines, reason = "one site built, then read back")]
async fn charger_types_in_use_take_the_models_of_their_solutions() {
    let Some(scratch) = common::scratch_database().await else {
        return;
    };
    let pool = &scratch.pool;
    sqlx::raw_sql("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
        .execute(pool)
        .await
        .expect("empty the database");
    let before: Vec<_> = MIGRATOR
        .iter()
        .take_while(|m| m.description != CHARGE_MODELS)
        .cloned()
        .collect();
    assert!(before.len() < MIGRATOR.iter().count(), "no such migration");
    Migrator {
        migrations: Cow::Owned(before),
        ..Migrator::DEFAULT
    }
    .run(pool)
    .await
    .expect("migrate up to the fill");
    sqlx::raw_sql(
        r#"
        INSERT INTO maps (id, name) VALUES ('00000000-0000-0000-0000-0000000000f0', 'site');
        INSERT INTO robot_models (id, name) VALUES
            ('00000000-0000-0000-0000-000000000a01', 'a'),
            ('00000000-0000-0000-0000-000000000a02', 'b'),
            ('00000000-0000-0000-0000-000000000a03', 'retired only');
        INSERT INTO equipment_types (id, name, kind, spec) VALUES
            ('00000000-0000-0000-0000-000000000b01', 'used', 'Charger', '{"rated_power_kw": 7}'),
            ('00000000-0000-0000-0000-000000000b02', 'unused', 'Charger', '{}'),
            ('00000000-0000-0000-0000-000000000b03', 'listed', 'Charger', '{"charge_models": []}'),
            ('00000000-0000-0000-0000-000000000b04', 'belt', 'Conveyor', '{}'),
            ('00000000-0000-0000-0000-000000000b05', 'retired', 'Charger', '{}'),
            ('00000000-0000-0000-0000-000000000b06', 'shared', 'Charger', '{}');
        INSERT INTO equipments (id, name, type_id)
            SELECT ('00000000-0000-0000-0000-000000000c0' || n)::uuid, 'u' || n,
                   ('00000000-0000-0000-0000-000000000b0' || n)::uuid
              FROM generate_series(1, 6) AS n WHERE n <> 2;
        INSERT INTO solutions (id, name, map_id, robot_assignments, lifecycle) VALUES
            ('00000000-0000-0000-0000-000000000d01', 'one', '00000000-0000-0000-0000-0000000000f0',
             '[{"model_id": "00000000-0000-0000-0000-000000000a01", "instances": []}]', 'draft'),
            ('00000000-0000-0000-0000-000000000d02', 'two', '00000000-0000-0000-0000-0000000000f0',
             '[{"model_id": "00000000-0000-0000-0000-000000000A02", "instances": []},
               {"model_id": "00000000-0000-0000-0000-000000000a01", "instances": []}]', 'live'),
            ('00000000-0000-0000-0000-000000000d03', 'old', '00000000-0000-0000-0000-0000000000f0',
             '[{"model_id": "00000000-0000-0000-0000-000000000a03", "instances": []}]', 'retired'),
            ('00000000-0000-0000-0000-000000000d04', 'no roster', '00000000-0000-0000-0000-0000000000f0',
             '[]', 'draft');
        INSERT INTO overlays (solution_id, data) VALUES
            ('00000000-0000-0000-0000-000000000d01',
             '{"equipments": [{"id": "1", "equipment_id": "00000000-0000-0000-0000-000000000c01"},
                              {"id": "3", "equipment_id": "00000000-0000-0000-0000-000000000c03"},
                              {"id": "4", "equipment_id": "00000000-0000-0000-0000-000000000c04"},
                              {"id": "6", "equipment_id": "00000000-0000-0000-0000-000000000c06"},
                              {"id": "x", "equipment_type": "Charger"}]}'),
            ('00000000-0000-0000-0000-000000000d02',
             '{"equipments": [{"id": "1", "equipment_id": "00000000-0000-0000-0000-000000000C01"}]}'),
            ('00000000-0000-0000-0000-000000000d04',
             '{"equipments": [{"id": "6", "equipment_id": "00000000-0000-0000-0000-000000000c06"}]}'),
            ('00000000-0000-0000-0000-000000000d03',
             '{"equipments": [{"id": "5", "equipment_id": "00000000-0000-0000-0000-000000000c05"}]}');
        "#,
    )
    .execute(pool)
    .await
    .expect("a site with chargers in use");

    MIGRATOR.run(pool).await.expect("migrate the rest");

    let specs: Vec<(String, serde_json::Value)> = sqlx::query_as(
        "SELECT name, spec FROM equipment_types
          WHERE name IN ('used', 'unused', 'listed', 'belt', 'retired', 'shared') ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let want = [
        ("belt", serde_json::json!({})),
        ("listed", serde_json::json!({ "charge_models": [] })),
        ("retired", serde_json::json!({})),
        ("shared", serde_json::json!({})),
        ("unused", serde_json::json!({})),
        (
            "used",
            serde_json::json!({ "rated_power_kw": 7, "charge_models": [
                "00000000-0000-0000-0000-000000000a01",
                "00000000-0000-0000-0000-000000000a02"
            ] }),
        ),
    ];
    assert_eq!(specs, want.map(|(name, spec)| (name.to_owned(), spec)));
}
