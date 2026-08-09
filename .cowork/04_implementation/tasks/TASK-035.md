# TASK-035: 반사판 기반 로컬라이제이션 (삼각형 매칭, Motion Compensation)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-035 |
| 관련 Milestone | MS-004 (Phase 4) |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-09 |
| 세션 | #020 |
| 의존 | TASK-034, TASK-024 |
| 관련 ADR | ADR-011 (LocalizationPort Contract) |

---

## 의도

AGV 환경에서 가장 안정적인 로컬라이제이션 방식인 반사판 삼각측량을 Probe에 구현한다. MS-004의 LocalizationPort 첫 번째 구현체.

## 핵심 스코프

### 1. 삼각형 매칭 알고리즘 (~2,000줄 핵심)
- 2D LiDAR 스캔에서 반사판 후보 추출 (intensity 기반)
- 삼각형 매칭: 감지된 3개 반사판 조합 → 등록된 반사판 맵의 삼각형과 매칭
- 삼각측량: 매칭된 반사판 좌표로 로봇 위치 계산
- DOP(Dilution of Precision) 계산

### 2. Motion Compensation
- 스캔 수신 ~ 포즈 계산 사이의 로봇 이동 보정
- IMU/엔코더 데이터로 스캔 시점 → 현재 시점 보상

### 3. PoseQuality 판정 로직 (ADR-011 요구)
- 가시 반사판 >= 3개 + DOP < 임계값 → `Tracking`
- 가시 반사판 >= 3개 + DOP >= 임계값, 또는 가시 반사판 < 3개 → `Degraded`
- 매칭 실패 또는 가시 반사판 0개 → `Lost`

### 4. 반사판 좌표 소스 (World Pack 연동)
- 반사판 좌표를 probe-world의 `Anchor` (또는 `Equipment`)에서 로드
- World Pack → 반사판 맵 변환 파이프라인
- nav_ref §6.2: 반사판은 `is_shared_frame: true` — 같은 반사판 좌표를 쓰는 모든 로봇이 동일 좌표계 공유

## 스코프 밖 (다른 Task)

| 항목 | 담당 Task |
|------|----------|
| SBRH 하이브리드 (반사판+SLAM 퓨전) | TASK-036 |
| TransformTree (map→odom→base_link) | TASK-038 |
| CoordinateSystem Registry + PRP 캘리브레이션 | MS-012 범위 또는 운영 도구 |
| SafetySpeedLimit ↔ PoseQuality 연동 | TASK-027 확장 (통합 시점) |

## 산출물

### 알고리즘 크레이트 분리 (ADR-006 실행)
- `algorithms/probe-navigation/` — 기존 5개 알고리즘 이동 (astar, smoother, mppi, node_link, traversal)
- `algorithms/probe-localization/` — 반사판 로컬라이제이션 신규 크레이트

### probe-localization 모듈
- `reflector_types.rs` — 타입 + ReflectorConfig (임계값 15+ 종을 매직 넘버 없이 구조체화)
- `pose_solver.rs` — SVD rigid-body registration + HDOP + PoseQuality (기하 케이스 열거 없이 닫힌 해 45줄)
- `reflector_detector.rs` — LaserScan2D → 반사판 검출 파이프라인
- `reflector_matcher.rs` — 삼각형 매칭 (vote 기반) + position-based 매칭
- `reflector.rs` — `ReflectorLocalization` (`LocalizationPort` 구현체)

### probe-robot 변경
- `port.rs` — `PoseQuality` enum 추가 (ADR-011)
- `lib.rs` — 알고리즘 모듈 제거, trait + types만 유지

### 테스트: 575 → 622 (+47 신규)

## 참고 문서

- ADR-011: LocalizationPort 계약 (PoseQuality 필수)
- nav_ref v3.0a §1.2: 반사판 삼각측량 운영 가능성
- nav_ref v3.0a §6.2: CoordinateSystem Registry (is_shared_frame)
- probe_concept_design §11: Robot Abstraction
