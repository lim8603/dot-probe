# ADR-011: LocalizationPort 계약 — PoseQuality 필수 + CovarianceProvider 선택

| 항목 | 내용 |
|------|------|
| 상태 | Accepted · Amendment 2026-10-05 (#248 — 측위 품질 → 동작 · 초기 위치 측정 · 시뮬레이션 수준) |
| 날짜 | 2026-04-09 |
| 관련 Intent | INT-003, INT-008 |
| 관련 Milestone | MS-004 (TASK-035), MS-012 |
| 선행 ADR | ADR-006 (Robot Port Architecture) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) |

---

## 컨텍스트

probe_nav_localization_reference_v3.0a (§0, §5.2)는 **Covariance-first** 원칙을 정의한다:

> "모든 LocalizationPlugin은 반드시 `Pose6DoF + Covariance6×6 + UpdateRate + CovarianceMetadata`를 출력해야 한다. 공분산이 없는 플러그인은 시스템에 연결 불가."

동시에 같은 문서 §0.3에서 스스로 경고한다:

> "LIO/ESKF 공분산은 과신(overconfident)할 수 있다. calibration/consistency validation 후 정책값으로 사용."

이 원칙을 Probe의 Port trait 수준에서 그대로 적용하면 다음 문제가 발생한다:

### 문제 1: 의미 없는 공분산 강제

| 로컬라이제이션 방식 | 공분산 의미 있는가? | 문제 |
|---|---|---|
| 반사판 삼각측량 (Phase 1) | DOP 기반 근사만 가능 | 6×6 행렬이 아닌 2D+방향 수준 |
| 엔코더 오도메트리 | 누적 드리프트로 무한 증가 | 의미 없는 값 |
| QR/마커 | 보이면 정확, 안 보이면 없음 | 공분산 개념 자체가 부적합 |
| FAST-LIO2 | EKF 내부 추정 | 과신 경향, 보정 없이 위험 |
| Voxel-SLAM | Factor Graph 기반 | 상대적으로 양호하나 marginalization 후 정보 손실 |

6×6 공분산을 강제하면 구현자가 `Covariance6x6::identity()` 같은 무의미한 값을 채우게 되고, 이를 신뢰하는 안전 시스템이 오히려 위험해진다.

### 문제 2: 실제 소비자 분석

| 소비자 | 필요한 것 | 6×6 필요? |
|--------|---|---|
| 안전 속도 제한 (nav_ref §3.4) | "위치 신뢰할 수 있는가?" | PoseQuality 이산 등급이면 충분 |
| 관제 교통 관리 | "이 로봇 위치를 믿어도 되는가?" | PoseQuality 이산 등급 |
| 센서 퓨전 (SBRH 하이브리드) | 두 소스를 가중 결합 | **필요** |
| 루프 클로저 | 알고리즘 내부 처리 | Port 계약과 무관 |

---

## 결정

**LocalizationPort trait은 PoseQuality를 필수로, CovarianceProvider는 선택적 확장으로 분리한다.**

```rust
// ── 필수: 모든 LocalizationPort 구현체 ──────────
trait LocalizationPort {
    fn pose(&self) -> Pose6DoF;
    fn quality(&self) -> PoseQuality;
}

enum PoseQuality {
    Tracking,   // 정상 추종 중
    Degraded,   // 추종 중이나 신뢰도 저하
    Lost,       // 위치 상실
}

// ── 선택: 공분산 제공 가능한 플러그인만 ───────
trait CovarianceProvider: LocalizationPort {
    fn covariance(&self) -> Covariance6x6;
    fn covariance_metadata(&self) -> CovarianceMetadata;
}
```

### nav_ref §3.4 Safety Layer 매핑

nav_ref의 공분산 기반 4단계 속도 제한을 PoseQuality로 매핑:

| nav_ref 레벨 | nav_ref 기준 (σ) | PoseQuality 매핑 | 속도 |
|---|---|---|---|
| 0 (정상) | < 0.05m | **Tracking** | 100% |
| 1 (주의) | 0.05~0.12m | **Tracking** (CovarianceProvider가 있으면 세분화 가능) | 100% (또는 70%) |
| 2 (경고) | 0.12~0.25m | **Degraded** | 40% |
| 3 (위험) | >= 0.25m | **Lost** | 0% (정지) |

CovarianceProvider를 구현하는 플러그인(FAST-LIO2, Voxel-SLAM)은 레벨 0~1 사이를 공분산으로 세분화할 수 있다. 구현하지 않는 플러그인(반사판, 오도메트리)은 PoseQuality 3단계만 사용.

