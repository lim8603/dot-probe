//! `GET /solutions/{id}/reference-sheet?format=json|csv|xlsx`: the **integration
//! reference sheet**.
//!
//! An upstream system (MES, WMS) that fills order parameters needs the names and ids a
//! solution actually runs on: zones, nodes, equipment placements, ports (key,
//! direction, alias), payload types, and the `{slot}` names each job template
//! expects. This route hands all of that out in one file so nobody transcribes ids
//! off a screen.
//!
//! **Every lifecycle exports**: the sheet goes to other teams *before* go-live, so
//! waiting for live would defeat it. The header carries the lifecycle and the overlay
//! version so a reader knows whether the names are pre-promotion values.
//!
//! Scope of the master-data sections: payload types are a global catalogue (the
//! organization label goes on instances, not types; see ADR-030). Job templates are
//! every template of the solution's organization, or every template when the
//! solution has none; the sheet does not narrow them to the templates the solution
//! declares or pins.
//!
//! Formats: `json` = the [`ReferenceSheet`] object; `csv` = **one file** with a
//! `section` column first (UTF-8 BOM, CRLF and RFC 4180 quoting, the same rules as
//! the console's own CSV export, so Excel opens non-ASCII text intact); `xlsx` = one
//! sheet per section.

use std::collections::HashMap;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{Response, header};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use super::solutions::{Solution, fetch as fetch_solution};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};

/// The names and ids an upstream system needs to fill order parameters for one
/// solution, one list per section.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReferenceSheet {
    pub solution: SheetSolution,
    pub zones: Vec<SheetZone>,
    pub nodes: Vec<SheetNode>,
    pub equipments: Vec<SheetEquipment>,
    pub ports: Vec<SheetPort>,
    pub payload_types: Vec<SheetPayloadType>,
    pub job_templates: Vec<SheetJobTemplate>,
}

/// The solution the sheet describes.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetSolution {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
    pub map_id: Uuid,
    pub map_version_id: Option<Uuid>,
    /// `draft` = pre-promotion values, `live` = what runs, `retired` = what ran.
    pub lifecycle: String,
    /// Overlay revision the sections were read from (0 = nothing drawn yet).
    pub overlay_version: i32,
    /// The promotion artifact this sheet describes; absent on a draft. See ADR-067.
    pub world_pack_hash: Option<String>,
}

/// A zone of the solution's overlay.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetZone {
    pub id: String,
    pub name: Option<String>,
    pub taxonomy: Option<String>,
    pub enabled: bool,
}

/// A node of the solution's overlay.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetNode {
    pub id: String,
    pub label: Option<String>,
    pub enabled: bool,
}

/// An equipment placement of the solution's overlay.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetEquipment {
    /// Placement id — what ports and orders name.
    pub id: String,
    /// Unit name from master data, or the placement's own label when it references
    /// no unit.
    pub name: Option<String>,
    /// Master-data unit (`equipments.id`) when the placement references one.
    pub equipment_id: Option<Uuid>,
    pub type_name: Option<String>,
    pub kind: Option<String>,
    pub enabled: bool,
}

/// A port of the solution's overlay.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetPort {
    /// Port key — the order parameter value.
    pub id: String,
    /// Alias (`Port.label`), filled from the unit's cell array.
    pub alias: Option<String>,
    /// `In`, `Out` or `Both`.
    pub direction: String,
    pub equip_id: Option<String>,
    pub node_id: Option<String>,
    pub level: Option<i64>,
    /// The placement's override when set, else the unit's design value.
    pub enabled: bool,
}

/// A payload type from the global catalogue.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetPayloadType {
    pub id: Uuid,
    pub name: String,
}

/// A job template with the slots an order must fill.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetJobTemplate {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
    pub slots: Vec<SheetSlot>,
}

/// One `{name}` an order must supply, with the step that consumes it.
#[derive(Debug, Serialize, ToSchema)]
pub struct SheetSlot {
    pub name: String,
    /// The step's `kind` (`Primitive` or `PackRef`).
    pub step_kind: Option<String>,
    /// The step target the slot sits in, e.g. `{from_port}`. Slots stay names
    /// (ADR-060), so what shape of value a slot wants is read off its target.
    pub target: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Json,
    Csv,
    Xlsx,
}

