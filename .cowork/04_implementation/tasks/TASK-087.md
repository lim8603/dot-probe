# TASK-087 — probe-device-virtual (리치 행동 가상 디바이스)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-087 |
| 관련 Milestone | MS-010 (Phase 3) |
| 관련 ADR | ADR-017 (Simulation — 가상 device "행동 not 물리"), ADR-012 (2-Layer Device), ADR-016 R3 (plugins/devices/) |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #064)** |
| 의존 | TASK-081/084 (device/attachment ports), TASK-085 (AttachmentRuntime) |

---

## 개요

ADR-017 의 "동일 계약, 디바이스 계층만 스왑" 을 실현하는 가상 디바이스 크레이트. 기존 `Stub*` 더블보다 **리치한 행동 모델**(시간에 따라 진행) — 하드웨어 없이 부팅한 로봇이 실제 control/attachment 런타임을 end-to-end 로 구동.

## Essence (Human 승인, 2026-06-24 #064)
- Phase 3 진행=**통합 수직 슬라이스**, 가상 디바이스 깊이=**리치 행동 모델 신규**(Stub 재사용 아님).

## 산출물 (카테고리별 분리 — `<group>/<category>/<package>` 불변식 준수)

> Human 검토(#064): cross-category 단일 크레이트(`devices/probe-device-virtual`)는 "category 안에 package" 구조를 깸 → **카테고리별 `{type}-virtual` 크레이트로 분리**. 명명 `probe-{slot}-{type}-{impl}` (impl=virtual, `-hydraulic`/`-can` 과 동형).

- **`plugins/devices/attachments/lifts/probe-attachment-lift-virtual`** — `VirtualLift`(`LiftPort`): **시간적분 높이**(명령시점 위치+경과시간 순수 계산, 외부 ticker 불필요 → AttachmentRuntime 주기 질의가 모션 진행 관측), 상단 도달 시 `Holding`/하단 `Idle`/중간정지 `Holding`. 데모 주인공. 6 tests.
- **`plugins/devices/bms/probe-device-bms-virtual`** — `VirtualBattery`(`PowerStatePort`+`DeviceDriver`+`Connectable`): read() 사이클마다 SoC 드레인(충전 역전), `can_operate()` 최소 SoC 게이트, DeviceManager 구동. per-cycle 드레인=결정적 테스트. 6 tests.
- 나머지 카테고리(scanner/IMU/IoMap/vision/conveyor/gripper)는 동일 패턴으로 해당 카테고리에 `{type}-virtual` 추가(MS-006 시뮬레이터와 충실도 수렴).

## 검증
- probe-device-virtual **12 tests** (lift 6 + battery 6, integrate 순수함수 결정적 + Instant 기반 통합), clippy 0(match_same_arms 병합), fmt clean.

## 후속
- 추가 카테고리 가상 구현, MS-006 시뮬레이터와의 충실도 정렬, 디바이스 텔레메트리→control 루프 와이어링.
