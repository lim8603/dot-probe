# TASK-081C: Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081C |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081A (Done) · TASK-081B (Planned) · **TASK-081C (본, Planned)** · TASK-081D (크레이트 해체, Planned) |
| 관련 ADR | ADR-006 §1.2 · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Planned** |
| 의존 | TASK-081A (DeviceInfo supertrait 확정) · TASK-034 (Scanner/IMU 산출물 존재) |
| 후속 차단자 해제 | 본 TASK Done 시 TASK-081B (VisionPort neueler slot 모듈로 만들 때 참조 패턴 확보) / TASK-081D (모듈 → 크레이트 해체 단순화) 전제 충족 |

---

## 의도

MS-010 Phase 1 에서 BMS / Contactor / Brake 가 모두 `probe-device::{slot}/{mod,types,port,stub}.rs` 4-파일 slot 모듈 구조로 일관화된 반면, TASK-034 (2026-04-09 #019) 에서 도입된 `sensor.rs` 는 **single-file 에 ScannerPort + ImuPort 2 slot 이 혼재**한 상태로 남아있다. `types.rs` 도 공통 타입 (`SensorHealth` / `MountingPosition`) 과 scanner/imu domain 타입 (`LaserScan2D` / `PointCloud3D` / `DepthImage` / `ImuData` 등) 이 섞여 있다.

### 이 TASK 가 필요한 이유

1. **일관성** — BMS/Contactor/Brake slot 모듈 패턴 (ADR-013 Amendment 2026-04-18 명문화) 이 5개 slot (Scanner/IMU/BMS/Contactor/Brake) 중 3개에만 적용된 비대칭 해소
2. **TASK-081B 선행** — VisionPort/IoMapPort 를 `vision/` / `iomap/` slot 모듈로 만들 때 `scanner/` / `imu/` 선례가 있어야 패턴 확립
3. **TASK-081D 단순화** — 크레이트 해체 시 "모듈 분리 + 크레이트 분리" 2 작업을 한 TASK 에 묶으면 위험 집중. 모듈 분리를 먼저 끝내두면 TASK-081D 는 "Cargo workspace 재편" 단일 축 작업으로 축소
4. **DeviceInfo supertrait 흡수 완성** — TASK-081A 는 BMS/Contactor/Brake 3종만 대상이었음. `ScannerPort` + `ImuPort` 도 동일 supertrait 로 흡수하여 5 Port 전부 `: DeviceInfo` 로 통일

## 범위

### 파일 구조 (목표)

```
core/probe-device/src/
├── lib.rs                             # re-export 갱신
├── device_info.rs                     # (이미 있음)
├── error.rs                           # (공통) 유지
├── common.rs (or types.rs 축소)        # SensorHealth / SensorStatus / MountingPosition 만
├── scanner/                           # (신규)
│   ├── mod.rs                         # re-export + tests
│   ├── types.rs                       # LaserScan2D / PointCloud3D / DepthImage / ScanData / SafetyFieldStatus / ScannerType / CameraIntrinsics / Point3D
│   ├── port.rs                        # ScannerPort trait (: DeviceInfo)
│   └── stub.rs                        # StubScanner (impl DeviceInfo + impl ScannerPort)
├── imu/                               # (신규)
│   ├── mod.rs
│   ├── types.rs                       # ImuData / ImuCapability
│   ├── port.rs                        # ImuPort trait (: DeviceInfo)
│   └── stub.rs                        # StubImu
├── bms/ · contactor/ · brake/         # (이미 있음)
```

### 핵심 작업

1. **sensor.rs → scanner/ + imu/ 분리** — TASK-034 산출물 이식. trait / Stub / test 전체
2. **types.rs 재분류** — 공통 타입 (`SensorHealth` / `SensorStatus` / `MountingPosition`) 만 유지, scanner/imu domain 타입은 각 `{slot}/types.rs` 로 이동
3. **ScannerPort + ImuPort `: DeviceInfo` supertrait 흡수** — `device_id()` / `update_rate_hz()` / `health()` 제거, `impl DeviceInfo for StubScanner/StubImu` 블록 분리 (TASK-081A 선례 답습)
4. **re-export 호환성** — `lib.rs` 에서 `pub use scanner::{LaserScan2D, PointCloud3D, ...}` 유지하여 기존 호출처 import 경로 보존 (점진 마이그레이션). 신규 코드는 slot 경로 사용 권장
5. **`Point3D` / `CameraIntrinsics` 위치 결정** — scanner + vision 공용 가능성 있음. Human Essence Q 에서 결정 (현재 안: `scanner/types.rs` 내부 → VisionPort 설계 시점에 `common.rs` 승격 재평가)

## 본질 결정 (Planned — 착수 시 Q1~Q7 도출)

(TASK-081A / TASK-089B 선례 재사용)

예상 Q 항목:
- Q1: `Point3D` / `CameraIntrinsics` 위치 (scanner/types.rs vs common.rs)
- Q2: `ScannerPort` / `ImuPort` 의 `: DeviceInfo` 흡수 범위 (TASK-081A 와 동일 패턴)
- Q3: 기존 `sensor.rs` 의 re-export 유지 기간 (점진 vs 즉시 제거)
- Q4: test 모듈 구조 (기존 sensor.rs 의 공용 helper 분할 원칙)
- Q5: 검증 기준 (workspace 1255 → ~1255 유지, 신규 테스트 0 — 이동만)
- Q6: 호출처 마이그레이션 (re-export 덕분에 touch 최소 예상)
- Q7: 커밋 분리 전략 (scanner + imu 2 커밋 vs 단일 refactor 커밋)

## 검증 기준

- `cargo test --workspace`: 1255 → 1255 (±신규 tests) passed / 0 failed
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings (Appendix C.8 regression-gate 유지)
- `cargo fmt --all -- --check`: clean
- ScannerPort + ImuPort `: DeviceInfo` supertrait bound 전환 확인
- `lib.rs` re-export 로 기존 호출처 (probe-robot / probe-runtime / probe-tests) touch 없음 목표

## 리스크

| 리스크 | 가능성 | 완화 |
|--------|--------|------|
| `types.rs` 공통/domain 경계 판단 실수 (예: `Point3D` 가 scanner 전용인지 vision 공용인지) | Medium | Phase A Essence Q1 에서 Human 결정. 경계 모호한 타입은 일단 `common.rs` 에 두고 VisionPort 설계 시점에 재평가 |
| 호출처 import 경로 대량 변경 (re-export 빠지면) | Medium | re-export 유지 필수. `lib.rs` `pub use` 로 기존 경로 호환성 보장, 신규 코드는 slot 경로 문서 권장 |
| TASK-034 test 모듈의 helper 가 scanner/imu 양쪽에서 공유되어 분할 어려움 | Low | 공용 helper 는 `common.rs` 또는 `tests/` 최상위로 이동 |

## Phase 구성 (착수 시 확정)

| Phase | 내용 |
|-------|------|
| A | Scaffolding — Essence Q1~Q7 Human 승인 + task/milestone/state sync |
| B | Code — sensor.rs 분리 + types.rs 재분류 + DeviceInfo supertrait 흡수 + re-export + workspace 검증 |
| C | Docs & Sync — Done 마킹 + registry/milestone/state/knowledge_base 동기화 |

---

## 실제 산출물

(Phase B 완료 시 기록)
