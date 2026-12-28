# Sensor Interface Survey — TASK-034

> 산업용 AGV/AMR 센서 인터페이스 설계를 위한 조사 결과

| 항목 | 내용 |
|------|------|
| 작성일 | 2026-04-08 |
| 관련 Task | TASK-034 |
| 관련 ADR | ADR-006 §1.2 |

---

## 1. 스캐너 타입별 데이터 구조

### 1.1 2D LiDAR (Single-plane)

| 항목 | 내용 |
|------|------|
| 대표 제품 | SICK TiM571, Pepperl+Fuchs R2000, Hokuyo UTM-30LX |
| 출력 형태 | 1D 극좌표 배열 (angle_min/max/increment + ranges[]) |
| 반사 강도 | 제공 (intensities[], 반사판 로컬라이제이션 핵심) |
| 스캔 레이트 | 15~50 Hz (TiM: 15 Hz, R2000: 50 Hz) |
| 좌표계 | 센서 중심 2D 극좌표 → (x, y) 변환 |
| 포인트 수 | 271 (TiM) ~ 25,200 (R2000) |

AGV 네비게이션/SLAM의 핵심 센서. 균일 각도 간격, 단일 평면.

### 1.2 3D Multi-layer LiDAR (Mechanical spinning)

| 항목 | 내용 |
|------|------|
| 대표 제품 | Ouster OS1-64, Velodyne VLP-16 |
| 출력 형태 | 3D 점군 (x, y, z) + intensity + ring_id + per-point timestamp |
| 레이어 | 16/32/64/128 평면 (ring/channel 구분) |
| 스캔 레이트 | 10~20 Hz (회전당) |
| 좌표계 | 센서 중심 3D 직교좌표 |
| 데이터량 | 2D 대비 100~1,000x (수십만 점/프레임) |

다층 구조 (ring_id). 비정형 지형, 3D SLAM, 옥외 AMR용.

### 1.3 Solid-state 3D LiDAR (No moving parts)

| 항목 | 내용 |
|------|------|
| 대표 제품 | Livox Mid-360, Hesai QT64 |
| 출력 형태 | 3D 점군 (x, y, z) + intensity |
| 특성 | 비반복 스캔 패턴 (시간 경과에 따라 커버리지 증가) |
| 스캔 레이트 | 10~20 Hz (프레임 기준) |
| FOV | 회전형보다 좁음 (반구형 또는 제한적) |
| ring_id | 없음 — 균일 각도 간격 가정 불가 |

Livox 비반복 패턴이 독특. ring 구조가 없어 3D Multi-layer와 다른 처리 필요하나, 출력 형태(점군)는 동일하므로 `PointCloud3D`로 통합 가능. `is_dense` 플래그로 구분.

### 1.4 Safety Scanner (SIL2/PLd 인증)

| 항목 | 내용 |
|------|------|
| 대표 제품 | SICK microScan3, Keyence SZ-V |
| 출력 형태 | 2D 극좌표 배열 (2D LiDAR와 동일) + 안전 영역 상태 |
| 추가 데이터 | protective_field_violated, warning_field_violated, contamination_level |
| 스캔 레이트 | 15~40 Hz |
| 특성 | 내부 이중 채널 (redundancy), 단일 스캔 출력 |

데이터 구조는 2D LiDAR와 동일. **안전 메타데이터**가 핵심 차이 → `LaserScan2D`에 `Option<SafetyFieldStatus>` 필드로 통합.

### 1.5 Time-of-Flight Camera (Depth image)

| 항목 | 내용 |
|------|------|
| 대표 제품 | Intel RealSense D455, Basler blaze-101 |
| 출력 형태 | 2D 깊이 행렬 (W x H) + 선택적 IR/RGB |
| 카메라 파라미터 | 내부 파라미터 (fx, fy, cx, cy) 필수 |
| 프레임 레이트 | 30~90 fps |
| 유효 거리 | 0.3~10 m (근거리 특화) |
| 좌표계 | 카메라 프레임 (u, v, depth) → 3D 변환 가능 |

본질적으로 이미지. 카메라 내부 파라미터가 있어야 3D 점군 변환 가능. LiDAR와 근본적으로 다른 데이터 형태.

