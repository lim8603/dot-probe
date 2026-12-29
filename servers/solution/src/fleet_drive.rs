//! What a fleet hands its robots to drive by: the payload types a solution
//! declares and each robot model's drive facts. See ADR-099 and ADR-086.
//!
//! The rows hold limits as the motion kernel's JSON, checked when they were
//! written. They travel as typed messages, not as that JSON: the kernel refuses
//! a key it does not know, so a JSON body would make one axis added here refuse
//! a robot's whole settings on an older build, where a message field it does
//! not know is skipped.

use std::collections::HashMap;

use probe_motion::drive_limits::{Axes, Declared};
use probe_proto::fleet::{
    BodyOffset, DriveAxes, DriveDeclared, DriveProfile, PayloadCatalog, PayloadConfig,
    PayloadPairLimits, PayloadSlot, PayloadTagPreset, VibrationBand,
};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// One declared payload type as master data holds it.
#[derive(Debug, sqlx::FromRow)]
struct PayloadRow {
    id: Uuid,
    name: String,
    weight_kg: Option<f64>,
    volume_m3: Option<f64>,
    length_mm: Option<i32>,
    width_mm: Option<i32>,
    height_mm: Option<i32>,
    handling: Option<String>,
    max_exposure_secs: Option<i32>,
    cog_height_mm: Option<i32>,
    drive_limits: Value,
    on_cancel: Option<String>,
    instance_tracking: bool,
    label_rule: Option<String>,
    on_mismatch: Option<String>,
    carry_unread: bool,
}

/// Every payload type solution `solution_id` declares (`solutions.payload_ids`),
/// sorted by name, with its tags' presets written out: a tag edit reaches the
/// fleet as the payloads it changes.
///
/// # Errors
/// The database's message, or a stored limit the kernel no longer reads.
pub async fn payload_catalog(pool: &PgPool, solution_id: Uuid) -> Result<PayloadCatalog, String> {
    let rows: Vec<PayloadRow> = sqlx::query_as(
        "SELECT p.id, p.name, p.weight_kg, p.volume_m3, p.length_mm, p.width_mm, p.height_mm,
                p.handling, p.max_exposure_secs, p.cog_height_mm, p.drive_limits, p.on_cancel,
                p.instance_tracking, p.label_rule, p.on_mismatch, p.carry_unread
           FROM payloads p
           JOIN solutions s ON s.payload_ids @> jsonb_build_array(p.id::text)
          WHERE s.id = $1
          ORDER BY p.name",
    )
    .bind(solution_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the declared payloads: {e}"))?;

    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let tag_rows: Vec<(Uuid, String, Value, Option<f64>)> = sqlx::query_as(
        "SELECT l.payload_id, t.name, t.drive_limits, t.friction
           FROM payload_tag_links l
           JOIN payload_tags t ON t.id = l.tag_id
          WHERE l.payload_id = ANY($1)
          ORDER BY t.name",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the payloads' tags: {e}"))?;
    let mut tags: HashMap<Uuid, Vec<PayloadTagPreset>> = HashMap::new();
    for (payload, name, limits, friction) in tag_rows {
        let declared = declared_to_pb(&limits, &format!("payload tag {name}"))?;
        tags.entry(payload).or_default().push(PayloadTagPreset {
            name,
            declared: Some(declared),
            friction,
        });
    }

    let mut payloads = Vec::with_capacity(rows.len());
    for row in rows {
        payloads.push(PayloadConfig {
            pinned: Some(declared_to_pb(
                &row.drive_limits,
                &format!("payload {}", row.name),
            )?),
            tags: tags.remove(&row.id).unwrap_or_default(),
            weight_kg: row.weight_kg,
            volume_m3: row.volume_m3,
            length_mm: millimetres(row.length_mm),
            width_mm: millimetres(row.width_mm),
            height_mm: millimetres(row.height_mm),
            handling: row.handling.unwrap_or_default(),
            max_exposure_secs: row.max_exposure_secs.and_then(|s| u32::try_from(s).ok()),
            cog_height_mm: millimetres(row.cog_height_mm),
            on_cancel: row.on_cancel.unwrap_or_default(),
            instance_tracking: row.instance_tracking,
            label_rule: row.label_rule.unwrap_or_default(),
            on_mismatch: row.on_mismatch.unwrap_or_default(),
            carry_unread: row.carry_unread,
            name: row.name,
        });
    }
    Ok(PayloadCatalog { payloads })
}

/// A robot model's drive facts, as `RobotConfig` carries them.
#[derive(Debug, Default)]
pub struct ModelDrive {
    pub max_payload_kg: Option<f64>,
    pub slots: Vec<PayloadSlot>,
    pub drive: Option<DriveProfile>,
    pub pair_limits: Vec<PayloadPairLimits>,
}

/// One robot model's drive columns.
#[derive(Debug, sqlx::FromRow)]
struct ModelRow {
    id: Uuid,
    max_payload_kg: Option<f64>,
    payload_slots: Value,
    drive_profile: Value,
    body_mass_kg: Option<f64>,
    support_width_mm: Option<i32>,
    deck_height_mm: Option<i32>,
    body_cog_height_mm: Option<i32>,
    stability_margin: Option<f64>,
}

