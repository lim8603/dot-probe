# Verification Evidence

> 검증 근거 인덱스 — 테스트, 리뷰, NFR, 릴리즈 readiness 근거를 한곳에서 요약하고 연결한다

---

## 목적

이 문서는 Verify 단계에서 생성되는 근거를 **게이트 판정용 canonical 인덱스**로 정리한다.

- 세션 로그나 개별 Task 문서에 흩어진 검증 근거를 빠르게 복원한다
- Gate 4, Gate 5 판정 시 "무엇이 검증되었고 어디에 근거가 있는가"를 한 번에 보여 준다
- 원본 로그, 스크린샷, 외부 리포트를 이 문서에 복제하지 않고 **요약 + 위치 링크**만 유지한다
- TDD처럼 테스트량이 누적되는 프로젝트에서도, 이 문서는 로그 저장소가 아니라 **신뢰 가능한 증거 인덱스**로 유지한다

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-001~INT-008, 현재 활성 INT-005 |
| 관련 Milestone | MS-003, MS-005, MS-007, workspace 공통 |
| 관련 Test Strategy | `test_strategy.md` |
| 관련 Test Case | `test_case.md` |
| 버전 | 프로젝트 기준 |

---

## 운영 원칙

- 증거의 유효 범위는 **대상 commit/빌드·실행일·환경/구성·시나리오**로 명시한다. 명령/절차와 결과 위치를 연결하고, 실행 주체가 AI인지 Human인지 구분한다. dirty 작업 트리면 변경 범위도 남긴다.
- 전체 테스트 개수나 로컬 Pass를 제품 전체/다른 환경의 Pass로 확장하지 않는다. 설정·권한·배포물 변경은 선언, 소비 코드, 실제 사용 환경까지 이어지는 경로를 확인한다.
- 관련 코드·계약·환경이 달라지면 이전 Pass는 이력으로 보존하고 현재 판정은 재검증 또는 미검증으로 표시한다. 관련 없는 변경 때문에 전체 테스트를 반복하지 않는다.
- CI/수동 검증을 연기하면 **마지막 검증 revision, 미검증 범위, 담당, 재실행 시점/조건**을 `Open Evidence Gaps`에 남긴다. 비용 때문에 연기한 검증도 Pass로 바꾸지 않는다. 공유 상태에는 공백 ID와 링크만 둔다.
- Task 완료·프로젝트 건강 상태·릴리즈 준비 상태를 구분한다. Green은 Gate 통과 증거가 아니다. 게이트는 해당 대상과 필수 범위의 유효한 근거로 판단하고, 수용한 예외는 승인자·이유·후속 조건을 기록한다.
- 검증 결과나 이월 조건이 바뀐 실행 사이클 종료 시 관련 EV/GAP와 현재 Gate 요약을 갱신한다. 과거 Gate 판정은 버전/날짜를 표시해 현재 판정과 구분한다.

- 이 문서는 Verify/Release 판정의 **증거 요약 인덱스**다.
- 상세 절차와 기대 결과는 `test_strategy.md`, `test_case.md`, `review_checklist.md`, 관련 `TASK-*` 문서에서 관리한다.
- 원본 실행 로그, 외부 리포트, 측정 결과 원문은 원래 위치에 두고, 이 문서에는 무엇을 입증하는지와 위치만 적는다.
- 가능하면 Gate 4, Gate 5 항목은 `EV-*` ID로 추적한다.
- 근거가 아직 부족하면 삭제하지 말고 `Open Evidence Gaps`에 남긴다.

---

## 근거 영역 요약

| 영역 | 최근 상태 | 주요 근거 문서 | 마지막 갱신일 | 비고 |
|------|----------|----------------|--------------|------|
| Review Evidence | In Progress | `04_implementation/review_checklist.md`, 세션 로그 #073/#077/#079 | 2026-07-08 | MS-005/TASK-136 리뷰 근거는 세션 로그에 존재, 본 문서에는 핵심 인덱스만 승격 |
| Test Execution Evidence | Ready (Build 범위) | 본 문서 `EV-*`, `test_case.md`, 관련 실행 로그/리포트 | 2026-07-27 | Rust workspace + client lint/build/unit + **실앱 브라우저 E2E**(EV-007) 로컬 통과. Storybook 빌드 증거(EV-004)는 ADR-032 은퇴로 Superseded |
| NFR Evidence | Partial | `test_strategy.md`, `risk_register.md` | 2026-07-08 | 성능/대규모 동시성/현장 네트워크 NFR은 아직 별도 실측 필요 |
| Release Readiness Evidence | Partial | `quality_gate.md`, `project_state.md`, `deliverable_plan.md` | 2026-07-08 | Build 검증은 양호하나 Gate 5용 공식 산출물/검증 추적은 미완 |

