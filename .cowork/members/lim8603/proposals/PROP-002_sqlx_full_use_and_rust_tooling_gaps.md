# Change Proposal

> 공유 영역 변경 제안 — sqlx 를 절반만 쓰고 있는 상태를 정리하고, 러스트 엔터프라이즈 도구 중 비어 있는 자리를 채운다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-002` |
| 제안자 | AI (Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) — Master 검토용 |
| 대상 파일 | `servers/solution/` (테스트 · 풀 설정 · 쿼리), `03_design_artifacts/adrs/ADR-003_EventLog_Storage_Pipeline.md`(근거 문구), `.github/workflows/`(도구 게이트), 신규 `deny.toml` |
| 상태 | **Partially Approved (#218)** — D1 · D2 · D3 승인 · D4 tracer 뒤 결정 · D5 는 D4 와 함께 · D6 은 D3 와 함께 검토 · **#219: D2 · D3 Done · D1 = A안(Master #219) · D6 = 이중화 때 Fleet 만 권고 · #220: D1 Done** |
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
- **#219 D2 Done** `c385114f` — `PoolConfig`(`DATABASE_POOL_MAX` 5 · `DATABASE_ACQUIRE_TIMEOUT_SECS` 30 · `DATABASE_IDLE_TIMEOUT_SECS` 600 · `DATABASE_STATEMENT_TIMEOUT_SECS` 60 · 0 = 없음). 기본값은 풀 크기 · 대기 · 유휴를 그대로 두고 `statement_timeout` 60 초만 새로 건다. **마이그레이션은 풀 앞에서 제 연결로, 시간 제한 없이** 돈다 — 현장 제자리 업그레이드가 큰 표를 고쳐 쓰다 잘리지 않게. 느린 쿼리 경고는 sqlx 기본(1 초 · warn)이 이미 하고 있어 문턱 설정은 두지 않았다(`log` 의존성이 새로 필요해서). 테스트 `pool.rs`(1 초 제한에 `pg_sleep(3)` → 57014 · 변이 실패 확인) · 설정 단위 테스트. `deploy/README.md` 표 · `.env.example`. Fleet 원장 풀은 대상 밖(이미 acquire 제한이 있고, 보존 정리 같은 긴 문장이 있어 따로 본다).
- **#219 D3 Done** `daee5f45` — `deny.toml`: 라이선스 허용 목록(허용형만 · 카피레프트는 이중 라이선스의 상용 쪽을 묶는다 · ADR-045) · 금지(`aws-lc-rs` · `aws-lc-sys` · `openssl` · `openssl-sys` — 암호 백엔드 ring 하나 · ADR-041) · 중복 버전 경고(현재 44) · 출처(모르는 레지스트리 · git 거부). 우리 AGPL 크레이트는 private 로 건너뛰기 위해 **모든 크레이트가 `publish = false` 를 상속**한다(실수 발행도 막힌다). 취약점은 cargo-audit(`.cargo/audit.toml` 판정문)에 그대로 두어 목록이 둘로 갈리지 않게 했다. `security.yml` audit 잡에 단계 추가(푸시 · PR 은 보고 · 수동 dispatch 가 게이트 — ADR-040 과 같은 틀) · `dev_environment_guide` §3-2 로컬 게이트. 변이 둘(ring 금지 → bans 실패 · private 무시 끔 → licenses 실패) 확인. **`.github/` 변경 = 10/1 뒤 첫 풀런에서 확인.**
- **#219 D1 멈춤 — Master 판단 대기.** `#[sqlx::test]` 는 `DATABASE_URL` 만 읽고 DB 가 없으면 스킵하지 않고 패닉한다. CI 3 OS 매트릭스는 DB 없이 `cargo test --workspace`(`ci.yml`)를 돌리며 「DB 없으면 스킵」 관례에 기대고 있어 옮긴 테스트가 거기서 빨개진다. 실측: 새 DB + 마이그레이션 81 = 테스트당 ≈ 1.4 초. 경합 난 테스트 = `bootstrap_seeder_noops_while_an_active_admin_exists`(전체 사용자 수 전후 비교), 옆의 `first_boot_seeds_both_bootstrap_seats` 는 이미 임시 DB 를 손으로 만든다.
- **D6 검토(#219)** — 두 서버 모두 마이그레이션을 **서비스 전에** 돌린다(Solution = 바인드 전 · Fleet = 접수 열기 전) → 잠금 경합 상대가 없어 지금은 이득이 작다. 단 **이중화(TASK-193 R7~)** 에서 백업 · 새 버전이 기동하며 **메인이 쓰는 원장에** 마이그레이션을 걸면 그때부터 잠금이 실제 문제다 → Fleet 마이그레이션에 한해 이중화 착수 때 도입 권고.
- **#219 Master 「A안으로 선정」** — D1 은 `#[sqlx::test]` 대신 **공용 임시 DB 도우미**(`TEST_DATABASE_URL` 서버에 테스트 전용 DB · 마이그레이션 · 끝나면 DROP · DB 없으면 스킵 · `PROBE_REQUIRE_DB` 면 단언)를 두고, 자기 DB 가 필요한 테스트(전역 상태를 단언하는 것)에만 쓴다. 다음 세션에 진행.
- **#220 D1 Done (A안)** — `tests/common/mod.rs` 의 `scratch_database()` → `ScratchDb`(`probe_scratch_<suite>_<hex>` · 전체 마이그레이션 · 관리 연결 / `CREATEDB` 없으면 스킵 관례 · **삭제는 `Drop`** 이라 단언이 패닉해도 남지 않는다). `auth.rs` 두 테스트를 옮겼다 — 경합 테스트는 임시 DB 에 이름 바꾼 관리자 한 명을 심고 시더 뒤 `users` 가 그 한 명뿐임을 단언한다. `pool.rs` 에 스코프 끝 · 패닉 두 경로의 삭제 테스트(변이 확인). Master 가 Opus 의 「소비자 하나라 이르다」 재론을 물리고 A안 유지 — **두 번째 소비자 = 1.0.0 마이그레이션 통합본 검증**(순차 적용 DB ↔ 통합본 DB 스키마 비교 · #197 결정).
