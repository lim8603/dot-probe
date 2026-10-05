//! Prints the safety-field lengths a model's scanner must be drawn with.
//!
//! For every `[[safety_fields.sets]]` entry: the protective field drawn, the one the
//! set's top speed needs and the speed the drawn one allows, then each warning field's
//! outer boundary and the speed inside it. A model the robot would refuse is printed
//! all the same, with the reason, so the drawing can be fixed. See ADR-079.
//!
//! ```text
//! cargo run -p probe-runtime --example field_table -- <model.toml>
//! ```

use probe_robot::FieldSizing;
use probe_runtime::config::ModelConfig;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: field_table <model.toml>");
        std::process::exit(2);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(2);
        }
    };
    // Parsed without the start-up checks, so a refused model still prints.
    let config: ModelConfig = match toml::from_str(&text) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(2);
        }
    };
    let Some(section) = &config.safety_fields else {
        println!("{path}: no [safety_fields]");
        return;
    };
    let sizing = FieldSizing::from(section.sizing);
    if let Err(e) = sizing.validate() {
        eprintln!("{path}: [safety_fields.sizing] {e}");
        std::process::exit(1);
    }

    println!(
        "model {} — lengths along the travel direction",
        config.robot.name
    );
    println!("speed guard: {:?}", section.speed_guard);
    for set in &section.sets {
        let plan = sizing.warning_plan(set.max_speed_mps, set.protective_m);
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

    if let Err(e) = config.field_sets() {
        println!();
        println!("the robot refuses this model: {e}");
        std::process::exit(1);
    }
}