impl Format {
    fn parse(raw: Option<&str>) -> ApiResult<Self> {
        match raw.unwrap_or("json") {
            "json" => Ok(Self::Json),
            "csv" => Ok(Self::Csv),
            "xlsx" => Ok(Self::Xlsx),
            other => Err(ApiError::Validation(format!(
                "format `{other}` is not one of json, csv, xlsx"
            ))),
        }
    }

    const fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }

    const fn content_type(self) -> &'static str {
        match self {
            Self::Json => "application/json; charset=utf-8",
            Self::Csv => "text/csv; charset=utf-8",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        }
    }
}

/// `GET /solutions/{id}/reference-sheet`: see the module docs. `format` defaults
/// to `json`; a value other than `json`, `csv` or `xlsx` is refused.
pub(crate) async fn export(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Response<Body>> {
    let format = Format::parse(raw.get("format").map(String::as_str))?;
    let solution = fetch_solution(&state, id).await?;
    let sheet = collect(&state, &solution).await?;
    let bytes = match format {
        Format::Json => serde_json::to_vec_pretty(&sheet)
            .map_err(|e| ApiError::Internal(format!("reference sheet json: {e}")))?,
        Format::Csv => csv(&sheet).into_bytes(),
        Format::Xlsx => xlsx(&sheet)?,
    };
    // ASCII-only file name on purpose: the console names the download after the
    // solution itself, and a header carrying non-ASCII would need RFC 5987 for
    // nothing.
    Response::builder()
        .header(header::CONTENT_TYPE, format.content_type())
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"reference-sheet-{}.{}\"",
                solution.id,
                format.extension()
            ),
        )
        .body(Body::from(bytes))
        .map_err(|e| ApiError::Internal(format!("reference sheet response: {e}")))
}

// ── collection ────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct UnitRow {
    id: Uuid,
    name: String,
    type_name: String,
    equipment_type: String,
}

#[derive(sqlx::FromRow)]
struct PayloadRow {
    id: Uuid,
    name: String,
}

#[derive(sqlx::FromRow)]
struct TemplateRow {
    id: Uuid,
    name: String,
    version: i32,
    mission_skeleton: Value,
}

async fn collect(state: &AppState, solution: &Solution) -> ApiResult<ReferenceSheet> {
    let (mut overlay, overlay_version) = sqlx::query_as::<_, (Value, i32)>(
        "SELECT data, version FROM overlays WHERE solution_id = $1",
    )
    .bind(solution.id)
    .fetch_optional(&state.pool)
    .await?
    .unwrap_or((Value::Null, 0));
    // Aliases and `enabled` are facts of the unit's ports, so they are filled in on
    // read. See ADR-066.
    super::overlays::enrich(&state.pool, &mut overlay).await?;
    let refs = super::overlays::equipment_refs(&overlay);
    let units = if refs.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as::<_, UnitRow>(
            "SELECT id, name, type_name, equipment_type FROM equipment_rows WHERE id = ANY($1)",
        )
        .bind(&refs)
        .fetch_all(&state.pool)
        .await?
    };
    let payloads =
        sqlx::query_as::<_, PayloadRow>("SELECT id, name FROM payloads ORDER BY name, id")
            .fetch_all(&state.pool)
            .await?;
    let templates = sqlx::query_as::<_, TemplateRow>(
        "SELECT id, name, version, mission_skeleton FROM job_templates
         WHERE $1::uuid IS NULL OR organization_id = $1
         ORDER BY name, id",
    )
    .bind(solution.organization_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(ReferenceSheet {
        solution: SheetSolution {
            id: solution.id,
            name: solution.name.clone(),
            version: solution.version,
            map_id: solution.map_id,
            map_version_id: solution.map_version_id,
            lifecycle: solution.lifecycle.clone(),
            overlay_version,
            world_pack_hash: solution.world_pack_hash.clone(),
        },
        zones: zones_of(&overlay),
        nodes: nodes_of(&overlay),
        equipments: equipments_of(&overlay, &units),
        ports: ports_of(&overlay),
        payload_types: payloads
            .into_iter()
            .map(|p| SheetPayloadType {
                id: p.id,
                name: p.name,
            })
            .collect(),
        job_templates: templates
            .into_iter()
            .map(|t| SheetJobTemplate {
                id: t.id,
                name: t.name,
                version: t.version,
                slots: slots_of(&t.mission_skeleton),
            })
            .collect(),
    })
}

