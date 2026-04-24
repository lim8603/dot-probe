# TASK-081B: VisionPort + IoMapPort 신규 정의

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081B |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 행동 포트 |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081A (Done 예정) · **TASK-081B (본, Planned)** · TASK-081D (크레이트 해체, Planned) |
| 관련 ADR | ADR-006 §1.2 (Robot Port Architecture) · ADR-012 (2-Layer Device) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Planned** |
| 의존 | TASK-081A (DeviceInfo supertrait 선행) |

---

## 의도

MS-010 Phase 1 Layer 1 행동 포트 중 **시각 센서 (VisionPort)** 와 **I/O 매핑 (IoMapPort)** 2종을 ADR-006 §1.2 에 따라 신규 정의한다. TASK-081A 에서 확정된 `DeviceInfo` supertrait 를 상속한다.

## 범위

- `VisionPort` — RealSense / 스테레오 카메라 / RGB-D 카메라의 공통 계약. Layer 1 최소 (frame timestamp / intrinsics / latest frame handle). Layer 2 하드웨어 확장은 실로봇 시점
- `IoMapPort` — SoftPLC / EtherCAT / ModbusTCP IoMap 의 공통 계약. Relay 디바이스 (범퍼, 문열림, 램프) 일괄 폴링 인터페이스

## 본질 결정 (Planned — 착수 시 Q1~Q7 도출)

(TASK-089B / TASK-081A 선례 재사용)

## 검증 기준

(착수 시 확정)