---

## Evidence Index

| EV ID | 유형 | 검증 대상 / 범위 | 판정 | 관련 Gate | 원본 근거 위치 | 마지막 갱신일 | 대상 revision / 환경 / 실행자 (비고) |
|-------|------|------------------|------|-----------|----------------|--------------|------|
| EV-001 | Unit / Integration / E2E | Rust workspace 전체 `cargo test --workspace` | Pass | Gate 4 | 로컬 실행 결과(세션 #082): `cargo test --workspace` | 2026-07-08 | 전체 workspace 테스트 및 doctest 통과 |
| EV-002 | Lint / Convention | Rust fmt + clippy 기준선 | Pass | Gate 4 | 로컬 실행 결과(세션 #082): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | 2026-07-08 | fmt clean, clippy 0 warning |
| EV-003 | Client Build / Lint / Unit | React client build/lint/unit | Pass | Gate 4 | 로컬 실행 결과(세션 #082): `npm run build`, `npm run lint`, `npx vitest run` | 2026-07-08 | Vitest 9 files / 44 tests 통과. Build chunk size warning은 있음 |
| EV-004 | Client Component Build | ~~Storybook 정적 빌드~~ | **Superseded (#116)** | Gate 4 | ~~로컬 실행 결과(세션 #082): `npm run build-storybook`~~ | 2026-07-27 | **ADR-032 로 Storybook 은퇴** — 이 증거 경로는 더 이상 존재하지 않는다(`build-storybook` 스크립트 제거). 2026-07-08 판정 자체는 당시 사실이므로 삭제하지 않고 상태만 갱신한다. **대체 증거 = EV-007**(실앱 브라우저 E2E) — 컴포넌트 단독 렌더가 아니라 실제 조작으로 같은 표면을 덮는다 |
| EV-007 | Client E2E (Browser) | 실앱 브라우저 E2E — Playwright `npm run e2e` (`solution-serve-test` + vite 기동 전제) | Pass | Gate 4 | 로컬 실행 결과(세션 #116): **48 passed** (setup 1 + seed 1 + spec 46) | 2026-07-27 | **EV-004 대체.** 로그인·기준정보 9뷰·솔루션·레이아웃 편집기·관제·RBAC 읽기전용을 실서버 상대로 조작 검증. 고정 데모 시드(#115 A9)로 실행 간 화면이 결정적 |
| EV-005 | CI Gate | GitHub Actions client job에 Vitest 추가 | Pass | Gate 4 | `.github/workflows/ci.yml` | 2026-07-08 | client lint/build 외 `npx vitest run`을 CI에 추가 |
| EV-006 | WASM Build | `probe-world`, `probe-event` wasm-pack build | Deferred | Gate 4 / Gate 5 | `.github/workflows/ci.yml` wasm job | 2026-07-08 | 로컬에는 `wasm-pack` 미설치. CI에서 설치 후 빌드하도록 구성되어 있음 |

---

## Gate 판정 메모

| Gate | 판정 상태 | 핵심 EV ID | 요약 | 비고 |
|------|-----------|------------|------|------|
| Gate 4 | Partial / Build 범위 Ready | EV-001~EV-006 | 현재 Build 범위의 코드 품질과 자동 테스트는 Green. 공식 테스트 전략/케이스 추적은 추가 승격 필요 | MS-007 기능 전체 완료 판정은 아직 아님 |
| Gate 5 | Partial | EV-001~EV-006 | Release용 NFR/문서 산출물/공식 test case 추적은 아직 부족 | Deliver 단계 전 보완 필요 |

---

## Open Evidence Gaps

| ID | 항목 / 마지막 검증 revision | 미검증 범위 | 담당 / 재실행 시점·조건 | 상태 |
|----|------|------------|----------|------|
| GAP-001 | Test Strategy/Test Case 상세화 | 실제 테스트는 풍부하나 `test_strategy.md`/`test_case.md`가 아직 템플릿 수준 | 현재 Gate 판정에 필요한 핵심 `TS-*`/`TC-*`부터 점진 등록 | Open |
| GAP-002 | WASM 로컬 재현 | 로컬 Windows 환경에 `wasm-pack` 미설치 | 필요 시 로컬 설치 또는 CI 결과로 대체 확인 | Deferred |
| GAP-003 | NFR 실측 | 100대 관제 성능, 네트워크 지연, rumqttd 부하 등 NFR 실측 근거 부족 | 관련 Milestone/Task 착수 시 성능 시나리오와 EV ID 등록 | Open |
