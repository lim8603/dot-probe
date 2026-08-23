//! Print the Fleet realtime-channel `OpenAPI` document to stdout (ADR-025).
//!
//! ```bash
//! cargo run -p probe-fleet-server --bin fleet-openapi > servers/fleet/openapi.json
//! cd client && npm run gen:api:fleet
//! ```

use utoipa::OpenApi as _;

// A failed serialization should leave a non-zero exit status and an empty
// document, not a panic message that a shell redirect would happily write into
// `openapi.json` (RSK-014 (3) / TASK-140).
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let json = probe_fleet_server::openapi::ApiDoc::openapi().to_pretty_json()?;
    println!("{json}");
    Ok(())
}
