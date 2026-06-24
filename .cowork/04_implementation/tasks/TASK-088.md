# TASK-088 — Robot Server 단일 바이너리 조립 (servers/robot + feature flag)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-088 |
| 관련 Milestone | MS-010 (Phase 3) |
| 관련 ADR | ADR-006 §4 (크레이트 구조)/§5 (설정 조립)/§3.3 (단일 바이너리 + feature flag), ADR-016 R1 (servers/=hexagon), ADR-017 (Simulation-First) |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #064)** |
| 의존 | TASK-086 (Factory), TASK-087 (virtual devices) |

---

## 개요

`servers/robot` 단일 바이너리가 `ModelConfig.toml` 을 읽어 Factory 로 조립 → `RobotProcess` 기동 → 실행 → graceful shutdown. #061 의 thin slice(localization 하드코딩)를 **설정 기반 조립**으로 대체.

## 산출물

**`servers/robot`** (`probe-robot-server`):
- `main.rs` `#[tokio::main]`: toml 로드(argv[1] 또는 임베드 `models/virtual_default.toml`) → `ModelConfig::from_toml_str` → `AlgoFactory`(loc/nav/perc) → `RobotProcess::spawn` → `DeviceFactory`→`device_manager().add_connectable`(가상 디바이스) → `AttachmentFactory`→`attach_attachment_runtime`(가상 리프트) → `Initialize` + `LiftUp` 데모 → 6×300ms 상태 출력 → `shutdown`.
- **feature flag**(ADR-006 §3.3): `default=["reflector","virtual"]`, `reflector`/`virtual` → optional plugin deps. feature off 시 Factory 가 `FeatureDisabled` 보고.
- `models/virtual_default.toml` 예시(임베드 = factory 테스트 fixture 겸용).

## 검증
- 실행 확인: 부팅 → reflector 조립 → battery `Running` → attachment **Active → Holding**(가상 리프트 상단 도달) → clean shutdown.
- servers/robot factory 5 tests. clippy 0(map_or_else, FeatureDisabled dead_code RATIONALE), fmt clean.
- 전체 워크스페이스 1512 → **1533 tests (+21)**, 0 failed.

## 범위 밖 (명시)
- 장기 실행 + 시그널 핸들링(현재 데모는 고정 시간 후 종료), FleetInterface 결선, 실 드라이버 feature, mppi/traversal_grid 조립 → 후속.
- bundle(robot-bundle-*) 추출 → MS-009 (ADR-014).
