# Coding Convention

> 코드 작성 규칙 — AI가 생성하는 코드와 Human이 작성하는 코드가 동일한 스타일을 유지하도록
> 명시적인 규칙을 정의한다.

---

## 사용 방법

1. **기술스택 확정 시**: `03_design_artifacts/tech_stack.md`에 기술이 확정되면, AI가 이 문서의 언어/프레임워크별 섹션을 자동으로 구성한다.
   - 확정된 기술에 해당하는 컨벤션 섹션만 존재한다.
   - 프로젝트에서 사용하지 않는 기술의 컨벤션은 포함하지 않는다.
   - 기존에 없는 기술이 선정되면 AI가 모범 사례 기반으로 초안을 제안한다.
2. **AI 자동 적용**: `CLAUDE.md` 또는 `copilot-instructions.md`에서 이 파일을 참조하므로,
   세션 시작 후 AI가 자동으로 해당 컨벤션을 따른다.
3. **추가/수정**: 팀 규칙에 맞게 각 섹션을 자유롭게 수정한다.

---

## 공통 규칙 (모든 언어)

| 항목 | 규칙 |
|------|------|
| 파일 인코딩 | UTF-8 |
| 줄 끝 | LF (모든 플랫폼 통일, `.gitattributes`로 강제) |
| 후행 공백 | 제거 |
| 최종 개행 | 파일 끝 개행 1개 |
| 대화 언어 | 한국어 |
| 코드 / 커밋 언어 | 영문 |

### 주석 규칙 (공통)

