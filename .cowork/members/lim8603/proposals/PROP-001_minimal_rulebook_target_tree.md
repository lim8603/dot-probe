# Change Proposal

> 공유 영역 변경 제안 — TASK-128 (Architecture Refactoring) 진행 방식 + 새 ADR 골격 제안

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-001` |
| 제안자 | AI (Opus 4.8, 아키텍처 자문 역) — Master 검토용 |
| 대상 파일 | `04_implementation/tasks/TASK-128.md` (진행 방식), 신규 ADR "Probe Variant Hexagonal Architecture", `03_design_artifacts/adrs/ADR-001/004/006/013` (후속 hard reset) |
| 상태 | Approved |
| 제안일 | 2026-06-15 |
| 처리일 | 2026-06-15 |
| 처리자 | lim8603 (Master) |
| 사유 | D1~D6 권고대로 전량 승인. ADR-016 (Probe Variant Hexagonal Architecture, Proposed) 으로 박음. |

---

## 제안 내용

### 배경 — 진단 요약 (세션 #061)

TASK-128은 "룰북 항목을 하나씩 연역적으로 결정"하는 long-running 구조다. 그러나 직전까지의 churn(amendment 번복, deferred stale, "박스 몇 개냐" 드리프트)은 **틀린 결정이 아니라 잘못된 순서·잘못된 층을 얼린 결과**다. 구체적으로:

1. **Middle-out 시공** — `core/`(계약)는 23 크레이트로 빽빽하나, `servers/`(5~7 hexagon, 구조의 주인공)는 **비어 있고**, `plugins/` 슬롯 대부분이 빈 `README.md`다. 구조를 팽팽하게 당겨주는 **돌아가는 end-to-end 슬라이스가 없어** "이게 맞는 모양인가"가 반복 재점화된다.
2. **층의 안정성 역전** — 최상위 구조(한 번 정하고 붙들어야 할 것)는 액체로 재논쟁되고, 개별 Port 결정(유연해야 할 것)은 ADR+amendment로 콘크리트화. probe-device 분리(4/18)→유지(4/25) 7일 번복 두 박스 잔존이 그 흉터.
3. **"박스 개수" 드리프트** — #060의 "5 hexagon"조차 개념설계서 §6.1의 **7 컴포넌트**(Solution 관리 서버 + Client 누락)의 단순화 과잉. 정답의 상당 부분은 이미 개념설계서 §7 트리에 존재.
4. **4단 동치의 과명세** — `1 Port = 1 슬롯 = 1 core 크레이트 = 1 구현체 폴더`가 첫 적용(probe-device 12 port)에서 즉시 예외를 요구. YAGNI와 충돌하며 크레이트 난립을 부른다.

### 제안의 핵심 명제

> **완벽한 룰북을 종이 위에서 연역하지 말고, (a) 최소 룰북 + (b) 아키텍처를 가르치는 목표 트리를 정한 뒤, (c) 얇은 수직 슬라이스 하나를 그 트리 위에서 컴파일·구동시켜 룰북을 검증한다.** 최상위는 정하고 붙들고(R0), 하위(ports/plugins)는 액체로 둔다.

---

## 구체적 변경 사항

### Part A — 최소 룰북 (4 + 1 메타)

| 규칙 | 내용 | 해소하는 문제 |
|------|------|--------------|
| **R0 (메타)** | 최상위 구조는 한 번 정하고 붙든다. 결정 변경 시 amendment 누적이 아니라 **hard reset**(원래 그랬던 것처럼 재작성). | 층 역전 / amendment trail (이미 decision_authority_matrix Rule 1 등록 — 재확인) |
| **R1** | **트리 최상위 = 시스템(hexagon)**. `servers/`가 주인공. 5~7 시스템의 **비대칭(도메인 / 외부시뮬 / 운영)을 트리에 그대로 노출**. 대칭 강요 금지. | middle-out, 박스 드리프트, 비대칭 |
| **R2** | **계약·구현·커널 3분리.** `ports/`(Port trait 계약)와 `plugins/`(구현)와 `core/`(공유 커널)를 물리적으로 분리. 현 `core/` 잡탕(도메인+계약+런타임+infra+test 혼재) 해소. | core/ 가독성 |
| **R3** | **plugins는 "종류"로 1차 분류**: `strategies/`(정책 교체 — localization/navigation/perception), `adapters/`(외부 기술 어댑트 — vda5050/grpc/mqtt), `devices/`(하드웨어 — bms/scanner/...). | #060 Strategy↔Adapter 패턴 혼재 |
| **R4** | **크레이트는 필요할 때만 승격(YAGNI).** 기본은 `1 Port = 1 모듈`. 별도 크레이트는 실제 이유(무거운 의존성 격리 / 독립 버전 / 외부 퍼블리시)가 생길 때만. → 4단 동치 약화. **probe-device는 예외가 아니라 기본값이 됨.** | 4단 동치 과명세, 크레이트 난립 |

### Part B — 목표 디렉토리 트리 (권고안, 결정은 Part D)

```
probe/
├─ servers/                 ← R1: 주인공. 비대칭 노출
│   ├─ robot/               도메인 hexagon (주행)
│   ├─ simulation/          도메인 hexagon (robot 코드 공유)
│   ├─ fleet/               도메인 hexagon (관제)
│   ├─ solution/            관리 hexagon (기준정보/OTA/사용자) ← #060이 누락했던 것
│   ├─ agent/               운영 hexagon (장치 SW 관리)
│   └─ order-sim/           외부시뮬 hexagon (MES/MCS 대역)
├─ ports/                   ← R2: 계약(Port trait)만. core에서 분리
│   ├─ probe-localization/  probe-navigation/  probe-perception/
│   ├─ probe-device/        (12 slot = 12 모듈, R4: 단일 크레이트 기본값)
│   └─ probe-fleet-interface/  probe-host-interface/  ...
├─ core/                    ← R2: 공유 커널만
│   └─ probe-world/  probe-event/  probe-clock/  probe-math/  probe-filter/
├─ plugins/                 ← R3: 종류로 1차 분류
│   ├─ strategies/          localizations/  navigations/  perceptions/  kinematics/
│   ├─ adapters/            vda5050/  (interfaces)  ...
│   └─ devices/             bms/  scanners/  imus/  ...
├─ client/                  솔루션 통합 클라이언트 (TS + React + WASM)
├─ proto/   docs/   (worlds/  tools/  — 개념설계서 §7, 후속)
```

> 현 `probe-robot`/`probe-runtime`(도메인 모델+제어 골격)의 위치는 R1/R2 적용 시 `servers/robot/` 또는 `core/` 중 어디인지가 Part D-D2 결정에 달림.

### Part C — 검증: 얇은 수직 슬라이스 (룰북을 컴파일러로 증명)

룰북 항목을 더 결정하기 **전에**, robot hexagon 하나를 목표 트리 위에 세운다:

- `servers/robot/` 신규 — 최소 `main` + 1 Port 소비 (예: `LocalizationPort` 또는 1 device port)
- 그 Port의 기존 구현 1종을 `ports/` + `plugins/strategies|devices/` 위치에서 물려 **컴파일 + 1 tick 구동**
- 목적: `core → ports → plugins → servers` 배선이 목표 레이아웃에서 실제로 성립함을 증명. 성립하면 R1~R4가 가설에서 사실로 승격.
- 범위: **신규 구조 검증용 최소 슬라이스만**. 전면 mv/rename(E1~E5)은 슬라이스가 룰북을 확정한 *후*.

### Part D — Master 결정 필요 항목 (이 제안의 핵심 — 답해주실 부분)

| ID | 결정 항목 | AI 권고 | 비고 |
|----|----------|---------|------|
| **D1** | hexagon 개수: 5 / 6(solution 포함) / 7(client 포함) | **6 (servers/에 solution 포함) + client 별도** | 개념설계서 §6.1 근거 |
| **D2** | `ports/`를 `core/`에서 물리 분리 vs `core/ports/` 서브 | **물리 분리 (R2)** | `probe-robot` 위치도 동반 결정 |
| **D3** | plugins 종류 분류(strategies/adapters/devices) 채택 | **채택 (R3)** | ADR-013 C-2 책임축의 상위 분류 |
| **D4** | 4단 동치 약화(R4) 채택 | **채택** | ADR-013 핵심 룰 변경 → Master 승인 필수 |
| **D5** | 검증을 "얇은 슬라이스 먼저"로 진행 | **권고** | TASK-128 진행 방식 자체의 전환 |
| **D6** | 첫 슬라이스 대상 hexagon | **robot** | 가장 성숙(probe-robot/runtime 존재) |

### Part E — 이 제안이 승인되면 (진행 순서)

1. 승인된 D1~D6을 반영해 **신규 ADR "Probe Variant Hexagonal Architecture" 초안** 작성 (룰북 R0~R4 + 트리 + 비대칭 모델 명문화)
2. **얇은 슬라이스(Part C) 구현** → 룰북 컴파일 검증
3. 슬라이스 결과로 룰북 확정 → **ADR-001/004/006/013 hard reset** + 코드 정합화 방식(E1~E5) 선택
4. 보류 milestone(MS-005/010 Phase2~3/011) 룰북 영향 재평가

---

## 처리 결과

- **2026-06-15 (#061) Approved** — Master "권고대로 다 승인". D1~D6 전량 권고안 채택.
- 후속: `ADR-016_Probe_Variant_Hexagonal_Architecture.md` 신설 (상태 Proposed — 얇은 슬라이스 검증 후 Accepted).
- 다음 액션: robot hexagon 얇은 수직 슬라이스 구현 (Part C) → 룰북 컴파일 검증 → ADR-016 Accepted + ADR-001/004/006/013 hard reset.
