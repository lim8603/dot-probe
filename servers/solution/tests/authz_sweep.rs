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
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::fixture;

/// Server role tiers (#101 — canonical mirror of the client RBAC matrix), each
/// named for the **minimum rung** it demands (#142).
///
/// The role model is a total order with inclusion (Master #142): Developer ⊃
/// Administrator ⊃ Manager ⊃ Operator. A tier is therefore a *floor*, never a
/// set, and [`Tier::allows`] is the only place a role meets one.
///
/// ⚠ **#142 정정** — the old `Admin` variant meant "Administrator and nobody
/// else", which dropped Developer and inverted the ladder for promotion (#092)
/// and host install (#141). The old `Write` / `UserAdmin` / `Admin` variants
/// were three names for one rung; they are merged here so the ladder is legible
/// and a fourth name cannot drift away from the other three.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tier {
    /// Putting a release on the shelf — the one rung an Administrator does not
    /// reach (Master #141: *"패키지 등록은 dev 까지만"*).
    Developer,
    /// Master data, solution definitions, user management, promotion, host
    /// install, simulation domain: **Administrator and above**.
    Administrator,
    /// start/stop: **Manager and above** — a Manager runs a solution without
    /// being able to edit its definition.
    Manager,
}

impl Tier {
    /// The ladder, most privileged first — mirrors `auth::ROLES`.
    const LADDER: [&'static str; 4] = ["Developer", "Administrator", "Manager", "Operator"];

    fn floor(self) -> &'static str {
        match self {
            Tier::Developer => "Developer",
            Tier::Administrator => "Administrator",
            Tier::Manager => "Manager",
        }
    }

    fn allows(self, role: &str) -> bool {
        let rank = |r: &str| Self::LADDER.iter().position(|known| *known == r);
        match (rank(role), rank(self.floor())) {
            (Some(actual), Some(floor)) => actual <= floor,
            _ => false,
        }
    }
}

