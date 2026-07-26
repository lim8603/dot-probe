//! Print the `OpenAPI` document to stdout (TASK-058A schema-first contract).
//!
//! ```bash
//! cargo run -p probe-solution-server --bin solution-openapi > servers/solution/openapi.json
//! cd client && npm run gen:api
//! ```

use utoipa::OpenApi as _;

fn main() {
    let json = probe_solution_server::openapi::ApiDoc::openapi()
        .to_pretty_json()
        .expect("serialize OpenAPI document");
    println!("{json}");
}