정본 = 전역 스킬 `code-comments`(모든 저장소 공통 · 원본 `lim8603/orca-extensions` 의 `skills/code-comments`) + Probe 덧붙임 [`.claude/skills/probe-code-comments/SKILL.md`](../../.claude/skills/probe-code-comments/SKILL.md)(Master #213 · 2026-12-16 공용화). 요지만 적는다.

| 항목 | 규칙 |
|------|------|
| 언어 · 형식 | 주석은 **영문만** · Rust = rustdoc(`///` · `//!`) · TS/JS = TSDoc/JSDoc(타입 표기 없이) |
| 남긴다 | 선언 머리의 목적 · 사유 · 불변조건 · 단위 · 알고리즘 · 수식 · 약어 · 어려운 조건 · 단락 구분 · `SAFETY` · allow 근거 · ADR 한 줄 포인터 |
| 걷는다 | TASK · 세션 · 마일스톤 · 슬라이스 · 백로그 번호 · Master 인용 · 결정 경위 서사 · 코드 되풀이 · 고객사 고유명 |
| TODO | `// TODO: 설명`(작업 번호 없이 — 추적은 백로그) |
| FIXME | `// FIXME: 설명 + 재현 조건` |

### Git 컨벤션 (공통)

**Commit Message (Conventional Commits)**
```
<type>(<scope>): <subject>

<body>

<footer>
```
**Types:** `feat` `fix` `refactor` `docs` `test` `chore` `perf` `ci`

**Branch Naming**
```
feature/<좌석>-<주제> · release/x.y.z · hotfix/x.y.z
예: feature/lux-standby, release/0.2.0, hotfix/0.1.1
```

### Git Workflow (Gitflow)

> 결정 = [ADR-044](../03_design_artifacts/adrs/ADR-044.md) Amendment 1. 버전은 SemVer 다. 패치 판(`z`)은 AI 가 알아서 내고 보고하며, `y` 를 올리는 판과 1.0.0 은 Master 가 정한다. 버전은 `python .cowork/tools/bump_version.py x.y.z` 로 한 번에 올린다.

**브랜치 전략**

| 브랜치 | 역할 | 갈라지는 곳 → 돌아가는 곳 |
|---------|------|----------|
| `main` | 릴리즈만 · 릴리즈마다 태그 `vX.Y.Z` | `release/*` · `hotfix/*` 만 받는다 |
| `develop` | 통합 개발 · 기본 브랜치 | `feature/*` · `release/*` · `hotfix/*` 를 받는다 |
| `feature/<좌석>-<주제>` | 기능 · 버그 수정 | `develop` → `develop` |
| `release/x.y.z` | 릴리즈 준비(버전 · 릴리즈 노트 · 릴리즈를 막는 결함만) | `develop` → `main` + `develop` |
| `hotfix/x.y.z` | 내놓은 판의 긴급 수정 | `main` → `main` + `develop` |

**머지 규칙**

| 대상 | 규칙 |
|------|------|
| feature → develop | 로컬 게이트 통과 뒤 Forge 가 `--no-ff` 로 합친다. 기록 문서(`.cowork/`)만 바꾸는 커밋은 `develop` 에 바로 한다 |
| release · hotfix → main | Quality Gate 와 CI 통과(`y` 이상의 판은 Master 승인도) → `--no-ff` · 태그 → 같은 변경을 `develop` 에도 합친다 |
| 합친 뒤 | 작업 브랜치는 지운다. `main` · `develop` 의 강제 푸시와 삭제는 막혀 있다 |

> CI 는 `main` · `develop` 푸시에만 저절로 돈다. `release/*` · `hotfix/*` 는 합치기 전에 `gh workflow run ci.yml --ref <브랜치>` 와 `gh workflow run ci-macos.yml --ref <브랜치>` 로 돌린다.

**커밋 분리 원칙**

| 커밋 유형 | 접두사 | 예시 |
|----------|---------|------|
| `.cowork/` 문서 변경 | `docs(cowork):` | `docs(cowork): update project_state for Phase 2` |
| 소스코드 변경 | `feat/fix/refactor:` | `feat(planner): add velocity limit check` |
| 테스트 변경 | `test:` | `test(planner): add boundary condition tests` |

> `.cowork/` 문서 변경과 소스코드 변경은 별도 커밋으로 분리한다.

### .cowork 파일 충돌 방지 및 해결

팀 프로젝트에서 `.cowork/` 파일의 머지 충돌을 최소화하기 위한 규칙이다.

**충돌 방지 설계**

| 파일 | 수정 범위 | 충돌 위험 |
|------|----------|----------|
| `project_state.md` | 세션 종료 시 동기화 | 중간 — push 전 pull 필수 |
| `team_board.md` | 각자 담당 행만 수정 | 낮음 — 행 단위 분리로 충돌 최소 |
| `my_state.md` | 본인만 수정 | 없음 |
| 개인 `session_logs/` | 본인만 생성, git 제외 | 없음 |
| ADR 파일 | 신규 생성 (기존 수정 듬무) | 낮음 |
| `deliverable_plan.md` | 확정 후 변경 드뭄 | 낮음 |
| `requirement_spec.md` 등 공유 문서 | 복수 팀원 수정 가능 | 중간 — docs/ 브랜치 권장 |

**충돌 발생 시 해결 우선순위**

1. **`project_state.md`**: 최신 세션 데이터 우선 — 더 최근에 갱신된 데이터 채택
2. **`team_board.md`**: 각자 담당 행은 해당 팀원의 버전 우선
3. **공유 소스 문서**: 승인된 ADR/결정 기록 우선 → 세션 로그 → 대화 내용
4. **판단 불가 시**: 두 버전 모두 보존하고 Human에게 확인 요청

---

## 크로스플랫폼 규칙

개발 환경: Windows, Linux (Ubuntu 22.04+), macOS
배포 대상: Windows Server 2019+ / Windows 10 IoT Enterprise LTSC 2021+ / Ubuntu 22.04+ (NFR-CMP-003, NFR-CMP-004)

### 필수 규칙

| 항목 | 규칙 | 위반 예시 |
|------|------|----------|
| 파일 경로 | `std::path::Path` / `PathBuf` 사용, 경로 구분자 하드코딩 금지 | `"data\\logs"`, `"data/logs"` 문자열 직접 사용 |
| 줄바꿈 | `.gitattributes`에 `* text=auto eol=lf` 설정 | CRLF 혼입으로 셸 스크립트 실행 실패 |
| TLS | `rustls` 사용 (OpenSSL 네이티브 의존 회피) | `openssl` 직접 링크 |
| protobuf | `tonic-build` 빌드 시 codegen (시스템 protoc 의존 최소화) | `protoc` 전역 설치 가정 |
| 환경 변수 | `std::env::var()` + `.env` 파일 (dotenv), OS별 기본값 분기 금지 | `if cfg!(windows) { "C:\\data" }` |
| 임시 파일 | `std::env::temp_dir()` 사용 | `/tmp/` 하드코딩 |
| 서비스 관리 | 별도 크레이트/모듈로 격리 (`#[cfg(target_os)]`) | 메인 로직에 systemd/Windows Service 코드 직접 삽입 |

### 시간 — 시계는 앞뒤로 뛴다 (TASK-194 T0 · #218)

서머타임 전환 · 시각 동기화(step) · 사람이 고친 시계 · 두 호스트의 시계 차이로 벽시계는 앞뒤로 뛴다(Master 현장: 벽시계로 「그 시각까지 대기」하던 코드가 1시간을 더 기다린 사고).

| 규칙 | 위반 예시 |
|------|----------|
| 대기 · 주기 · 타임아웃 · 경과 · 나이 판정은 **단조 시계**(`Instant` · `tokio::time` · 클라 `performance.now()`) | `SystemTime::now().duration_since(start)` 로 타임아웃 · 벽시계 목표 시각까지 sleep |
| 벽시계는 **기록 · 표시용 UTC** 로만. 순서 · 정렬 키는 단조 순번을 따로 둔다 | 파일명 벽시계 값으로 정렬 · `staged_at` 문자열 정렬로 최신 고르기 |
| 벽시계로 보존 · 삭제를 판정하면 **역행 · 급진 가드**(기동 뒤 단조 경과보다 앞서지 않는 벽시계만 믿는다). 되돌릴 수 없는 삭제는 한 원천(DB `now()`) | 시계가 하루 앞서자 녹화 · 이력 전부 삭제 |
| 호스트 사이 시각 비교(JWT · 기한 · 리스)는 한 원천으로 하거나 허용 차이를 **명시** | 라이브러리 기본 leeway 에 기대기 |
| 로컬 시간대(서머타임)는 사용자에게 보이는 달력 경계 · 표시에만, 서머타임 처리(`earliest()`)와 함께. 내부 데이터는 전부 UTC 이고, 로컬 변환은 **보는 쪽 호스트(브라우저)의 설정**으로 한다(#221) | 로직에 `Local::now()` · 서버가 로컬 시각 문자열을 저장 · 전송 |

**시험의 기다림(Master #521 · 세 좌석 토론)** — 로봇 쪽 시험(`core/probe-runtime` · `core/probe-robot` · `servers/robot` · `servers/robot-sim`)은 「무엇이 일어날 때까지」를 **로봇 시간(제어 틱 · 프레임 · 루프가 본 상태)** 으로 기다린다. 벽시계 기한 · 고정 `sleep` 만으로 기다리지 않는다 — 제어 루프는 늦게 깬 시간을 메우지 않으므로, 느린 호스트(CI macOS)에서 벽시계 기한은 정상 동작을 실패로 센다(#438 · #439 · #521 macOS 실패 다섯이 모두 이 종류). 시간을 늘리는 고침은 고침이 아니다. 게이트(`gates.py`)가 로봇 시험의 벽시계 기한을 경고로 잡는다.

로봇 주행 서버의 실시간 경로(안전 · 제어 · 장치 I/O)는 추가로 [ADR-078](../03_design_artifacts/adrs/ADR-078.md) 의 규율(기동 뒤 할당 · 잠금 제한 · 막히는 호출 금지 · 단조 절대 시각 주기)을 따른다.

### CI 매트릭스

```yaml
# GitHub Actions 기본 매트릭스
strategy:
  matrix:
    os: [ubuntu-latest, windows-latest] # macOS = ci-macos.yml
    rust: [stable]
```

- 푸시 · PR = Linux · Windows 빌드와 시험 통과 필수. macOS = 매일 밤과 릴리즈 · 핫픽스를 `main` 에 합치기 전(`ci-macos.yml`)
- WASM 빌드는 Linux runner에서만 실행 (wasm-pack)

---

## 언어/프레임워크별 컨벤션

### Rust

| 항목 | 규칙 |
|------|------|
| Edition | 2024 |
| Formatter | `rustfmt` (기본 설정, `rustfmt.toml` 필요 시 최소 커스텀) |
| Linter | `clippy` — `#[deny(clippy::all)]`, `#[warn(clippy::pedantic)]` |
| 에러 처리 | `thiserror` (라이브러리), `anyhow` (애플리케이션/서버) |
| 반환값 버리기 (신규) | `must_use` 반환값(`Result` 등)을 `let _ =` 로 버릴 때는 바로 위에 **왜 버려도 되는지** 한 줄 주석 — 실패할 수 없는 이유(앞 줄의 조건 확인 등) 또는 실패해도 되는 이유(수신자가 이미 떠남 등). 실패가 뜻이 있으면 버리지 않고 로그 · 알람으로 올린다(무언정지 금지). 소급 없음 |
| 비동기 | `tokio` (멀티스레드 런타임) |
| 직렬화 | `serde` + `serde_json` |
| 로그 | `tracing` + `tracing-subscriber` |
| 네이밍 | `snake_case` (함수/변수), `PascalCase` (타입/트레이트), `SCREAMING_SNAKE_CASE` (상수) |
| 모듈 구조 | `mod.rs` 대신 파일명 모듈 (`foo.rs` + `foo/bar.rs`) |
| 바이너리 이름 (신규) | **`<서버>-<동사>`** (이월 A11, #114) — `solution-serve` · `solution-serve-test` · `solution-migrate` · `solution-openapi` · `fleet-serve` · `fleet-openapi` · `robot-serve`. 워크스페이스의 모든 `[[bin]]` 이 **같은 `target/debug/` 에 떨어지므로** 맨 동사(`serve`)는 ① 프로세스 목록·빌드 산출물에서 주인을 알 수 없고 ② 다른 크레이트가 같은 이름을 선언하는 순간 조용히 덮어쓴다(#113 `serve`↔`serve-test` 사고와 같은 클래스). 패키지 이름 그대로 두는 것(`[[bin]]` 미선언)도 금지 — 세 번째 방식이 된다 |
| 공개 범위 | `pub(crate)` 기본, `pub` 은 크레이트 경계 API만 |
| unsafe | 금지 (FFI/WASM 바인딩 예외, 반드시 `// SAFETY:` 주석) |
| 테스트 | 단위: `#[cfg(test)] mod tests`, 통합: `tests/` 디렉토리 |
| 도메인 전이 (신규) | **sans-IO 규율 (ADR-026, #104)** — 신규 도메인 전이(플러그인 전략·상태기계)는 순수 `step(state,input)→(state',events)` 기본값: 본문에서 I/O·벽시계·`Uuid::new_v4()` 등 난수 직접 호출 금지(호출자 주입), `HashMap` 순회로 관측 가능한 순서(이벤트/디스패치) 생성 금지(정렬 컬렉션 또는 순회 전 정렬). 소급 없음 — 기존 코드는 결정론 게이트(`servers/fleet/tests/determinism.rs`, TASK-139)가 커버 |

### TypeScript (React)

| 항목 | 규칙 |
|------|------|
| 런타임 | Node 22+ (LTS) |
| 패키지 관리자 | npm |
| Formatter | 없음 — 포맷 게이트는 `eslint .` 하나(작은따옴표 관례 · #178 실측: 기본 prettier 를 돌리면 큰따옴표로 전 파일 churn) |
| Linter | ESLint (flat config) |
| UX 관례 | 화면 · 조각 착수 전 [`frontend_ux_conventions.md`](frontend_ux_conventions.md)(한 줄 규칙 35)를 대조한다 (#195) |
| 네이밍 | `camelCase` (변수/함수), `PascalCase` (컴포넌트/타입), `UPPER_SNAKE_CASE` (상수) |
| 컴포넌트 | 함수 컴포넌트 + Hooks (클래스 컴포넌트 금지) |
| 상태 관리 | Redux Toolkit (`createSlice`, `createEntityAdapter`) |
| 스타일링 | MUI `sx` prop + `styled()` (CSS 파일 최소화) |
| 타입 | `interface` 우선 (`type`은 유니온/인터섹션에만) |
| import 순서 | React → 외부 라이브러리 → 내부 모듈 → 타입 |

### API 계약 — 스키마 우선 (TASK-058 §A, #087 · Fleet 실시간 채널 ADR-025, #101)

서버 엔티티 DTO 가 계약의 SSOT 다. Rust/TS 이중 정의 드리프트(갭 G1) 재발 방지.
**같은 규칙이 Fleet 실시간 채널(WS 페이로드)에도 적용된다(ADR-025)** — 두 파이프라인 모두 서버 측 드리프트 가드 테스트(`openapi::tests::committed_openapi_json_is_current`)와 CI `gen:api*` diff 가드가 지킨다.

| 항목 | 규칙 (Solution) | 규칙 (Fleet 실시간, ADR-025) |
|------|------|------|
| 원천 | 서버 Rust DTO — `utoipa::ToSchema` derive + `servers/solution/src/openapi.rs` `ApiDoc` 등록 | WS 페이로드 타입(`servers/fleet/src/wire.rs`) — `ToSchema` derive + `servers/fleet/src/openapi.rs` 등록 |
| 산출 | `cargo run -p probe-solution-server --bin solution-openapi > servers/solution/openapi.json` (커밋 대상) | `cargo run -p probe-fleet-server --bin fleet-openapi > servers/fleet/openapi.json` (커밋 대상) |
| 클라 반영 | `cd client && npm run gen:api` → `src/api/generated.ts` (수정 금지, 커밋 대상) | `cd client && npm run gen:api:fleet` → `src/api/generatedFleet.ts` (수정 금지, 커밋 대상) |
| 갱신 시점 | 서버 DTO 를 추가/변경한 커밋에서 **openapi.json + generated.ts(Fleet 이면 generatedFleet.ts)를 함께 재생성** | 좌동 |
| 예외 | `Paged<T>` 봉투는 클라 수기 제네릭(`api/types.ts`) — 필드명은 서버 테스트 `page::tests::envelope_field_names` 가 고정 |
| list 계약 | `?page&page_size&sort=field:asc&filter[field]=v` → `{ items, page, page_size, total }`. 정렬/필터 필드는 엔티티별 `ListSpec` 화이트리스트(미허용 400) |
| 낙관 잠금 | GET 단건/UPDATE 응답에 `ETag`(updated_at 유래) · `If-Match` 불일치 = 412 → 클라 `useCrudResource`/`CrudFormDialog` conflict 처리 |
| 관제 원장 마이그레이션 (ADR-077 Am.1 · #223) | 관제 원장(`servers/fleet/migrations/`)은 **한 버전 뒤의 관제가 읽을 수 있어야 한다**(정식 릴리즈 1.0.0 부터 · #702) — 이중화 짝 · 카나리 · 자동 롤백에서 버전이 다른 두 관제가 같은 원장을 번갈아 읽는다. ① 마이그레이션은 **더하기만**(칸 · 표 · 기본값 추가) — 빼기 · 이름 바꾸기 · 뜻 바꾸기는 한 버전 뒤에(expand → contract), 옛 버전이 아직 쓰는 칸을 지우지 않는다. ② 기록 JSON(`record` · `missions` · `bindings`)에 칸을 더할 때 옛 버전이 모르는 칸을 무시하는지(`#[serde(deny_unknown_fields)]` 금지) · 새 enum 값이 옛 버전 복원을 깨지 않는지 본다. ③ 옛 버전이 도저히 읽을 수 없는 변경이면 그 마이그레이션이 `ledger.compat.min_reader` 를 자기 버전으로 올린다 — 그보다 낮은 대기는 `standby_incompatible` 로 선다. **모르고 무시하면 틀리는 칸**(정지의 범위 · 바뀐 목적지처럼 뜻이 바뀌는 것)도 읽을 수 없는 변경으로 본다(#666). ④ **리스 SQL(`lease.rs`)은 한 버전 앞 스키마에서도 돌아야 한다**(대기는 마이그레이션 없이 원장에 닿는다) ⑤ **`ledger.fleet_lease` 를 바꾸는 마이그레이션은 그 파일에서 오래 걸리는 일(채우기 · 큰 색인)과 함께 두지 않는다** — 리스는 마이그레이션 동안에도 갱신되고(#406), 표를 바꾸는 잠금은 그 마이그레이션 트랜잭션이 끝날 때까지 갱신을 세워 리스를 잃게 한다 | — |
| 좌석을 가로지르는 계약 (Master #521 · 세 좌석 토론) | 한 계약을 여러 좌석(관제 · 로봇 · 콘솔)이 나눠 소비할 때, 계약 커밋은 **저장 → 디스패치 → 소비 경로를 한 번 지나는 작은 회귀 시험**에 기본값 · 경계값(빈 값 · 0 · 상한 · 해제 시점)을 고정해 함께 넣는다. 좌석 merge 뒤 리뷰에서 경계값이 다시 나오는 일을 막는다(#521 TASK-222 S7 = 세 좌석 merge 뒤 REQ-156 – 158 에서 빈 값 · 0 · 해제 시점 · 입력 상한이 다시 나옴) | 좌동 |
| PUT 의미론 | **전체 교체** — 요청에 없는(absent) 옵션 필드는 `null`/초기값으로 덮어쓴다(`seed_pose`·`capabilities_override` 동형). 부분 갱신이 필요하면 **클라가 원본을 병합해 완전한 문서를 보낸다**(058D "폼 미표시 필드 보존" 규칙). PATCH(3상: absent=유지/null=소거)는 도입하지 않는다 — 소비처가 단일 폼 수준인 현재 규모에서 과설계이고, absent/null 구분은 codegen·폼 라이브러리 양쪽에 3상 처리를 강제한다(#102 D1, Master 승인). 재평가 트리거 = 부분 갱신 소비처가 복수가 되어 병합 실수가 실제 결함으로 나타날 때 |

---

## Appendix C — Clippy Policy & `#[allow]` Convention (Rust)

> 최초 확정: 2026-04-20 (세션 #038, TASK-123 §A).
> 참조: TASK-123 §A–H 시리즈 (Workspace Pedantic Drift 전량 정리, clippy 1.94.1 기준).
> 재사용 범위: 이후 rustc/clippy 업그레이드 (1.95, 1.96, ...) 에서도 동일 정책 적용. 본 Appendix 는 "언어/프레임워크별 컨벤션 → Rust" 섹션의 구체 규약으로서 작동한다.

### C.1 Lint Group 정책 (Workspace Baseline)

| 구분 | 정책 | 위치 |
|------|------|------|
| `clippy::all` | **deny** — errors 로 격상 | `[workspace.lints.clippy]` in root `Cargo.toml` |
| `clippy::pedantic` | **warn** — CI 의 `-D warnings` 를 통해 실질 gate | 동상 |
| `unsafe_code` | **forbid** (`[workspace.lints.rust]`) | 동상 |

**"workspace clippy 0 warnings" 기준선 의미**:
- `cargo clippy --workspace --all-targets` 기준.
- `tests` 포함 (`--all-targets` 가 포함).
- 새로 추가되는 코드도 동일 기준 — PR 머지 전 clippy 통과 필수.
- TASK-123 §H 완료 후 CI 에 `-D warnings` 을 추가하여 회귀 방지.

### C.2 `#[allow]` 사용 규약 (5원칙)

1. **최소 scope 원칙** — 함수 / 변수 / expression 수준에 attribute 부착. 모듈 `#![allow]` 는 모듈 성격과 일치할 때만. 크레이트 `#![allow]` 는 **금지**.
2. **필수 rationale 원칙** — 모든 `#[allow(...)]` 직전 줄에 주석. 경계조건 / 관용 표기 / 성능 근거 등 **왜 예외인지** 를 명시.
3. **증명 가능성 원칙** — 경계조건이 증명되지 않은 cast 는 `#[allow]` 금지. 실제 bound check 또는 `.try_into()` 로 해결.
4. **검토 단위 원칙** — PR 리뷰어는 rationale 누락 시 reject. 신규 `#[allow]` 는 TASK-123 Appendix C 기준 matrix 에 부합해야 함.
5. **만료 원칙** — 임시 허용 (예: legacy migration 기간) 은 `TODO:` 주석(무엇이 끝나면 걷는지 영문 한 줄)과 함께 사용하고, 추적은 백로그가 든다(#213 — 주석에 작업 번호를 적지 않는다).

**기본 템플릿**:

```rust
// SAFETY: grid index bounded by width*height ≤ usize::MAX/4 (guaranteed by TraversalGrid::new)
#[allow(clippy::cast_possible_truncation)]
let idx = (y * width + x) as usize;

// RATIONALE: mathematical convention — sinr_cosp / siny_cosp from Euler angle formula
//            (see ISO 9001 rotation sequence); rename would reduce readability.
#[allow(clippy::similar_names)]
{
    let sinr_cosp = 2.0 * (self.w * self.x + self.y * self.z);
    let siny_cosp = 2.0 * (self.w * self.z + self.x * self.y);
    // ...
}
```

### C.3 Lint Triage Matrix

> 각 lint 별 **기본 대응 방향**. 실제 적용은 크레이트별 세션 (Phase C~G) 에서 Appendix 기준으로 판단. 특수 케이스는 근거 주석과 함께 예외 허용.

#### 수치 cast 계열

| Lint | 기본 대응 | 근거 / 예시 |
|------|----------|------------|
| `cast_possible_truncation` | `// SAFETY:` + `#[allow]` | 시뮬 domain 의 `f64 → i32/usize` 캐스트가 의도적 (grid index, timestamp_ms) |
| `cast_sign_loss` | `// SAFETY:` + `#[allow]` | `i64 → u64` monotonic counter, `i32 → usize` 양수 guaranteed |
| `cast_precision_loss` | `// SAFETY:` + `#[allow]` | `i64 → f64` 시각 표현, 정밀도 손실이 용인되는 범위 내 |
| `cast_lossless` | 실제 fix (`from` / `into` 사용) | `u8 → u32` 등 무손실 변환은 명시적 `.into()` 권장 |
| `cast_possible_wrap` | `// SAFETY:` + `#[allow]` 또는 `.try_into()` | `usize → i32` 등, 실사용 범위가 i32 범위 내임이 명백할 때 |

#### Float 비교

| Lint | 기본 대응 | 근거 / 예시 |
|------|----------|------------|
| `float_cmp` (production) | `(a - b).abs() < EPS` 또는 도메인 `approx_eq()` | epsilon 선택은 도메인별 (1e-6 for positions, 1e-9 for quaternions) |
| `float_cmp` (tests) | `approx` crate 사용 | `assert_relative_eq!(actual, expected, epsilon = 1e-6)` 또는 `assert_abs_diff_eq!` |
| `float_cmp` (bit-exact) | `// RATIONALE: bit-exact sentinel` + `#[allow]` | 확정 sentinel (`0.0`, `1.0`, `f64::INFINITY`) 비교만 허용 |

**`approx` crate 도입 규약**:
- workspace `[dev-dependencies]` 로 `approx = "0.5"` 등록 (Phase C 의 첫 사용 시점).
- production 코드에서는 사용하지 않음 (도메인 epsilon 판단을 강제하기 위해).

#### 도큐멘트 / API 표면

| Lint | 기본 대응 | 근거 / 예시 |
|------|----------|------------|
| `doc_markdown` | 실제 fix (백틱 감싸기) | `e.g. \`execute_wi\`` 형태로 identifier 감싸기. auto-fix 안전 |
| `must_use_candidate` | 실제 fix (`#[must_use]` 추가) | builder / query 함수에 붙이면 API 가독성 향상. 단, side-effect free 만 |
| `missing_errors_doc` | 실제 fix (doc 추가) | `# Errors` 섹션 추가. 단순 반환 문서가 충분한 경우 `#[allow]` 허용 |
| `missing_panics_doc` | 실제 fix (doc 추가) | `# Panics` 섹션. debug_assert 는 제외, release panic 만 기술 |

#### 네이밍

| Lint | 기본 대응 | 근거 / 예시 |
|------|----------|------------|
| `similar_names` | 수학/도메인 관용표기는 `#[allow]` + 공식 주석 | `sinr_cosp/siny_cosp`, `ku/ki/kd` PID, 도메인 약어 |
| `many_single_char_names` | 쿼터니언/벡터 은 `#[allow]` + 관용 주석 | `w, x, y, z` 쿼터니언, `p, q, r` 각속도 |
| `used_underscore_binding` | 실제 fix (underscore 제거 또는 `#[allow(dead_code)]`) | 유지 필요시 `_unused` 명시적 명명 |
| `module_name_repetitions` | 실제 fix 또는 재네이밍 | 대부분 실제 fix 권장. 단, 도메인 표현력이 더 중요하면 `#[allow]` |

#### 제어 흐름 / 구조

| Lint | 기본 대응 | 근거 / 예시 |
|------|----------|------------|
| `single_match_else` | 실제 fix (`if let ... else` 로 전환) | 가독성 향상 |
| `manual_let_else` | 실제 fix (`let ... else` 구문) | edition 2024 let-chain 적극 활용 |
| `manual_midpoint` | 실제 fix (`a.midpoint(b)` 사용) | 표준 메서드 활용 |
| `needless_range_loop` | 실제 fix (`iter().enumerate()`) | 관용적 Rust |
| `redundant_closure_for_method_calls` | 실제 fix (method reference) | `.map(|x| x.foo())` → `.map(Foo::foo)` |
| `uninlined_format_args` | 실제 fix 또는 `#[allow]` | 복잡한 `tracing::info!` 는 가독성 우선 `#[allow]` 허용 |
| `collapsible_if` | 실제 fix (edition 2024 let-chain `if let ... && let ...`) | |
| `too_many_lines` | 구조 리팩터 고려 → 과하면 `#[allow]` + rationale | state machine 같이 분할이 오히려 가독성 저하되는 케이스 존재 |

#### 기타

| Lint | 기본 대응 | 근거 / 예시 |
|------|----------|------------|
| `unnecessary_literal_bound` | 실제 fix (bound 제거) | 대부분 trivial |
| `unused_self` | 상황별 — private 은 free fn 화, trait impl 은 `#[allow]` | trait 계약상 필요한 receiver |
| `neg_cmp_on_partial_ord` | NaN 가드 의도 보존 (`is_finite() && > 0.0`) | NaN 시 false 반환 의도 명시 |
| `manual_range_contains` | 실제 fix (`(a..=b).contains(&v)`) | auto-fix 안전 |

### C.4 Auto-fix 프로세스 규약 (TASK-123 §B 참조)

- `cargo clippy --fix --workspace --allow-dirty --all-targets` 로 일괄 적용 가능. 단, 아래 조건 충족 후:
  1. Baseline 테스트 pass 확인 (`cargo test --workspace`)
  2. Working tree clean (또는 WIP commit 후)
  3. Auto-fix 실행 후 `git diff --stat` 로 변경 규모 파악
  4. **의심 lint 는 개별 확인**: `manual_let_else` / `single_match_else` 등 구조 변경은 semantic 등가성 확인
  5. Post 테스트 pass 확인 (`cargo test --workspace`)
- 커밋 분리: `refactor(clippy-<version>): auto-fix pass` 단독 커밋.

### C.5 Module-level `#![allow]` 허용 사례

- FFI 바인딩 모듈의 `cast_sign_loss` / `cast_possible_truncation` (C ABI 특성)
- 자동 생성 코드 모듈 (tonic-build / prost-build 출력)
- 벤치마크 / 예제 모듈 (`examples/`, `benches/`)

그 외는 **function 이하 scope 로 좁힐 것**.

### C.5b `unwrap` / `expect` 게이트 (RSK-014 ③ · TASK-140, 세션 #171)

최초 확정: 2026-08-23 (세션 #171). 적용 범위 = 프로덕션 경로 전체.

**게이트** — `[workspace.lints.clippy]` 에 `unwrap_used = "deny"` · `expect_used = "deny"`.
`all`·`pedantic` 그룹은 `priority = -1` 로 내려야 한다(그러지 않으면 clippy 가
`lint_groups_priority` 로 테이블 자체를 거부한다). `core/probe-system` 은 workspace 테이블을
쓰지 않으므로 같은 두 줄을 자체 `[lints.clippy]` 에 재진술한다(C.9 ② 참조).

**왜 90건을 그대로 두지 않았는가** — 스텀이 unwrap 하면 테스트 한 번을 잃고, 드라이버가
unwrap 하면 현장의 로봇을 잃는다. 게이트는 **첫 실물 디바이스 드라이버 착수 전에**
서 있어야 한다(RSK-014 ③ 트리거).

**테스트 경계** — `clippy.toml` 의 `allow-unwrap-in-tests` · `allow-expect-in-tests` 를
켜 둔다. 다만 이 설정은 **`#[test]` 함수에만 닿고 그 함수가 부르는 헬퍼에는 닿지
않는다.** 따라서 헬퍼를 두는 자리만큼 예외를 적는다:

| 자리 | 표기 |
|---|---|
| `tests/*.rs` · `examples/*.rs` (각각 독립 크레이트) | 파일 머리에 `#![allow(clippy::expect_used, clippy::unwrap_used)]` + 근거 주석 |
| `#[cfg(test)] mod` 안의 헬퍼 | 그 모듈 첫 줄에 같은 내부 attribute |

⚠ **C.2 ①(크레이트 `#![allow]` 금지)의 범위 명확화** — 그 금지는 **출하되는**
크레이트(lib·bin)에 걸린다. 테스트·예제 바이너리는 그 자체가 한 개의 모듈이며 패니이
곳 산출물이므로 이 표의 두 줄은 예외가 아니라 C.5 (벤치·예제 모듈) 의 연장이다.

**프로덕션 경로에 살아남는 unwrap/expect** — 오류가 아니라 **주장**이므로 그렇게
적는다:

```rust
#[expect(
    clippy::expect_used,
    reason = "unreachable: the manifest is all String fields, so serde_json cannot fail. RSK-014 (3) / TASK-140"
)]
```

`allow` 가 아니라 **`expect`** 를 쓴다 — 그 자리가 더 이상 unwrap 하지 않게 되는 날
attribute 자체가 「불충족된 기대」 경고를 낸다. 실제로 #171 에서 한 건을 이렇게 잡았다 — `MqttConduitAdapter` 의 고유 impl 블록에
붙인 attribute 가 정작 해당 lint 를 하나도 덮지 않아서, 그 줄이 불필요하다는 것을
컴파일러가 먼저 말해 주었다.

**판정 기준** — `Result` 로 전환할 수 있으면 전환한다. 전환하지 않는 사유는 셋 중
하나여야 하고, 그 이유를 `reason` 에 쓴다:

1. **도달 불가** — 불변식이 패니을 막는다(예: 전부 `String` 인 구조체의 `serde_json`,
   단일 태스크 DAG 의 순환 검사).
2. **담을 그릇이 없음** — 시그니처가 무오류거나(`fn readout(&self) -> Readout`),
   `LazyLock` 초기화처럼 `Result` 를 돌려줄 자리가 없다.
3. **빨리 죽는 것이 안전** — 안전 hot path 의 poisoned lock. 가드를 복구하면 정합성을
   알 수 없는 값을 모션 게이트에 먹이게 된다.
4. **기동 실패** — OS 가 쓰레드 생성을 거부하면 프로세스가 아예 못 뜼므로 돌려줄
   호출자가 없다.

⚠ **실제 디바이스 드라이버에는 3번이 적용되지 않는다.** 게이트가 있는 이유가
그것이다 — #171 은 `probe-device-gamepad` 의 poisoned lock 을 `DeviceError::InvalidState`
로 바꿨다. 스텀과 드라이버가 같은 모양을 가지면 게이트는 아무것도 걸러내지 못한다.

### C.6 `approx` Crate 사용 가이드

```toml
# root Cargo.toml
[workspace.dependencies]
approx = "0.5"
# ...

# 크레이트별 Cargo.toml
[dev-dependencies]
approx = { workspace = true }
```

```rust
#[cfg(test)]
mod tests {
    use approx::{assert_abs_diff_eq, assert_relative_eq};

    #[test]
    fn foo() {
        // 절대 오차 기준 (상수 비교)
        assert_abs_diff_eq!(actual, 1.0, epsilon = 1e-6);

        // 상대 오차 기준 (계산 결과 비교)
        assert_relative_eq!(actual, expected, epsilon = 1e-6, max_relative = 1e-4);
    }
}
```

### C.7 TASK-123 시리즈 참조 링크

- `.cowork/04_implementation/tasks/TASK-123.md` — Policy & Convention (이 Appendix 의 정문)
- `.cowork/04_implementation/tasks/TASK-123.md` — Workspace auto-fix pass
- `.cowork/04_implementation/tasks/TASK-123.md` — probe-device + probe-math
- `.cowork/04_implementation/tasks/TASK-123.md` — probe-robot
- `.cowork/04_implementation/tasks/TASK-123.md` — probe-localization-reflector + probe-perception-traversal-grid
- `.cowork/04_implementation/tasks/TASK-123.md` — probe-navigation-hierarchical-mppi + probe-runtime
- `.cowork/04_implementation/tasks/TASK-123.md` — probe-tests + 나머지 작은 크레이트
- `.cowork/04_implementation/tasks/TASK-123.md` — 최종 검증 + CI `-D warnings` gate

### C.8 검증 상태

- **2026-04-20 (세션 #038)**: Appendix 확정. TASK-123 §B–H 실행 전이므로 "workspace 0 warnings" 는 미달성 상태.
- **2026-04-22 (세션 #045)** — **VERIFIED at commit `55fa969`** (TASK-123 §H H1 완료 시점, 이 Appendix 의 이후 docs 커밋 직전):
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings, 0 errors**
  - `cargo test --workspace`: **1162 passed / 0 failed / 2 ignored**
  - `cargo fmt --all -- --check`: **clean**
  - `cargo build --workspace --release`: **clean**
  - 시리즈 누적: 537 → 0 warnings (TASK-123 §A–H)
  - CI gate (`.github/workflows/ci.yml`): `cargo clippy --workspace --all-targets -- -D warnings` 3-OS matrix (Ubuntu / Windows / macOS) 에서 강제
  - Over-allow audit (H1): 101건 `#[allow(clippy::...)]` 전수 감사 결과 → unnecessary allow 1건 제거 (probe-device `pixel_to_point`), cast_* SAFETY 주석 누락 9건 보강, stub `unnecessary_literal_bound` RATIONALE 3건 추가. 시리즈 누적 100건 `#[allow]` 모두 rationale 존재 확인
  - Proto 예외: `proto/probe-proto` 는 tonic-build auto-generated 이므로 workspace lints 미적용 (명시적 NOTE 주석 추가)
  - FFI 예외 (TASK-124, 2026-04-22 #047): `core/probe-system` 은 workspace `unsafe_code="forbid"` 대신 자체 `[lints.rust] unsafe_code="deny"` + Windows PDH FFI 모듈만 `#[allow(unsafe_code, reason=...)]` 적용. 선례 패턴 재사용

### C.9 Workspace Lints 예외 (Auto-generated / FFI 코드)

두 가지 카테고리의 workspace lints 예외가 존재한다. 추가 예외는 본 섹션에 먼저 등록한 뒤 Cargo.toml 에 반영한다.

**(1) Auto-generated 코드**: `proto/probe-proto/Cargo.toml` 은 workspace lints 에서 의도적으로 제외. tonic-build 가 빌드 시 생성하는 gRPC 코드가 pedantic clippy 규칙을 따르지 않음 (ex: `too_many_lines` 117건). 공식 tonic 도 같은 접근. 해당 크레이트의 Cargo.toml 에 NOTE 주석으로 근거 명시. 다른 auto-generated 크레이트 추가 시 동일 패턴 적용.

**(2) FFI 코드 (TASK-124 신규)**: `core/probe-system/Cargo.toml` 은 workspace `unsafe_code="forbid"` 를 자체 `unsafe_code="deny"` 로 완화 (forbid 는 `#[allow]` 로 override 불가). Windows PDH FFI (`src/io_backend.rs` `windows_pdh` 모듈) 에 한정하여 모듈 레벨 `#[allow(unsafe_code, reason="...")]` + 각 `unsafe` 블록에 `// SAFETY:` 주석 부착. 그 외 코드 경로는 workspace 기본 lints 유지. 신규 FFI 크레이트 추가 시 동일 패턴 적용 (예외 범위는 FFI 블록 최소 단위, crate-wide `#![allow]` 금지).
