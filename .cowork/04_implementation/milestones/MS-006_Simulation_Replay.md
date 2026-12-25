# MS-006: 현장 시뮬레이션 — 파일럿 대체 (Simulation & Replay)

> **#290 재정의(ADR-093)** — 현장 파일럿에서 확인하려던 것을 현장 시뮬레이션 시나리오로 확인한다. 확장이 아니라 **핵심** 마일스톤이다.
> 옛 범위(Three-Tier 엔진 · Event Log · Replay · 결정론)는 아래 「뒤」 묶음과 배경 절로 남는다.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-006 |
| 관련 Intent | INT-002 (Core Framework), INT-003 (Robot Control) |
| 관련 ADR | **ADR-093 (현장 시뮬레이션이 파일럿을 대체)** · ADR-070 (시뮬레이터 시작 = 솔루션 시작 · 단계 C) · ADR-073 (시뮬레이션과 실물은 주소만 다르다) · ADR-075 (승격 게이트) · ADR-003 · ADR-004 · ADR-006 |
| 의존 | MS-002, MS-004 |
| 상태 | **In Progress** · 핵심(#290 재정의 · ADR-093) — #438 정정: Task 여섯이 진행 중인데 Planned 로 남아 있었다 |
| Task 범위 | **핵심** TASK-210 · 211 · 212 · 213 · **뒤** TASK-052 · 053 · 054 · 055 · 129 · 142 · 163 · 164 · **끝** 130 · 139 · **취소** 056 |
| 근거 문서 | `imported_context/probe_simulation_scope_discussion.md` |

---

## 목표 (#290)

ADR-093 합격 기준 일곱을 시나리오로 통과한다. 공통 판정 = **주문 유실 0** · 알람은 원천과 해제 조건대로 · 사람 개입은 기록.

| | 기준 | 담당 |
|---|---|---|
| A | 여러 대 물동량(가상 로봇 N 대 + 피크 · 수요 변화) | TASK-210 · TASK-212 |
| B | 고장 주입 · 복구 | TASK-213 |
| C | 서버 · 네트워크 장애 | TASK-211 S2 |
| D | 장시간 운전 72 h | TASK-211 S5 (관측 도구 = MS-014) |
| E | 운영자 대본 | TASK-211 S3 |
| F | 운영 중 업데이트 · 리허설 현장(라이브 교체) | TASK-211 S6 · S8 |
| G | 상위 시스템 오동작 | TASK-212 S3 · TASK-211 S4 |

## 핵심 묶음 (#290)

| Task | 제목 | 상태 |
|---|---|---|
| TASK-210 | 주행 시뮬레이션 서버 (가상 로봇 N대 · ADR-070 단계 C) | Planned (#288) |
| TASK-211 | 현장 시뮬레이션 시나리오 실행기 + 합격 시나리오 | Planned (#290) |
| TASK-212 | 주문 시뮬레이터 — 피크 · 수요 변화 · 상위 오동작 주입 (B111 승격) | Planned (#290) |
| TASK-213 | 가상 장치 원인 주입 · 고침 (B99 승격) | Planned (#290) |

순서 = TASK-209 → TASK-210 S0 – S1(#288 Master) → 그 뒤 TASK-211 · 212 · 213 과 TASK-203 · 202 · 201 의 앞뒤를 Master 가 정한다.
TASK-213 S0(계약)은 로봇 한 대에서도 시작할 수 있다.

## 뒤 묶음

TASK-052(Tier 엔진 — Tier 1 은 TASK-210 이 든다) · TASK-053(이벤트 인덱스 — #290 범위 재기술) · TASK-054(Run Reproduction) ·
TASK-055(Benchmark — TASK-211 S7 과 함께) · TASK-129(관리 평면 — TASK-210 S2 흡수 검토) · TASK-142(VDA5050) · TASK-163 · 164(화면).

> ## (배경) 이 아래 옛 계획서는 ADR-042 이전 세계를 가리킨다 (#136 코드 실사 · #290 에 재계획 실행)
>
> **TASK-053(Event Log 3계층)의 세 계층 운명이 갈렸다.** **Redis** 는 ADR-042(#134)로 **라이브 꼬리 전용으로 축소 확정**됐고(미완이 아니라 *끝났고 작아졌다*), **File SSOT** 는 존재하지 않으며(워크스페이스 `fdatasync` 0건 — MCAP 세그먼트는 24h 회전 삭제라 SSOT 가 아니다), **TimescaleDB** 는 스키마가 0건이다(마이그레이션 28개 전량 Solution 도메인, `create_hypertable` 0회).
>
> **TASK-054 는 개명했다** — 「Replay 엔진」이 *관제 되감기 재생*(ADR-042 로 **완료**)과 *시뮬레이션 재실행*(**미구현** — `RunBundle` 은 타입뿐, gRPC 두 개는 미구현) 둘을 동시에 가리켜 오독을 부르기 때문이다. 현재 이름은 **「Run Reproduction — RunBundle 재실행」**.
>
> **TASK-056 은 실질 대부분 선재한다** — TASK-139(#104 Done)가 `diff=0` 을 상시 CI 게이트로 걸었다. 남은 것은 async 하네스(이월 **B6**)뿐이다.
>
> **재계획안 전문 = `work_status_snapshot.md` §6.5(#327 삭제 · git 이력) — MS-006 의 핵심은 ADR-093 이 다시 정했다.** 실제 재작성은 **착수 결정과 함께** 한다(착수 시점 자체가 미정이므로 지금 다시 쓰면 그때 또 바뀐다).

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
| TASK-053 | Event Log 이벤트 인덱스 | Forge | Planned | 이벤트 인덱스를 관제 DB `history` 로 옮김 · ADR-077 ⑥ |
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
