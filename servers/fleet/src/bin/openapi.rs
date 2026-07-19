//! Print the Fleet realtime-channel `OpenAPI` document to stdout (ADR-025).
//!
//! ```bash
//! cargo run -p probe-fleet-server --bin fleet-openapi > servers/fleet/openapi.json
//! cd client && npm run gen:api:fleet
//! ```

use utoipa::OpenApi as _;

fn main() {
    let json = probe_fleet_server::openapi::ApiDoc::openapi()
        .to_pretty_json()
        .expect("serialize OpenAPI document");
    println!("{json}");
}
