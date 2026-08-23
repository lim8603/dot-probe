//! Print the `OpenAPI` document to stdout (TASK-058A schema-first contract).
//!
//! ```bash
//! cargo run -p probe-solution-server --bin solution-openapi > servers/solution/openapi.json
//! cd client && npm run gen:api
//! ```

use utoipa::OpenApi as _;

// A failed serialization should leave a non-zero exit status and an empty
// document, not a panic message that a shell redirect would happily write into
// `openapi.json` (RSK-014 (3) / TASK-140).
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let json = probe_solution_server::openapi::ApiDoc::openapi().to_pretty_json()?;
    println!("{json}");
    Ok(())
}
