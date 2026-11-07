# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만**(1.4.0 solo 규칙: 개인 이월 · 현재 작업 ID · 공유 상태 링크 · 최신 로그). 공유 상태의 서사 · 백로그를 복제하지 않는다. #209 이전 본문 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#209 my_state.md 이관분` · 세션별 한 줄 = 같은 파일 §세션 색인.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) · solo(Forge/Lux/Sage/Pulse 겸임) |
| 활성 Milestone | MS-007 Solution Client · MS-005 Fleet · MS-008 오더 · SW 축 · MS-015 교통 정책(#367) — 현황 = [project_state.md](../../../06_evolution/project_state.md) §핵심 필드 |
| 마지막 갱신일 | 2026-11-07 (#418 마감) |
| 참조 세션 로그 | session_2026-11-07_005.md (#418) · session_2026-11-07_003.md (#416) · session_2026-11-07_001.md (#414) |

---

## 현재 담당 작업

> 활성 Task 만(#291 정의 — In Progress = 다음 시작점 순서에 이름이 있고 막힌 것 없음). 전수 = [task_registry.md](../../../04_implementation/task_registry.md) · 활성 표 = [project_state.md](../../../06_evolution/project_state.md) §활성 Task 요약.

| Task ID | 제목 | 상태 | 다음 |
|---------|------|------|------|
| TASK-231 | 링크 중간에 선 로봇은 돌지 않고 그 링크로 나간다 | **Done (#332)** — 관제 S1 · S2 · Pulse 계약 · 로봇 · 실제 스택(앞으로 · 합류 · B134) | — (후진 · 곡선 · 갈 길 없음 실제 장면 = 시드에 그 링크가 생길 때 · 「역행 허용」 칸 = TASK-134 양보와 함께) |
| TASK-226 | 곡선 링크 (ADR-096) | **Done (#328)** — S4 드릴(곡선 대 직각 r2 −17 % · r3 −21 % · TASK-226.md §8) | — (곡선 최소 반경을 「그 링크를 달릴 모델」로 = ADR-096 D7 알려진 한계) |
| **TASK-241** | 서거나 도는 노드끼리의 간섭 (ADR-105 · Am.1) | **Done (#390)** — I3 `20a92e7c` 게이트 · I4 `f8c0797c` 시드 간격 · ⑱-31 확인 |
| **ADR-106** | 명령 변경은 노드에서 · 한 노드에서 한 번 · 회전 완료 | **Done** — 관제 F1 · F2 `8111041b` · Pulse R1 merge `38d031f5`(#392) · Am.1 `9475d339` | — |
| **ADR-107** | 망 재합류(정위치 회전 · 선 추종 출발 · 맞춤 구간) | Accepted · 관제 F1 · F2 Done · **R3 Done #405**(merge `adc3962e`) · 맞춤 허용각 `c613cc1f` · V = ⑱-41 + 맞춤 드릴 합격 | **R1 Done #406**(merge `921da911` · ⑱-42 서고 도는 자리 모두 50 mm 안) · 남음 R2(Pulse) → ⑱ · R2 |
| **ADR-108** | 장치는 늦게 답한다: 요청 뒤에 읽은 값만 확인으로 | Accepted (#398) · P1 · P2a · P2b · P2c · P3 · P5 · P6 · L2 · L10 · **L8 · L9(#416 merge `a1332ec3` · ⑱-54 이송 오판 0)** Done(merge `4e85d2fd` · `8aad36b6` · `71dac37e` · `65ebbe86`) · ⑱-40 새 기준선(#403) | 리뷰 REQ-107 보고서 처리 |
| **TASK-234** | 경로 위 문 통과 (ADR-102) | In Progress (#362) — S1 – S5 Done · **S5c 사람 해제 · 문 점유 `972f396e` · `24592489`** | e2e 문 시나리오 → Done 판정 |
| **TASK-220** | 규모별 리허설 현장 — 레퍼런스 시드 | In Progress (#365) — **S1e 50 대 주행 셋 → 고침**(틱 보고 · holders · Redis · 시드 구역 겹침 · 루프 주기 · 메모리 누수) · 내일 = 시드 재승격 · ⑱-4 · 〔#362〕 S0 · S1a · S1c · **S1d Done**(주문 규칙 `312dfb2a` · 넘어짐 값 `e2d7ac56`) · **S1e 명단 `ffec57a9`** · Pulse ⑱ 첫 주행 · 라이브록 고침 `734434ab`(#364) | merge → Pulse ⑱ 재주행 → 판정(교착 = Master · 이재 단계 · Redis) → S1f 기둥 먼저 → S1b |
| **TASK-233** | 관제가 로봇을 불변 id 로 페어링한다 (시리얼은 표시) | Planned (#350) — 콘솔 안내 `40f69235` · 오버라이드 행 이동 `f14e65cb`(임시) | 진행 중 축(TASK-207 S4 · TASK-222) 뒤 첫 순서 · S0 실사부터 |
| TASK-230 | 운반물에 따른 주행 프로파일 (ADR-099) | **Done (#346)** — S0 – S4 · 조각 18 `b7de38c4` · ADR-099 Am.4 · 실제 스택 드릴 PASS(58 · 63 · 70 s) | — (알람 번역 = B20) |
| TASK-232 | 배차 응답 대기가 틱과 비상정지를 붙잡지 않는다 | **Done (#346)** — S1 `68bd0f1b` · S2 `699fabc1`(포트 `send_dispatch` · ADR-015 §11 Am.) · S3 `8642e0ab` | — (VDA5050 어댑터가 오면 `send_dispatch` 구현) |
| TASK-228 · 229 | 구역 속성 · 포트 점유 · 모델별 접근 | Planned (#317) | 228 · 229 S3 · S4 = 50 대 시드 뒤 |
| TASK-222 | PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310 · §#328) | In Progress — S8 · S9 · **S6 Done #348**(드릴 네 장면 · 관제 고침 `0215d716`) | S5 번역 · S7 |
| **TASK-224** | 충전 뒤 거취 옵션 · 충전기 점유 · 제자리 충전 (ADR-095) | **Done (#348)** — S5 충전 드릴 PASS(관제 고침 `daa86f58`) | — (알려진 한계 = TASK-224 §4) |
| **TASK-225** | 행위 점검: 기동과 충전 뒤 진출 전 (ADR-090 D9) | **Done (#348)** — S4 드릴 PASS(컨택터 걸림 · 조향 반전) | — (S3b 엔코더 = 이월 B139) |
| TASK-209 | 알람 해제 조건 정비 (ADR-079 Am.10) | **Done (#352)** — S6 메인 몫 `a839ddda`(분류 → 알람판 · 등급 배지 툴팁) | — |
| **TASK-213 · 164** | 가상 로봇 원인 주입 · 가상 환경 (ADR-101) | 213 In Progress — S0 · S1(⑪ – ⑬ merge `fef5e804` · `9855e3a4` · `cd7c9662`) · 164 Planned | S2 시나리오 연결 · 164 S0 세계 계약(TASK-210 S2 와 함께) |
| TASK-210 | 주행 시뮬레이션 서버 | In Progress (#298) — S0 · S1 Done(WSL 1 – 300 대 · 두 대 주행 주기 초과 0 · 리뷰 고침 `ba990d5d`) | S2 기동 · S3 규모 — 50 대 주행은 TASK-220 S1 |
| TASK-203 · 202 · 201 | 인계 · 레이아웃 꾸러미 · 로봇 ↔ 운반물 | 203 · 202 In Progress · **201 In Progress — S1 · S2 · S3 Done #355**(`6ab41af8` 접수 · 배정 판정 · ADR-086 Am.1) | ③ 203 측위 사유 · 시계 문턱 · 202 S4 · 201 S4 · S5 · S6(종류 없는 주문 · 드릴 맞춤) · S7 |
| TASK-218 · 219 | 운반물 신원 · 다중 적재 | Planned (#291) | ③ 뒤 S0 함께(현장 절차는 하나씩) |
| TASK-214 | 콘솔 구현 몫 | Planned (#291) | ④ A1(31) · A2(33) = TASK-211 S3 전 |
| TASK-212 → 215 | 주문 피크 → 우선순위 · aging · 충전 조기 종료 | Planned | ⑤ TASK-212 S1 → 215 → TASK-210 S3 |
| TASK-206 · 207 | 부팅 자가 검증 · 누적 데이터 | In Progress (#322) — 206 S2 · S3 · S4 · **S4b**(자체 시험 시한 · merge `7bbe0202`) Done · 207 S2 전부 Done | 메인 = 206 S1c(에이전트 종료 코드 75) · S5 번역(`SAFETY_SELF_TEST_NO_RESULT` 포함) · **207 S3 Done #349**(Pulse · merge `fad42d55`) → 메인 207 S4 관제 사본 · S5 · S6 |
| TASK-223 | 충전 규격으로 충전기 ↔ 로봇 모델 맞추기 | Planned (#311) | S0 ADR(판정 규칙 · `connector_type` 거취 · 백필) — 착수 시점 = Master |
| TASK-216 · 217 | 설비 규약 후속 · 운반물 판정 사다리 | Planned (#291) | 217 = TASK-216 N5 뒤 |
| **TASK-134 · 135** | 교통 정책 (ADR-103 · MS-015) | **In Progress (#401)** — **#401 T3 양보 `715e0201`**(TC-12 풀림 · `traffic.laden` · 실주행 남음) · T1a · T1b-1 · Am.1 + 보강 · P1 · P2 모음 · P3 돌아가기 · #382 T0 고리 탐지 · TC-15 – TC-19 고침 · #384 TC-20 – TC-24 고침 · ⑱-23 겹침 0 · 기아 없음 · #381 P1 · P3 고침 `62800cb4` · R6 `80b28df3` · 리뷰 002 `5ccfd2e6` · ⑱-15 합격 | **⑱-24 A/B**(새 세션 첫 작업 · 기동 = Pulse 창 Master 승인) → B145 시뮬 스캐너 · 충돌 보고 → B146 그림자 · 그 밖은 AI 판단(T3 · R6 나머지 · T1a 남은 정리) |
| **TASK-236 · 237** | 교통 케이스 카탈로그 · 빠른 교통 시험대 | **236 In Progress — S0 Done · P1 · P2 · P3 · #381 TC-07 시각 변형 · #382 TC-14 – TC-19 · #384 TC-20 – TC-24** · **237 In Progress — S0 · S1 · S1b Done · #381 장면 둘 · #382 TC-14 장면 + 단위 TC-15 – TC-19 · 변이 열 · #384 TC-20 – TC-24 · 변이** | ⑱-24 결과로 새 케이스 → 237 S2 · 236 S1 |
| **TASK-239** | 작업을 마친 로봇의 대기 노드 이동 · 기종별 대기 자리 (ADR-104) | **In Progress — S1 – S4 Done** `8dd637f9` · `9ac61338` · `25e19032`(S4 편집기 · e2e) · 디자인 회신 43 반입 #377 `59e6331a` | S5 확인(⑱ 주행) · TASK-229 S3 와 꼴 맞춤 |
| **ADR-105 #410** | 서려고 다가오는 로봇의 앞 여유 · `NO_STOP` 허가 끝 | **Done (#413)** — 구현 · 시드 0.81 · ⑱-47 · 서는 감속도 0.55 → ⑱-48 간극 닫힘(보호 정지 0) | ~~기동 경고~~ ✅ #414 `50508bdf` · `bc12a9b2` · 움직이는 로봇 몫 = 그림자 T1c → T8 |
| **ADR-099 Am.5** | 빈 차도 S 커브(현장 튜닝 저크 · 시드 2.0 m/s³ · 경고 띠가 저크 램프 · 가속 중 침범을 셈) | In Progress (#416) — ⑱-50 – ⑱-54 에서 오름 과속 · 노드 정지 넘침 고침 merge · **남음 = Pulse ④ 셰이퍼 천장**(⑱-54 과속 잠김 1) · 처리량은 정보로만(Master #416) | ④ merge → ⑱-55 · ⑱-56 |
| **TASK-134 T1c** | 주행 그림자 `drive_shadow` | In Progress (#418) — S1 – S4 develop merge `f3b3a5b0`(같은 링크 몸체 `on_the_way` · ① `Spot` · ③ 정정 + 띠 접선 · 회귀 고침 `f146b939`) · ⑱-57 · ⑱-58 합격(1 m 안 0 · 최소 1.00 m · `core.shadow` p99 0.4 ms) | S5 남은 것 = 300 대 예산(TASK-220 S2 시드 때) |

## 다음 시작점

- 정본 = [project_state.md](../../../06_evolution/project_state.md) §다음 시작점 「▶ 다음 (#418 마감)」 — ⓪ 게이트 418f 확인 ① REQ-108 리뷰 반입 ② 다음 드릴 = 콘솔 켬(Vite → 확인 → Master 주소 → order-sim) ③ T1c 300 대 예산 ④ 교통 정책 순서 Master 와 ⑤ CI 11/15 ⑥ B150 · B20.
- 게이트 = 관제는 `gates.py`(fmt · clippy 둘 · `test-fleet`) · 교통 규칙을 바꾸면 시험대 `traffic_bench` + 변이(스크립트 꼴 = `session_2026-10-31_005.md` §2b · §2e · 원래 바이트 sha256 복원) · `probe-world` 변경 = wasm clippy + `gen:wasm` · e2e 전체 미실행(#362 문 · #373 G3 · #375 ADR-104) · WSL 리눅스 게이트 미실행(#360 – #396 코드) · **정기 CI = 11/1(내일)**
- 세션 시작 때 Docker Desktop 이 꺼져 있을 수 있다(#371 · #373) — Pulse 주행 전에 데이터 티어 확인.

## 이월 항목 (개인)

- `my_state.md` · `project_state.md` 는 #209 에 다이어트했다 — 마무리 때 색인에 한 줄, 본문은 현재만.
- dot-cowork 프레임워크 리포의 Gemini 이름 개명(Code Assist → Antigravity)은 프레임워크 릴리즈 때.

## 참조 세션 로그

- [session_2026-11-07_005.md](session_logs/session_2026-11-07_005.md) (#418) — 리뷰 001 R1 · R3 · R2 · ⑱-55 – ⑱-58 · T1c S4 시험 · 같은 링크 몸체 · ① Spot · ③ 정정 · 회귀 고침 · T1c merge · RT_TICKS_LATE · 콘솔 띄운 드릴
- [session_2026-11-07_003.md](session_logs/session_2026-11-07_003.md) (#416) — 무언정지 고침(`drives_task` + 안전망) · Pulse 오름 과속 · 노드 정지 넘침 · L8 · L9 merge · ⑱-50 – ⑱-54 · T1c S2b · S3 · S4 · 처리량 = 정보로만 · 그림자 중복 점검
- [session_2026-11-07_001.md](session_logs/session_2026-11-07_001.md) (#414) — 기동 경고 · 기동 깜빡임 고침 · Pulse ⑦ merge · ⑱-49 과속 잠김 → 고침 · T1c 설계 · S1 · S2a · wasm 훅
- 그 이전 = [state_archive.md §세션 색인](../../../06_evolution/state_archive.md#세션-색인)
