# MS-013: Sensor Simulation & Tier 3

> Three-Tier 시뮬레이션 모델의 최고 충실도 계층 — SensorSimPlugin, 레이캐스팅, Neural Sensor Model.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-013 |
| 관련 Intent | INT-008 (Algorithm Ecosystem & Fidelity Progression) |
| 관련 ADR | ADR-006 (Robot Port Architecture) |
| 의존 | MS-012 (Advanced Localization — 검증 대상 알고리즘) |
| 상태 | Planned |
| Task 범위 | TASK-117 ~ TASK-121 |
| 근거 문서 | `imported_context/probe_simulation_scope_discussion.md` |

---

## 배경 및 의도

### Three-Tier 시뮬레이션 모델

| Tier | Fidelity | 센서 필요? | 로봇 모델 | 대수 | 담당 MS |
|------|----------|----------|---------|------|---------|
| Tier 1 | Low | 없음 | 이상적 포즈 + 노이즈 | 100~300대 | **MS-006** |
| Tier 2 | Medium | Costmap 직접 주입 | 키네마틱스 + Costmap 인지 | 1~30대 | **MS-006** |
| Tier 3 | High | 레이캐스팅 LiDAR + IMU 모델 | 풀 동역학 + 센서 파이프라인 | 1~3대 | **MS-013 (본 MS)** |

MS-006이 Tier 1/2를 담당하고, MS-013이 Tier 3을 담당한다.

### 센서 시뮬레이터의 목적 한정

센서 시뮬레이터는 실환경을 완벽히 재현하는 것이 아니다:
- **목적**: 명백히 실패하는 환경을 사전에 걸러내는 것
- **비목적**: 현장 정밀도를 정확히 예측하는 것 (실로봇에서만 확인)

### 하이브리드 센서 모델

```
[물리 레이어 — 환경 의존, 센서 무관]           공유 (1개)
World Model IR (3D mesh) -> 레이캐스팅 -> 이상적 포인트 클라우드

[학습 레이어 — 센서 의존, 환경 무관]           센서별 교체
SensorSimPlugin이 이상적 스캔을 받아서 현실적으로 변환
  raydrop + intensity + noise + 스캔 패턴
```

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-117 | SensorSimPlugin trait 정의 + IdealLiDARSimPlugin | Forge | Planned | scan_pattern, apply_raydrop, apply_intensity, apply_noise |
| TASK-118 | 레이캐스팅 엔진 (World Model IR -> 이상적 포인트 클라우드) | Forge | Planned | 물리 레이어, 3D mesh -> ray intersection |
| TASK-119 | 데이터 수집 프로토콜 + 학습 파이프라인 구조 | Forge | Planned | MID-360 기준 수집 절차 |
| TASK-120 | LivoxMID360SimPlugin (학습 기반 raydrop/intensity/noise) | Forge | Planned | 첫 실센서 모델 |
| TASK-121 | MS-013 통합 테스트 (Tier 3 -> FAST-LIO2 입력 검증) | Sage | Planned | MS-012 연계 검증 |

---

## SensorSimPlugin trait 설계

```rust
trait SensorSimPlugin {
    /// 센서 고유 빔 패턴 생성 (파라메트릭 — 스펙시트 기반)
    fn scan_pattern(&self, timestamp: SimTime) -> RayDirections;

    /// 학습된 raydrop 확률 모델 적용
    fn apply_raydrop(&self, ideal_scan: &IdealScan) -> FilteredScan;

    /// 학습된 intensity 모델 적용
    fn apply_intensity(&self, scan: &FilteredScan) -> ScanWithIntensity;

    /// 학습된 거리/각도 노이즈 모델 적용
    fn apply_noise(&self, scan: &ScanWithIntensity) -> RealisticScan;
}
```

구현체: `IdealLiDARSimPlugin` (노이즈 없음, 테스트용) → `LivoxMID360SimPlugin` (실데이터 학습)

---

## Phase 배정

- **Phase 2~3**: TASK-117~118 (trait + 레이캐스팅) 선행 가능
- **Phase 3+**: TASK-119~121 (실센서 데이터 수집 후)
- MID-360 데이터 수집은 하드웨어 확보 시점에 의존

---

## 관련 문서

- `imported_context/probe_simulation_scope_discussion.md`: Three-Tier 모델, 하이브리드 센서 설계
- MS-006: Simulation & Replay (Tier 1/2)
- MS-012: Advanced Localization (검증 대상 알고리즘)
- ADR-006: Robot Port Architecture
