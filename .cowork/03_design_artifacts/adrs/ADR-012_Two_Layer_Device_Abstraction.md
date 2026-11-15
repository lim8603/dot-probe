# ADR-012: 2-Layer Device 추상화 — 행동 계약 + 하드웨어 확장

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-04-09 |
| 관련 Intent | INT-003 |
| 관련 Milestone | MS-010, MS-006 |
| 선행 ADR | ADR-006 (Robot Port Architecture) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) |

---

## 컨텍스트

ADR-006에서 Robot Port Architecture를 확정하며, MS-010에서 디바이스별 Port trait을 정의하기로 했다. 초기 계획(TASK-081 §A~081D)은 하드웨어 타입별로 세분화된 Port trait을 15+ 종 정의하는 것이었다:

- DetectSensorPort (E-Stop 이중화, 근접/광전/테이프/마이크로/리드 스위치, 경사센서)
- IndicatorPort (Tower Lamp RGBY, Safety Lamp, Direction Lamp, Buzzer, Speaker)
- IdentSensorPort (BarcodeReader, QRCodeReader, DistanceSensor)
- AbsoluteEncoderPort (SSI, BiSS, EnDat, Rotary, Linear)

### 문제

1. **시뮬레이션 범위와의 괴리**: probe_simulation_scope_discussion에서 "물리가 아니라 행동(Behavior)을 시뮬레이션"으로 결론. Tier 1/2에서 E-Stop의 이중화 회로 상태는 불필요 — "장애물이 있는가?"만 필요.

2. **하드웨어 카탈로그 vs 소프트웨어 아키텍처**: 15+ 세부 Port trait은 하드웨어 분류이지, 시스템이 의존해야 할 행동 계약이 아님.

3. **SDF(Software Defined Factory) 관점**: 관제/주행 판단에 영향을 주는 행동만 정의하면, 시뮬레이션과 실로봇이 동일 코드로 동작하는 Probe 철학에 부합.

---

## 결정

**Device trait을 2-Layer로 분리한다. Layer 1(행동 계약)은 시스템 전체가 의존하고, Layer 2(하드웨어 상세)는 실로봇 어댑터가 supertrait으로 확장한다.**

### Layer 1: 행동 계약 (5종)

시스템(관제, 주행, 시뮬레이션)이 의존하는 최소 계약.

```rust
trait ProtectiveStopPort {
    fn emergency_stop_active(&self) -> bool;
    fn is_zone_violated(&self, zone: SafetyZone) -> bool;
}

trait PowerStatePort {
    fn soc(&self) -> f32;
    fn is_charging(&self) -> bool;
    fn can_operate(&self) -> bool;
}

trait IdentificationPort {
    fn identify(&self) -> Option<EntityId>;
}

trait IndicatorPort {
    fn set_indicator(&mut self, command: IndicatorCommand);
    fn current_state(&self) -> IndicatorState;
}

trait PositionFeedbackPort {
    fn position(&self) -> f64;
    fn is_valid(&self) -> bool;
}
```

### Layer 2: 하드웨어 확장 (실로봇 시점)

Layer 1을 supertrait으로 포함하는 하드웨어 상세 trait.

```rust
trait EStopHardware: ProtectiveStopPort {
    fn circuit_status(&self) -> DualCircuitStatus;
    fn raw_input_state(&self) -> [bool; 2];
}

trait BmsHardware: PowerStatePort {
    fn cell_voltages(&self) -> &[f32];
    fn cell_temperatures(&self) -> &[f32];
    fn protection_flags(&self) -> BmsProtectionFlags;
}

trait ProximitySensorHardware: ProtectiveStopPort {
    fn raw_distance_mm(&self) -> u16;
    fn sensor_type(&self) -> ProximitySensorType;
}
```

### 시뮬레이션 Tier별 활용

| Tier | Layer 1 | Layer 2 |
|------|---------|---------|
| Tier 1 (관제) | ProtectiveStopPort → always false, PowerStatePort → SOC 선형 감소 | 불필요 |
| Tier 2 (주행) | 동일 + Costmap 주입 | 불필요 |
| Tier 3 (로컬라이제이션) | 동일 | 센서 시뮬레이터 구현 시 선택적 |
| 실로봇 | 동일 (행동 동일) | 하드웨어 진단 가능 |

---

> **Amendment 2026-04-10 (ADR-013)**: 본 ADR 의 Layer 1 행동 포트들 (`ProtectiveStopPort`, `PowerStatePort`, `IdentificationPort`, `IndicatorPort`, `PositionFeedbackPort`) 의 *위치* 는 ADR-013 (Port Slot Layout & Directory Convention) 에 의해 갱신됨. 현재의 `core/probe-device` 단일 크레이트는 MS-010 진입 시점에 trait 단위로 분해되어 각각 `core/probe-port-{slot}/` 로 이동 (예: `core/probe-port-scanner/`, `core/probe-port-imu/`, `core/probe-port-bms/`, `core/probe-port-protective-stop/`, `core/probe-port-power-state/`, ...). Layer 1 / Layer 2 supertrait 패턴 자체는 그대로 유효. **2-Layer 추상화 (행동 계약 + 하드웨어 supertrait) 의 본질은 변경 없음**, 단지 trait 들이 어느 크레이트에 위치하는지가 ADR-013 의 슬롯 단위 룰을 따른다.