fn zones_of(overlay: &Value) -> Vec<SheetZone> {
    items(overlay, "zones")
        .iter()
        .map(|z| SheetZone {
            id: text(z, "id").unwrap_or_default(),
            name: text(z, "name"),
            taxonomy: text(z, "taxonomy"),
            enabled: enabled(z),
        })
        .collect()
}

fn nodes_of(overlay: &Value) -> Vec<SheetNode> {
    items(overlay, "nodes")
        .iter()
        .map(|n| SheetNode {
            id: text(n, "id").unwrap_or_default(),
            label: text(n, "label"),
            enabled: enabled(n),
        })
        .collect()
}

/// A referenced placement takes name · type from its unit; a legacy placement
/// keeps its own strings.
fn equipments_of(overlay: &Value, units: &[UnitRow]) -> Vec<SheetEquipment> {
    items(overlay, "equipments")
        .iter()
        .map(|e| {
            let unit = text(e, "equipment_id")
                .and_then(|s| Uuid::parse_str(&s).ok())
                .and_then(|uid| units.iter().find(|u| u.id == uid));
            SheetEquipment {
                id: text(e, "id").unwrap_or_default(),
                name: unit.map(|u| u.name.clone()).or_else(|| text(e, "label")),
                equipment_id: unit.map(|u| u.id),
                type_name: unit.map(|u| u.type_name.clone()),
                kind: unit
                    .map(|u| u.equipment_type.clone())
                    .or_else(|| text(e, "equipment_type")),
                enabled: enabled(e),
            }
        })
        .collect()
}

fn ports_of(overlay: &Value) -> Vec<SheetPort> {
    items(overlay, "ports")
        .iter()
        .map(|p| SheetPort {
            id: text(p, "id").unwrap_or_default(),
            alias: text(p, "label"),
            direction: text(p, "direction").unwrap_or_else(|| "Both".to_owned()),
            equip_id: text(p, "equip_id"),
            node_id: text(p, "node_id"),
            level: p.get("level").and_then(Value::as_i64),
            // A port has two layers: the placement's override, else the unit's design
            // value. See ADR-066.
            enabled: super::overlays::port_enabled(p),
        })
        .collect()
}

