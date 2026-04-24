# TASK-081D: probe-device 크레이트 해체 (슬롯별 core 크레이트 분리)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081D |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081A (Done 2026-04-24 #051) · TASK-081B (Planned) · TASK-081C (Planned, 2026-04-24 #051 신규) · **TASK-081D (본, Planned)** |
| 관련 ADR | ADR-013 Amendment 2026-04-18 (slot 일괄 해체 명시) · ADR-006 §4 · ADR-012 Amendment 2026-04-10 |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Planned** |
| 의존 | TASK-081A (DeviceInfo 확정) · TASK-081B (VisionPort/IoMapPort 확정) · TASK-081C (sensor.rs → scanner/+imu/ 모듈 분리 선행) · 모든 기존 slot port 안정화 |
| 목표 시점 | MS-010 Phase 3 (TASK-086 DeviceFactory 착수 직전) — ADR-013 은 "MS-010 시점에 일괄 해체" 명시 |

---

## 의도

ADR-013 Amendment 2026-04-18 의 명문화된 결정: **"MS-010 시점에 `core/probe-device` 해체 + 카테고리별 core 크레이트 분리"** 를 실행한다. 현 `probe-device::{bms, contactor, brake, sensor, ...}` 모듈들이 각각 `core/probe-{slot}/` 으로 승격.

## 범위

- `core/probe-device/` 을 슬롯별로 분리:
  - `core/probe-bms/`
  - `core/probe-contactor/`
  - `core/probe-brake/`
  - `core/probe-scanner/`
  - `core/probe-imu/`
  - `core/probe-vision/` (TASK-081B 산출물)
  - `core/probe-iomap/` (TASK-081B 산출물)
- 공통 타입 (`SensorHealth`, `MountingPosition`, `ValidationError`, `DeviceInfo`) 은 **신규 `core/probe-device-core/`** (가칭) 로 분리 — 각 슬롯 크레이트가 의존
- 모든 호출처 import 경로 갱신 (`use probe_device::bms::*` → `use probe_bms::*`)

## 위험

- Cargo workspace 의존 그래프 재편 — 각 slot 크레이트가 공통 크레이트 의존 + 호출처가 개별 slot 크레이트 의존
- 기존 1247 tests 회귀 0 유지 필수
- 중복된 Cargo.toml / lib.rs 보일러플레이트 증가

## 검증 기준

(착수 시 확정)