> **Amendment 2026-04-25 (#054, Rename `SafetyZonePort` → `ProtectiveStopPort`)**: 본 ADR 의 Layer 1 행동 포트 `SafetyZonePort` 를 **`ProtectiveStopPort`** 로 리네임. HC-2026-04-24-001 (Human 2026-04-24 #053 제기) Closed. **근거**: (1) IEC 61800-5-2 SS1/SS2 + ISO 13849 "Protective Stop" 산업 표준 용어 직접 매핑, (2) Port 의 본질 (정지 trigger 소스 — E-Stop + Zone 침범 통합) 이 이름으로 그대로 드러남, (3) Probe 내 이미 존재하는 `SafetyMonitor` / `SafetyInputs` / `SafetyDemand` / `safety_thread` 와의 명칭 혼동 해소 — `SafetyMonitor`(소비자/판정기) ↔ `ProtectiveStopPort`(입력 소스) 의 역할 분리가 이름 수준에서도 명확, (4) "Zone" 이 메서드 파라미터 `is_zone_violated(zone: SafetyZone)` 에 이미 등장하는데 Port 이름에도 중복되어 "Zone 을 관리하는 Port" 로 오독될 소지 제거. **메서드 시그니처 무변경** — `emergency_stop_active()` + `is_zone_violated(zone: SafetyZone)` 유지. `SafetyZone` enum 자체는 "zone 분류 데이터" 로 그대로 유효 (Port 이름과 분리). **Layer 2 supertrait** `EStopHardware: ProtectiveStopPort` / `ProximitySensorHardware: ProtectiveStopPort` 로 자연스럽게 상속. ADR-013 슬롯 예시 `probe-port-safety-zone/` → `probe-port-protective-stop/` 로 함께 갱신. 리네임 시점에 실제 Rust `trait` 선언은 TASK-107 Planned 상태라 아직 존재하지 않음 → 문서/doc-comment 12 파일만 치환하는 저비용 리네임. 후보 비교 (ProtectiveStopPort / SafetyStopPort / HazardDetectionPort / StopSourcePort / SafeguardPort) 및 선택 근거 상세는 세션 로그 #054 참조.

## ADR-006과의 정합성

ADR-006 §1.2에서 정의한 디바이스 Port 카테고리를 2-Layer로 재해석:

| ADR-006 카테고리 | Layer 1 매핑 | Layer 2 (미래) |
|---|---|---|
| ScannerPort | (TASK-034에서 이미 정의) | — |
| ImuPort | (TASK-034에서 이미 정의) | — |
| VisionPort | TASK-081에서 정의 | — |
| BmsPort | PowerStatePort (TASK-107) | BmsHardware (TASK-101과 연계) |
| IoMapPort | TASK-081에서 정의 (인프라) | — |
| DetectSensorPort 계열 | ProtectiveStopPort (TASK-107) | EStopHardware 등 |
| IndicatorPort | IndicatorPort (TASK-108) | 하드웨어별 확장 |
| IdentSensorPort | IdentificationPort (TASK-108) | 프로토콜별 확장 |
| AbsoluteEncoderPort | PositionFeedbackPort (TASK-108) | SSI/BiSS 확장 |

**원칙 유지**: "core에는 카테고리 Port Trait만, 구현체는 별도 크레이트" — Layer 1이 core의 카테고리 Port, Layer 2는 별도 크레이트.

---

## Layer 2 확장 시점

Layer 2는 현재 MS/TASK에 명시적으로 계획되지 않음. 실로봇 프로토타입 시점에 다음 중 하나로 처리:

1. MS-010 Phase 추가 (Phase 4: Layer 2 하드웨어 확장)
2. 별도 MS (예: MS-014 Real Robot Integration)
3. 디바이스 크레이트별 자연 확장 (probe-device-r2000 구현 시 Layer 2 포함)

**현재 결정: 옵션 3을 기본값으로.** 각 디바이스 크레이트 구현 시 Layer 2 확장이 자연스럽게 포함됨. 별도 MS/TASK로 관리할 필요는 실로봇 프로토타입 시점에 재평가.

---

## 대안 검토

| 대안 | 장점 | 단점 | 판정 |
|------|------|------|------|
| 하드웨어별 15+ Port (원래 계획) | 하드웨어 완전 커버 | 시뮬레이션 과부하, core 비대화 | **기각** |
| Layer 1만 (Layer 2 없음) | 최소 | 실로봇 진단 불가 | **기각** |
| **2-Layer (Layer 1 필수 + Layer 2 확장)** | 시뮬레이션 호환, 실로봇 확장 가능 | supertrait 구조 관리 | **채택** |
| 단일 trait + optional 메서드 | 간단 | 타입 안전성 없음, 런타임 에러 가능 | **기각** |

---

## 결과

1. MS-010 TASK-081 §A–D → TASK-107 + TASK-108로 압축 (Layer 1 행동 포트 5종)
2. 시뮬레이션(MS-006)은 Layer 1만 구현하면 동작 — Tier 1/2 즉시 가능
3. 실로봇 디바이스 크레이트는 Layer 2 supertrait으로 자연 확장
4. ADR-006 §1.2의 Port 카테고리는 Layer 1으로 재해석, 원칙 유지
