---
name: probe-code-cleanup
description: Probe 저장소에서 코드 정리 · 다이어트(TASK-262 등)를 계획 · 감사 · 실행 · 검토할 때, 전역 `code-cleanup` 스킬(공통 기준)에 더하는 Probe 전용 기준 — 남겨야 하는 사례(WASM 커널 · 예정된 구현 · 안전 쪽), 지울 때 함께 할 것(proto reserved · openapi · gen:wasm · 마이그레이션 금지), 실측할 DB, 게이트. 전역 `code-cleanup` 을 먼저 불러온 뒤 함께 읽는다.
---

# 코드 정리 기준 — Probe 덧붙임

정리 기준의 **정본은 전역 스킬 `code-cleanup`** 이다(원본 `lim8603/orca-extensions` 의 `skills/code-cleanup/SKILL.md`). 이 파일은 Probe 에서만 더하는 기준이고, 공통 기준과 같은 절 번호를 쓴다. 둘이 어긋나면 이 파일을 따른다.

- 기준의 출처 = `TASK-262.md` §0(Master #558 다이어트 기준) · §2A(재집계 · Master 결정) · 도메인 원칙 `domain_principles.md`(오더 유실 금지 · 무언정지 금지 · 안전 최우선)로 먼저 판정한다.
- 정리 중 주석은 `code-comments` + `probe-code-comments`.

## 3. 지운다 — Probe 에서 함께 할 것

- **proto** — 지운 필드 · 값은 번호와 이름을 모두 `reserved`. 그 계약을 쓰는 세 쪽(Solution · 관제 · 대역 관제 `servers/solution/src/test_support/stand_in_fleet.rs`)과 order-sim · robot-sim 을 함께 고친다.
- **OpenAPI** — DTO · 핸들러 문서가 바뀌면 `cargo run -p probe-solution-server --bin solution-openapi > servers/solution/openapi.json`(관제도 같은 방식) → `client/` 에서 `npm run gen:api` · `gen:api:fleet`.
- **WASM 커널 크레이트**(`client/scripts/wasmSource.ts` `WASM_CRATES`)를 고치면 `npm run gen:wasm` 과 `SOURCE_HASH` 를 같은 커밋에(훅이 막는다).
- **마이그레이션 SQL 은 고치지 않는다**(체크섬). 열을 바꿔야 하면 새 마이그레이션.
- `ci.yml` · `Cargo.lock` 이 바뀌면 CI 정책(진입점 §CI) 대상 — CI 분이 없으면 Windows 전체 + WSL 전체 게이트로 대신한다.
- 화면 · 로캘(`client/`)은 Lux 몫 · 로봇 쪽 크레이트는 Pulse 몫 — 지운 서버 이름이 남은 로캘 키 · 시험은 좌석에 넘긴다.

## 4. 남긴다 — Probe 사례

| 사례 | 근거 |
|---|---|
| **WASM 커널 크레이트**(`probe-world` · `probe-event` · `probe-math` · `probe-motion`)의 판정 코드 · WASM 바인딩 · 빌드 · 바인딩이 부르는 메서드 — 콘솔이 아직 부르지 않아도 | ADR-112 — 콘솔과 서버가 같은 판정 = 같은 시뮬레이션 (TASK-262 S1 이 지웠다가 되돌림 · #570) |
| 쓰이지 않는 장치 포트 아홉 | ADR-012 · Master #565 「다 쓰이게 되는 것들」 |
| RunBundle · MPPI 주행 · 통행 격자 · `environment-profile` · InfluxDB · Grafana 컨테이너 | 예정된 구현(ADR-003 · 037 · 043 · MS-015 T11 · ADR-070 · MS-014) |
| 은퇴한 환경 변수 거절(`FLEET_PERSIST_PATH` 등) · 은퇴한 지도 이름 `anchors` 거절 | 조용한 오류를 막는 거절 |
| 사람이 충전 중 로봇을 밀어낸 일을 알리는 처리 · 로봇이 버린 관제 자체 이동의 감시 | 안전 쪽 · 무언정지 금지 |
| 능력 어휘 다섯 · 시더 둘 | 쓰는 곳 · 요구사항이 있음(TASK-262 §2A) |

## 5. 판정 절차 — Probe 실측

- **옛 이름 · 옛 형태의 저장 데이터** — 관제 DB(`probe-timescale` · 5433: `probe_fleet` · `_drill` · `_test` · `_votes` · `_wsl_test`)와 Solution DB(`probe-postgres` · 5432: `probe_solution` · `_e2e` · `_test`)를 `pg_dump --data-only | grep -c` 등으로 센다. 운영 배포본은 없다(출시 전) — 그래도 개발 · 드릴 DB 는 센다.
- **송신자 전수** — 관제 RPC 를 부르는 곳은 관제 `serve.rs` · Solution `fleet_client.rs` · 대역 관제 셋, 그리고 `tools/` · `drills/` 의 드릴 스크립트 · order-sim · robot-sim.
- 설계 문서에 이름이 있으면 ADR 레지스트리 · `domain_model.md` · `interface_contract.md` · `tech_stack.md` · `ui_spec.md` 에서 이유를 찾는다. 없으면 Master 에게 하나만 묻는다.

## 8. 확인 — Probe 게이트

- 정리 묶음 하나마다 `cargo check --workspace --all-targets` · 닿은 크레이트 clippy 두 갈래 · 닿은 스위트.
- 묶음을 합친 뒤 `python .cowork/tools/gates.py --skip client`(Windows · `Cargo.lock` 이 바뀌면 전체) → 콘솔 게이트(관제 스위트와 겹치지 않게 뒤에) → WSL 전체(`dev_environment_guide.md` §3-3) → wasm clippy(`-p probe-world --target wasm32-unknown-unknown --features wasm`).
- `test-support` 를 건드렸으면 `cargo test -p probe-solution-server --test test_support_gate --features test-support`.
- fmt 를 돌려 파일이 바뀌면 clippy 를 다시(함수가 100 줄을 넘을 수 있다).

## 9. 시기 — Probe

- 측정 · 드릴 창 동안은 `.rs` 를 쓰지 않는다(진입점 규칙).
- 다이어트는 300 대 기준선 판(TASK-220) · 공개 전환(TASK-256) 전에 끝낸다(TASK-262 §3).
