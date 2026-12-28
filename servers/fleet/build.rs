//! Rebuilds when a migration is added or changed, and refuses a migration with CR line endings.
//!
//! `sqlx::migrate!` embeds the migration files at compile time, and Cargo does not see a new
//! file in that directory on its own: without this, a build after only adding a migration
//! keeps the old list and the new one never runs.
//!
//! sqlx checksums a migration's bytes, and a database refuses to start once an applied
//! migration's checksum changes. The repository stores migrations with LF endings; a copy
//! written with CRLF builds a binary whose checksums no other checkout shares, so the
//! databases it migrates then refuse every other build.

use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=migrations");
    refuse_cr_endings(Path::new("migrations"));
}

/// Fails the build on any `.sql` file in `dir` holding a CR byte.
fn refuse_cr_endings(dir: &Path) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
            .path();
        if path.extension().is_some_and(|ext| ext == "sql") {
            let bytes =
                fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            assert!(
                !bytes.contains(&b'\r'),
                "{} has CR line endings: sqlx checksums the bytes, so this build would not match \
                 the databases other checkouts migrate. Rewrite it with LF endings, as the \
                 repository stores it.",
                path.display()
            );
        }
    }
}
