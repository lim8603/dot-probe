//! Server-side list contract — pagination / sort / filter + optimistic locking
//! (`ui_spec` §7.4).
//!
//! Every list endpoint accepts `?page=0&page_size=20&sort=field:asc&filter[f]=v`
//! and returns a [`Paged`] envelope. Sort and filter fields are validated
//! against a per-entity whitelist ([`ListSpec`]) — unknown fields are a 400, so
//! typos surface instead of silently returning unfiltered data. Column names
//! interpolated into SQL only ever come from those `&'static` whitelists, and
//! exact filters are typed ([`ExactKind`]) so uuid/bool values bind natively
//! (an uppercase UUID matches; a malformed one is a 400, not a silent empty
//! result).
//!
//! A list holding seeded rows also takes `filter[name_in]` beside
//! `filter[name]`: the English names of the seeded rows whose label in the
//! viewer's language matches the search, which the search then matches too. A
//! seeded row is stored in English and shown by its locale label, so the
//! stored name alone would hide it from a search in another language. See
//! ADR-076.
//!
//! Optimistic locking: `GET /{id}` (and update responses) carry an `ETag`
//! derived from `updated_at` micros — or from the `version` counter where the
//! table has one. Writes enforce `If-Match` **atomically**: the parsed
//! expectation becomes a predicate inside the `UPDATE`/`DELETE` itself
//! (`AND updated_at = $n` / `AND version = $n`), so there is no check-then-act
//! window. A zero-row write is disambiguated afterwards via [`stale_or_missing`]
//! (row exists ⇒ 412, gone ⇒ 404).

use std::collections::HashMap;

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::postgres::PgRow;
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

/// Default page size when the query string does not specify one.
pub const DEFAULT_PAGE_SIZE: i64 = 20;
/// Upper bound on `page_size` — larger requests are clamped, not rejected.
pub const MAX_PAGE_SIZE: i64 = 100;

/// Paged list envelope (`ui_spec` §7.4). Field names are the wire contract the
/// client's `Paged<T>` type mirrors — guarded by `envelope_field_names` below.
#[derive(Debug, Serialize)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

/// Parsed list-query parameters.
#[derive(Debug, Default)]
pub struct PageParams {
    /// 0-based page index.
    pub page: i64,
    pub page_size: i64,
    /// `(column, ascending)` — validated against the entity's [`ListSpec`]
    /// whitelist inside [`fetch_page`], not at parse time.
    pub sort: Option<(String, bool)>,
    /// `filter[key]=value` pairs in query-string order.
    pub filters: Vec<(String, String)>,
}

impl PageParams {
    /// Parse from the raw query map (`Query<HashMap<String, String>>`).
    ///
    /// # Errors
    ///
    /// Returns 400 for non-numeric `page`/`page_size` or a malformed `sort`.
    pub fn from_query(raw: &HashMap<String, String>) -> ApiResult<Self> {
        let parse_num = |key: &str| -> ApiResult<Option<i64>> {
            match raw.get(key) {
                None => Ok(None),
                Some(v) => v
                    .parse::<i64>()
                    .map(Some)
                    .map_err(|_| ApiError::BadRequest(format!("invalid {key}: {v}"))),
            }
        };
        let page = parse_num("page")?.unwrap_or(0).max(0);
        let page_size = parse_num("page_size")?
            .unwrap_or(DEFAULT_PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);

        let sort = match raw.get("sort").map(String::as_str) {
            None | Some("") => None,
            Some(spec) => {
                let (field, dir) = spec.split_once(':').unwrap_or((spec, "asc"));
                let ascending = match dir {
                    "asc" => true,
                    "desc" => false,
                    other => {
                        return Err(ApiError::BadRequest(format!(
                            "invalid sort direction: {other} (expected asc|desc)"
                        )));
                    }
                };
                Some((field.to_owned(), ascending))
            }
        };

        let mut filters: Vec<(String, String)> = raw
            .iter()
            .filter_map(|(k, v)| {
                let key = k.strip_prefix("filter[")?.strip_suffix(']')?;
                Some((key.to_owned(), v.clone()))
            })
            .collect();
        // HashMap iteration order is unstable — keep binds deterministic.
        filters.sort();

        Ok(Self {
            page,
            page_size,
            sort,
            filters,
        })
    }
}

