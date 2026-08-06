//! Exhaustive role × mutation authorization sweep (#101 Sage 이월 ⑤ / #102).
//!
//! Two layers:
//!
//! 1. **Inventory** — every `.route()` declaration under `src/entities/` is
//!    extracted from source and must equal the [`EXPECTED`] table. Adding a
//!    mutation route without classifying its tier here fails the build's test
//!    run, which is the structural-enforcement half of the finding: a new
//!    route cannot silently ship ungated/unclassified.
//! 2. **Probe** — every expected mutation is fired as all four roles. A role
//!    outside the tier must get exactly 403; a role inside the tier must get
//!    past the gate (never 401/403) yet never actually succeed — probe bodies
//!    and random UUIDs are constructed so the request dies in validation or
//!    404 *after* the authorization decision, so the sweep mutates nothing.
//!
//! `/auth/*` (public login/refresh + any-role logout/me) lives outside
//! `src/entities/` and is deliberately out of scope; its contract is covered
//! by `auth.rs`.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites (probe half only).

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::fixture;

/// Server role tiers (#101 — canonical mirror of the client RBAC matrix).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tier {
    /// Master data + solution definitions: Developer, Administrator.
    Write,
    /// start/stop: Developer, Administrator, Manager.
    Operate,
    /// User management: Developer, Administrator.
    UserAdmin,
    /// promote + manual gate records: Administrator only.
    Admin,
}

impl Tier {
    fn allows(self, role: &str) -> bool {
        match self {
            Tier::Write | Tier::UserAdmin => matches!(role, "Developer" | "Administrator"),
            Tier::Operate => matches!(role, "Developer" | "Administrator" | "Manager"),
            Tier::Admin => role == "Administrator",
        }
    }
}

/// The canonical mutation surface. Adding a route under `src/entities/`
/// requires adding it here with its tier — the inventory test enforces the
/// pairing.
const EXPECTED: &[(&str, &str, Tier)] = &[
    ("POST", "/equipments", Tier::Write),
    ("PUT", "/equipments/{id}", Tier::Write),
    ("DELETE", "/equipments/{id}", Tier::Write),
    ("POST", "/job-templates", Tier::Write),
    ("PUT", "/job-templates/{id}", Tier::Write),
    ("DELETE", "/job-templates/{id}", Tier::Write),
    ("POST", "/maps", Tier::Write),
    ("PUT", "/maps/{id}", Tier::Write),
    ("DELETE", "/maps/{id}", Tier::Write),
    ("POST", "/maps/{map_id}/world-packs", Tier::Write),
    // 배경 임포트 (ADR-028, TASK-059B) — 기준정보 쓰기 티어. 스테이징도 파일을
    // 디스크에 남기므로 조회 티어에 두지 않는다.
    ("POST", "/map-imports", Tier::Write),
    ("POST", "/maps/{map_id}/versions", Tier::Write),
    // Reclaiming a published background's assets edits master data, and the
    // handler additionally refuses the newest version of a referenced
    // background (ADR-028 §7) — the tier is the outer gate, not the guard.
    (
        "DELETE",
        "/maps/{map_id}/versions/{version_id}",
        Tier::Write,
    ),
    ("POST", "/organizations", Tier::Write),
    ("PUT", "/organizations/{id}", Tier::Write),
    ("DELETE", "/organizations/{id}", Tier::Write),
    ("POST", "/payload-instances", Tier::Write),
    ("PUT", "/payload-instances/{id}", Tier::Write),
    ("DELETE", "/payload-instances/{id}", Tier::Write),
    ("POST", "/payloads", Tier::Write),
    ("PUT", "/payloads/{id}", Tier::Write),
    ("DELETE", "/payloads/{id}", Tier::Write),
    ("POST", "/robot-instances", Tier::Write),
    ("PUT", "/robot-instances/{id}", Tier::Write),
    ("DELETE", "/robot-instances/{id}", Tier::Write),
    ("POST", "/robot-models", Tier::Write),
    ("PUT", "/robot-models/{id}", Tier::Write),
    ("DELETE", "/robot-models/{id}", Tier::Write),
    // 시뮬레이션 작업 도메인 (ADR-043, IA-Q9). Mutations sit in the Write tier;
    // the domain's *reads* are additionally gated to the same roles by
    // `require_simulation_domain` — stricter than this sweep checks, covered by
    // `simulation_jobs::the_simulation_domain_gates_reads_too`.
    ("POST", "/simulation-jobs", Tier::Write),
    ("PUT", "/simulation-jobs/{id}", Tier::Write),
    ("DELETE", "/simulation-jobs/{id}", Tier::Write),
    ("POST", "/simulation-jobs/{id}/activate", Tier::Write),
    ("POST", "/simulation-jobs/{id}/deactivate", Tier::Write),
    ("POST", "/simulation-jobs/{id}/reservations", Tier::Write),
    ("PUT", "/simulation-reservations/{id}", Tier::Write),
    ("DELETE", "/simulation-reservations/{id}", Tier::Write),
    ("POST", "/solutions", Tier::Write),
    ("PUT", "/solutions/{id}", Tier::Write),
    ("DELETE", "/solutions/{id}", Tier::Write),
    ("PUT", "/solutions/{id}/overlay", Tier::Write),
    ("PUT", "/solutions/{id}/environment-profile", Tier::Write),
    ("PUT", "/solutions/{id}/robot-assignments", Tier::Write),
    ("POST", "/solutions/{id}/clone", Tier::Write),
    ("POST", "/solutions/{id}/start", Tier::Operate),
    ("POST", "/solutions/{id}/stop", Tier::Operate),
    // Running the fleet, not editing master data: it pushes what is already
    // saved, and the manager who restarts a solution is the one who retries a
    // sync that could not reach it (ADR-039).
    ("POST", "/solutions/{id}/sync-fleet", Tier::Operate),
    // Not Operate like its sync-fleet sibling: the whole simulation surface is
    // Developer/Administrator (IA-Q9) — a Manager runs solutions but does not
    // touch scenarios.
    ("POST", "/solutions/{id}/sync-simulation", Tier::Write),
    ("POST", "/solutions/{id}/promote", Tier::Admin),
    ("POST", "/solutions/{id}/promotion-gates", Tier::Admin),
    // ADR-046 — 호스트에 설치·업데이트·회수는 **Administrator 전용** (Master #141).
    // 카탈로그에 릴리즈를 올리는 것(`POST /sw-packages`, Developer 까지)과 **위험이
    // 다르다**: 등록은 아무것도 돌리지 않고, 설치는 현장에서 도는 것을 바꾼다.
    // 라우터의 master-write 미들웨어가 Developer 를 통과시키므로 핸들러가 더 좁힌다.
    ("POST", "/sw-instances", Tier::Admin),
    ("PUT", "/sw-instances/{id}", Tier::Admin),
    ("DELETE", "/sw-instances/{id}", Tier::Admin),
    ("POST", "/sw-packages", Tier::Write),
    ("DELETE", "/sw-packages/{id}", Tier::Write),
    ("POST", "/sw-packages/{id}/deploy", Tier::Write),
    ("POST", "/users", Tier::UserAdmin),
    ("PUT", "/users/{id}", Tier::UserAdmin),
    ("DELETE", "/users/{id}", Tier::UserAdmin),
    ("POST", "/work-instructions", Tier::Write),
    ("PUT", "/work-instructions/{id}", Tier::Write),
    ("DELETE", "/work-instructions/{id}", Tier::Write),
    ("POST", "/work-instructions/{id}/submit", Tier::Write),
    ("POST", "/work-instructions/{id}/approve", Tier::Write),
    ("POST", "/work-instructions/{id}/reject", Tier::Write),
    ("POST", "/work-instructions/{id}/clone", Tier::Write),
];

