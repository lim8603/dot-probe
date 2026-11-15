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
| 활성 Milestone | **MS-007 Solution Client(In Progress) · MS-005 Fleet · MS-008 오더·SW 축 · MS-015 교통 정책(#367 신설) · MS-016 관제 계획 고도화(#434 In Progress) · MS-006 현장 시뮬레이션(TASK-220 · 213 등) · MS-010 후속(TASK-206 · 207)** — 병행. 현황 · 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) |
| 활성 Task | **#438 = 보안 정비(`cargo audit` 22 건 → 0 · `669eaabe`) + 협업 과정 · TASK-245 `.cowork` 위생 정리 Done** — 접미사 Task 28 → 부모의 스텝 · `tasks/` 는 `TASK-NNN.md` 만 · 근거 노트 45 개 = `design_notes/` · 규칙 `document_hygiene.md` + 도구 `hygiene_check.py`(H1 – H10 · 마감 점검에 연결 · 첫 실행 어긋남 60 → 0) · ADR 다섯 통합(068 · 079 · 103 · 005 · 048) · ADR-046 · 047 Accepted · TASK-240 Done · TASK-129 Cancelled · MS-004 MVP Done · **다음 = TASK-246 프런트엔드 전담 좌석 → 업무 복귀(TASK-238 §4 → TASK-244)** · 상세 = 세션 로그 #438 |
| 상태 | **Yellow — #438 마감(2026-11-15)**: 통과 = Windows 전체(`gates.py --skip client` · Solution 675 · agent 195 · fleet 1,211 · workspace 5,091 · `probe-system`) · WSL 전체(workspace 5,104 · wasm) · 정기 CI `43671726102` 의 Windows · Ubuntu · Solution 통합 · WASM · 클라이언트 · Security · `cargo audit` 취약점 0 · 마감 점검(`task_status_check.py`) 어긋남 0 · **미확인 = macOS 에서만 실패하는 로봇 서버 충전 시험 셋(`fleet_port_work.rs` · Pulse 첫 일 · CI 마지막 판정이 macOS 실패) · 통합한 ADR 넷의 뜻은 에이전트 보고의 판단 자리로만 확인(메인이 줄마다 읽지 않음) · 화면 e2e 미실행(클라이언트 변경 없음) · 디자인 미반입 변경(`claude_design` MCP 403) · 200g ↔ 200h 는 한 쌍(반복 판 없음) · 「알람 없이 섬」 29 – 31 % · 리뷰 메인 고침 둘(P1-2 · U5 ② 서버 몫 — U2 는 Lux TASK-247 §D1 · #439)** |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-11-15 (#438 마감 · [세션로그](../members/lim8603/workspace/session_logs/session_2026-11-15_001.md)) — 지난 세션 = [state_archive.md §세션 색인](state_archive.md#세션-색인) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-11-15_001.md (#438) · session_2026-11-13_001.md (#436) · session_2026-11-13_002.md (Pulse #437) · session_2026-11-12_003.md (#434) |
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

**Build Phase — #438(2026-11-15): 의존성 취약점 22 건을 0 으로 만들고(버전 올림 18 · 판정 4), `.cowork` 문서 위생을 정리했다. 낡음의 원인은 같은 사실을 세 문서에 따로 적은 것이었으므로, 사실마다 정본을 하나로 정하는 규칙(`document_hygiene.md`)을 세우고 마감 점검 도구가 열 가지(H1 – H10)를 재게 했다. 접미사 Task 는 부모의 스텝이 되었고, 번호 없는 결정 · 설계 문서는 `design_notes/` 로 모였으며, 개정이 쌓여 첫 판이 틀리게 읽히던 ADR 다섯은 현재 결정 하나로 다시 썼다. 정기 CI 는 macOS 의 로봇 서버 시험 셋만 실패했다(Pulse 첫 일). 다음 세션은 Master 순서대로 프런트엔드 전담 좌석(TASK-246) → 업무 복귀(TASK-238 반복 판).**


### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **#438** — 브리핑 → 「권고대로 취약점 처리부터 · TASK-245 는 너의 제안 + 나의 제안」 → `cargo audit` 22 → 0 `669eaabe`(zip 9 · 에이전트 setuid 비트 고침) · Windows · WSL 게이트 → 푸시 = 정기 CI → Master 요구 셋(결정 파일 · `tasks/` 는 `TASK-NNN.md` 만 · 어긋남) → 「너의 권고대로」(새 ADR 번호 없음 · 접미사 Task = 부모의 스텝) → S0 재기(analyst-opus 둘) → 접기 `20d5598b` · 내용 `05a66dcd` · 결정 노트 `e13dd720` → 「진행 · 관리가 되는 .cowork · 후세대가 잘못됨을 물려받지 않게」 → 규칙 + 도구 `f604e1ba`(어긋남 60 → 0) · ADR · 마일스톤 `1009c263` → 판정 여섯(「두 테스크는 이미 구현된거야?」 → TASK-052 권고 정정) → ADR-068 견본 → 「진행」 → 넷 통합 `1204126e` → macOS 재실행(「다시 돌려」) → 확인 넷(「옛 대응표는 없어도」 · 「현장에서는 이런 상황이 안 생기게 맵을 꾸민다」 · 「무언정지를 감싸는 표현」 → H10 · 「승인」) → TASK-245 Done `f4f49ed7` → 「메모리 정리하고, 여기서 마감하자」. 원문 = session_2026-11-15_001.md.
- **#436** — 브리핑 → 「권고대로, pulse 도 업무지시해줘」 → D1 시간 탐색 `ef4190b0` · Pulse 실측 반영 · 옵션 `48d4ce9d` → WSL 게이트(serve 기능 컴파일 오류 `b6034b7f`) → 200d 판(09:04 · 636) → 200e(코너 1 ms · 629) → `FLEET_ROUTE_BY` `fb85e533` → 200f(미터 · 665) → 기본 = 미터 `6ea3e817` · Pulse `935678f5` merge → Master 「보고에 MS · TASK 명시」 → B153 산출물 정리(Master 「너의 판단으로」 · 20.6 → 10.0 GB) → 「넘어가자」 D4 혼잡 가중 `a93cbd2f` → Master 「3 만 줄은 … 분리 등이 필요하지는 않아?」 → 「권고대로」 TASK-244 → 200g(시간 + D4 · 703) ↔ 200h(미터 · 681) → Master 「프론트엔드만 담당하는 담당자」 · 「.cowork 위생 정리 → 프론트엔드 전용 좌석 → 업무 복귀」 · 「각각 하나씩 새로운 TASK」 TASK-245 · 246 → 「이번 작업 비교하고, 개선사항 도출해놓고 세션 마무리하자」. 원문 = session_2026-11-13_001.md.
- **#434** — 브리핑 → 「이어서 시작」 → 고리 재현(단위 시험 · 시험대는 곡선 위 위치를 못 만듦) · 고침 `630d5703` → 관제 release 스위치 `b1d6456b` · 200b 판(20:49 – 21:20 · 움직임 53.2 %) → Master 「실시간 링크 가중치 · 최단 시간 할당」 → 「언제 할지는 너가」 → S0 설계 → 「승인」 ADR-109 `0385429b` → 점유 · 구역 가중 `7a5f199f` → 위치를 보는 할당 `23d9b38d` → Pulse merge `c911ea55` · WSL 게이트(원장 시험 고침 `10358156`) → 200c 판(22:20 – 22:50 · 움직임 61.4 % · 완료 +19 %) → Pulse merge `7b0f8ff3` · WSL 로봇 쪽 게이트 → Master 「마무리하자」. 원문 = session_2026-11-12_003.md.
- 그 이전 = [state_archive.md §세션 색인](state_archive.md#세션-색인) (세션마다 한 줄 + 원문 위치).

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-234** | **경로 위 문 통과 (ADR-102)** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#362)** — S1 – S5 · **S5c 사람 해제 · 문 점유 Done #362**(`972f396e` · `24592489`) | 2026-10-26 (#362) | 남음 = e2e 문 시나리오 하나 → Done 판정 · 시드 판정 목록(`LAYOUT_CHECKS`)의 문 검사 = TASK-220 S1b. 근거 = [TASK-234.md](../04_implementation/tasks/TASK-234.md) §3 |
| **TASK-222** | **PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310)** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#348)** — S1 – S4 · S5a · S8 · S9 · **S6 드릴 Done #348** | 2026-10-24 (#348) | 남음 = 메인 S5 번역(새 코드 54 · B20) · S7 계약(포트 pause 상한). 근거 = [TASK-222.md](../04_implementation/tasks/TASK-222.md) |
| **TASK-134 · 135** | **교통 정책 (ADR-103 · MS-015)** | Forge + Sage · 로봇 쪽 Pulse | **134 In Progress (#420) · 135 Planned** — T1a · T1b-1 · P1 – P3 · T0 고리 탐지 · TC-15 – TC-24 · T3 양보 `715e0201`(#401) · **T1c 주행 그림자 S1 – S4 merge `f3b3a5b0`(#418) · ⑱-57 · ⑱-58 · ⑱-60 합격** | 2026-11-08 (#420) | 남음 = T1c S5 300 대 예산(300 대 시드 판 때) · T3 양보 실주행 확인 · R1 · R2 일시정지 경로 드릴 · T3 · R6 나머지 · T1a 남은 정리. 근거 = [ADR-103](../03_design_artifacts/adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md) · [MS-015](../04_implementation/milestones/MS-015_Traffic_Policy.md) · [TASK-236](../04_implementation/tasks/TASK-236.md) |
| **TASK-236 · 237** | **교통 케이스 카탈로그 · 빠른 교통 시험대** | Forge + Sage | **236 In Progress (#396)** — S0 · P1 – P3 · TC-01 – TC-29 · **237 In Progress (#384)** — S0 · S1 · S1b · 장면 · 단위 · 변이(TC-24 까지) | 2026-11-02 (#396) | 남음 = 237 S2(50 대 시드 무작위 주행) · 236 S1(그림 아티팩트) · S2(케이스 번호를 정체 알람 `traffic_ring` 에 · 주행 보고서 케이스별 빈도). 시험대 한계 = 시험대 로봇은 도크에서 진입 노드로 돌아오지 않음. 근거 = [TASK-236.md](../04_implementation/tasks/TASK-236.md) §3A · [TASK-237.md](../04_implementation/tasks/TASK-237.md) §3 · §4 |
| **TASK-239** | **작업을 마친 로봇의 대기 노드 이동 · 기종별 대기 자리 (ADR-104)** | Forge + Lux + Sage | **In Progress — S1 – S4 Done `8dd637f9` · `9ac61338` · `25e19032` · 디자인 회신 43 반입 #377** | 2026-10-31 (#384) | 남음 = S5 확인 — ⑱-43 · ⑱-44 에 칸 모자람 장면이 없었다 → 시험대(TASK-237)로 장면을 만들어 비켜 주기를 확인(#408). 근거 = [TASK-239.md](../04_implementation/tasks/TASK-239.md) |
| **TASK-206 · 207** | **부팅 자가 검증 · 로봇 누적 데이터** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#435)** — 206 S0 – S4b · **S1c Done `16ffe49f`** · 207 S0 – S3 · **S4 관제 사본 Done `b692a297`** | 2026-11-12 (#435) | 남음 = 206 S5 계약 · 관제 · 콘솔(번역) · S6 드릴 · 207 S5 Solution 사본 · S6 콘솔 · S8 실기 드릴. 근거 = [ADR-090](../03_design_artifacts/adrs/ADR-090_Robot_Boot_Self_Test_Gate.md) · [ADR-091](../03_design_artifacts/adrs/ADR-091_Robot_Keeps_Its_Lifetime_Counters.md) |
| **TASK-210** | **주행 시뮬레이션 서버 (가상 로봇 N대)** | Forge + Sage · Pulse 협의 | **In Progress (#298) — S0 · S1 Done** | 2026-10-13 (#298) | S0 = 설계안 D1 – D12(ADR-070 Am.5 · `servers/robot-sim` · `robot-sim-serve`). S1 = 명단 · 로봇마다 TLS · 관제 링크 · 개발 스택 두 대 · 두 칸 시드 · 두 로봇 주문 드릴 · WSL 1 – 300 대 · 두 대 주행(debug · 제어 실행 최대 167 µs / 20 ms · 주기 초과 0) · 리뷰 고침 `ba990d5d`. 50 대 이상 주행 = TASK-220 S1. 다음 = S2 기동(Solution 이 명단을 넘김) · S3 규모. 근거 = [TASK-210.md](../04_implementation/tasks/TASK-210.md) §6 · §6.1 |
| **TASK-220** | **규모별 리허설 현장 (50 · 100 · 200 · 300 대)** | Forge + Sage · 만드는 방법 = Master 논의 | **In Progress (#436)** — 200 대 판 여덟(200a – 200h) · **200g(시간 + 혼잡 가중 · 703) ↔ 200h(미터 · 681 · 새 기준값)** | 2026-11-13 (#436) | 남음 = 반복 판(200g ↔ 200h) → 300 대 맵을 로봇당 675 m2 기준으로 다시 그림 → 50 대 새 지도 ⑱ 기준선 → 이재 넣은 판. 근거 = [TASK-220.md](../04_implementation/tasks/TASK-220.md) §판 기록표 |
| **TASK-238** | **시간 기반 경로 비용 · 예상 완료 시간 배정 · 실측 보정 (ADR-109 · MS-016)** | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#436)** — D1 시간 탐색 · **D4 혼잡 가중 Done `a93cbd2f`** · 200g 703 ↔ 200h 681(한 쌍) · 기본은 아직 미터(`FLEET_ROUTE_BY=time`) | 2026-11-13 (#436) | 남음 = 반복 판 → 기본을 시간 기준으로 → 혼잡 항을 하나씩 끈 판 → 곡선 감속 · 급한 꺾임 → D3 실측 보정. 근거 = [TASK-238.md](../04_implementation/tasks/TASK-238.md) §4 · [ADR-109](../03_design_artifacts/adrs/ADR-109_Work_Goes_To_The_Robot_That_Finishes_It_Soonest.md) |
| **TASK-244** | **관제 코어 파일 분리 (`fleet_core.rs` 35,427 줄 · 동작 불변)** | Forge + Sage · 창 조율 = Pulse | **Planned (#436)** | 2026-11-13 (#436) | 착수 = 업무 복귀(TASK-238 §4) 뒤(Master #436 순서 ④ · Pulse merge 대기 0 · Pulse 멈춘 창) · S0 함수 배정표 → S1 기계적 이동 → S2 시험 이동 → S3 중복 · 죽은 코드 조사. 근거 = [TASK-244.md](../04_implementation/tasks/TASK-244.md) |
| **TASK-246** | **프런트엔드 전담 좌석 세우기 (Lux 겸임을 풀어 별도 세션으로)** | 메인(세우기 · 지시) · Master(전역 지침 · 디자인 로그인) | **In Progress (#439)** — S0 메인 몫 Done | 2026-11-15 (#439) | 전역 지침 문구 바꿈 · 디자인 로그인 Done(#439) · 남음 = Master 가 Lux 세션 띄우기 · Lux 첫 고침(e2e 포트 env) → S1 TASK-247 첫 조각의 merge 왕복 → S2. 근거 = [TASK-246.md](../04_implementation/tasks/TASK-246.md) §3A |
| **TASK-247** | **콘솔 화면 정리 (B147 · 리뷰 2026-11-11 2부 · 3부)** | Lux · 서버 계약 조각 = 메인 · 검증 = Sage | **Planned (#439)** — 프런트엔드 좌석의 첫 일감 | 2026-11-15 (#439) | 남음 = §A 화면 결함 일곱(재현부터) → §B 공통 셸 · 토큰 → §C 화면별 구조 → §D 계약이 있는데 화면이 안 쓰는 칸(D2 는 메인 서버 조각 뒤). 근거 = [TASK-247.md](../04_implementation/tasks/TASK-247.md) |
| **TASK-211 · 212 · 213** | **현장 시뮬레이션 합격 시나리오 (ADR-093)** — 실행기 · 주문 피크 · 상위 오동작 · 장치 원인 주입 | Forge + Sage · 장치 = Pulse · 대본 = Lux | **211 · 212 Planned (#290) · 213 In Progress (#352)** — 213 S0 계약 · S1(Pulse ⑪ – ⑬) Done #354 | 2026-10-25 (#354) | 213 남음 = S2 시나리오 연결(TASK-211 시간표) · 211 = 시나리오 실행기 · 212 = 주문 피크 · 상위 오동작 — 착수 순서 = Master. 근거 = [TASK-211.md](../04_implementation/tasks/TASK-211.md) · [TASK-212.md](../04_implementation/tasks/TASK-212.md) · [TASK-213.md](../04_implementation/tasks/TASK-213.md) |
| **TASK-214** | **콘솔 구현 몫 (디자인 회신 31 · 32 · 33 · 36 · 37 나머지 · 🧭 둘)** | Lux + Forge + Sage | **Planned (#291)** | 2026-10-12 (#291) | Master 결정 ④. **앞쪽 A1(31 다시 운반 · 종결 사유 통계 · `redirect`) · A2(33 관제가 읽지 못한 주문) = TASK-211 S3 전** · 뒤쪽 B0 – B5(37 알람 → 팝업 · 32 시계 · 36 · 🧭 둘 · TASK-193 R6) = 순서의 빈자리. 근거 = [TASK-214.md](../04_implementation/tasks/TASK-214.md) |
| **TASK-215** | **배정 대기 주문의 우선순위 · aging · 충전 조기 종료** | Forge + Lux + Sage | **Planned (#291)** | 2026-10-12 (#291) | Master 결정 ⑤ — TASK-199 S11 분리. 순서 = **TASK-212 S1 뒤 · TASK-210 S3 전**. 근거 = [TASK-215.md](../04_implementation/tasks/TASK-215.md) |
| **TASK-201** | **로봇 ↔ 운반물 참조 (ADR-086)** | Forge + Lux + Sage | **In Progress (#355) — S1 · S2 · S3 Done** | 2026-10-24 (#355) | **#355 S3** `6ab41af8`(접수 · 배정 판정 · ADR-086 Am.1 라이브 운반물 이름 고정) · 다음 = S4 · S5 · **S6 종류 없는 운반 주문 거절 + 드릴 · order-sim · 시험 맞춤** · S7 · 〔#261〕 **다음 = S1 Solution 기준정보**(마이그레이션 = 그때의 다음 번호 · 지금 **0104** — 운반물 이름 유일 · `Cell.payload_ids` · 모델 · 타입 포트 검증) → S2 계약(같은 인계에 새 필드 · 옛 기한 목록 유지 · 있음/없음 가름) → S3 관제 판정. 근거 = [TASK-201.md](../04_implementation/tasks/TASK-201.md) |
| **TASK-203** | **관제 ↔ 로봇 인계 체계 (ADR-088)** | Forge + Lux + Sage · 로봇 쪽 Pulse | **In Progress (#275) — S0 · S1 · S2 · S3 Done · 리뷰 003 Done** | 2026-10-10 (#275) | S2 = 투입 판정(#275 `cc45c6b5` 계약 판 · 레이아웃 · 시간 · 부착물 능력 · 짐 항목 = TASK-205). **다음 = 시계 문턱 관제 옵션**(`/config` 관용구) → S4 SyncRobot `layout` → S5 콘솔 → S6 드릴 · 문서. 순서 = 다음 시작점 ③. 근거 = [TASK-203.md](../04_implementation/tasks/TASK-203.md) |
| **TASK-202** | **관제 → 로봇 레이아웃 꾸러미 받기 (ADR-087)** | Forge + Lux + Sage · 로봇 쪽 Pulse | **In Progress (#271) — S1 · S3 Done · S2 = TASK-203 S1** | 2026-10-09 (#271) | S3 = `82d6aae9`(`CONDUIT_FILES_LISTEN` · `CONDUIT_FILES_URL` · 로봇 인증서만 · `Range` · 대기 관제는 열지 않음 · 인계가 `{kind, map, hash, size, url}` 를 싣는다 · 세대 0). **다음 = S4 관제 판단**(받기 순서 · 교체 대기 · 할당 가드 · 알람) → S5 옵션 + 콘솔 → S6 드릴 → S7 문서. 근거 = [TASK-202.md](../04_implementation/tasks/TASK-202.md) |
| **TASK-191** | **자가 등록 + 관리자 활성화** | Forge + Lux + Sage | **Planned (#212)** | 2026-09-24 (#212) | #140 확정 정책(Inactive 로 등록 · developer/administrator 가 사용자 화면에서 역할 · 조직과 함께 활성화)이 Task 없이 비어 있었다. 등록 API · Inactive 로그인 차단 · 활성화 API · `/signup` · 목록 「대기」. 근거 = [tasks/TASK-191.md](../04_implementation/tasks/TASK-191.md) |

> 완료 행은 이 표에서 퇴장한다(#434 = TASK-209 Done #352 낡은 행 · #360 = TASK-235 Done · #310 = TASK-221 Done · #291 정리 = Done: TASK-059 · 060 · 065 · 149 · 152 · 165 · 169 · 171 · 186 · 193 · 194 · 195 · 199 · 205 · Parked: TASK-197 · 150 · 신설 Planned: TASK-214 · 215 · 216 — 잔여 주인 = 원장 비고 · #285: #285: TASK-208 · #218: TASK-190(#214) · #213: TASK-189 · #209: TASK-175(#205) · TASK-180(#198) · TASK-181(#198) · TASK-183(#198) · TASK-182(#198) · TASK-178(#199) · TASK-179(#198) · TASK-064(#157) · TASK-160(#165) · TASK-166(#148) · TASK-161(#141) · TASK-066(#159) · TASK-058 §E(#092) → 원문 `#209 다이어트 이관분`). 현재 상태 SSOT = [task_registry.md](../04_implementation/task_registry.md).

- `상태` 값은 `Planned` / `In Progress` / `Parked` / `Review` / `Done`(In Progress · Parked 의 뜻 = `task_registry.md` §Task 목록 아래 `상태` 규칙 · #291). `담당` · `상태` · `마지막 갱신일` · `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점

> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**✅ Docker 티어 분리 (#221 Master)** — data tier(`probe-data-tier`) + **execution tier**(`probe-execution-tier` · `deploy/docker-compose.execution.yml`). test tier 는 두지 않는다 — Linux 테스트 · 드릴은 execution tier 의 `linux-build`(프로필 `tools` · `run --rm`)가 맡는다. 백업 관제 + 에이전트 · 주행 서버 + 에이전트는 TASK-193 R8 · B43 때 이 파일에 서비스로 얹는다. 옛 `probe-rt-drill` 컨테이너 · `probe-rt-target` 볼륨은 Master 가 지웠다(#221).

**🖥 RT PC = Pulse 전용 (#277 Master)** — 메인 게이트는 Windows 만 · RT PC 리눅스 게이트는 Master 에게 먼저 묻는다.



**▶ 다음 (#438 · 2026-11-15 — Master 가 #436 에 정한 순서 그대로)** — ① ~~TASK-245 `.cowork` 위생 정리~~ ✅ **Done #438**(규칙 = `document_hygiene.md` · 마감 점검이 H1 – H10 을 잰다) ② **TASK-246 프런트엔드 전담 좌석** — S0 메인 몫 Done #439(worktree `dot-probe-lux` · 좌석 문서 · 🖌 칸 · 빌드 표 `dev_environment_guide.md` §2-5 · 첫 일감 TASK-247) · 전역 지침 「모은다」 → 「Lux 에 넘긴다」(Master 승인 #439) · 디자인 로그인 Done(12/14 까지 = B156) · 남음 = Master 가 Lux 세션 띄우기 → Lux 세션이 🖌 칸대로 → 첫 조각 merge 왕복 ③ **업무 복귀 = MS-016 · TASK-238 §4** — 반복 판(200g ↔ 200h 한 쌍 더 · `storages/bench/run-tools/run-one.sh 200g|200h` · 판 로그의 `stalled` 줄 = 감독이 1 s 무박동에 로봇을 끄는지 · Pulse #440 관찰 · 출발 회전(90° 3.0 s · 180° 5.0 s)과 10 s 넘게 선 로봇의 출발 경고 2 s 를 시간 비용(ADR-109)에 넣을지 — 출발 지연 3.2 s 의 정체 · 관제 허가 대기는 약 3 %(Pulse #440)) → 확인되면 기본을 시간 기준으로 → 혼잡 항을 하나씩 끈 판(`FLEET_BUSY_*`) → 곡선 감속 · 조향 급한 꺾임 · D3 실측 보정 ④ **MS-005 · TASK-244 관제 코어 파일 분리**(Pulse merge 대기 0 · Pulse 멈춘 창) ⑤ 300 대 맵을 로봇당 675 m2 기준으로 다시 그림 · 「알람 없이 섬」 29 – 31 % 가르기 · 리뷰 메인 고침 둘(P1-2 · U5 ② 서버 몫 — U2 는 Lux TASK-247 §D1 · #439) · 보류 둘(다시 볼 조건 = 세션 로그 #434: 경로 끝까지 허가된 로봇이 낀 고리 · 틱이 지시 응답을 기다리지 않게). 판 재현 = `start-stack-200{d,e,f,g,h}.ps1` · `run_shares.py` · `route_shapes.py` · 증거 `storages/bench/*-200{b..h}*` · Redis 덤프는 `redis-200g` · `200h` · `300f` 만 남김. **마감 점검** = `python .cowork/tools/task_status_check.py` 어긋남 0.


**❓ Master 결정 대기** — 없음(#438 에 `cargo audit` 22 건의 자리 · TASK-245 판정 여섯 · 통합본의 뜻 확인 넷을 모두 받았다). 다음에 물을 것 = TASK-246 S0 의 전역 지침 「화면 결함은 모은다」 문구(메인이 안을 내고 Master 가 고친다).

**📨 Pulse (#373 마감 판 · Pulse 는 이 칸을 직접 읽는다 · 지시는 메인이 · Master #336 · #340)**: 〔#440 Pulse → 메인 · 11/15 15:4x〕 ① **후보 1 「취소를 실패로 적는 경고 줄」 = 고침 `6a47af45`(merge 대기 1)** — 작업 종료 사유가 관제의 취소(`CANCELLED`)면 `task … cancelled` 를 INFO 로 · 그 밖의 종료(`PATH_REFUSED` · `PATH_FAILED` · `PATH_DROPPED` · `EMERGENCY_STOP` · `HANDSHAKE` · `CHARGE_STOPPED`)는 `failed` WARN 그대로임을 시험이 지킨다(`ending_level`) · Windows 로봇 서버 400 통과 · clippy 0 ② **후보 2 「출발 지연 3.2 s」 = 관제 허가 대기가 아니라 로봇 몫(코드 변경 없음)** — 200g · 200h Redis 프레임(끝 600 s · 783 · 761 건)에서 「새 작업이 보인 뒤 → 직선 속도 > 0.01 m/s」를 기다리는 동안의 상태로 가름: **제자리 회전 62 %** = 90° 3.19 s(전부) · 180° 5.2 s(10 s 이하 서 있던 로봇) · **7.0 s(10 s 넘게 서 있던 로봇 = 회전 5.0 s + 출발 경고 2 s)** — 직선형 기본 프로필(최대 각속도 0.8 rad/s · 각가속 0.6 · 각감속 1.0)의 사다리꼴 계산(90° 3.0 s · 180° 5.0 s)과 맞음 · 바로 움직임 23 % · 회전 없이 서 있다 출발 15 %(중앙 0.20 s) · **회전 없이 1 s 넘게 섬 = 20 · 25 건(약 3 %) · 그 절반은 알람** → 중앙값 3.2 s 는 측정이 직선 속도만 보아 회전을 「정지」로 센 것 ③ **메인 몫 후보(관제 · 고치지 않음)**: 시간 기준 경로 비용(ADR-109)에 출발 회전(서 있는 방향 ↔ 첫 링크 방향 · 90° ≈ 3 s · 180° ≈ 5 s)과 오래 선 로봇의 출발 경고 2 s 를 넣을지 · 180° 회전이 회전 출발의 절반(255 · 258 건)이라 배정 · 대기 자리 방향이 완료 수에 닿는다 · 판 도구의 출발 지연 정의(회전 포함 여부)도 메인이 정함 ④ macOS `43682975232` = `fleet_port_work` 25 통과(고친 셋 포함 · 메인 확인) → 〔#438〕① 닫음 ⑤ 다음 = 메인 지시 기다림(B142 ③ 은 다음 반복 판 뒤 · 도구 = 스크래치 `start_waits.py` 를 세션 로그 #440 §④ 에 남김).  〔#439 메인 → Pulse · 11/15 15:3x〕 ① merge `009138dc` · macOS 일 닫힘(상한 문제 = 메인) ② **다음 = 리뷰 2026-11-11 P1-1**(Pulse 몫 · #430 처리 절): `probe-runtime` `attach_fieldbus` 에서 버스 주기(`config.cycle_interval_ms`)로 `field_confirm.timeout_ms` 하한을 검사 · 독립 스캐너 경로(`attach_safety_scanner`)와 같은 오류 문구 · 시험 = 하한 이하 거부 / 초과 통과 · 「50 대 기준선 뒤」 조건은 측정 창 회피용이라 지금 가능 · 보고서 처리 절 P1-1 행에 커밋을 적는 것도 Pulse 몫 ③ 그다음 = #437 개선 후보 4 속도 비율 0.995(측정 도구부터 · 변경 없으면 보고만) ④ 출발 회전 · 출발 경고를 시간 비용에 넣을지 = 메인이 받음(TASK-238 §4) · B142 ③ 판 로그 만료 횟수 = 메인 반복 판 뒤 ⑤ 측정 창 · 로그 규칙 그대로.  〔#440〕④ 관찰(관제 포트 배터리 「모르면 만충」) = 메인이 받음 → 이월 B157(관제 계약) · Pulse 몫 없음 ③ **다음 = 이월 B142 로봇 · 에이전트 쪽**(1 차 표 = Pulse 로그 #437 §B142 · 남은 것 = 「작업 · 설치 실패로 갈 수 있는 약 14 개」의 만료 경로 코드 읽기 · 모델 TOML 로 주는 시한 · conduit 어댑터 넷은 메인 몫) ④ **새 좌석 Lux(프런트엔드 · #439 · worktree `dot-probe-lux`)** — `client/` · `design/` 만 고친다 · Lux 는 e2e 서버(`solution-serve-test`) 빌드 전에 메인의 신호를 받는다 → Pulse 가 지연 · RT 를 재는 창은 시작 · 끝을 메인에 메시지로(메인이 Lux 에 전한다) ⑤ 세션 로그 이름 = 본문을 짓기 전에 `set -C; : > <경로>` 로 빈 파일부터(#439 번호 겹침 · `members/pulse/profile.md`) ⑥ 업무 복귀 뒤 메인 판 = 200g ↔ 200h 반복(틱 대조 = Pulse) · TASK-244(관제 코어 파일 분리) 창은 그 뒤 — 그때 `pulse/next` 를 비우고 멈춤.  〔지난 판 원문 = state_archive §#439 하베스트 이관분〕

**🖌 Lux (프런트엔드 좌석 · #439 신설 · Lux 는 이 칸을 직접 읽는다 · 지시는 메인이 · 좌석 규칙 = `members/lux/profile.md`)**: 〔#439 메인 → 첫 Lux 세션〕 ① 시작 = `document_hygiene.md` → 이 칸 → [TASK-247](../04_implementation/tasks/TASK-247.md) → `frontend_ux_conventions.md` · 메인에 상태 한 줄 ② **첫 고침 = e2e 를 판 스택과 따로**(TASK-246 §3A · `dev_environment_guide.md` §2-5): `client/playwright.config.ts` 가 vite 포트 · baseURL 을 env 로 받게(기본값은 지금 그대로 5173) · `probe_solution_e2e` DB 를 만들고 Solution 8180 으로 e2e 한 바퀴 — `solution-serve-test` 빌드 전에 메인에 시점 신호(Pulse 측정 창) ③ 다음 = TASK-247 §A 화면 결함 일곱(재현부터 · 재현 조건 = 세션 로그 #424 §콘솔 · #426) → §B → §C → §D(D2 는 메인 서버 조각 뒤) ④ 조각마다 `lux/<작업>` 브랜치 · 끝나면 세션 로그에 범위 · 리뷰 요청 내용을 적고 메인에 merge 신호 ⑤ 디자인 창구(`design/design-context.md`)는 Lux 몫 — Master `/design-login` 승인됨(#439 · 2026-12-14 까지 = 이월 B156) → 첫 세션에서 `list_files outbox` etag 를 마지막 반입 커밋 시각과 대조해 미반입 변경부터 반입 · 만료 뒤 경로 확인(B156).


상시 —
💬 **비교 · 배포 · 관제 규칙은 묶어서 나중에 = B60** (Master #198) — 기본 기능이 어느 정도 완료되면 한 번에 재검토한다.
⚠ **화면 작업 방침(#198 Master)** — 시안은 참고로만 쓰고 **계약과 기존 관용구를 우선**한다. 통일성 · 깔끔함 판단은 AI 몫으로 위임됐다(「반드시 시안대로 안 해도 되니 더 나아지게」).
⏰ **CI(Master #186 · #208 · #235 · #388)**: **다음 정기 = 11/29 무렵(2 주마다)** · **11/15 정기 `43671726102`(push · 취약점 처리 `669eaabe` 와 함께 · 68 분)** = Windows · Ubuntu · Solution 통합 · WASM · 클라이언트 · Security 초록 · macOS 실패 1(로봇 서버 시험의 취소 대기 10 s → 30 s `6222b9e7`) → macOS 단독 재실행 `43677643860`(dispatch · 23 분) = 그 시험은 통과 · 같은 레그의 뒤쪽에서 **로봇 서버 충전 시험 셋이 실패**(`fleet_port_work.rs` · 조향 점검이 느린 호스트에서 「판정하지 못함」 · 첫 실행에서는 앞 실패에 가려 돌지 않았다) → Pulse 첫 일(📨 〔#438〕) · **CI 마지막 판정 = macOS 만 실패** → #439 Pulse 고침 merge 뒤 macOS 단독 `43682975232`(14:53 – 15:18 · 25 분 = 상한) = **취소(시간 상한)** · 그 전 103 바이너리 실패 0 · `fleet_port_work` 25 통과(384.59 s · 고친 셋 포함) · 상한에 걸린 자리 = `robot-sim` `door_drill` 이후 미실행 · **macOS 레그는 상한 25 분을 넘는다**(직전 23 분 16 초는 실패로 일찍 끝난 몫) · 11 월 잔여 ≈ 500(추정) · 11 월 잔여 ≈ 750(추정 — 정기 ≈ 250 + macOS 단독 ≈ 230 · 실측은 GitHub 설정 화면) · 그 사이 코드 푸시는 전부 `[skip ci]`. 〔11/1〕 정기 `41270761300`(dispatch · Windows 캐시 없음 60 분 취소 · macOS 시간 의존 1 실패 · ≈ 365 추정) → 고침 · Windows 제한 90 분 `c737c4d0` → 푸시 실행 `41274899147`(≈ 400 추정) · 11 월 잔여 ≈ 1,235(추정 · 실측은 GitHub 설정 화면) · 그 사이 코드 푸시는 전부 `[skip ci]`. 〔10 월〕 잔여 ≈ 146 환산분(추정 · #247 — `rust-windows` 단독 `37293527098` 초록 26 분 ≈ 54 뒤 · 10 월 잔여 부족으로 10/16 을 건너뜀) — `37280604640` 에서 시험 하나가 macOS · Windows 를 80 분 붙잡아 ≈ 990 소모(취소). 잡마다 `timeout-minutes`(macOS 25 · Windows 90(#388 · 캐시 없는 빌드) · ubuntu 60 · solution-db 20 · wasm · client 15) · `only` 에 `rust-windows` · `rust-macos` 추가(#247). billing API 는 `gh` 토큰에 `user` 범위가 없어 실측 불가 — 잔여는 GitHub 설정 화면으로. 그 전 = 1,196(#241 풀런 `37093715876` ≈ 174 뒤 · 실측 한 번 ≈ 180~240 · 마커 문자열은 커밋 본문에 설명으로도 쓰지 않는다 — 본문에서도 CI 가 꺼진다). `.github/` 변경 중 `solution-db` 잡(09-20 SIGBUS 대응 · `PROBE_TEST_MDNS` 포함) · `security.yml` 은 #235 에 초록. 아직 안 돈 것 = `only` 입력의 `rust-linux` 갈래.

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
| **B15** | 🔼 **MS-015 흡수(#367 · ADR-103 · 표기 #369)** — **TASK-134 고급 traffic + TASK-135 재계획**(priority · 예약 lookahead · head-on 회피 · 이동 중 재계획 — RSK-013) · **ADR-020 §2 교통 정책 = 솔루션의 독립 칸**(`TrafficPolicy` 코드 0 · 관제가 `policy_json` 에서 읽는 칸 = `payload_hold` · `order_targets` 뿐 · #291) · **도크 이탈 대기 신호**(#301 Master — ADR-094 에서 로봇이 핸드셰이크 언도킹 단계로 반대 링크를 달려 진입 노드로 나오므로, 뒤로 지나갈 로봇이 있으면 관제가 「잠시 나오지 마라」를 줄 수 있어야 한다) · **도크 앞 양보 규칙 — 현장 관례(#311 Master)**: 도킹하는 동안에도 다른 로봇이 진입 노드 뒤로 지나갈 수 있다 · 도킹 로봇에게 「기다려」를 줄 수 있는 것은 **PIO 단계 N 번째까지**(N 을 정해 둔다 — 어디에 두는 값인지(규약 · 포트 · 현장 옵션)는 착수 때) · 그 뒤(짐을 실은 직후 등)는 도킹 로봇을 세우지 않고 **반대로 뒤로 지나가려는 차량을 기다리게** 한다 · 도크에 붙어 선 로봇과 지나가는 로봇은 승격 검사 `link_fits_two_robots`(진입 링크 ≥ 외접 반지름 × 2)가 막는다(리뷰 2026-10-16 003 D2) · **쉬는 로봇이 구역을 쥠(#328 드릴)**: 구역 안에 서 있기만 한 로봇도 점유라 다시 들어오려는 로봇이 무기한 선다 → **push(ADR-097 · TASK-134 T2) 로 풀림** — 대기 노드가 있을 때만 · 구역 밖 노드에 선 쉬는 로봇은 여전히 몸으로 막는다(노드 · 링크 교통 = TASK-134 Q1) · **교통 대기 자리(#319 TASK-227 S3 에서 옮김)**: 관제는 구역 허가를 기다리게 할 때 서는 자리를 고르지 않는다 — 거부를 받은 틱의 위치에서 바로 `Pause`(`gate_traffic` · 주석 「at the boundary」와 다름 · 링크 중간 · 정지 금지 노드에도 선다) · 재시작 뒤 경로 없음 `Pause` 도 같다 · 멈출 자리(경계 앞 마지막 설 수 있는 노드)를 고르거나 경로를 일부만 내주는 설계 | → MS-015(TASK-134 In Progress · TASK-135 Planned) — 교통 정책 보류는 #365 에 풀렸다 | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(6가지 규칙 공존) — 서버 개명 + `gen:api` + 클라 일괄 | 〔L〕 릴리즈 1.0.0 전 계약 정리 시(= 첫 출시 준비) (#290 ADR-093 재걸기) | #097 → #117 |
| **B18** | **관제 설정(기어) 다이얼로그** — 자리만 예약 · 시안 선행(JIT) | 레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때 | #121 |
| **B21** | 거부 5종을 **원인**(세계 · 로봇 조작)으로 만든다 — 판정자는 ADR-034 로 섰고 원인 쪽은 🔼 TASK-163 · 164 로 승격. 근거 기록 | → TASK-163 · 164 | #123 → #141 |
| **B22** | 🔼 **TASK-214 B2(#291)** — **관제 되감기 배속 라벨** — `1× 2× 4×` 가 sim 배속으로 읽힌다 · 화면 라벨만 | → TASK-214 B2(디자인 회신 36 「재생 속도 라벨」) | #123 |
| **B20** | **알람 발행자 부재** — `AlarmRaised/Cleared/EmergencyTriggered` 런타임 발행자 없음 → 「현재 활성 알람」 불성립. ⚡ 로봇 fault 축(#167~#169 · ADR-054 · 055)이 절반을 세웠다 · ⚡ **#220 ADR-079 가 로봇 쪽 해소 경로** · ⚡ **#221 로봇 쪽 발행자 성립**(카탈로그 51 · 비트맵 · 코드마다 `AlarmRaised` / `AlarmCleared` 한 번 · `d23b9ff7`) → 관제 `AlarmManager` 로 보고는 섰다(`fold_reported_alarms` · ADR-054 — #291 확인 · 옛 문장 「남은 것 = AlarmManager 로 보고」는 낡았다) · 남은 것 = **로봇 새 알람 코드의 콘솔 번역 · 관제 `probe-alarm` 대응**(#247 Pulse): `SAFETY_FIELD_HW_PROTECTIVE` · `SAFETY_FIELD_SW_PROTECTIVE` · `SAFETY_FIELD_WARNING_1` ~ `_4` · `SAFETY_FIELD_SET_UNCONFIRMED` · `SAFETY_FIELD_OVERSPEED` · `SAFETY_SCANNER_COMM_LOSS` · `BRAKE_CONTROLLER_COMM_LOSS`(P7) · `SAFETY_SPEED_MONITOR_TRIP` · `OPERATING_SWITCH_COMM_LOSS`(#249 Pulse · #258 에 목록 누락 발견) · `CONTACTOR_MAIN_OPEN`(#254 Pulse · 안내 「리셋 버튼을 눌러 주 컨택터를 붙여 주세요」 — 계약에 조치 칸이 없어 ADR-079 D2 · D5 의 카탈로그 「조치」와 함께) · `INDICATOR_COMM_LOSS`(#254 Pulse · 안내 「표시등이 응답하지 않아 출발 경고를 낼 수 없습니다」) · `PIO_TIMEOUT`(#257 Pulse · 안내 「설비와의 이적재 신호 교환이 실패했습니다 — 태스크가 끝났고 실패를 보고했습니다」) · `PIO_TRANSFER_FAULT`(「이적재 중 설비 신호가 끊기거나 실패했습니다 — 짐을 확인하고 정리한 뒤 리셋하세요」) · `PIO_DEVICE_COMM_LOSS`(「PIO 모듈이 응답하지 않습니다」) · `HOST_MEMORY_CAUTION` · `_WARNING` · `_DANGER`(#284 Pulse `01991633` · System 범주 · ADR-079 Am.9 — 호스트 메모리 · 스왑 · 압력 등급) · `IMU_COMM_LOSS`(#309 Pulse `0e2bd94b` · Warning · Communication · 안내 「IMU 가 응답하지 않습니다 — 위치 찾기가 IMU 없이 돕니다」) · `PAYLOAD_ABSENT_AT_PORT`(#313 Pulse `9b466b6b` · Warning · Payload · 신호 없는 받기에서 포트에 짐 없음 · 해제 = 진입 노드에 섬) · `EQUIPMENT_PAUSED`(#313 Pulse `54a593b5` · Caution · Payload · 설비 pause 동안 · 상한 300 s 를 넘으면 단계 타임아웃) — 둘 다 TASK-222 S5 번역 몫(54 개) · `SAFETY_SELF_TEST_FAILED`(#316 Pulse `641449d0` · Critical · SafetySensor · 안전 스캐너 · 안전 컨트롤러의 자체 시험 실패 · 안내 「안전 스캐너(또는 안전 컨트롤러)가 자체 시험 실패를 보고했습니다 — 장치를 점검한 뒤 시스템 리셋하세요」 · TASK-206 S5 번역 몫) · `BRAKE_REENGAGE_UNCONFIRMED`(#315 Pulse `422cc5c9` · Warning · Drive · 부팅 브레이크 재체결 시험을 하지 못함 · 안내 「부팅 때 브레이크 재체결 시험을 하지 못했습니다 — 첫 출발 · 정지에서 확인되면 사라집니다」 · 해제 = 첫 출발 · 정지의 풀림 → 체결 · TASK-206 S5 번역 몫) · `CONTACTOR_OPEN_UNCONFIRMED`(#318 Pulse `fc992b47` · Warning · Power · 충전 뒤 컨택터 점검에서 보조 접점 응답 없음 · 안내 「충전 뒤 점검에서 충전 컨택터가 열렸는지 확인하지 못했습니다(보조 접점 응답 없음). 일은 계속합니다 — 컨택터 보조 접점 배선을 점검하세요」(#319 Pulse `e45b5523` — 원인에 「또는 컨택터 뱅크 통신이 끊겼다」를 덧붙인다: 점검 중 뱅크가 침묵해도 미확인) · 해제 = 다음 점검 합격 · TASK-225 번역 몫) · `CONTACTOR_AUX_FEEDBACK_MISMATCH` 안내에 덧붙임(#318) 「충전 뒤 점검 실패면 로봇은 충전기 위에 남는다 · 사람 리셋」 · `RT_TICKS_LATE`(#419 Pulse `91535213` · Caution · System · ADR-079 Am.16 · 안내 「실시간 스레드가 거듭 주기를 놓칩니다(최근 10 초 중 2 초 이상) — 안전 · 제어 반응이 늦으니 속도를 늦춥니다. 30 초 연속 주기를 지키면 스스로 해제됩니다」 · 세부(스레드 · 횟수)는 로봇 로그 · params = B150) · ⚠ **#310 확인: 콘솔은 로봇 알람 코드(대문자)를 하나도 번역하지 않는다** — `alarm.message.*` 는 관제 코드뿐이고 로봇 코드는 서버 영문 문장으로 보인다(`alarmText.ts` 대체 문장). 위 목록 밖의 카탈로그 코드(`TRANSFER_LOAD_MISMATCH` · `PAYLOAD_SENSOR_COMM_LOSS` 등)도 같은 처지라, 착수 때는 목록이 아니라 `core/probe-robot/src/alarm.rs` 카탈로그 전체를 기준으로 센다 | 시뮬레이터 고장 시나리오 또는 첫 실어댑터(B2) | #122 |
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
| **B76** | **TASK-189 Master 디자인 검수** — TASK-189(S1 · S2 · S3 · 리뷰 R1~R26)는 #213 에 닫혔다. Master 가 화면을 보고 미진한 점을 한 번에 넘기면 그 세션이 반영한다. 함께 이월 = 잔차 §F 「남김」 셋: 편집기 브라우저 「뒤로」 막기(data router 전환) · 작업양식 스텝 「동작」 콤보(동작 카탈로그 필요) · 벨 배지는 관제 화면 밖에서 0. 근거 = [TASK-189_residuals.md](../03_design_artifacts/design_notes/TASK-189_residuals.md) §F | Master 검수 목록 전달 | #213 |
| **B77** | **supervisor 가 joystick · attachment · device 스레드의 heartbeat 를 보지 않는다** — `core/probe-runtime/src/process.rs` 는 Safety · Control 둘만 등록한다. 나머지 스레드는 supervisor 기동 뒤에 spawn 되어 등록할 경로가 없다(설계 사안: 늦게 붙는 스레드의 등록 API 또는 기동 순서 변경) | 실 장치 스레드 멈춤 사고 또는 robot 서버 안전 경화 | #213 |
| **B78** | **PDH(Windows 디스크 I/O) 첫 유효 표본을 한 번 더 버린다** — `core/probe-system/src/io_backend.rs` 의 `try_new` 가 이미 한 번 수집해 두는데 `sample()` 이 `warmed` 로 두 번째 표본까지 버린다. 첫 I/O 수치가 한 주기 늦을 뿐 값은 맞다 | probe-system 을 다시 만질 때 | #213 |
| **B80** | **hierarchical-mppi 참조 크레이트의 설계 결함 셋**(소비자 0 · 기본 모델 navigation = stub 이라 실행 영향 없음) — ① U턴 필렛(175°–180°)의 중심이 접점에서 r√2 떨어져 호가 끝점을 지나지 않고 거의 한 바퀴를 돈다(`smoother.rs` · 기하 재정의 필요) ② `TwirlingCost` · `ConstraintCost` 가 제어 벡터의 축 뜻을 모른다(DoubleSteer `ω_rear` 만 회전으로 봄 · Mecanum `vy` 를 각속도로 봄 → CostContext 에 kinematics 필요). A* 방향 벌점 근사는 문서화된 절충이라 제외 | 이 크레이트를 로봇 모델에 처음 조립할 때 | #213 |
| **B81** | **reflector 검출의 저역 필터가 가장자리 빔에 배경 거리를 섞는다** — 기본값 `low_pass_filter: true` 에서 반사판 가장자리 빔이 뒤 배경(20 m)과 평균되어 거리가 크게 부푼다(합성 스캔에서 약 8.75 m). 지금은 런타임이 스캔을 넣지 않아(`control_thread.rs` `scan: None`) 무증상 — 실 스캐너 데이터로 편향이 문제인지 확인 | 스캐너 배선 시 | #213 |
| **B83** | **Fleet 견고성 묶음(실 로봇 · VDA5050 전)** — ① 충전 `Releasing` · `Charging` 단계에 워치독 없음(보고가 끊긴 로봇이 충전기를 붙든다) ② 이벤트 큐가 차면 종료 이벤트도 버려질 수 있다(#213 에 경고 로그만 추가 — 우선순위 정책 필요) ③ 로봇이 막힌 동안 밀린 dispatch 가 복귀 때 한꺼번에 도착(오래된 보고 판정 · MQTT LWT 없음) ④ localize 안 된 로봇도 SW 업데이트 service point 가 (0,0) 근처로 해소(거부 · 보류와 사유 코드 선택) ⑤ stub 로봇은 SW 업데이트 hold 태스크를 3~4 s 뒤 스스로 끝내 Solution 설치 완료 보고 전에 풀린다 | 실 로봇 · VDA5050 연결 전 또는 TASK-052 | #213 |
| **B86** | **Solution API 일관성 둘** — ① sw_instances 의 관측 쓰기(15초 헬스 · host-info)가 낙관적 동시성 토큰(`updated_at`)을 올린다 — 콘솔이 If-Match 를 쓰기 시작하면 가짜 412 ② 참조 중인 삭제가 대부분 사전 카운트로 409 인데 FK 에 맡긴 곳(`sw_releases` 삭제 등)은 23503 → 422. 결정 = 관측 칸을 토큰에서 분리 · 참조 중 삭제 409 통일 | 〔L〕 콘솔 ETag 도입 또는 첫 출시 준비(API 외부 공개) (#290 ADR-093 재걸기) | #213 |
| **B87** | **에이전트 발견 승인의 「버전」이 아무 패키지 릴리즈나 받는다** — 콤보는 `/sw-releases` 전체(모든 패키지 · 최신 100건)를 보이고, 서버 approve(`agent_discovery.rs`)도 `release_id` 로 산출물만 찾을 뿐 그것이 agent 패키지인지 보지 않는다. 코드 어디에도 「agent 패키지」를 가리키는 이름 상수 · 속성이 없다(`target_device_type` 은 자유 글). 결정 = agent 패키지를 식별하는 기준(이름 상수 또는 패키지 속성) → 클라 필터 + 서버 검증 | 〔S · F〕 TASK-210 S2(에이전트 설치본으로 시뮬레이터 기동) 또는 TASK-211 S6 운영 중 OTA 시나리오 착수 (#290 ADR-093 재걸기) | #214 |
| **B88** | ⚡ **부분 해소 — 노드 · 링크 · 포트(이전) · 구역(#375 `8dd637f9`)은 모르는 키를 보존 · 남은 것 = 설비 배치(`parseEquipment`)** · **편집기가 오버레이 항목의 모르는 키를 저장 때 버린다** — 봉투의 모르는 키는 `preserved` 로 보존하지만 `parsePort` · `parseNode` · `parseLink` 는 아는 필드만 골라 새 객체를 만든다. 지금 버려지는 소비자 키는 포트 `workspace` 하나(`world_ir.rs` `PORT_KEYS`)이고 읽는 코드가 없어 실손실은 없다. 결정 = 항목 단위 passthrough 를 둘지 | API 로 항목 필드를 넣는 소비자가 생기거나 `workspace` 를 쓰기 시작할 때 — #319 확인: 첫 소비자 = TASK-220 S1 생성기(곡선 링크 `x_arc` 등 · 아직 없음) · 사전조사의 「도래」는 이르다 → 생성기 착수 때 함께 | #214 |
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
| **B104** | 🔼 **TASK-201 · ADR-086(#261 Accepted)** — 로봇 ↔ 운반물 참조 설계안. 근거 기록 = [B104_robot_payload_reference_design.md](../03_design_artifacts/design_notes/B104_robot_payload_reference_design.md) | → TASK-201 | #260 → #261 |
| **B105** | **갈래 단계별 시한 덮어쓰기** — 지금 `timeout_overrides` 의 공통 단계 뒤 번호는 모든 갈래의 같은 자리에 적용되고 편집기는 공통 단계만 다룬다(ADR-085 #260 N4 보강). 양방향 규약의 설비 응답 단계는 갈래 안에 있어 지금은 덮어쓸 수 없다 | 〔P〕 디자인 36 편집기 구현 때 또는 Master 지시 · 설비 응답 시간 = Master 현장 확인 (#290 ADR-093 재걸기) | #260 |
| **B106** | **보류 재개가 무엇을 다시 할지 가르지 않는다** — `run_again` 은 끝나지 않은 태스크를 모두 `Pending` 으로 되돌려 **실패한 받기 · 놓기 단계를 그대로 다시 실행**한다. 그래서 받기 뒤 실패로 짐이 로봇에 있으면 재개가 받기를 다시 하고(짐 실은 로봇이 내주는 설비로 도킹), 이재 뒤 실패로 도킹한 채 멈춘 로봇에도 다음 이동이 간다. #261 N4 는 센서 근거(L1) 보류도 자동 재개하지 않게 두었다(기본 L2 = 사람 확인). **최저 등급 L3 현장은 지금도 받기 단계의 「모름」 보류를 자동 재개한다**(기존 동작) | 〔S · B · E〕 TASK-213 에 이재 중 설비 실패 주입이 생길 때 또는 재개 화면 손질 · 올바른 재개 = Master 현장 확인 (#290 ADR-093 재걸기) | #261 |
| **B107** | **N4 설비 사유 후속** — ① 원장의 주문 요약 칸(`ledger.orders` · 끝 집계)에 설비 사유가 없다(보고 원문 `order_events.body` 에는 실려 스트림 재개에도 나간다) ② 보류됐다가 사람이 정리한 주문의 끝 보고엔 설비 사유가 없다 ③ 핸드셰이크 정상 끝 = ADR-035 L2 증거(D9)를 판정에 아직 쓰지 않는다(다음 다리 실패 보류의 근거가 L3) ④ order-sim 화면은 새 칸을 보이지 않는다 | 〔P〕 B106 과 함께 또는 Master 지시 · ④ order-sim 표시 = TASK-212 S4 (#290 ADR-093 재걸기) | #261 |
| **B108** | **로봇 감지 장애물 공유** — 로봇이 실시간으로 감지한 장애물 · 사람을 「나로부터 어느 위치에 무엇이」로 관제에 보내고, 관제가 모은 것을 로봇들에 나눈다(Master #263 개념). ADR-087 D8 이 미리 정한 것 = 꾸러미 · 해시 밖의 흐름 · 좌표 = 지도의 CAD 기준 프레임 + `{map, hash}` 참조 · 경로를 바꾸는 판단 = 관제(B15) · 참고 정보이며 안전 스캐너를 대신하지 않음. 그 기능의 ADR 이 정할 것 = 전송(브로커가 로봇을 자기 토픽에 가둬 방송 토픽 불가 → 관제가 로봇마다 · 관련 있는 것만 고르기) · 빈도 · 무선 대역(P7) · 감지 시각 · 수명(P6 · ADR-080) | Master 지시 또는 실로봇 관제 링크(TASK-202 · Pulse) 완성 | #263 |
| **B109** | **배터리 교체 장치(교체 방식 보급)** — 충전 대신 배터리를 바꾸는 모델(Master #271 「나중에 고려해야 된다는 걸 잊지 말아줘」). 있는 것 = 도메인 `ReplenishmentType`(Charge / BatterySwap · `domain_model.md`) · 설비 타입 `SwapStation`(`spare_batteries`) · 승격 게이트 `battery_swap_enough`(ADR-075 · 모델 `runtime_min` · `charge_time_min`). 빈 것 = 관제 에너지 흐름(교체 장치 고르기 · 보내기 · 교체 핸드셰이크 · 교체 중 취소 · 끝맺음)이 충전 전용(`ChargeAssignment` · `charge` 태스크) | ⚡ **ⓐ 해소(#273)** — 계약 = 설비 블록의 「방향 없음」 + 태스크 종류 · 충전 전용 칸 없음 → 교체도 같은 블록에 자기 종류로 실을 수 있다(ADR-085 §#273). 남은 것 = ⓑ 교체 장치 첫 현장 · 모델 도입 · **배터리 추적(#284 Master 승인 · TASK-207 Q6)** = 로봇은 「배터리 X 가 꽂혀 있던 구간」 · 교체 장치는 「배터리 X 를 충전한 구간」을 기록하고 Solution 이 배터리마다 취합 · 알아보기 = BMS 시리얼 또는 교체 핸드셰이크(교체 현장의 요구 조건) · **#290 ADR-093 재걸기** = 〔P · S〕 관제 교체 흐름은 교체 방식 모델 도입(Master 지시) · 검증 = TASK-210 가상 교체 장치 / 〔R〕 BMS 시리얼 · 교체 핸드셰이크 = 교체 장치 첫 실물(공개 뒤 포함) | #271 → #284 |
| **B110** | **시험 · 관측 라이브러리 (Sage 추천 #288)** — ⚡ **① 해소 #404 `c381098e` · `b2b15743` · `20fa82b9`**(`proptest` 1.12 · `petgraph` 0.7 = 시험 의존성만 · `core/probe-world/tests/route_graph_props.rs` A* ↔ Dijkstra 2,000 경우 · 닫힌 노드 · 링크 · 충전 노드 · 직선보다 싼 비용 · 변이 둘(부푼 추정 · 충전 노드 통과) 모두 잡힘 · `probe-net` 접속 반복을 멈춘 시계 위 규칙 모형과 대조 2,000 경우(거절 · 침묵 · 즉시 실패 · 늦게 열림 · 조회 지연 · 시도를 주입하도록 일반화 · 제품 경로 동작 그대로) · 변이 넷(기한에 안 잘린 시도 · 거절 재시도 · 늦은 다음 슬롯 · 조회 시간 안 셈) 모두 잡힘 · 세션 · 세대 · 취소 = 로봇이 인계 · 갱신을 받는 규칙 `SyncOrder` 4,000 경우(한 실행의 메시지 뒤섞임 · 겹침 · 유실 · 옛 실행 갱신 늦게 옴 → 가진 값이 뒤로 가지 않음 · 마지막 실행에 수렴) · 변이 넷 모두 잡힘 · 관찰 = 옛 실행의 인계가 새 실행보다 늦게 오면 로봇이 옛 실행으로 돌아가고 관제는 부팅 id 로만 인계 완료를 봐 다시 보내지 않음 — 관제 둘이 동시에 말하지 않는다는 이중화 전제(ADR-081)에 기댐 · 시험 범위 밖으로 적음 · 남음 = ② ③ 만) · ① `proptest`(시험 의존성만) + `petgraph`(이미 `Cargo.lock` 에 간접 · 시험용 기준 구현): 첫 대상 = `probe-world` 경로 계산(A* ↔ Dijkstra 최단 비용) → `probe-net` 접속 규칙(거절 · 무응답 · 조회 지연 조합에서 전체 기한) → 세션 · 세대 · 취소 규칙 ② `metrics` + Prometheus exporter = **보류** — `tech_stack.md` 는 관측을 OpenTelemetry + Prometheus 로 정했다 → 관측 작업 착수 때 둘 중 하나를 결정 항목으로 ③ `tokio-util` `CancellationToken` · `TaskTracker` = 들이지 않음(종료는 `watch` · `broadcast` 로 이미 23 곳 · 백그라운드 작업 누수 결함이 실제로 나오거나 새 수명 관리 코드를 쓸 때 다시) · `loom` 은 이미 `probe-runtime::exchange` | ② = 관측 작업 착수(① 은 #404 에 해소) | #288 |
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
| **B137** | 🔼 **TASK-134 흡수(ADR-103 D4 주행 그림자 짐 여유 · #367 · 표기 #369 · 구현 = MS-015 T1c)** — **짐에 따른 로봇 사이 간격**(Master #334 현장 선례) — ① 위험물 = **절대 충돌 금지** ② 중량물(수 t 을 드는 대형 AGV) = **AGV 끼리 가까이 가지 않게** — 바닥 하중이 두 대를 못 견딤. 둘 다 속도가 아니라 교통 규칙이라 TASK-230(주행 프로파일) 밖. 지금 교통은 구역 점유뿐이라 「짐을 실은 로봇 둘레 간격」을 표현할 칸이 없다 · push(ADR-097)가 그 로봇 곁으로 다른 로봇을 보내지 않는지도 같은 규칙. 선언 자리 후보 = 운반물 모델(+ 쌍 덮어쓰기 · TASK-230 §6.4 Q1) · 바닥 하중은 바닥 구역 쪽 속성일 수도 있음(착수 때) | 〔P〕 TASK-134 교통 정책 논의(Master #233 보류) — 그때 이 두 선례를 재료로 | #334 |
| **B138** | **CAD 배경의 블록(INSERT) 누락**(Master #340 · 다른 세션 검토 경유) — `servers/solution/src/cad/parse.rs` `push_geometry` 가 LINE · LWPOLYLINE · POLYLINE · CIRCLE · ARC 5 종만 선분으로 바꾸고 나머지는 알림 없이 버린다(`_ => {}`). INSERT 는 레이어 `entity_count` 에만 잡히고 기하 0 → 블록으로 그린 기둥 · 랙이 배경(벽 · 구조물 레이어 포함)에서 빠질 수 있다. 원인 = 우리 구현 범위(dxf 0.6.1 은 `EntityType::Insert` · `Drawing::blocks()` 를 준다). 방향 = 블록 이름으로 찾아 삽입점 · 축척 · 회전 변환해 전개 · 중첩은 재귀 + 깊이 제한 · 반입하지 못한 엔티티는 위저드에 개수 보고 · ELLIPSE · SPLINE · HATCH 도 같은 자리. 미확인 = 구조물 기하를 경로 계획 · 승격 검사(벽 관통 `links_not_crossing`)가 읽는지(읽으면 빠진 기둥이 검사를 통과시킨다). ADR-028 에는 엔티티 범위를 정한 문장이 없다(#340 확인). 곁 결론 = acadrust(MPL-2.0)는 지금 들이지 않음 · DWG 가 필요해지면 입구에서 acadrust 로 DWG → DXF 변환 후 기존 dxf 경로 재사용이 최소 변경(OQ-UI-004) | 첫 실제 현장 도면 반입 또는 배경 편집 손질 · Master 지시 | #340 |
| **B139** | **TASK-225 S3b 엔코더 누적 오차 점검**(충전기 위 = 위치를 아는 자리) — 지금은 위치 추정이 stub(`algorithms.localization`)이라 자세 = 바퀴 오도메트리 하나 → 도크도 오도메트리로 들어가 대조하면 구조상 0 이 되어 판정이 성립하지 않는다(Pulse #345 판정 · 메인 #346 보류). 필요 = 엔코더와 독립된 위치 기준(실 위치 추정 어댑터 또는 도크 기준 센서) + 실 엔코더 | 〔R〕 실 위치 추정 어댑터(B14 측위 · ⓑ 첫 실로봇) 또는 도크 기준 센서 결선 — 실 엔코더 = 구동기 어댑터(B96) 와 함께 | #346 |
| **B140** | 🔼 **TASK-234 승격(#357 · ADR-102 Accepted)** — **경로 위 문 통과**(스피드 도어 · TASK-220 S1b 가 첫 소비자) — 로봇이 지나는 길 가운데의 문을 표준 도어 규약(0042 「프로브 표준 도어」 IR · 로봇 PIO)으로 열고 지나는 흐름이 없다: ① 관제가 경로가 문을 지날 때 문 앞에서 규약 단계를 끼우지 않는다(지금 규약은 주문 단계의 목적지 포트에서만) ② 로봇의 통과 규약(열림 요청 → 열림 확인 → 통과 → 닫힘 요청) ③ 게이트 `dock_shape` 가 설비에 딸린 포트를 모두 도크(막다른 곳)로 요구해 통로 위 문 포트가 실패한다. B122(관제 단독 실행 `executor: fleet`)와 다른 빈칸 — intake #348 메인 결정 = 로봇 PIO 핸드셰이크 · 문 앞뒤 한 구역 · 대조용 센서 문 = 규약 없는 링크 | → TASK-234(In Progress · 남음 = e2e 문 시나리오) | #354 |
| **B141** | **1.0 발행 때 DB 마이그레이션을 DB 마다 기준판 하나로**(Master #355 「1.0 발행 때는 그때 기준 sql 마이그레이션 파일도 1.0 에 맞추어 하나씩만」) — **#355 에 Solution 은 한 번 합침**(109 → `0001_baseline.sql` · Master 「새 시드 쌓기 전에 합쳐놔도」) · 1.0 때 = Solution 은 기준판 + 그 뒤 파일을 다시 · Fleet 14 는 처음. 절차 = `python deploy/squash_migrations.py <server>`(빈 DB 에 기존 전부 적용 → 스키마 + 시스템 행으로 기준판 → 옛 이력 적용본과 기준판 적용본을 기계로 대조 · 같아야 바꿈 · 무작위 시드 값은 설치 때 뽑는 식으로 — `server.id` 선례) → 개발 · 시험 · 이중화 짝 DB 재생성 · 전체 시험. 걸리는 것: ① sqlx 체크섬 — 기존 DB 는 이력이 어긋나 기동 거부(재생성 또는 이력 행 전환) ② Fleet 원장 호환 판정(ADR-077 Am.1 `ignore_missing` · `reads_up_to`)이 버전 번호를 쓴다 → 1.0 기준판부터 다시 세고 「1.0 전 원장은 읽지 않음」을 ADR 에 ③ **1.0 전에 현장 DB(파일럿)가 생기면** 그 DB 를 기준판 적용으로 표시하는 전환 절차가 필요 — 그 전에 하면 불필요 | 1.0 릴리즈 착수(Pre-Release Harvest) · 또는 첫 현장 파일럿 DB 가 1.0 전에 설 때(③ 절차를 그때 함께) | #355 |
| **B56** | **로봇 초기 위치가 글로벌 개체(`seed_pose`)에 있다** — 배치 성격 → 편집기에서 배정 로봇의 초기 위치 | 복수 솔루션이 같은 로봇을 다른 자리에서 시작할 때 | #182 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건 · ★14) — JIT 라 미리 소진하지 않는다 | 해당 화면 착수 직전 | #086 → #117 |
| **B142** | ⚡ **로봇 · 에이전트 쪽 1 차 고침 #440(Pulse `4875e138` · `e062943f`)** — 조향 점검 결과 대기 · 경로 수락 대기(`TAKE_UP` → 실패 대신 기다림) · 조용한 운반물 센서(→ 알람 + 기다림) · 모델 TOML 시한 여섯 = 모두 원칙에 맞음 · **남은 것** = 판 로그 실제 만료 횟수(다음 판 뒤) · 낮은 위험 둘(경로 종료 유예 500 ms · 설치 뒤 응답 확인 ≈ 10 s) · 낱말 하나(시간 서비스 「아직」을 `ok=false`) · 분류표 = 세션 로그 #440 · **P18 점검 — 지연을 실패 · 로스 · 고장으로 바꾸는 갈래 전수** — 관제 · Solution · 에이전트 · 로봇의 타임아웃 · 재시도 한도 · 정체 판정 · 하트비트 상실 판정을 **분포로**(파일 · 종류별) 세고, 부하로 늦어진 것만으로 태스크 실패 · 오더 로스 · 로봇 고장 · 연결 끊김으로 가는 갈래를 가른다 → 넉넉한 기한 또는 알람 + 대기로. 실제 원인(끊김 · 고장 · 취소)이 있는 갈래는 그대로 | ⑱ 50 대 주행 고리 0 달성 뒤 첫 교통 밖 작업(주행 동안 책상 작업으로 해도 됨) | #384 Master |
| **B143** | **관제 PC 부하 주행** — ⑱ 과 같은 주문을 관제 PC 에 CPU · 디스크 · 메모리 부하를 하나씩 걸고 돌린다(카메라 · 이동 CCTV 부담 · 사람이 PC 를 씀). 합격 = 라인 정지(무언정지 · 풀리지 않는 정체) 0 · 지연만으로 실패한 오더 0 · 늦어짐이 계속되면 알람 · 처리량 저하는 기록만(P18). 조용한 측정과 따로 둔다 | B142 뒤 · ⑱ 고리 0 기준선 위 | #384 Master |
| **B144** | **사건 조사를 되감기 기록(MCAP)으로** — 기록은 이미 남는다(1계층 MCAP 세그먼트 5 분 · 보존 24 시간 · Redis 는 열린 세그먼트 꼬리 ≈ 10 분만 · ADR-003 Am.2 · ADR-042). 그런데 조사 도구가 그것을 읽지 못한다: ⑱-21 고리 덤프는 Redis 를 덤프 시각부터 400 건만 받아 고리가 생긴 11:46:33Z 가 빠졌고, 메인은 conduit RELEASE 기록으로 순서를 재구성했다(MCAP 198 번이 그 구간을 들고 있었으나 파이썬에 읽을 도구 없음). → 관제 크레이트의 MCAP 읽기(`replay.rs`)를 쓰는 조사 명령(시각 구간 · 로봇 거름 → 프레임 · 이벤트 JSONL) · Pulse 덤프를 「사건 시각 앞 N 분 – 뒤」로 · 기존 도구(`pose_timeline` · `pair_timeline`)가 그 출력을 읽음. 우리가 조사에 못 쓰는 되감기는 현장 운영자에게도 검증되지 않은 기능이다. **되감기는 사람만이 아니라 AI 도 쓴다**(Master) — 조사 명령의 출력은 AI 가 그대로 읽어 판정에 쓰는 형식으로. **Redis 꼬리를 시험 길이(120 분)까지**(Master · 이 PC 가용 RAM 31 GB / 61.5 GB) — 꼬리 길이를 세그먼트 × 2 고정에서 설정값으로(기본은 그대로) · 드릴 = 7200 s. 실측: ⑱-22 중 Redis 267 MB ≈ 10 분 → 120 분 ≈ 3.2 GB 인데 `REDIS_MAXMEMORY` 기본 1 GB · `noeviction` → 늘리기 전에 상한을 함께 올림(드릴 6 GB). 곁: 상한에 닿아 XADD 가 거절될 때 관제가 어떻게 되는지 = B142 대상 | 다음 교통 고침(TC-23) 뒤 · ⑱ 다음 주행 전 · Master 「권고대로 진행」(#384) | #384 Master |
| **B146** | ⚡ **T1c 착수 #414** — 설계 = `design_notes/TASK-134_T1c_drive_shadow.md`(링크 위 선 로봇 · 나란한 링크 몸체 간섭 = 링크 구간 표 · 통로 간격은 모델 옆 여유로 · Master 에게 묻지 않음) · S2a 까지 · (#386 · 서고 도는 노드의 정적 간섭 = ADR-105 · TASK-241 로 분리 · 움직이는 로봇끼리는 여기 남음) **주행 그림자(ADR-103 D4 · MS-015 T1c)를 모든 로봇 몸체와 맞댄다** — 둘째 겹(닿으면 감속 · 정지 + 알람). 다른 그림자만이 아니라 작업 없는 · 노드 곁에 선 · 취소 뒤 멈추는 로봇의 몸체까지(⑱-22 겹침 셋이 모두 그 꼴). 안전 장치가 아니라 정지를 줄이는 겹(P19). 사례: ⑱-23 최소 몸체 간격 0.54 m = n00235 · n00244(2.5 m 간격)에 폭 2.0 m roll_lift 가 나란히 · 관제는 이웃 노드가 빈 뒤에만 들였으나 이웃 노드에 선 로봇과의 몸체 간격은 보지 않음 → 그림자 설계 때 현장 통로 간격(현장 사실 = Master 에게 물음) | → TASK-134 T1c(S1 – S4 merge #418 · 남음 = S5 300 대 예산) | #384 Master |
| **B147** | 🔼 **TASK-247 승격(#439)** — 프런트엔드 좌석(TASK-246)의 첫 일감 · 원문은 아래 그대로 · **GUI 다듬기 = 별도 마일스톤** — Master(#384): 「GUI 는 수정할 부분이 산더미 · 나중에 따로 MS 로 사용자 인터페이스를 진행 · 지금은 기능 개발에 힘써 달라」. 지금은 화면을 기능이 동작하는지까지만 확인하고, 본 UI 문제는 고치지 않고 이 행에 모은다(메모리 `gui-later-milestone`). 모은 것(#424 300 대 판 · 원인 후보 = 세션 로그 #424 §콘솔) = ① 솔루션 콤보박스에서 골라도 전환되지 않고 앞 솔루션 위에 겹쳐 그림(Master: 예전부터) ② 로봇 방향 화살표 안 보임 ③ 영역 안 보임 · 표시 옵션 체크가 지도에 영향 없음(노드를 꺼도 점 남음) ④ 휠 확대 · 축소 안 됨 ⑤ 되감기 바 시작 · 종료 시각 · 사건 표시 자리 ⑥ e2e 가 dev DB 에 남긴 `demo-1층-운영`(Running · `console_url` = 실제 관제 WS)이 첫 화면으로 골라짐 · **#426 300 대 C 판** ⑤ 보강 = 화면을 연 직후엔 사건이 쌓이듯 조금씩 나오다가 시간이 지나면 버퍼 길이(600 s)와 상관없이 막대가 한쪽으로 몰림(Master 스크린샷 「지금 22:27」) · ⑦ 지도에 노드 번호 · 교차로 구역이 보이지 않아 운영자가 위치를 짚을 수단이 없음(Master 가 링크 번호를 따로 찾아 「n01172 → n01143 교차로」로 알려 줌) · **⑧ #430 리뷰 `review_2026-11-11_001.md` 3부 = 화면 구조 감사**(카드 속 이중 박스 · 글자 크기 15 단계 · 섹션 여백 토큰 없음 · 4 열 압축 · 관제 맵 위 부유 띠 9 개 · 다이얼로그 스크롤 · 버튼 규칙 38 · 39 · 공통 셸 두 곳부터 고치는 순서 제안) + 2부 U6(화면에 안 보이는 DTO 필드 · `OrderLive.rejection_reason` 등) = 그 MS 의 입력 · Master #426 재확인 「안급하니 나중에 고치자」 · **#424 Master 재확인**: 「GUI 오류 많다고 따로 MS 로 만들자고 한 거야」 · **#418 Master 재확인**(⑱-57 을 콘솔로 처음 지켜본 뒤): 「화면개선은 나중에 따로 스케줄 잡고 진행해야겠어」 — 드릴 중 콘솔에서 본 것을 Master 가 넘기면 이 행에 모은다 | Master 가 UI 마일스톤을 열 때(일정은 Master 가 잡음) | #384 · #418 Master |
| **B148** | **이중화 드릴 r8 이 자기 솔루션 · 짝을 세운다** — r8 은 솔루션을 시작하지 않고 개발 DB(`probe_solution`)에 이미 도는 솔루션의 인계에 기댄다. #406 = 인계 판정 4 실패(⑱ 시드가 이 호스트에 관제 설치본 둘 · 서버 관제 주소 솔루션 없음) → 시작 전 조건 확인(`handover_blockers` · 종료 2)만 넣음. 남은 것 = 드릴 전용 Solution DB 에 배경 · 솔루션 · 관제 짝(메인 = 이 호스트 · 백업 = `fleet-redundancy` 설치본) · 승격 · 시작(e2e `seed.setup.ts` 와 같은 길) | r8 을 다시 돌려야 할 때(방식 a 리스 · 인계 변경) 또는 B43 | #406 |
| **B149** | **짐이 없을 때도 S 커브 — ADR-099 D8 개정 감**(Master #413 「짐 없을때도 도입하는 개정은 고려해두자」) — 지금 진행 저크는 짐 프로파일 몫만(빈 차 = 저크 0 = 사다리꼴 · `DriveProfile::for_method`). 현장 근거(Master): 바닥 · 휠 재질 · 평탄도로 슬립이 잦고 휠 접지 불량 · 캐스터 뜸이 있어 현장은 S 커브를 많이 쓴다 · 사다리꼴은 흔들린 자세를 바로잡을 시간이 모자란다 · 딱딱한 모션은 기술력이 없어 보인다. 개정 감 = 모델마다 기본 저크(Solution 로봇 모델 · 현장 튜닝 칸) · 짐 저크는 그보다 좁히기만 · 감속 예측이 저크 램프를 셈(TASK-230 S3) · 기동 검사 `stand_reach_m` 은 사다리꼴 = 상한이라 그대로 · 시뮬은 슬립 · 정착 시간을 세지 않아 처리량만으로 판정하지 않는다 · **구현 방식 후보(#413 Master 질문 「NMPC · Online Real-time Trajectory Generation 은?」 → 메인 권고)** = 경로망 위 주행은 OTG(지금 상태 → 정지 · 속도 상한 목표까지 저크 제한 최단 궤적을 제어 틱마다 해석적으로 다시 계산 · TASK-230 S3 정지 예측을 채움 · T8 속도 상한 변경을 부드럽게 따름 · 계산 시간 일정 = RT · 닫힌 식이라 `stand_reach_m` 검증 유지 · 공개 구현 Ruckig(C++ · MIT) · Rust 판 미확인) / NMPC · MPPI 는 경로를 벗어나는 회피 계층 몫(ADR-010 · MS-015 T3c) — 평소 주행에 NMPC 를 쓰지 않는 이유 = 슬립 모델 · 측정 없음 · 최악 계산 시간 보장 어려움 · 안전 계산이 닫힌 식이 아니게 됨 · 1 차원 문제라 이득 적음 · **설계 방향(#413 Master 「잘 맞는걸 선정하던지, 교체가능하게 설계를 해주던지 옵션으로 제공하던지 고민해보자」 → 메인 권고 = 셋을 함께)** = 속도 프로파일을 네 번째 알고리즘 칸(`[algorithms.motion_profile]` 감 · `AlgoChoice` · ADR-006 · 지금 셰이퍼는 런타임에 직접 박힘 `runtime.rs` `shaper`)으로 포트화 · 첫 구현 = 지금 사다리꼴(거동 그대로) · 다른 구현(OTG 등)은 모델별 설정 옵션 · 기본값 = 논문 · 업계 동향 조사로 선정 · **포트 계약 = 지금 상태에서 서는 거리의 상한을 약속**(정지 예측 · `stand_reach_m` · 필드 크기 계산이 기댐 · NMPC 등도 이 약속을 지켜야 끼움) · 초안 = ADR-099 D8 개정 + 속도 프로파일 포트 ADR · **조사 = [motion_profile_survey_2026-11-06.md](motion_profile_survey_2026-11-06.md)**(권고 기본 = 1 차원 저크 제한 OTG 직접 구현 · 서는 거리 상한 닫힌 식 v²/2D + vD/2J(메인 적분 대조 일치) · 저크 출발값 2 m/s³(+0.45 m · 출발 · 정지 한 번 +0.5 s) · 옵션 = 사다리꼴 · rsruckig(MIT · 시험 대조용 권고) · 비 RT TOPP-RA 속도 천장 2 층 · 슬립 적응 · NMPC 비권고 · 포트 계약 = 감속도 상한 D + 서는 거리 상한 · `stand_reach_m` 은 하한(v²/2D)이 보수적이고 구현과 무관 · 미확인 = 상용 제어기 저크 값 · AGV 저크 표준 · 저크 ↔ 슬립 정량) · **Pulse ⑥ 결과(#412 · merge `ea8e002b`)**: TASK-230 S3(감속 예측이 저크 램프를 셈) **이미 구현** · 저크 0.7 – 2 m/s³ 모두 곡선 과속 없음(허용 대비 1.000 · 이탈 3.7 – 4.5 mm) · 10 m 출발 → 정지 = 감속 0.55 사다리꼴 9.02 s 대비 J 2.0 +0.58 · 1.4 +0.72 · 1.0 +0.90 · 0.7 +1.18 s(메인 어림보다 ≈ 0.2 s 큼 — 저크 아래 감속을 0.15 – 0.25 m 일찍 시작) · 앞 필드 0.80 m 그대로 · **현장 튜닝 칸 `jerk_mps3` 이 이미 로봇까지 닿음** → 시드는 ⑤ 처럼 사양 한 줄 · Pulse 권고 = 빈 차 기본 J 2.0 → **⚡ 부분 해소(#413 Master 「권고 채택」 = ADR-099 Am.5 · 빈 차 기본 저크 = 현장 튜닝 칸 · 시드 2.0 · 경고 띠가 저크 램프를 셈 · 적용 = Pulse ⑦ → ⑱-49)** · 남은 몫 = 속도 프로파일 포트화 · OTG(품질 개선) | Pulse ⑦ ⑱-49 뒤 · 셰이퍼를 다시 고칠 때 · 실기에서 슬립 · 흔들림 문제가 나올 때 | #413 Master |
| **B151** | **간섭 노드 쌍 재계산이 틱 안** — 로봇이 붙을 때(기종 · 윤곽이 바뀔 때) `node_pairs` 를 틱 안에서 다시 계산 · 300 대 시드에서 최대 544 ms(Pulse #423 · 세션 로그 `session_2026-11-08_004.md`) · 부팅 · 로봇 접속 때만이라 300 대 판을 막지는 않음 · 고칠 길 = 틱 밖(세계 설치처럼 serve 쪽)에서 계산해 바꿔 끼움 | 300 대 판에서 접속 직후 틱 넘침이 판정에 걸릴 때 · T1c S5 | #422 · #423 |
| **B152** | **InitFleet 시간이 틱 길이에 비례** — InitFleet 은 틱 왕복을 약 12 번 차례로 함(ReadyForService → InstallWorld → SyncRobots → … → BeginService) → 틱이 2.5 s 를 넘으면 Solution `COMMISSION_DEADLINE`(30 s)에 다시 걸려 끝없는 재시도 고리(#422 첫 300 대 판 = 틱 6.8 s 에서 실제로 남) · 관제 자신의 인계 기한(30 s)도 같은 시각에 걸려 인계 진행 중에 「인계 없음 → 부팅 세계」로 넘어감 · 고칠 후보 = 단계를 틱 명령 몇 개로 묶음 · 진행 중 인계는 관제 기한에서 뺌(P18 · B142 의 사례) | B142 착수 때 함께 · 또는 틱이 다시 1 s 를 넘는 판 | #422 |
| **B153** | **계측 정리 — 시험 · 측정용으로 넣은 로그 · 데이터가 아직 필요한지 조사해 걷거나 기본 끔으로**(Master #426 「계측한다고 넣은 로그나 데이터를 시험 끝나고 내버려둬서 용량을 잡아먹거나 성능 저하를 가져오는 일이 종종 있었다」) — 있는 것(#426 기준): ① 관제 틱 보고 `FLEET_TICK_REPORT`(단계 26 · 켜지 않으면 시계도 읽지 않음 = 비용 0 · `tick_times.rs`) · 로봇 틱 보고 `PROBE_TICK_REPORT` ② **늘 켜진 info 로그** = robot-sim 세계 분당 줄 둘(세계 주기 · 세트 확인 분포 · `world.rs`) · 로봇 `SafetyThread: alarm transition` 줄(300 대 판에서 600 s 에 약 1.7 만 줄 · `robot-sim-300c.log` 56 MB · `robot-sim-300d.log` 118 MB / 40 분) · 드릴 진단 줄(#410 류) ③ 드릴 산출물 = 메인 checkout `storages/bench/` 5.2 GB(Redis 덤프 셋 1.36 · 2.3 · 0.59 GB 등 50 파일) · rt `storages/local-stack` · `seed-run-*` ④ Redis 되감기 스트림 보관(`REWIND_STREAM_RETENTION_SECS` · 드릴용 Redis 5 GB). 할 일 = 항목마다 ⓐ 소비자(누가 읽나) ⓑ 운영 기본값에서 켜져 있나 ⓒ 비용(디스크 · CPU · 로그 양)을 표로 세고 → 운영에 필요한 것만 남기고 나머지는 걷거나 기본 끔 · 드릴 산출물은 보관 규칙(남길 것 · 지울 때). 새 계측은 넣을 때 「켜는 조건 · 걷는 때」를 같은 커밋에 적는다 | 기준선 판(저크 · 그림자 · 관제 정책이 거의 된 판 · Master #416) 뒤 또는 〔L〕 첫 출시 준비 중 먼저 오는 것 · `storages/bench` 가 10 GB 를 넘으면 그 자리에서 산출물만 먼저 | #426 Master |
| **B154** | **가상 안전 스캐너의 남은 몫 둘(TASK-240 Done #438 에서 넘어옴)** — ① 짐을 실었을 때 필드를 넓히는 확장(S3b) ② dev 모델에 가상 스캐너. 있는 것 = 시뮬 스캐너가 다른 로봇 몸체를 보고 필드로 섬 · 몸체 겹침 = 충돌 보고(ADR-101 Am.1 · P19) · 50 대 주행이 스캐너를 켠 채 합격 | ① = 짐에 따른 로봇 사이 간격(B137 · TASK-134 주행 그림자의 짐 여유)을 다룰 때 함께 · ② = dev 모델로 드릴을 돌릴 때 | #438 |
| **B155** | **PROP-003 의 남은 조각 — 정지 순서 둘째 조각 = 에이전트 우회**(관제가 응답하지 않을 때 원인을 에이전트로 판정). 전제 = Solution 이 관제 설치본을 안다 · Fleet `ManagedSoftwareService`(Master 계획: Fleet 이 에이전트에 호스트 자원을 주기적으로 물어 하트비트 · Solution 이 관제 SW 목록을 에이전트에 넘김). PROP-003 의 나머지(D1 – D5 · 콘솔 표시 `08001863`)는 끝났다. 근거 = [PROP-003](../members/lim8603/proposals/PROP-003_protocol_fit_and_wiring_gaps.md) · ADR-039 Am.4 · ADR-051 Am.1 · ADR-070 Am.3 | 관제 정지 · 재기동 순서를 다시 손보는 작업(MS-014 운영 준비) 또는 Master 지시 | #216 → #438(활성 표에서 옮김 — #216 뒤 진척 없음) |
| **B156** | **디자인 창구의 끝 날짜 — 캔버스를 읽는 `claude_design` MCP 로그인은 단독 Claude Design(claude.ai/design)용이고 2026-12-14 까지만 유효하다**(Master 의 터미널 `/design-login` 안내 문구 #439). 그 뒤 `outbox/` 반입 경로(CLAUDE.md §디자인 소통 채널 · 메모리 `design-collaboration`)가 끊길 수 있다 → Lux 좌석이 그 전에 대체 경로(`/design-sync` 등)를 확인하고 §디자인 소통 채널 · `design-protocol.md` 를 고친다. 지금 이 메인 세션의 MCP 는 시작 때 403 그대로(재연결 안 함 · 창구는 Lux 몫) | 2026-12-01(만료 2 주 전) · 또는 Lux 첫 세션의 디자인 반입 때 | #439 |
| **B157** | **관제 포트의 배터리 「모르면 만충」** — `RobotStateUpdated.battery` 기본값이 1.0 이라 로봇이 배터리를 읽기 전(BMS 첫 프레임 전)의 상태도 만충으로 읽힌다(`ports/probe-fleet-interface/src/state.rs` · conduit 변환은 값이 있을 때만 덮는다 · 로봇 쪽도 첫 프레임 전 `BatteryStatus::UNKNOWN` = 1.0). 기동 직후 배정 · 충전 판단이 만충으로 볼 수 있다 — B2 의 부착물 「모름이 빈 차」와 같은 꼴. 고침 = 포트 칸을 「모름」을 실을 수 있게(`Option`) · 모름인 로봇은 배정 · 충전 판정에서 어떻게 다룰지 정함(관제 계약 = 메인 몫). 발견 = Pulse #440(macOS 충전 시험의 원인 조사) | 업무 복귀(TASK-238) 뒤 다음 관제 계약 조각 때 · 또는 판에서 기동 직후 배정이 배터리로 어긋날 때 | Pulse #440 → 메인 #439 |

종결 목록: B131(#337 — Pulse `724e4bb4` · merge `8d98fc3b`: 실측은 기록보다 넓었다(메카넘 반경 0.5 = P 5 14.6 · P 20 12.0 mm) · 원인 = 이음 앞에서 다음 직선을 뒤로 늘인 선을 따라 남은 원호를 질러 감 → 메카넘은 그 구간에서 앞 곡선 방향 · 곡선 기준 offset · 이상 구동기 메카넘 최대 P 5 8.22 → 1.64 · P 20 5.32 → 4.33 mm · 반경 0.5 시험 복귀) · B134(#332 — 실제 스택: z1 밖 링크 위 CONDUIT-01 · 첫 노드 C4A 만 z1 안 · CONDUIT-02 가 N3(z1)에 섬 → 움직이기 전 0.6 s 교통 대기 · push 로 CONDUIT-02 가 z1 을 떠난 13.9 s 에 풀림 · TASK-231 S1 출발점 판정 위에서) · B128(#330 — 원인 정정 = 차동 바깥 바퀴 포화(진입 수렴 아님) · Pulse `31f294cf` 곡선 상한에 바깥 바퀴 한도 · 144 조건 전부 ≤ 10 mm · 변이 확인) · B127(#328 — Pulse `9e5fd82e` 규칙 유지 · 시험으로 고정: 창을 빼면 반경 1 m 이탈 8 → 68 mm) · B90(#291 — 🔼 TASK-193 Done · 남은 M5 드릴 = TASK-211 S2 · ADR-082 D10 #253 = 라이브 메인 관제 필수) · B44(#288 확인 — 🔼 TASK-167 Done(`GetHostInfo` · `host_info_revision`)) · B46(#288 확인 — 잔여 「agent 재시작 뒤 프로세스 재발견」 = `servers/agent/src/control.rs` 가 기록된 pid 를 `SystemMonitorPort::process_matches` 로 맞춰 `Unresponsive`) · B84(#219 종결 — 표에 행이 남아 있었다(#288 정리)) · B102(#265 · Pulse E4 `a34cd23c` — 로봇 모델 `[docking] tolerance_m · tolerance_rad` · merge `bff47c74`) · B85(#243 · TASK-199 S8 · ADR-065 Am.2 — 관제가 받는 작업양식 = 라이브는 핀 · 초안은 선언) · B3(#109) · B9(#210) · B79(#236 · TASK-199 S1 · ADR-052 Am.2) · B82(#217 · ADR-077 — 끝난 주문 · 미션은 원장 커밋 뒤 메모리에서 빠지고 원장은 보존 90일 · 호스트 큐 상태 맵은 종결 1024 창 · 남은 `EventLog` 증가는 TASK-169 설계 §8) · B11(#208) · B19(#208) · B24(#125) · B30(#129) · B25(#130) · B35(#134) · B36(#136) · B37(#208) · B47(#208) · B48(#207) · B51(#146) · B55(#207) · B59(#198) · B61(#202) · B62(#205) · B63(#203) · B65(#205) · B67(#206) · B68(#206) · B66(#206) · B69(#206) · B70(#207) · B72(#208) · B73(#208) · B74(#210) · B75(#213 · TASK-189 Done) · B150(#423 — TASK-243 Done · ADR-079 Am.17 · merge `a2baacce` · 원문 = state_archive §#438 하베스트 이관분) · B145(#438 — TASK-240 Done · 남은 몫은 B154 · 원문 = state_archive §#438 하베스트 이관분)

**저심각·기록 (지시 시에만)**

종결 목록: C1(#117) · C2(#117) · C3(#117)

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **#438 (2026-11-15)** — 코드 `669eaabe`(의존성 19 개 버전 · `zip` 9 · `rust_xlsxwriter` 0.102 · 에이전트 `unpacked_mode`) · `6222b9e7`(로봇 서버 시험 대기 30 s) · 문서 커밋 22. **남은 위험**: macOS 에서 로봇 서버 충전 시험 셋이 실패(조향 점검이 느린 호스트에서 「판정하지 못함」 — 시험의 기한인지 제품의 시한인지 모름 · 뒤쪽이면 P18) · 못 올리는 취약점 넷은 판정으로 둠(rumqttd 의 rustls 0.22.4 · rustls-webpki 0.102.8 · `sqlx-sqlite` 가 묶는 libsqlite3-sys 0.30.1 — 무효화 조건 = `vulnerability_management.md` §4.1 · 재검토 2026-12-01) · `rustls-pemfile` unmaintained(`probe-tls` 다섯 자리) · 통합한 ADR 다섯은 뜻을 옮긴 문서라 옛 인용(「ADR-079 Amendment 8」 등 소스 19 곳 포함)은 맨 아래 대응표로 찾는다 · `hygiene_check.py` 는 규칙의 일부만 잰다(ADR 이 덮인 쪽에 표지를 다는 일 · 끝낸 세션이 닫는 일은 사람 몫 = `document_hygiene.md` §4) · `tokio` 1.54 로 올렸고 판은 다시 돌리지 않았다(200g ↔ 200h 반복 판이 첫 확인). **재현**: 취약점 = `cargo audit` · 문서 = `python .cowork/tools/task_status_check.py` · 마일스톤별 Task 수 = `python .cowork/tools/hygiene_check.py --milestones`.
- **#436 (2026-11-13)** — 코드 `ef4190b0` · `48d4ce9d` · `b6034b7f` · `fb85e533` · `6ea3e817`(D1 · 옵션 · 기본 미터) · `a93cbd2f`(D4 `fleet_core/congestion.rs`) · merge `8a2ab86d`(Pulse `935678f5`) · `f9c2ea59`(Pulse `0874abbe`). **남은 위험**: 시간 기준 + 혼잡 가중은 기본 꺼짐(`FLEET_ROUTE_BY=time`) · +3.2 % 는 한 쌍 판 · 혼잡 값 일곱(`FLEET_BUSY_*`)은 첫 값 그대로 · 읽기가 바뀌는 틱마다 예상 캐시를 자리별로 다시 계산(틱 실측 = Pulse #437 로그) · `ways_into` 는 읽을 때마다 구역 × 노드 전수 · 서 있는 idle 로봇도 그 노드에 5 s 를 더함 · 대기 노드 · 주차 노드 고르기는 미터 · `PlanRequest.busy` 는 읽기 전체를 요청마다 복사 · **`cargo audit` 22 건 미처리** · Docker 를 새로 켜면 Redis 가 1 GB 로 돌아가 200 대 스택이 거부(`REDIS_MAXMEMORY=2gb` 로 다시 만듦). **재현**: `bash storages/bench/run-tools/run-one.sh <꼬리표>`(스택 → 인계 → 주문 → 30 분 → 집계).
- **#434 (2026-11-12 – 13)** — 코드 `630d5703`(그림자 구간) · `b1d6456b`(관제 release 스위치) · `23d9b38d`(위치를 보는 할당) · `10358156`(원장 시험) · 문서 `0385429b` · `7a5f199f` · merge `c911ea55` · `7b0f8ff3`. **남은 위험**: 예상 시간은 아직 경로 미터 ÷ 1 m/s(코너 · 속도 상한 무시 · D1 전) · 예상은 자리 단위 × 로봇 능력 등급 단위로 캐시(닫힌 목록이 같을 때 재사용 · 지도가 바뀌면 `install_world` 가 비움) · 아무도 못 가는 자리는 예상하지 않아 첫 적합 → 경로 없음 알람(D6) · 그림자 고침은 곡선 · 링크를 가로로 향한 직선에서만 구간이 좁아짐(노드 점유는 링크 전체 그대로 = 보수) · (가) 보류 · 판마다 흔들림 범위 미측정 · 200c 끝 창 loop p99 49 ms(= 지시 응답 대기 · 넘침 0). **재현**: 판 = `storages/bench/run-tools/start-stack-200c.ps1`(200a + `-ReleaseFleet`) + `start-orders-200a.ps1` · `end-run.sh <끝 unix s> <꼬리표>` · `run_shares.py` · 증거 `storages/bench/*-200b*` · `*-200c*`.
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

**#438 (2026-11-15)**: **`.cowork` 문서 위생 규칙**(Master 「관리가 되는 .cowork · 후세대들이 잘못됨을 물려받지 않게」 → `document_hygiene.md` H1 – H10 · 마감 점검) · 접미사 Task = 부모의 스텝 · 번호 없는 결정 노트에 새 ADR 번호를 주지 않음 · ADR 파일 이름은 그대로 · 개정이 쌓인 ADR 은 통합본(ADR-066 선례) · ADR-046 · 047 Accepted · TASK-240 Done · TASK-129 Cancelled(TASK-052 는 남김) · MS-004 MVP Done · **맞선 로봇은 맵이 막는다 — 런타임 양보는 두 대짜리 안전망이고 넓히지 않는다**(ADR-105 · Master 현장 관행) · **멈춤을 「괜찮다」는 결론으로 감싸 적지 않는다**(알람 · 보이는 곳 · 끝나는 길로 적는다 · `document_hygiene.md` H10) · macOS 단독 CI 재실행 승인.

**#434 (2026-11-12)**: **관제 계획 고도화 시기 = AI 결정**(Master 「관제 계획 고도화를 언제할지는 너가 결정하도록해」 → 200b 판 뒤 · 300 대 맵 다시 그리기 앞 · 메모리 `resource-decisions`) · **ADR-109 Accepted**(Master 「승인」 · 일은 가장 빨리 끝낼 로봇에게 · D1 – D6) · **D4 혼잡 가중 = 링크 · 노드 위 로봇 점유(상태별) + 교차로 · 구역 항**(Master 제안 「링크 · 노드 위에 로봇이 있으면 가중치를 높이고 합을 비교」 · 「교차로나 영역도」 → 채택 · 배차 때 경로 비용에만 · 진동 방지) · AI 판단 보류 둘 = (가) 고리 고침 · 틱 응답 대기(다시 볼 조건 = 세션 로그 #434).

**#404 (2026-11-04)**: CI = 11/15 정기에 묶음(Master 「그래도 괜찮다고 판단하면 돌려」 · AI 판단 = 시험 전용 의존성 · WSL 대신) · 질문은 한 번에 하나 · 쉽게(전역 규칙) · 「짝짓기」 금지(→ 페어링) · WSL 클론 `target` 삭제(Master 「지우고」) · 시드 곡선 넣음(Master 「곡선을 넣어야지」) · ⑱-41 = 곡선 망 새 기준선 · ADR-081 #404 개정: 대기가 청하는 동안 표 없음 · **다시 시작한 대기는 활성의 박동을 듣기 전 스스로 넘겨받지 않음**(Master 「권고대로」 · 오더 유실 금지가 자동 전환보다 앞섬).

**#403 (2026-11-03)**: **⑱-40 = 50 대 새 기준선**(Master 「지금 다시」 → 메인 판정 · ⑱-41 안 돌림) · Pulse #402 의 `CHARGER_OUTPUT_NOT_OFF` = Danger · 서 있는 동안만(Emergency 는 충전 요청을 끊어 통전 중 개방이 되므로 쓰지 않음 · 안전 최우선 · 한 대만 섬).

**#396 (2026-11-02)**: 낱말 「굶김」 → 「기아」(Master 「기아가 좀 나은 것 같네」 · 교착과 가름) · 「회랑」 금지(메모리 + 전역 규칙) · TC-30 보호 필드 밀기(「권고대로 진행」 · ADR-097 Am.1 · AI 판단 = 10 s · 10 m 띠 · 가장 가까운 로봇만) · npm 감사(「모두 권고대로」 · 비파괴 상향 · 면제 없음) · ⑱-38 기동(「승인」) · Pulse 순서(Master 「메인과 상의해서」 → ADR-107 회신 → ⑱-38 → R3-0 → 바인딩 점검 → R3) · ADR-107 계약 회신 C1 – C7 수용.

**#388 (2026-11-01)**: CI(Master 「푸시하고 CI 는 이번이 마지막, 다음 CI 는 2주 뒤에」 = 다음 정기 11/15 무렵) · ADR-105 Am.1(필드 대 몸 · 관제는 마주 서는 두 로봇의 기종 · 「권고대로」) · ADR-079 Am.14(보호 필드로 선 로봇은 재개할 움직임의 세트로 기다림 · Pulse 초안 · 「권고대로」) · ⑱-28 · ⑱-29 기동(「기동」 · 「승인」).

**#373 (2026-10-30)**: **사건 특화 고침 금지 — 케이스는 공통 정책의 사례**(Master 「모든 트래픽을 그 사건에만 특화돼서 해결하는 코드를 짜면 위험해 · CASE 로 분류가 되는 건지, 공통 정책으로 해결할 수는 없는지」 → TASK-236 §1A · 메모리 `generalize-not-patch`) · TASK-236 S0 초안 진행(「권고대로」) · ⑱-10 배정 경로 통로 우회(「진행」) · ⑱-12 · ⑱-13(「돌리자」 · 「돌려」).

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
| — | 최근 변경 파일 / 산출물 상세 이력(TASK-020 ~ TASK-123 §D)은 세션 로그 및 [state_archive.md](state_archive.md)로 이관 (MS-005/003/010/004 누적) | 이관됨(#074) |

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
