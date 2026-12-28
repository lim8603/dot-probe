# 작업 명령 도메인 — 결정 로그 (pre-TASK-141)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-002 · ADR-021. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> **역할:** Log / 작업 노트. 작업 명령 도메인(VDA5050 3.0 기반 + 유즈케이스 커버)의 확정 결정을 누적한다.
> **상태:** 진행 중(디자인 이터레이션). 굵은 3건은 ADR 승격 예정(§E). TASK-141 때 `domain_model`·`ui_spec`·`ia_map`에 정식 반영.
> **원천:** #083(2026-07-08) 작업 명령 체계 논의 + 폭발반경 스캔.
> **연관:** `task_command_use_cases.md` · `task_command_blast_radius.md` · ADR-002 · ADR-020 · #081 라이브 결정.

---

## 기반 전제 (확정)

- **VDA5050 3.0**을 로봇↔관제 경계(L0)의 베이스로 채택. (2026-03-19 릴리스; factsheet·zones·path-sharing·map 배포 등.)
- 계층: **L0 VDA5050 경계 / L1 Mission / L2 조율 / L3 작업정의·워크플로우 / L4 원천·클라이언트** + 가로지름(Capability&매칭 · 운반물 인스턴스 · 에너지).
- 원칙: **경계에서 VDA5050과 싸우지 않는다 · 조율을 VDA5050에 욱여넣지 않는다 · 포괄 모델 ≠ 포괄 구현(코어+심).**

---

## A. 네이밍 (확정 — #083 AB-7 반영으로 수정)

- **A1(수정)** 새 `JobOrder` 타입을 만들지 않는다. **기존 fleet 3-tier `Order`/`Mission`/`Task`를 캐노니컬 척추로 채택.** 대화의 "작업오더(다중스텝 잡)" = 기존 **`Mission`**(operator의 구조화된 요청, TaskDag=스텝 그래프 소유), "스텝" = 기존 **`Task`**, 상위계 트리거 = 기존 **`Order`**. → 이름 신설 불필요(순수 이득).
- **A2(해소)** 우리 Order ↔ VDA5050 order 충돌 — VDA5050은 이미 `Vda5050Order`로 분리됨. 우리 상위 개념은 `Mission`/`Order`(기존 명명 유지)라 충돌 없음.
- **작업지시서 명명**: 전체 잡 = `Mission`, 지시작업 스텝 콘텐츠 = **작업지시서(Work Instruction Pack)**. 스키마 `work_instruction_packs`+`instruction_steps` 및 캐노니컬 domain_model §3.7 `WorkInstructionPack`와 이미 정합.
- **신규 애그리거트는 딱 둘:** `JobTemplate`(저장된 Mission 골격) + `MissionGroup`/composite(다중로봇 결합 계층). 나머지는 기존 확장.
- **수동 저작(H1)**: `Mission::new(spec, dag)`가 Order를 요구 안 함 → 수동 저작 = Mission 직접 생성, Order는 상위계 트리거 전용 유지(통합 demand 원장 필요 시 후속 `OrderSource::Manual`).

## B. Capability 매핑 (확정)

- **B1** 거버넌스 = **하이브리드** — CapabilityId 어휘/의미는 기준정보 관리, 로봇 보유분은 factsheet 자동 수집·정규화. (현재 능력은 코드 수기 선언 → factsheet 수집은 신규 심 AB-1/B1.)
- **B2** 매칭 granularity = **2단** — 배정=coarse Capability, 디스패치=VDA5050 action 레벨.
- **B3** **이산 Capability(술어, `⊆`) + 정량 Capacity/Attribute(`≤/≥`) 2층.** ADR-002 `entries`/`parameters`에 매핑 — `parameters`는 이미 존재하나 매칭에서 미소비(AB-2).
- **B4** legged/humanoid = **factsheet custom 확장 + `custom:<vendor>` CapabilityId**(별도 축 없음, 단일 어휘).
- **B5** → §E ADR 승격.

## C. 도메인 구조 (확정)

- **C1** L0~L4 계층 채택(위 전제).
- **C2** 군집 = **composite robot** — 협동 그룹을 상위엔 단일 논리 AGV로 캡슐화(L2). 실시간 대형제어는 구현 후속(ⓓ).
- **C3** 작업정의(템플릿) = **선택** — ad-hoc 작업오더 허용, 자주 쓰면 "템플릿 저장". 척추=스텝.
- **C4** **모델엔 그룹/의존 필드 포함(포괄), 구현 코어는 1주문=단일로봇 시퀀스.** (Task DAG 의존은 이미 존재; 다중로봇 결합만 신규.)
- **C5** 스텝 = **그래프 스키마**(분기·동기), 코어 구현은 선형부터. (기존 Task DAG가 그래프라 정합.)

## D. 충돌 해소 (확정 — 파급 큼)

- **D1** UC-F3 크로스맵 ↔ #081 "CAD당 단일 라이브" 충돌 → **#081을 "CAD당 단일 라이브 *관제 연결*"로 좁힌다.** 임무는 맵 경계를 넘을 수 있으며(플릿 전역 소유), 엘리베이터=L2 공유자원+크로스맵 임무. 라이브=뷰 셀렉터 축, 임무 소유=별개 축. (씨앗 존재: `Reservation`·`Pose.z`·`map_id` → AB-3 결선.) → §E ADR 승격.

