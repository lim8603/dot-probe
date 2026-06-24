# TASK-103S — Safety Integration: Brake Binding

| 항목 | 내용 |
|------|------|
| Task ID | TASK-103S |
| Milestone | MS-010 (Safety 통합) |
| Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #065)** |
| 선행 | TASK-089B (BrakePort), TASK-107 (AlarmGrade 발행) |
| 관련 ADR | ADR-005 (MotionEnvelope/Safety), ADR-012 (2-Layer Device), ADR-006 |

## 목표

E-Stop / `AlarmGrade::Emergency·Critical` → `BrakePort::set_desired_state(Engaged)` 안전 결선.
브레이크 고장(transition timeout)을 worst-wins alarm grade 로 되먹임.

## Essence (Human 승인)

- **결선 위치 = SafetyThread 내부** (별도 consumer 대비 최저 지연, 단일 진실원). 2지선다 승인.

## 산출물

- `core/probe-runtime/src/brake_binding.rs` 신규 — `BrakeBinding`(Arc<dyn BrakePort>) + 순수 결정/에스컬레이션 헬퍼.
  - `engage_demanded(grade, estop)` = `estop || grade.is_some_and(AlarmGrade::is_full_stop)` (Emergency/Critical).
  - **one-way override**: `Engaged` 만 명령, `Released` 는 모션제어에 위임 (full-stop 중엔 모션이 영속도 게이트라 충돌 없음).
  - `fault_escalation`: `ENGAGE_TIMEOUT`(못 잡음) → **Critical**, 기타 고장/`RELEASE_TIMEOUT`/snapshot `Fault` → **Danger**. 피드포워드(고장→Critical 래치).
  - power-logic 중립(meaning-based, 드라이버 위임).
- `safety_thread.rs`: `spawn(config, shutdown, brake: Option<BrakeBinding>)` — 매 틱 `tick(combined_alarm, estop)` 호출, 에스컬레이션을 worst-wins 합성 후 발행. **panic 경로 + 정상 종료(safe rest)에서 brake engage** (panic 핸들러용 Arc 공유).
- `process.rs`: `RobotProcessConfig.brake: Option<BrakeBinding>` + `with_brake()`; spawn 시 safety thread 로 전달.

## 검증

- brake_binding 단위 13 + safety_thread 통합 2 (`brake_binding_engages_on_estop`, `brake_engage_timeout_escalates_safety_grade_to_critical`). MS-010 통합테스트(TASK-110)에서 종료 시 safe-rest engage 확인.
- probe-runtime 110 tests, clippy 0, fmt clean.

## 후속

- 실 브레이크 드라이버(`plugins/devices/brake/*`)는 MS-010 후속/실로봇 연동. 텔레메트리 refresh 는 드라이버 책임(Connectable). ADR-005 후속 Amendment(회생제동 CCL)는 RSK-012 로 분리 유지.
