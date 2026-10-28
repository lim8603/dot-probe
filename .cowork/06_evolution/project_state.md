# 프로젝트 상태 (Project State)

> 공유 상태 인덱스 — 다음 세션의 AI가 가장 먼저 읽는 프로젝트 현재 상태 요약

---

## 현재 상태 요약

### 핵심 필드

| 항목 | 내용 |
|------|------|
| 프로젝트 | Probe |
| 프로젝트 유형 | Greenfield(신규) |
| 팀 구성 | 확정팀 |
| 팀 규모 | 소규모(1인 + AI 4역할 — #243 Pulse 신설) |
| 협업 모드 | Active(Task 할당 완료) |
| 협업 실행 모드 | **solo** (Master 1인이 Forge/Lux/Sage/Pulse 좌석 겸임 — 좌석 정의 유지, 역할별 부기 생략. F-06) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-007 Solution Client(In Progress) · MS-005 Fleet · MS-008 오더·SW 축 · MS-015 교통 정책(#367 신설)** — 병행. 현황 · 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) |
| 활성 Task | **#367 = MS-015 교통 정책(ADR-103 Accepted)** — T1a 경로 창 갱신: 계약 `768a7327` · 관제 `028bc302` · Pulse ⑳ merge `b4fa51e5` → ⑱-5 = 23 분 전체 정체 없음 · 완료 98(⑱-4 = 2) · **결함 = 대기 로봇이 같은 노드로 release 되어 겹쳐 섬(T1a 퇴행)** · 남은 고리 1 = 맞댄 교차로 → 다음 = T1b-1 |
| 상태 | **Yellow — #367(2026-10-28)**: T1a 게이트 = fmt · clippy 둘 · 관제 996 / 0(DB) · 워크스페이스 나머지 3,230 / 0(merge 뒤) · ⑱-5 실주행 = 5 Hz · sim 1.000 · 로봇 RT 초과 0 · 메모리 +0.36 MB/분 · **Yellow 사유 = 계약 4 로봇이 같은 노드에 겹쳐 서는 퇴행(가상 로봇만 계약 4 · 현장 영향 없음 · T1b-1 이 고침)** · `core.wait_nodes` 150 – 180 ms 튐(루프 주기 초과 4) · 미확인 = e2e 문 시나리오 · WSL 리눅스 게이트(#360 – #367) · 푸시 = 마감(`[skip ci]`) |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-10-28 (#367 마감 · [세션로그](../members/lim8603/workspace/session_logs/session_2026-10-28_001.md)) — 지난 세션 = [state_archive.md §세션 색인](state_archive.md#세션-색인) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-10-28_001.md (#367) · session_2026-10-28_002.md (Pulse #368) · session_2026-10-27_001.md (#365) · session_2026-10-27_002.md (Pulse #366) · session_2026-10-26_003.md (#362) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `협업 실행 모드`: `solo`(좌석 정의 유지 + 역할별 부기 생략) / `team`(역할별 부기 전부 운영) — 상세는 `decision_authority_matrix.md` §협업 실행 모드 (F-06)
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

#### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — #367(2026-10-28): 교통 정책을 ADR-103 · MS-015 로 정하고 T1a 경로 창 갱신(관제 + 로봇)을 넣었다 — 50 대 주행이 23 분 동안 서지 않고 완료 98(전날 2)이지만, 구역 밖 노드가 자원이 아니라 대기 로봇이 같은 노드에 겹쳐 서는 퇴행이 나왔다 → 다음 = T1b-1 노드 · 링크 배타 + 맞댄 교차로 함께 잡기.**


### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **#367** — 브리핑 → 시드 재승격(구역 35) → ⑱-4 → TASK-134 정책 논의(Q1 · Q1b 창 · Q1c 교차로 · 주행 그림자 · Q2 · Q3 전역 + 지역 · 회피 능력 · Q4) → ADR-103 Accepted · MS-015 · T3c → T1a 계약(Pulse 의견 여섯 · RELEASE = 인터럽트) `768a7327` → 관제 창(포크) `028bc302` → Pulse ⑳ merge → ⑱-5(정체 없음 · 완료 98 · 같은 노드 겹침 퇴행) → Master 「Pulse 도 같이 마감 · 새 세션」. 상세 = session_2026-10-28_001.md.
- **#365** — 브리핑 → Master 「진행」 → Pulse ⑱ merge `f1963b08` · ⑱-2 지시(겹친 빌드 30 s) → 관제 틱 보고 · Master 「권고대로」 집기 · 놓기 단계(교착 판정 뒤 · 모델별 드릴 먼저) → Master 「고치고 다시 · 1 시간 기다림은 비효율」 ⑱-2 조기 종료 → Master 「권고대로」 TASK-134 · 135 보류 해제 → holders · Redis 공식 · Pulse merge `6d5a54a3` → ⑱-3 → 루프 주기 · 60 s 창 · 시드 구역 겹침 `d5b2382e` · 메모리 누수(서브에이전트) → Master 「수정만 하고 마무리 · 시험은 내일」. 상세 = session_2026-10-27_001.md.
- **#362** — 브리핑 → 회신 42 반입 `938d4377` → Master 「권고대로」 주문 주기 → TASK-220 S1d 주문 규칙 `312dfb2a` · 넣기 도구 바뀐 시드 `2a13f5d6` · 실제 승격 → Master 「권고대로 · 화살표 지저분」 → 넘어짐 값 `e2d7ac56` · 화살표 `3fb5d2f6` → 「이어서」 S1e 명단 `ffec57a9` · Pulse ⑱ 지시 → 「진행」 TASK-234 S5c `972f396e` · `24592489` → Master 「세션 스위치」. 상세 = session_2026-10-26_003.md.
- 그 이전 = [state_archive.md §세션 색인](state_archive.md#세션-색인) (세션마다 한 줄 + 원문 위치).

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-234** | **경로 위 문 통과 (ADR-102)** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#360)** — S1 – S4 Done · S5 게이트 · 번역 Done · Pulse ⑰ 실제 스택 드릴 PASS(merge `2ee35c6b`) | 2026-10-26 (#360) | 남음 = S5c 사람 해제 · 문 점유 표시(디자인 요청 42 회신 뒤 · 관제 입구 함께) · 시드 판정 목록(`LAYOUT_CHECKS`)의 문 검사 = TASK-220 S1b. 근거 = [TASK-234.md](../04_implementation/tasks/TASK-234.md) §3 |
| **TASK-222** | **PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310)** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#313) — S1 · S5a · S2 · S3 · S3b · S3c · S3d · S4 (가) Done** | 2026-10-17 (#313) | Pulse S2 `45a32629` · S3 `5fa15a8f`(merge `adfe3003`) · S3b – S4 (가)(merge `88d93337` #313 · 리뷰 003 Pulse 몫 포함) · 해석 = 단계 코드 Warning(원인) · Emergency = `PIO_TRANSFER_FAULT` · `PIO_HALTED_IN_DOCK` · 주행 실패(Master #309 · #311 · ADR-085 §#310 「등급의 주인」 `70c0c688`). 다음 = Pulse S4 (나) 이탈 감시(Master 물음 = 범위 · 기본 문턱) · 메인 S7 · S5 번역(새 코드 54 · B20) · S6 드릴. 근거 = [TASK-222.md](../04_implementation/tasks/TASK-222.md) |
| **PROP-003** | **프로토콜 적합 · 배선 공백 (D1~D5 구현)** | Forge + Sage | **In Progress (#216)** | 2026-09-25 (#216) | ① 정지 순서 둘째 조각 = 에이전트 우회(관제 응답 없음의 원인 판정 · 전제 P1 Solution 이 관제 설치본을 안다 · P2 Fleet `ManagedSoftwareService` — Master 계획: Fleet 이 에이전트에 호스트 자원을 주기적으로 물어 하트비트 · Solution 이 관제 SW 목록을 에이전트에 넘김) ② 콘솔 표시(예약 상태 · 철회 · 정지 모드 · 정지 확정 · 막는 미션) 디자인 요청. 근거 = [PROP-003](../members/lim8603/proposals/PROP-003_protocol_fit_and_wiring_gaps.md) · ADR-039 Am.4 · ADR-051 Am.1 · ADR-070 Am.3 |
| **TASK-134 · 135** | **교통 정책 (ADR-103 · MS-015)** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#367) — T1a 관제 + 로봇 merge · ⑱-5 = 정체 없음 · 같은 노드 겹침 퇴행** | 2026-10-28 (#367) | 다음 = **T1b-1** 노드 · 링크 배타 + 맞댄 교차로 함께 잡기 → ⑱-6 → 계약 4..=4 · Pause 경로 걷기. 근거 = [ADR-103](../03_design_artifacts/adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md) · [MS-015](../04_implementation/milestones/MS-015_Traffic_Policy.md) · [T1a 계약](../04_implementation/tasks/TASK-134_T1a_route_window.md) |
| **TASK-206 · 207** | **부팅 자가 검증 · 로봇 누적 데이터** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#315) — 206 S0 · S1 · S1b · S2 Done · 207 S0 · S1 · S2(a – e) Done**(merge #293 `57778cdf` · 리뷰 REQ-063 고침 함께) | 2026-10-17 (#315) | **#315: TASK-206 S2 Done**(Pulse `c78d9339` 브레이크 체결 확인 · `422cc5c9` 해제 · 재체결 시험 · 새 코드 `BRAKE_REENGAGE_UNCONFIRMED` · ADR-090 D1 · D3 · D6 구현 기록) · 다음 = 206 S1c · S5(메인) · S3 컨택터(Pulse) · 207 S3 – S6. 〔#293 이후 서사〕 ~~S2d~~ ✅(충전 한 번 기록 · 스키마 v2 · 보존 20,000 · merge `a5a0649b`) · ~~S2e~~ ✅(부품 작동 횟수 · merge `25f5373f`) — 리뷰 = REQ-066 · 리뷰 002 고침 merge `eeff2bbe`(REQ-065) · **Pulse 몫 S2 끝** · 리뷰 2026-10-13 002 고침 셋 merge `baacff35`(#298) · **TASK-206 S2 시작**(`6c474955` 끝까지 주행한 관제 경로도 표지를 지움 · 읽지 못한 표지 = 도크 · ADR-090 D7 #299 개정) · 다음 = **Pulse: 리뷰 001 R1**(`boot_identity` `c427c5b5` 위 저장소 v3) → TASK-206 S2 본체 · TASK-206 S2 는 IMU 부착 경로와 도킹 표지 해제 조건을 함께 정한 뒤 · 메인 몫 = **TASK-206 S1c**(에이전트 종료 코드 75) · TASK-206 S5 콘솔 번역 둘 · TASK-207 S3 – S6. 리뷰 = **REQ-064** → 보고서 002 #296 처리(R2 – R6 실결함 · Pulse 고침 = S2d 전 · TASK-209 몫 결함 없음). 근거 = [ADR-090](../03_design_artifacts/adrs/ADR-090_Robot_Boot_Self_Test_Gate.md) · [ADR-091](../03_design_artifacts/adrs/ADR-091_Robot_Keeps_Its_Lifetime_Counters.md) |
| **TASK-209** | **알람 해제 조건 정비 (ADR-079 Am.10)** | Forge + Lux + Sage · 로봇 쪽 Pulse | **In Progress (#293) — S1 – S5 Done · 남음 S6** | 2026-10-12 (#293) | `82f9e1fc` = 일회성 사건은 타임라인 「사건 기록」(배지 · 띠 · 등급 수 밖) · 보류 주문 · 기한 보류 · 인계 지연 · 대기 짝 상실 · 읽지 못한 주문 = 서 있는 알람 · 충전 보류 계열 = Danger 상한(ADR-035 Am.4) · `TaskFailed` Critical 걷음 · 복구 표기 5 정정. 남음 **S6** = 카탈로그 정의 자리에 해제 증거 칸 · ADR-079 D2 · D3 만료 · D5 분류 칸(메인 + Pulse · 순서의 빈자리). 근거 = [TASK-209.md](../04_implementation/tasks/TASK-209.md) |
| **TASK-210** | **주행 시뮬레이션 서버 (가상 로봇 N대)** | Forge + Sage · Pulse 협의 | **In Progress (#298) — S0 · S1 Done** | 2026-10-13 (#298) | S0 = 설계안 D1 – D12(ADR-070 Am.5 · `servers/robot-sim` · `robot-sim-serve`). S1 = 명단 · 로봇마다 TLS · 관제 링크 · 개발 스택 두 대 · 두 칸 시드 · 두 로봇 주문 드릴 · WSL 1 – 300 대 · 두 대 주행(debug · 제어 실행 최대 167 µs / 20 ms · 주기 초과 0) · 리뷰 고침 `ba990d5d`. 50 대 이상 주행 = TASK-220 S1. 다음 = S2 기동(Solution 이 명단을 넘김) · S3 규모. 근거 = [TASK-210.md](../04_implementation/tasks/TASK-210.md) §6 · §6.1 |
| **TASK-220** | **규모별 리허설 현장 (50 · 100 · 200 · 300 대)** | Forge + Sage · 만드는 방법 = Master 논의 | **In Progress (#360) — S0 · S1a · S1c Done · S1d 승격 · 시작 실측 · 영문 이름 · 출하 컨베이어** | 2026-10-26 (#360) | **#360**: 영문 이름(원형 `label` · 구역) · 출하 컨베이어(사양 `[[exit]]` · 건물 264 → 267 m · 벽 틈) `194a4d3f` · 다음 = 흐름 · 주문 규칙(Master 결정 대기 = 주문 주기) → 넣기 도구 실행 · 스크린샷 → S1e · 〔#355〕 시드 자기 관제 설치본 `d55508e5` · 키팅(공급처 · 정차 자리) `b65a9c0c` · 운반물 선언 `14432495` · 게이트 외곽 = 슬롯이 받는 운반물 `5237a8b8` → 50 대 시드 승격 · 시작(막는 검사 전부 통과) · 남은 S1d = 흐름 · 주문 규칙 · 출하 컨베이어 · 영문 이름 · 스크린샷 · 근거 = [TASK-220.md](../04_implementation/tasks/TASK-220.md) · 〔#296〕 Master 「실제 현장처럼 · 나랑 논의하면서」 · 순서 「그렇게 하기로」. S0 만드는 방법(한 주제씩 · 첫 주제 = 현장 유형) → S1 생성기 + 50 대(TASK-210 S1 주행 중 측정이 씀) → S2 100 · 200 · 300 대(TASK-212 S1 앞). 근거 = [TASK-220.md](../04_implementation/tasks/TASK-220.md) |
| **TASK-211 · 212 · 213** | **현장 시뮬레이션 합격 시나리오 (ADR-093)** — 실행기 · 주문 피크 · 상위 오동작 · 장치 원인 주입 | Forge + Sage · 장치 = Pulse · 대본 = Lux | **Planned (#290)** | 2026-10-11 (#290) | MS-006 핵심 재정의(ADR-093 Accepted). 211 = 시나리오 실행기(S0 설계 · 리허설 현장 → S1 tracer → C · E · G · D 72 h · F · ADR-075 결선) · 212 = B111 승격 + 기준 G · 213 = B99 승격(S0 계약은 로봇 한 대로도). 순서 = TASK-210 S1 뒤 Master. 근거 = [TASK-211.md](../04_implementation/tasks/TASK-211.md) · [TASK-212.md](../04_implementation/tasks/TASK-212.md) · [TASK-213.md](../04_implementation/tasks/TASK-213.md) |
| **TASK-214** | **콘솔 구현 몫 (디자인 회신 31 · 32 · 33 · 36 · 37 나머지 · 🧭 둘)** | Lux + Forge + Sage | **Planned (#291)** | 2026-10-12 (#291) | Master 결정 ④. **앞쪽 A1(31 다시 운반 · 종결 사유 통계 · `redirect`) · A2(33 관제가 읽지 못한 주문) = TASK-211 S3 전** · 뒤쪽 B0 – B5(37 알람 → 팝업 · 32 시계 · 36 · 🧭 둘 · TASK-193 R6) = 순서의 빈자리. 근거 = [TASK-214.md](../04_implementation/tasks/TASK-214.md) |
| **TASK-215** | **배정 대기 주문의 우선순위 · aging · 충전 조기 종료** | Forge + Lux + Sage | **Planned (#291)** | 2026-10-12 (#291) | Master 결정 ⑤ — TASK-199 S11 분리. 순서 = **TASK-212 S1 뒤 · TASK-210 S3 전**. 근거 = [TASK-215.md](../04_implementation/tasks/TASK-215.md) |
| **TASK-201** | **로봇 ↔ 운반물 참조 (ADR-086)** | Forge + Lux + Sage | **In Progress (#355) — S1 · S2 · S3 Done** | 2026-10-24 (#355) | **#355 S3** `6ab41af8`(접수 · 배정 판정 · ADR-086 Am.1 라이브 운반물 이름 고정) · 다음 = S4 · S5 · **S6 종류 없는 운반 주문 거절 + 드릴 · order-sim · 시험 맞춤** · S7 · 〔#261〕 **다음 = S1 Solution 기준정보**(마이그레이션 = 그때의 다음 번호 · 지금 **0104** — 운반물 이름 유일 · `Cell.payload_ids` · 모델 · 타입 포트 검증) → S2 계약(같은 인계에 새 필드 · 옛 기한 목록 유지 · 있음/없음 가름) → S3 관제 판정. 근거 = [TASK-201.md](../04_implementation/tasks/TASK-201.md) |
| **TASK-203** | **관제 ↔ 로봇 인계 체계 (ADR-088)** | Forge + Lux + Sage · 로봇 쪽 Pulse | **In Progress (#275) — S0 · S1 · S2 · S3 Done · 리뷰 003 Done** | 2026-10-10 (#275) | S2 = 투입 판정(#275 `cc45c6b5` 계약 판 · 레이아웃 · 시간 · 부착물 능력 · 짐 항목 = TASK-205). **다음 = 시계 문턱 관제 옵션**(`/config` 관용구) → S4 SyncRobot `layout` → S5 콘솔 → S6 드릴 · 문서. 순서 = 다음 시작점 ③. 근거 = [TASK-203.md](../04_implementation/tasks/TASK-203.md) |
| **TASK-202** | **관제 → 로봇 레이아웃 꾸러미 받기 (ADR-087)** | Forge + Lux + Sage · 로봇 쪽 Pulse | **In Progress (#271) — S1 · S3 Done · S2 = TASK-203 S1** | 2026-10-09 (#271) | S3 = `82d6aae9`(`CONDUIT_FILES_LISTEN` · `CONDUIT_FILES_URL` · 로봇 인증서만 · `Range` · 대기 관제는 열지 않음 · 인계가 `{kind, map, hash, size, url}` 를 싣는다 · 세대 0). **다음 = S4 관제 판단**(받기 순서 · 교체 대기 · 할당 가드 · 알람) → S5 옵션 + 콘솔 → S6 드릴 → S7 문서. 근거 = [TASK-202.md](../04_implementation/tasks/TASK-202.md) |
| **TASK-191** | **자가 등록 + 관리자 활성화** | Forge + Lux + Sage | **Planned (#212)** | 2026-09-24 (#212) | #140 확정 정책(Inactive 로 등록 · developer/administrator 가 사용자 화면에서 역할 · 조직과 함께 활성화)이 Task 없이 비어 있었다. 등록 API · Inactive 로그인 차단 · 활성화 API · `/signup` · 목록 「대기」. 근거 = [tasks/TASK-191.md](../04_implementation/tasks/TASK-191.md) |

> 완료 행은 이 표에서 퇴장한다(#360 = TASK-235 Done · #310 = TASK-221 Done · #291 정리 = Done: TASK-059 · 060 · 065 · 149 · 152 · 165 · 169 · 171 · 186 · 193 · 194 · 195 · 199 · 205 · Parked: TASK-197 · 150 · 신설 Planned: TASK-214 · 215 · 216 — 잔여 주인 = 원장 비고 · #285: #285: TASK-208 · #218: TASK-190(#214) · #213: TASK-189 · #209: TASK-175(#205) · TASK-180(#198) · TASK-181(#198) · TASK-183(#198) · TASK-182(#198) · TASK-178(#199) · TASK-179(#198) · TASK-064(#157) · TASK-160(#165) · TASK-166(#148) · TASK-161(#141) · TASK-066(#159) · TASK-058E(#092) → 원문 `#209 다이어트 이관분`). 현재 상태 SSOT = [task_registry.md](../04_implementation/task_registry.md).

- `상태` 값은 `Planned` / `In Progress` / `Parked` / `Review` / `Done`(In Progress · Parked 의 뜻 = `task_registry.md` §Task 목록 아래 `상태` 규칙 · #291). `담당` · `상태` · `마지막 갱신일` · `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점

> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**✅ Docker 티어 분리 (#221 Master)** — data tier(`probe-data-tier`) + **execution tier**(`probe-execution-tier` · `deploy/docker-compose.execution.yml`). test tier 는 두지 않는다 — Linux 테스트 · 드릴은 execution tier 의 `linux-build`(프로필 `tools` · `run --rm`)가 맡는다. 백업 관제 + 에이전트 · 주행 서버 + 에이전트는 TASK-193 R8 · B43 때 이 파일에 서비스로 얹는다. 옛 `probe-rt-drill` 컨테이너 · `probe-rt-target` 볼륨은 Master 가 지웠다(#221).

**🖥 RT PC = Pulse 전용 (#277 Master)** — 메인 게이트는 Windows 만 · RT PC 리눅스 게이트는 Master 에게 먼저 묻는다.



**▶ 다음 (#367 마감 · 2026-10-28 — Master 「Pulse 도 같이 마감하고 새 세션에서」)** — ① **T1b-1**(MS-015 · ADR-103 D1 · D3 · 결함 고침 먼저): 계약 4 로봇의 release 는 다른 로봇이 서 있거나 release 를 받아 아직 지나지 않은 노드 · 링크를 넘지 않는다(앞 로봇 자원의 바로 앞 노드에서 끊음 = 차간 거리) · 사이에 설 노드 없이 맞댄 교차로는 함께 잡음 · 근거 = ⑱-5(Pulse `session_2026-10-28_002` §⑱-5 · 136.0, 40.1 에 14 대 · 고리 junction-013 ↔ 012 x = 129) · 관제 창 코드 = `fleet_core.rs` `release_step` · `grow_releases` · `route_entries` · 중재 = release 로 들어간 구역은 그 로봇 점유 → T1b-1 은 노드 · 링크 점유를 같은 자리에 더함 → ⑱-6 짧은 주행(Master 에게도 작업 멈춤 요청) ② 그 뒤 `ACCEPTED_CONTRACTS` 4..=4 로 닫고 계약 3 Pause 경로 걷기 · 관제 틱 보고에 RELEASE · 재전송 계수(⑱-5 는 Pulse 가 브로커를 엿들어 셈) ③ `core.wait_nodes` 150 – 180 ms 튐 + R5(`core` 이름 없는 몫) ④ T1a 남은 것 = VDA5050 매퍼(경로 싣기 · order update · 와일드카드 `startPause` 를 Release 에서 떼기) · 창 N 현장 옵션 · 로봇 감속 값 · 링크 속도 선형 탐색 ⑤ #365 에서 남은 것 = e2e 전체 → TASK-234 Done · WSL 리눅스 게이트 · 집기 · 놓기(⑲) · 콘솔 디자인 요청(옵션 · 링크 지역 설정 · 그림자). 알아 둘 것: 성능 주행 = Master 에게도 작업 멈춤 요청 · 스택 · 시드 = 영구 승인 · 스택은 `-ResetLedger` · `target/` 은 #367 마감에 비움(첫 빌드 오래 걸림).

**〔#365 원문〕 ▶ 다음 (#365 · 2026-10-27 — Master 「이번 시험에서 고칠 것만 고치고 마무리 · 시험이 다시 필요하면 내일」)** — ① **시드 다시 쓰기 · 재승격**(생성기 교차로 구역 겹침 고침 `d5b2382e` → `solution-seed` 로 `storages/seeds/secondary_battery_050/` 다시 쓰기 · 구역 38 → 35 → `python deploy/seed_reference.py <폴더> --promote --start` · 개발 DB 라이브 갱신) → **Pulse ⑱-4 짧은 주행**(📨 칸 · 정체까지 + 주문 멈추고 10 분) — 볼 것 = 루프 5 Hz · sim 시계 ≈ 벽시계 · 60 s 창 분포 · 관제 메모리(주문 고정 구간 기울기 ≈ 0 = 브로커 로그 한도 효과) · 교착이 겹침 걷힌 뒤에도 같은 모양인지 ② **TASK-134 · 135 정책 논의**(Master 보류 해제 #365) — [설계](../04_implementation/tasks/TASK-134_design.md) §6 Q1(자원 단위)부터 한 질문씩 · 재료 = 세 주행 모두 「이웃한 두 교차로 구역 · 반대 흐름 · 각자 제 구역 안에 선 채 상대 구역 요청」(junction-014 ↔ 031 · 029/032 = 남북 11 – 14 m 단방향 차선 둘 · 011 ↔ 013 = 경계 x = 119 공유) ③ **R5 고침** — `core.wait_nodes` 정체 전 p50 12 · max 141 ms(debug · 쉬는 로봇이 많을수록) · `core` 안 이름 없는 몫 ≈ 15 ms 를 단계로 더 가름 ④ e2e 전체(문 시나리오 `fleet-monitor.spec.ts` 끝 · 8080 = `solution-serve-test`) → TASK-234 Done 판정 ⑤ WSL 리눅스 게이트(#360 · #362 · #365 · `Cargo.lock`) ⑥ 집기 · 놓기 단계 = 교착 판정 뒤 · 모델 넷 드릴 먼저(Pulse ⑲ · Master 「권고대로」 #365). 알아 둘 것: 관제 틱 보고 = `FLEET_TICK_REPORT`(꼴 = `deploy/README.md` · 누적 + 60 s 창) · 내장 MQTT 브로커 로그 = 필터당 256 KiB × 2(`conduit_broker.rs`) · Redis 개발 기본 1 GB · 다른 세션 측정 중엔 메인 빌드 없음(지시에 빌드 창 적기) · `target/leak-hunt`(≈ 6.4 GB · 서브에이전트 빌드 캐시)는 삭제 권한 거부로 남음 = Master 확인.

**❓ Master 결정 대기** — 없음(#362 넘어짐 값 = 「권고대로」 답).

**📨 Pulse (#367 판 · Pulse 는 이 칸을 직접 읽는다 · 지시는 메인이 · Master #336 · #340)**: 〔#367 마감〕 **다음 = ⑱-6 예고**: 메인 T1b-1(노드 · 링크 배타 · 맞댄 교차로) 뒤 50 대 짧은 주행 · 볼 것 = 같은 노드 겹침 0 · 교착 유무 · RELEASE · 재전송 · `core.traffic` · `core.wait_nodes` · 메인이 시작 신호 · ~~⑳~~ ✅ merge `b4fa51e5` · ~~⑱-5~~ ✅(23 분 정체 없음 · 완료 98 · 같은 노드 겹침 · 고리 1) · 〔#367 원문〕 ⑱-5 지금(Master 「아무것도 안 하고 있을게 · 시작해」 — Master 도 다른 작업 멈춤)**: ⑳ merge 뒤 develop 최신 위 새 브랜치 · 스택 · 측정 = ⑱-4 와 같음(`-ResetLedger` · `FLEET_TICK_REPORT` · 정체 판정 또는 23 분 → order-sim 멈추고 10 분 → `-Stop`) · 시드 재승격 불필요(라이브 `20986086` 그대로) · 볼 것 = 로봇 50 대가 계약 4 를 알리는지 · 교통 Pause 0 · RELEASE 수 · 재전송 수 · 교착 유무 · 있으면 모양(로봇이 교차로 진입 직전 노드에서 서는지 · 각자 자기 교차로 안에서 서는 모양이 사라졌는지) · 틱 `core.traffic` 분포(창 계산 비용) · 관제 메모리 기울기 · RT 주기 초과(Master 작업 없음 → 호스트 부하와 가름) · 결과 = 세션 로그 분포 · 메인에 메시지 · 메인은 주행 동안 빌드 없음 · ~~⑱-4~~ ✅(분포 = Pulse `_002` · RT 초과 47 건 = Master 코드 리뷰 게이트와 겹침 · 호스트 부하) · **⑳ 예고 — MS-015 T1a 로봇 쪽(ADR-103 D2)**: 계약 = [TASK-134_T1a_route_window.md](../04_implementation/tasks/TASK-134_T1a_route_window.md) §3 · §6(버전 4 · `DispatchRequest.released_until` · `Release` RPC · `RobotState.released_until` · base 끝 노드에서 정확히 섬 · 늘면 서지 않고 이어 달림 · 낮은 개정 무시 · robot-sim · robot-serve 모두) · **시작 = 메인이 proto 변경 커밋(로봇 서버에는 Unimplemented 자리만)을 알린 뒤** develop 에서 새 브랜치 · 그 전까지 계약 초안에 의견이 있으면 메시지로 · 뒤 예고 = T1c 로컬 경로 칸 · **T3c 실제 회피 배선(전부 Pulse · MS-015)** · T3b 링크 회피 속성. 〔#365 마감 · ⑱-4 = 내일 · 메인이 시작 신호〕 **⑱-4 짧은 주행**: ① 메인이 시드를 다시 쓰고 재승격한 뒤 알림(구역 겹침 셋 걷힘 · 구역 38 → 35) → develop 최신 위 새 브랜치(`pulse/seed-short` 지움) ② 스택 · 측정 = ⑱-3 과 같음(`FLEET_TICK_REPORT` · 정체 감시 · 정체 뒤 order-sim 멈추고 10 분 → `-Stop`) ③ 볼 것 = 루프 5 Hz · sim 시계 ≈ 벽시계(끝 10 분 벽 대 sim) · 틱 60 s 창(`window` · 정체 전 · 뒤 분포 · `core.wait_nodes` · `core.traffic`) · 관제 메모리 주문 고정 구간 기울기(내장 브로커 로그 한도 = 필터당 256 KiB × 2 · 메인 고침) · 교착 모양(겹침 걷힌 뒤 같은 쌍인지 · holders 고리) · Redis 최고 ④ 결과 = 세션 로그 분포 · 메인에 메시지 · **메인은 주행 동안 빌드 없음** · 〔#365 ⑱-3〕 **짧은 주행 지금**(Master 「문제 발견하면 고치고 다시 · 교착 뒤 기다림은 비효율」 → 주행 = 정체까지 · 길어도 20 분): ① develop `6d5a54a3`(관제 틱 보고 `6d866a61` · `traffic_reserved` holders · Redis 1 GB · Pulse 모델 고침 merge) 위 새 브랜치 ② 스택 환경에 `FLEET_TICK_REPORT=<local-stack>/fleet-ticks.json`(로봇의 `PROBE_TICK_REPORT` 와 다른 파일 · 꼴 = `deploy/README.md`) ③ 기동 때 확인 = `robot_capability_missing` 0 ④ 정체가 오면 `traffic_reserved` 알람 holders 로 대기 그래프를 고리까지 잇기 ⑤ **정체 뒤 order-sim 을 멈추고 10 분 더**(살아 있는 주문 고정 · 관제 메모리가 새는지 가름) 뒤 `-Stop` ⑥ 결과 = 틱 단계 분포(정체 전 · 뒤 · `core.traffic` · `core.wait_nodes` · `ledger_hold` · `ledger_offer` · `fanout` 몫) · 교착 고리 · 주문 고정 구간 메모리 기울기 · Redis 최고 · **메인은 주행 동안 빌드 없음** · 〔#365〕 **⑱ 재주행 지금**(Master 「진행」): ① `pulse/seed-drive` merge = develop `f1963b08`(Solution 646 / 0 · clippy 둘) → 그 위 새 브랜치 · rt 워크트리 ② Docker 데이터 티어 = 메인이 켬(10/27 · 다섯 컨테이너 healthy) ③ 재료 · 스택 · 측정 도구 = ⑱ 와 같음(측정 도구는 주행 시작 전에 · 시드 재승격 여부 = Pulse 판단) ④ 이번 주행이 볼 것 = 라이브록이 사라졌는지(밀어내기 반복 수 · 007 이 일을 받는지) · 교착 고리 분포(시각 · 교차 · 고리 대수 · 뒤에 선 대수) · 관제 메모리 증가가 정체 탓인지(정체 전후 기울기) · Redis 최고 · `QueueOverflow` 거절이 교착 뒤에만 오는지 ⑤ **관제 틱 시간은 이번 주행에서 뺀다** — 교착이 남아 정상 상태 분포가 아니고, 메인이 그동안 관제 틱 보고(단계별 · TASK-220 S1 합격 = R4 · R5 몫)를 만들어 다음 주행에 쓴다 ⑥ 끝나면 `-Stop` · 남은 프로세스 0 · 분포는 세션 로그 · 메인에 메시지 ⑦ 추가 측정 = `-Stop` 전에 정체 전 · 끝 무렵 Frame 몇 개를 `FleetUpdate` 최상위 필드별 바이트로 나눔 + 그때의 살아 있는 주문 · 미션 수(Redis 크기 공식) · **⑲ 예고(재주행 뒤 · 메인 지시로 시작)** = 시드 주문에 집기 · 놓기 단계를 넣기 전 모델 넷마다 한 대 집기 · 놓기 드릴(Master 「권고대로」 #365) — 신호 없는 받기 리프트 모델이 가상 세계에서 포트의 짐을 보는지(`PAYLOAD_ABSENT_AT_PORT` 가 서면 원인) · 컨베이어 탑은 PIO 핸드셰이크 시간 · 〔#364〕 오늘(10/26)은 ⑱ 끝 `-Stop` · 분포 기록 · 마감만(새 주행 없음 · Master) · **내일 = 메인이 `pulse/seed-drive` merge 한 뒤 develop 에서 새 브랜치로 ⑱ 재주행**(메인 고침 `734434ab` = 쉬는 로봇 밀기를 배정 뒤로 — 중간 발견 ③ 라이브록이 사라지는지 · 같은 측정 ⑤ · 같은 재료 · 스택) · 〔#362〕 **⑱ TASK-220 S1e — 50 대 시드 주문 주행 · 측정**(Master 「이어서 진행하자」): ① develop(`ffec57a9` 이후)에서 새 브랜치 · rt 워크트리 ② 재료 = 메인 checkout 의 `storages/seeds/secondary_battery_050/`(`solution-seed` 로 다시 쓰고 `python deploy/seed_reference.py <폴더> --promote --start` 가 `roster.toml` 을 씀 · 개발 DB 에는 라이브 `4284f546` 이 이미 있음) · `orders.json`(규칙 32 · 첫 한 시간 ≈ 400 건) ③ 스택 = `-Conduit -Plaintext -NoPatrol -Roster <roster.toml> -SwInstanceId <시드 관제 설치본>` — 메인 확인에서 50 대 온라인 · 대기 자리 · 활성 알람 0 이었으나 **정식 경로가 아님**: 로봇 이름이 `CONDUIT-NN`(개발 덮어쓰기 `CONDUIT_MQTT_ROBOTS`) → TASK-220 §2 대로 Solution 로스터의 개체 id · conduit 채널로 붙게(스택이 명단 id 로 덮어쓰기를 만드는 곳을 걷거나 끄는 길 · Pulse 판단) · 메인은 시작 순서 탓에 월드 전 `off_graph` 50 건이 섰다가 해제됨 → 설치본 id 로 기동 인계를 받게 ④ 주문 = order-sim 개발 빌드(`dev-schedule`) `ORDER_SIM_SCHEDULE=…/orders.json`(`-Conduit` 은 order-sim 을 빼므로 따로 · `fleet_access` 토큰) ⑤ 1 시간 주행 · 측정 = 발행 · 접수 · 거절 사유 · 완료 · 시간당 처리량 · 주문 한 건 시간 분포(A-151 5 분 가정 대조) · 관제 틱 시간 분포(리뷰 002 R4 · R5 몫이 보이게) · 로봇 제어 주기 초과 · CPU · 메모리 · 교착 · 포트 경합 · 구역 대기 · 유휴 로봇의 통로 점유 · 알람 코드별 수 · 가상 설비가 짐을 쥐지 않아 생기는 거절(신호 없는 받기 `PAYLOAD_ABSENT_AT_PORT` 등)이 있으면 원인과 함께 ⑥ 결과 = Pulse 세션 로그에 분포로 · 메인에 메시지 · 코드 변경은 merge 요청 · 개발 DB · 스택은 Pulse 가 씀(메인은 그동안 시험 DB 만) · 끝나면 `-Stop` 후 남은 프로세스 0 알림 · 〔#360 마감〕 ⑰ ✅ merge `2ee35c6b`(waiver 없이 재승격 · 다섯 장면 PASS · `-SwInstanceId` · 시드 실패 메시지 = Blocking 만) · 메인 e2e 167 / 0 · **다음 Pulse = TASK-220 S1e robot-sim 쪽(메인 S1d 주문 규칙 뒤 지시) · 그때까지 대기** · Docker 데이터 티어 켜 둠 · 〔#360〕 **⑰ 지금 이어서**(Master 「권고대로」 · 메인 S5 와 병행 — 메인은 시험 DB 만 · 개발 DB · 스택은 Pulse 몫 · 메인 e2e 는 Pulse `-Stop` 알림 뒤) · **판정 정정**: #358 의 「게이트 셋 거절」 중 `chargers_enough` · `wait_nodes_enough` 는 Advisory(`gate_catalog.rs` · 막지 않음) — 시드 `Die` 가 status `failed` 를 등급 없이 모두 나열해 셋으로 보였다 → 막는 것은 `dock_shape` 하나 · `PUT /solutions/{id}/gate-waivers/dock_shape`(초안에만 · 사유 필수 꼴은 `solutions.rs` 413 행)로 넘기고 승격(강제 승인 금지) · 시드 실패 메시지를 Blocking 만 「막음」으로 가를지는 Pulse 판단 · 대기 노드(`service_point`)는 장면 ②(두 대 양쪽) 대기 자리가 필요할 때만 · 충전기 불필요 · 이어서 `deploy/drills/door_drill.py` 장면 ① – ⑥ · 메인 S5 가 develop 에 들어오면 알림 → `pulse/door-pass` 에 merge · waiver 걷고 재승격 확인 · 〔#359〕 ~~⑯ TASK-234 S3~~ ✅ merge `4c909a12`(WSL 전체 4,630 / 0) · **⑰ = TASK-234 S4 뒤 관제 + robot-sim 실제 스택 문 드릴**(Master 「시작」 · `pulse/door-pass` `18694ca1` = develop `52ea4dff` merge · 스택 = rt 워크트리 `run-local-stack.ps1 -Conduit -Plaintext -NoPatrol` + `seed-protocol-port.ps1 -Redraw -DoorDrill` · 개발 DB 사용 · 끝나면 `-Stop` 하고 남은 프로세스 0 알림) · 재승격이 `dock_shape` 로 막히면 그 검사만 예외(강제 승인 금지 · 메인 S5 가 고침) · 확인할 것 = 경로 `DoorPass` · 계약 2 로봇 우회 · 문 구역 한 대 · `door_left_open` 서고 다음 통과에 해제 · 문 앞 실패 → 우회 재계획 · 취소 뒤 문을 비울 때까지 새 일 없음 · 그 뒤 후보(TASK-164 · 216 – 219)는 메인 S0 먼저 → 대기 · 〔#357〕 ADR-102 Accepted(Master 「승인」) · ⑮ = **TASK-234** · S2 merge `d3ca3cf1` · S1 계약 `7a73835b` → **⑯ TASK-234 S3 로봇 서버**: `pulse/door-pass` 에 develop merge → 경로 나누기(`[시작 … before]` · `[before … after]` pass · `[after … 끝]`) · `doors` 거절 사유(경로에 없음 · 순서 · 겹침 · 문 실행 아님) · 문 핸드셰이크 동안 `Working` · 알람 셋(`PIO_TIMEOUT_DOOR_*` · `DOOR_NOT_OPEN_ON_PASS` · `PIO_HALTED_IN_DOOR` · 분류 `Payload`) · `TaskFailed.door` · `doors_left_open` = 다음 상태 프레임 한 번(§#311 장치) · **`CONTRACT_VERSION` 3 은 로봇이 `doors` 를 읽는 커밋에서** · `DoorWorld` + `PUT/DELETE /world/doors/{equipment_id}/causes/{name}` · 드릴(한 대 · 원인 여섯 · 두 대 차례로) · 문 시험 본문은 `0002_standard_door_v2.sql` 을 읽어도 됨 · 알림: TASK-235(시스템 규약 · 단계 이름 영문화 · ADR-076 D4 · Master)가 이름으로 찾는 시험을 메인이 함께 고침 · 〔#355 마감〕 ⑮ 조각 1 · 2 · 4 = `pulse/door-pass` `99059cb0` + develop merge `5afae93e`(Windows 4,577 / 0 · DB 스위트 포함) — **merge 는 도어 ADR Accepted 뒤**(다음 메인 세션 ①) · 조각 3(로봇 서버 · `TaskSpec.doors`) · `DoorWorld` + HTTP 는 ADR 계약 꼴이 선 뒤 · 공용 Solution DB 넷 재생성 끝(기준판) · 〔#355〕 ~~⑭~~ ✅ merge `b3b886dc`(merge 뒤 Windows clippy 0 · `probe-robot-server` 285 · `probe-robot-sim-server` 실패 0) · 시험 워크트리 `pulse-gate-353` 정리 = Master 확인 뒤 · **⑮ 이월 B140 경로 위 문 통과 — 로봇 쪽 설계안 먼저**(TASK-220 S1b 선행 · S1b 착수 때 Task 로 승격 예정 · 메인 결정 = intake #348: 로봇 PIO 핸드셰이크 · 문 앞뒤 한 구역 · 대조용 센서 문 = 규약 없는 링크): ① 지금 있는 것부터 센다 — 표준 도어 규약(마이그레이션 0042 「프로브 표준 도어」 IR · PIO)의 단계 · 로봇 PIO 모듈이 설비 포트에서 도는 핸드셰이크 · 가상 PIO 장치 · VDA5050 3.0 의 노드 · 엣지 동작 중 쓸 수 있는 것 ② 설계안 = 통과 절차(열림 요청 → 열림 확인 → 통과 → 닫힘 요청) · 로봇이 관제에서 받아야 하는 것(어느 노드 · 엣지에서 · 어떤 문 · 어떤 채널 — 계약 꼴 제안) · 단계별 타임아웃 · 실패의 알람 코드 · 등급(무언정지 금지 · 한 대가 라인을 세우지 않음 · TASK-222 PIO 단계 알람 관용구와 맞춤) · 통과 중 E-Stop · 취소 · 가상 문 장치(robot-sim 에서 열림 · 닫힘 · 고장 원인 — TASK-213 원인 핸들 관용구) ③ 설계안은 Pulse 세션 로그에 쓰고 메인에 메시지 → 메인이 계약(관제 몫 ① · 게이트 `dock_shape` ③ 포함)을 판정한 뒤 로봇 구현 · 그 사이 코드 변경은 계약에 닿지 않는 가상 문 장치까지만 · **〔#355 판정 — Pulse 설계안 `_009` §9 일곱〕** ① `TaskSpec.doors` · `DoorPass` · 능력 `door_pass` = 받음 ② 규약 v2 = 받음 · **새 마이그레이션으로**(0042 는 체크섬 때문에 고치지 않음) · v1 3 단계 `READY` 꺼짐 = 의도 아님(v1 본문이 스스로 「E84 꼴 추정 초안」) → v2 는 2 – 6 단계 내내 `READY` 기대(문 사용 가능) · 시드 스피드 도어 = RF 받음 ③ `TaskFailed.door` · `DoorLeftOpen` → 관제 문 알람 = 받음(관제 몫 = 메인) ④ 취소 = 수락 후 문을 비우고 끝 = 받음 · 관제 #271 대기와의 맞춤은 메인이 관제 몫 때 확인 ⑤ 알람 셋 = 받음 · 분류 = `Payload`(충전기 `PIO_TIMEOUT_CHARGE_*` 선례와 같은 PIO 계열) ⑥ 관제 몫 = 메인(S1b) · VDA = `executor: fleet` 한 줄은 ADR 에 ⑦ 가상 문 입구 = `robot-sim-serve` HTTP(TASK-213 입구와 같은 토큰 규칙) `PUT/DELETE /world/doors/{equipment_id}/causes/{name}` 받음 · TASK-164 S0 세계 계약이 뒤에 흡수 · **진행**: 계약이 바뀌므로 메인이 ADR 을 써 Master 승인을 받는다 → Pulse 는 브랜치에서 §8 조각 1 · 2 · 4(`SimDoor` · 시험)부터 · merge 요청은 ADR Accepted 뒤 · 알림: 메인은 이번 세션 TASK-220 S1d(시드 자기 관제 설치본 · 시작) → 명단 → S1e 50 대 주행 · 〔#354 마감〕 ⑭ merge 요청 받음(`df207fa5`) · 알림 받은 것 = 소형 리프트 행정 vs 롤 걸쇠 → 메인 S1d 에서 구역 제한 · 〔#354〕 ~~⑬~~ ✅ merge `cd7c9662`(루프백 브로커 중계 · 원격 = 409) · **⑭ TASK-220 S1e 로봇 쪽 준비 — 시드 모델 넷 + 50 대 기동**: ① `deploy/robot-sim/` 에 시드 원형 넷의 모델 파일(원형 = `data/site_knowledge/robots.toml` · 치수 = 생성기가 쓰는 상한 — 롤 리프트 폭 2.0 × 길이 1.4 · 컨베이어 탑 0.99 × 1.45 · 모듈 · 팩 대형 1.283 × 2.1 · 소형 리프트 0.83 × 1.152 m · 차동 구동 · 이재 수단 = 롤 리프트 · 소형 리프트 = 리프트 · 컨베이어 탑 = 컨베이어 + PIO · 모듈 · 팩 대형 = 리프트 · 장치 구성 · 짐 감지는 Pulse 판단) ② `run-local-stack.ps1` 이 바깥에서 준 명단(로봇마다 모델 · 시작 자세)으로 N 대(50)를 띄움 — 로봇마다 개발 인증서 발급 · 개체 id = 명단 id(시드가 Solution 에 넣은 개체 시리얼에서) · 명단 파일은 메인 S1c 바이너리가 낸다(꼴 = 지금 `robot-sim-roster.toml`) ③ Windows 에서 robot-sim 50 대 빈 세계 기동 실측(CPU · 메모리 · 제어 주기 초과) — 세계가 붙는 주행은 메인 S1d(REST 승격) 뒤 S1e 에서 함께 ·  ~~⑪ TASK-213 S1~~ ✅ merge `fef5e804`(가상 장치 원인 · `probe-device-link-virtual` · `robot-sim-serve` 입구) · ~~⑫~~ ✅ merge `9855e3a4`(`MainOpenCheck::watch_cuts` · ADR-079 Am.5 예외 둘) · 〔⑫ 원문〕 **⑫ 주 접촉기 용착 알람**(Pulse 판단 거리 ① · 메인 판정 = 도메인 원칙 「이상동작 = 알람」 · Master 결정 불필요): 차단을 요청했는데 보조 접점이 닫힌 채면 운전 중에도 세운다 — **코드 = `CONTACTOR_WELD_DETECTED`(Critical · 기동 검사 ADR-090 D3-1 과 같은 증거 = 같은 코드 · Pulse 제안 · 메인 동의 — 충전 접촉기 코드는 뜻이 달라 쓰지 않음)** · 뱅크 침묵 = 시계 다시 재기 · `main_contactor = "open_request"` 모델에서만 · 새 코드 · 등급 없음 · 가상 접촉기 용착 원인으로 시험 · ADR-079 Am.5(SW 가 컨택터 진단을 따로 만들지 않음)와 어긋나는지 먼저 보고 어긋나면 그 예외를 ADR-090 D3-1 처럼 적는다 · **⑬ `fleet_link_lost`**(판단 거리 ② · Pulse 제안대로 시뮬레이터 쪽 브로커 중계 · 제품 관제 링크에 분기 없음) — 진행 중 · 루프백 브로커만 중계(로봇 TLS 가 다이얼한 호스트 이름으로 검증 → 중계는 같은 호스트 다른 포트로만) · 원격 브로커 로봇 = 409 · 판단 거리 ③ ④ = 그대로 받음 · ⑤ 브레이크 고착 회복 = 한 대 재시작(ADR-070 결정 16) 때 · 〔#352 마감〕 ⑪ 앞 두 조각 ✅ merge `31e248fb`(인지 무응답 Warning · 장치 Error = 5 s 느린 재접속 · ADR-006 Am.2) · 나머지(가상 장치 원인 핸들 · `probe-device-link-virtual` · `robot-sim-serve` 입구)는 진행 중 → 다음 메인 세션이 merge · **⑪ TASK-213 S1 — 가상 로봇 원인 주입 · 고침 · 리셋**(계약 = [TASK-213_S0_contract.md](../04_implementation/tasks/TASK-213_S0_contract.md) §6 S1 · ADR-101 Accepted): 가상 장치마다 원인 상태 · 조립이 핸들(패널 리셋 버튼 · 기울기 · 원인)을 내줌 · `robot-sim-serve` HTTP 입구(`ROBOT_SIM_HTTP_ADDR` 21111 · `fleet_access` 토큰 · Developer/Administrator · order-sim `TokenVerifier` 와 같은 규칙) · 원인마다 시험(걸기 → 판정 · 걷기 → 해제 · 리셋) · 인지 무응답 알람(Warning · 계속 주행) · 세계의 원인(설비 · 문 · 장애물)은 TASK-164 몫이라 넣지 않는다 · 순서 안에서 쪼개 merge 요청해도 된다 · ~~⑩ TASK-213 S1a~~ ✅ `5c541454` · 〔⑩ 원문〕 **⑩ TASK-213 S1a — 로봇이 인지 출력을 Caution 동작으로**(Master #352 「권고대로」 = MS-006 은 213 먼저 · 211 · 212 는 TASK-220 S1 50 대 현장 뒤): `core/probe-runtime/src/control_thread.rs` 가 `let _per = per_rx.latest();` 로 인지 출력을 읽고 버린다 → 인지 대상이 있으면 Caution(감속 · 경광 · 소리 — ADR-079 Am.2 · 등급 → 행동 표 D4 · 표시등 모드 Am.6) · 해제 증거 = 대상이 사라진 관측(Am.10) · 관제 계약 없음(로봇 안) · 가상 인지(`StubPerception`)로 시험 · 주입 계약 S0(대상 · 원인 · 고침 표기)은 메인이 쓰는 중이니 장치 원인 입력(S1 본체)은 그 뒤 · 커밋 전 크레이트 전체 시험 · merge 요청 전 리눅스 한 바퀴 · 알아 둘 것: **관제 · order-sim 은 이제 `fleet_access` 토큰만 받는다**(ADR-029 Am.1 `bc729e4f` — 손으로 토큰을 만드는 드릴은 `"token_type": "fleet_access"`, 로그인 응답은 `fleet_token`) · 〔#350 · #351 진행〕 ~~⑤ TASK-209 S6 로봇 쪽~~ ✅ `48bab215` · ~~⑥ 메모리 알람 · 온도 변환~~ ✅ `cbf92b76` · ~~⑦ `BMS_SENSOR_FAULT` = Emergency~~ ✅ `725ec4f8` · ~~⑧ 짐 불일치 · 리프트 = Emergency~~ ✅ `0cc818ee` · ~~⑨ 도킹 헤딩 미달 재시도~~ ✅ `8cef4f5c` · 알아 둘 것: 서비스 인증서가 역할별(`fleet-client` · `agent-client` · `order-client` · `solution-client`) · 로컬 `deploy/certs` 재발급됨 · TLS 드릴 대본은 `grpc()` 에 `order-client` 갈래가 필요(그때 더함) · 로봇 비상정지는 이제 그 로봇만 세운다(P17 · 드릴 기대값 주의) · 커밋 전에 크레이트 전체 시험. 〔#350 판 원문 = state_archive §#350 하베스트 이관분〕


**▶ 다음 (#219 · 스케줄 확정 · #220 갱신)** = ② ~~TASK-193 R4 · R12~~ ✅(#219) → ~~**TASK-196** 알람 · 거부 사유 · 임무 이름을 사용자 언어로~~ ✅(#219 L1~L4) → ~~③ PROP-002 D1 = A안~~ ✅(#220 공용 임시 DB 도우미 `scratch_database()` · 두 테스트) → **④ TASK-195** ~~P1 실사 · P2 프로세스 설정~~ ✅(#220) → ~~P3 · P4~~ ✅(#221 · 리뷰 REQ-007) ⑤ TASK-169 나머지(~~S4b 조작 입구 = 미션~~ ✅ · ~~S5 콘솔 + PROP-003 콘솔~~ ✅ · ~~`policy_json` · 「다시 운반」 · 원장 집계 · S6 문서~~ ✅ #221 → 화면 둘 = 회신 31 반입 #222 · 계약 `redirect` 함께) ⑥ TASK-194 ~~T1 · T3a~T3e~~ ✅(#221 · ADR-080 · ADR-047 Am.2 등록 절차) → T2 콘솔(회신 32 반입 #222 · 계약 `stale_after_ms` 함께) · T4 드릴(실 chrony · w32time · 관리자 권한) · REQ-007 리뷰 실결함 4 ✅(#221) ⑦ TASK-193 이중화(~~R7 활성 리스~~ ✅ #222 · ~~R8 드릴~~ ✅ #223 · R15 ◐(`d071256c` K1 · K2 · K3 · K4 알람 · K6 — 남음 K4 정리 경로 · K5 · 짝 관리 화면 · 드릴) · ~~R16 전환 알람~~ ✅ #224 · R15 K4 뒷부분 ✅ #224(콘솔 = 디자인 요청 33) · ~~R10a 주소 둘 · 멈춤 울타리 · R11a 동기 복제 실측 · R10b-1 감시자 리스~~ ✅ #225 · ~~R10b-2 · R11b~~ ✅ #226 · ~~R11c~~ ✅ #227 · B90 ◐ #228(ADR-082 · M1~M4 ✅ · D8 솔루션 = 배경 하나) · **다음 = §22 라이브 전환 · 관제 인계 설계(Master) · 관제 모니터 스펙 G2 정합 · M5 드릴 → R9 배포 문서 → R17 설명서** · R13 · R14 · R15 남음 = K5 안내(R9) · 짝 관리 화면(R6) · 「B 만 새 버전」 드릴) ⑧ TASK-195 P5~P7(Master 실물 PC 뒤) · 뒤 = TASK-191 · 192 · PROP-002 D4/D6 · PROP-003 정지 순서 둘째 조각(R4 · R12 와 한 길) · PROP-004 = MS-014(트리거 = 첫 현장 파일럿).

상시 —
💬 **비교 · 배포 · 관제 규칙은 묶어서 나중에 = B60** (Master #198) — 기본 기능이 어느 정도 완료되면 한 번에 재검토한다.
⚠ **화면 작업 방침(#198 Master)** — 시안은 참고로만 쓰고 **계약과 기존 관용구를 우선**한다. 통일성 · 깔끔함 판단은 AI 몫으로 위임됐다(「반드시 시안대로 안 해도 되니 더 나아지게」).
⏰ **CI(Master #186 · #208 · #235)**: 10월 잔여 **≈ 146 환산분(추정 · #247 — `rust-windows` 단독 `37293527098` 초록 26 분 ≈ 54 뒤 · 다음 정기 = **11/1**(#247 Master — 10 월 잔여 부족으로 10/16 을 건너뜀) · macOS 는 그때 잔여를 보고)** — `37280604640` 에서 시험 하나가 macOS · Windows 를 80 분 붙잡아 ≈ 990 소모(취소). 잡마다 `timeout-minutes`(macOS 25 · Windows · ubuntu 60 · solution-db 20 · wasm · client 15) · `only` 에 `rust-windows` · `rust-macos` 추가(#247). billing API 는 `gh` 토큰에 `user` 범위가 없어 실측 불가 — 잔여는 GitHub 설정 화면으로. 그 전 = 1,196(#241 풀런 `37093715876` ≈ 174 뒤 · 실측 한 번 ≈ 180~240 · 마커 문자열은 커밋 본문에 설명으로도 쓰지 않는다 — 본문에서도 CI 가 꺼진다). `.github/` 변경 중 `solution-db` 잡(09-20 SIGBUS 대응 · `PROBE_TEST_MDNS` 포함) · `security.yml` 은 #235 에 초록. 아직 안 돈 것 = `only` 입력의 `rust-linux` 갈래.

### 이번 작업에서 다음에 읽을 문서

요청한 작업이 명확하면 관련 목록 문서·기준 본문·활성 상세 문서만 연다. 이전 결정이나 개인 담당의 근거가 필요할 때만 `my_state.md`, 최신 세션 로그, ADR을 추가한다. 작업이 지정되지 않았으면 위 상태와 아래 이월 항목으로 짧게 브리핑한다. 단계별 후보는 아래 `컨텍스트 로딩 가이드`를 참조한다.

---

### 이월 백로그 표 (상시 휴대 — #105 신설, Master 지시)

> **이월의 단일 SSOT.** 작업 미지정 시 브리핑에 포함하고, 특정 작업에서는 관련 항목만 확인한다. 항목이 추가·해소되거나 작업을 인계할 때(`마무리` 포함) 이 표를 갱신한다. Master 가 보고 그때그때 착수를 지시한다. **이월 트리거 감시는 AI의 책임이다** — Master 가 찾아 지시하기 전에, 브리핑 · 작업 중 이 표를 대조해 도래한 트리거를 먼저 꺼낸다(작업이 지정된 세션에서도 한 줄로). **R1 하베스트 대상이 아니다**(#141 재발방지 — 트리거를 기다리는 선언은 「지금은 아니다」라는 결정이다). 해소된 행은 지우지 않고 **종결 목록으로 접는다**(원문 = `state_archive` `#209 다이어트 이관분` · 그 뒤는 해소한 세션 로그).
>
> | 표기 | 뜻 |
> |---|---|
> | 종결 목록 `ID(#NNN)` | **완전 해소** — 잔여 없음 · 원문은 아카이브 · #NNN = 해소 세션 |
> | `⚡ … 절반/부분/ⓐ 해소` | **부분 해소 — 여전히 대기다.** 잔여가 무엇인지 셀에 적는다 |
> | `🔼 TASK 승격` | TASK 원장으로 이동. 여기서는 근거 기록으로만 남는다 |
> | 표기 없음 | 트리거 대기 |
> | 트리거 머리 `〔S · A〕` 등 | **ADR-093 갈래(#290)** — S 시뮬레이터로 검증(뒤 글자 = 합격 기준 A – G) · R 실물 필수(첫 실물 현장 · 공개 뒤 포함) · L 첫 출시 준비 · P 제품 범위 = Master 지시. 「현장 · 파일럿」을 트리거로 새로 쓰지 않는다 |

**지금 지시만 하면 착수 가능 (트리거 없음)**

종결 목록: A1(#111) · A7(#112) · A8(#113) · A8-원안(#113) · A2(#112) · A3(#113) · A10(#115) · A10-원안(#113) · A11(#114) · A11-원안(#113) · A9(#115) · A9-원안(#110) · A4-a(#114) · A4-b(#113) · A5(#110) · A6(#114)

**트리거 대기 (도래 시 해당 세션이 흡수)**

| # | 항목 | 트리거 | 출처 |
|---|------|--------|------|
| **B1** | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR · **ADR-019 §4 semver 자동 검사 0**(TASK-152 #104 이후 멈춤 · #291) | 첫 실어댑터(TASK-142) 전 | #104 |
| **B2** | **실드라이버 전 묶음** — ports 생성자 `non_exhaustive` ~15곳(서드파티 유입 경로가 생길 때 · B41) · 센서 출력 struct 생성자(시뮬 센서 합성 계층과 함께) · TASK-104 실충전 후속(벤더 사양 필요) · **부착물 포트의 적재 여부 `bool`**(`probe_attachment` `LiftPort` · `ConveyorPort::is_loaded()` · `AttachmentSnapshot.loaded` — 통신이 끊긴 드라이버가 `false` 를 내면 「모름」이 「빈 차」가 된다 · 지금은 로봇 런타임 판정 `Load` 세 상태가 통신 끊김 알람으로 막는다(#336 · TASK-230 ③) · 포트 계약을 세 상태로 = ADR-019 semver 몫). ①② 는 #171 · #175 에 끝났다 | 첫 실드라이버/실어댑터 착수 전 — 트립와이어 `plugin_inventory.rs` | #104 → #175 |
| **B4** | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| **B5** | TASK-146 모델 상세화(분기 · 동기 DAG · 파라미터 슬롯 · 미션 프리뷰) + PackRef Approved 서버 검증 — 모델이 순차 배열인 동안 그릴 것이 없다 | 작업양식 모델을 순차 배열 밖으로 넓힐 때 | #096 → #111 |
| **B13** | **설비 설치 유닛 2-tier** — SW 쪽은 `SwInstance`(ADR-046)로 해소, 설비 쪽은 같은 형상이 선례 | 설비 설치 유닛 계약이 생길 때 | #089 → #141 |
| **B6** | TASK-139 async 결정론 하네스 | 〔S〕 결정론 조각(SIM-003 · TASK-052 — 가상 시계와 함께) · TASK-056 흡수 (#296 TASK-210 S0 판정: 시뮬레이터 한 대 = 로봇 서버와 같은 스레드 구조라 결정론은 가상 시계가 올 때 함께 온다 · ADR-070 Am.5) | #104 |
| **B7** | TASK-156 로봇↔CAD 프레임 정합(ADR-027) + 후속(무효 정합 품질 강등 · 동적 드리프트 · 3D) | MS-012 착수 시 | #106 |
| **B8** | **PDF 배경 임포트** — Rust 네이티브 렌더러가 없어 pdfium 계열 동봉 = 배포 형상 결정이 선행 | 〔L〕 첫 출시 준비(공개 · 배포 패키지 형상 결정) (#290 ADR-093 재걸기) | #107 → #108 |
| **B10** | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — `storage_path` 가 절대 경로라 루트 이동 = DB 전량 UPDATE(이관 때 상대 경로로) · `storages/rewind/` MCAP(~1.3 MB/h)도 같은 소비자 | 〔L〕 첫 출시 준비(배포 형상 결정) · TASK-211 S5 장시간 운전의 저장 증가 측정이 근거를 보탠다 (#290 ADR-093 재걸기) | #107 → #134 |
| **B12** | **`SyncFleet` 나머지 scope** — ⚡ `world` 해소(#215 · #216 · ADR-039 Am.4). 남은 것 = `equipments`(플릿에 설비 개념) · `policy`(첫 소비자 = TASK-169 현장 옵션(#221) — `InitFleet` 으로 온다. `SyncFleet` 정책 scope 는 운영 중 정책 편집이 생길 때) | scope 별 소비자 도래 시 | #109 → #217 |
| **B14** | **측위 프로파일 구현**(ADR-031 Accepted · 8덩어리: 엔티티 · 로봇 개체 참조 · SE(2) 추정 · 정합 아티팩트 · 제어점 UX · 측위 맵 배포(MS-008) · stale 결선 · 파이프라인 적용). 미루는 이유 = 소비처 없는 화면 · FK 가 먼저 생긴다 | ⓐ 시뮬레이터 측위 오차 모델 도입 또는 ⓑ 첫 실로봇 — 먼저 오는 쪽 | #113 → #115 |
| **B15** | **TASK-134 고급 traffic + TASK-135 재계획**(priority · 예약 lookahead · head-on 회피 · 이동 중 재계획 — RSK-013) · **ADR-020 §2 교통 정책 = 솔루션의 독립 칸**(`TrafficPolicy` 코드 0 · 관제가 `policy_json` 에서 읽는 칸 = `payload_hold` · `order_targets` 뿐 · #291) · **도크 이탈 대기 신호**(#301 Master — ADR-094 에서 로봇이 핸드셰이크 언도킹 단계로 반대 링크를 달려 진입 노드로 나오므로, 뒤로 지나갈 로봇이 있으면 관제가 「잠시 나오지 마라」를 줄 수 있어야 한다) · **도크 앞 양보 규칙 — 현장 관례(#311 Master)**: 도킹하는 동안에도 다른 로봇이 진입 노드 뒤로 지나갈 수 있다 · 도킹 로봇에게 「기다려」를 줄 수 있는 것은 **PIO 단계 N 번째까지**(N 을 정해 둔다 — 어디에 두는 값인지(규약 · 포트 · 현장 옵션)는 착수 때) · 그 뒤(짐을 실은 직후 등)는 도킹 로봇을 세우지 않고 **반대로 뒤로 지나가려는 차량을 기다리게** 한다 · 도크에 붙어 선 로봇과 지나가는 로봇은 승격 검사 `link_fits_two_robots`(진입 링크 ≥ 외접 반지름 × 2)가 막는다(리뷰 2026-10-16 003 D2) · **쉬는 로봇이 구역을 쥠(#328 드릴)**: 구역 안에 서 있기만 한 로봇도 점유라 다시 들어오려는 로봇이 무기한 선다 → **push(ADR-097 · TASK-134 T2) 로 풀림** — 대기 노드가 있을 때만 · 구역 밖 노드에 선 쉬는 로봇은 여전히 몸으로 막는다(노드 · 링크 교통 = TASK-134 Q1) · **교통 대기 자리(#319 TASK-227 S3 에서 옮김)**: 관제는 구역 허가를 기다리게 할 때 서는 자리를 고르지 않는다 — 거부를 받은 틱의 위치에서 바로 `Pause`(`gate_traffic` · 주석 「at the boundary」와 다름 · 링크 중간 · 정지 금지 노드에도 선다) · 재시작 뒤 경로 없음 `Pause` 도 같다 · 멈출 자리(경계 앞 마지막 설 수 있는 노드)를 고르거나 경로를 일부만 내주는 설계 | 〔S · A〕 TASK-210 S3 · TASK-212 피크에서 head-on 데드락이 재현될 때 또는 MS-005 post-MVP 지시(교통 정책 = Master #233 보류) (#290 ADR-093 재걸기) | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(6가지 규칙 공존) — 서버 개명 + `gen:api` + 클라 일괄 | 〔L〕 릴리즈 1.0.0 전 계약 정리 시(= 첫 출시 준비) (#290 ADR-093 재걸기) | #097 → #117 |
| **B18** | **관제 설정(기어) 다이얼로그** — 자리만 예약 · 시안 선행(JIT) | 레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때 | #121 |
| **B21** | 거부 5종을 **원인**(세계 · 로봇 조작)으로 만든다 — 판정자는 ADR-034 로 섰고 원인 쪽은 🔼 TASK-163 · 164 로 승격. 근거 기록 | → TASK-163 · 164 | #123 → #141 |
| **B22** | 🔼 **TASK-214 B2(#291)** — **관제 되감기 배속 라벨** — `1× 2× 4×` 가 sim 배속으로 읽힌다 · 화면 라벨만 | → TASK-214 B2(디자인 회신 36 「재생 속도 라벨」) | #123 |
| **B20** | **알람 발행자 부재** — `AlarmRaised/Cleared/EmergencyTriggered` 런타임 발행자 없음 → 「현재 활성 알람」 불성립. ⚡ 로봇 fault 축(#167~#169 · ADR-054 · 055)이 절반을 세웠다 · ⚡ **#220 ADR-079 가 로봇 쪽 해소 경로** · ⚡ **#221 로봇 쪽 발행자 성립**(카탈로그 51 · 비트맵 · 코드마다 `AlarmRaised` / `AlarmCleared` 한 번 · `d23b9ff7`) → 관제 `AlarmManager` 로 보고는 섰다(`fold_reported_alarms` · ADR-054 — #291 확인 · 옛 문장 「남은 것 = AlarmManager 로 보고」는 낡았다) · 남은 것 = **로봇 새 알람 코드의 콘솔 번역 · 관제 `probe-alarm` 대응**(#247 Pulse): `SAFETY_FIELD_HW_PROTECTIVE` · `SAFETY_FIELD_SW_PROTECTIVE` · `SAFETY_FIELD_WARNING_1` ~ `_4` · `SAFETY_FIELD_SET_UNCONFIRMED` · `SAFETY_FIELD_OVERSPEED` · `SAFETY_SCANNER_COMM_LOSS` · `BRAKE_CONTROLLER_COMM_LOSS`(P7) · `SAFETY_SPEED_MONITOR_TRIP` · `OPERATING_SWITCH_COMM_LOSS`(#249 Pulse · #258 에 목록 누락 발견) · `CONTACTOR_MAIN_OPEN`(#254 Pulse · 안내 「리셋 버튼을 눌러 주 컨택터를 붙여 주세요」 — 계약에 조치 칸이 없어 ADR-079 D2 · D5 의 카탈로그 「조치」와 함께) · `INDICATOR_COMM_LOSS`(#254 Pulse · 안내 「표시등이 응답하지 않아 출발 경고를 낼 수 없습니다」) · `PIO_TIMEOUT`(#257 Pulse · 안내 「설비와의 이적재 신호 교환이 실패했습니다 — 태스크가 끝났고 실패를 보고했습니다」) · `PIO_TRANSFER_FAULT`(「이적재 중 설비 신호가 끊기거나 실패했습니다 — 짐을 확인하고 정리한 뒤 리셋하세요」) · `PIO_DEVICE_COMM_LOSS`(「PIO 모듈이 응답하지 않습니다」) · `HOST_MEMORY_CAUTION` · `_WARNING` · `_DANGER`(#284 Pulse `01991633` · System 범주 · ADR-079 Am.9 — 호스트 메모리 · 스왑 · 압력 등급) · `IMU_COMM_LOSS`(#309 Pulse `0e2bd94b` · Warning · Communication · 안내 「IMU 가 응답하지 않습니다 — 위치 찾기가 IMU 없이 돕니다」) · `PAYLOAD_ABSENT_AT_PORT`(#313 Pulse `9b466b6b` · Warning · Payload · 신호 없는 받기에서 포트에 짐 없음 · 해제 = 진입 노드에 섬) · `EQUIPMENT_PAUSED`(#313 Pulse `54a593b5` · Caution · Payload · 설비 pause 동안 · 상한 300 s 를 넘으면 단계 타임아웃) — 둘 다 TASK-222 S5 번역 몫(54 개) · `SAFETY_SELF_TEST_FAILED`(#316 Pulse `641449d0` · Critical · SafetySensor · 안전 스캐너 · 안전 컨트롤러의 자체 시험 실패 · 안내 「안전 스캐너(또는 안전 컨트롤러)가 자체 시험 실패를 보고했습니다 — 장치를 점검한 뒤 시스템 리셋하세요」 · TASK-206 S5 번역 몫) · `BRAKE_REENGAGE_UNCONFIRMED`(#315 Pulse `422cc5c9` · Warning · Drive · 부팅 브레이크 재체결 시험을 하지 못함 · 안내 「부팅 때 브레이크 재체결 시험을 하지 못했습니다 — 첫 출발 · 정지에서 확인되면 사라집니다」 · 해제 = 첫 출발 · 정지의 풀림 → 체결 · TASK-206 S5 번역 몫) · `CONTACTOR_OPEN_UNCONFIRMED`(#318 Pulse `fc992b47` · Warning · Power · 충전 뒤 컨택터 점검에서 보조 접점 응답 없음 · 안내 「충전 뒤 점검에서 충전 컨택터가 열렸는지 확인하지 못했습니다(보조 접점 응답 없음). 일은 계속합니다 — 컨택터 보조 접점 배선을 점검하세요」(#319 Pulse `e45b5523` — 원인에 「또는 컨택터 뱅크 통신이 끊겼다」를 덧붙인다: 점검 중 뱅크가 침묵해도 미확인) · 해제 = 다음 점검 합격 · TASK-225 번역 몫) · `CONTACTOR_AUX_FEEDBACK_MISMATCH` 안내에 덧붙임(#318) 「충전 뒤 점검 실패면 로봇은 충전기 위에 남는다 · 사람 리셋」 · ⚠ **#310 확인: 콘솔은 로봇 알람 코드(대문자)를 하나도 번역하지 않는다** — `alarm.message.*` 는 관제 코드뿐이고 로봇 코드는 서버 영문 문장으로 보인다(`alarmText.ts` 대체 문장). 위 목록 밖의 카탈로그 코드(`TRANSFER_LOAD_MISMATCH` · `PAYLOAD_SENSOR_COMM_LOSS` 등)도 같은 처지라, 착수 때는 목록이 아니라 `core/probe-robot/src/alarm.rs` 카탈로그 전체를 기준으로 센다 | 시뮬레이터 고장 시나리오 또는 첫 실어댑터(B2) | #122 |
| **B23** | **JWT 검증 3중복**(Solution · Fleet · order-sim) → 공용 크레이트 — 검증기 코어만 | 네 번째 소비자 또는 비대칭 키 전환 | #124 |
| **B24-원안** | 낱말은 B24 로 「작업양식」 확정 · 남은 것 = 발행 모드 B 가 `JobTemplate` 배선을 세울 때 화면 두 곳 동시 정합 | 발행 모드 B(②-b2) 착수 시 | #124 |
| **B27** | **현장 발원 오더** — `OrderSource` 를 브랜드가 아니라 계층(상위 / 관제 · 사람 / 현장 단말 · 로봇 UI / 시뮬)으로 재설계 + 호출형 오더 + 사람 게이트 인계 미션(ADR-035 L2h) | 〔P〕 발행 모드 축(②-b2) 착수 또는 Master 지시 · 사람 게이트 인계 = Master 현장 확인 (#290 ADR-093 재걸기) | #125 |
| **B28** | **동적 로봇 편입 경로 하나 + 입구 셋**(발견 · 수동 추가 · 위임) — 제어 가능 집합(자동 갱신 · 단일 저자) · 인계 3상(예고 → 로봇이 쥔다 → 도착 보고로 권한 이전 · 끊긴 구간 작업을 로봇에 실어 보냄) · 가용성 어휘(연결 안 됨 / 위임 중 / 정비 중) · 매퍼는 한 다리만 확약(여러 다리 한 order). ⚠ 위임 로봇이 든 오더 · 미션의 소유 = **Master 미결** · **#228: 크로스맵 임무(솔루션 사이의 임무)의 실행 경로가 이것이다** — 솔루션 = 배경 하나 · 솔루션마다 관제(ADR-082 D8) | 〔P · S〕 크로스맵 임무 착수(Master 지시) — 검증 = TASK-210 S2 뒤 관제 짝 둘 시나리오 (#290 ADR-093 재걸기) | #127 → #228 |
| **B31** | **인증서 만료 감시** — ⓐ 기동 경고는 해소(#130). 잔여 = ⓑ 관제/헬스 표면 노출 · ⓒ 회전 절차 + 무중단 재적재 | 〔S · L〕 ⓑ · ⓒ 무중단 재적재 = TASK-211 S5 · S6 · ⓒ 회전 절차 문서 = 첫 출시 준비 · 개발 인증서 397일 만료 · 첫 실물 현장 중 먼저 (#290 ADR-093 재걸기) | #129 → #130 |
| **B29** | **제품 보안 규제 대응** — ①(취약점 절차 + SBOM · ADR-040) ②(TLS + mTLS · ADR-041) 완료. 남은 것 = ③ 62443-4-2 인증 · C6 기계류 변조 증거 로그(Fleet 개입 감사) · C3 보안 업데이트 경로(MS-008) · 보안 연락처(HC-2026-08-02-001 · 공개 전환이 함께 푼다). 조사 = [docs/security/](../../docs/security/) · 절차 = [vulnerability_management.md](../04_implementation/vulnerability_management.md) · **서명 키 보관 · 교체 운영 절차 문서**(TASK-149 잔여 #291 — 도구 `solution-sign-package` 는 있다 · 회전 = `OTA_PUBLIC_KEY` 쉼표 목록) | 〔L〕 첫 출시 준비 · 인증 준비 중 먼저 — C3 업데이트 경로 동작은 TASK-211 S6(F) · C6 감사 로그 = 옛 TASK-053 File SSOT 자리(#290) (#290 ADR-093 재걸기) | #128 → #136 |
| **B26** | 🔼 **TASK-230(#321 — Master 「운반물 타입 · 무게 · 형상 · 있을 때와 없을 때 · 최적화된 속도」 · TASK-226 곡선 속도에서)** — **운반물 소재 — 남은 것 = 모션 프로파일(3-b) · 짐 성질 태그**(ADR-035 ⑦-c · ⑨ — 운반물 모델의 선언이 있어야 켜진다). #291 재논의 끝: 사다리 배선 · 정책 축 · 근거 보고 · 불일치율 · PROP-007 ④ = 🔼 TASK-217 · **신원 축 = 🔼 TASK-218 · 다중 적재 = 🔼 TASK-219**(Master 「요구가 많아 꼭 해야 해」 — 보류 철회) · 확인 놓기 = ADR-035 Am.3 | 〔S〕 운반물 모델에 적재 프로파일 · 성질 태그 칸이 생길 때(TASK-201 기준정보와 함께 볼 것) | #125 → #216 |
| **B25-원안** | `OrderStatus.linked_mission_ids` 를 Fleet 이 빈 벡터로 채운다 — 상위가 부분 완료 뒤 남은 구간을 되물을 수 없다 | `PartiallyCompleted` 가 실제로 생기거나 상위가 미션 단위 조회를 요구할 때 | #125 |
| **B33** | **라이브 솔루션에서 시뮬레이션 발행 차단** — ⓐ order-sim `SyncSimulation`(ADR-043) 성립 · 트리거 축은 ADR-070 · TASK-181 로 갔다. 남은 것 = 라이브 발행 차단 자체 — 대체 경로(관제 수동 발행 · B27)가 먼저 | 〔L〕 관제 수동 발행(B27) 또는 첫 출시 준비 — 리허설 현장(ADR-093 D6)은 상위 입구를 써서 부딪히지 않는다 (#290 ADR-093 재걸기) | #131 → #197 |
| **B34** | **권한 전체 표** — 모델은 #142 확정(4단계 전순서 · 구현 정렬 완료). 남은 것 = 전 기능이 동작할 때의 전체 권한 표 | 개발 막바지(Master #131) | #131 → #142 |
| **B32** | **`CancelOrder` 가 모르는 오더도 202** — ADR-034 「큐에 넣음 = 수용」의 귀결. 실 MES 가 붙으면 오타 id 취소가 성공으로 보인다 | 〔S · G〕 TASK-212 S3 상위 오동작 주입(없는 id 취소) (#290 ADR-093 재걸기) | #131 |
| **B38** | **라이브 WS 프레임 경량화** — 오더 · 미션 행 전체를 집계 카운터로(소비처 0곳 확인) | 라이브 WS 가 병목이 되거나 프레임 계약을 여는 작업 | #134 |
| **B39** | **발행 자산 고아 회수 없음** — janitor 는 staging 만. 후보 = DB 기준 sweep · 부모 디렉터리 동반 회수 · E2E 디스크 delta 게이트 · **짐 기억 원장 행 보존 정리**(TASK-205 잔여 #291 — `ledger.robot_payload` 를 지우는 코드 없음 · 로봇마다 마지막 행은 남겨야 복원이 선다 · 주문 보존 정리 `prune_finished` 와 같은 보존 기간) · **관제 원장 `db_promotions` · `db_rejoins` 걷기**(TASK-197 §6-b 트리거 주인 없음 · #291) | 〔S · D〕 TASK-211 S5 장시간 운전 착수(디스크 증가 측정을 판정에 넣는다) (#290 ADR-093 재걸기) | #136 |
| **B40** | **콘솔 경고 2건** — 관제 알람 스트립 React 중복 키(B20 실데이터에서 물린다) · `<h2>` 안 `<h6>` | 관제 손질 라운드 또는 B20 | #137 |
| **B41** | **플러그인 경계 = 라이선스 효력**(ADR-045) — 지금은 전부 정적 링크라 회색지대 없음. 남은 결정 = 제3자 어댑터에 out-of-process 를 열 것인가 · 직무발명 경계 문서화(Master) | B2 첫 실어댑터 착수 시 | #138 → #139 |
| **B42** | **icon-map §9** — 네 화면의 MUI 아이콘 이름은 구현이 고른 것(디자인 확정 대기) | 디자인 회신 | #138 |
| **B43** | **agent 도커화**(시뮬레이터마다 하나) — #147 검증용 Dockerfile 실측: mDNS 가 NAT 를 못 넘는다(발견 한 갈래 상실) · 컨테이너 호스트명 = id(이름 출처 결정) | 별도 논의 후(Master) | #143 → #147 |
| **B45** | **호스트 1급화** — 결속이 설치본마다 따로 서서 같은 호스트의 두 설치본이 다른 로봇을 가리킬 수 있다(200대 현장 = 400+ 설치본). 지금은 화면 처방으로 기회를 줄인다 | 호스트 단위 조작 요구 (#296 TASK-210 S0 판정: 시뮬레이터는 설치본 하나가 N 대라 B45 를 키우지 않는다 — 「TASK-210 S0」 트리거만 걷음) | #145 |
| **B49** | **설비 종류는 열고**(7종 닫힌 어휘 → 라벨) **판정은 능력이 든다**(입출력 수 · 버퍼 수 = `Capacity` 층) — 종류 판정은 `serve.rs` CHARGER 비교 두 줄뿐 | 설비 연동 첫 실물 또는 B50 과 함께 | #146 |
| **B50** | **작업이 설비를 이름으로만 안다** — `TaskBinding{node, zone, equipment_id, payload, slot}` 미구현(`Task.target: Option<String>`) · `StepKind` 와 한 몸 | 〔S〕 세계 설비(TASK-210 D7 · TASK-211 시나리오 실행기) 또는 설비 어댑터 첫 실물 (#296 TASK-210 S0 판정: S1 tracer 는 지금 결속(이름)으로 선다) | #146 |
| **B53** | **Circuit Breaker 로 뺀 로봇을 화면이 모른다**(`TaskFailed` 3회 → 할당 제외 · 로스터 흔적 0) — `Offline` 에 접지 말고 알람 축의 등급 조건으로 | B20 설계 시 | #150 |
| **B54** | **VDA5050 connection(LWT) 소비자 0** — 끊김과 미보고를 못 가른다 | 첫 실어댑터(B2) | #150 |
| **B57** | **로그인 서버측 스로틀**(IP · 사용자명 실패 빈도 → 429) — 사용자 열거 방지 | 〔L〕 첫 출시 준비(보안 경화) 또는 인터넷 노출 결정 (#290 ADR-093 재걸기) | #190 |
| **B58** | **끄는 순간 진행 중 오더 즉시 재계획** + 꺼짐 사유 · 예약 종료 시각 | 〔S · E〕 TASK-211 S3 운영자 대본에 「운영 중 끄기」를 넣을 때 (#290 ADR-093 재걸기) | #194 |
| **B60** | **비교 · 배포 · 관제 규칙 한 묶음 재검토** — AI 는 개별 제안을 올리지 않는다 | Master 「보자」(기본 기능 완료 시점) | #198 |
| **B64** | **접속 주소 계약**(TASK-186 S3 · ADR-073 결정 4 · 5) — 주소를 읽는 곳 = 주행 뷰(클라이언트 → 로봇 서버 WebSocket) 하나 · 로봇 서버에 바깥 리스너 없음 | 주행 뷰(TASK-061) 착수 때 함께 (#296 TASK-210 D8 · ADR-070 Am.5 — 그 전 #291 = 🔼 TASK-210 S0) | #201 |
| **B71** | **mDNS 후보 주소를 아무거나 집는다**(링크-로컬 + 존 id 가 원장에 실림) — 선호 순서 · 여럿 표기 | 〔S · C〕 다호스트 드릴(TASK-211 S2) 착수 또는 B43 — 링크-로컬 · NIC 여럿은 〔R〕 실 네트워크 (#290 ADR-093 재걸기) | #207 |
| **B76** | **TASK-189 Master 디자인 검수** — TASK-189(S1 · S2 · S3 · 리뷰 R1~R26)는 #213 에 닫혔다. Master 가 화면을 보고 미진한 점을 한 번에 넘기면 그 세션이 반영한다. 함께 이월 = 잔차 §F 「남김」 셋: 편집기 브라우저 「뒤로」 막기(data router 전환) · 작업양식 스텝 「동작」 콤보(동작 카탈로그 필요) · 벨 배지는 관제 화면 밖에서 0. 근거 = [TASK-189_residuals.md](../04_implementation/tasks/TASK-189_residuals.md) §F | Master 검수 목록 전달 | #213 |
| **B77** | **supervisor 가 joystick · attachment · device 스레드의 heartbeat 를 보지 않는다** — `core/probe-runtime/src/process.rs` 는 Safety · Control 둘만 등록한다. 나머지 스레드는 supervisor 기동 뒤에 spawn 되어 등록할 경로가 없다(설계 사안: 늦게 붙는 스레드의 등록 API 또는 기동 순서 변경) | 실 장치 스레드 멈춤 사고 또는 robot 서버 안전 경화 | #213 |
| **B78** | **PDH(Windows 디스크 I/O) 첫 유효 표본을 한 번 더 버린다** — `core/probe-system/src/io_backend.rs` 의 `try_new` 가 이미 한 번 수집해 두는데 `sample()` 이 `warmed` 로 두 번째 표본까지 버린다. 첫 I/O 수치가 한 주기 늦을 뿐 값은 맞다 | probe-system 을 다시 만질 때 | #213 |
| **B80** | **hierarchical-mppi 참조 크레이트의 설계 결함 셋**(소비자 0 · 기본 모델 navigation = stub 이라 실행 영향 없음) — ① U턴 필렛(175°–180°)의 중심이 접점에서 r√2 떨어져 호가 끝점을 지나지 않고 거의 한 바퀴를 돈다(`smoother.rs` · 기하 재정의 필요) ② `TwirlingCost` · `ConstraintCost` 가 제어 벡터의 축 뜻을 모른다(DoubleSteer `ω_rear` 만 회전으로 봄 · Mecanum `vy` 를 각속도로 봄 → CostContext 에 kinematics 필요). A* 방향 벌점 근사는 문서화된 절충이라 제외 | 이 크레이트를 로봇 모델에 처음 조립할 때 | #213 |
| **B81** | **reflector 검출의 저역 필터가 가장자리 빔에 배경 거리를 섞는다** — 기본값 `low_pass_filter: true` 에서 반사판 가장자리 빔이 뒤 배경(20 m)과 평균되어 거리가 크게 부푼다(합성 스캔에서 약 8.75 m). 지금은 런타임이 스캔을 넣지 않아(`control_thread.rs` `scan: None`) 무증상 — 실 스캐너 데이터로 편향이 문제인지 확인 | 스캐너 배선 시 | #213 |
| **B83** | **Fleet 견고성 묶음(실 로봇 · VDA5050 전)** — ① 충전 `Releasing` · `Charging` 단계에 워치독 없음(보고가 끊긴 로봇이 충전기를 붙든다) ② 이벤트 큐가 차면 종료 이벤트도 버려질 수 있다(#213 에 경고 로그만 추가 — 우선순위 정책 필요) ③ 로봇이 막힌 동안 밀린 dispatch 가 복귀 때 한꺼번에 도착(오래된 보고 판정 · MQTT LWT 없음) ④ localize 안 된 로봇도 SW 업데이트 service point 가 (0,0) 근처로 해소(거부 · 보류와 사유 코드 선택) ⑤ stub 로봇은 SW 업데이트 hold 태스크를 3~4 s 뒤 스스로 끝내 Solution 설치 완료 보고 전에 풀린다 | 실 로봇 · VDA5050 연결 전 또는 TASK-052 | #213 |
| **B86** | **Solution API 일관성 둘** — ① sw_instances 의 관측 쓰기(15초 헬스 · host-info)가 낙관적 동시성 토큰(`updated_at`)을 올린다 — 콘솔이 If-Match 를 쓰기 시작하면 가짜 412 ② 참조 중인 삭제가 대부분 사전 카운트로 409 인데 FK 에 맡긴 곳(`sw_releases` 삭제 등)은 23503 → 422. 결정 = 관측 칸을 토큰에서 분리 · 참조 중 삭제 409 통일 | 〔L〕 콘솔 ETag 도입 또는 첫 출시 준비(API 외부 공개) (#290 ADR-093 재걸기) | #213 |
| **B87** | **에이전트 발견 승인의 「버전」이 아무 패키지 릴리즈나 받는다** — 콤보는 `/sw-releases` 전체(모든 패키지 · 최신 100건)를 보이고, 서버 approve(`agent_discovery.rs`)도 `release_id` 로 산출물만 찾을 뿐 그것이 agent 패키지인지 보지 않는다. 코드 어디에도 「agent 패키지」를 가리키는 이름 상수 · 속성이 없다(`target_device_type` 은 자유 글). 결정 = agent 패키지를 식별하는 기준(이름 상수 또는 패키지 속성) → 클라 필터 + 서버 검증 | 〔S · F〕 TASK-210 S2(에이전트 설치본으로 시뮬레이터 기동) 또는 TASK-211 S6 운영 중 OTA 시나리오 착수 (#290 ADR-093 재걸기) | #214 |
| **B88** | **편집기가 오버레이 항목의 모르는 키를 저장 때 버린다** — 봉투의 모르는 키는 `preserved` 로 보존하지만 `parsePort` · `parseNode` · `parseLink` 는 아는 필드만 골라 새 객체를 만든다. 지금 버려지는 소비자 키는 포트 `workspace` 하나(`world_ir.rs` `PORT_KEYS`)이고 읽는 코드가 없어 실손실은 없다. 결정 = 항목 단위 passthrough 를 둘지 | API 로 항목 필드를 넣는 소비자가 생기거나 `workspace` 를 쓰기 시작할 때 — #319 확인: 첫 소비자 = TASK-220 S1 생성기(곡선 링크 `x_arc` 등 · 아직 없음) · 사전조사의 「도래」는 이르다 → 생성기 착수 때 함께 | #214 |
| **B89** | **재스케줄링(미션 스위칭)** — 오더를 받은 뒤 급한 업무가 끼어들면, 주로 **운반물이 없는 로봇**을 대상으로 목적지 변경 · 작업 교체 · 로봇끼리 작업 맞바꾸기를 해서 작업 효율을 높인다(Master #215). Fleet 내부 `submit_mission` · `cancel_mission` 위에 스케줄러가 얹는다. 외부 입구는 오더 하나라서 gRPC `SubmitMission` 은 걷는다(PROP-003 D5). 이웃 항목 = B15(경로 재계획) · B58(끄는 순간 재계획) | 〔S · A〕 TASK-210 S3 + TASK-212 피크에서 효율 저하가 측정될 때 또는 스케줄러 고도화 착수(B15 · TASK-135 와 함께) (#290 ADR-093 재걸기) | #215 |
| **B91** | **드라이런(전환 없이 승격 게이트만 판정)** — 지금은 기존 라이브를 멈춰야 승격할 수 있어, 멈춘 뒤 게이트가 실패하면 정지 시간만 생긴다(제조 현장의 드라이런 관행 · Master #243). ADR-071(#198)이 기각한 대안 「검증 전용 엔드포인트」를 이 새 근거로 다시 연다 — 착수 때 ADR-071 개정. 판정 함수 `evaluate_gate` 는 이미 따로 있다 | 〔S · F〕 TASK-211 S6 리허설 현장 · 라이브 교체 시나리오 착수(B92 와 함께) (#290 ADR-093 재걸기) | #243 |
| **B92** | **무중단 라이브 전환** — 지금은 기존 라이브 정지 → 승격 → 시작이라 정지 구간이 생긴다(`switch_live` 409 「stop it before switching live」). ADR-020 §후속 「돌고 있는 fleet 의 원자적 런타임 전환(진행 미션 드레인 · 재경로 · 교통 규칙 교체)은 Fleet 서버(MS-005) 영역」이 근거인데 이월 · Task 에 없었다(Master #243 「추가 설계되어 반영되어야」) | 〔S · F〕 TASK-211 S6 리허설 현장 · 라이브 교체 시나리오 착수(정지 시간 측정) (#290 ADR-093 재걸기) | #243 |
| **B94** | **관제 원장 연결 반납의 기한 없는 왕복 1회**(리뷰 001 R4 · Master #247 「패치하지 않음」) — sqlx 0.8 은 우리 `after_release` ping(5 s 기한) 뒤 반납 전에 기한 없는 ping 을 한 번 더 한다 · 공개 설정으로 못 막는다. 그 순간 DB 나 그 연결의 통로만 침묵하면 연결 하나(5 개 중)가 DB 가 답할 때까지 · 끝내 안 답하면 OS 재전송 한도(Linux 기본 약 15 분 `net.ipv4.tcp_retries2`)까지 풀로 못 돌아온다 — 관제는 멈추지 않고 나머지 넷으로 돈다 · 다섯 모두 묶이면 원장 장애 알람 + 접수 거절(유실 아님). 원인보다 오래가는 경우 = DB 이중화 전환 · 방화벽 상태 소실처럼 그 연결 통로만 끊길 때. 패치(`[patch.crates-io]` sqlx-core 사본)는 사본 상시 유지 비용으로 기각 · 주석 = `ledger.rs` `pool_options` | 〔L〕 ⓐ sqlx 를 올릴 때 — 반납 경로가 바뀌었는지 다시 본다 ⓑ R9 배포 문서(B113) 작성 때 — `tcp_retries2` 를 낮출지 정한다 · 통로만 끊김 재현 = TASK-211 S2(C) (#290 ADR-093 재걸기) | #247 |
| **B95** | **콘솔에서 로봇 운영 스위치(자동 / 수동)를 돌리는 길** — 로봇 쪽은 운영 스위치가 모드를 정하고 자동을 끄면 경로 위에 멈춘다(Pulse `c895842c` · `c917416e` · ADR-018 개정). 콘솔에서 소프트웨어 스위치로 돌리려면 관제 ↔ 로봇 계약(명령 · 응답 · 권한)이 필요하다 = 메인 몫 | 콘솔에서 로봇 모드를 바꾸는 요구가 생길 때 | #247 |
| **B96** | **EtherCAT 실장 — ethercrab 어댑터 + 버스 주기 지터 드릴 · B 코어 실측**(Pulse #250 · TASK-195 P7) — 필드버스 마스터 기반(전용 버스 스레드 · 실시간 등급 · B 코어 · 슬레이브 계약 · 스텁 버스)과 ADR-006 개정(공유 장치 갱신 주기 = 필드버스 마스터의 일)은 섰다. 실 마스터는 순수 Rust(ethercrab)로 정했고 의존성에는 아직 넣지 않았다(`Cargo.lock` 무변경) · **P8 꼬리**(sudo 없는 추적 · 주행 부하 측정 — TASK-195 Done #291) · **ADR-078 ⑥ CANopen 버스 마스터**(P7 문장뿐 · TASK-111 은 모터 포트 · #291) | EtherCAT 시험 장비 도착 | #247 |
| **B97** | **서보 유지 옵션** — 짧은 정지에 브레이크를 체결하지 않고 서보로 버틴다. IMU 가 수평일 때만 자동 · 판단할 수 없으면 체결 · 엔코더가 움직이면 체결(ADR-079 Am.4 · Pulse #251). 지금은 선 동안 언제나 체결이다 · **IMU 조건은 섰다**(Pulse #309 `0e2bd94b` · merge `64c5fccc` #310) — 남은 입력 = 바퀴 엔코더(오도메트리가 지령 속도라 「유지 중 엔코더가 움직이면 체결」을 볼 수 없다) | **구동기 포트(엔코더 피드백) 결선 — B96 EtherCAT 실장**(승인 문구의 「P7」 잔여 = B96)(#309 Master 「B97 권고 승인」 — 옛 트리거 「IMU 를 런타임에 연결할 때」 도래 → 열지 않음) | #252 → #309 |
| **B98** | **수동 밀기** — 물리 스위치의 정비 위치에서 브레이크를 풀어 사람이 로봇을 민다. 로봇에서만 · E-Stop 만 막는다(ADR-079 Am.4 · Pulse #251) · **ADR-085 §#270 ③ 로봇 MMI 사람 취소를 관제에 알리는 길 · 로봇 쪽 접점이 나가는 모델의 동작 표지**(같은 트리거 · #291) | 로봇에서 사람이 누르는 입력(버튼 · 로봇 화면)이 생길 때 | #252 |
| **B99** | 🔼 **TASK-213(#290)** — **시뮬레이션 실험 기능** — 가상 장치에 원인을 주입(E-Stop 누름 · 필드 침범 · 브레이크 고장 · BMS 이상)하고 「고치는」 조작(Master 「시뮬레이션에서는 이런걸 실험 기능으로 만들어야 하고, 물리적 원인이라면 고쳐줘야함」 · Pulse #251). 가상 장치는 섰고 주입 입구가 없다. 계약(시뮬레이터 조작 포트)은 메인 몫 | → TASK-213 | #252 |
| **B100** | **출발 경고 시간을 콘솔 · Solution 에서 바꾸기** — 지금 `[start_warning]`(`standstill_s` · `warning_s`)은 로봇 모델 설정 파일뿐(ADR-079 Am.6 · Pulse #254). 화면에서 바꾸려면 관제 ↔ 로봇 설정 계약이 필요하다 | 〔P〕 관제 ↔ 로봇 설정 계약 착수(B95 · B101 과 함께) 또는 Master 지시 · 경고 시간 = Master 현장 확인 (#290 ADR-093 재걸기) | #253 |
| **B101** | ⚡ **부분 해소 — 링크 자세 · 회전 허용 · 정밀 = TASK-221 Done(#310) · 링크 속도 상한이 로봇 구간까지 = TASK-227 S2 Done(#319 Pulse `80dd42bd`)** · **남은 것 = SW 프로텍션 정지 뒤 자동 재개 금지 · 방향별 감지 거리**(같은 링크 속성 묶음 · 트리거 그대로 — #319 확인: 링크 속성이 로봇까지 가는 길은 꾸러미(ADR-087)로 이미 있고 로봇이 구간마다 읽는다(`layout_store::leg_of`) · 남은 둘은 새 링크 칸(`probe-world` · 편집기 · IR · 꾸러미 형식)이 먼저라 「링크 속성 계약 착수」는 아직 도래하지 않음) · 이력: TASK-221 · ADR-094 D3 흡수(#301) — 링크 자세 · 회전 허용 · 정밀이 모든 도킹의 선행이 되어 이월에서 꺼냄(「SW 프로텍션 뒤 자동 재개 금지」 · 방향별 감지 거리 칸은 같은 링크 속성 묶음에 얹을 자리로 남음). 원문 = **피할 공간이 없는 구역에서 안전 필드 정지 뒤 자동 재개 금지**(링크 속성 자리 — ADR-089 D6 이 같은 칸에 자세 · 회전 허용을 더한다) — 지도 링크 속성(구역별)으로 「SW 프로텍션 정지 뒤 3 s 자동 재개」를 막는다(Pulse #254). 지도 계약(`probe-world` · 편집기 · IR) + 관제 ↔ 로봇 전달 · 링크 속성 「방향별 스캐너 감지 거리」(#252 요청 8)와 같은 자리 · **ADR-079 Am.2 링크 속성 「방향별 감지 거리」가 필드 세트를 덮음**(같은 칸 · #291) | 〔S · B〕 TASK-213 필드 침범 주입 + 좁은 통로 지도 시나리오 또는 링크 속성 계약 착수 · 필요 여부 = Master 현장 확인 (#290 ADR-093 재걸기) | #253 |
| **B103** | 🔼 **TASK-201 S3 흡수(ADR-086 D4)** — **첫 할당이 미션 전체의 「짐 다루기」를 보지 않는다** — 단계 없는 운반 주문은 입구 · 첫 이동 모두 `navigation` 만 → 짐을 못 다루는 로봇이 미션을 잡으면 받기가 그 로봇에 고정 · 디스패치된다(`allocate_pinned` 는 능력을 다시 보지 않음). PIO 능력은 #260 에 미션 단위로 막았다(`mission_pio`). 고치면 일반 로봇 운반 시험 · 데모가 넓게 바뀐다 → B104 설계안과 함께 | B104 설계안 또는 Master 판단 | #260 |
| **B104** | 🔼 **TASK-201 · ADR-086(#261 Accepted)** — 로봇 ↔ 운반물 참조 설계안. 근거 기록 = [B104_robot_payload_reference_design.md](../04_implementation/tasks/B104_robot_payload_reference_design.md) | → TASK-201 | #260 → #261 |
| **B105** | **갈래 단계별 시한 덮어쓰기** — 지금 `timeout_overrides` 의 공통 단계 뒤 번호는 모든 갈래의 같은 자리에 적용되고 편집기는 공통 단계만 다룬다(ADR-085 #260 N4 보강). 양방향 규약의 설비 응답 단계는 갈래 안에 있어 지금은 덮어쓸 수 없다 | 〔P〕 디자인 36 편집기 구현 때 또는 Master 지시 · 설비 응답 시간 = Master 현장 확인 (#290 ADR-093 재걸기) | #260 |
| **B106** | **보류 재개가 무엇을 다시 할지 가르지 않는다** — `run_again` 은 끝나지 않은 태스크를 모두 `Pending` 으로 되돌려 **실패한 받기 · 놓기 단계를 그대로 다시 실행**한다. 그래서 받기 뒤 실패로 짐이 로봇에 있으면 재개가 받기를 다시 하고(짐 실은 로봇이 내주는 설비로 도킹), 이재 뒤 실패로 도킹한 채 멈춘 로봇에도 다음 이동이 간다. #261 N4 는 센서 근거(L1) 보류도 자동 재개하지 않게 두었다(기본 L2 = 사람 확인). **최저 등급 L3 현장은 지금도 받기 단계의 「모름」 보류를 자동 재개한다**(기존 동작) | 〔S · B · E〕 TASK-213 에 이재 중 설비 실패 주입이 생길 때 또는 재개 화면 손질 · 올바른 재개 = Master 현장 확인 (#290 ADR-093 재걸기) | #261 |
| **B107** | **N4 설비 사유 후속** — ① 원장의 주문 요약 칸(`ledger.orders` · 끝 집계)에 설비 사유가 없다(보고 원문 `order_events.body` 에는 실려 스트림 재개에도 나간다) ② 보류됐다가 사람이 정리한 주문의 끝 보고엔 설비 사유가 없다 ③ 핸드셰이크 정상 끝 = ADR-035 L2 증거(D9)를 판정에 아직 쓰지 않는다(다음 다리 실패 보류의 근거가 L3) ④ order-sim 화면은 새 칸을 보이지 않는다 | 〔P〕 B106 과 함께 또는 Master 지시 · ④ order-sim 표시 = TASK-212 S4 (#290 ADR-093 재걸기) | #261 |
| **B108** | **로봇 감지 장애물 공유** — 로봇이 실시간으로 감지한 장애물 · 사람을 「나로부터 어느 위치에 무엇이」로 관제에 보내고, 관제가 모은 것을 로봇들에 나눈다(Master #263 개념). ADR-087 D8 이 미리 정한 것 = 꾸러미 · 해시 밖의 흐름 · 좌표 = 지도의 CAD 기준 프레임 + `{map, hash}` 참조 · 경로를 바꾸는 판단 = 관제(B15) · 참고 정보이며 안전 스캐너를 대신하지 않음. 그 기능의 ADR 이 정할 것 = 전송(브로커가 로봇을 자기 토픽에 가둬 방송 토픽 불가 → 관제가 로봇마다 · 관련 있는 것만 고르기) · 빈도 · 무선 대역(P7) · 감지 시각 · 수명(P6 · ADR-080) | Master 지시 또는 실로봇 관제 링크(TASK-202 · Pulse) 완성 | #263 |
| **B109** | **배터리 교체 장치(교체 방식 보급)** — 충전 대신 배터리를 바꾸는 모델(Master #271 「나중에 고려해야 된다는 걸 잊지 말아줘」). 있는 것 = 도메인 `ReplenishmentType`(Charge / BatterySwap · `domain_model.md`) · 설비 타입 `SwapStation`(`spare_batteries`) · 승격 게이트 `battery_swap_enough`(ADR-075 · 모델 `runtime_min` · `charge_time_min`). 빈 것 = 관제 에너지 흐름(교체 장치 고르기 · 보내기 · 교체 핸드셰이크 · 교체 중 취소 · 끝맺음)이 충전 전용(`ChargeAssignment` · `charge` 태스크) | ⚡ **ⓐ 해소(#273)** — 계약 = 설비 블록의 「방향 없음」 + 태스크 종류 · 충전 전용 칸 없음 → 교체도 같은 블록에 자기 종류로 실을 수 있다(ADR-085 §#273). 남은 것 = ⓑ 교체 장치 첫 현장 · 모델 도입 · **배터리 추적(#284 Master 승인 · TASK-207 Q6)** = 로봇은 「배터리 X 가 꽂혀 있던 구간」 · 교체 장치는 「배터리 X 를 충전한 구간」을 기록하고 Solution 이 배터리마다 취합 · 알아보기 = BMS 시리얼 또는 교체 핸드셰이크(교체 현장의 요구 조건) · **#290 ADR-093 재걸기** = 〔P · S〕 관제 교체 흐름은 교체 방식 모델 도입(Master 지시) · 검증 = TASK-210 가상 교체 장치 / 〔R〕 BMS 시리얼 · 교체 핸드셰이크 = 교체 장치 첫 실물(공개 뒤 포함) | #271 → #284 |
| **B110** | **시험 · 관측 라이브러리 (Sage 추천 #288)** — ① `proptest`(시험 의존성만) + `petgraph`(이미 `Cargo.lock` 에 간접 · 시험용 기준 구현): 첫 대상 = `probe-world` 경로 계산(A* ↔ Dijkstra 최단 비용) → `probe-net` 접속 규칙(거절 · 무응답 · 조회 지연 조합에서 전체 기한) → 세션 · 세대 · 취소 규칙 ② `metrics` + Prometheus exporter = **보류** — `tech_stack.md` 는 관측을 OpenTelemetry + Prometheus 로 정했다 → 관측 작업 착수 때 둘 중 하나를 결정 항목으로 ③ `tokio-util` `CancellationToken` · `TaskTracker` = 들이지 않음(종료는 `watch` · `broadcast` 로 이미 23 곳 · 백그라운드 작업 누수 결함이 실제로 나오거나 새 수명 관리 코드를 쓸 때 다시) · `loom` 은 이미 `probe-runtime::exchange` | ① = **11/1 정기 CI 뒤 첫 코드 세션**(`Cargo.lock` 변경 = 정기를 기다리지 않는 항목이라 10 월 잔여로는 못 태운다) · ② = 관측 작업 착수 | #288 |
| **B111** | 🔼 **TASK-212(#290)** — **주문 시뮬레이터 피크 · 물동량 변화 (컨셉 OSIM-003 · 004)** — 지금 `servers/order-sim` 은 고정 주기 + 주기 주변 흩뿌림만 있다(OSIM-001 · 002 · 005 는 됨). 범위 = 주문 규칙에 시간대별 비율(피크) + 실행 중 수요 배율 변경. 쓰는 곳 = TASK-210 S3(100 대 규모) · TASK-055(KPI 비교) — 주문이 몰릴 때 교통 · 배정 · 충전이 버티는지 | → TASK-212 | #288 |
| **B112** | **관제 KPI 「평균 임무 소요」 카드** — TASK-060 Q3 의 나머지(처리량 카드는 있다 · `KpiStrip.tsx` = 가동률 · 최저 배터리 · 정지 · 임무 진행). TASK-060 Done(#291) | 〔S · A〕 TASK-211 S1 보고서가 같은 숫자(임무 소요)를 낼 때 — 계산을 한 곳에 | #291 |
| **B113** | **이중화 배포 문서 · 설명서** — TASK-193 R9 배포 문서(`FLEET_DB_*` 포함 · K5 안내 · B94 ⓑ `tcp_retries2` · **로봇 `ROBOT_DATA_DIR` · OS 기본 경로**(리눅스 `/var/lib/probe/robot` · Windows `%ProgramData%\probe\robot` · macOS `/Library/Application Support/probe/robot` — #292 · 매니페스트의 데이터 디렉터리 선언은 TASK-150)) · R17 `docs/manual/` 이중화 설명서. TASK-193 Done(#291) | 〔L〕 첫 출시 준비 | #291 |
| **B114** | **PIO 모듈 · 선로 세부**(ADR-085) — D1 F-RF 포트 모듈 제품군 ↔ 로봇 모듈 제품군 대조 칸 · §#257 `active_low` 에서 PIO 「쉬는 선 값」(유선) | 〔R〕 한 로봇에 다른 RF 모델을 섞는 현장 · 유선 PIO 첫 실물 | #291 |
| **B115** | **외부 공개 문서** — ADR-079 Am.1 제3자 알람 계약 매뉴얼(`TASK-195.md` 문장뿐) · ADR-052 D5.1 conduit 스키마 공개 형태 | 〔L〕 첫 출시 준비(B16 옆) | #291 |
| **B116** | **OTA 운영 심화**(ADR-048) — §1 두 국면(일하는 동안 미리 받아 두기 `Stage` · N 대씩 페이싱 · 원장 `Staged` — 지금 `stage_and_install` 한 번에) · §3 안전 조건의 **전원**(배터리 · SoC — 로봇 안전 질의 거절 사유 다섯에 없음 `servers/robot/src/managed.rs`) · §7 카나리 플래그 · 채널 1 대상 자동 선정 · 카나리 권한 단계 · §8 에이전트 자기 업데이트 | 〔S · F〕 §1 · §3 = TASK-211 S6 운영 중 업데이트 · §7 = 첫 카나리 운영 · §8 = 〔L〕 첫 출시 준비(ADR-083 결과 절이 전제) | #291 |
| **B117** | **섞인 버전 정리** — ADR-087 D7 · ADR-088 D7 · ADR-086 D2(레이아웃 모르는 로봇 · 인계 없는 로봇 갈래 · 옛 `payloads = 9` 걷기) | 〔L〕 첫 출시 준비(계약 정리 — B16 과 함께) | #291 |
| **B118** | **알람 카탈로그 운영**(ADR-079) — D6 카탈로그를 릴리즈에 동봉 · 접속 때 카탈로그 해시 교환 · VDA 모델별 매핑(`ReportedAlarm` 에 없음) · D7 알람 통계(모델 · 코드 / 분류 · 등급 / 개체 / 횟수 · 지속 — 지금 타임라인 카운트 칩뿐) | D6 = ADR-046 릴리즈 원장 또는 TASK-192 착수 · VDA = TASK-142 · D7 = 〔S · D〕 TASK-211 S5 보고서가 알람 횟수 · 지속을 낼 때 | #291 |
| **B119** | **실시간 운전 감시 · 플랫폼 프로필**(ADR-078) — ⑤ 운전 중 지연 예산 감시(주기 초과 첫 번만 로그 · `core/probe-runtime/src/thread.rs` · 판정은 오프라인 인증뿐) · A5 알고리즘 코어(`ThreadClass` 에 없음) · Am.1 A1 Solution 이 플랫폼 프로필을 들고 에이전트가 적용 · 측정 · 보고 | ⑤ · A5 = Pulse 실기 장시간(B96 장비) 또는 「인증으로 대체」 개정 판정 · A1 = 같은 현장 로봇 N 대(TASK-197 A4 뒤) | #291 |
| **B120** | **Solution 다중 인스턴스의 발행 작업 소유권**(ADR-028 §7 — 리스 · 워커 id · 지금 단일 가정 `map_versions.rs`) | Solution 다중 인스턴스 결정 | #291 |
| **B121** | **Solution 시계 알람**(ADR-080 D5) — 시계 오차 문턱 · NTP 이탈이 로그만(`clock_watch.rs`) · Solution 에 알람 쌓는 곳 없음(TASK-194 T3 Done 으로 닫힘) | 〔S · D〕 TASK-211 S5 시계 드릴(판정에 알람이 필요할 때) 또는 TASK-214 B1 시계 표 | #291 |
| **B122** | **관제 단독 설비 실행 `executor: fleet`**(ADR-085 D1 · D7 — 스피드 도어처럼 관제가 혼자 다루는 설비 · Control 알람) — `ProtocolExecutor::Fleet` 직렬화뿐(`core/probe-world/src/entity.rs`) | 〔P〕 첫 관제 단독 설비 요구 · 설비 신호 = Master 현장 확인 | #291 |
| **B123** | **솔루션 복제 계보 화면 · 원본과 차이 보기** — 계보는 감사 기록으로 확정(ADR-020 #291 · `solution.clone` 원본 id · 이름 · history API). 콘솔은 아직 원본을 보이지 않는다 | 〔P〕 원본과 차이 보기 · 계보 트리 요구(Master 지시) | #291 |
| **B124** | **자동 주행 중 리프트 안전 규칙** — ⓑ 리프트가 움직이는 동안 · 포크가 높을 때 속도 제한(마스트 높이 · 짐 무게에 따른 전도 안정성 · 기종별 실측) · ⓒ 짐을 실은 채 올리며 주행 허용 여부 · ⓓ 나올 때 포크를 내리는 시점(반대 링크 위 · 진입 노드). 있는 것 = 수동 조작 인터록(`teleop_interlock.rs` · ADR-018)뿐. 그때까지 진입 링크 속도 = 링크 `speed_limit` + 정밀 구간 감속(ADR-094 D5) | 포크 기종 실기 시험 또는 Master 지시 | #300 → #301 |
| **B125** | **접점에 선 채 층 높이 바꾸기(다단 랙)** — 로봇 모델 능력 × 포트 속성이 둘 다 허락할 때만 하는 선택 기능(그때 두 칸 신설). 기본 = 층마다 진입 노드로 나왔다 다시 들어감(ADR-094 D7 · Master #301 「권고대로」) | 〔R〕 그런 기종 · 포트 조합의 현장 또는 Master 지시 | #300 → #301 |
| **B126** | **LLM 생성 지시서 · 도면 → 경로 자동 생성**(볼트 메모 11 · 12) — LLM 이 좌표가 아니라 현장 사양을 쓰고, 기하는 결정적인 생성기가 만들고, 판정은 승격 게이트가 하는 틀(TASK-220 생성기 · 사양 스키마가 입력). 실제 현장 도면을 받아 경로를 만드는 기능 · 그 지시서 | 〔P〕 Master 가 별도 INT 로 열 때(Master #317 「나중에 INT 로 분리」) — 선행 = TASK-220 S0 사양 스키마 · S1 생성기 | #317 |
| **B129** | **관측 공백(TASK-226 S4 드릴)** — ~~① conduit 로봇 속도 0~~ ✅ #330(conduit `RobotState.velocity` 25 · 오도메트리 실측 · 실제 스택 최고 1.5 m/s 확인) · ⚡ ② 교통 대기가 이벤트를 남기지 않음 — 일부 해소 #330: 30 s 넘는 대기는 `robot_drive_stalled` 가 기다리는 구역 · 쥔 로봇을 싣는다(짧은 대기 · `BasicTrafficManager` Wait 판정 자체는 여전히 기록 없음) · ③ 관제가 로봇에 보낸 작업 명세 원문(`route_points` 등)이 스트림 · 로그 어디에도 없음 | 다음 관측 작업 또는 정지 조사에서 원문이 필요할 때 | #328 → #330 |
| **B130** | **조향식 서보 모델 잔여** — ① 단일 조향 조향 서보 대기로 반경 1 m 곡선 11 – 15 mm(실효 각가속 `v·ρ/L` 를 이음 · 곡률 변화 한도에 반영) ② 이중 조향은 조향 서보 모델이 없다(조향 즉시) | 〔S〕 단일 · 이중 조향 기종 현장 또는 TASK-220 시드에 그 기종 — #332 측정표(ADR-098 D5) 나옴 · P 20 이상 · 비율 0.97 에서 버팀 → 다시 열림 · 숫자를 바꿀 땐 그 모델 P 의 측정표를 함께 | #330(Pulse #331) → #332 |
| **B132** | **모의 배터리에 작업(리프트 · 컨베이어) 부하 없음** — 주행 비례 소모(`5ddf7c2c` · 대기 = drain × 0.1)만 | 〔S · D〕 작업 전류 드릴 또는 TASK-211 S5 장시간 운전 | #330(Pulse #331) |
| **B133** | **피벗 못 하는 로봇에게 헤딩이 이어지는 경로**(관제 경로 계획) · **로봇이 회전 반경을 관제에 알리는 칸**(conduit `AnnouncedDrive`) — 그런 로봇은 서 있는 헤딩과 다른 방향으로 못 떠나고(`NoTurn` 알람) 도크 후진 뒤 꺾어 나가지 못한다 · 솔루션 `turning_radius_mm` 와 대조할 길 없음 | 〔S〕 단일 조향 기종을 쓰는 시드(TASK-220 S1) 또는 현장 — 그 전에 계약 · 계획 설계(메인) | #330(Pulse #331) |
| **B135** | **제어 주기 · 구동기 응답에 민감한 두 자리**(ADR-098 D5 · 측정 = Pulse 로그 #333 §측정 3) — ① 제어 주기 40 ms 에서는 이상 구동기에서도 곡선 이음 144 조건 중 6 건(11.4 mm · 한계 10) · 메카넘 고정 헤딩 18 중 2 건이 넘친다 · 전부 회전 가속 1.5 rad/s² 기종(미리 보는 창 · 한 틱 늦은 감속이 주기에 비례) ② 느린 구간 진입 속도는 명령 기준으로만 성립 — 구동기가 한 주기 늦으면 0.01 m/s 구간에 0.09(P 5) – 0.23(P 40) m/s 로 들어간다(현장 구동기 응답 ≈ 통신 주기 1 ms 라 지금은 이상 구동기 조건이 현장) · **① 판정 #337(Pulse `724e4bb4` · merge `8d98fc3b`) = 측정표로 남김** — B131 고침 뒤에도 P 40 이상 구동기 차동 6/144(11.36 mm) · 메카넘 2/24(10.26 mm) 그대로 · P ≤ 20 은 전 칸 통과 · ② 에 덧붙임: 지연 구동기 P 20 메카넘 칸은 B131 고침으로 옛 18 칸 기준 넘침 12 → 14 | 〔S · R〕 제어 주기가 20 ms 를 넘는 기종(TASK-220 시드 · 현장) 또는 구동기 응답 실측이 한 주기를 넘을 때 | #332 → #337 |
| **B137** | **짐에 따른 로봇 사이 간격**(Master #334 현장 선례) — ① 위험물 = **절대 충돌 금지** ② 중량물(수 t 을 드는 대형 AGV) = **AGV 끼리 가까이 가지 않게** — 바닥 하중이 두 대를 못 견딤. 둘 다 속도가 아니라 교통 규칙이라 TASK-230(주행 프로파일) 밖. 지금 교통은 구역 점유뿐이라 「짐을 실은 로봇 둘레 간격」을 표현할 칸이 없다 · push(ADR-097)가 그 로봇 곁으로 다른 로봇을 보내지 않는지도 같은 규칙. 선언 자리 후보 = 운반물 모델(+ 쌍 덮어쓰기 · TASK-230 §6.4 Q1) · 바닥 하중은 바닥 구역 쪽 속성일 수도 있음(착수 때) | 〔P〕 TASK-134 교통 정책 논의(Master #233 보류) — 그때 이 두 선례를 재료로 | #334 |
| **B138** | **CAD 배경의 블록(INSERT) 누락**(Master #340 · 다른 세션 검토 경유) — `servers/solution/src/cad/parse.rs` `push_geometry` 가 LINE · LWPOLYLINE · POLYLINE · CIRCLE · ARC 5 종만 선분으로 바꾸고 나머지는 알림 없이 버린다(`_ => {}`). INSERT 는 레이어 `entity_count` 에만 잡히고 기하 0 → 블록으로 그린 기둥 · 랙이 배경(벽 · 구조물 레이어 포함)에서 빠질 수 있다. 원인 = 우리 구현 범위(dxf 0.6.1 은 `EntityType::Insert` · `Drawing::blocks()` 를 준다). 방향 = 블록 이름으로 찾아 삽입점 · 축척 · 회전 변환해 전개 · 중첩은 재귀 + 깊이 제한 · 반입하지 못한 엔티티는 위저드에 개수 보고 · ELLIPSE · SPLINE · HATCH 도 같은 자리. 미확인 = 구조물 기하를 경로 계획 · 승격 검사(벽 관통 `links_not_crossing`)가 읽는지(읽으면 빠진 기둥이 검사를 통과시킨다). ADR-028 에는 엔티티 범위를 정한 문장이 없다(#340 확인). 곁 결론 = acadrust(MPL-2.0)는 지금 들이지 않음 · DWG 가 필요해지면 입구에서 acadrust 로 DWG → DXF 변환 후 기존 dxf 경로 재사용이 최소 변경(OQ-UI-004) | 첫 실제 현장 도면 반입 또는 배경 편집 손질 · Master 지시 | #340 |
| **B139** | **TASK-225 S3b 엔코더 누적 오차 점검**(충전기 위 = 위치를 아는 자리) — 지금은 위치 추정이 stub(`algorithms.localization`)이라 자세 = 바퀴 오도메트리 하나 → 도크도 오도메트리로 들어가 대조하면 구조상 0 이 되어 판정이 성립하지 않는다(Pulse #345 판정 · 메인 #346 보류). 필요 = 엔코더와 독립된 위치 기준(실 위치 추정 어댑터 또는 도크 기준 센서) + 실 엔코더 | 〔R〕 실 위치 추정 어댑터(B14 측위 · ⓑ 첫 실로봇) 또는 도크 기준 센서 결선 — 실 엔코더 = 구동기 어댑터(B96) 와 함께 | #346 |
| **B140** | 🔼 **TASK-234 승격(#357 · ADR-102 Accepted)** — **경로 위 문 통과**(스피드 도어 · TASK-220 S1b 가 첫 소비자) — 로봇이 지나는 길 가운데의 문을 표준 도어 규약(0042 「프로브 표준 도어」 IR · 로봇 PIO)으로 열고 지나는 흐름이 없다: ① 관제가 경로가 문을 지날 때 문 앞에서 규약 단계를 끼우지 않는다(지금 규약은 주문 단계의 목적지 포트에서만) ② 로봇의 통과 규약(열림 요청 → 열림 확인 → 통과 → 닫힘 요청) ③ 게이트 `dock_shape` 가 설비에 딸린 포트를 모두 도크(막다른 곳)로 요구해 통로 위 문 포트가 실패한다. B122(관제 단독 실행 `executor: fleet`)와 다른 빈칸 — intake #348 메인 결정 = 로봇 PIO 핸드셰이크 · 문 앞뒤 한 구역 · 대조용 센서 문 = 규약 없는 링크 | 〔S〕 TASK-220 S1b 착수(S1c – S1e 뒤 · #354 순서) — 그때 Task 로 승격(관제 + 로봇 Pulse + 게이트) | #354 |
| **B141** | **1.0 발행 때 DB 마이그레이션을 DB 마다 기준판 하나로**(Master #355 「1.0 발행 때는 그때 기준 sql 마이그레이션 파일도 1.0 에 맞추어 하나씩만」) — **#355 에 Solution 은 한 번 합침**(109 → `0001_baseline.sql` · Master 「새 시드 쌓기 전에 합쳐놔도」) · 1.0 때 = Solution 은 기준판 + 그 뒤 파일을 다시 · Fleet 14 는 처음. 절차 = `python deploy/squash_migrations.py <server>`(빈 DB 에 기존 전부 적용 → 스키마 + 시스템 행으로 기준판 → 옛 이력 적용본과 기준판 적용본을 기계로 대조 · 같아야 바꿈 · 무작위 시드 값은 설치 때 뽑는 식으로 — `server.id` 선례) → 개발 · 시험 · 이중화 짝 DB 재생성 · 전체 시험. 걸리는 것: ① sqlx 체크섬 — 기존 DB 는 이력이 어긋나 기동 거부(재생성 또는 이력 행 전환) ② Fleet 원장 호환 판정(ADR-077 Am.1 `ignore_missing` · `reads_up_to`)이 버전 번호를 쓴다 → 1.0 기준판부터 다시 세고 「1.0 전 원장은 읽지 않음」을 ADR 에 ③ **1.0 전에 현장 DB(파일럿)가 생기면** 그 DB 를 기준판 적용으로 표시하는 전환 절차가 필요 — 그 전에 하면 불필요 | 1.0 릴리즈 착수(Pre-Release Harvest) · 또는 첫 현장 파일럿 DB 가 1.0 전에 설 때(③ 절차를 그때 함께) | #355 |
| **B56** | **로봇 초기 위치가 글로벌 개체(`seed_pose`)에 있다** — 배치 성격 → 편집기에서 배정 로봇의 초기 위치 | 복수 솔루션이 같은 로봇을 다른 자리에서 시작할 때 | #182 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건 · ★14) — JIT 라 미리 소진하지 않는다 | 해당 화면 착수 직전 | #086 → #117 |

종결 목록: B131(#337 — Pulse `724e4bb4` · merge `8d98fc3b`: 실측은 기록보다 넓었다(메카넘 반경 0.5 = P 5 14.6 · P 20 12.0 mm) · 원인 = 이음 앞에서 다음 직선을 뒤로 늘인 선을 따라 남은 원호를 질러 감 → 메카넘은 그 구간에서 앞 곡선 방향 · 곡선 기준 offset · 이상 구동기 메카넘 최대 P 5 8.22 → 1.64 · P 20 5.32 → 4.33 mm · 반경 0.5 시험 복귀) · B134(#332 — 실제 스택: z1 밖 링크 위 CONDUIT-01 · 첫 노드 C4A 만 z1 안 · CONDUIT-02 가 N3(z1)에 섬 → 움직이기 전 0.6 s 교통 대기 · push 로 CONDUIT-02 가 z1 을 떠난 13.9 s 에 풀림 · TASK-231 S1 출발점 판정 위에서) · B128(#330 — 원인 정정 = 차동 바깥 바퀴 포화(진입 수렴 아님) · Pulse `31f294cf` 곡선 상한에 바깥 바퀴 한도 · 144 조건 전부 ≤ 10 mm · 변이 확인) · B127(#328 — Pulse `9e5fd82e` 규칙 유지 · 시험으로 고정: 창을 빼면 반경 1 m 이탈 8 → 68 mm) · B90(#291 — 🔼 TASK-193 Done · 남은 M5 드릴 = TASK-211 S2 · ADR-082 D10 #253 = 라이브 메인 관제 필수) · B44(#288 확인 — 🔼 TASK-167 Done(`GetHostInfo` · `host_info_revision`)) · B46(#288 확인 — 잔여 「agent 재시작 뒤 프로세스 재발견」 = `servers/agent/src/control.rs` 가 기록된 pid 를 `SystemMonitorPort::process_matches` 로 맞춰 `Unresponsive`) · B84(#219 종결 — 표에 행이 남아 있었다(#288 정리)) · B102(#265 · Pulse E4 `a34cd23c` — 로봇 모델 `[docking] tolerance_m · tolerance_rad` · merge `bff47c74`) · B85(#243 · TASK-199 S8 · ADR-065 Am.2 — 관제가 받는 작업양식 = 라이브는 핀 · 초안은 선언) · B3(#109) · B9(#210) · B79(#236 · TASK-199 S1 · ADR-052 Am.2) · B82(#217 · ADR-077 — 끝난 주문 · 미션은 원장 커밋 뒤 메모리에서 빠지고 원장은 보존 90일 · 호스트 큐 상태 맵은 종결 1024 창 · 남은 `EventLog` 증가는 TASK-169 설계 §8) · B11(#208) · B19(#208) · B24(#125) · B30(#129) · B25(#130) · B35(#134) · B36(#136) · B37(#208) · B47(#208) · B48(#207) · B51(#146) · B55(#207) · B59(#198) · B61(#202) · B62(#205) · B63(#203) · B65(#205) · B67(#206) · B68(#206) · B66(#206) · B69(#206) · B70(#207) · B72(#208) · B73(#208) · B74(#210) · B75(#213 · TASK-189 Done)

**저심각·기록 (지시 시에만)**

종결 목록: C1(#117) · C2(#117) · C3(#117)

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **#367 (2026-10-28)** — 코드 `768a7327`(conduit 4 계약 배선) · `028bc302`(관제 경로 창 · 포크 구현 · 메인 검토) · merge `b4fa51e5`(Pulse ⑳ `cf0d9135`) · 문서 `23264ff1` · `d3ef5a5a` · `826d8f7e` · 마감 문서 커밋 · **남은 위험**: 계약 4 로봇 = 같은 노드에 겹쳐 섬(T1b-1 전까지 실물 계약 4 금지 — 지금은 가상 로봇만) · VDA5050 매퍼 와일드카드가 Release 를 `startPause` 로 바꿈(런타임 경로 없음) · `ACCEPTED_CONTRACTS` 2..=4(계약 3 = Pause 경로 그대로).
- **#357 (2026-10-24)** — 코드 `2f3d34d2`(wasm 재생성) · `7a73835b`(TASK-234 S1 계약 · 마이그레이션 0002) · `087df4a6`(TASK-235 · 마이그레이션 0003 · `probe_world::seeded`) · `e49991d2`(fmt) · `7d9471e1` · `5828c0f4`(e2e 고침) · merge `d3ca3cf1`(Pulse S2) · 문서 `7476106e`(ADR-102) · `b4410226` · 마감 문서 커밋. Pulse = `pulse/door-pass` `4c3aa552`(S3a – c · 경합 시험 고침 · develop 미반영 7) · 다음 S3d. 개발 DB `probe_solution` 에 0002 · 0003 적용됨(e2e 서버가 적용).
- **#350 (2026-10-24)** — 코드 `4a56b51c`(리뷰 002) · `f14e65cb` · `d1f1ad2d` · `75b84d7c` · `7dbc3b4f`(P17) · `921c1111`(역할 분리) · `79b4142a` · `a03a350f` · `40f69235` · merge `48bab215` · `cbf92b76` · `725ec4f8` · `0cc818ee` · `8cef4f5c`(Pulse) · 문서 다수 · **미푸시**. **남은 위험**: 현장 · 다른 개발 PC 의 인증서는 `--reissue` 전까지 mTLS 가 모든 서비스 표면에서 거절된다 · 현장 모델에 `BMS_SENSOR_FAULT` 의 debounce · 낮은 등급이 있으면 로드 거부 · WSL 미확인.
- 지난 세션 핸드오프 = [state_archive.md §세션 색인](state_archive.md#세션-색인).

---

## Human 확인 필요 사항
> 열린 항목만 유지하고, 해결된 이력은 세션 로그나 관련 기준 문서에 남긴다.

| ID | 항목 | 우선순위 | 관련 문서 | 상태 |
|----|------|---------|----------|------|
| **HC-2026-08-02-001** | **제품 보안 신고 연락처 지정** — #129 에서 승인받은 창구(GitHub 비공개 신고)가 **비공개 저장소에는 없는 기능**이었다(API 404 · 토큰 admin 보유이므로 권한 문제 아님). 지금 `SECURITY.md` 는 *비공개 리포 `[SECURITY]` 이슈*를 창구로 적고, 출시 시 비공개 신고 + 연락처로 바뀐다고 명시해 두었다. **정할 것 = 제품 보안 연락처를 어디로 둘 것인가**(개인 / 별도 보안 메일 / 리포 공개 전환 시 GitHub 창구) — 개인 사전 보유 IP 와 소속의 경계가 걸리는 판단이라 AI 가 정하지 않는다. CRA·PSTI·62443-4-1 이 공통으로 *접근 가능한 창구*를 요구하므로 **출시 전에는 반드시 실물이 있어야 한다**. **Master 결정(#130) = 지금은 기록만, 실물 출시 시 재논의** — *"우리 소프트웨어는 아직 개발중인 것으로 실물이 나오기까지 기록만 해두고 실물 나오면 그때 다시 논의"*. 현재 창구(비공개 리포 `[SECURITY]` 이슈)는 개발 단계에서 성립하고, **되살아나는 트리거는 출시**다(그때 이 항목이 Open 으로 돌아온다) | High | `SECURITY.md` · `04_implementation/vulnerability_management.md` · 세션 로그 #129 · #130 | **Deferred (2026-08-02 #130, Master) — 트리거 = 실물 출시** |

> Resolved: HC-2026-09-12-001(#197) · HC-2026-04-24-001(#054) · 핸들링 고정 어휘 → ADR-074(#206). 원문 = `#209 다이어트 이관분`.

- `우선순위`: `High` / `Medium` / `Low`
- `상태`: `Open` / `Resolved` / `Deferred`

---

## 주요 리스크 / 주의사항
> 현재 영향이 있는 리스크만. 원장 = [risk_register.md](../02_project_definition/risk_register.md)(상시 배경 리스크 RSK-001~008 포함).

| ID | 내용 | 대응 상태 | 비고 |
|----|------|-----------|------|
| **RSK-013** | **per-hop traffic 게이팅의 head-on 데드락** — 같은 코리도를 역방향으로 통과하는 두 로봇이 서로의 점유 zone 진입을 요청하면 `BasicTrafficManager`(1존 1로봇 · 우선순위·예약 없음)가 양쪽 모두 Wait 로 두어 영구 정지한다. dispatch 시점 1회 plan 이라 차단되어도 재계획이 없다 | **Open (Medium)** | **#233 Master: 이것은 리스크 처리가 아니라 관제 정책 논의다(마일스톤 후보) — 분류는 그 논의에서 다시 정한다.** 저밀도 MVP(분리 목적지·동방향 큐잉)에서는 발현하지 않는다. 해소 경로 = **TASK-134**(priority + 예약 lookahead + head-on yield/retreat) + **TASK-135**(이동 중 재계획). 데드락 해소 메커니즘(retreat vs passing-place)은 ADR 후보 |

> Closed: RSK-015(#233 · TASK-200 · ADR-053 Am.1) · RSK-010(#071) · RSK-011(#171) · RSK-012(#071) · RSK-014(#171) · RSK-009(#048) — 원문 = `#209 다이어트 이관분`.

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

**#348 (2026-10-24)**: **볼트 회신 R003 반입 계획 승인**(Master · TASK-220_S0_intake.md) · Q2 – Q8 답(크기 계층 넷 · 지게차 구역 분리 · 단층 · 50 대 먼저 · 롤 리프트형 · 오븐 직접 투입 · 앞뒤 관통 · 고정 로봇 셀 = 시험용 · 의도 배치 = 메모 6 번 · 스피드 도어 = 메인이 시험하기 좋게 · 롤 약 1 h) · **ADR-079 Am.12**(Master 「알림 만료는 클라이언트에서만」 → 로봇 알람에 만료 없음) · 메인 판단 = 직접 PIO 충전은 정책과 무관하게 접점에서 끝남(ADR-095 구현 기록) · PIO 도크 안 recovery 표기는 그대로.

**#346 (2026-10-23)**: **TASK-232 S2 = 포트 계약 변경**(Master 「권고대로」 · ADR-015 §11 Amendment — Fast Path 는 배차 응답 뒤에 줄 서지 않는다 · 포트 `send_dispatch` · `DispatchReceipt` · 기본 구현이 있는 호환 변경 · 다른 명령은 답 뒤에서 순서를 지킴) · 메인 판단(Master 보고) = ADR-099 Am.4(이름 붙은 짐은 이송 시작 때 모름) · TASK-225 S3b → B139 · 리뷰 003 측정 몫 → TASK-220 S1 · 마감(Master 「권고대로 마감」).

**#334 (2026-10-21)**: **메모리 긴 색인 줄 = 묻지 않고 정리 · 정리는 가장 불필요한 것부터**(Master · 훅 `ef521a26`) · **ADR-099 Accepted**(Master 「승인」) — Q1 운반물마다 + 쌍 덮어쓰기(「후자」) · Q2 숫자 정본 · 태그 = 현장이 만드는 프리셋 · 출고 0(「처음에 넣을 태그 목록은 비어있어야지」) · Q3 총중량(「로봇중량 + 운반물 중량」) · Q4 운반물 타입 + 태그로 자동 · 살아 있는 적용 + 출처 표시(「권고대로」) · Q5 진행 저크 필요(「현장 특성에 맞게 튜닝」) · 떨림 대역(「넣어줘」) · 무게 없음 = 승격 검사로 막음 · 감속 부족 = 최고 속도 제한(「최대속도를 제한해야 하는 거 아니야?」) · 현장 튜닝 = Solution 로봇 모델(「권고대로」) · Am.1 떨림 대역에선 짐 한계를 넘어도 됨(「추월할 때처럼」 · Pulse 경유 · 총중량은 메인 판단 · Master 확인 대기) · 회생 없이 감속 = 모델마다(Pulse 경유 · 모델 칸) · 현장 선례 = 위험물 충돌 금지 · 중량물 간격(B137).

**#332 (2026-10-21)**: **리뷰 002 권고 채택**(Master 「권고대로」 — 구동기 경계 · R2 · R4 지금 · 이상적 plant 위 mm 맞추기 멈춤 · 물리 엔진 = Tier 2 · ADR-098) · **구동기 응답 칸 두지 않음**(Master 현장 사실 「응답 ≈ 통신 주기 · 20 ms 무난 · 빠른 제어가 안전」 · 「제어주기는 로봇마다」 → 합격 = 그 모델 P 의 측정표) · **링크 중간에서 돌지 않는다**(Master 「정해진 곳이 아닌 곳에서의 회전은 후진보다 위험 · 가능하면 후진 · 후진 불가면 오류로 선다」 · 「차도 아무데서나 유턴 안 한다」 · 알람 Warning(ⓑ) · TASK-231) · **「역행 허용」 칸은 검토 뒤 다시**(Master · 검토 문서 B136 · 기종 공통 = 헤딩 유지 역행).

**#330 (2026-10-20)**: **R1 = 로봇이 경로 진행 · 실측 속도를 말한다**(Master 「권고대로」 · ADR-051 Am.4 · B129 ① 과 한 계약) · **구동 방식 검증은 현장 시드를 기다리지 않고 로봇 쪽 휩쓸기로**(Master 「구동방식 관련은 권고대로」 · 섞인 현장 거동만 TASK-220 S1) · **드릴 스택 = 메인이 관리 · Pulse 와 조율**(Master 「드릴스택은 메인이 관리해, pulse와 조율해서 알아서 관리해줘」) · **로봇 한 대의 고장으로 전체를 세우지 않는다**(Master 「당연한소리 … 로봇한대 배터리없다고 전부 세울께 아니잖아」 → 요청된 비상정지만 전체 · ADR-054 D5) · 모의 배터리 = 주행 비례(같은 이유 · AI 판단) · AI 판단 보고: R4 = Pulse 가 커널에서 · R2 곧음 = 제어점 공선 · `route_next` = 「다음 노드」 · S9 Working 제외 · 교통 변형 둘 · 스크래치 빌드 폴더 삭제 = Master 실행.

**#328 (2026-10-20)**: **주행 정지 감시 = 관제 쪽 · 기본 30 s · 관제 설정에서 수정**(Master 「승인, 감시 시간은 기본값30초, 옵션으로 관제 설정에서 수정 가능하도록」 · ADR-085 §#328 · 교통 대기 제외는 드릴 뒤 AI 가 걷음) · **push = 쉬는 로봇을 대기 노드로**(Master 「지금 구현해도 될 것 같다 … 연쇄적으로 기능이 동작하면서 길이 뚫려」 → 계획 「승인」 · ADR-097 · TASK-134 T2) · Pulse 와 세션 메시지로 조율 · 다음 세션도 그렇게 시작(Master · CLAUDE.md) · AI 판단 보고: S4 진행 = Pulse 제안 · 나누는 방법 권고 수용 · C2 모서리 지움(1.08 m 검사) · z1 오버라이드로 측정.

**#322 (2026-10-19)**: **ADR-090 D4 개정 — 자체 시험 시한**(Master 「자체 시험도 각 시험별 타임아웃 · 대체 방안」 → 권고 (가) → 「각각? 전역?」 = 장치마다 → **「권고안 (가)로 가자. 기본값은 60 s」** · 장치마다 · 첫 응답부터 · 기다리는 동안 기동 대기 · 초과 = Critical · 접은 대안 다섯) · Master 「권고대로 진행할지, 디자인 반입먼저 할지 결정한 후」 → AI 판단 = 반입 먼저 · AI 판단 보고: 칸 22 = 표시 전용(Pulse 권고안 · `StepState` → `CheckStepState`) · 리뷰 R2 = 링크 안 꺾임은 커널이 거절(추종기 정지 경계 대신 · ADR-096 D1) · 노드 이동의 곡선 따라가기 = 편집 기록 한 곳.

**#321 (2026-10-18)**: **ADR-096 Accepted**(곡선 링크 — Master 「완벽한 호보다 발전된 형태로」 · 도크 진입 · 반대 링크 직선만 · 「정밀도를 못 맞추거든」 · 곡선 속도 = 운반물 종류 · 무게 · 형상 · 적재 여부 · 최적 → **TASK-230**(B26 승격 · 「고가」 칸 없음) · 노드쌍당 링크 하나 「예측 불가 → 안전 위협」 · 「승인」) · 콘솔 wasm = 생성물 커밋(「승인」) · `wasm-pack` 설치(「설치해」) · 저크 → TASK-230 · 이음 앞쪽 창 → B127 · 서야 하는 노드에서만 감속 「당연한 것」 · 칸 22 「권고대로」 · AI 판단 보고: 리뷰 001 R3 원인 = 내 S3 결함 · 인계 = 주행 사실 `follows_curves`(능력 목록 아님).

**#319 (2026-10-18)**: **`restricted` = 허가된 일만 · `safety` = 통과 금지**(Master 「권고: restricted = 허가된 일만」 — 그 안이 출발 · 목적지인 이동만 지나감 · 안전 구역은 목적지로도 안 씀 · 안에 선 로봇은 나가는 길만) · AI 판단 보고: 계획기 결함 고침 = 요청에 닫힌 노드 · 링크(포트에 그래프를 넣지 않음) · 교통 대기 자리 → B15 · `rules_ref` → TASK-228 · VDA5050 edge 상한 → TASK-142.


**#315 (2026-10-17)**: **merge 는 알아서**(Master 「앞으로 머지는 의견이나 의도가 달라서 선택해야 하는 상황이 아니면 알아서 머지해」 · 메모리 `merge-autonomy`) · **직접 PIO 충전기의 `stay` = 분리 절차는 규약대로 · 언도킹 주행만 뺌 · 다음 이동은 반대 링크부터**(리뷰 002 R4 → Master 「권고대로」 · ADR-095 D5 · TASK-224 S6 · S7) · Pulse #316 결정 둘 기록(기동 때 보호 플래그 = 카탈로그 등급 그대로 (가) · 주 컨택터 시험 「만든다 · 모델 옵션」 · 「리셋 두 번은 하지 않음」 · 행위 점검 = ADR-090 D9 · TASK-225).

**#310 (2026-10-16)**: **PIO 단계 타임아웃은 그 단계의 알람이다**(Master 「PIO 를 쓰면 무언정지는 없다 · 타임아웃이 난다」 · 「타임아웃 자체가 알람 · 주행 실패는 주행 실패 알람」 · 「알람은 중복 발생 가능」 · 「보고할 땐 모든 발생 알람」 · 「단계별 코드 · 없으면 만든다」 → 권고 T1 – T8 「권고대로」) = ADR-085 §#310 보강 · TASK-222 · 무언정지 M1 철회 · **B97 = 열지 않음**(#309 승인 · 트리거 = 구동기 포트 결선 B96) · CI 는 내부 크레이트 두 줄 `Cargo.lock` 에 태우지 않음(AI 판단).

**#308 (2026-10-16)**: **ADR-085 N3 승인 + 「포트가 원본 · 설비 능력은 계산」**(Master 「권고 승인」 → 「포트 단위가 필요한데 어떻게 연결?」 → 「진행」 — 2단 랙의 1층에만 센서가 있으면 2층 이재엔 근거가 없다) · **도크 드릴 = 기존 셀 시드에 랙 칸**(Master 「다음 TASK 가 새 seed 인데 지금 그걸?」 — 새 seed 는 TASK-220 생성기와 겹친다) · **이재 중 리프트 높이 미도달 = 그 자리 멈춤 + Critical**(#307 Pulse 경유 「권고대로」 · ADR-094 D5) · **TASK-220 시작 직전에 Master 에게 알린다**.

**#301 (2026-10-14)**: **ADR-094 Accepted · ADR-089 Superseded** — 접점 = 도크 안의 마지막 노드 · 진입 링크 = 경로망 링크(자세 · 회전 · 정밀) · 포트 = 접점 기준 오프셋(소유 = 개체 · 축 = 진입 링크 도착 방향 · 새 키) · PIO = 진입 노드에서 허가 뒤 진입 · 실패 · 재시도 = 진입 노드 · 이탈 = 언도킹 단계가 반대 링크(대가 = 이탈 대기 신호 B15) · 층마다 다시 들어감(제자리 = B125) · 노드 인식 거리 20 cm · 높이 미도달 = 설계로 + 최후 방어 · 리프트 안전 규칙 = B124 · 포크 이재 = TASK-221 Pulse 조각 · 이재 면 = 판정 재료 · 리뷰 판정 = 포인터만 · 데모 랙 = 설비 도크로(다음 세션).

**#285 (2026-10-11)**: **게이트 운영 = 잠정 WSL 기본 + Windows 축소판**(Master 「그렇게 하자」 → 현장 사실 「Solution · 관제 서버는 Windows 설치가 많고 현장 리눅스는 드물다」 → 「왜 느린지 먼저 점검하고 결정 · 새 세션」) · 충전 주기 실패 뒤 대기(Master 「승인」 = 권고 순서) · `cargo clean` = 세션 끝(Master).


**#271 (2026-10-09)**: **핸드셰이크 중 거절된 취소 = 안 B**(예외 대기를 그릇으로 · 로봇의 늦은 결말로 짐 위치 · 짐이 로봇에 없으면 대기를 저절로 닫음 — ADR-085 §#271 · 「권고대로」) · **순서** = 안 B → 충전 계약 ① + ②-a → TASK-203 S2 뒷부분 → ②-b · **B109 배터리 교체 장치 등재**(「잊지 말아줘」) · **교통 멈춤 = 관제가 로봇의 보고로 다시 맞춤**(멈춤 세대 없음 · 계약 변경 없음 · ADR-088 §#271 간격 1 s · 「권고대로」).

**#260 (2026-10-07)**: **갈래 방향은 설비 진입 전에 정한다** — 양방향 규약 검증 둘(공통 단계에 로봇 동작 없음 · 갈래는 이재 시작까지 자재 신호 언급 · 「동의」) · **포트 id → `TaskBinding` 은 보내기 직전에 그때의 월드로**(ADR-085 D5 정정 · 「보내기 직전에 하자」) · **재시도 횟수 = 포트 `direct_comm.retries`**(「권고대로」) · **로봇 ↔ 운반물 참조 = 모델 · 종류 목록 · 슬롯 · `load_handling` 과 함께**(설계안은 N4 뒤 · B104) · **개발 스택 준비 = B**(재현 가능한 스크립트). 상세 = session_2026-10-07_003.md.


> ADR 전체 목록 · 상태 · 번복 이력 = **[adr_registry.md](../03_design_artifacts/adr_registry.md)** (ADR-001~081). 그 이전 결정 요약 = 세션 색인 → 원문.

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| — | 최근 변경 파일 / 산출물 상세 이력(TASK-020 ~ TASK-123D)은 세션 로그 및 [state_archive.md](state_archive.md)로 이관 (MS-005/003/010/004 누적) | 이관됨(#074) |

---

## 활성 산출물
> Intent/Milestone 의 전체 목록·상태·비고는 registry 단일 소스에서 관리한다. 이 섹션은 중복 표를 두지 않고 현재 스냅샷 + 포인터만 유지한다(#075, 상태 drift 표면 제거).

- **Intent:** INT-001~008 전부 **Approved**. 목록/상세 = [intent_registry.md](../02_project_definition/intent_registry.md) → `intents/INT-*.md`.
- **Milestone:** 전체 목록·상태·의존·Task 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) → `milestones/MS-*.md` (SSOT). 현재 스냅샷:
  - **Done:** MS-001 · MS-002 · MS-003(#068) · MS-005(#073) · MS-010(#065)
  - **In Progress:** MS-007 Solution Client(TASK-165 진행 중 · 화면 대부분 섰다) · MS-008 오더 · SW 축(TASK-064 · 066 · 067 · 172 Done) · MS-004(Phase 6 잔여)
  - **Planned:** MS-006 시뮬레이션 · MS-009 · MS-011 · MS-012 · MS-013
- 상태값 범례(`Planned`/`In Progress`/`Review`/`Done` 등)는 각 registry 하단 정의를 따른다.

---

## 컨텍스트 로딩 가이드 (Context Loading Guide)

### 핵심 규칙

- 작업 시작 시 이 문서(`project_state.md`)에서 현재 제약과 다음 시작점을 확인한다. 산출물 범위가 관련되면 `02_project_definition/deliverable_plan.md`를 읽는다.
- 개인 담당이나 이전 맥락이 필요하면 `members/<이름>/workspace/my_state.md`(1인 프로젝트도 동일 경로)와 최신 세션 로그를 읽는다. 팀 배정이 관련되면 `members/team_board.md`를 읽는다.
- 현재 작업과 관련된 목록 문서를 먼저 읽고 필요한 기준 본문과 상세 문서를 추가한다. 같은 Phase의 문서를 일괄 로드하지 않는다.
- `templates/`, `imported_context/`, `06_evolution/state_archive.md`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- **`06_evolution/state_archive.md`** = 과거 세션 서사·이력 아카이브(Log 역할). project_state 의 요약이 포인터로 가리키며, 특정 과거 세션(#0NN) 맥락이 필요할 때만 해당 섹션을 연다. 매 세션 로드 대상 아님.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 현재 작업에서 관련 규칙이 필요할 때 해당 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md`에서 현재 상태와 다음 시작점 확인
2. 현재 작업과 관련된 목록 문서·기준 본문, 필요한 상세 문서(`INT-*`, `MS-*`, `TASK-*`, `ADR-*`) 확인
3. 산출물 범위·개인 담당·과거 결정이 관련될 때만 `deliverable_plan.md`, `my_state.md`, 최신 로그, ADR 추가

### 역방향 인덱스 (필요한 데이터 → 어디를 보나)

> project_state 는 "현재 + 포인터"만 유지한다. 상세가 필요하면 아래 표대로 한 단계씩 따라간다.

| 필요한 것 | 먼저 | 상세 |
|-----------|------|------|
| 과거 세션 맥락 / 완료 서사 | `06_evolution/state_archive.md` | 해당 `members/*/workspace/session_logs/session_*.md` |
| ADR 결정·상태·번복 이력 | `03_design_artifacts/adr_registry.md` | `adrs/ADR-*.md` (본문 = 현 결정만, Rule 1; 이력은 registry 비고 + commit + 세션 로그) |
| Task 상세·수락기준 | `04_implementation/task_registry.md` | `tasks/TASK-*.md` (있으면) — 없으면 registry 비고 + 세션 로그 |
| Milestone 범위·진척 | `04_implementation/milestone_registry.md` | `milestones/MS-*.md` |
| 리스크 상세 | project_state `주요 리스크` | `02_project_definition/risk_register.md` |
| 재사용 인사이트/패턴 | `06_evolution/knowledge_base.md` | 관련 세션 로그 |

- 개별 `tasks/TASK-*.md` 는 전 Task 에 존재하지 않는다(예: TASK-051/104 없음). 없으면 `task_registry.md` 비고 + 세션 로그가 SSOT.

### 단계별 로딩 맵 (Phase Map)

| Phase | 작업과 관련될 때 우선 참조 | 필요 시 참조 |
|-------|----------|-------------|
| **Define** | `02_project_definition/intent_registry.md`, `02_project_definition/user_story_registry.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `02_project_definition/risk_register.md`, `02_project_definition/deliverable_plan.md` | `02_project_definition/intents/INT-*.md`, `02_project_definition/user_stories/US-*.md`, `02_project_definition/domain_glossary.md` |
| **Design** | `03_design_artifacts/adr_registry.md`, `03_design_artifacts/domain_model.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md`, `03_design_artifacts/tech_stack.md` | `03_design_artifacts/adrs/ADR-*.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `03_design_artifacts/ui_spec.md` |
| **Build** | `04_implementation/milestone_registry.md`, `04_implementation/task_registry.md`, `04_implementation/coding_convention.md`, `04_implementation/review_checklist.md` | `04_implementation/milestones/MS-*.md`, `04_implementation/tasks/TASK-*.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md` |
| **Verify** | `05_verification/test_strategy.md`, `05_verification/test_case.md`, `05_verification/verification_evidence.md`, `04_implementation/task_registry.md`, `05_verification/quality_gate.md` | `04_implementation/tasks/TASK-*.md`, `02_project_definition/requirement_spec.md`, `03_design_artifacts/*` |
| **Evolve** | `06_evolution/*` | 필요에 따라 전체 프로젝트 문서 |
| **Deliver** | `07_delivery/*`, `05_verification/quality_gate.md`, `05_verification/verification_evidence.md` | `02_project_definition/deliverable_plan.md`, 전체 프로젝트 문서 |

---

## 작성 / 유지 규칙

- 이 문서는 세션 로그를 대체하지 않는 공유 재개 인덱스다.
- 표와 요약 섹션에는 현재 실제 값만 적고, 값이 없으면 `없음`으로 적는다.
- `INT-*`, `MS-*`, `TASK-*` 표기는 형식 안내일 뿐이며, 실제 값이 생기면 바로 교체한다.
- **완료 서사 하베스트 규칙 (R1 — #103 신설 · #209 전면 적용):** `한 줄 상태` · `현재 작업 스트림` · `AI 핸드오프 메모` · `최근 승인된 결정`은 최근 3세션만 본문. `마무리` 시 초과분은 [state_archive.md](state_archive.md) `이관분` 절로 **원문 이관(append-only)** 하고, **`state_archive` §세션 색인에 그 세션의 한 줄과 원문 절 이름을 적는다** — 본문에는 세션별 포인터 줄을 남기지 않는다(Master #209: 번호와 「이관분」만으로는 찾아갈 수 없다).
  - ⚠ **하베스트 대상은 완료 서사뿐이다 — `### 이월 백로그 표`는 하베스트 대상이 아니다 (#141 재발방지).** `0663d97`(#139 마감)이 완료 블록을 걷어 내면서 **이 표를 통째로 가져갔고**, 두 세션 동안 아무도 그 부재를 몰랐다. 이 표는 **길어져도 본문에 남는다** — 트리거를 기다리는 항목은 *미완*이 아니라 **「지금은 아니다」라는 결정**이고, 그것을 기억하는 장치가 이 표뿐이다. 줄이고 싶으면 **해소된 행을 지우는 것이 아니라 해소 표기로 접는다**(현행 `~~취소선~~` 관용구).
- `한 줄 상태`·`현재 작업 스트림`은 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- **R1 (1.4.0 조임):** 핵심 필드는 현재 값으로 교체한다. 최근 완료 요약은 최대 3세션 × 한 문장 + 링크만 유지한다. 상세는 원문을 보존하여 `state_archive.md`로 이관하며 이미 보관된 내용은 재복제하지 않는다.
- **R2 (1.4.0 조임) — 현재 제약은 보존하고 상세는 분리.** 현재 작업에 필요한 내용도 긴 서사 그대로 유지하지 않는다. 각 활성 항목에는 ID, 상태, 현재 제약/블로커, 다음 행동, 근거 링크를 남기고 상세는 기존 Task/ADR/기준 문서로 연결한다. 단일 표 행 또는 문단이 800자를 넘으면 분리 검토한다. 미해결 조건·승인·검증 공백을 삭제하거나 완료로 바꾸지 않는다. 이관 후 대상과 링크를 확인한다.
- **크기 경고선 (F-05).** UTF-8 파일 전체 크기를 기준으로 `project_state.md` 24 KiB, 활성 `my_state.md` 각 12 KiB를 기본 경고선으로 삼는다. 상태 문서를 갱신하거나 인계할 때 확인하고 초과 시 R1/R2에 따라 정리한다. 크기만으로 작업·릴리즈를 차단하지 않는다. 〔#209 흡수 시 실측: `project_state.md` 228 KB · `my_state.md` 51 KB. **Master 결정(#209): 프로젝트 규모(200+ 세션 · 활성 Task 다수)상 기본 경고선 초과는 감수한다** — 경고선은 참고값으로 두고 정리는 기존 R1/R2 트리거(마무리 시 하베스트 · 셀 비대 분리)로만 한다. 이 프로젝트의 예산 = 조정하지 않음(경고만)〕
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
