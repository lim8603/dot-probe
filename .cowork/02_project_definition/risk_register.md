# Risk Register

> 식별된 리스크와 대응 전략 — 선제적 리스크 관리

---

## 목적

프로젝트 수행 중 예상되는 리스크를 **사전에 식별하고 대응 전략**을 수립한다.
AI는 기술적 리스크를, Human은 비즈니스/조직적 리스크를 주로 식별한다.

---

## Risk Register

| ID | 리스크 | 카테고리 | 발생 확률 | 영향도 | 등급 | 대응 전략 | 담당 | 상태 |
|----|--------|---------|----------|--------|------|----------|------|------|
| RSK-001 | Event Log 2차 저장소 미확정 — TimescaleDB vs 대안 비교 없이 설계 진행 시 나중에 저장소 교체 비용 발생 | 기술 | M | H | High | 완화: Design Phase 초기 ADR-003에서 대안 비교 후 확정 | Joint | Open |
| RSK-002 | DWG 파서 Rust 생태계 부족 — Autodesk 독점 포맷, Rust 라이브러리 1개뿐. 파싱 품질/호환성 미검증 | 기술 | M | M | Medium | 완화: DXF 우선 지원으로 리스크 축소. DWG는 Design Phase에서 실현 가능성 검토 후 결정 | AI | Open |
| RSK-003 | 1인 개발 + AI 팀으로 7 Intent / 152건 요구사항 구현 범위 과다 — 일정 지연 또는 품질 저하 | 자원 | H | H | Critical | 완화: Milestone 기반 Must 우선순위 집중. MVP 범위를 INT-001~004 + INT-005(최소)로 제한 검토 | Human | Open |
| RSK-004 | 100대 동시 관제 성능 미검증 — 실측 데이터 없이 300대 설계 목표 설정. MQTT, Event Log I/O, TaskAllocation 병목 미확인 | 기술 | M | H | High | 완화: Build Phase 초기에 100대 시뮬레이션 성능 프로파일링 Milestone 설정. 결과로 300대 목표 현실성 판단 | Joint | Open |
| RSK-005 | rumqttd 내장 브로커 프로덕션 안정성 미검증 — 대규모 동시 연결, 장시간 운영 시 안정성 데이터 부족 | 기술 | L | H | Medium | 완화: 외부 브로커(EMQX) 옵션 유지. Build Phase에서 rumqttd 부하 벤치마크 실시 | AI | Open |
| RSK-006 | 현장 네트워크 100ms 지연 가정 위반 — 공장/물류 현장 Wi-Fi 환경에 따라 지연 초과 가능 | 외부 | M | M | Medium | 완화: 로봇 자율 안전 정지(로컬 판단), Graceful Degradation 설계. 네트워크 품질 모니터링 포함 | Joint | Open |
| RSK-007 | 분산 시스템에서 완전 결정론 달성 난이도 — Plugin/Adapter 확장 시 비결정적 요소 유입 가능 | 기술 | M | H | High | 완화: Core 중앙 시드 관리, Event Sourcing 아키텍처. Plugin 개발 가이드에 결정론 규칙 명시 | AI | Open |
| RSK-008 | WASM↔React 하이브리드 통합 복잡성 — 메모리 관리, 타입 브릿징, 디버깅 도구 미성숙 | 기술 | M | M | Medium | 완화: WASM 사용 범위를 핵심 연산 로직(World IR 파싱, Event 역직렬화)으로 제한. UI 로직은 TS로 유지 | AI | Open |
| RSK-009 | Thermal safety grade 가 BMS flag 에만 의존 — 온도 연속값(`max_cell_temp_c`) 기반 독립 grade 경로 없음. 저품질 BMS IC 가 flag 를 올리지 않으면 55°C 에서도 Emergency 미발동 — safety weakest link 가 BMS 벤더에 종속 | 기술 | M | H | High | **Resolved (2026-04-23 #048, TASK-125 Done)**. ADR-005 Amendment #3 + TASK-125 Phase A~E 완료. `SafetyMonitor::classify_thermal` 가 `battery.max_cell_temp_c` 연속값을 직접 판정 (기본 Warning 50 / Danger 55 / Emergency 60 / Low -10°C, **`set_thermal_thresholds()` API 로 배터리 모델별 UI 설정 가능**). BMS flag 와 worst-wins 독립 bump, 2°C Danger→Warning hysteresis, NaN/Inf → Emergency. "데이터 부재" 는 driver 책임 경계로 분리 (transient serial loss 를 Emergency false-positive 로 만들지 않음, Q6 재정의 by Human). 통합 회귀 테스트 `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` 10× flake-free. TASK-103 RV-103-01 Resolved 동반 | AI | Closed |
| RSK-010 | 충전 세션 중 `charge contactor Closed` 상태가 항상 `AlarmGrade::Emergency` 로 표면화 — 정상 충전이 관제 UI 에 Emergency 알람으로 오탐될 수 있음. interlock 의도는 맞지만 presentation 계층 contract 누락 | 기술 | M | M | Medium | **Resolved (2026-06-30 #071, TASK-104 Part B).** Human Essence: 안전 회귀 회피 위해 **grade는 Emergency 유지(모션 차단 factor 0.0 불변) + 표현 플래그**로 해소. 발견: charge contactor 도통의 모션차단이 AlarmGrade 경로에만 의존(for_grade(Emergency)=0.0 정지 vs Warning=0.5 주행허용) → grade 다운 시 충전 중 주행 가능(회귀). `core/probe-robot/src/mapping.rs::is_expected_charging_interlock(battery, bank)` 순수 함수 신설 — charge 접촉기 도통 + BMS ChargeState::Charging(정상 충전 세션)이면 true, 도통하나 미충전(welded/미예상 결합/idle/discharging)이면 false(실 위험). interlock·모션차단 무변경, 관제 UI/Fleet이 정상 충전을 빨간 Emergency *fault* 대신 "Charging"으로 표현하는 presentation contract만 제공(UI 소비는 MS-007). 3 단위 테스트, clippy 0. TASK-103 RV-103-02 Resolved 동반 | Joint | Closed |
| RSK-011 | Fleet adapter 가 로봇 건강 스냅샷을 consistent tick 에 읽기 어려움 — `SharedSafetyState` (grade) + `SharedHealthState::envelope` (Mutex) + `SharedHealthState::demand` (Mutex) 3 곳 분산. 순차 read 중 safety_thread 가 갱신하면 inconsistent view 가능 | 기술 | L | M | Low | 완화: MS-005 Fleet Server 설계 시 `RobotHealthSnapshot { grade, envelope, demand }` atomic-swap 래퍼 추가 검토. 현재 단위 테스트는 독립이라 race 미노출. TASK-103 RV-103-05 승격 (2026-04-18) | AI | Open |
| RSK-012 | `MotionEnvelope` 가 회생 제동 CCL 제약을 표현 못함 — 단일 `max_accel` 필드라 "discharging (traction) accel cap" 과 "regen (braking into pack) accel cap" 분리 불가. 저 SoH 팩 / 고 SoC / 저온 상태에서 BMS 가 강제하는 CCL 보다 빠른 회생 감속이 발생하면 BMS 보호 차단 (charge overcurrent) 또는 bus 과전압 위험. 현 구조는 "감속은 브레이크로 항상 가능" 가정에 의존하나 실제는 모터 회생 → BMS 흡수 경로가 선행 | 기술 | M | M | Medium | 완화: **TASK-104 ChargerPort/배정 설계 시점에 해소 (비고 참조)** — (a) `MotionEnvelope` 에 `max_regen_accel` 분리 필드 추가, 또는 (b) `PowerEnvelope` 에 regen 전용 DerateTable. BMS CCL (`charge_current_limit_a`) 는 TASK-101 Amendment 로 이미 확보됨, 남은 작업은 motion 계층 연결. **ADR-005 후속 Amendment 수반** (safety decel path 에서 regen-bound 별도 고려). TASK-089B 후속 트리거 3 각인 (2026-04-24 #050). **Resolved (2026-06-30 #071, TASK-104 Part C, ADR-005 Amendment #4).** Human Essence: regen cap=정상 모터 제동만, 비상정지·FULL_STOP=기계식 브레이크(regen 무관, 무제한 감속). `MotionEnvelope.max_regen_accel` 분리 필드(FULL_STOP/new() 기본 INFINITY로 멈춤 보장·기존 동작 보존) + `PowerEnvelope.compute` CCL→regen 결선(미보고 시 무게이팅) + `shape_with_envelope` linear/lateral 감속에 `min(profile.decel, regen)`. 8 신규 테스트, 381 회귀 0, clippy 0. | AI | Closed |
| RSK-014 | **Depth-first 진행 순서 리스크 (트리거 3종)** — 1인 개발 습관상 주제별 깊이 우선 구현으로 "항상 실행 가능한 SW"와의 거리가 유지됨(#079 Fable 5 리뷰 + Master 자가 진단). 현시점 Green이나, 아래 3개 트리거 시점을 검증 없이 통과하면 등급 상승: ① **TASK-059(레이아웃 편집기) 착수 전** MapLibre 커스텀 CRS + 초대형 CAD 타일(80k×60k px, 1px=1cm) 렌더링 미검증 진입 → 편집기 구현 후 맵엔진 교체 비용 수 배 (SDD v1.5는 이 사유로 MapLibre를 명시 탈락시켰었음) ② **플러그인 추가 누적 전** 결정론 회귀 테스트 부재 → 비결정성 유입 역추적 비용 기하급수 증가 (RSK-007 실측 방어선 부재) ③ **실물 디바이스 드라이버 착수 전** unwrap/expect 관례(현 1,015건, stub 중심) 게이트 부재 → 현장 장애로 발현 | 기술/자원 | M | H | High | 완화: 트리거별 선행 Task 등재 — ① ~~**TASK-138**(맵 스파이크)~~ **✅ 해소(#098): TASK-138 Done → ADR-023 OpenLayers 단일 엔진 확정, TASK-059 편집기 게이트 해제** ② ~~**TASK-139**(결정론 회귀 CI, MS-006 착수 전 조기 실행)~~ **✅ 해소(#104): `determinism.rs` CI 게이트 + ADR-026(sans-IO 도메인 전이 규율) — 신규 전이 코드는 순수 `step(state,input)→(state',events)` 가 기본값이고, 게이트가 최후 방어선이다** ③ **TASK-140**(clippy `unwrap_used`/`expect_used` 게이트, 실드라이버 필수 선행) — **#171 실측: 프로덕션 경로(lib+bins, 기본 피처) 92건**(expect 78 · unwrap 14). 위 본문의 「1,015건」은 테스트를 포함해 센 수였다. 각 Task 착수 판단 시 본 리스크 자동 점검. 3건 완료 시 Closed | Joint | Mitigating (②/3 — ③ 잔여) |
| RSK-013 | per-hop traffic 게이팅(TASK-049 d)의 head-on 데드락 — 같은 코리도를 역방향 통과하는 두 로봇이 서로의 점유 zone 진입을 요청하면 BasicTrafficManager(1존1로봇, 우선순위/예약 없음)가 양쪽 모두 Wait → 영구 정지. 또한 dispatch 시점 1회 plan 이라 차단 시 재계획 없음. 저밀도 MVP(분리 목적지·동방향 큐잉)에서는 미발현하나, 고밀도/양방향 트래픽에서 발현 | 기술 | M | M | Medium | 완화: MVP(MS-005)는 BasicTrafficManager로 충분(저밀도). **TASK-134**(고급 traffic 전략: priority + 예약 lookahead + head-on yield/retreat) + **TASK-135**(이동 중 재계획)로 해소 — 스케줄: TASK-051(MVP E2E) 이후. 데드락 해소 메커니즘(retreat vs passing-place)·포트 계약 확장은 ADR 후보. probe-traffic-basic README가 "priority/reservation = future strategies"로 이미 명시 | AI | Open |

---

## 리스크 등급 기준

| 영향도 \ 확률 | High | Medium | Low |
|--------------|------|--------|-----|
| **High** | Critical | High | Medium |
| **Medium** | High | Medium | Low |
| **Low** | Medium | Low | Low |
