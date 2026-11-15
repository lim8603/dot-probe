# TASK-233 — 관제가 로봇을 불변 id 로 페어링한다 (시리얼은 표시)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#350)** — Master 「권고대로」: 진행 중인 축(TASK-207 S4 · TASK-222) 뒤 첫 순서 · 그 전까지 콘솔 안내 |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-005 · MS-008 |
| Intent | INT-002 · INT-007 |
| 유래 | ADR 상식 점검 2026-10-24 067–100 ⑤(`design_notes/adr_sanity_2026-10-24.md`) — ADR-068 Am.2 D11 「로봇을 가리키는 이름 = `serial_number`」 · 메모리 원칙 「식별은 불변 id · 이름은 표시」 · ADR-073 · ADR-091 은 같은 이유로 시리얼 키를 버렸다 |
| 관련 | ADR-068 Am.2 D11 · ADR-091 · ADR-039 · `servers/fleet/src/serve.rs` 로스터 조인(「the join key」) · `fleet_core.rs` 고정 임무 `pinned` · `servers/solution/src/fleet_client.rs` · `proto/fleet_signal.proto` `robot_serial` |

## 1. 결함

- 관제는 Solution 이 보낸 로스터의 인스턴스 id 를 버리고 **시리얼로 조인**한다. 시리얼은 Solution 에서 `PUT /robot-instances/{id}` 로 고칠 수 있는 표시 값이다.
- 시리얼을 고치면 그 시리얼에 묶인 것(진행 중 고정 임무 · SW 업데이트 신호 · 관제 쪽 로봇 상태의 이름)이 알림 없이 떨어진다.
- #350 임시 보완 = 시리얼을 고치는 `PUT` 이 같은 트랜잭션에서 그 로봇의 운영 오버라이드 행을 옮긴다(`f14e65cb`). 오버라이드만 막았다.

## 2. 설계 (착수 때 S0 에서 확정)

| 조각 | 내용 | 계약 |
|---|---|---|
| **S0** 실사 | 시리얼이 열쇠로 쓰이는 자리 전부(관제 `runtime.rs` · `serve.rs` · `fleet_core.rs` · `session.rs` · `wire.rs` · Solution `fleet_client.rs` · `sw_update_installer.rs` · `fleet_signal.rs` · `payload_instances.rs` · 오버라이드)와 상위 주문이 로봇을 시리얼로 지정하는 입구 | 없음 |
| **S1** 관제 안 | 로스터 · 세션 · 고정 임무 · 상태의 열쇠 = 로봇 id(`robot_instances.id` = `ROBOT_ID` = conduit 테넌트). 시리얼은 표시와 상위 주문 입구에서 한 번 푸는 이름 | 관제 내부 |
| **S2** Solution | 운영 오버라이드 `robot` 행 = 인스턴스 id(마이그레이션이 시리얼 행을 옮김 · #350 임시 보완 걷음) · SW 업데이트 신호 | 마이그레이션 |
| **S3** 계약 | `fleet_signal.proto` 의 `robot_serial` 옆에 `robot_id` · 섞인 버전 한 판 | Protobuf |
| **S4** 시험 · 드릴 | 진행 중 임무가 있는 로봇의 시리얼을 고쳐도 임무 · 오버라이드 · 업데이트가 이어진다 | 없음 |

## 3. 그 전까지

- 콘솔 로봇 인스턴스 편집 화면의 시리얼 칸에 안내: 진행 중인 임무가 있는 로봇의 시리얼은 바꾸지 않는다(#350).
