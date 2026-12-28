# TASK-107 — Layer 1: Protective Stop/Power 행동 포트 (ProtectiveStopPort, PowerStatePort)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-107 |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-081 §A (DeviceInfo supertrait — Done) |
| 시작일 | 2026-04-25 |
| 완료일 | 2026-04-25 |
| 참조 세션 | #055 (2026-04-25) |

---

## 개요

ADR-012 Layer 1 5개 행동 포트 중 **ProtectiveStopPort** + **PowerStatePort** 2종의 trait 정의, 타입, Stub 구현.

- **ProtectiveStopPort**: E-Stop, 안전 스캐너, 범퍼 → "정지해야 하는가?"
- **PowerStatePort**: BMS, Contactor → "SOC, 충전 중, 운행 가능?"

기존 7 Port(BMS/Contactor/Brake/Scanner/IMU/Vision/IoMap)가 "device-level 텔레메트리" 포트인 반면, 이 2개는 **행동 요약** 포트 — 소비자(SafetyMonitor, RobotProcess)가 단순 질문을 던지고 bool/scalar 답을 받는 구조.

---

## Essence (Human 승인, 2026-04-25 #055)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** ProtectiveStopPort 행동 계약 | `capabilities()` + `emergency_stop_active()` + `is_zone_violated(zone: SafetyZone)` 3 메서드. Telemetry frame 미적용 — bool 질의 포트 | ADR-012 원문 + DeviceInfo supertrait. Layer 2 (EStopHardware, ProximitySensorHardware)에서 풍부한 진단 |
| **Q2** SafetyZone enum | `HardwareProtective` / `SoftwareProtective` / `Warning` / `Custom(u8)` 4 variants. `derive(Ord)` — 긴급도 순 (작은 값 = 긴급). **Human 리뷰에서 Warning 추가 + Ord 순서 확정** | Human 현장 도메인 지식 기반 — reset 메커니즘 기준 분류. HW=물리 Reset / SW=자동 재개 / Warning=감속 권고. `min()` 으로 가장 긴급한 zone 추출 |
| **Q3** ProtectiveStopCapability | `E_STOP` / `ZONE_MONITORING` / `MUTING` 3 flags | E-Stop 전용 HW는 E_STOP만 선언 → zone 항상 false. Safety scanner는 ZONE_MONITORING 추가 |
| **Q4** PowerStatePort 행동 계약 | `capabilities()` + `soc()` + `is_charging()` + `can_operate()` 4 메서드. soc() 0.0~1.0 비율. Telemetry frame 미적용 | ADR-012 원문. BmsPort와 독립 계약 — driver가 두 trait 동시 구현 가능 |
| **Q5** PowerStateCapability | `SOC_REPORTING` / `CHARGING_DETECTION` / `TEMPERATURE_AWARE` 3 flags | SOC 미지원 시 driver가 보수적 고정값 반환 (Layer 1 행동 계약 정신) |
| **Q6** Stub | StubProtectiveStop + StubProtectiveStopNone + StubPowerState + StubPowerStateNone (4 struct) | BrakePort Stub 선례 답습. None variant = 미설치 로봇 |
| **Q7** 검증 | workspace 1310 + N tests (30~50 예상), clippy 0, fmt clean, 호출처 touch 0. feat + docs 2 커밋 분리 | TASK-081 §B/089B 선례 |

---

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | Scaffolding — TASK-107.md 생성 + registry/milestone/state In Progress | Done |
| **B** | Code — (B.1) `protective_stop/` 4파일 + (B.2) `power_state/` 4파일 + (B.3) `lib.rs` re-export + workspace 검증 | Done |
| **C** | Docs & Sync — Done 마킹 + state/세션 로그 마감 | Done |

---

## 실제 산출물

### 신규 파일 (8)

| 파일 | 설명 |
|------|------|
| `core/probe-device/src/protective_stop/mod.rs` | 진입점 + 24 tests |
| `core/probe-device/src/protective_stop/types.rs` | `SafetyZone` enum 4 variants (HW/SW/Warning/Custom, `Ord` derive) + `ProtectiveStopCapability` 3 flags |
| `core/probe-device/src/protective_stop/port.rs` | `trait ProtectiveStopPort: DeviceInfo` (3 메서드) |
| `core/probe-device/src/protective_stop/stub.rs` | `StubProtectiveStop` + `StubProtectiveStopNone` |
| `core/probe-device/src/power_state/mod.rs` | 진입점 + 19 tests |
| `core/probe-device/src/power_state/types.rs` | `PowerStateCapability` 3 flags |
| `core/probe-device/src/power_state/port.rs` | `trait PowerStatePort: DeviceInfo` (4 메서드) |
| `core/probe-device/src/power_state/stub.rs` | `StubPowerState` + `StubPowerStateNone` |

### 수정 파일 (1)

| 파일 | 변경 |
|------|------|
| `core/probe-device/src/lib.rs` | `pub mod protective_stop;` + `pub mod power_state;` + 10 re-export |

### 테스트 결과

- probe-device lib: 317 → **360 passed** (+43)
- workspace: 1310 → **1355 passed / 0 failed / 6 ignored** (+45, doctests 2 포함)
- clippy: 0 warnings (초기 2건 `clone_on_copy` + 2건 `doc_markdown` 해소)
- fmt: clean
- **Human 리뷰 반영**: SafetyZone `Warning` 추가 + `PartialOrd, Ord` derive + 긴급도 순 재정렬 + Ord 테스트 2건 신규

### 핵심 설계 결정

1. **Telemetry frame 미적용**: 기존 7 Port(BMS/Brake 등)는 device-level 텔레메트리 포트라 Telemetry + Snapshot + validation 패턴 필요. 이 2 Port는 "행동 요약" 포트 — bool/scalar 질의만.
2. **SafetyZone 긴급도 순서**: `HardwareProtective(0) < SoftwareProtective(1) < Warning(2) < Custom(3+)`. `derive(Ord)` 활용, `min()` 으로 가장 긴급한 zone 추출. Human 리뷰에서 Warning 추가 + Ord 순서 확정.
3. **probe-device 배치 유지**: 구현자 = 하드웨어 드라이버. 관제 E-Stop은 `Interrupt::EmergencyStop` 별도 경로. SafetyMonitor가 두 경로 aggregation. Human 리뷰에서 확정.
4. **BmsPort 독립**: PowerStatePort는 BmsPort와 독립 계약. BMS driver가 두 trait 동시 구현 가능, 또는 별도 aggregator 제공 가능.
5. **soc() → f32 유지**: Option 미적용. SOC 미지원 시 driver가 보수적 고정값 반환 (Layer 1 행동 계약 정신).
6. **error.rs 무변경**: 이 2 Port는 telemetry validation 불필요 → ValidationError 추가 없음.
7. **9 Port DeviceInfo 통일**: 기존 7 + ProtectiveStopPort + PowerStatePort = 9 Port 전부 `: DeviceInfo` supertrait.

---

## 후속 TASK 트리거

| 트리거 | 후속 |
|--------|------|
| Layer 2 EStopHardware / ProximitySensorHardware | 실로봇 시점 확장 (MS-010 Phase 2+) |
| Layer 2 BmsHardware | 실로봇 시점 확장 (MS-010 Phase 2+) |
| SafetyMonitor → ProtectiveStopPort 소비 | safety_thread 통합 (MS-005 또는 별도 TASK) |
| RobotProcess → PowerStatePort 소비 | runtime 통합 (별도 TASK) |
