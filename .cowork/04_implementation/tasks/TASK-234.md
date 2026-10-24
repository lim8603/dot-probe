# TASK-234 — 경로 위 문 통과 (ADR-102)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#357)** — ADR-102 Accepted(Master 「승인」) · S2 = Pulse `pulse/door-pass` merge |
| 담당 | Forge + Sage · 로봇 쪽 Pulse |
| Milestone | MS-006 |
| Intent | INT-002 · INT-003 |
| 유래 | 이월 B140(#354) — TASK-220 S1b 의 스피드 도어가 첫 소비자 · intake #348 메인 결정 · Pulse 설계안 #356 `session_2026-10-24_009.md` §⑮ · 메인 판정 #355 |
| 관련 | ADR-102 · ADR-085 D1 · §#270 · §#271 · §#310 · §#328 · ADR-088 · ADR-101 · B122 · TASK-220 S1b · TASK-164 |

## 1. 조각

| 조각 | 내용 | 몫 | 상태 |
|---|---|---|---|
| **S1** 계약 | `TaskSpec.doors` · `DoorPass` · `TaskFailed.door` · `DoorLeftOpen` · conduit 계약 버전 3(`ACCEPTED_CONTRACTS = 2..=3`) · 규약 v2 마이그레이션(`0002_*` · `protocols` 판 2 + `protocol_versions`) · IR · RF 쌍둥이 · Solution 저장 검증(문 템플릿 = `pass` 하나뿐 · `pass` 는 문 템플릿에만) · 편집기는 동작 · 역할을 그대로 나름(문만의 일 아님) | 메인 | 진행 #357 |
| **S2** 로봇 실행기 | `StageAction::Pass` · `SignalRole::{DoorOpen, DoorClosed}` · `Plan` 문 실행 · 실행기 자리별 실패 · 취소 · `SimDoor` · `DoorCause` · 시험 12 | Pulse | merge #357 |
| **S3** 로봇 서버 | 경로 나누기 · 거절 사유 · `Working` · 알람 셋(`PIO_TIMEOUT_DOOR_*` · `DOOR_NOT_OPEN_ON_PASS` · `PIO_HALTED_IN_DOOR`) · `DoorLeftOpen` · `DoorWorld` + `PUT/DELETE /world/doors/{equipment_id}/causes/{name}` · 드릴(한 대 · 원인 여섯 · 두 대 차례로) | Pulse | S1 뒤 |
| **S4** 관제 | 경로에 `DoorPass` · 문 구역(한 대) · 닫힌 링크(계약 2 · 매체 없음 — `WorldContext::closed_for`) · 배정 판정 · `door_left_open` · 문 앞 실패 처분 · 취소한 로봇은 `cancelled` 전까지 새 일 없음 확인 | 메인 | S1 뒤 |
| **S5** 게이트 · 마감 | `dock_shape` 문 제외 · 문 검사(폭 · 포트 노드 거리 · 통과 링크 속도) · 콘솔 번역 · ADR-102 구현 기록 | 메인 | S4 뒤 |

- 시드 스피드 도어(RF) · 50 대 주행에서 문 통과 = TASK-220 S1b.
- 결정 대기 없음. `door_left_open` 등급 = Warning(AI 판단 · ADR-102 승인에 포함).
- **S5 판단 거리 (Pulse S3d `8afefbfa` 실측 · #359 알림)**: 정밀이 아닌 링크의 조각 끝에서 로봇은 노드 도착 반경(기본 0.2 m)만큼 앞에서 멈춘다(경로 추종기 기존 설계) — 문 뒤 노드 N2(2.0) 대신 1.80 에서 닫힘 요청. `DoorPass.after` 는 「문짝 궤적 밖」 전제 → S5 「포트 노드 거리」 검사가 after 노드의 도착 반경(+ 로봇 반 길이)을 세거나 문 통과 링크를 정밀로 요구한다 · 어느 쪽인지는 메인 S4 · S5 판정(로봇 코드 그대로).
