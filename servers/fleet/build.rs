//! Rebuilds when a migration is added or changed.
//!
//! `sqlx::migrate!` embeds the migration files at compile time, and Cargo does not see a new
//! file in that directory on its own: without this, a build after only adding a migration
//! keeps the old list and the new one never runs.

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