/// Column type of an exact-match filter — the value is parsed and bound
/// natively so comparisons follow column semantics, not string rendering.
#[derive(Debug, Clone, Copy)]
pub enum ExactKind {
    /// `column = $v` on a text column.
    Text,
    /// `column = $v::uuid` — value must parse as a UUID (400 otherwise).
    Uuid,
    /// `column = $v::bool` — accepts `true`/`false` case-insensitively.
    Bool,
}

/// Per-entity list contract: table name + whitelists.
///
/// All column strings are `&'static` literals owned by the entity module —
/// they are the only values ever interpolated into SQL text (values themselves
/// are bound).
pub struct ListSpec {
    pub table: &'static str,
    /// Columns accepted in `sort=` (in addition to the `created_at` default).
    pub sortable: &'static [&'static str],
    /// `filter[key]` compared with a typed equality bind.
    pub filter_exact: &'static [(&'static str, ExactKind)],
    /// `filter[key]` compared with `column ILIKE '%v%'` (text columns only).
    pub filter_like: &'static [&'static str],
}

/// `filter[name_in]` — a JSON array of seeded names `filter[name]` also matches.
const SEEDED_NAMES_KEY: &str = "name_in";

impl ListSpec {
    /// A list holds seeded rows when it filters on `is_system` and searches by `name`.
    fn holds_seeded_rows(&self) -> bool {
        self.filter_like.contains(&"name")
            && self
                .filter_exact
                .iter()
                .any(|(col, kind)| *col == "is_system" && matches!(kind, ExactKind::Bool))
    }

    /// The seeded names `filter[name_in]` adds to the name search, if given.
    fn seeded_names(&self, params: &PageParams) -> ApiResult<Option<Vec<String>>> {
        let Some((_, raw)) = params.filters.iter().find(|(k, _)| k == SEEDED_NAMES_KEY) else {
            return Ok(None);
        };
        if !self.holds_seeded_rows() {
            return Err(ApiError::BadRequest(format!(
                "unknown filter field: {SEEDED_NAMES_KEY}"
            )));
        }
        if !params.filters.iter().any(|(k, _)| k == "name") {
            return Err(ApiError::BadRequest(format!(
                "filter[{SEEDED_NAMES_KEY}] widens filter[name] and is not given without it"
            )));
        }
        serde_json::from_str(raw).map(Some).map_err(|_| {
            ApiError::BadRequest(format!(
                "filter[{SEEDED_NAMES_KEY}] must be a JSON array of names: {raw}"
            ))
        })
    }

    fn push_where(
        &self,
        qb: &mut QueryBuilder<'_, Postgres>,
        params: &PageParams,
        scope: Option<(&'static str, Uuid)>,
    ) -> ApiResult<()> {
        let seeded_names = self.seeded_names(params)?;
        let mut first = true;
        let mut sep = |qb: &mut QueryBuilder<'_, Postgres>| {
            qb.push(if first { " WHERE " } else { " AND " });
            first = false;
        };
        if let Some((col, id)) = scope {
            sep(qb);
            qb.push(col).push(" = ").push_bind(id);
        }
        for (key, value) in &params.filters {
            if key == SEEDED_NAMES_KEY {
                // Read above and joined to the name search below.
                continue;
            }
            // Resolve against the whitelist to get the &'static column name —
            // never interpolate the user-supplied key itself.
            if let Some((col, kind)) = self.filter_exact.iter().find(|(c, _)| *c == key.as_str()) {
                sep(qb);
                qb.push(*col).push(" = ");
                match kind {
                    ExactKind::Text => {
                        qb.push_bind(value.clone());
                    }
                    ExactKind::Uuid => {
                        let parsed = Uuid::parse_str(value).map_err(|_| {
                            ApiError::BadRequest(format!("invalid uuid for filter[{key}]: {value}"))
                        })?;
                        qb.push_bind(parsed);
                    }
                    ExactKind::Bool => {
                        let parsed = if value.eq_ignore_ascii_case("true") {
                            true
                        } else if value.eq_ignore_ascii_case("false") {
                            false
                        } else {
                            return Err(ApiError::BadRequest(format!(
                                "invalid bool for filter[{key}]: {value}"
                            )));
                        };
                        qb.push_bind(parsed);
                    }
                }
            } else if let Some(col) = self.filter_like.iter().find(|c| **c == key.as_str()) {
                sep(qb);
                let pattern = format!("%{}%", escape_like(value));
                match seeded_names.as_ref().filter(|_| *col == "name") {
                    Some(names) => {
                        qb.push("(name ILIKE ")
                            .push_bind(pattern)
                            .push(" OR (is_system AND name = ANY(")
                            .push_bind(names.clone())
                            .push(")))");
                    }
                    None => {
                        qb.push(*col).push(" ILIKE ").push_bind(pattern);
                    }
                }
            } else {
                return Err(ApiError::BadRequest(format!("unknown filter field: {key}")));
            }
        }
        Ok(())
    }

