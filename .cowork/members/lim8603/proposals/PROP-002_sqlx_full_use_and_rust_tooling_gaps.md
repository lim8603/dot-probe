# Change Proposal

> 공유 영역 변경 제안 — sqlx 를 절반만 쓰고 있는 상태를 정리하고, 러스트 엔터프라이즈 도구 중 비어 있는 자리를 채운다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-002` |
| 제안자 | AI (Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) — Master 검토용 |
| 대상 파일 | `servers/solution/` (테스트 · 풀 설정 · 쿼리), `03_design_artifacts/adrs/ADR-003_EventLog_Storage_Pipeline.md`(근거 문구), `.github/workflows/`(도구 게이트), 신규 `deny.toml` |
| 상태 | **Partially Approved (#218)** — D1 · D2 · D3 승인 · D4 tracer 뒤 결정 · D5 는 D4 와 함께 · D6 은 D3 와 함께 검토 |
| 제안일 | 2026-09-25 |
| 처리일 | 2026-09-26 |
| 처리자 | Master |
| 사유 | #218 스케줄 제안 「제안대로 시작하자」 |

---

## 제안 내용

### 배경: 2026-09-25 실사

Master 가 「엔터프라이즈 러스트 프로젝트에서 흔히 쓰는 SQL 관리 라이브러리 · 유틸리티 중 우리가 활용하지 못하는 것이 있는가」를 물었고, 저장소를 실사했다.

| 항목 | 실태 |
| --- | --- |
| SQL 계층 | Solution 서버만 `sqlx` 0.8 + Postgres. 원시 SQL 호출 약 510곳(테스트 포함) · `entities/*.rs` 등 37개 파일 |
| 호출 방식 | 전부 런타임 함수형(`sqlx::query` 178 · `query_as::<>` 95 · `sqlx::query_as()` 33 · `query_scalar` 209). **컴파일 타임 검증 매크로(`query!` · `query_as!`)는 0곳** |
| 기록과 실제의 불일치 | ADR-003 은 sqlx 선택 근거로 「컴파일 타임 쿼리 검증」을 들었다. 2026-06-25 세션 로그는 「`query!` 를 쓰면 CI 에 `DATABASE_URL` 또는 `cargo sqlx prepare` 캐시가 필요 → 착수 시 결정」이라 적었고, 그 결정은 내려지지 않았다 |
| 쓰고 있는 것 | 드라이버 · 풀 · `migrate!`(마이그레이션 79개) · `FromRow`(83) · 동적 목록용 `QueryBuilder`(`page.rs`) |
| 테스트 | 자체 `test_support` + `TEST_DATABASE_URL` 공유 DB. `#[sqlx::test]` 미사용 |
| 풀 설정 | `PgPoolOptions::new().max_connections(5)` 하나뿐(`servers/solution/src/lib.rs`). acquire · statement · idle 타임아웃 모두 기본값 |
| `SELECT *` | 33곳 |
| 도구 게이트 | `cargo-audit`(취약점)만 있다. `deny.toml` 없음 · nextest 없음 |

요약하면 sqlx 를 **드라이버 · 마이그레이션 도구로만 쓰고, sqlx 를 고른 이유였던 컴파일 타임 검증과 테스트 격리는 쓰지 않는다.**

### 하드코딩된 SQL 문자열 자체는 문제가 아니다

Rust 생태계에서는 SQL 을 바인딩 코드 옆에 두는 것이 정석이다. `query!` 는 SQL 이 문자열 리터럴이어야만 검증할 수 있다(파일로 빼려면 `query_file!`). SQL 문자열의 위험 셋을 따로 확인했다.

1. **인젝션: 안전하다.** 사용자 값은 모두 `bind` / `push_bind`. `page.rs` 의 필터 · 정렬은 허용 목록의 `&'static` 컬럼 이름만 조립하고 모르는 키는 400 으로 거절한다. `ILIKE` 값은 이스케이프 후 바인딩한다. `format!` 으로 테이블 이름을 넣는 4곳은 코드 안 `&'static` 리터럴이고 그중 3곳은 `test_support.rs` 다.
2. **스키마 드리프트를 빌드가 모른다: 실제 약점이다.** 마이그레이션이 컬럼 이름 · 타입을 바꾸면 그 컬럼을 쓰는 SQL 은 실행 때 처음 실패한다. 지금은 전 스위트(2,508)가 잡아 주지만, 테스트가 지나지 않는 경로는 현장에서 드러난다.
3. **`SELECT *` 33곳:** `FromRow` 는 이름으로 맞추므로 컬럼 추가로 깨지지는 않는다. 다만 쓰지 않는 컬럼까지 읽고, 쿼리가 의존하는 컬럼이 코드에 드러나지 않는다. `query_as!` 로 옮기면 컬럼 목록을 명시하게 되어 함께 정리된다.

---

## 구체적 변경 사항

권고 순서대로 적는다. 각 항목은 독립적으로 승인 · 거부할 수 있다.

### D1. `#[sqlx::test]` 로 통합 테스트 격리 (권고: 채택)

- 테스트마다 임시 DB 를 만들고 마이그레이션을 적용한 뒤 지운다. 픽스처 SQL 도 붙일 수 있다.
- #211 에 기록된 「auth 스위트의 사용자 수 단언이 병렬 경합으로 한 번 빨갛다」가 공유 DB 에서 생기는 부류다. 이미 확인된 결함을 구조로 없앤다.
- 확인할 것: 기존 `test_support` 의 역할 전환 · 시드 장치와 어떻게 겹치는지, e2e(`solution-serve-test`)는 대상이 아니다, 스위트 소요 시간 변화.
- 진행: 경합이 난 스위트 하나로 먼저 옮기고 시간 · 안정성을 실측한 뒤 나머지로 넓힌다.

### D2. 풀 운영 설정 (권고: 채택)

- 풀 크기 · `acquire_timeout` · `idle_timeout` 을 환경 변수로 받는다(기본값 유지 + 오버라이드).
- 연결 옵션으로 `statement_timeout` 을 건다. DB 가 느려질 때 요청이 무한정 줄 서지 않게 한다.
- `ConnectOptions::log_slow_statements` 로 느린 쿼리를 tracing 으로 흘린다(OpenTelemetry 경로와 이어진다).

### D3. cargo-deny 도입 (권고: 채택)

- `licenses`: 허용 라이선스 목록을 강제한다. 상용 라이선스 · SBOM(ADR-040) 정책을 게이트로 만든다.
- `bans`: 「암호 백엔드는 ring 하나」(ADR-041)를 주석이 아니라 규칙으로 — `aws-lc-rs` · `aws-lc-sys` 금지, 중복 버전 경고.
- `advisories` 는 현행 `cargo-audit` + `.cargo/audit.toml` 과 겹치므로 어느 쪽으로 모을지 정한다.
- 로컬 게이트와 `security.yml` 에 넣는다. Linux 1잡이라 CI 분 소모는 작다.

### D4. `query!` / `query_as!` 컴파일 타임 검증 (권고: tracer 로 실측 후 결정)

- 엔티티 하나(예: `entities/users.rs`)를 매크로로 옮기고 `.sqlx/` 오프라인 캐시를 커밋한다. CI 는 `SQLX_OFFLINE=true`.
- 실측할 것: 마이그레이션마다 생기는 `.sqlx/` churn 크기 · 빌드 시간 변화 · 로컬에서 `cargo sqlx prepare` 를 잊었을 때의 실패 모양 · NULL 가능성 추론이 틀리는 자리(조인 · 집계)에서 쓰는 오버라이드 빈도.
- 제외 대상: `page.rs` 의 `QueryBuilder` 동적 쿼리, 테이블 이름을 조립하는 곳.
- 결과가 좋으면 엔티티 단위로 점진 이주하고 `SELECT *` 도 함께 정리한다. 나쁘면 런타임 방식을 유지하고 그 이유를 ADR 로 남긴다.

### D5. ADR-003 근거 문구 교정 (권고: D4 결정과 함께)

- 「컴파일 타임 쿼리 검증」은 지금 사실이 아니다. D4 결과에 따라 문구를 실제에 맞춘다.

### D6. squawk 마이그레이션 린터 (권고: 채택 검토)

- 마이그레이션 SQL 에서 테이블 잠금을 오래 잡는 DDL(`NOT NULL` 추가 · `CONCURRENTLY` 없는 인덱스 등)을 경고한다.
- 현장 설치본의 제자리 업그레이드를 테스트까지 갖춘 프로젝트라 잘 맞는다. 기존 79개는 기준선으로 두고 새 마이그레이션부터 검사한다.

### D7. cargo-nextest (권고: 채택 검토)

- 테스트마다 별도 프로세스로 돌고 기본으로 끝까지 실행한다. 「cargo test 는 첫 실패 바이너리에서 멈춘다」(#211) 함정이 사라지고, 느린 · 불안정한 테스트 보고가 나온다.
- 확인할 것: doctest 는 nextest 가 돌리지 않으므로 `cargo test --doc` 를 따로 둔다 · `PROBE_REQUIRE_DB=1` 판정과 소요 시간 비교.

### 채택하지 않는 것

- **ORM 전환(SeaORM · Diesel):** 권하지 않는다. 약 510곳을 옮겨도 얻는 것이 적고, sqlx + 원시 SQL 조합은 이 규모에서 흔한 선택이다. 동적 조건은 `QueryBuilder` 로 충분하다.
- **SQL 을 코드 밖 파일로 일괄 분리:** 필요 없다. 엔티티 모듈마다 SQL 을 모아 둔 현재 구조가 읽기 쉽다. 특정 쿼리가 길어지면 그때 `query_file!` 로 뺀다.

---

## 처리 결과

- **#218 Master 승인(스케줄 제안대로)** — D1 `#[sqlx::test]` 격리 · D2 풀 운영 설정 · D3 cargo-deny 를 다음 일 순서 3번으로(TASK-194 T0 · TASK-193 단일 호스트와 번갈아). D4 는 엔티티 하나로 tracer 실측 뒤 결정, D5 는 그 결과와 함께, D6(squawk)은 D3 와 함께 검토.
