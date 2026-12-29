//! Cell array: the one primitive behind a robot model's payload slots and an
//! equipment type's port layout (ADR-066).
//!
//! `rows × cols × levels` is the declaration; `cells` is that declaration
//! unrolled into named positions. The two are kept together so the common case
//! (a regular grid) is three integers, while an irregular rack (a blocked
//! position, a custom name) is still expressible by editing `cells` directly:
//! default plus override, not one or the other.
//!
//! Cells are never deleted (ADR-066): the array always holds every position of
//! its grid, and a position the site cannot use is `enabled: false` rather than
//! absent. Growing or shrinking happens by whole rows, columns or levels.
//!
//! A port stack already orders ports by [`Port::level`](crate::Port::level),
//! low to high; a cell's `level` means the same thing, which is what lets a
//! placement turn an equipment type's `ports` into real ports one-for-one.

use serde::{Deserialize, Serialize};

use crate::entity::{ContactOffset, PortDirection, enabled_by_default, is_false};

/// How a [`CellArray`]'s cells are addressed.
///
/// `List` is still a grid, one row of `n` columns on one level, so every
/// rule about positions holds unchanged; only the ids and the screen differ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellMode {
    /// Rows × columns × levels — `A1`, `A1-L2` (a stocker, an exchange rack).
    #[default]
    Grid,
    /// One after another — `P1`, `P2` … (a conveyor end, a charger).
    List,
}

impl CellMode {
    /// `Grid` is what every array written before the mode existed meant, so it
    /// stays out of the JSON — stored arrays and pack hashes do not move.
    #[must_use]
    pub const fn is_grid(&self) -> bool {
        matches!(self, Self::Grid)
    }
}

/// Regular-or-edited grid of named cells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellArray {
    pub rows: u32,
    pub cols: u32,
    pub levels: u32,
    /// Grid or list. Absent = grid.
    #[serde(default, skip_serializing_if = "CellMode::is_grid")]
    pub mode: CellMode,
    /// Every cell, in row-major, level-minor order when generated. Edited
    /// arrays may rename or disable cells but hold exactly one cell per
    /// position of `rows × cols × levels` — none dropped, none invented.
    #[serde(default)]
    pub cells: Vec<Cell>,
}

/// One named position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    /// Stable id — the default naming is `A1`, `B3`, `A1-L2` (row letter +
    /// column number, `-L{n}` only when there is more than one level).
    pub id: String,
    pub row: u32,
    pub col: u32,
    pub level: u32,
    /// Optional display name when the id is not what the site calls it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `false` = the position exists but cannot be used (broken, blocked). A
    /// port made from a disabled cell starts disabled too. Rows written before
    /// this field read as enabled.
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    /// Which way payloads move through the port this cell becomes. Absent =
    /// never declared, which the port reads as `Both` (ADR-066).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<PortDirection>,
    /// Where the port this cell becomes sits from its contact node, in mm
    /// (ADR-094). Absent = not measured; the type declares the shape, the site
    /// measures the dock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_offset: Option<ContactOffset>,
    /// Whether the equipment senses a payload at the port this cell becomes: the
    /// evidence a transfer that trades no signals can rest on (ADR-085). Rows
    /// written before this field read as not sensing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub senses_payload: bool,
    /// Payload types a robot slot takes, by payload id. Empty = any payload, which
    /// is what every slot written before this field meant. Robot slots only: an
    /// equipment type's ports refuse a value until a port has a consumer for it.
    /// See ADR-086.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payload_ids: Vec<uuid::Uuid>,
    /// Where a robot slot sits on the body. Absent = not measured, read as the body's
    /// centre. Robot slots only. See ADR-115.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_offset: Option<BodyOffset>,
    /// The faces a robot slot's payload passes through, each as an angle from the
    /// heading, counter-clockwise, mrad. Empty = every transfer face of the model.
    /// Robot slots only. See ADR-115.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transfer_mrad: Vec<i32>,
}

/// Where a robot slot sits: from the centre of the body to the surface its payload rests
/// on, `x` ahead, `y` to the left and `z` up from the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyOffset {
    pub x_mm: i32,
    pub y_mm: i32,
    pub z_mm: i32,
}

