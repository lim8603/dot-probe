//! The fleet test database, which the ledger suites write to for real.

use probe_fleet_server::ledger::Ledger;

/// The test database URL, or `None` to skip.
///
/// With `PROBE_REQUIRE_DB` set a missing URL fails the test instead: a skip
/// counts as `passed`. The database must end in `_test`, since the suites write.
pub fn database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
             have skipped and reported green"
        );
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    let database = url
        .rsplit('/')
        .next()
        .and_then(|tail| tail.split('?').next())
        .unwrap_or_default();
    assert!(
        database.ends_with("_test"),
        "TEST_FLEET_DATABASE_URL names `{database}`; the suite writes for real, so it must \
         end in `_test`"
    );
    Some(url)
}

/// The test database's ledger with no unfinished order left from anything
/// before and none of this suite's `prefix` rows, with the URL it was reached by.
pub async fn clean_ledger(prefix: &str) -> Option<(String, Ledger)> {
    let url = database_url()?;
    let ledger = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database");
    sqlx::query("DELETE FROM ledger.orders WHERE finished_at IS NULL OR external_id LIKE $1")
        .bind(format!("{prefix}%"))
        .execute(ledger.pool())
        .await
        .expect("close out unfinished rows");
    Some((url, ledger))
}
