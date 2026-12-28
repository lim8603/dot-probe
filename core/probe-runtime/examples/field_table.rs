//! Prints the safety-field lengths a model's scanner must be drawn with.
//!
//! For every `[[safety_fields.sets]]` entry: the protective field drawn, the one the
//! set's top speed needs and the speed the drawn one allows, then each warning field's
//! outer boundary and the speed inside it. A fast forward set also shows how much longer
//! its protective field is drawn than the rung below's top speed needs: the excess the
//! robot still carries the moment it changes down. A model the robot would refuse is
//! printed all the same, with the reason, so the drawing can be fixed; its warning fields
//! are then those of the set alone, without the forward ladder's look-ahead fields and
//! floors.
//!
//! With `--excess <m>` it also prints the forward ladder that excess splits the model's
//! fast forward speeds into: from the forward set's top, each rung as fast as the
//! protective field the rung below needs, lengthened by the excess, still stops in time.
//! See ADR-079 Am.15.
//!
//! ```text
//! cargo run -p probe-runtime --example field_table -- <model.toml> [--excess <m>]
//! ```

use probe_robot::{FieldSetConfig, FieldSizing};
use probe_runtime::config::{FieldSetSection, ModelConfig};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: field_table <model.toml> [--excess <m>]");
        std::process::exit(2);
    };
    let excess = args.iter().position(|a| a == "--excess").map(|i| {
        match args.get(i + 1).and_then(|v| v.parse::<f64>().ok()) {
            Some(e) if e.is_finite() && e > 0.0 => e,
            _ => {
                eprintln!("--excess needs a length above 0, m");
                std::process::exit(2);
            }
        }
    });
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(2);
    });
    // Parsed without the start-up checks, so a refused model still prints.
    let config: ModelConfig = toml::from_str(&text).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(2);
    });
    let Some(section) = &config.safety_fields else {
        println!("{path}: no [safety_fields]");
        return;
    };
    let sizing = FieldSizing::from(section.sizing);
    if let Err(e) = sizing.validate() {
        eprintln!("{path}: [safety_fields.sizing] {e}");
        std::process::exit(1);
    }
    let resolved = config.field_sets();

    println!(
        "model {} — lengths along the travel direction",
        config.robot.name
    );
    println!("speed guard: {:?}", section.speed_guard);
    let forward_top = section
        .sets
        .iter()
        .find(|set| set.situations.iter().any(|s| s == "forward"))
        .map(|set| set.max_speed_mps);
    let mut fast: Vec<&FieldSetSection> = section
        .sets
        .iter()
        .filter(|set| set.situations.iter().any(|s| s == "forward_fast"))
        .collect();
    fast.sort_by(|a, b| a.max_speed_mps.total_cmp(&b.max_speed_mps));
    let sets = resolved.as_ref().ok().and_then(Option::as_ref);
    for set in &section.sets {
        let below = fast
            .iter()
            .position(|s| s.id == set.id)
            .and_then(|i| match i {
                0 => forward_top,
                i => Some(fast[i - 1].max_speed_mps),
            });
        print_set(set, below, sets, &sizing);
    }
    if let (Some(excess), Some(from), Some(top)) = (
        excess,
        forward_top,
        fast.last().map(|set| set.max_speed_mps),
    ) {
        print_ladder(excess, from, top, &sizing);
    }

    if let Err(e) = resolved {
        println!();
        println!("the robot refuses this model: {e}");
        std::process::exit(1);
    }
}

/// One set's fields: the plan the robot resolved for it when it accepts the model, else
/// the set's own; `below` is the top speed of the forward rung below a fast one.
fn print_set(
    set: &FieldSetSection,
    below: Option<f64>,
    sets: Option<&FieldSetConfig>,
    sizing: &FieldSizing,
) {
    let plan = sets
        .and_then(|sets| sets.plan(set.id).cloned())
        .unwrap_or_else(|| sizing.warning_plan(set.max_speed_mps, set.protective_m));
    let needs = sizing.protective_length(set.max_speed_mps);
    let allowed = sizing.max_speed_for(set.protective_m);
    let verdict = if set.max_speed_mps > allowed {
        "TOO FAST"
    } else {
        "ok"
    };
    println!();
    println!(
        "set {} ({}) — top speed {:.3} m/s",
        set.id,
        set.situations.join(", "),
        set.max_speed_mps
    );
    println!(
        "  protective  drawn {:.3} m · needs {:.3} m · allows {:.3} m/s · {verdict}",
        set.protective_m, needs, allowed
    );
    if let Some(below) = below {
        println!(
            "  changing down at {below:.3} m/s it carries {:.3} m more than that speed needs",
            set.protective_m - sizing.protective_length(below)
        );
    }
    for (i, bound) in plan.bounds_m.iter().enumerate() {
        println!(
            "  warning {:>2}  out to {:.3} m · {:.3} m/s inside",
            i + 1,
            bound,
            plan.speed_inside(i + 1)
        );
    }
    if plan.warnings() == 0 {
        println!("  no warning field: the protective field alone stops it");
    }
}

/// The forward ladder `excess` (m) splits `from..=top` (m/s) into.
fn print_ladder(excess: f64, from: f64, top: f64, sizing: &FieldSizing) {
    println!();
    println!("forward ladder for an excess of {excess:.3} m (top speed · protective needed):");
    let mut speed = from;
    println!(
        "  {speed:.3} m/s · {:.3} m (forward)",
        sizing.protective_length(speed)
    );
    while speed < top {
        let next = sizing
            .max_speed_for(sizing.protective_length(speed) + excess)
            .min(top);
        if next <= speed {
            break;
        }
        speed = next;
        println!(
            "  {speed:.3} m/s · {:.3} m",
            sizing.protective_length(speed)
        );
    }
}