// --- source-scan inventory --------------------------------------------------

/// True when `chunk` registers `verb` as a handler — matches `post(`/`.post(`
/// but not identifier tails like `output(`.
fn has_verb(chunk: &str, verb: &str) -> bool {
    let needle = format!("{verb}(");
    let bytes = chunk.as_bytes();
    let mut from = 0;
    while let Some(found) = chunk[from..].find(&needle) {
        let at = from + found;
        let boundary = at == 0 || {
            let prev = bytes[at - 1] as char;
            !(prev.is_ascii_alphanumeric() || prev == '_')
        };
        if boundary {
            return true;
        }
        from = at + 1;
    }
    false
}

/// Extract every (METHOD, path) mutation registered by `.route()` calls in the
/// entity sources. A chunk runs from one `.route(` to the next (or to the
/// routes-fn closing brace at column 0), so handler bodies — where `fn delete(`
/// would false-match — are never scanned.
///
/// The scanner fails CLOSED (#102 Sage): a registration form it cannot
/// classify — no recognizable method token, an `on(...)`/`*_service(...)`
/// registration, a non-literal handler variable, or a nested subdirectory —
/// panics instead of silently dropping the route from the sweep. Extend the
/// parser (and `EXPECTED`) when a new form is introduced.
fn extract_mutations() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/entities");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("entities dir") {
        let path = entry.expect("dir entry").path();
        assert!(
            !path.is_dir(),
            "entities subdirectory {} — the sweep scanner is flat; extend it before nesting modules",
            path.display()
        );
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let content = std::fs::read_to_string(&path).expect("read entity source");
        let mut idx = 0;
        while let Some(pos) = content[idx..].find(".route(") {
            let start = idx + pos + ".route(".len();
            let rest = &content[start..];
            let end = [rest.find(".route("), rest.find("\n}")]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(rest.len());
            let chunk = &rest[..end];
            let route_path = chunk
                .split('"')
                .nth(1)
                .unwrap_or_else(|| panic!("route path literal missing in {}", path.display()))
                .to_owned();
            assert!(
                !(has_verb(chunk, "on") || chunk.contains("_service(")),
                "unclassifiable route registration for {route_path} in {} — \
                 `on(...)`/`*_service(...)` forms hide the method from the sweep scanner",
                path.display()
            );
            let mut recognized = false;
            for verb in ["get", "head", "options"] {
                recognized |= has_verb(chunk, verb);
            }
            for verb in ["post", "put", "delete", "patch"] {
                if has_verb(chunk, verb) {
                    recognized = true;
                    found.push((verb.to_uppercase(), route_path.clone()));
                }
            }
            assert!(
                recognized,
                "no method token found for route {route_path} in {} — \
                 a handler variable or new registration form would silently escape the sweep",
                path.display()
            );
            idx = start;
        }
    }
    found
}