### nav_ref §5.2 LocalizationPlugin과의 관계

nav_ref의 `LocalizationPlugin` trait은 **알고리즘 레벨 인터페이스**로서 INT-008/MS-012 범위에서 유효하다. Probe의 `LocalizationPort`는 **시스템 레벨 포트 계약**으로서, nav_ref의 상위 추상화이다.

```
nav_ref LocalizationPlugin (알고리즘 상세)
    ↓ 구현
Probe LocalizationPort (시스템 포트 계약) ← ADR-011 범위
    + CovarianceProvider (선택)
```

---

## 대안 검토

| 대안 | 장점 | 단점 | 판정 |
|------|------|------|------|
| nav_ref 그대로 (Covariance 필수) | 일관성 | 가짜 값 강제, 안전 시스템 신뢰 저하 | **기각** |
| PoseQuality만 (Covariance 완전 제거) | 단순 | 센서 퓨전 불가 | **기각** |
| **PoseQuality 필수 + CovarianceProvider 선택** | 안전, 유연 | 두 trait 관리 | **채택** |
| Confidence 스칼라 (0.0~1.0) | 직관적 | 기준 모호, 비교 불가 | **기각** |

---

## 결과

1. TASK-035 (반사판 로컬라이제이션) 구현 시 `LocalizationPort`만 구현. DOP 기반 PoseQuality 판정.
2. TASK-036 (SBRH 하이브리드)에서 CovarianceProvider 도입 가능.
3. MS-012 알고리즘(FAST-LIO2, Voxel-SLAM)은 두 trait 모두 구현.
4. 안전 시스템은 PoseQuality 기반 속도 제한. CovarianceProvider가 있으면 추가 세분화.
5. nav_ref v3.0a는 INT-008 범위의 알고리즘 가이드로 유효성 유지. Port trait 수준에서만 재해석.

---

> **Amendment 2026-04-10 (ADR-013)**: `LocalizationPort` trait 의 *위치* 가 ADR-013 (Port Slot Layout & Directory Convention) 에 의해 `core/probe-robot/src/port.rs` 에서 별도 크레이트 `core/probe-localization/` 으로 이동. trait 의 *내용* (`PoseQuality` 필수 + `CovarianceProvider` 선택) 과 §1~§5 의 핵심 결정은 모두 유효, 변경 없음. 외부 사용처는 `use probe_localization::{LocalizationPort, LocalizationInput, LocalizationEstimate, PoseQuality}` 로 import 한다. 첫 in-tree builtin 구현체 `probe-localization-reflector` (TASK-035) 는 `plugins/localizations/probe-localization-reflector/` 에 위치.

> **Amendment 2026-10-05 (#248 · Pulse — Master 결정)**: 측위 품질이 로봇 동작으로 이어지는 규칙.
>
> - **Degraded** = 명령 속도의 40 % 봉투 + 알람 `LOCALIZATION_DEGRADED`(Caution). 알람 등급의 감속이 곱으로 겹쳐 실효 32 %(실측 1.5 → 0.48 m/s) — Master 「그대로」(이 ADR 보다 보수적 · 등급 계수와 봉투는 다른 축이라 끼워 맞추지 않는다).
> - **Lost** = **일시정지**(ADR-079 Amendment 2 의 Danger — 래치 없음 · 작업 · 경로 유지) · 측위가 돌아오면 사람 손 없이 이어서 간다 · **Lost 인 동안 알람이 계속 떠 있다.** 위 표의 「0 %(정지)」를 이 뜻으로 읽는다.
> - **초기 위치 측정은 별도 단계**다. 위치를 찾는 동안은 「로봇 초기화」(운전 축 `Initializing`)로 분류하고, **타임아웃 전에는 오류가 아니다.** 타임아웃은 맵 로딩 시간처럼 알고리즘 · 맵에 따라 다르므로 **알고리즘 모듈이 제공**한다(`LocalizationPort` 의 기본 구현 = **3 분**) · 모델 설정 값이 우선한다. 넘으면 알람을 띄우되 초기화에 머물고, 측위가 잡히면 알람을 풀고 Idle 로 넘어간다.
> - **시뮬레이션 수준은 설정**이다 — 센서 수준까지(시뮬레이션 센서 위에서 설정한 측위 알고리즘이 돈다) / 측위 수준까지(시뮬레이션 측위가 위치를 Tracking 으로 낸다). 시뮬레이션은 그 설정대로 동작한다. 센서 수준(스캔 시뮬레이션)은 예정된 구현이다.
