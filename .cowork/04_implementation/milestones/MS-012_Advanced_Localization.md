# MS-012: Advanced Localization Algorithms

> 3D LiDAR-IMU 기반 고급 로컬라이제이션 알고리즘 — FAST-LIO2, Voxel-SLAM, Relocalization 서비스.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-012 |
| 관련 Intent | INT-008 (Algorithm Ecosystem & Fidelity Progression) |
| 관련 ADR | ADR-006 (Robot Port Architecture), ADR-009 (3-Tier Navigation) |
| 의존 | MS-004 (LocalizationPort trait, 센서 인터페이스) |
| 상태 | Planned |
| Task 범위 | TASK-042, TASK-043 (MS-004 이관) + TASK-113 ~ TASK-116 |
| 근거 문서 | `imported_context/probe_nav_localization_reference_v3.md` |

---

## 배경 및 의도

### 해결하려는 문제

MS-004 TASK-035/036에서 반사판 기반 로컬라이제이션을 구현하지만, 이는 인프라(반사판 설치) 의존성이 있다. 인프라 프리 환경에서는 3D LiDAR-IMU 기반 로컬라이제이션이 필요하다.

### MS-004에서의 이관 이유

TASK-042(2D LIO), TASK-043(3D LIO)은 알고리즘 구현체이지, 로봇 제어 프레임워크가 아니다. MS-004 "Robot Control Enrichment"의 본래 목적(제어 아키텍처 강화)과 분리하여, INT-008 산하에서 관리한다.

### LocalizationPort 설계 원칙

- **필수**: `Pose6DoF + PoseQuality` (Tracking / Degraded / Lost)
- **선택**: `CovarianceProvider` trait (센서 퓨전 참여 플러그인만)
- nav_ref v3.0a의 Covariance-first 원칙은 알고리즘 내부에서 유효하되, Port trait 수준에서 6x6 공분산을 강제하지 않음

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-042 | 2D LIO (라인 피처 + IMU 사전적분 + 비선형 최적화) | Forge | Planned | Ceres 대체 전략, 최고 난이도 |
| TASK-043 | 3D LIO (2D LIO + 3D 포인트 클라우드 확장) | Forge | Planned | TASK-042 확장 |
| TASK-113 | FAST-LIO2 Plugin 통합 | Forge | Planned | ikd-tree, 실시간 포인트 맵, LocalizationPort 구현 |
| TASK-114 | Voxel-SLAM Plugin 평가 | Forge | Planned | 완전 SLAM — 루프클로저 + relocalization 내장 |
| TASK-115 | Relocalization 서비스 (맵 전환 + 퇴화 환경 복구) | Forge | Planned | Probe 운영 레이어 |
| TASK-116 | MS-012 통합 테스트 | Sage | Planned | 전체 알고리즘 + LocalizationPort 통합 검증 |

---

## 알고리즘 비교 (nav_ref v3.0a 기반)

| 알고리즘 | 센서 | 정밀도 (현장 예상) | 루프클로저 | Relocalization | 비고 |
|----------|------|-----------------|----------|---------------|------|
| FAST-LIO2 | 3D LiDAR+IMU | +-50~150mm | Probe 구축 필요 | Probe 구축 필요 | Odometry |
| Voxel-SLAM | 3D LiDAR+IMU | +-30~80mm | 내장 (Coarse-to-fine BA) | 내장 | Complete SLAM |
| LIO-SAM | 3D LiDAR+IMU | +-40~100mm | Factor Graph | Probe 구축 필요 | Smoothing & Mapping |

---

---

## nav_ref §1.5 Lifelong Map Management — 미래 범위

nav_ref v3.0a §1.5에서 정의한 7개 운영 레이어 중, TASK-115(Relocalization)만 현재 Task로 포착됨. 나머지 6개는 MS-012 또는 후속 MS에서 필요 시 Task화:

| 구성요소 | 역할 | 현재 상태 |
|---------|------|----------|
| **Relocalization Service** | 맵 전환 + 퇴화 환경 복구 | **TASK-115** |
| Map Lifecycle Manager | 맵 버전 관리, 롤백, validation | 미계획 — 실운영 시점 |
| Structural Map Extractor | LIO 원시 맵 → 구조물만 추출 | 미계획 — FAST-LIO2 도입 시 |
| Semi-static Object Tracker | 반정적 객체 승격/강등 판정 | 미계획 — 동적 환경 대응 시 |
| Stale Map Detector | 구역별 매칭 오류율 모니터링 | 미계획 — 장기 운영 시 |
| Map Patch Generator | 야간 유휴 로봇 재스캔 → 변경 구역 패치 | 미계획 — 자동 운영 시 |
| Map Consistency Validator | 누적 패치 정합성 검증 | 미계획 — 패치 기능 이후 |

이들은 알고리즘 구현체가 아닌 **Probe 운영 레이어**이므로, MS-012 범위 확장 또는 별도 MS로 분리 가능. 실로봇 프로토타입 시점에 재평가.

---

## 착수 시 논의 필요 사항

- **ParticleFilter 구현 여부**: TASK-039 (MS-004) 에서 스무딩 필터만 구현하고 ParticleFilter 는 제외함. MS-012 진입 시 LIO 알고리즘에 ParticleFilter 가 실제로 필요한지, EKF/UKF/Factor Graph 등 대안과 비교하여 결정 필요. 필요 시 새 크레이트로 둔다(스무딩 필터 크레이트 `probe-filter` 는 쓰는 곳이 없어 #563 다이어트에서 걷었다).

---

## 착수 조건

1. MS-004 TASK-035 (반사판 로컬라이제이션) 완료 → LocalizationPort trait 확정
2. MS-004 TASK-034 (센서 인터페이스) 완료 (Done)
3. MS-013 TASK-117 (SensorSimPlugin) 착수 시 병렬 진행 가능

---

## 관련 문서

- `imported_context/probe_nav_localization_reference_v3.md`: 알고리즘 리서치 v3.0a
- ADR-006: Robot Port Architecture
- MS-004: Robot Control Enrichment (선행 — LocalizationPort)
- MS-013: Sensor Simulation & Tier 3 (연계 — 알고리즘 검증용 센서 데이터)
