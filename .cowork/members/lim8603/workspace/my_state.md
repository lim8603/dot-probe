# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만**(1.4.0 solo 규칙: 개인 이월 · 현재 작업 ID · 공유 상태 링크 · 최신 로그). 공유 상태의 서사 · 백로그를 복제하지 않는다. #209 이전 본문 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#209 my_state.md 이관분` · 세션별 한 줄 = 같은 파일 §세션 색인.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) · solo(Forge/Lux/Sage/Pulse 겸임) |
| 활성 Milestone | MS-007 Solution Client · MS-005 Fleet · MS-008 오더 · SW 축 — 현황 = [project_state.md](../../../06_evolution/project_state.md) §핵심 필드 |
| 마지막 갱신일 | 2026-10-24 (#352) |
| 참조 세션 로그 | session_2026-10-24_005.md (#352) · session_2026-10-24_003.md (#350) · session_2026-10-24_001.md (#348) |

---

## 현재 담당 작업

> 활성 Task 만(#291 정의 — In Progress = 다음 시작점 순서에 이름이 있고 막힌 것 없음). 전수 = [task_registry.md](../../../04_implementation/task_registry.md) · 활성 표 = [project_state.md](../../../06_evolution/project_state.md) §활성 Task 요약.

| Task ID | 제목 | 상태 | 다음 |
|---------|------|------|------|
| TASK-231 | 링크 중간에 선 로봇은 돌지 않고 그 링크로 나간다 | **Done (#332)** — 관제 S1 · S2 · Pulse 계약 · 로봇 · 실제 스택(앞으로 · 합류 · B134) | — (후진 · 곡선 · 갈 길 없음 실제 장면 = 시드에 그 링크가 생길 때 · 「역행 허용」 칸 = TASK-134 양보와 함께) |
| TASK-226 | 곡선 링크 (ADR-096) | **Done (#328)** — S4 드릴(곡선 대 직각 r2 −17 % · r3 −21 % · TASK-226.md §8) | — (곡선 최소 반경을 「그 링크를 달릴 모델」로 = ADR-096 D7 알려진 한계) |
| **TASK-220** | 규모별 리허설 현장 — 레퍼런스 시드 | In Progress (#352) — S0a – S0e · S0g 첫 몫 Done(`seed::{knowledge, spec, catalog}` · `data/site_knowledge/` 출처 44 · 사실 122 · 가정 120 · 증언 24 · 로봇 원형 6 · 설비 18 · 현장 유형 6 · 시험 요소 23) | **S1 생성기 + 50 대** · Q1 = S2 · B88 은 생성기 착수 때 |
| **TASK-233** | 관제가 로봇을 불변 id 로 짝짓는다 (시리얼은 표시) | Planned (#350) — 콘솔 안내 `40f69235` · 오버라이드 행 이동 `f14e65cb`(임시) | 진행 중 축(TASK-207 S4 · TASK-222) 뒤 첫 순서 · S0 실사부터 |
| TASK-230 | 운반물에 따른 주행 프로파일 (ADR-099) | **Done (#346)** — S0 – S4 · 조각 18 `b7de38c4` · ADR-099 Am.4 · 실제 스택 드릴 PASS(58 · 63 · 70 s) | — (알람 번역 = B20) |
| TASK-232 | 배차 응답 대기가 틱과 비상정지를 붙잡지 않는다 | **Done (#346)** — S1 `68bd0f1b` · S2 `699fabc1`(포트 `send_dispatch` · ADR-015 §11 Am.) · S3 `8642e0ab` | — (VDA5050 어댑터가 오면 `send_dispatch` 구현) |
| TASK-228 · 229 | 구역 속성 · 포트 점유 · 모델별 접근 | Planned (#317) | 228 · 229 S3 · S4 = 50 대 시드 뒤 |
| TASK-222 | PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310 · §#328) | In Progress — S8 · S9 · **S6 Done #348**(드릴 네 장면 · 관제 고침 `0215d716`) | S5 번역 · S7 |
| **TASK-224** | 충전 뒤 거취 옵션 · 충전기 점유 · 제자리 충전 (ADR-095) | **Done (#348)** — S5 충전 드릴 PASS(관제 고침 `daa86f58`) | — (알려진 한계 = TASK-224 §4) |
| **TASK-225** | 행위 점검: 기동과 충전 뒤 진출 전 (ADR-090 D9) | **Done (#348)** — S4 드릴 PASS(컨택터 걸림 · 조향 반전) | — (S3b 엔코더 = 이월 B139) |
| TASK-209 | 알람 해제 조건 정비 (ADR-079 Am.10) | **Done (#352)** — S6 메인 몫 `a839ddda`(분류 → 알람판 · 등급 배지 툴팁) | — |
| **TASK-213 · 164** | 가상 로봇 원인 주입 · 가상 환경 (ADR-101) | 213 In Progress (#352) — S0 계약 Done · S1a Done(#353) · S1 Pulse ⑪ 진행(앞 두 조각 merge `31e248fb`) · 164 Planned(세계 원인을 옮겨 받음) | ⑪ 나머지 merge · 164 S0 세계 계약(TASK-210 S2 와 함께) |
| TASK-210 | 주행 시뮬레이션 서버 | In Progress (#298) — S0 · S1 Done(WSL 1 – 300 대 · 두 대 주행 주기 초과 0 · 리뷰 고침 `ba990d5d`) | S2 기동 · S3 규모 — 50 대 주행은 TASK-220 S1 |
| TASK-203 · 202 · 201 | 인계 · 레이아웃 꾸러미 · 로봇 ↔ 운반물 | 203 · 202 In Progress · **201 In Progress — S1 Done #334**(`94d9c7af` · 0107) | ③ 203 측위 사유 · 시계 문턱 · 202 S4 · **201 S2 Done #338**(TASK-230 S2 와 같은 계약 · 카탈로그 = TASK-201 칸 함께) · S3 관제 판정 |
| TASK-218 · 219 | 운반물 신원 · 다중 적재 | Planned (#291) | ③ 뒤 S0 함께(현장 절차는 하나씩) |
| TASK-214 | 콘솔 구현 몫 | Planned (#291) | ④ A1(31) · A2(33) = TASK-211 S3 전 |
| TASK-212 → 215 | 주문 피크 → 우선순위 · aging · 충전 조기 종료 | Planned | ⑤ TASK-212 S1 → 215 → TASK-210 S3 |
| TASK-206 · 207 | 부팅 자가 검증 · 누적 데이터 | In Progress (#322) — 206 S2 · S3 · S4 · **S4b**(자체 시험 시한 · merge `7bbe0202`) Done · 207 S2 전부 Done | 메인 = 206 S1c(에이전트 종료 코드 75) · S5 번역(`SAFETY_SELF_TEST_NO_RESULT` 포함) · **207 S3 Done #349**(Pulse · merge `fad42d55`) → 메인 207 S4 관제 사본 · S5 · S6 |
| TASK-223 | 충전 규격으로 충전기 ↔ 로봇 모델 짝짓기 | Planned (#311) | S0 ADR(판정 규칙 · `connector_type` 거취 · 백필) — 착수 시점 = Master |
| TASK-216 · 217 | 설비 규약 후속 · 운반물 판정 사다리 | Planned (#291) | 217 = TASK-216 N5 뒤 |
| TASK-134 · 135 | 교통 막힘 | Planned — 보류(#233) · **T2 밀기(push) 구현 #328**(ADR-097 `9b64ad1c`) · **push 드릴 성공 #332**(시드 W1) | 양보 때 「역행 허용」 칸(B136 검토 · Master Q1 – Q3) · 나머지는 노드 · 링크 운영을 체계적으로 여쭐 자리 |

## 다음 시작점

- 정본 = [project_state.md](../../../06_evolution/project_state.md) §다음 시작점 「▶ 다음 (#352)」 → ⓪ Pulse ⑪ 나머지 merge(새 크레이트 = Cargo.lock 항목 · CI 정기 11/1) → ① TASK-220 S1 생성기 → ② TASK-164 S0 세계 계약 → ③ TASK-207 S4 → ④ TASK-222 S5 · S7 → TASK-233. 로컬 스택은 Solution · 관제 · order-sim 을 함께 빌드(관제 전용 토큰).
- 게이트 = 관제는 `--all-features` + `TEST_FLEET_DATABASE_URL` · e2e 전체 미실행(관련 스펙만 · #342 이후)

## 이월 항목 (개인)

- `my_state.md` · `project_state.md` 는 #209 에 다이어트했다 — 마무리 때 색인에 한 줄, 본문은 현재만.
- dot-cowork 프레임워크 리포의 Gemini 이름 개명(Code Assist → Antigravity)은 프레임워크 릴리즈 때.

## 참조 세션 로그

- [session_2026-10-24_005.md](session_logs/session_2026-10-24_005.md) (#352) — 리뷰 003 네 건(관제 전용 토큰 ADR-029 Am.1) · TASK-220 S0d · S0g 첫 몫 · S0e(고객 현장 출처 제거) · ADR-101 시뮬레이션 세 축(Master 논의) · TASK-213 S0 계약 · TASK-209 Done · Pulse ⑩ · ⑪ 앞 두 조각 merge · 장치 Error 느린 재접속 판정 · 푸시 `31e248fb` · `target/` 두 곳 정리 · 마감
- [session_2026-10-24_003.md](session_logs/session_2026-10-24_003.md) (#350) — 리뷰 002(서버 보안) 다섯 고침 · 인증서 역할 분리 · ADR 상식 점검 확인 · 상식 결함 고침 넷 · Master 결정 아홉(P17 · BMS 센서 · 정지 중 오버라이드 · 짐 불일치 · 도킹 헤딩 · 시계 자동 재동기화 · TASK-233 · ADR-100 개정 · 승인 · Am.1) · Pulse merge 다섯.
- [session_2026-10-24_001.md](session_logs/session_2026-10-24_001.md) (#348) — 리뷰 2026-10-24 001 셋 닫힘 · Pulse 지시 다섯 · 볼트 R003 반입(S0a · S0b) · Q2 – Q8 · ADR-100 Proposed · 충전 드릴 · PIO 단계 시한 드릴(관제 고침 둘 · TASK-224 · 225 Done · TASK-222 S6) · TASK-207 S3 merge · ADR-079 Am.12 · ADR 상식 점검 · 마감
- 그 이전 = [state_archive.md §세션 색인](../../../06_evolution/state_archive.md#세션-색인)