/// Why a [`CellArray`] was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CellArrayError {
    #[error("cell '{0}' lies outside rows × cols × levels")]
    OutOfBounds(String),
    #[error("cell id '{0}' is used more than once")]
    DuplicateId(String),
    #[error("cell ids must not be empty")]
    EmptyId,
    #[error("two cells occupy the same position (row {0}, col {1}, level {2})")]
    DuplicatePosition(u32, u32, u32),
    #[error("a cell array with no cells must declare 0 × 0 × 0")]
    EmptyButDeclared,
    #[error(
        "the grid declares {expected} positions but {found} cells were given — disable a cell, do not drop it"
    )]
    MissingCells { expected: usize, found: usize },
    #[error("a list array is one row on one level")]
    ListIsOneRow,
}

impl CellArray {
    /// No slots at all — a fixed robot, a door.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            rows: 0,
            cols: 0,
            levels: 0,
            mode: CellMode::Grid,
            cells: Vec::new(),
        }
    }

    /// The regular grid, with default cell ids.
    #[must_use]
    pub fn from_dims(rows: u32, cols: u32, levels: u32) -> Self {
        let mut cells = Vec::new();
        if rows > 0 && cols > 0 && levels > 0 {
            for row in 0..rows {
                for col in 0..cols {
                    for level in 0..levels {
                        cells.push(Cell {
                            id: Self::default_id(row, col, level, levels),
                            row,
                            col,
                            level,
                            label: None,
                            enabled: true,
                            // Per-cell values start undeclared: the type's author fills them and
                            // instance registration copies them.
                            direction: None,
                            contact_offset: None,
                            senses_payload: false,
                            payload_ids: Vec::new(),
                            body_offset: None,
                            transfer_mrad: Vec::new(),
                        });
                    }
                }
            }
        }
        Self {
            rows,
            cols,
            levels,
            mode: CellMode::Grid,
            cells,
        }
    }

    /// `count` cells one after another — `P1` … `Pn` on one row, one level.
    #[must_use]
    pub fn from_list(count: u32) -> Self {
        let depth = u32::from(count > 0);
        let mut array = Self::from_dims(depth, count, depth);
        array.mode = CellMode::List;
        for cell in &mut array.cells {
            cell.id = Self::list_id(cell.col);
        }
        array
    }

    /// `P1`, `P2` … — the ids of a list array.
    #[must_use]
    pub fn list_id(col: u32) -> String {
        format!("P{}", col + 1)
    }

    /// Positions that can actually be used.
    #[must_use]
    pub fn enabled_count(&self) -> usize {
        self.cells.iter().filter(|c| c.enabled).count()
    }

    /// The payload ids a robot's enabled slots take between them, or `None` when
    /// they take any: an enabled slot naming none takes any payload. A disabled
    /// slot takes nothing, and no enabled slot at all takes nothing. See ADR-086.
    #[must_use]
    pub fn accepted_payloads(&self) -> Option<std::collections::BTreeSet<uuid::Uuid>> {
        let mut ids = std::collections::BTreeSet::new();
        for cell in self.cells.iter().filter(|c| c.enabled) {
            if cell.payload_ids.is_empty() {
                return None;
            }
            ids.extend(cell.payload_ids.iter().copied());
        }
        Some(ids)
    }

    /// `A1`, `B3`, `A1-L2` — row letter, 1-based column, level suffix only
    /// when the array is stacked.
    #[must_use]
    pub fn default_id(row: u32, col: u32, level: u32, levels: u32) -> String {
        let letter = row_letters(row);
        if levels > 1 {
            format!("{letter}{}-L{}", col + 1, level + 1)
        } else {
            format!("{letter}{}", col + 1)
        }
    }

    /// Number of usable positions.
    #[must_use]
    pub fn count(&self) -> usize {
        self.cells.len()
    }

    /// Compact summary `count/rowsxcols`, with `xlevels` appended when the
    /// array is stacked.
    #[must_use]
    pub fn summary(&self) -> String {
        if self.levels > 1 {
            format!(
                "{}/{}x{}x{}",
                self.count(),
                self.rows,
                self.cols,
                self.levels
            )
        } else {
            format!("{}/{}x{}", self.count(), self.rows, self.cols)
        }
    }

    /// Reject arrays whose cells disagree with their declared dimensions.
    ///
    /// # Errors
    ///
    /// See [`CellArrayError`].
    pub fn validate(&self) -> Result<(), CellArrayError> {
        if self.mode == CellMode::List
            && !self.cells.is_empty()
            && (self.rows != 1 || self.levels != 1)
        {
            return Err(CellArrayError::ListIsOneRow);
        }
        if self.cells.is_empty() {
            if self.rows == 0 && self.cols == 0 && self.levels == 0 {
                return Ok(());
            }
            // A declared grid with no cells is a slip (the client sent the
            // dims without unrolling) — not a legitimate empty array.
            return Err(CellArrayError::EmptyButDeclared);
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut positions = std::collections::BTreeSet::new();
        for cell in &self.cells {
            if cell.id.trim().is_empty() {
                return Err(CellArrayError::EmptyId);
            }
            if cell.row >= self.rows || cell.col >= self.cols || cell.level >= self.levels {
                return Err(CellArrayError::OutOfBounds(cell.id.clone()));
            }
            if !ids.insert(cell.id.as_str()) {
                return Err(CellArrayError::DuplicateId(cell.id.clone()));
            }
            if !positions.insert((cell.row, cell.col, cell.level)) {
                return Err(CellArrayError::DuplicatePosition(
                    cell.row, cell.col, cell.level,
                ));
            }
        }
        // Every position exactly once (ADR-066): with duplicates already
        // rejected, the count alone says whether one is missing.
        let expected = (self.rows as usize) * (self.cols as usize) * (self.levels as usize);
        if self.cells.len() != expected {
            return Err(CellArrayError::MissingCells {
                expected,
                found: self.cells.len(),
            });
        }
        Ok(())
    }
}

