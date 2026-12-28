# TASK-034: 센서 인터페이스 trait (LaserScanner, IMU) — 로컬라이제이션용 최소 인터페이스

| 항목 | 내용 |
|------|------|
| Task ID | TASK-034 |
| 관련 Milestone | MS-004 (Phase 4) |
| 관련 ADR | ADR-006 §1.2 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-08 |
| 세션 | #019 |

---

## 의도

MS-004 Phase 4 (위치 추종)의 선행 작업으로, 로컬라이제이션/퍼셉션 알고리즘이 센서 데이터를 소비하기 위한 **최소 인터페이스**를 정의한다. 전체 DeviceInfo + Connectable 라이프사이클은 MS-010 (TASK-081+) 범위.

## 리서치

Human 피드백 4건을 반영한 사전 리서치 수행:

1. **스캐너 타입 조사** — 5종 (2D LiDAR, 3D Multi-layer, Solid-state 3D, Safety Scanner, ToF Camera). 데이터 형태가 근본적으로 다르므로 단일 구조체가 아닌 3종 분리 + enum.
2. **스캔 인터벌** — 센서별 15~90 Hz. trait에 `update_rate_hz()` + 데이터에 `scan_time_ms` 필드.
3. **IMU Capability** — 6-DOF/9-DOF/AHRS/INS 계층. bitflags 패턴으로 알고리즘이 초기화 시 1회 확인.
4. **연결 상태** — SensorHealth (Ok/Stale/Error) 최소 모델. MS-010 Connectable trait으로 파괴적 변경 없이 확장 가능.

리서치 문서: `docs/research/sensor_interface_survey.md`

## 구현 내용

### 데이터 타입 (types.rs)

| 타입 | 설명 |
|------|------|
| `ScannerType` | 5종 스캐너 하드웨어 카테고리 enum |
| `LaserScan2D` | 2D 극좌표 ranges + intensities + SafetyFieldStatus |
| `SafetyFieldStatus` | 안전 스캐너 보호/경고 영역 상태 |
| `Point3D` | 3D 점 (x,y,z + intensity + ring_id) |
| `PointCloud3D` | 3D 점군 (spinning/solid-state LiDAR) |
| `CameraIntrinsics` | 카메라 내부 파라미터 (fx, fy, cx, cy) |
| `DepthImage` | ToF 깊이 행렬 + 내부 파라미터 |
| `ScanData` | 3종 wrapper enum (Scan2D/Cloud3D/Depth) |
| `ImuCapability` | 자체 bitflags (GYRO/ACCEL/MAG/ORIENT) |
| `ImuData` | 4종 Option 필드 (angular_velocity, linear_acceleration, magnetic_field, orientation) |
| `SensorStatus` | Ok/Stale/Error 3상태 |
| `SensorHealth` | status + last_update_ms + error_count |

### Port Trait (sensor.rs)

| 트레이트 | 메서드 |
|----------|--------|
| `ScannerPort` | `device_id()`, `scanner_type()`, `update_rate_hz()`, `latest_scan()`, `health()` |
| `ImuPort` | `device_id()`, `capabilities()`, `update_rate_hz()`, `latest_reading()`, `health()` |

### Stub 구현

- `StubScanner` — 테스트용 정적 스캔 주입
- `StubImu` — 3종 팩토리 (`new_6dof`, `new_ahrs`, `new_9dof`) + 커스텀

### 포트 입력 확장 (port.rs)

- `LocalizationInput` += `scan: Option<ScanData>`, `scan_health`, `imu: Option<ImuData>`, `imu_health`
- `PerceptionInput` += `scan: Option<ScanData>`, `scan_health`

## 주요 결정

- `ImuCapability`를 외부 `bitflags` 크레이트 없이 자체 구현 — 의존성 최소화
- 3종 ScanData enum: ROS2 `sensor_msgs` 패턴 참조, 데이터 형태 비호환이므로 단일 구조체 불가
- SensorHealth에 `connect()`/`disconnect()` 없음 — MS-010 Connectable trait 범위

## 산출물

- `core/probe-robot/src/types.rs` (확장)
- `core/probe-robot/src/sensor.rs` (신규)
- `core/probe-robot/src/port.rs` (수정)
- `core/probe-robot/src/lib.rs` (수정)
- `core/probe-runtime/src/control_thread.rs` (수정)
- `docs/research/sensor_interface_survey.md` (신규)

## 테스트

- 24개 신규 테스트 (sensor.rs)
- 전체 574 tests 통과