    /// The whitelisted column `sort=` asks for and whether ascending, or `None`
    /// for the default order.
    fn sort_column(&self, params: &PageParams) -> ApiResult<Option<(&'static str, bool)>> {
        let Some((field, ascending)) = &params.sort else {
            return Ok(None);
        };
        let col = if *field == "created_at" {
            "created_at"
        } else {
            self.sortable
                .iter()
                .find(|c| **c == field.as_str())
                .copied()
                .ok_or_else(|| ApiError::BadRequest(format!("unknown sort field: {field}")))?
        };
        Ok(Some((col, *ascending)))
    }
}

/// The collation text columns sort in: digits by their value. Created by
/// migration 0007.
const NATURAL_COLLATION: &str = "probe_natural";

/// The `ORDER BY` clause for `sort`, text columns in [`NATURAL_COLLATION`].
///
/// The default order is `created_at`; `id` breaks ties so pages are stable
/// under equal values. A collation applies to text only: on a timestamp, a
/// number or a uuid the database refuses it, hence `text`.
fn order_clause(sort: Option<(&'static str, bool)>, text: bool) -> String {
    let Some((col, ascending)) = sort else {
        return " ORDER BY created_at ASC, id ASC".to_owned();
    };
    let dir = if ascending { "ASC" } else { "DESC" };
    if text {
        format!(" ORDER BY {col} COLLATE {NATURAL_COLLATION} {dir}, id ASC")
    } else {
        format!(" ORDER BY {col} {dir}, id ASC")
    }
}

/// Which `(table, column)` pairs are text, as the catalogue answered once.
static TEXT_COLUMNS: std::sync::LazyLock<
    std::sync::Mutex<HashMap<(&'static str, &'static str), bool>>,
> = std::sync::LazyLock::new(Default::default);

/// Whether `col` of `table` (a table or a view) holds text, read from the
/// catalogue and remembered: the whitelists name columns, not their types,
/// and a type written beside each would drift from the schema.
async fn is_text(pool: &PgPool, table: &'static str, col: &'static str) -> ApiResult<bool> {
    let known = TEXT_COLUMNS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&(table, col))
        .copied();
    if let Some(text) = known {
        return Ok(text);
    }
    let bare = table.rsplit('.').next().unwrap_or(table);
    let text: bool = sqlx::query_scalar(
        "SELECT COALESCE(bool_or(data_type IN ('text', 'character varying', 'character')), false) \
         FROM information_schema.columns \
         WHERE table_schema = ANY (current_schemas(false)) AND table_name = $1 AND column_name = $2",
    )
    .bind(bare)
    .bind(col)
    .fetch_one(pool)
    .await?;
    TEXT_COLUMNS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert((table, col), text);
    Ok(text)
}

