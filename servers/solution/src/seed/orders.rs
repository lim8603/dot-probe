//! A seed's orders: the standing rules an upstream system publishes on the
//! site, one per pair of units the process flow joins.
//!
//! A flow step names two kinds of equipment and the payload between them;
//! every unit of the first feeds every unit of the second in the same bay,
//! since a bay is one process line. A rule picks up at
//! the source unit's east-most port and sets down at the destination's
//! west-most, since the flow runs west to east and ports are numbered that way.
//! The robot model that carries the step is the fleet's model whose slot takes
//! the payload, whose handover both ends present, and whose zones hold both
//! units; a step no model carries is left out and reported, never published.
//!
//! How often each rule fires keeps the model's robots busy for a share of the
//! time: with `n` robots, `k` rules and one order taking `d` seconds,
//! `period = k · d / (n · utilization)`. The rules go into the order
//! simulator's schedule file as an upstream system's orders, not into
//! Solution's simulation reservations: once as moves only, and once more with
//! the transfer at each end dictated ([`with_transfers`]). See ADR-093 and
//! ADR-100.

use std::collections::BTreeMap;

use serde::Serialize;

use super::knowledge::{PackIssue, issue};
use super::layout::{Placed, PlacedKind, Site, number};
use super::spec::SiteSpec;

/// One standing rule, in the order simulator's schedule format.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OrderRule {
    /// The source and destination units.
    pub name: String,
    /// A port id the fleet resolves to its contact node.
    pub origin: String,
    pub destination: String,
    /// The payload's name as the solution declares it.
    pub payload_type: String,
    pub period_secs: u64,
    /// Spread around the period either way.
    pub jitter_secs: u64,
    /// The steps the station dictates; none, and the fleet only drives to the
    /// origin and on to the destination (ADR-037). Left out of the file when
    /// empty, so a seed's moves-only schedule keeps its bytes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<OrderStep>,
}

/// One dictated step, by its VDA5050 action name and the port it works.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderStep {
    pub kind: &'static str,
    pub target: String,
}

/// `rules` with each picking its payload up at its origin and setting it down
/// at its destination, rather than only driving there: the same orders at the
/// same pace, the transfers worked at both ports.
#[must_use]
pub fn with_transfers(rules: &[OrderRule]) -> Vec<OrderRule> {
    rules
        .iter()
        .map(|rule| OrderRule {
            steps: vec![
                OrderStep {
                    kind: "pick",
                    target: rule.origin.clone(),
                },
                OrderStep {
                    kind: "drop",
                    target: rule.destination.clone(),
                },
            ],
            ..rule.clone()
        })
        .collect()
}

/// The schedule file the order simulator reads.
#[derive(Debug, Serialize)]
pub struct ScheduleFile {
    pub orders: Vec<OrderRule>,
}

/// How often a model's rules fire.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelLoad {
    pub robot: String,
    pub robots: usize,
    pub rules: usize,
    pub period_secs: u64,
}

/// The rules a seed publishes, how they load each model, and the flow steps
/// left out.
#[derive(Debug)]
pub struct Orders {
    pub rules: Vec<OrderRule>,
    pub loads: Vec<ModelLoad>,
    pub left_out: Vec<String>,
}

/// The order rules of a laid-out site.
///
/// # Errors
/// A flow step and no `order_utilization`, `order_duration` or `order_jitter`
/// value to time its rules by.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "periods of minutes and fleets of a few hundred robots"
)]
pub fn orders(spec: &SiteSpec, site: &Site) -> Result<Orders, Vec<PackIssue>> {
    let mut found = Orders {
        rules: Vec::new(),
        loads: Vec::new(),
        left_out: Vec::new(),
    };
    if spec.flows.is_empty() {
        return Ok(found);
    }
    let mut issues = Vec::new();
    let mut read = |key: &str| {
        let v = spec.values.get(key).and_then(number);
        if v.is_none() {
            issues.push(issue(
                format!("values.{key}"),
                "the order rules need this value",
            ));
        }
        v.unwrap_or_default()
    };
    let utilization = read("order_utilization");
    let duration = read("order_duration");
    let jitter = read("order_jitter");
    if !issues.is_empty() {
        return Err(issues);
    }

    let pairs = join(spec, site, &mut found.left_out);
    let mut rules_of: BTreeMap<&str, usize> = BTreeMap::new();
    for pair in &pairs {
        *rules_of.entry(pair.robot).or_default() += 1;
    }
    let mut period_of: BTreeMap<&str, u64> = BTreeMap::new();
    for model in &site.models {
        let Some(&rules) = rules_of.get(model.robot.as_str()) else {
            continue;
        };
        let busy = model.count as f64 * utilization;
        let period = if busy > 0.0 {
            (rules as f64 * duration / busy).round().max(1.0) as u64
        } else {
            0
        };
        period_of.insert(&model.robot, period);
        found.loads.push(ModelLoad {
            robot: model.robot.clone(),
            robots: model.count,
            rules,
            period_secs: period,
        });
    }
    for pair in pairs {
        let period = period_of.get(pair.robot).copied().unwrap_or(0);
        if period == 0 {
            found.left_out.push(format!(
                "{} -> {}: `{}` has no robot to carry it",
                pair.from.id, pair.to.id, pair.robot
            ));
            continue;
        }
        found.rules.push(OrderRule {
            name: format!("{} -> {}", pair.from.id, pair.to.id),
            origin: pair.origin.to_owned(),
            destination: pair.destination.to_owned(),
            // The payload's pack id, as the bundle names it: no seed in it.
            payload_type: pair.payload.to_string(),
            period_secs: period,
            jitter_secs: (period as f64 * jitter).round() as u64,
            steps: Vec::new(),
        });
    }
    Ok(found)
}