/// The drive facts of robot models `models`, by model id. Slots and pair
/// overrides name payloads by name, the key orders carry; every pair override
/// of a model goes, declared here or not, so declaring a payload later needs no
/// roster to follow it.
///
/// # Errors
/// The database's message, or a stored limit the kernel no longer reads.
pub async fn model_drives(
    pool: &PgPool,
    models: &[Uuid],
) -> Result<HashMap<Uuid, ModelDrive>, String> {
    let rows: Vec<ModelRow> = sqlx::query_as(
        "SELECT id, max_payload_kg, payload_slots, drive_profile, body_mass_kg,
                support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin
           FROM robot_models
          WHERE id = ANY($1)",
    )
    .bind(models)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the robot models' drive facts: {e}"))?;
    let names: HashMap<Uuid, String> = sqlx::query_as("SELECT id, name FROM payloads")
        .fetch_all(pool)
        .await
        .map_err(|e| format!("could not read payload names: {e}"))?
        .into_iter()
        .collect();
    let pair_rows: Vec<(Uuid, String, Value)> = sqlx::query_as(
        "SELECT l.robot_model_id, p.name, l.drive_limits
           FROM robot_model_payload_limits l
           JOIN payloads p ON p.id = l.payload_id
          WHERE l.robot_model_id = ANY($1)
          ORDER BY p.name",
    )
    .bind(models)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the pair overrides: {e}"))?;

    let mut drives: HashMap<Uuid, ModelDrive> = HashMap::with_capacity(rows.len());
    for row in rows {
        let tuned: Axes<Option<f64>> = serde_json::from_value(row.drive_profile)
            .map_err(|e| format!("robot model {}: drive_profile: {e}", row.id))?;
        drives.insert(
            row.id,
            ModelDrive {
                max_payload_kg: row.max_payload_kg,
                slots: slots(&row.payload_slots, &names),
                drive: Some(DriveProfile {
                    tuned: Some(axes_to_pb(&tuned)),
                    body_mass_kg: row.body_mass_kg,
                    support_width_mm: millimetres(row.support_width_mm),
                    deck_height_mm: millimetres(row.deck_height_mm),
                    body_cog_height_mm: millimetres(row.body_cog_height_mm),
                    stability_margin: row.stability_margin,
                }),
                pair_limits: Vec::new(),
            },
        );
    }
    for (model, payload, limits) in pair_rows {
        let declared = declared_to_pb(&limits, &format!("pair override for {payload}"))?;
        if let Some(drive) = drives.get_mut(&model) {
            drive.pair_limits.push(PayloadPairLimits {
                payload,
                declared: Some(declared),
            });
        }
    }
    Ok(drives)
}

/// The deck's cells as slots. A cell naming a payload that no longer exists
/// drops that name: the payload is gone, and the slot does not accept it.
fn slots(payload_slots: &Value, names: &HashMap<Uuid, String>) -> Vec<PayloadSlot> {
    let Ok(deck) = serde_json::from_value::<probe_world::CellArray>(payload_slots.clone()) else {
        return Vec::new();
    };
    deck.cells
        .into_iter()
        .map(|cell| PayloadSlot {
            id: cell.id,
            enabled: cell.enabled,
            payloads: cell
                .payload_ids
                .iter()
                .filter_map(|id| names.get(id).cloned())
                .collect(),
            body_offset: cell.body_offset.map(|at| BodyOffset {
                x_mm: at.x_mm,
                y_mm: at.y_mm,
                z_mm: at.z_mm,
            }),
            transfer_mrad: cell.transfer_mrad,
        })
        .collect()
}

/// A stored `Declared` as the wire carries it.
fn declared_to_pb(value: &Value, at: &str) -> Result<DriveDeclared, String> {
    let declared: Declared =
        serde_json::from_value(value.clone()).map_err(|e| format!("{at}: {e}"))?;
    Ok(DriveDeclared {
        limits: Some(axes_to_pb(&declared.limits)),
        bands: declared
            .bands
            .iter()
            .map(|b| VibrationBand {
                low_mps: b.low_mps,
                high_mps: b.high_mps,
                min_accel_mps2: b.min_accel_mps2,
            })
            .collect(),
    })
}

fn axes_to_pb(axes: &Axes<Option<f64>>) -> DriveAxes {
    DriveAxes {
        speed_mps: axes.speed_mps,
        accel_mps2: axes.accel_mps2,
        decel_mps2: axes.decel_mps2,
        angular_accel_radps2: axes.angular_accel_radps2,
        lateral_accel_mps2: axes.lateral_accel_mps2,
        jerk_mps3: axes.jerk_mps3,
        lateral_jerk_mps3: axes.lateral_jerk_mps3,
    }
}

/// A stored length; the columns' CHECKs keep it not negative.
fn millimetres(mm: Option<i32>) -> Option<u32> {
    mm.and_then(|mm| u32::try_from(mm).ok())
}