/// Run the whitelisted count + select pair and wrap the rows in a [`Paged`].
///
/// `scope` prepends a fixed `col = uuid` condition for nested lists (e.g.
/// promotion gates of one solution).
///
/// # Errors
///
/// 400 on unknown sort/filter fields, malformed typed filter values, or a
/// `page` too large to address; otherwise database errors.
pub async fn fetch_page<T>(
    pool: &PgPool,
    spec: &ListSpec,
    params: &PageParams,
    scope: Option<(&'static str, Uuid)>,
) -> ApiResult<Paged<T>>
where
    T: for<'r> FromRow<'r, PgRow> + Send + Unpin,
{
    // A hostile `page` near i64::MAX would overflow the OFFSET multiplication
    // (debug panic / negative OFFSET → 500 in release) — reject it as a 400.
    let offset = params
        .page
        .checked_mul(params.page_size)
        .ok_or_else(|| ApiError::BadRequest(format!("page out of range: {}", params.page)))?;

    let sort = spec.sort_column(params)?;
    let text = match sort {
        Some((col, _)) => is_text(pool, spec.table, col).await?,
        None => false,
    };

    let mut count_qb = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM ");
    count_qb.push(spec.table);
    spec.push_where(&mut count_qb, params, scope)?;
    let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Postgres>::new("SELECT * FROM ");
    qb.push(spec.table);
    spec.push_where(&mut qb, params, scope)?;
    qb.push(order_clause(sort, text));
    qb.push(" LIMIT ")
        .push_bind(params.page_size)
        .push(" OFFSET ")
        .push_bind(offset);
    let items: Vec<T> = qb.build_query_as().fetch_all(pool).await?;

    Ok(Paged {
        items,
        page: params.page,
        page_size: params.page_size,
        total,
    })
}

/// Escape `%`/`_`/`\` so a filter value matches literally inside `ILIKE`.
fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Strong `ETag` for a row, derived from `updated_at` (microsecond precision —
/// matches `PostgreSQL` `timestamptz` resolution).
#[must_use]
pub fn etag_for(updated_at: &DateTime<Utc>) -> String {
    format!("\"{}\"", updated_at.timestamp_micros())
}

/// Strong `ETag` for a row that carries a `version` optimistic-lock counter —
/// exact and monotonic, immune to same-microsecond timestamp collisions.
#[must_use]
pub fn etag_for_version(version: i32) -> String {
    format!("\"{version}\"")
}

/// Serialize `body` with an `ETag` header from `updated_at`.
pub fn json_with_etag<T: Serialize>(updated_at: DateTime<Utc>, body: T) -> Response {
    json_with_etag_value(&etag_for(&updated_at), body)
}

/// Serialize `body` with an `ETag` header from a `version` counter.
pub fn json_with_version_etag<T: Serialize>(version: i32, body: T) -> Response {
    json_with_etag_value(&etag_for_version(version), body)
}

fn json_with_etag_value<T: Serialize>(etag: &str, body: T) -> Response {
    let mut response = Json(body).into_response();
    if let Ok(value) = HeaderValue::from_str(etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
    response
}

/// Parse the raw numeric token out of an `If-Match` header.
///
/// `None` = header absent or `*` (unconditional write, backwards compatible).
/// The token is the quoted integer our `ETags` carry; comma-separated `ETag` lists
/// (RFC 7232) are not supported — the in-repo client always sends the single
/// server-issued `ETag` verbatim.
///
/// # Errors
///
/// 400 on an unreadable header; 412 on a token that cannot be our `ETag` (it can
/// never match any row).
fn parse_if_match_token(headers: &HeaderMap) -> ApiResult<Option<i64>> {
    let Some(value) = headers.get(header::IF_MATCH) else {
        return Ok(None);
    };
    let raw = value
        .to_str()
        .map_err(|_| ApiError::BadRequest("unreadable If-Match header".to_owned()))?
        .trim();
    if raw == "*" {
        return Ok(None);
    }
    raw.trim_start_matches("W/")
        .trim_matches('"')
        .parse::<i64>()
        .map(Some)
        .map_err(|_| ApiError::PreconditionFailed)
}

/// `If-Match` expectation for tables whose `ETag` derives from `updated_at`.
/// Bind the result as an optional predicate:
/// `AND ($n::timestamptz IS NULL OR updated_at = $n)`.
///
/// # Errors
///
/// 400 on an unreadable header, 412 on a token that matches no possible row.
pub fn expected_updated_at(headers: &HeaderMap) -> ApiResult<Option<DateTime<Utc>>> {
    match parse_if_match_token(headers)? {
        None => Ok(None),
        Some(micros) => DateTime::<Utc>::from_timestamp_micros(micros)
            .map(Some)
            .ok_or(ApiError::PreconditionFailed),
    }
}

/// `If-Match` expectation for tables whose `ETag` derives from `version`.
/// Bind as `AND ($n::integer IS NULL OR version = $n)`.
///
/// # Errors
///
/// 400 on an unreadable header, 412 on a token that matches no possible row.
pub fn expected_version(headers: &HeaderMap) -> ApiResult<Option<i32>> {
    match parse_if_match_token(headers)? {
        None => Ok(None),
        Some(token) => i32::try_from(token)
            .map(Some)
            .map_err(|_| ApiError::PreconditionFailed),
    }
}

/// Disambiguate a zero-row conditional write: the row still exists ⇒ the
/// `If-Match` predicate failed (412); the row is gone ⇒ 404. `table` must be a
/// `&'static` literal from the entity module.
///
/// A caller inside a transaction passes the transaction's connection, never the
/// pool: asking the pool for a second connection while holding one waits for the
/// acquire timeout on a pool of one, and the 412 turns into a 500.
pub async fn stale_or_missing<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    table: &'static str,
    id: Uuid,
) -> ApiError {
    let exists: Result<Option<i32>, sqlx::Error> =
        sqlx::query_scalar(&format!("SELECT 1 FROM {table} WHERE id = $1"))
            .bind(id)
            .fetch_optional(executor)
            .await;
    match exists {
        Ok(Some(_)) => ApiError::PreconditionFailed,
        Ok(None) => ApiError::NotFound,
        Err(err) => err.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn headers_with_if_match(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::IF_MATCH, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn defaults_apply_when_query_is_empty() {
        let params = PageParams::from_query(&HashMap::new()).unwrap();
        assert_eq!(params.page, 0);
        assert_eq!(params.page_size, DEFAULT_PAGE_SIZE);
        assert!(params.sort.is_none());
        assert!(params.filters.is_empty());
    }

    #[test]
    fn page_size_is_clamped_and_page_floor_is_zero() {
        let params =
            PageParams::from_query(&query(&[("page", "-3"), ("page_size", "5000")])).unwrap();
        assert_eq!(params.page, 0);
        assert_eq!(params.page_size, MAX_PAGE_SIZE);
    }

    #[test]
    fn sort_parses_field_and_direction() {
        let params = PageParams::from_query(&query(&[("sort", "name:desc")])).unwrap();
        assert_eq!(params.sort, Some(("name".to_owned(), false)));
        // Bare field defaults to ascending.
        let params = PageParams::from_query(&query(&[("sort", "name")])).unwrap();
        assert_eq!(params.sort, Some(("name".to_owned(), true)));
        assert!(PageParams::from_query(&query(&[("sort", "name:sideways")])).is_err());
    }

    #[test]
    fn filters_are_extracted_and_sorted() {
        let params = PageParams::from_query(&query(&[
            ("filter[state]", "Active"),
            ("filter[name]", "amr"),
            ("other", "ignored"),
        ]))
        .unwrap();
        assert_eq!(
            params.filters,
            vec![
                ("name".to_owned(), "amr".to_owned()),
                ("state".to_owned(), "Active".to_owned())
            ]
        );
    }

    #[test]
    fn non_numeric_page_is_rejected() {
        assert!(PageParams::from_query(&query(&[("page", "abc")])).is_err());
    }

    const TEST_SPEC: ListSpec = ListSpec {
        table: "t",
        sortable: &["name"],
        filter_exact: &[
            ("state", ExactKind::Text),
            ("model_id", ExactKind::Uuid),
            ("active", ExactKind::Bool),
        ],
        filter_like: &["name"],
    };

    #[test]
    fn unknown_sort_and_filter_fields_are_rejected() {
        let bad_sort = PageParams {
            sort: Some(("evil; DROP TABLE".to_owned(), true)),
            ..PageParams::default()
        };
        assert!(TEST_SPEC.sort_column(&bad_sort).is_err());

        let mut qb = QueryBuilder::<Postgres>::new("SELECT 1 FROM t");
        let bad_filter = PageParams {
            filters: vec![("nope".to_owned(), "x".to_owned())],
            ..PageParams::default()
        };
        assert!(TEST_SPEC.push_where(&mut qb, &bad_filter, None).is_err());
    }

    /// Text sorts in the natural collation, anything else as it is, and `id`
    /// breaks ties either way.
    #[test]
    fn only_text_sorts_in_the_natural_collation() {
        assert_eq!(
            order_clause(Some(("name", true)), true),
            " ORDER BY name COLLATE probe_natural ASC, id ASC"
        );
        assert_eq!(
            order_clause(Some(("updated_at", false)), false),
            " ORDER BY updated_at DESC, id ASC"
        );
        assert_eq!(
            order_clause(None, false),
            " ORDER BY created_at ASC, id ASC"
        );
    }

    /// Typed exact filters: malformed uuid/bool values are a 400 instead of a
    /// silent string mismatch; valid ones (any case) bind.
    #[test]
    fn typed_filter_values_are_validated() {
        let try_filter = |key: &str, value: &str| {
            let mut qb = QueryBuilder::<Postgres>::new("SELECT 1 FROM t");
            let params = PageParams {
                filters: vec![(key.to_owned(), value.to_owned())],
                ..PageParams::default()
            };
            TEST_SPEC.push_where(&mut qb, &params, None)
        };
        assert!(try_filter("model_id", "550E8400-E29B-41D4-A716-446655440000").is_ok());
        assert!(try_filter("model_id", "not-a-uuid").is_err());
        assert!(try_filter("active", "TRUE").is_ok());
        assert!(try_filter("active", "yes").is_err());
        assert!(try_filter("state", "Active").is_ok());
    }

    const SEEDED_SPEC: ListSpec = ListSpec {
        table: "t",
        sortable: &["name"],
        filter_exact: &[("is_system", ExactKind::Bool)],
        filter_like: &["name"],
    };

    fn seeded_where(spec: &ListSpec, filters: &[(&str, &str)]) -> ApiResult<String> {
        let mut qb = QueryBuilder::<Postgres>::new("SELECT 1 FROM t");
        let params = PageParams {
            filters: filters
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..PageParams::default()
        };
        spec.push_where(&mut qb, &params, None)?;
        Ok(qb.sql().to_owned())
    }

    /// `filter[name_in]` joins the name search with an OR limited to seeded
    /// rows; a list without seeded rows, a missing `filter[name]` or a value
    /// that is not a JSON array of names is a 400.
    #[test]
    fn seeded_names_widen_the_name_search() {
        let sql = seeded_where(
            &SEEDED_SPEC,
            &[
                ("name", "label"),
                ("name_in", r#"["Probe standard transfer IR"]"#),
            ],
        )
        .unwrap();
        assert!(
            sql.ends_with(" WHERE (name ILIKE $1 OR (is_system AND name = ANY($2)))"),
            "{sql}"
        );
        let sql = seeded_where(&SEEDED_SPEC, &[("name", "amr")]).unwrap();
        assert!(sql.ends_with(" WHERE name ILIKE $1"), "{sql}");

        assert!(seeded_where(&TEST_SPEC, &[("name", "a"), ("name_in", "[]")]).is_err());
        assert!(seeded_where(&SEEDED_SPEC, &[("name_in", r#"["a"]"#)]).is_err());
        assert!(seeded_where(&SEEDED_SPEC, &[("name", "a"), ("name_in", "a")]).is_err());
    }

    /// A page value near `i64::MAX` must be rejected, not overflow the OFFSET.
    #[test]
    fn oversized_page_offset_is_rejected() {
        let params = PageParams {
            page: i64::MAX / 2,
            page_size: MAX_PAGE_SIZE,
            ..PageParams::default()
        };
        assert!(params.page.checked_mul(params.page_size).is_none());
    }

    #[test]
    fn like_values_are_escaped() {
        assert_eq!(escape_like("50%_a\\b"), "50\\%\\_a\\\\b");
    }

    /// The envelope's field names are the wire contract the client mirrors in
    /// `Paged<T>` — renaming one is a breaking change caught here.
    #[test]
    fn envelope_field_names() {
        let json = serde_json::to_value(Paged::<u8> {
            items: vec![],
            page: 0,
            page_size: 20,
            total: 0,
        })
        .unwrap();
        let keys: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["items", "page", "page_size", "total"]);
    }

    #[test]
    fn etag_is_stable_and_quoted() {
        let t = DateTime::parse_from_rfc3339("2026-07-14T10:00:00.123456Z")
            .unwrap()
            .with_timezone(&Utc);
        let tag = etag_for(&t);
        assert!(tag.starts_with('"') && tag.ends_with('"'));
        assert_eq!(tag, etag_for(&t));
        assert_eq!(etag_for_version(3), "\"3\"");
    }

    /// If-Match round trip: what `etag_for` emits, `expected_updated_at`
    /// parses back to the same instant; absent/`*` are unconditional; garbage
    /// is a definite mismatch (412), not a 500.
    #[test]
    fn if_match_parses_own_etags() {
        let t = DateTime::parse_from_rfc3339("2026-07-14T10:00:00.123456Z")
            .unwrap()
            .with_timezone(&Utc);
        let headers = headers_with_if_match(&etag_for(&t));
        assert_eq!(expected_updated_at(&headers).unwrap(), Some(t));

        assert_eq!(expected_updated_at(&HeaderMap::new()).unwrap(), None);
        assert_eq!(
            expected_updated_at(&headers_with_if_match("*")).unwrap(),
            None
        );
        assert!(matches!(
            expected_updated_at(&headers_with_if_match("\"garbage\"")),
            Err(ApiError::PreconditionFailed)
        ));

        let headers = headers_with_if_match(&etag_for_version(7));
        assert_eq!(expected_version(&headers).unwrap(), Some(7));
    }
}