## E. 프로세스 / 코드화 (확정 — #083 ADR 승격 완료)

- **굵은 3건 ADR 승격 완료(2026-07-08):**
  - ✅ **ADR-002 Amendment** — Capability 원천=factsheet + Capacity 층 정식화(B1/B3/B5).
  - ✅ **ADR-021** — 작업 명령 도메인 & L0~L4 레이어링(A·C 전반, VDA5050 3.0 경계, 3-tier 채택).
  - ✅ **ADR-022** — 크로스맵 임무 & 라이브 경계 분리(D1, #081 "CAD당 단일 라이브"→"관제 연결" 정정).
- **도메인 사전 반영 완료:** `domain_glossary.md`에 Payload Instance · Step Kind(고정/지시) · Job Template · Mission Group · Composite Robot · Cross-Map Mission · Factsheet · Capacity/Attribute 추가.
- TASK-141 때 캐노니컬(`domain_model`·`ui_spec`·`ia_map`) 정식 반영. 회귀 점검 = `task_command_use_cases.md`.

## F. 작업지시서 콘텐츠 모델 & "활용 조건" (확정 — #094, TASK-137 구현 착수 중 발견)

> 원천: #094(2026-07-17) 작업지시서 서버 구현 후 시안 리뷰 → Master와 도메인 논의. WI Pack 클라 구현 전 콘텐츠 모델 확정.

- **F1 콘텐츠 모델 = 책임 분할.** **리치 = 작업지시서(WI Pack)** / **구조 스텝 = 작업양식(JobTemplate)**.
  - **작업지시서(WI Pack)** = 로봇(AGI)이 읽는 **해석형 리치 가이드**. 내부는 순차 리치 스텝(자연어 지시문), **구조화 파라미터/opcode 아님**. `instruction_steps.parameters`(JSONB)에 `{body}` 컨벤션으로 담고 `step_type`은 선택적 서술 카테고리(이동/인식/조작/확인 — enum 강제 아님).
  - **작업양식(JobTemplate)** = 관제가 다루는 **임무 골격**(스텝 시퀀스/DAG + 파라미터 슬롯). 구조/파라미터는 여기 소속.
  - **Opt 2(WI Pack을 step_type+정형 params로 구조화) 기각** — 그 구조는 JobTemplate 책임과 **중복**. TASK-137 "opcode 빌더 아님"이 이 중복을 막는 규칙이었음.
- **F2 주체 비대칭.** 작업양식 = **관제**가 가져가 봄(계획 시). 작업지시서 = **로봇**이 가져가 봄(실행 시). 주체가 달라 Capability와의 관계도 다름.
- **F3 "이행 가능한가" = 활용 조건의 합성, Capability는 그 중 한 축.**
  - `이행가능 = Capability(정적 자격) ∧ 승인상태(Approved, BR-SOL-08) ∧ zone/자원 바인딩 ∧ 동적 스케줄링(가용·에너지·트래픽)`.
  - **WI Pack**(로봇·단일 실행): `robot.capabilities ⊇ pack.required_capabilities`가 직접 성립. 리치 텍스트라 능력을 파싱 도출 불가 → **선언**해야 함(Pack-레벨 required_capabilities, 시안 "필수 역량").
  - **JobTemplate**(관제·함대 오케스트레이션): 단일 로봇 capability로 **환원 불가**. 요구 능력은 스텝에서 파생·집계, 이행가능성은 스케줄링 속성. → JobTemplate에 **평면 required_capabilities 복사 금지**(설계 시 못박을 노트).
- **F4 층 분리 — 활용 조건 로직 = 관제(MS-006) 소유.** 작업지시서/작업양식은 "조건에 쓰일 재료를 선언"할 뿐, 조건을 **판정·활성화**하는 건 관제. → **WI Pack 슬라이스(TASK-137)는 리치 가이드 콘텐츠 + 승인 워크플로우로 얇게 마감**. required_capabilities 선언·capability 매칭·활성화 조건 일체는 **관제/작업양식 설계로 이월**(어휘 공유·정량 Capacity·Mission 집계와 한 번에 정합).
- **F5 구현 함의.** 서버(#094 완료분)는 그대로 유효(rich 담기 가능). **W1 `InstructionStepEditor` 시안 = 리치 텍스트 본문 에디터로 재작업 필요**(타입별 정형 폼 → 순번+본문+선택 카테고리, 첨부=스코프 A 블롭 이월). W2 승인 헤더·master-detail 읽기뷰·서버는 유효.

---

## 열린 잔여(모델 작성 중 해소)

- ~~**AB-7** JobOrder ↔ fleet 기존 `Order` 정합~~ → **해소(#083):** 기존 `Order`/`Mission`/`Task` 채택, 신규는 `JobTemplate`+`MissionGroup`만. (A절 참조.)
- 스텝 파라미터 스키마(동사별 필수 바인딩), 슬롯↔운반물↔목적지 혼적 무결성(UC-I3) 상세.
- 실시간 KPI·트래픽·충전소 등 관제 UX 잔여(§design_decisions_solution_client).
