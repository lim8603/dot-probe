//! Reading an order: whether it is one at all, and the errors that say why the
//! robot refuses it. See section 6.1.4 of the standard.

use std::collections::HashSet;

use serde_json::Value;

use crate::message::{
    Action, Edge, Ellipse, Error, ErrorLevel, ErrorReference, Header, InstantActions, Node, Order,
};
use crate::roster::RobotConfig;

/// The largest angle an order may give, rad: the text says Pi, the schemas round it
/// up in the fourth place.
const LARGEST_ANGLE: f64 = std::f64::consts::PI + 1e-5;

/// An error the robot reports.
#[must_use]
pub fn error(
    error_type: &'static str,
    error_level: ErrorLevel,
    description: impl Into<String>,
    references: &[(&str, &str)],
) -> Error {
    Error {
        error_type,
        error_references: references
            .iter()
            .map(|(key, value)| ErrorReference {
                reference_key: (*key).to_owned(),
                reference_value: (*value).to_owned(),
            })
            .collect(),
        error_description: description.into(),
        error_level,
    }
}

/// A refusal of the order `id` (its `orderId` and `orderUpdateId`), naming it
/// besides what `references` add.
#[must_use]
pub fn refusal(
    error_type: &'static str,
    description: impl Into<String>,
    (order_id, update_id): (&str, u32),
    references: &[(&str, &str)],
) -> Error {
    let update = update_id.to_string();
    let mut all = vec![("orderId", order_id), ("orderUpdateId", update.as_str())];
    all.extend(references);
    error(error_type, ErrorLevel::Warning, description, &all)
}

/// An order read, with the content a resent one is compared by.
#[derive(Debug)]
pub struct Read {
    pub order: Order,
    pub content: Value,
}

/// Reads the order in `payload`.
///
/// # Errors
/// The `VALIDATION_FAILURE` to report: not JSON of an order's shape, not for this
/// robot, or breaking a rule the standard sets every order.
pub fn read(payload: &[u8], robot: &RobotConfig) -> Result<Read, Error> {
    let failure = |why: String, value: Option<&Value>| {
        let mut references = Vec::new();
        let id = value.and_then(|v| v["orderId"].as_str());
        let update = value.and_then(|v| v["orderUpdateId"].as_u64().map(|u| u.to_string()));
        if let Some(id) = id {
            references.push(("orderId", id));
        }
        if let Some(update) = &update {
            references.push(("orderUpdateId", update));
        }
        error("VALIDATION_FAILURE", ErrorLevel::Warning, why, &references)
    };
    let value: Value = serde_json::from_slice(payload).map_err(|e| failure(e.to_string(), None))?;
    let order = Order::deserialized(&value)
        .and_then(|order| {
            check_header(&order.header, robot)?;
            check_shape(&order)?;
            Ok(order)
        })
        .map_err(|why| failure(why, Some(&value)))?;
    let mut content = value;
    if let Some(fields) = content.as_object_mut() {
        fields.remove("headerId");
        fields.remove("timestamp");
    }
    Ok(Read { order, content })
}

/// Reads the instant actions in `payload`.
///
/// # Errors
/// The error to report: not JSON of the message's shape, or not for this robot.
pub fn read_instant_actions(payload: &[u8], robot: &RobotConfig) -> Result<InstantActions, Error> {
    serde_json::from_slice(payload)
        .map_err(|e| e.to_string())
        .and_then(|value: Value| {
            no_null(&value)?;
            let message: InstantActions =
                serde_json::from_value(value).map_err(|e| e.to_string())?;
            check_header(&message.header, robot)?;
            Ok(message)
        })
        .map_err(|why| {
            error(
                "VALIDATION_FAILURE",
                ErrorLevel::Warning,
                why,
                &[("topic", "instantActions")],
            )
        })
}

impl Order {
    fn deserialized(value: &Value) -> Result<Self, String> {
        no_null(value)?;
        <Self as serde::Deserialize>::deserialize(value).map_err(|e| e.to_string())
    }
}

/// No field of the standard may be null: one with no value is left out.
fn no_null(value: &Value) -> Result<(), String> {
    match value {
        Value::Null => Err("a null: a field without a value is left out".to_owned()),
        Value::Array(all) => all.iter().try_for_each(no_null),
        Value::Object(fields) => fields
            .iter()
            .try_for_each(|(key, v)| no_null(v).map_err(|e| format!("{key}: {e}"))),
        _ => Ok(()),
    }
}

