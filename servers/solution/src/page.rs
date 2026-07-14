//! Server-side list contract — pagination / sort / filter + optimistic locking
//! (`ui_spec` §7.4, gap G1, TASK-058A).
//!
//! Every list endpoint accepts `?page=0&page_size=20&sort=field:asc&filter[f]=v`
//! and returns a [`Paged`] envelope. Sort and filter fields are validated
//! against a per-entity whitelist ([`ListSpec`]) — unknown fields are a 400, so
//! typos surface instead of silently returning unfiltered data. Column names
//! interpolated into SQL only ever come from those `&'static` whitelists.
//!
//! Optimistic locking: `GET /{id}` (and update responses) carry an `ETag`
//! derived from `updated_at`; `PUT`/`DELETE` verify an `If-Match` header when
//! present and fail with 412 otherwise. The check is a read-before-write, not a
//! serialized transaction — good enough for master-data editing, where the
//! client reacts to a 412 by reloading (`CrudFormFrame` `conflict` state).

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

/// Per-entity list contract: table name + whitelists.
///
/// All strings are `&'static` literals owned by the entity module — they are the
/// only values ever interpolated into SQL text (values themselves are bound).
pub struct ListSpec {
    pub table: &'static str,
    /// Columns accepted in `sort=` (in addition to the `created_at` default).
    pub sortable: &'static [&'static str],
    /// `filter[key]` compared with `column::text = $v`.
    pub filter_exact: &'static [&'static str],
    /// `filter[key]` compared with `column::text ILIKE '%v%'`.
    pub filter_like: &'static [&'static str],
}

impl ListSpec {
    fn push_where(
        &self,
        qb: &mut QueryBuilder<'_, Postgres>,
        params: &PageParams,
        scope: Option<(&'static str, Uuid)>,
        mut first: bool,
    ) -> ApiResult<()> {
        let mut sep = |qb: &mut QueryBuilder<'_, Postgres>| {
            qb.push(if first { " WHERE " } else { " AND " });
            first = false;
        };
        if let Some((col, id)) = scope {
            sep(qb);
            qb.push(col).push(" = ").push_bind(id);
        }
        for (key, value) in &params.filters {
            // Resolve against the whitelist to get the &'static column name —
            // never interpolate the user-supplied key itself.
            if let Some(col) = self.filter_exact.iter().find(|c| **c == key.as_str()) {
                sep(qb);
                qb.push(*col).push("::text = ").push_bind(value.clone());
            } else if let Some(col) = self.filter_like.iter().find(|c| **c == key.as_str()) {
                sep(qb);
                qb.push(*col)
                    .push("::text ILIKE ")
                    .push_bind(format!("%{}%", escape_like(value)));
            } else {
                return Err(ApiError::BadRequest(format!("unknown filter field: {key}")));
            }
        }
        Ok(())
    }

    fn order_by(&self, params: &PageParams) -> ApiResult<String> {
        // Default preserves the pre-G1 behaviour (`ORDER BY created_at`); `id`
        // breaks ties so pages are stable under equal timestamps.
        let Some((field, ascending)) = &params.sort else {
            return Ok(" ORDER BY created_at ASC, id ASC".to_owned());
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
        let dir = if *ascending { "ASC" } else { "DESC" };
        Ok(format!(" ORDER BY {col} {dir}, id ASC"))
    }
}

/// Run the whitelisted count + select pair and wrap the rows in a [`Paged`].
///
/// `scope` prepends a fixed `col = uuid` condition for nested lists (e.g.
/// promotion gates of one solution).
///
/// # Errors
///
/// 400 on unknown sort/filter fields; otherwise database errors.
pub async fn fetch_page<T>(
    pool: &PgPool,
    spec: &ListSpec,
    params: &PageParams,
    scope: Option<(&'static str, Uuid)>,
) -> ApiResult<Paged<T>>
where
    T: for<'r> FromRow<'r, PgRow> + Send + Unpin,
{
    let mut count_qb = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM ");
    count_qb.push(spec.table);
    spec.push_where(&mut count_qb, params, scope, true)?;
    let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

    let mut qb = QueryBuilder::<Postgres>::new("SELECT * FROM ");
    qb.push(spec.table);
    spec.push_where(&mut qb, params, scope, true)?;
    qb.push(spec.order_by(params)?);
    qb.push(" LIMIT ")
        .push_bind(params.page_size)
        .push(" OFFSET ")
        .push_bind(params.page * params.page_size);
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
/// matches `PostgreSQL` `timestamptz` resolution, so equal `ETags` mean equal rows).
#[must_use]
pub fn etag_for(updated_at: &DateTime<Utc>) -> String {
    format!("\"{}\"", updated_at.timestamp_micros())
}

/// Serialize `body` with an `ETag` header from `updated_at`.
pub fn json_with_etag<T: Serialize>(updated_at: DateTime<Utc>, body: T) -> Response {
    let mut response = Json(body).into_response();
    if let Ok(value) = HeaderValue::from_str(&etag_for(&updated_at)) {
        response.headers_mut().insert(header::ETAG, value);
    }
    response
}

/// Enforce `If-Match` for `table`/`id` when the header is present.
///
/// Absent header ⇒ unconditional write (backwards compatible). `*` matches any
/// existing row. `table` must be a `&'static` literal from the entity module.
///
/// # Errors
///
/// 400 on an unreadable header, 404 when the row is gone, 412 on a stale `ETag`.
pub async fn require_if_match(
    pool: &PgPool,
    table: &'static str,
    id: Uuid,
    headers: &HeaderMap,
) -> ApiResult<()> {
    let Some(value) = headers.get(header::IF_MATCH) else {
        return Ok(());
    };
    let expected = value
        .to_str()
        .map_err(|_| ApiError::BadRequest("unreadable If-Match header".to_owned()))?
        .trim();

    let updated_at: Option<DateTime<Utc>> =
        sqlx::query_scalar(&format!("SELECT updated_at FROM {table} WHERE id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?;
    let Some(updated_at) = updated_at else {
        return Err(ApiError::NotFound);
    };
    if expected == "*" || expected == etag_for(&updated_at) {
        Ok(())
    } else {
        Err(ApiError::PreconditionFailed)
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

    #[test]
    fn unknown_sort_and_filter_fields_are_rejected() {
        let spec = ListSpec {
            table: "t",
            sortable: &["name"],
            filter_exact: &["state"],
            filter_like: &["name"],
        };
        let bad_sort = PageParams {
            sort: Some(("evil; DROP TABLE".to_owned(), true)),
            ..PageParams::default()
        };
        assert!(spec.order_by(&bad_sort).is_err());

        let mut qb = QueryBuilder::<Postgres>::new("SELECT 1 FROM t");
        let bad_filter = PageParams {
            filters: vec![("nope".to_owned(), "x".to_owned())],
            ..PageParams::default()
        };
        assert!(spec.push_where(&mut qb, &bad_filter, None, true).is_err());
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
    }
}
