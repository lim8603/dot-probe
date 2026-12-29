# TASK-201 — 로봇 ↔ 운반물 참조 (ADR-086)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#706) — S1 – S6 Done**(S4 · S5 `442d969e7` · S6 `6689b660e`) · 남음 = S7 의 작업양식 운반물 칸과 새 문구(Lux) · 〔#355〕 S3 `773b7f1f`(접수 · 배정 판정 · ADR-086 Am.1 라이브 운반물 이름 고정) · 〔#338〕(`9ab57332` · 0107 · S2 = `541e7c13` TASK-230 S2 와 같은 계약 — 선언 운반물 카탈로그 · `RobotConfig` 정격 · 슬롯 이름) · (#528 대조: S3 Done · S7 슬롯 종류 칸 Done(Lux `93b2a217` · merge `3d5ec4a0` · 저장 때 `payload_ids` 유실 고침 `4d6d1e2f` 함께)) |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-008 · MS-007 |
| Intent | INT-002 · INT-006 |
| 유래 | 이월 B104(로봇 ↔ 운반물 참조) · B103(첫 할당이 「짐 다루기」를 미션 단위로 안 봄) 흡수 |
| 설계 | [B104_robot_payload_reference_design.md](../../03_design_artifacts/design_notes/B104_robot_payload_reference_design.md) P1 ~ P9 · §4 영향 |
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
- **Done(#706 · `442d969e7`)** — `job_templates.payload_id`(선택 · 마이그레이션 0030 · 판에도 함께 남는다) → `JobTemplateConfig.payload_type`(이름 · 비면 말하지 않음) → 관제는 작업양식 주문을 그 종류의 운반 주문처럼 다룬다: 접수의 종류 · 무게 판정, 배정, 노출 시한, 취소 때의 처리, 스캔 대조, 소재 기록, 콘솔의 운반물 칸.
- 비어 있으면 전과 같다. **주문이 종류를 함께 보내도 읽지 않는다** — 작업양식의 말이 정한다(주문 종류마다 제 칸만 읽는 있는 규칙 · ADR-086 D5 「주문 때 채우는 자리는 뒤로」).
- 받아들인 주문은 그때의 종류를 지킨다(작업양식을 고쳐도 · 관제를 다시 켜도).
- **짐을 다른 곳으로 보내기(#712)** — 짐 하나를 받아 한 곳에 놓는 작업양식 주문은 운반 주문과 똑같이 사람의 「다시 운반」 · 정리 포트 · 상위의 목적지 변경을 받는다. 짐을 둘 이상 다루는 작업양식은 거절하고 사람이 정리한다(규칙 = `interface_contract.md` 「목적지 변경」의 「목적지로 보는 자리」).
- 이름 변경 = 관제에 새 이름을 다시 보낸다(라이브가 선언한 운반물은 여전히 이름을 못 바꾼다). 삭제 = 작업양식의 지금 판이 부르면 거절. 옛 판만 부르는 운반물은 지워지고, 그 판은 되살릴 수 없으며, 그 판을 고정한 솔루션에는 그 작업양식을 보내지 않는다(종류 없이 보내면 판정 없이 나간다).
- 복사 = 솔루션은 작업양식 · 운반물을 id 로 선언만 하므로 그대로 맞다. 작업양식을 내보내고 들이는 길은 없다(참조표는 읽기용).

### S5. 승격 게이트 (P9)
- **Done(#706 · `442d969e7`)** — 있던 `payload_handling_covered` 를 넓혔다(새 검사 없음). 선언한 운반물마다 **배정된 로봇 모델 하나**가 적재 방식 ∧ 받는 슬롯 ∧ 정격 ≥ 무게를 다 갖춰야 한다. 입력하지 않은 무게 · 정격은 보지 않는다. 막는 검사 그대로 — 모자라면 관제가 그 운반물의 주문을 모두 `NoCapableRobot` 으로 거절한다.
- 선언하지 않은 운반물을 부르는 작업양식도 이 검사에서 막힌다(주문이 모두 `UnknownPayloadType` 으로 거절된다).

### S6. 영향 정리 (설계 §4)
- **Done(#706 · `6689b660e`)** — 어긋난 것 둘을 고쳤다: ① `seed-protocol-port.ps1` 이 스위치 없이는 아무것도 선언하지 않아 스스로 출력하는 주문과 `pio_step_drill` · `robot_sim_orders` 의 `pallet` 이 거절될 자리 → 늘 `pallet` 을 선언한다 ② `drive_limits_drill` 이 선언 없는 종류의 완료를 기대 → 거절을 기대한다. 두 드릴의 실제 스택 실행은 아직이다.
- 맞는 것: 배터리 시드(시험이 종류 · 무게를 대조) · 개발 DB 예약 0 건 · `demo-order-schedule.json`(Solution 없이 도는 데모 — 선언을 받지 않은 관제는 종류를 판정하지 않는다). 화면 시험 `simulation-sync.spec.ts` 의 예약은 `pallet` 인데 시드 솔루션은 다른 이름을 선언한다 — 예약 전달만 보고 관제로 주문하지 않아 결과는 같다(고친다면 Lux).
- 종류를 말하지 않는 운반 주문은 이미 입구 둘(gRPC · 콘솔 REST)과 예약 저장에서 거절된다 — 더 할 것이 없다. 섞인 버전 때문에 두던 기한 목록(`payloads = 9`)은 TASK-262 S1 이 이미 걷었다.

### S7. 화면
- 로봇 모델 슬롯의 종류 고르기 + 「모든 슬롯 같게」 · 작업양식 칸 · 거절 사유 번역. 슬롯 종류 고르기 · 「모든 슬롯 같게」는 S1 계약(`9ab57332` · 슬롯 `payload_ids`)으로 풀림.
- **작업양식의 운반물 칸(Lux · 계약 섰음 #706)**
  - `JobTemplate.payload_id` · `UpsertJobTemplate.payload_id` = 이 작업양식으로 낸 주문이 싣는 운반물 하나. 빈 값(`null`) = 정하지 않음 — 관제가 종류를 보고 로봇을 고르지 않는다. 솔루션도 그 운반물을 선언해야 승격된다.
  - **저장 몸에 늘 실어야 한다** — 빠뜨리면 지워진다. `JobTemplatesView.tsx` 의 저장이 아직 싣지 않아 **`tsc` 가 한 줄 실패한다**(타입 검사가 일부러 막는 자리 · 칸이 생기기 전에는 읽은 값 `data.payload_id` 를 그대로 돌려보내면 된다).
  - 판(`JobTemplateVersion.payload_id`)은 그때의 id 다. 운반물이 지워졌으면 이름을 찾을 수 없고, 그 판의 되살리기는 422 로 거절된다.
  - 새 거절 코드는 없다: 없는 운반물 저장 · 작업양식이 부르는 운반물 삭제 · 위의 되살리기 = 422 `record.reference_invalid`(있는 문구).
  - 관제의 주문 `payload_type` 은 작업양식 주문에도 채워진다(작업양식이 말했을 때).
- **승격 검사의 새 문구(Lux)** — 검사 키는 그대로 `payload_handling_covered`. 아래 셋은 아직 코드가 없어 영어 문장이나 운반물 이름만 보인다. 코드는 세 언어 문구와 같은 커밋에서만 넣을 수 있다(Solution 시험이 둘을 함께 요구한다). 제안 이름 = `gate.payload_no_slot_takes`(받는 슬롯이 없음 · `name`) · `gate.payload_too_heavy`(정격보다 무거움 · `name` · `weight`) · `gate.job_template_payload_undeclared`(작업양식이 부르는 운반물이 선언에 없음 · `count` · `names`).

## 게이트
- `gates.py`(client 포함 — S7) + `cargo test --workspace --no-fail-fast` · e2e(주문 거절 · 시드 영향).
