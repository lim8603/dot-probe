# TASK-028: 프로세스 아키텍처 (ControlThread + SafetyThread + AlgorithmThreads + tokio)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-028 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-06 |
| 세션 | #015 |

---

## 의도

멀티스레드 제어 아키텍처를 구현하고, Algorithm Port Traits를 정의하여 로봇 런타임의 프로세스 구조를 확립한다.

## 구현 내용

- `LocalizationPort`, `NavigationPort`, `PerceptionPort` trait + Stub 3종 (port.rs 신규)
- RT 3스레드 구조: ControlThread, SafetyThread, AlgorithmThreads (thread.rs, safety_thread.rs, control_thread.rs)
- tokio async bridge + supervisor + process orchestration (async_bridge.rs, supervisor.rs, process.rs)
- 에러 타입 정의 (error.rs)

## 주요 결정

- RT 3스레드 고정 + tokio 태스크 풀 — 실시간성과 확장성 양립
- Lock-free 통신 (AtomicU8, crossbeam bounded(1)) — 지연 최소화
- ADR-006 작성

## 산출물

- `core/probe-robot/src/port.rs` (신규)
- `core/probe-runtime/` (신규 크레이트 — thread.rs, safety_thread.rs, control_thread.rs, async_bridge.rs, supervisor.rs, process.rs, error.rs)
- `Cargo.toml` (수정 — workspace + crossbeam-channel)

## 테스트

- 36개 (port 11 + runtime 25)