fn check_header(header: &Header, robot: &RobotConfig) -> Result<(), String> {
    if header.version.split('.').next() != Some("3") {
        return Err(format!("version {} is not 3", header.version));
    }
    for (name, said, own) in [
        ("serialNumber", &header.serial_number, &robot.serial_number),
        ("manufacturer", &header.manufacturer, &robot.manufacturer),
    ] {
        if said != own {
            return Err(format!("{name} {said} is not this robot's, {own}"));
        }
    }
    Ok(())
}

/// The rules every order keeps: one node more than edges, their sequence ids in
/// one unbroken row that starts on an even one, the first node released, nothing
/// released after what is not, action ids that tell actions apart, and values in
/// the ranges the standard gives them.
fn check_shape(order: &Order) -> Result<(), String> {
    let (nodes, edges) = (&order.nodes, &order.edges);
    let Some(first) = nodes.first() else {
        return Err("no node".to_owned());
    };
    if edges.len() + 1 != nodes.len() {
        return Err(format!("{} nodes, {} edges", nodes.len(), edges.len()));
    }
    if first.sequence_id % 2 != 0 {
        return Err("the first node's sequenceId is odd".to_owned());
    }
    if !first.released {
        return Err("the first node is not released".to_owned());
    }
    let mut sequence = first.sequence_id;
    let mut released = true;
    for (edge, node) in edges.iter().zip(&nodes[1..]) {
        for (found, now, name) in [
            (edge.sequence_id, edge.released, &edge.edge_id),
            (node.sequence_id, node.released, &node.node_id),
        ] {
            sequence = sequence.checked_add(1).ok_or("sequenceId runs over")?;
            if found != sequence {
                return Err(format!("{name}: sequenceId {found}, not {sequence}"));
            }
            // An edge is released only with the node it ends at, and nothing is
            // after something that is not.
            if now && !released {
                return Err(format!("{name} is released after what is not"));
            }
            released = now;
        }
        if edge.released && !node.released {
            return Err(format!(
                "{} is released without the node it ends at",
                edge.edge_id
            ));
        }
    }
    let mut ids = HashSet::new();
    let actions = nodes
        .iter()
        .flat_map(|n| &n.actions)
        .chain(edges.iter().flat_map(|e| &e.actions));
    if let Some(twice) = actions
        .map(|a: &Action| &a.action_id)
        .find(|id| !ids.insert(*id))
    {
        return Err(format!("two actions have the actionId {twice}"));
    }
    nodes.iter().try_for_each(check_node)?;
    edges.iter().try_for_each(check_edge)
}

fn check_node(node: &Node) -> Result<(), String> {
    let Some(position) = &node.node_position else {
        return Ok(());
    };
    let angle = |v: Option<f64>| v.is_none_or(|v| v.abs() <= LARGEST_ANGLE);
    let ellipse = |e: &Ellipse| e.a >= 0.0 && e.b >= 0.0 && e.theta.abs() <= LARGEST_ANGLE;
    let deviation = position.allowed_deviation_theta;
    if angle(position.theta)
        && angle(deviation)
        && deviation.is_none_or(|v| v >= 0.0)
        && position.allowed_deviation_xy.as_ref().is_none_or(ellipse)
    {
        Ok(())
    } else {
        Err(format!(
            "{}: a value of nodePosition is out of range",
            node.node_id
        ))
    }
}

fn check_edge(edge: &Edge) -> Result<(), String> {
    let above_zero = |v: Option<f64>| v.is_none_or(|v| v > 0.0);
    if above_zero(edge.maximum_speed)
        && above_zero(edge.maximum_rotation_speed)
        && edge.orientation.is_none_or(|v| v.abs() <= LARGEST_ANGLE)
    {
        Ok(())
    } else {
        Err(format!("{}: a value is out of range", edge.edge_id))
    }
}

/// Whether the point `(dx, dy)` m off a node lies in the ellipse the node allows.
#[must_use]
pub fn within(ellipse: Option<&Ellipse>, dx: f64, dy: f64) -> bool {
    ellipse.is_some_and(|e| {
        let (sin, cos) = e.theta.sin_cos();
        let (along, across) = (dx * cos + dy * sin, dy * cos - dx * sin);
        e.a > 0.0 && e.b > 0.0 && (along / e.a).powi(2) + (across / e.b).powi(2) <= 1.0
    })
}
