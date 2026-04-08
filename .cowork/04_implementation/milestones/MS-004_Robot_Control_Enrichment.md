# MS-004: Robot Control Enrichment


---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-004 |
| 관련 Intent | INT-003 (Robot Control), INT-004 (Fleet) |
| 관련 ADR | ADR-005 (ISO 3691-4 안전 속도 제한), ADR-006 (Port Architecture) |
| 의존 | MS-002 |
| 상태 | In Progress |
| Task 범위 | TASK-020 ~ TASK-043 + TASK-028A, TASK-039A~039D |
| 테스트 | 574 tests (누적, Phase 4 진행 중) |

---

## 배경 및 의도

### 해결하려는 문제


## Phase 구조 (7단계)

### Phase 1: 키네마틱스 (TASK-020~024) — Done

4종 드라이브 타입의 순기구학/역기구학 완전 구현.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-020 | FK/IK 전 타입 보강 | Done | ForwardKinematics trait + 4 구현체, 편심 오프셋, ICC |
| TASK-021 | Mecanum 3축 속도 벡터 | Done | Y축 strafing + 바퀴 위치 기반 omega |
| TASK-022 | DoubleSteer ICC 곡선 주행 | Done | 6종 DriveMethod, 좌표 분리 |
| TASK-023 | SingleSteer 편심 오프셋 + PID | Done | 실차 정밀도, 조향 PID |
| TASK-024 | probe-math 유틸 크레이트 | Done | 각도, 좌표, 거리, 기하, 오도메트리 |

### Phase 2: 모션 제어 (TASK-025~027B) — Done

비대칭 가감속, S-curve, ISO 3691-4 안전 속도 제한, 케이블 보호.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-025 | DriveProfile 시스템 | Done | DriveMethod/DriveCommand, 모드별 프로필 |
| TASK-026 | 비대칭 가감속 + 도착 감속 | Done | 4사분면 ramp, arrival_speed_limit |
| TASK-027 | 안전 속도 제한 | Done | ISO 3691-4, SafetySpeedLimit, ADR-005 |
| TASK-027A | S-curve jerk-limited 프로필 | Done | 8 km/h 고속 AGV 적재물 안전 |
| TASK-027B | 조향 케이블 보호 | Done | max_angle ±98°, 3단계 readiness |

### Phase 2.5: 프로세스 아키텍처 (TASK-028~028A) — Done (028A Planned)

멀티스레드 제어 아키텍처 + Algorithm Port Traits.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-028 | 프로세스 아키텍처 | Done | probe-runtime 크레이트, RT 3스레드 + tokio, 25 tests |
| TASK-028A | AlgorithmThread → tokio task 전환 확인/리팩터링 | Planned | ADR-006 §2 정합성 검증, 필요 시 std::thread→tokio 전환 |

### Phase 3: 네비게이션 (TASK-029~033) — Planned

> 📌 **구현 전 ADR-006 §1.1 (알고리즘 Port) 참조** — NavigationPort/PerceptionPort trait 기반으로 구현.

| Task | 제목 | 상태 |
|------|------|------|
| TASK-029 | TraversalGrid + Layered Architecture (Static/Dynamic/Inflation) | Done |
| TASK-030 | A* Path Planner | Planned |
| TASK-031 | 경로 보간 + Savitzky-Golay 스무딩 | Planned |
| TASK-032 | MPPI Local Planner + Cost Function 시스템 | Planned |
| TASK-033 | Node-Link 그래프 + 5-Node 슬라이딩 윈도우 | Planned |

### Phase 4: 위치 추종 (TASK-034~036) — In Progress

> 📌 **ADR-006 §1.2 (디바이스 Port) 참조** — TASK-034는 로컬라이제이션용 최소 센서 인터페이스만 정의. 전체 DeviceInfo + 카테고리 Port 확장은 MS-010 Phase 1에서 수행.

| Task | 제목 | 상태 |
|------|------|------|
| TASK-034 | 센서 인터페이스 trait — 3종 ScanData + ImuCapability + SensorHealth | Done |
| TASK-035 | 반사판 기반 로컬라이제이션 | Planned |
| TASK-036 | SBRH 하이브리드 (반사판+SLAM) | Planned |

### Phase 5: 시스템 인프라 + BMS (TASK-037~039D) — Planned

> 📌 **구현 전 ADR-006 §2, §4 참조** — 스레드/태스크 아키텍처, 크레이트 구조 정합성 확인.

| Task | 제목 | 상태 |
|------|------|------|
| TASK-037 | 알람 시스템 (5단계 + 디바운싱) | Planned |
| TASK-038 | TransformTree (map→odom→base_link) | Planned |
| TASK-039 | 필터 크레이트 (EWMA, ParticleFilter) | Planned |
| TASK-039A | probe-system (OS 모니터링 유틸: CPU/메모리/디스크, sysinfo 래핑) | Planned |
| TASK-039B | BmsPort trait (SoC/SoH/전압/전류/셀 온도/보호 플래그 20+, Master/Slave) | Planned |
| TASK-039C | ContactorPort (Main/Charge contactor 이중화 제어) | Planned |
| TASK-039D | BMS → SafetySpeedLimit 연동 (저배터리 감속 → 충전 스테이션 복귀 트리거) | Planned |

### Phase 6: 고급 경로 계획 (TASK-040~041) — Planned

| Task | 제목 | 상태 |
|------|------|------|
| TASK-040 | SMAC Lattice Planner | Planned |
| TASK-041 | 드라이브 타입별 경로 추종 | Planned |

### Phase 7: 고급 위치 추종 (TASK-042~043) — Planned

| Task | 제목 | 상태 |
|------|------|------|
| TASK-042 | 2D LIO (라인 피처 + IMU) | Planned |
| TASK-043 | 3D LIO 확장 | Planned |

---

## tick 파이프라인 (Phase 2.5 기준)

```
planner(+arrival decel) → safety_limit.apply() → VelocityShaper(+S-curve)
  → SteeringServo(+cable protect) → Motor → FK → Localization
```

---

## 참고 문서

- ADR-005: ISO 3691-4 이중 제한
- ADR-006: Robot Port Architecture (프로세스 아키텍처, Algorithm Port)
- 세션 #012~015: 구현 상세 로그
