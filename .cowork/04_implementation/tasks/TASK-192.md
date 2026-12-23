# TASK-192 — 서버 발 문구 다국어화 (ADR-076)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#213)** — TASK-190 뒤 |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-007 · MS-005 |
| Intent | INT-005 |
| 유래 | Master #213 「한국어 하드코딩도 다국어로」 → TASK-190 에서 동작 변경 몫을 떼어 냄 · [ADR-076](../../03_design_artifacts/adrs/ADR-076_Servers_Send_Message_Codes_Screens_Translate.md) |

## 대상 (#213 실측 · 테스트 제외 약 110줄)

| 자리 | 파일 |
|---|---|
| 승격 게이트 판정 문구 | `servers/solution/src/entities/gate_checks.rs` · `gate_geometry.rs` |
| 오류 응답 문장 | `servers/solution/src/entities/solutions.rs` · `world_ir.rs` 외 · `error.rs`(본문 모양) |
| 시드 라벨 | `servers/solution/src/entities/equipment_kinds.rs`(스키마 `title`) · `robot_models.rs`(전원 선택지) |
| 오버레이 검증 라벨 | `servers/solution/src/entities/overlays.rs` |
| 서버가 짓는 이름 · 알람 | `servers/fleet/src/fleet_core.rs` · `order_manager.rs` |
| 안내문 | `servers/order-sim/src/http.rs` · `bin/serve.rs` |
| OpenAPI `description = "…"` | 주석 성격 — **TASK-190 S4** 가 영문화한다(여기 대상 아님) |

## 대상 다시 셈 (#594 · 착수 전 · 코드로)

- 한국어 문장이 남은 운영 코드 = Solution 약 95줄 · order-sim 3줄. **Fleet 은 0** 이라 S5 의 Fleet 몫은 「서버가 짓는 영문 이름을 화면이 번역하는가」만 남는다(착수 때 확인).
  - `gate_checks.rs` 42 · `gate_geometry.rs` 17 · `solutions.rs` 14 · `equipment_kinds.rs` 9 · `world_ir.rs` 7 · `overlays.rs` 6 · `robot_models.rs` 2 · order-sim `http.rs` 2 · `serve.rs` 1(로그). 예제 도면 `gen_example_dxf.rs` 5 는 대상이 아니다.
- **S1 의 틀은 절반이 이미 있다** — Solution `error.rs` 의 `ApiError::Refused`(`reason_code` · `reason_params` · 영문 `error`)와 화면의 렌더, 로케일을 Rust 소스와 맞대는 시험(`client/src/locales/rustSource.ts`). S1 은 새로 만들지 않고 이것을 넓힌다. 칸 이름(ADR-076 의 `code` · `params` ↔ 지금의 `reason_code` · `reason_params`)은 하나로 맞춘다.

## 슬라이스

| # | 범위 | 게이트 |
|---|---|---|
| S1 | 틀 — 오류 본문 `code` · `params` 칸 · 서버별 메시지 코드 모듈 · OpenAPI 코드 목록 · 클라 렌더 조각 + `server.*` 로케일 + 키 누락 테스트 | 서버 전 스위트 · vitest · e2e |
| S2 | 승격 게이트 판정 `detail_code` · `detail_params`(옛 행 = `detail` 그대로) | 게이트 스위트 · e2e 게이트 스펙 |
| S3 | 오류 응답 문장 → 코드 | 서버 전 스위트 · e2e |
| S4 | 시드 라벨 영문 + 안정 키 로케일 · 오버레이 검증 라벨 | 시드 재적재 · e2e |
| S5 | Fleet 임무 이름 · 알람 · order-sim 안내 | Fleet · order-sim 스위트 · e2e 관제 |

## 경계

- 이미 저장된 판정 · 이름은 고치지 않는다(ADR-076 결정 3).
- 로그 · 개발자용 문자열은 영문이고 번역하지 않는다.
- 클라이언트의 한국어 하드코딩 5곳은 TASK-190 이 든다.