/// Two units the flow joins: the ports a rule runs between, the payload, and
/// the model that carries it.
struct Pair<'a> {
    from: &'a Placed,
    to: &'a Placed,
    origin: &'a str,
    destination: &'a str,
    payload: &'a str,
    robot: &'a str,
}

/// Every pair of units in one bay the flow joins and a model carries, in flow
/// order, then unit order; a step or pair left out says why in `left_out`.
fn join<'a>(spec: &'a SiteSpec, site: &'a Site, left_out: &mut Vec<String>) -> Vec<Pair<'a>> {
    let units = |archetype: &str| -> Vec<&'a Placed> {
        site.equipment
            .iter()
            .filter(|e| e.archetype == archetype)
            .collect()
    };
    let handover = |archetype: &str| spec.equipment.get(archetype).map(|u| u.handover);
    let mut pairs = Vec::new();
    for flow in &spec.flows {
        let carriers: Vec<_> = spec
            .fleet
            .iter()
            .filter(|f| {
                spec.payloads
                    .iter()
                    .any(|p| p.id == flow.payload && p.robots.contains(&f.robot))
                    && handover(&flow.from) == Some(f.handover)
                    && handover(&flow.to) == Some(f.handover)
            })
            .collect();
        let step = format!("{} -> {} ({})", flow.from, flow.to, flow.payload);
        if carriers.is_empty() {
            left_out.push(format!(
                "flow {step}: no model carries the payload with the handover both ends present"
            ));
            continue;
        }
        let (sources, destinations) = (units(&flow.from), units(&flow.to));
        if sources.is_empty() || destinations.is_empty() {
            left_out.push(format!("flow {step}: no unit stands at one end"));
            continue;
        }
        for &from in &sources {
            for &to in destinations.iter().filter(|to| to.bay == from.bay) {
                let works = |zones: &[String]| {
                    zones.is_empty() || (zones.contains(&from.zone) && zones.contains(&to.zone))
                };
                let Some(carrier) = carriers.iter().copied().find(|f| works(&f.zones)) else {
                    left_out.push(format!(
                        "flow {step}: {} -> {} lies outside every carrying model's zones",
                        from.id, to.id
                    ));
                    continue;
                };
                let (Some(origin), Some(destination)) = (from.ports.last(), to.ports.first())
                else {
                    left_out.push(format!(
                        "flow {step}: {} -> {} has a unit without a port",
                        from.id, to.id
                    ));
                    continue;
                };
                pairs.push(Pair {
                    from,
                    to,
                    origin: &origin.id,
                    destination: &destination.id,
                    payload: &flow.payload,
                    robot: &carrier.robot,
                });
            }
        }
    }
    pairs
}

/// How busy an exit is: the set-downs an hour its rules send to its busiest
/// port, and the share of the time a robot holds that port.
#[derive(Debug, Clone, PartialEq)]
pub struct ExitLoad {
    pub exit: String,
    pub per_hour: f64,
    pub utilization: f64,
}

/// The load on every exit of `site` from `rules`, a robot holding a port
/// `port_time` seconds per set-down: each rule sets down once a period.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    reason = "periods of minutes and a few hundred rules"
)]
pub fn exit_loads(site: &Site, rules: &[OrderRule], port_time: f64) -> Vec<ExitLoad> {
    site.equipment
        .iter()
        .filter(|e| e.kind == PlacedKind::Exit)
        .map(|e| {
            let per_hour = e
                .ports
                .iter()
                .map(|port| {
                    rules
                        .iter()
                        .filter(|r| r.destination == port.id && r.period_secs > 0)
                        .map(|r| 3600.0 / r.period_secs as f64)
                        .sum::<f64>()
                })
                .fold(0.0, f64::max);
            ExitLoad {
                exit: e.id.clone(),
                per_hour,
                utilization: per_hour * port_time / 3600.0,
            }
        })
        .collect()
}
