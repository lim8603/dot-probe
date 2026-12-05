//! Where each host of a fleet pair keeps its ledger database. See ADR-081 D9.
//!
//! A pair that keeps a database per host names each host's database here. The witness
//! reads them when it has the host of an old primary rejoin it onto the other host's
//! ([`crate::fleet_rejoin`]): this host's URL is the database to rejoin, the other's the
//! one to rejoin onto. How a host's database is stopped, started, rewound and copied is
//! that host's own configuration, not a setting here: a command string handed across
//! would let whoever sets it run anything on the host. See ADR-083.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One host's ledger database, as stored in `fleet_pairs.main_db` / `backup_db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HostDatabase {
    /// A `postgres://` or `postgresql://` URL with an account that may run
    /// `pg_rewind` against it, as the other host reaches it.
    pub url: String,
}

/// Whether `url` names a `PostgreSQL` database by URL (not a key/value conninfo string).
#[must_use]
pub fn is_postgres_url(url: &str) -> bool {
    ["postgres://", "postgresql://"]
        .iter()
        .any(|scheme| url.len() > scheme.len() && url.starts_with(scheme))
}

/// `url` with its password shown as `***`, both in the user info and in a
/// `password=` query parameter.
#[must_use]
pub fn mask_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (before_query, query) = match rest.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (rest, None),
    };
    // The last `@` ends the user info: an unencoded `@` in a password stays hidden.
    let authority_and_path = match before_query.rsplit_once('@') {
        Some((info, host)) => match info.split_once(':') {
            Some((user, _)) => format!("{user}:***@{host}"),
            None => format!("{info}@{host}"),
        },
        None => before_query.to_owned(),
    };
    let mut out = format!("{scheme}://{authority_and_path}");
    if let Some(query) = query {
        let params: Vec<String> = query
            .split('&')
            .map(|p| match p.split_once('=') {
                Some((k, _)) if k.eq_ignore_ascii_case("password") => format!("{k}=***"),
                _ => p.to_owned(),
            })
            .collect();
        out.push('?');
        out.push_str(&params.join("&"));
    }
    out
}

/// Whether `url` shows a password the way [`mask_password`] writes one.
#[must_use]
pub fn shows_a_mask(url: &str) -> bool {
    let (before_query, query) = url.split_once('?').unwrap_or((url, ""));
    before_query
        .rsplit_once('@')
        .is_some_and(|(info, _)| info.ends_with(":***"))
        || query.split('&').any(|p| {
            p.split_once('=')
                .is_some_and(|(k, v)| k.eq_ignore_ascii_case("password") && v == "***")
        })
}

/// Reads a stored database setting; an unreadable one counts as not set. Settings
/// stored with the stop, start, rewind and copy commands this server once sent read
/// as the URL alone.
#[must_use]
pub fn parse_database(value: Option<&serde_json::Value>) -> Option<HostDatabase> {
    value.and_then(|v| serde_json::from_value(v.clone()).ok())
}

#[cfg(test)]
mod tests {
    use super::{is_postgres_url, mask_password, parse_database, shows_a_mask};

    #[test]
    fn the_password_is_masked_in_user_info_and_query() {
        assert_eq!(
            mask_password("postgres://probe:secret@db-a:5432/fleet"),
            "postgres://probe:***@db-a:5432/fleet"
        );
        assert_eq!(
            mask_password("postgresql://probe:p@ss@db-a/fleet?sslmode=require"),
            "postgresql://probe:***@db-a/fleet?sslmode=require"
        );
        assert_eq!(
            mask_password("postgres://db-a/fleet?user=probe&password=secret"),
            "postgres://db-a/fleet?user=probe&password=***"
        );
        assert_eq!(
            mask_password("postgres://probe@db-a/fleet"),
            "postgres://probe@db-a/fleet"
        );
    }

    #[test]
    fn a_masked_password_is_told_from_one_given() {
        for url in [
            "postgres://probe:secret@db-a/fleet",
            "postgresql://probe:p@ss@db-a/fleet?sslmode=require",
            "postgres://db-a/fleet?user=probe&password=secret",
        ] {
            assert!(!shows_a_mask(url), "{url}");
            assert!(shows_a_mask(&mask_password(url)), "{url}");
        }
        assert!(!shows_a_mask("postgres://probe@db-a/fleet"));
    }

    #[test]
    fn only_postgres_urls_pass() {
        assert!(is_postgres_url("postgres://h/db"));
        assert!(is_postgres_url("postgresql://h/db"));
        assert!(!is_postgres_url("host=h dbname=db"));
        assert!(!is_postgres_url("mysql://h/db"));
        assert!(!is_postgres_url("postgres://"));
    }

    #[test]
    fn a_setting_stored_with_commands_reads_as_its_url() {
        let stored = serde_json::json!({
            "url": "postgres://a/ledger",
            "control": { "stop": ["docker", "stop", "db-a"] }
        });
        assert_eq!(
            parse_database(Some(&stored)).map(|d| d.url),
            Some("postgres://a/ledger".to_owned())
        );
    }
}
