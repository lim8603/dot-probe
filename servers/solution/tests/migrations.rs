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