fn items<'a>(overlay: &'a Value, key: &str) -> &'a [Value] {
    overlay
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn text(item: &Value, key: &str) -> Option<String> {
    item.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn enabled(item: &Value) -> bool {
    item.get("enabled").and_then(Value::as_bool).unwrap_or(true)
}

/// Distinct `{name}` slots across the skeleton's step targets, first appearance
/// wins, each with the step that carries it.
fn slots_of(skeleton: &Value) -> Vec<SheetSlot> {
    let mut out: Vec<SheetSlot> = Vec::new();
    let Some(steps) = skeleton.as_array() else {
        return out;
    };
    for step in steps {
        let Some(target) = step.get("target").and_then(Value::as_str) else {
            continue;
        };
        for name in super::job_templates::placeholder_tokens(target) {
            if name.is_empty() || out.iter().any(|s| s.name == name) {
                continue;
            }
            out.push(SheetSlot {
                name: name.to_owned(),
                step_kind: text(step, "kind"),
                target: target.to_owned(),
            });
        }
    }
    out
}

// ── renderers ─────────────────────────────────────────────────────────────

/// Column order of the single-file CSV. Sections fill what applies to them.
const CSV_HEADER: [&str; 11] = [
    "section",
    "id",
    "name",
    "kind",
    "direction",
    "owner",
    "node",
    "level",
    "enabled",
    "version",
    "detail",
];

/// RFC 4180 cell: quote when the value holds a comma, a quote or a line break;
/// double inner quotes.
fn csv_cell(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn csv_row(cells: &[String]) -> String {
    cells
        .iter()
        .map(|c| csv_cell(c))
        .collect::<Vec<_>>()
        .join(",")
}

fn opt(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

fn flag(value: bool) -> String {
    if value { "true" } else { "false" }.to_owned()
}

/// First data row of the CSV: the sheet's own header, so a reader sees the
/// lifecycle before any name (`kind` = lifecycle, `version` = solution version,
/// `detail` = overlay revision and pack hash).
fn solution_row(s: &SheetSolution) -> Vec<String> {
    let blank = String::new();
    vec![
        "solution".into(),
        s.id.to_string(),
        s.name.clone(),
        s.lifecycle.clone(),
        blank.clone(),
        blank.clone(),
        blank.clone(),
        blank.clone(),
        blank,
        s.version.to_string(),
        format!(
            "overlay v{} · world_pack {}",
            s.overlay_version,
            s.world_pack_hash.as_deref().unwrap_or("-")
        ),
    ]
}

/// One file, `section` first. UTF-8 BOM so Excel reads non-ASCII text; CRLF line
/// ends per RFC 4180.
// One section per loop, eleven fixed columns: splitting it would hide the column
// order.
#[allow(clippy::too_many_lines)]
fn csv(sheet: &ReferenceSheet) -> String {
    let mut lines: Vec<String> = vec![csv_row(
        &CSV_HEADER
            .iter()
            .map(|h| (*h).to_owned())
            .collect::<Vec<_>>(),
    )];
    let blank = String::new();
    lines.push(csv_row(&solution_row(&sheet.solution)));
    for z in &sheet.zones {
        lines.push(csv_row(&[
            "zone".into(),
            z.id.clone(),
            opt(z.name.as_deref()),
            opt(z.taxonomy.as_deref()),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            flag(z.enabled),
            blank.clone(),
            blank.clone(),
        ]));
    }
    for n in &sheet.nodes {
        lines.push(csv_row(&[
            "node".into(),
            n.id.clone(),
            opt(n.label.as_deref()),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            flag(n.enabled),
            blank.clone(),
            blank.clone(),
        ]));
    }
    for e in &sheet.equipments {
        lines.push(csv_row(&[
            "equipment".into(),
            e.id.clone(),
            opt(e.name.as_deref()),
            opt(e.type_name.as_deref().or(e.kind.as_deref())),
            blank.clone(),
            e.equipment_id.map(|u| u.to_string()).unwrap_or_default(),
            blank.clone(),
            blank.clone(),
            flag(e.enabled),
            blank.clone(),
            opt(e.kind.as_deref()),
        ]));
    }
    for p in &sheet.ports {
        lines.push(csv_row(&[
            "port".into(),
            p.id.clone(),
            opt(p.alias.as_deref()),
            blank.clone(),
            p.direction.clone(),
            opt(p.equip_id.as_deref()),
            opt(p.node_id.as_deref()),
            p.level.map(|l| l.to_string()).unwrap_or_default(),
            flag(p.enabled),
            blank.clone(),
            blank.clone(),
        ]));
    }
    for t in &sheet.payload_types {
        lines.push(csv_row(&[
            "payload_type".into(),
            t.id.to_string(),
            t.name.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
            blank.clone(),
        ]));
    }
    for t in &sheet.job_templates {
        for s in &t.slots {
            lines.push(csv_row(&[
                "job_template_slot".into(),
                s.name.clone(),
                t.name.clone(),
                opt(s.step_kind.as_deref()),
                blank.clone(),
                t.id.to_string(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                t.version.to_string(),
                s.target.clone(),
            ]));
        }
    }
    format!("\u{FEFF}{}\r\n", lines.join("\r\n"))
}

/// One worksheet per section. Sheet names are ASCII, which keeps them within
/// Excel's 31-character limit and keeps the console's locale out of the file.
// The seven sheets and their column contracts are listed in one place on
// purpose: splitting them across helpers would hide which columns an integrator
// gets, which is the whole point of this file.
#[allow(clippy::too_many_lines)]
fn xlsx(sheet: &ReferenceSheet) -> ApiResult<Vec<u8>> {
    use rust_xlsxwriter::Workbook;

    fn err(e: &rust_xlsxwriter::XlsxError) -> ApiError {
        ApiError::Internal(format!("reference sheet xlsx: {e}"))
    }
    fn table(
        workbook: &mut Workbook,
        name: &str,
        header: &[&str],
        rows: impl IntoIterator<Item = Vec<String>>,
    ) -> ApiResult<()> {
        let ws = workbook.add_worksheet();
        ws.set_name(name).map_err(|e| err(&e))?;
        for (col, h) in header.iter().enumerate() {
            ws.write(0, u16::try_from(col).unwrap_or(u16::MAX), *h)
                .map_err(|e| err(&e))?;
        }
        for (r, row) in rows.into_iter().enumerate() {
            let r = u32::try_from(r + 1).unwrap_or(u32::MAX);
            for (col, cell) in row.iter().enumerate() {
                ws.write(r, u16::try_from(col).unwrap_or(u16::MAX), cell.as_str())
                    .map_err(|e| err(&e))?;
            }
        }
        Ok(())
    }

    let mut workbook = Workbook::new();
    let s = &sheet.solution;
    table(
        &mut workbook,
        "Solution",
        &["field", "value"],
        vec![
            vec!["id".into(), s.id.to_string()],
            vec!["name".into(), s.name.clone()],
            vec!["version".into(), s.version.to_string()],
            vec!["lifecycle".into(), s.lifecycle.clone()],
            vec!["overlay_version".into(), s.overlay_version.to_string()],
            vec!["map_id".into(), s.map_id.to_string()],
            vec![
                "map_version_id".into(),
                s.map_version_id.map(|v| v.to_string()).unwrap_or_default(),
            ],
            vec![
                "world_pack_hash".into(),
                s.world_pack_hash.clone().unwrap_or_default(),
            ],
        ],
    )?;
    table(
        &mut workbook,
        "Zones",
        &["id", "name", "taxonomy", "enabled"],
        sheet
            .zones
            .iter()
            .map(|z| {
                vec![
                    z.id.clone(),
                    opt(z.name.as_deref()),
                    opt(z.taxonomy.as_deref()),
                    flag(z.enabled),
                ]
            })
            .collect::<Vec<_>>(),
    )?;
    table(
        &mut workbook,
        "Nodes",
        &["id", "label", "enabled"],
        sheet
            .nodes
            .iter()
            .map(|n| vec![n.id.clone(), opt(n.label.as_deref()), flag(n.enabled)])
            .collect::<Vec<_>>(),
    )?;
    table(
        &mut workbook,
        "Equipments",
        &["id", "name", "equipment_id", "type_name", "kind", "enabled"],
        sheet
            .equipments
            .iter()
            .map(|e| {
                vec![
                    e.id.clone(),
                    opt(e.name.as_deref()),
                    e.equipment_id.map(|u| u.to_string()).unwrap_or_default(),
                    opt(e.type_name.as_deref()),
                    opt(e.kind.as_deref()),
                    flag(e.enabled),
                ]
            })
            .collect::<Vec<_>>(),
    )?;
    table(
        &mut workbook,
        "Ports",
        &[
            "id",
            "alias",
            "direction",
            "equip_id",
            "node_id",
            "level",
            "enabled",
        ],
        sheet
            .ports
            .iter()
            .map(|p| {
                vec![
                    p.id.clone(),
                    opt(p.alias.as_deref()),
                    p.direction.clone(),
                    opt(p.equip_id.as_deref()),
                    opt(p.node_id.as_deref()),
                    p.level.map(|l| l.to_string()).unwrap_or_default(),
                    flag(p.enabled),
                ]
            })
            .collect::<Vec<_>>(),
    )?;
    table(
        &mut workbook,
        "PayloadTypes",
        &["id", "name"],
        sheet
            .payload_types
            .iter()
            .map(|t| vec![t.id.to_string(), t.name.clone()])
            .collect::<Vec<_>>(),
    )?;
    table(
        &mut workbook,
        "JobTemplateSlots",
        &[
            "template_id",
            "template",
            "version",
            "slot",
            "step_kind",
            "target",
        ],
        sheet
            .job_templates
            .iter()
            .flat_map(|t| {
                t.slots.iter().map(move |s| {
                    vec![
                        t.id.to_string(),
                        t.name.clone(),
                        t.version.to_string(),
                        s.name.clone(),
                        opt(s.step_kind.as_deref()),
                        s.target.clone(),
                    ]
                })
            })
            .collect::<Vec<_>>(),
    )?;
    workbook.save_to_buffer().map_err(|e| err(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sheet() -> ReferenceSheet {
        ReferenceSheet {
            solution: SheetSolution {
                id: Uuid::nil(),
                name: "line, 1".into(),
                version: 3,
                map_id: Uuid::nil(),
                map_version_id: None,
                lifecycle: "live".into(),
                overlay_version: 2,
                world_pack_hash: Some("abc".into()),
            },
            zones: vec![SheetZone {
                id: "z1".into(),
                name: Some("Work \"A\"".into()),
                taxonomy: Some("work".into()),
                enabled: true,
            }],
            nodes: vec![],
            equipments: vec![],
            ports: vec![SheetPort {
                id: "pl-1-A1".into(),
                alias: Some("Left inbound".into()),
                direction: "In".into(),
                equip_id: Some("pl-1".into()),
                node_id: Some("N1".into()),
                level: Some(0),
                enabled: false,
            }],
            payload_types: vec![],
            job_templates: vec![SheetJobTemplate {
                id: Uuid::nil(),
                name: "Milk run".into(),
                version: 2,
                slots: slots_of(&json!([
                    { "kind": "Primitive", "target": "{from_port}" },
                    { "kind": "Primitive", "target": "{to_port}" },
                    { "kind": "Primitive", "target": "{from_port}" }
                ])),
            }],
        }
    }

    #[test]
    fn csv_is_one_file_with_bom_crlf_and_rfc4180_quoting() {
        let out = csv(&sheet());
        assert!(out.starts_with('\u{FEFF}'));
        let lines: Vec<&str> = out.trim_end_matches("\r\n").split("\r\n").collect();
        assert_eq!(
            lines[0].trim_start_matches('\u{FEFF}'),
            CSV_HEADER.join(",")
        );
        assert_eq!(
            lines[1],
            "solution,00000000-0000-0000-0000-000000000000,\"line, 1\",live,,,,,,3,overlay v2 · world_pack abc"
        );
        assert_eq!(lines[2], "zone,z1,\"Work \"\"A\"\"\",work,,,,,true,,");
        assert_eq!(lines[3], "port,pl-1-A1,Left inbound,,In,pl-1,N1,0,false,,");
        assert_eq!(
            lines[4],
            "job_template_slot,from_port,Milk run,Primitive,,00000000-0000-0000-0000-000000000000,,,,2,{from_port}"
        );
        assert_eq!(lines.len(), 6, "{out}");
    }

    #[test]
    fn slots_are_distinct_in_first_appearance_order() {
        let s = &sheet().job_templates[0].slots;
        assert_eq!(
            s.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            ["from_port", "to_port"]
        );
        assert_eq!(s[0].step_kind.as_deref(), Some("Primitive"));
    }

    #[test]
    fn xlsx_is_a_zip_with_seven_sheets() {
        let bytes = xlsx(&sheet()).unwrap();
        assert_eq!(&bytes[..2], b"PK");
        // The zip's central directory lists member names uncompressed.
        let text = String::from_utf8_lossy(&bytes);
        for n in 1..=7 {
            assert!(
                text.contains(&format!("xl/worksheets/sheet{n}.xml")),
                "sheet{n}"
            );
        }
        assert!(!text.contains("xl/worksheets/sheet8.xml"));
    }

    #[test]
    fn format_parses_and_refuses() {
        assert_eq!(Format::parse(None).unwrap(), Format::Json);
        assert_eq!(Format::parse(Some("xlsx")).unwrap(), Format::Xlsx);
        assert!(Format::parse(Some("pdf")).is_err());
    }
}