---

## 2. 인터페이스 설계 결정

### ROS2 참조

ROS2는 별도 메시지 타입 사용:
- `sensor_msgs/LaserScan` → 2D
- `sensor_msgs/PointCloud2` → 3D
- `sensor_msgs/Image` → 깊이

데이터 형태가 호환 불가하므로 단일 구조체 통합은 부적절.

### Probe 설계: 3종 구조체 + enum wrapper

```rust
pub enum ScanData {
    Scan2D(LaserScan2D),
    Cloud3D(PointCloud3D),
    Depth(DepthImage),
}
```

알고리즘이 `match`로 지원 여부 판단. 미지원 타입은 컴파일 타임에 처리 강제.

---

## 3. IMU 데이터 Capability 계층

### 3.1 IMU 티어

| 티어 | 데이터 | 업데이트 레이트 | 대표 제품 | AGV/AMR 용도 |
|------|--------|---------------|----------|-------------|
| 6-DOF | gyro + accel | 100~400 Hz | MPU-6050, BMI088 | 오도메트리 퓨전 (최소 요건) |
| 9-DOF | + magnetometer | 100~400 Hz (자기 50~100) | BNO055 (raw), ICM-20948 | 절대 방위각 (자기장 안전 환경) |
| AHRS | + orientation quaternion | 100~400 Hz | Xsens MTi-3, BNO055 (fusion) | 자세 추정 오프로드 |
| INS | + position + velocity | 100~200 Hz | VectorNav VN-300, Xsens MTi-G-710 | 옥외 GNSS-관성 융합 |

### 3.2 Capability bitflags 패턴

```rust
bitflags! {
    pub struct ImuCapability: u8 {
        const GYROSCOPE     = 0b0001;
        const ACCELEROMETER = 0b0010;
        const MAGNETOMETER  = 0b0100;
        const ORIENTATION   = 0b1000;
    }
}
```

- 알고리즘 초기화 시 `capabilities().contains(GYROSCOPE | ACCELEROMETER)` 1회 확인
- Option 필드 + bitflags 조합: ROS2 sentinel(-1) 방식보다 type-safe
- 캘리브레이션은 드라이버 책임 → 포트는 SI 단위 보정값만 노출

---

## 4. 센서 연결 상태 관리

### 4.1 최소 상태 모델

| 상태 | 의미 | 알고리즘 동작 |
|------|------|-------------|
| `Ok` | 정상 수신 중 | 정상 처리 |
| `Stale` | 데이터 노후 (threshold 초과) | 마지막 값 사용 + 신뢰도 감소 |
| `Error` | 센서 에러 보고 | 센서 데이터 불신뢰 |

### 4.2 MS-010 확장 경로

- TASK-034: `SensorHealth` (status + last_update_ms + error_count) → 읽기 전용
- MS-010: `Connectable` trait (connect/disconnect/reconnect) → 쓰기/라이프사이클
- `SensorHealth`는 그대로 유지, `DeviceDriver`가 갱신하는 구조

### 4.3 스레드 안전

기존 probe-runtime 패턴 활용:
- 상태 enum: `AtomicU8`
- 구조화 데이터: `watch` 채널 (port.rs 주석 참조)
- 타임스탬프: `AtomicU64`

---

## 5. 스캔 인터벌/타이밍

| 센서 카테고리 | 공칭 레이트 | 비고 |
|-------------|-----------|------|
| 2D LiDAR | 15~50 Hz | R2000은 최대 50 Hz |
| 3D Multi-layer | 10~20 Hz | 회전 속도 의존 |
| Solid-state 3D | 10~20 Hz | 프레임 기준, 비반복 패턴 |
| Safety Scanner | 15~40 Hz | 안전 인증 레이트 |
| ToF Camera | 30~90 fps | 해상도/레이트 트레이드오프 |
| IMU | 100~1000 Hz | AHRS/INS는 100~400 Hz |

`update_rate_hz()` trait 메서드로 공칭 레이트 노출. `scan_time_ms` 필드로 실제 1회 스캔 소요 시간 기록.