/// The canonical mutation surface. Adding a route under `src/entities/`
/// requires adding it here with its tier — the inventory test enforces the
/// pairing.
const EXPECTED: &[(&str, &str, Tier)] = &[
    ("POST", "/equipments", Tier::Administrator),
    // 배치 생성 3종 (TASK-176 ③, #188) — 단건 생성과 같은 티어.
    ("POST", "/equipments/batch", Tier::Administrator),
    ("POST", "/robot-instances/batch", Tier::Administrator),
    ("POST", "/payload-instances/batch", Tier::Administrator),
    ("PUT", "/settings/{key}", Tier::Administrator),
    ("PUT", "/equipments/{id}", Tier::Administrator),
    ("DELETE", "/equipments/{id}", Tier::Administrator),
    ("POST", "/equipment-types", Tier::Administrator),
    ("PUT", "/equipment-types/{id}", Tier::Administrator),
    ("DELETE", "/equipment-types/{id}", Tier::Administrator),
    ("POST", "/protocols", Tier::Administrator),
    ("PUT", "/protocols/{id}", Tier::Administrator),
    ("DELETE", "/protocols/{id}", Tier::Administrator),
    ("POST", "/protocols/{id}/clone", Tier::Administrator),
    ("POST", "/job-templates", Tier::Administrator),
    ("PUT", "/job-templates/{id}", Tier::Administrator),
    ("DELETE", "/job-templates/{id}", Tier::Administrator),
    ("POST", "/maps", Tier::Administrator),
    ("PUT", "/maps/{id}", Tier::Administrator),
    ("DELETE", "/maps/{id}", Tier::Administrator),
    // 배경 임포트 (ADR-028, TASK-059B) — 기준정보 쓰기 티어. 스테이징도 파일을
    // 디스크에 남기므로 조회 티어에 두지 않는다.
    ("POST", "/map-imports", Tier::Administrator),
    ("POST", "/maps/{map_id}/versions", Tier::Administrator),
    // 배경 에디터 발행 · 빈 배경 · 복원 발행 (ADR-064 · ADR-065, #188) — 위저드
    // 발행과 같은 버전 표에 행을 만든다.
    (
        "POST",
        "/maps/{map_id}/versions/vector",
        Tier::Administrator,
    ),
    ("POST", "/maps/{map_id}/versions/blank", Tier::Administrator),
    (
        "POST",
        "/maps/{map_id}/versions/{version_id}/restore",
        Tier::Administrator,
    ),
    (
        "POST",
        "/maps/{map_id}/versions/{version_id}/republish",
        Tier::Administrator,
    ),
    // Reclaiming a published background's assets edits master data, and the
    // handler additionally refuses the newest version of a referenced
    // background (ADR-028 §7) — the tier is the outer gate, not the guard.
    (
        "DELETE",
        "/maps/{map_id}/versions/{version_id}",
        Tier::Administrator,
    ),
    ("POST", "/organizations", Tier::Administrator),
    ("PUT", "/organizations/{id}", Tier::Administrator),
    ("DELETE", "/organizations/{id}", Tier::Administrator),
    ("POST", "/payload-instances", Tier::Administrator),
    ("PUT", "/payload-instances/{id}", Tier::Administrator),
    // 「타입 교체」(ADR-069) — an instance edit with its own rules, same tier.
    ("PUT", "/payload-instances/{id}/type", Tier::Administrator),
    ("DELETE", "/payload-instances/{id}", Tier::Administrator),
    ("POST", "/payloads", Tier::Administrator),
    ("PUT", "/payloads/{id}", Tier::Administrator),
    ("DELETE", "/payloads/{id}", Tier::Administrator),
    ("POST", "/robot-instances", Tier::Administrator),
    ("PUT", "/robot-instances/{id}", Tier::Administrator),
    // 「모델 교체」(ADR-069) — an instance edit with its own rules, same tier.
    ("PUT", "/robot-instances/{id}/model", Tier::Administrator),
    ("DELETE", "/robot-instances/{id}", Tier::Administrator),
    ("POST", "/robot-models", Tier::Administrator),
    ("PUT", "/robot-models/{id}", Tier::Administrator),
    ("DELETE", "/robot-models/{id}", Tier::Administrator),
    // 시뮬레이션 작업 도메인 (ADR-043, IA-Q9). Mutations sit in the Write tier;
    // the domain's *reads* are additionally gated to the same roles by
    // `require_simulation_domain` — stricter than this sweep checks, covered by
    // `simulation_jobs::the_simulation_domain_gates_reads_too`.
    ("POST", "/simulation-jobs", Tier::Administrator),
    ("PUT", "/simulation-jobs/{id}", Tier::Administrator),
    ("DELETE", "/simulation-jobs/{id}", Tier::Administrator),
    (
        "POST",
        "/simulation-jobs/{id}/activate",
        Tier::Administrator,
    ),
    (
        "POST",
        "/simulation-jobs/{id}/deactivate",
        Tier::Administrator,
    ),
    (
        "POST",
        "/simulation-jobs/{id}/reservations",
        Tier::Administrator,
    ),
    ("PUT", "/simulation-reservations/{id}", Tier::Administrator),
    (
        "DELETE",
        "/simulation-reservations/{id}",
        Tier::Administrator,
    ),
    ("POST", "/solutions", Tier::Administrator),
    ("PUT", "/solutions/{id}", Tier::Administrator),
    ("DELETE", "/solutions/{id}", Tier::Administrator),
    ("PUT", "/solutions/{id}/overlay", Tier::Administrator),
    (
        "PUT",
        "/solutions/{id}/environment-profile",
        Tier::Administrator,
    ),
    (
        "PUT",
        "/solutions/{id}/robot-assignments",
        Tier::Administrator,
    ),
    ("POST", "/solutions/{id}/clone", Tier::Administrator),
    ("POST", "/solutions/{id}/start", Tier::Manager),
    ("POST", "/solutions/{id}/stop", Tier::Manager),
    // Turning one object off on a live site is operating, not designing
    // (ADR-068 결정 5ⓑ) — the same rung as start/stop, a rung below the
    // solution-write tier that edits the layout it overrides.
    (
        "PUT",
        "/solutions/{id}/overrides/{kind}/{object_id}",
        Tier::Manager,
    ),
    (
        "DELETE",
        "/solutions/{id}/overrides/{kind}/{object_id}",
        Tier::Manager,
    ),
    // Running the fleet, not editing master data: it pushes what is already
    // saved, and the manager who restarts a solution is the one who retries a
    // sync that could not reach it (ADR-039).
    ("POST", "/solutions/{id}/sync-fleet", Tier::Manager),
    // Not Operate like its sync-fleet sibling: the whole simulation surface is
    // Developer/Administrator (IA-Q9) — a Manager runs solutions but does not
    // touch scenarios.
    (
        "POST",
        "/solutions/{id}/sync-simulation",
        Tier::Administrator,
    ),
    ("POST", "/solutions/{id}/promote", Tier::Administrator),
    (
        "POST",
        "/solutions/{id}/promotion-gates",
        Tier::Administrator,
    ),
    // ADR-075 결정 4 — an exception to one gate check is a promotion-class
    // decision, so it sits on the same rung as promotion.
    (
        "PUT",
        "/solutions/{id}/gate-waivers/{key}",
        Tier::Administrator,
    ),
    (
        "DELETE",
        "/solutions/{id}/gate-waivers/{key}",
        Tier::Administrator,
    ),
    // ADR-046 §3-1 — **두 위험이 두 rung 을 가른다** (Master #141, #142 정정).
    // 카탈로그에 올리는 것은 아무것도 돌리지 않으므로 **Developer 전용**이고,
    // 호스트에 얹는 것은 현장에서 도는 것을 바꾸므로 **Administrator 이상**이다.
    // 라우터의 master-write 미들웨어가 Administrator rung 을 이미 걸어 두므로
    // `sw-packages` 쪽은 핸들러가 **더 좁히고**(Developer 만), `sw-instances`
    // 쪽은 그 rung 을 그대로 쓴다.
    ("POST", "/sw-instances", Tier::Administrator),
    ("PUT", "/sw-instances/{id}", Tier::Administrator),
    ("DELETE", "/sw-instances/{id}", Tier::Administrator),
    // 원격 조작 (TASK-160 슬라이스 1) — 같은 rung 이다. 조작은 **현장에서 도는 것을
    // 바꾸므로** 위 셋과 같은 위험이고, 관측(`observe`)은 아무것도 안 바꾸지만 지금은
    // 같은 선을 쓴다 — 낮추는 것은 권한 모델 전면 재정립(이월 B34)과 함께 한다.
    ("POST", "/sw-instances/{id}/observe", Tier::Administrator),
    ("POST", "/sw-instances/{id}/control", Tier::Administrator),
    ("POST", "/sw-instances/{id}/install", Tier::Administrator),
    // 강제 종료(B46-B)만 한 칸 위다 — `require_force_stop` 이 Developer 로 좁힌다.
    // 정상 조작이 안전을 묻고 거부를 존중하는 데 반해 이것은 그 질의를 건너뛰므로,
    // 사다리 맨 위(Administrator 도 닿지 않는 칸)에 둔다 (Master #147).
    ("POST", "/sw-instances/{id}/force-stop", Tier::Developer),
    // 발견은 원장 쓰기가 아니지만 **원장 진입의 입구**다 (ADR-047 §3). 스캔은
    // 그룹의 Administrator rung 을 그대로 쓰고, 승인은 핸들러가 `require_sw_install`
    // 로 한 번 더 좁힌다 — 같은 rung 이지만 안내 문구가 다르다(#130).
    ("POST", "/agent-discovery/scan", Tier::Administrator),
    (
        "POST",
        "/agent-discovery/candidates/{agent_id}/approve",
        Tier::Administrator,
    ),
    // 재바인딩은 **원장의 정체를 바꾼다** — 승인과 같은 문이다 (TASK-167 ②).
    (
        "POST",
        "/agent-discovery/candidates/{agent_id}/rebind",
        Tier::Administrator,
    ),
    // 승인을 판단하는 사람이 보는 값이라 승인과 같은 문이다 (TASK-167 ③).
    (
        "POST",
        "/agent-discovery/candidates/{agent_id}/host-info",
        Tier::Administrator,
    ),
    // 0031 이 카탈로그를 두 층으로 갈랐다 — 계열과 릴리즈. 둘 다 **선반**이라
    // 같은 rung 을 쓴다.
    ("POST", "/sw-packages", Tier::Developer),
    ("PUT", "/sw-packages/{id}", Tier::Developer),
    ("DELETE", "/sw-packages/{id}", Tier::Developer),
    ("POST", "/sw-releases", Tier::Developer),
    ("DELETE", "/sw-releases/{id}", Tier::Developer),
    // deploy 는 카탈로그 조작이 아니라 설치 축이다 — 지금은 검증만 하지만
    // ADR-048 이 이 엔드포인트를 실제 배포로 만든다.
    ("POST", "/sw-releases/{id}/deploy", Tier::Administrator),
    ("POST", "/users", Tier::Administrator),
    ("PUT", "/users/{id}", Tier::Administrator),
    // 관리자 잠금/해제 · 비밀번호 지정 (TASK-176 ⑤, #188) — 사용자 관리 권한.
    ("PUT", "/users/{id}/lock", Tier::Administrator),
    ("PUT", "/users/{id}/password", Tier::Administrator),
    ("DELETE", "/users/{id}", Tier::Administrator),
    ("POST", "/work-instructions", Tier::Administrator),
    ("PUT", "/work-instructions/{id}", Tier::Administrator),
    ("DELETE", "/work-instructions/{id}", Tier::Administrator),
    // 복원 발행(ADR-065 결정 5, 0053) — 머리를 고치는 저장이라 편집과 같은 문이다.
    (
        "POST",
        "/work-instructions/{id}/versions/{version}/restore",
        Tier::Administrator,
    ),
    (
        "POST",
        "/job-templates/{id}/versions/{version}/restore",
        Tier::Administrator,
    ),
    (
        "POST",
        "/protocols/{id}/versions/{version}/restore",
        Tier::Administrator,
    ),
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
        // 필수 칸이 있는 새 본문들 — `{}` 면 추출기가 게이트 **앞에서** 422 를 내므로
        // 모양은 맞추고 대상은 없는 것을 가리켜 게이트 **뒤에서** 죽게 한다.
        ("PUT", "/users/{id}/lock") => Some(json!({ "locked": true })),
        ("PUT", "/settings/{key}") => Some(json!({ "value": "authz-" })),
        ("PUT", "/users/{id}/password") => Some(json!({ "password": "authz-sweep-pw-long" })),
        ("POST", "/robot-instances/batch") => Some(json!({
            "model_id": Uuid::new_v4(), "serial_prefix": "authz-", "start_no": 1, "count": 1
        })),
        ("PUT", "/robot-instances/{id}/model") => Some(json!({ "model_id": Uuid::new_v4() })),
        ("PUT", "/payload-instances/{id}/type") => Some(json!({ "payload_id": Uuid::new_v4() })),
        ("POST", "/equipments/batch") => Some(json!({
            "type_id": Uuid::new_v4(), "serial_prefix": "authz-", "start_no": 1, "count": 1
        })),
        ("POST", "/payload-instances/batch") => Some(json!({
            "payload_id": Uuid::new_v4(), "serial_prefix": "authz-", "start_no": 1, "count": 1
        })),
        ("POST", "/maps/{map_id}/versions/vector") => Some(json!({
            "source": { "layers": [], "segments": [] },
            "crs": { "unit_scale": 1.0, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": false },
            "description": "authz-sweep",
        })),
        ("POST", "/maps/{map_id}/versions/blank") => {
            Some(json!({ "width_m": 1.0, "height_m": 1.0, "description": "authz-sweep" }))
        }
        ("POST", "/maps/{map_id}/versions/{version_id}/restore") => {
            Some(json!({ "description": "authz-sweep" }))
        }
        ("POST", "/maps/{map_id}/versions/{version_id}/republish") => Some(json!({
            "crs": { "unit_scale": 1.0, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": false },
        })),
        // 설치본은 필수 필드가 둘이라 `{}` 로는 **게이트 앞에서** `Json` 추출기가
        // 422 를 낸다 — 그러면 스윕이 인가가 아니라 역직렬화를 재고 있는 셈이다.
        // 존재하지 않는 빌드를 가리켜 게이트 **뒤에서** 죽게 만든다(23503 → 422).
        ("POST" | "PUT", "/sw-instances" | "/sw-instances/{id}") => Some(json!({
            "artifact_id": Uuid::new_v4(),
            "host_name": "authz-sweep-none",
        })),
        // 조작도 같은 함정을 판다 — 본문이 `{}` 면 `verb` 가 없어 추출기가 게이트
        // **앞에서** 422 를 낸다. 어휘에 맞는 값을 줘서 게이트에 닿게 한다(없는
        // 설치본이라 그 뒤에서 404 로 죽는다).
        ("POST", "/sw-instances/{id}/control") => Some(json!({ "verb": "Stop" })),
        ("POST", "/sw-instances/{id}/install") => {
            Some(json!({ "package_id": uuid::Uuid::nil(), "version": "0.0.0" }))
        }
        // 계열도 같은 함정을 판다 — 닫힌 enum 이라 빠지면 추출기가 먼저 죽는다.
        ("POST" | "PUT", "/sw-packages" | "/sw-packages/{id}") => Some(json!({
            "name": "",
            "target_device_type": "server",
        })),
        // 스캔은 게이트를 지나면 **성공해 버린다**(원장을 안 건드리므로 옳은
        // 동작이다). 스윕의 "허용 역할도 성공하지 않는다" 규칙을 지키려면 게이트
        // **뒤에서** 죽어야 하므로, 주소가 아닌 대상을 준다 → 422.
        ("POST", "/agent-discovery/scan") => Some(json!({ "targets": ["not-an-address"] })),
        // `release_id` 가 없으면 `Json` 추출기가 **게이트 앞에서** 422 를 내고,
        // 그러면 스윕이 인가가 아니라 역직렬화를 재게 된다(`sw-instances` 와 같은 함정).
        ("POST", "/agent-discovery/candidates/{agent_id}/approve") => {
            Some(json!({ "release_id": Uuid::new_v4() }))
        }
        ("POST", "/agent-discovery/candidates/{agent_id}/rebind") => {
            Some(json!({ "instance_id": Uuid::new_v4() }))
        }
        // 오버라이드도 같은 함정 — `enabled` 가 없으면 `Json` 추출기가 게이트
        // **앞에서** 422 를 낸다. 값을 줘야 인가를 재게 된다(허용 역할은 게이트를
        // 지난 뒤 「라이브가 아니다」로 죽는다).
        ("PUT", "/solutions/{id}/overrides/{kind}/{object_id}") => {
            Some(json!({ "enabled": false }))
        }
        ("DELETE", _) => None,
        // A waiver needs its reason to get past the extractor to the role check.
        ("PUT", "/solutions/{id}/gate-waivers/{key}") => Some(json!({ "reason": "authz-sweep" })),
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
