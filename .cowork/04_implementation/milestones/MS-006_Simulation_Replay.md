# MS-006: Simulation & Replay (Three-Tier)

> Three-Tier 시뮬레이션 엔진 (Tier 1/2), Event Log 3계층 파이프라인, Replay 엔진, 결정론 검증.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-006 |
| 관련 Intent | INT-002 (Core Framework), INT-003 (Robot Control) |
| 관련 ADR | ADR-003 (EventLog Pipeline), ADR-004 (Hexagonal), ADR-006 (Robot Port Architecture) |
| 의존 | MS-002, MS-004 |
| 상태 | **Planned — ⚠ 착수 전 재계획 필요 (#136)** |
| Task 범위 | TASK-052~056 + 129~130 + 139 + 142 (130·139 는 Done) |
| 근거 문서 | `imported_context/probe_simulation_scope_discussion.md` |

---

> ## ⚠ 이 계획서는 ADR-042 이전 세계를 가리킨다 (#136 코드 실사)
>
> **TASK-053(Event Log 3계층)의 세 계층 운명이 갈렸다.** **Redis** 는 ADR-042(#134)로 **라이브 꼬리 전용으로 축소 확정**됐고(미완이 아니라 *끝났고 작아졌다*), **File SSOT** 는 존재하지 않으며(워크스페이스 `fdatasync` 0건 — MCAP 세그먼트는 24h 회전 삭제라 SSOT 가 아니다), **TimescaleDB** 는 스키마가 0건이다(마이그레이션 28개 전량 Solution 도메인, `create_hypertable` 0회).
>
> **TASK-054 는 개명했다** — 「Replay 엔진」이 *관제 되감기 재생*(ADR-042 로 **완료**)과 *시뮬레이션 재실행*(**미구현** — `RunBundle` 은 타입뿐, gRPC 두 개는 미구현) 둘을 동시에 가리켜 오독을 부르기 때문이다. 현재 이름은 **「Run Reproduction — RunBundle 재실행」**.
>
> **TASK-056 은 실질 대부분 선재한다** — TASK-139(#104 Done)가 `diff=0` 을 상시 CI 게이트로 걸었다. 남은 것은 async 하네스(이월 **B6**)뿐이다.
>
> **재계획안 전문 = [work_status_snapshot.md](../../06_evolution/work_status_snapshot.md) §6.5.** 실제 재작성은 **착수 결정과 함께** 한다(착수 시점 자체가 미정이므로 지금 다시 쓰면 그때 또 바뀐다).

---

## 배경 및 의도

Probe의 핵심 가치 중 하나는 "Simulation-First". 실제 로봇 배치 전에 시뮬레이션으로 검증하고, 운영 중에는 Event Log를 Replay하여 문제를 재현한다. 동일 seed → 동일 결과(결정론)가 보장되어야 한다.

### Three-Tier 시뮬레이션 모델

| Tier | Fidelity | 센서 | 로봇 모델 | 대수 | 담당 |
|------|----------|------|---------|------|------|
| **Tier 1 (Low)** | 관제 레벨 | 없음 | 이상적 포즈 + 가우시안 노이즈 + 키네마틱스 | 100~300대 | **MS-006** |
| **Tier 2 (Medium)** | 주행 알고리즘 레벨 | Costmap 직접 주입 | 키네마틱스 + Costmap 인지 | 1~30대 | **MS-006** |
| **Tier 3 (High)** | 로컬라이제이션 검증 | 레이캐스팅 LiDAR + IMU 모델 | 풀 동역학 + 센서 파이프라인 | 1~3대 | **MS-013** (INT-008) |

**MS-006은 Tier 1/2를 구현한다.** Tier 3은 trait boundary(SimulationFidelity slot)만 정의하고, 구현은 MS-013에서 담당.

**혼합 구성 가능**: 같은 솔루션 안에서 로봇마다 Fidelity를 다르게 설정. 예: "99대는 Low, 검증 대상 1대만 High".

### 장치 시뮬레이션 원칙

> "물리가 아니라 행동(Behavior)을 시뮬레이션한다"

- 배터리 SOC → 선형 감소 모델 (시뮬레이션 필요)
- 포크/그리퍼 → 상태 머신 (시뮬레이션 필요)
- 센서 내부 물리 → 생략 (Tier 1/2 불필요)
- 범퍼/접촉 → 생략 (충돌 자체가 실패 조건)

ADR-006에서 추가된 범위:
- 가상 디바이스 구현 (`probe-device-virtual`) — MS-010 TASK-087 연계
- 시뮬레이션에서도 동일한 Device/Attachment Port Trait 사용

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-052 | Three-Tier 시뮬레이션 엔진 | Forge | Planned | SimulationFidelity enum, 로봇별 Fidelity 혼합, Tier 1 포즈+노이즈, Tier 2 Costmap 주입, Tier 3 slot 정의 |
| TASK-053 | Event Log 3계층 파이프라인 | Forge | Planned | File → Redis → TimescaleDB, ADR-003 |
| TASK-054 | Replay 엔진 | Forge | Planned | RunBundle 로드, SimClock 재생 |
| TASK-055 | Benchmark 비교 | Forge | Planned | Plugin 조합별 KPI 측정 |
| TASK-056 | Determinism 검증 테스트 | Sage | Planned | 동일 seed → 동일 결과 |

### TASK-052 상세: SimulationFidelity

```rust
enum SimulationFidelity {
    Low,    // Tier 1: 이상적 포즈 + 가우시안 노이즈
    Medium, // Tier 2: 키네마틱스 + Costmap 직접 주입
    High,   // Tier 3: 센서 시뮬레이터 (MS-013)
}
```

로봇별 설정:
```toml
[[simulation.robots]]
id = "robot_001"
fidelity = "Low"

[[simulation.robots]]
id = "robot_002"
fidelity = "High"  # 이 로봇만 센서 시뮬레이션
```
