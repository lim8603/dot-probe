# TASK-086 — DeviceFactory + AlgoFactory (ModelConfig.toml → 동적 조립)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-086 |
| 관련 Milestone | MS-010 (Phase 3) |
| 관련 ADR | ADR-006 §5 (설정 기반 조립), ADR-016 (계층 — core ⊄ plugins), ADR-014 §8 (bundle vs toml), ADR-018 ③ (TeleopBinding) |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #064)** |
| 의존 | TASK-081~085, TASK-087 |

---

## 개요

`ModelConfig.toml` → Factory → `Box<dyn Port>` 동적 조립. **핵심 계층 결정**: `core/` 는 `plugins/` 를 의존할 수 없으므로(ADR-016) "config 문자열 → 구체 plugin 생성자" 레지스트리는 조립 계층(servers/robot)에만 둔다.

## Essence (Human 승인, 2026-06-24 #064)
- Factory 구체 와이어링 위치 = **servers/robot** (스키마+메커니즘은 core/probe-runtime). bundle 추출은 MS-009.

## 산출물

**`core/probe-runtime/src/config.rs`** (plugin-무의존 스키마 + 파서):
- `ModelConfig{ robot, algorithms, devices, attachment, teleop }` + `from_toml_str`. `RobotSection`/`AlgorithmsSection`/`AlgoChoice`(type+source)/`DeviceSection`(id+type+flatten params)/`AttachmentSection`. `teleop` 은 기존 `TeleopBinding`(TASK-133) 재사용. `ConfigError`. toml dep 추가. 4 tests.

**`servers/robot/src/factory.rs`** (구체 레지스트리 — plugins 의존 허용 계층):
- `AlgoFactory`: `build_localization`(reflector|stub) / `build_navigation`(stub) / `build_perception`(stub). `DeviceFactory`: `build_device`(virtual_battery). `AttachmentFactory`: `build_attachment`(virtual_lift).
- 셀렉터 **feature-gate**(ADR-006 §3.3): feature 없는 빌드는 `FactoryError::FeatureDisabled` 로 fail-fast(무음 대체 금지). 미지 셀렉터는 `UnknownKind`.
- nav 의 mppi(복합 생성자)·perception 의 traversal_grid(PerceptionPort impl 부재)는 현재 미배선 → 명시적 에러, 후속.

## 검증
- config 4 tests + factory 5 tests (servers/robot). clippy 0, fmt clean.

## 후속
- mppi/traversal_grid config 조립, dynamic_lib/wasm/grpc source(ADR-006 §1.1), MS-009 bundle 추출.
