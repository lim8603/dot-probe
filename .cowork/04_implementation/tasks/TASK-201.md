# TASK-201 — 로봇 ↔ 운반물 참조 (ADR-086)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#355) — S1 · S2 · S3 Done** · **#355 S3** `6ab41af8`(접수 `UnknownPayloadType` · 할 수 있는 로봇 = 받는 슬롯 ∧ 정격 ≥ 무게 · 배정 = `payload:<종류>` 능력(도크 선례) · 목록에서 사라진 종류 · 종류 없는 주문은 판정 안 함 · 라이브가 선언한 운반물 이름 변경 409 = ADR-086 Am.1 Master 「권고대로」) · 같은 세션 `5237a8b8` 승격 게이트 외곽 = 슬롯이 받는 운반물만 · 다음 = S4 작업양식 · S5 게이트(`payload_handling_covered` 가 종류 · 무게까지) · **S6 종류 없는 운반 주문 거절 + 드릴 · order-sim · 시험 `payload_type` 맞춤** · S7 화면(거절 사유 번역 · order-sim 막대) · 〔#338〕 (S1 `94d9c7af` — 마이그레이션 0107 이름 유일 · `Cell.payload_ids` · 슬롯 = 있는 운반물만 422 · 타입 포트 값 422 / **S2 `6a02bc93`** — TASK-230 S2 와 한 계약: `InitFleet` · `SyncFleet` `PayloadCatalog`(선언 운반물만 · 무게 · 부피 · 치수 · `handling` · 최대 노출 · 태그 풀어 씀 — 「안 보냄」과 「선언 0」을 메시지로 가름) · 옛 `payloads = 9` 기한 목록 그대로 함께 · `RobotConfig` += 정격 · 슬롯(받는 운반물 이름) · `Scope::Payloads` = 솔루션별 · `SyncFleetRequest` 낡은 주석 정정) · 다음 = S3 관제 판정(관제는 카탈로그를 보관만 — 접수 · 할당 판정은 아직) |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-008 · MS-007 |
| Intent | INT-002 · INT-006 |
| 유래 | 이월 B104(로봇 ↔ 운반물 참조) · B103(첫 할당이 「짐 다루기」를 미션 단위로 안 봄) 흡수 |
| 설계 | [B104_robot_payload_reference_design.md](B104_robot_payload_reference_design.md) P1 ~ P9 · §4 영향 |
| 관련 | ADR-086 · ADR-002(Amendment #083) · ADR-039(⑤ push) · ADR-065(Am.2) · ADR-066 · ADR-074 · ADR-075 · ADR-085(`mission_pio`) |

## 조각

각 조각은 시험 먼저 · 이웃 경계 시험 · 변이 확인. 계약이 바뀌는 조각(2 · 3)은 Solution · 관제를 같은 커밋 범위에.

### S1. Solution 기준정보 (P1 · P2 · P6)
- 마이그레이션 = 그때의 다음 번호(`0101` 은 #282 TASK-208 자동 시작이 썼다 · #273 — `0100` = 표준 충전기 v2): 운반물 이름 유일(겹치면 이관을 멈추는 사전 검사 · 개발 · 시험 DB 겹침 0 확인 #261).
- `core/probe-world/src/cell_array.rs` `Cell.payload_ids`(비면 직렬화하지 않음 — 옛 값 그대로 읽힘).
- 검증: `servers/solution/src/entities/robot_models.rs`(있는 운반물만) · `equipment_types.rs`(타입 포트에 값이 있으면 거절) · `payloads.rs`(이름 겹침 = 409). OpenAPI 재생성 · `npm run gen:api`.

### S2. Solution → 관제 계약 (P3 · P4 · P5)
- `proto/fleet.proto`: 같은 인계(`InitFleet` · `SyncFleet` payloads 범위) 안에 **새 필드** `PayloadConfig` 목록(이름 · 무게 · 부피 · 치수 · `handling` · 최대 노출 시간 `optional`). 기존 `payloads = 9`(기한 목록 · 시간 있는 종류만 · 0 은 보내지 않음)는 **의미를 바꾸지 않고 함께 보낸다** — 옛 관제는 받은 값을 그대로 기한으로 써서(`PayloadDeadlines::from_pairs`) 0 을 받으면 접수 즉시 기한 초과가 된다. 새 관제는 새 필드를 읽는다. 옛 필드는 섞인 버전이 없어질 때 걷는다. **반대로 섞일 때**(새 관제 · 옛 Solution): 새 필드를 메시지 하나로 감싸 「안 보냄」과 「선언 0」을 가른다 — 안 보냄이면 관제는 종류 판정을 하지 않는다(지금 동작). 반복 필드만으로는 둘을 가를 수 없다. `RobotConfig` += `max_payload_kg` · 슬롯별 받는 종류(`repeated` 슬롯 메시지). `SyncFleetRequest` 의 낡은 주석(월드 = `WORLD_IR_PATH` · `policy_json` 소비자 없음) 바로잡기.
- `servers/solution/src/fleet_client.rs`: `payload_deadline_configs` → 솔루션이 **선언한** 종류의 전체 기록 · 로봇 설정에 모델 적재 사실 · `SyncFleet` payloads 범위도 솔루션별.

### S3. 관제 판정 (P4 · P7 · B103)
- 운반물 기록 보관(지금 `payload_deadlines.rs` 자리) · 로봇 적재 사실(로스터).
- 접수: 선언에 없는 종류 = `UnknownPayloadType`(`ports/probe-host-interface` · `proto/order.proto` `RejectionReason` 새 값) · 맞는 로봇 없음 = `NoCapableRobot`.
- 할당: `gather_task_views` 의 `mission_pio` 자리에 운반 주문 미션의 `load_handling` ∧ 받는 종류 ∧ 무게(B103 흡수). 시험 = `servers/fleet/src/fleet_core.rs` `core_with_ports` · `steps_order` · `loader`.
- **착수 때 먼저 판정(#350 ADR 상식 점검 067–100 ⑧)**: 관제 안의 운반물 키가 이름(ADR-086 D2)이면, 진행 중 주문이 있을 때 Solution 에서 이름을 바꾼 뒤의 `SyncFleet` 이 그 주문의 종류 판정을 어떻게 하는지 정해져 있지 않다. 이름은 주문 입구에서 한 번만 풀고 관제 안은 불변 id 로 둘지(이름 = 표시 · 식별 = id), 이름 변경을 진행 중 주문이 있으면 막을지를 S3 설계에 넣는다.

### S4. 작업양식 (P8)
- `job_templates.payload_id`(선택 · 마이그레이션) · 작업양식 주문이 그 이름을 `payload_type` 으로(관제 `JobTemplateConfig` 전달 포함).

### S5. 승격 게이트 (P9)
- `servers/solution/src/entities/gate_checks.rs` `payload_handling_covered` = 선언 운반물마다 종류 · 무게 · `handling`.

### S6. 영향 정리 (설계 §4)
- `deploy/seed-protocol-port.ps1` 이 운반물을 선언 · 주문 예시 `payload_type` · order-sim 예약 · 데모 시드 · e2e · 관제 시험의 `payload_type` 대조.

### S7. 화면
- 로봇 모델 슬롯의 종류 고르기 + 「모든 슬롯 같게」 · 작업양식 칸 · 거절 사유 번역. 디자인 요청은 S1 ~ S4 계약이 선 뒤.

## 게이트
- `gates.py`(client 포함 — S7) + `cargo test --workspace --no-fail-fast` · e2e(주문 거절 · 시드 영향).
