# Intent Registry

> 프로젝트 Intent 인덱스 — 어떤 Intent가 활성인지, 우선순위와 상태가 무엇인지 관리한다

---

## 목적

- 세션 시작 시 우선 로드한다
- 활성 Intent와 우선순위를 빠르게 확인한다
- 상세 내용은 `intents/INT-*.md`에서 관리한다

---

## 기록 규칙

- registry는 **실제 활성/이력 데이터 인덱스**이며, `INT-000` 같은 더미 ID를 기록하지 않는다.
- 항목이 없을 때는 표에 예시 행을 넣지 않고 `현재 등록 Intent 없음`만 남긴다.
- `문서 경로`는 상세 문서가 있을 때만 채우며, 상세 문서를 만들지 않은 경량 운영에서는 비워둘 수 있다.
- `관련 Milestone`에는 실제 연결된 `MS-*`만 적고, 연결이 없으면 `없음`으로 적는다.

---

## Intent 목록

| Intent ID | 제목 | 상태 | 우선순위 | 현재 초점 Phase | 관련 Milestone | 문서 경로 | 비고 |
|-----------|------|------|----------|-----------------|----------------|----------|------|
| INT-001 | Solution Management (기준정보, 솔루션 라이프사이클, OTA 관리) | Approved | Must | Build | MS-003, MS-011 | `intents/INT-001.md` | 모든 서버의 기준 데이터 원천 |
| INT-002 | Probe Core Framework (World Model IR, Event Log, Clock, Determinism) | Approved | Must | Build | MS-001, MS-006 | `intents/INT-002.md` | INT-001 의존 |
| INT-003 | Robot Control & Simulation (Adapter Trait, Capability, Sim/Real) | Approved | Must | Build | MS-002, MS-004, MS-006, MS-009, MS-010 | `intents/INT-003.md` | INT-001, INT-002 의존 |
| INT-004 | Fleet Management (Orchestrator, Traffic, Task Allocation) | Approved | Must | Build | MS-004, MS-005 | `intents/INT-004.md` | INT-002, INT-003 의존 |
| INT-005 | Solution Client (WebAssembly + Web) | Approved | Should | Build | MS-007 | `intents/INT-005.md` | INT-001~004 의존 |
| INT-006 | SW Agent & OTA Deployment (안전 기반 업데이트 실행) | Approved | Should | Build | MS-008 | `intents/INT-006.md` | INT-001 의존 |
| INT-007 | Host Simulation (상위 시스템 시뮬레이터) | Approved | **Must (#290 · Could → Must)** | Build | MS-008, MS-006 | `intents/INT-007.md` | INT-004 의존 · **#290 ADR-093** — 현장 시뮬레이션의 주문 원천 · 합격 기준 A(물동량) · G(상위 오동작)의 주체(Master 「하는 김에 이것도 올리자」) |
| INT-008 | Algorithm Ecosystem & Fidelity Progression (고급 로컬라이제이션, 센서 시뮬레이션, 알고리즘 SDK) | Approved | Could | Build | MS-012, MS-013 | `intents/INT-008.md` | INT-003 의존, Probe 고도화 |
| INT-009 | LLM 활용 (경로 · 배치 생성, 운영 보조, 소스 자기개선과 자동 업데이트, dot-nexus 연동) | Draft | Could | Define | 없음 | `intents/INT-009.md` | #681 Master 「LLM관련 모든 일들 … 모두 새 INT」 · 이월 B126 · B176 을 받음 · 0.1.0 공개 뒤에 나눔 |

- `상태`: `Draft` / `Approved` / `Superseded` / `Split` / `Closed`
- `우선순위`: `Must` / `Should` / `Could`
- `현재 초점 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`

---

## 활성 Intent 요약

- 현재 활성 Intent: **INT-001 ~ INT-008 Approved** (Build Phase) · INT-009 Draft(#681)
- 다음 승인 대상: INT-009 본문
- Human 확인 필요 사항: INT-009 본문의 확인(급하지 않음 · 공개 뒤에 나눔)

> **#136 정정** — 이 요약이 *"INT-001, INT-002 (Draft) / 승인 대기"* 로 오래 멈춰 있었다(표는 8건 전부 Approved, `project_state.md` 도 동일). 아울러 위 표의 **「관련 Milestone」 열이 실제와 어긋나 있던 것**을 `milestone_registry.md` 기준으로 정정했다 — INT-005 는 MS-006 이 아니라 **MS-007**(Solution Client), INT-006·INT-007 은 MS-007 이 아니라 **MS-008**(Agent·OTA·Host Sim)이다. 세 항목이 한 칸씩 밀려 있었다.

---

## 운영 규칙

- 새 Intent가 필요하면 `intents/INT-*.md`를 생성하고 이 문서에 등록한다.
- 활성 상태 변경 시 `project_state.md`와 함께 갱신한다.
- 종료된 Intent도 삭제하지 않고 상태만 갱신한다.
