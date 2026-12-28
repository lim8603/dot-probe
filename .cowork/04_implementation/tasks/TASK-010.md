# TASK-010: adapters/probe-adapter-sim — Simulation Adapter 구현

| 항목 | 내용 |
|------|------|
| Task ID | TASK-010 |
| 관련 Milestone | MS-002 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #011 |

---

## 의도

tick 기반 가상 로봇을 구현하여 시뮬레이션과 테스트를 지원한다. 실차 없이도 RobotAdapter 인터페이스를 통해 전체 파이프라인을 검증할 수 있게 한다.

## 구현 내용

- `SimRobot` 상태머신 구현 (sim_robot.rs)
- `SimAdapter` — RobotAdapter 트레이트 구현 (sim_adapter.rs)
- `SimRobotConfig` 설정 구조체
- tick 기반 시간 진행 메커니즘

## 주요 결정

- `Mutex<Option<Receiver>>` 패턴으로 Sync 트레이트 준수
- `SimRobotConfig` struct로 설정 캡슐화
- tick 기반 시간 진행 (실시간 타이머 대신 결정론적 스텝)

## 산출물

- `adapters/probe-adapter-sim/src/sim_robot.rs`
- `adapters/probe-adapter-sim/src/sim_adapter.rs`

## 테스트

- 22개 단위 테스트