/// Pure source scan — runs without a database so the inventory gate holds even
/// where `TEST_DATABASE_URL` is unset (CI default build).
#[test]
fn mutation_route_inventory_matches_expected() {
    let mut found = extract_mutations();
    found.sort();
    let mut expected: Vec<(String, String)> = EXPECTED
        .iter()
        .map(|(m, p, _)| ((*m).to_owned(), (*p).to_owned()))
        .collect();
    expected.sort();
    assert_eq!(
        found, expected,
        "mutation surface drifted — classify new/changed routes in EXPECTED (with a Tier)"
    );
}

// --- role probes ------------------------------------------------------------

/// Substitute every `{param}` with a fresh random UUID (also valid for string
/// params) so probes reference rows that cannot exist.
fn instantiate(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        let close = rest[open..].find('}').expect("balanced param brace") + open;
        out.push_str(&rest[..open]);
        out.push_str(&Uuid::new_v4().to_string());
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// A body that deserializes past the handler's extractors (handler-level tier
/// checks run after extraction) but is guaranteed to fail *after* the
/// authorization decision — reserved username, unknown references, or empty
/// required fields — so an allowed-role probe never persists anything.
fn probe_body(method: &str, path: &str) -> Option<Value> {
    match (method, path) {
        ("POST", "/solutions") => Some(json!({
            "name": "authz-sweep",
            "map_id": Uuid::new_v4(),
            "world_pack_hash": "authz-sweep-none",
        })),
        ("PUT", "/solutions/{id}") => Some(json!({ "name": "authz-sweep" })),
        ("PUT", "/solutions/{id}/environment-profile") => Some(json!({ "profile": "SIMULATION" })),
        ("PUT", "/solutions/{id}/robot-assignments") => Some(json!({ "robot_assignments": [] })),
        // `admin` is a reserved username (422 after the gate) — the one probe
        // whose body would otherwise be creatable.
        ("POST", "/users") => Some(json!({
            "username": "admin",
            "password": "authz-sweep-pw",
            "role": "Operator",
        })),
        ("PUT", "/users/{id}") => {
            Some(json!({ "username": "authz-sweep-none", "role": "Operator" }))
        }
        // 설치본은 필수 필드가 둘이라 `{}` 로는 **게이트 앞에서** `Json` 추출기가
        // 422 를 낸다 — 그러면 스윕이 인가가 아니라 역직렬화를 재고 있는 셈이다.
        // 존재하지 않는 릴리즈를 가리켜 게이트 **뒤에서** 죽게 만든다(23503 → 422).
        ("POST" | "PUT", "/sw-instances" | "/sw-instances/{id}") => Some(json!({
            "release_id": Uuid::new_v4(),
            "host_name": "authz-sweep-none",
        })),
        ("DELETE", _) => None,
        _ => Some(json!({})),
    }
}

/// Both directions of the mirror (#101 교훈): denied roles get exactly 403,
/// allowed roles pass the gate (never 401/403) and still never succeed.
#[tokio::test]
async fn every_mutation_route_enforces_its_role_tier() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let roles = ["Operator", "Manager", "Developer", "Administrator"];
    let mut tokens = Vec::with_capacity(roles.len());
    for role in roles {
        let username = role.to_lowercase();
        tokens.push(common::role_token(&fx, &username, role).await);
    }

    for (method, path, tier) in EXPECTED {
        let uri = format!("/api/v1{}", instantiate(path));
        for (role, token) in roles.iter().zip(&tokens) {
            let reply = common::request(
                &fx.app,
                method,
                &uri,
                probe_body(method, path),
                common::Opts {
                    token: Some(token),
                    ..common::Opts::default()
                },
            )
            .await;
            if tier.allows(role) {
                assert!(
                    reply.status != StatusCode::FORBIDDEN
                        && reply.status != StatusCode::UNAUTHORIZED,
                    "{method} {path}: {role} is inside tier {tier:?} but was refused \
                     ({}) — gate drifted from the canonical matrix",
                    reply.status
                );
                assert!(
                    reply.status.is_client_error() || reply.status.is_server_error(),
                    "{method} {path}: probe as {role} unexpectedly succeeded ({}) — \
                     probe bodies must never mutate; body = {}",
                    reply.status,
                    reply.body
                );
            } else {
                assert_eq!(
                    reply.status,
                    StatusCode::FORBIDDEN,
                    "{method} {path}: {role} is outside tier {tier:?} but got {} — \
                     body = {}",
                    reply.status,
                    reply.body
                );
            }
        }
    }
}