impl Default for CellArray {
    fn default() -> Self {
        Self::none()
    }
}

/// `0 → A`, `25 → Z`, `26 → AA` — spreadsheet column lettering, applied to rows.
fn row_letters(mut index: u32) -> String {
    let mut out = Vec::new();
    loop {
        let rem = index % 26;
        out.push(char::from(b'A' + u8::try_from(rem).unwrap_or(0)));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    out.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::{BodyOffset, Cell, CellArray, CellArrayError};

    #[test]
    fn a_regular_grid_unrolls_with_default_ids() {
        let grid = CellArray::from_dims(2, 2, 1);
        assert_eq!(grid.count(), 4);
        let ids: Vec<&str> = grid.cells.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["A1", "A2", "B1", "B2"]);
        assert_eq!(grid.summary(), "4/2x2");
        grid.validate().expect("generated grids are valid");
    }

    #[test]
    fn stacked_grids_carry_the_level_in_the_id() {
        let stack = CellArray::from_dims(1, 2, 2);
        let ids: Vec<&str> = stack.cells.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["A1-L1", "A1-L2", "A2-L1", "A2-L2"]);
        assert_eq!(stack.summary(), "4/1x2x2");
    }

    #[test]
    fn none_is_the_empty_array_and_round_trips() {
        let none = CellArray::none();
        assert_eq!(none.count(), 0);
        none.validate().expect("empty is valid");
        let json = serde_json::to_string(&none).unwrap();
        let back: CellArray = serde_json::from_str(&json).unwrap();
        assert_eq!(back, none);
    }

    #[test]
    fn a_blocked_position_is_disabled_not_dropped() {
        let mut grid = CellArray::from_dims(2, 2, 1);
        grid.cells[3].enabled = false;
        grid.validate()
            .expect("a disabled cell is a legitimate override");
        assert_eq!(grid.count(), 4);
        assert_eq!(grid.enabled_count(), 3);

        // Dropping the cell instead is what ADR-066 forbids.
        grid.cells.retain(|c| c.id != "B2");
        assert_eq!(
            grid.validate(),
            Err(CellArrayError::MissingCells {
                expected: 4,
                found: 3
            })
        );
    }

    #[test]
    fn cells_never_leave_the_grid_and_old_rows_read_as_enabled() {
        let mut grid = CellArray::from_dims(2, 2, 1);
        grid.cells.push(Cell {
            id: "C1".into(),
            row: 2,
            col: 0,
            level: 0,
            label: None,
            enabled: true,
            direction: None,
            contact_offset: None,
            senses_payload: false,
            payload_ids: Vec::new(),
            body_offset: None,
            transfer_mrad: Vec::new(),
        });
        assert_eq!(
            grid.validate(),
            Err(CellArrayError::OutOfBounds("C1".into()))
        );

        // Rows written before `enabled` existed carry no such key.
        let old: Cell = serde_json::from_str(r#"{"id":"A1","row":0,"col":0,"level":0}"#).unwrap();
        assert!(old.enabled);
    }

    #[test]
    fn a_slot_names_the_payloads_it_takes_and_an_empty_list_stays_out_of_the_json() {
        let mut grid = CellArray::from_dims(1, 1, 1);
        let before = serde_json::to_string(&grid).unwrap();
        assert!(!before.contains("payload_ids"), "{before}");

        let payload = uuid::Uuid::new_v4();
        grid.cells[0].payload_ids = vec![payload];
        let json = serde_json::to_string(&grid).unwrap();
        let back: CellArray = serde_json::from_str(&json).unwrap();
        assert_eq!(back.cells[0].payload_ids, [payload]);

        let old: Cell = serde_json::from_str(r#"{"id":"A1","row":0,"col":0,"level":0}"#).unwrap();
        assert!(old.payload_ids.is_empty());
    }

    /// An array that says nothing of where its slots sit is written as it was before a
    /// cell could say it, so stored arrays and pack hashes do not move.
    #[test]
    fn an_array_that_places_no_slot_is_written_as_before() {
        assert_eq!(
            serde_json::to_string(&CellArray::from_dims(1, 1, 1)).unwrap(),
            r#"{"rows":1,"cols":1,"levels":1,"cells":[{"id":"A1","row":0,"col":0,"level":0,"enabled":true}]}"#
        );
    }

    #[test]
    fn a_slot_says_where_it_sits_and_which_faces_it_is_loaded_through() {
        let mut grid = CellArray::from_dims(1, 2, 1);
        grid.cells[1].body_offset = Some(BodyOffset {
            x_mm: -350,
            y_mm: 0,
            z_mm: 620,
        });
        grid.cells[1].transfer_mrad = vec![1_571, -1_571];
        let json = serde_json::to_value(&grid).unwrap();
        assert_eq!(
            json["cells"][1]["body_offset"],
            serde_json::json!({ "x_mm": -350, "y_mm": 0, "z_mm": 620 })
        );
        assert_eq!(
            json["cells"][1]["transfer_mrad"],
            serde_json::json!([1_571, -1_571])
        );
        let back: CellArray = serde_json::from_value(json).unwrap();
        assert_eq!(back, grid);
    }

    #[test]
    fn duplicates_and_declared_but_empty_are_rejected() {
        let mut grid = CellArray::from_dims(1, 2, 1);
        grid.cells[1].id = "A1".into();
        assert_eq!(
            grid.validate(),
            Err(CellArrayError::DuplicateId("A1".into()))
        );

        let mut grid = CellArray::from_dims(1, 2, 1);
        grid.cells[1].col = 0;
        grid.cells[1].id = "X".into();
        assert_eq!(
            grid.validate(),
            Err(CellArrayError::DuplicatePosition(0, 0, 0))
        );

        let declared = CellArray {
            rows: 1,
            cols: 1,
            levels: 1,
            mode: super::CellMode::Grid,
            cells: Vec::new(),
        };
        assert_eq!(declared.validate(), Err(CellArrayError::EmptyButDeclared));
    }

    /// A list is one row of `P1` … `Pn`, and says so in its JSON.
    #[test]
    fn a_list_is_one_row_of_numbered_cells() {
        let list = CellArray::from_list(3);
        let ids: Vec<&str> = list.cells.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["P1", "P2", "P3"]);
        list.validate().expect("generated lists are valid");
        let json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["mode"], "list");
        let back: CellArray = serde_json::from_value(json).unwrap();
        assert_eq!(back, list);

        let mut two_rows = CellArray::from_dims(2, 2, 1);
        two_rows.mode = super::CellMode::List;
        assert_eq!(two_rows.validate(), Err(CellArrayError::ListIsOneRow));
        CellArray::from_list(0)
            .validate()
            .expect("an empty list is valid");
    }

    /// A grid is what every array meant before the mode existed — its JSON
    /// stays as it was, and old JSON reads as a grid.
    #[test]
    fn a_grid_leaves_the_mode_out_of_its_json() {
        let json = serde_json::to_value(CellArray::from_dims(1, 2, 1)).unwrap();
        assert!(json.get("mode").is_none());
        let old: CellArray = serde_json::from_str(r#"{"rows":0,"cols":0,"levels":0}"#).unwrap();
        assert_eq!(old.mode, super::CellMode::Grid);
    }

    #[test]
    fn row_lettering_wraps_like_a_spreadsheet() {
        assert_eq!(super::row_letters(0), "A");
        assert_eq!(super::row_letters(25), "Z");
        assert_eq!(super::row_letters(26), "AA");
        assert_eq!(super::row_letters(27), "AB");
    }
}
