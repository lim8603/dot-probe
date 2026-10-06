# State Archive — 과거 세션 서사 / 이력 보관소

> **문서 역할:** Log (보관). `.cowork` 다이어트(#074, 2026-07-01) 시 `project_state.md` / `my_state.md` / `task_registry.md`에서 이관한 **과거 세션 서사·이력**을 사실 손실 없이 보관한다. 현재 상태는 항상 `project_state.md`를 본다. 이 문서는 매 세션 로드 대상이 아니며, 특정 과거 세션(#0NN) 맥락이 필요할 때만 참조한다.
> **원칙:** append-only 보관. 여기서 요약을 다시 승격하지 않는다(중복 방지).

---

## 목차 (포인터 착지용)

- [project_state.md 이관분](#project_statemd-이관분-074-다이어트-2026-07-01)
  - 핵심 필드 "상태" 셀 — 과거 세션 서사 (#068~#073)
  - 한 줄 상태 — 과거 누적 서사 (#051~#073)
  - 현재 작업 스트림 — MS-004 TASK-123A~H clippy drift 시리즈
  - 다음 시작점 — 과거 세션 블록 (#065~#072)
  - AI 핸드오프 메모 — 과거 세션 (#033~#067)
  - 최근 변경 파일 / 산출물 — 이력 (TASK-020 ~ TASK-123D)
- [my_state.md 이관분](#my_statemd-이관분-074-다이어트-2026-07-01)
  - 현재 담당 작업 — Done/Cancelled Task 상세
  - 오늘의 세션 Intent — #001~#067
  - 최근 결정/작업 메모 — #061~#031
  - 참조 세션 로그 — #001~#043
- [이관분 (#103 다이어트, 2026-07-20)](#이관분-103-다이어트-2026-07-20)
  - project_state 다음 시작점 #099~#073 · AI 핸드오프 #096~#071
  - my_state 세션 Intent #092~#071 · 결정 메모 #086~#071 · 참조 로그 #086~#067 · 다음시작점 완료 블록 #102~#081
  - task_registry 비대 Done 셀 원문 (TASK-137·058A~E·141·155·059)
- [이관분 (#104 마무리 하베스트, 2026-07-21)](#이관분-104-마무리-하베스트-2026-07-21)
  - project_state ✅완료(#101) · AI 핸드오프 #097 · my_state 세션 Intent #094·#093 · 결정 메모 #087 · 참조 로그 #087
- [이관분 (#105 마무리 하베스트, 2026-07-21)](#이관분-105-마무리-하베스트-2026-07-21)
  - project_state ✅완료(#102) · AI 핸드오프 #098 · my_state 세션 Intent #095 · 결정 메모 #090 · 참조 로그 #088
- [이관분 (#108 마무리 하베스트, 2026-07-25)](#이관분-108-마무리-하베스트-2026-07-25)
- [이관분 (#110 마무리 하베스트, 2026-07-26)](#이관분-110-마무리-하베스트-2026-07-26)
  - project_state ✅완료(#105) · AI 핸드오프 #105 · my_state 세션 Intent #105 · 결정 메모 #105·#104·#098·#096·#095
- [이관분 (#112 마무리 하베스트, 2026-07-26)](#이관분-112-마무리-하베스트-2026-07-26)
- [이관분 (#115 마무리 하베스트, 2026-07-27)](#이관분-115-마무리-하베스트-2026-07-27)
  - project_state ✅완료(#112-B · #112-A · #111)
  - project_state ✅완료(#109) · AI 핸드오프 #109
- [이관분 (#118 마무리 하베스트, 2026-07-29 — #119 세션에서 소급 실행)](#이관분-118-마무리-하베스트-2026-07-29--119-세션에서-소급-실행)
  - project_state ✅완료(#115) · my_state 결정 메모 #114
- [이관분 (#119 마무리 하베스트, 2026-07-29)](#이관분-119-마무리-하베스트-2026-07-29)
- [이관분 (#121 마무리 하베스트, 2026-08-01)](#이관분-121-마무리-하베스트-2026-08-01)
  - project_state ✅완료(#116) · my_state 세션 Intent #116 · 결정 메모 #116
- [#128 마무리 하베스트 이관분](#128-마무리-하베스트-이관분-r1--최근-3세션--128127126-유지)
  - project_state 한 줄 상태 · 활성 Task 셀 — #125 · #124 원문
- [#129 마무리 하베스트 이관분](#129-마무리-하베스트-이관분-r1--최근-3세션--129128127-유지)
  - project_state 한 줄 상태 · 활성 Task 셀 — #126 원문(엑스트라 관통 ADR-036 · 능력 관통 ADR-038 · 가변 시퀀스 ADR-037)
- [#130 마무리 하베스트 이관분](#130-마무리-하베스트-이관분-r1--최근-3세션--130129128-유지)
  - project_state 활성 Task 셀 · 한 줄 상태 · 현재 작업 스트림 — #127 원문(플릿 정합 축 분리 ADR-039 · F1 능력 판정 단일 출처 · F2 커미셔닝 폭발 반경)
- [#137 마무리 하베스트 이관분](#137-마무리-하베스트-이관분-r1--최근-3세션--137136135-유지)
  - project_state 한 줄 상태 — #134 원문(되감기 재생기 전환 · MCAP 세그먼트 녹화 · 진입 114 ms · ADR-042 · TASK-157)

- `#183 마무리 하베스트 이관분` — project_state 한 줄 상태 #179 문단 · 작업 스트림 #179 항목(ADR-060 + Slice 1 포트 방향 + 편집기 실사)
- `#185 마무리 하베스트 이관분` — project_state 한 줄 상태 #183 상세 2단락 · 작업 스트림 #182·#180 항목 · my_state 활성 Milestone 셀 #182~#173 원문
- `#233 하베스트 이관분` — project_state 상태 칸 · 작업 스트림 · 핸드오프 #230 원문 · 최근 승인된 결정 #224 · #223 원문
- `#234 하베스트 이관분` — project_state 상태 칸 · 한 줄 상태 · 작업 스트림 · 핸드오프 #231 원문 · 최근 승인된 결정 #225 원문

> 세션 번호(#0NN)로 본문을 검색해 필요한 블록만 읽는다. 각 블록은 원본 문서 라인 범위를 원문 그대로 보존한다.

---

## 세션 색인

> #209 신설(Master: 「세션 번호만 적어 두고 이관분이라 하면 뭘 어떻게 알고 찾아가나」). 한 줄이 비어 있는(—) 세션은 그 번호를 다시 만질 때 채운다. 원문 절 = 이 파일 안의 `## … 이관분` 제목. 로그 = `members/lim8603/workspace/session_logs/`(gitignore · 로컬).

| # | 날짜 | 무엇을 했나 (한 줄) | 원문 (state_archive 절) | 세션 로그 |
|---|---|---|---|---|
| #257 | 2026-10-06 | (Pulse) 리뷰 2026-10-06 002 R1(전체 정지는 그 뒤의 사람 리셋만 푼다 · 브레이크 포함) · R2(가상 PLC 예비 충전 릴레이) · **규약 실행기 `core/probe-handshake`**(순수 동기 상태기계) · PIO 런타임 배선(`attach_pio` · 이재 중 끊김 → 정지) · 설비 흉내 응답기 `SimEquipment` · 알람 셋 · D12 이른 답 · D9 원인 「로봇 동작 실패」 · merge = #256 | — | session_2026-10-06_005.md |
| #256 | 2026-10-06 | §7 커밋 · `pulse/pio-device` · `pulse/review-2026-10-06-002` merge 둘 · ADR-085 표준 대조 보강(D12 정정 · D13 `transfer` / `transfer_done` · D18 `expect_off` · D19 `role` · #257 이른 답 · D9 원인) · 리뷰 2026-10-06 002(REQ-041) 4 건 처리(R3 대역 설치본 소유 · R4 승격 잠금 순서 = 메인) · REQ-043 · N1 조사(결정 넷) | 아래 「끝난 다음 시작점 — #253 마감」 | session_2026-10-06_004.md |
| #255 | 2026-10-06 | (Pulse) S10 설계 §7 로봇 쪽 절 · `PioPort` · 가상 PIO 장치 · 표준 대조(`expect_off` · `role` · `transfer_done`) · merge = #256 | — | session_2026-10-06_003.md |
| #254 | 2026-10-06 | (Pulse) 컨택터 제어 · 런타임 자체 정지 · 리뷰 001 R2 · 출발 경고 · 표시등 · merge = #253 | — | session_2026-10-06_002.md |
| #253 | 2026-10-06 | #252 몫 게이트 → 푸시 · **TASK-193 e2e G2 정합 + ADR-082 D10**(라이브 = 메인 관제 설치본 필수 · 「기본 관제」 → 서버 설정 주소 · e2e 대역 관제 = `solution-serve-test` 시험 전용 경로) · Pulse merge 넷(컨택터 · 자체 정지 · 리뷰 R2 · 출발 경고) · 리뷰 2026-10-06 001(REQ-040) 5 건 처리 · **TASK-199 S10 설계 승인 → ADR-085**(설비 규약 실행 · D1 ~ D17 · 현장 사실 F-RF · S10-8 ~ S10-11 · RF 주소 선례) · REQ-041 · REQ-042 · 이월 B100 · B101 | 아래 「AI 핸드오프 메모 — #246」 · 「끝난 다음 시작점 — #252 마감」 | session_2026-10-06_001.md |
| #252 | 2026-10-05 | P7 · 안전 장치 배선 · 리뷰 003 R1 ~ R4 · 가상 BMS merge · 리뷰 002 R1 · R2(Stopping 전이 `version` · 잠금 연결 기한) · 리뷰 003 R5(`StopAsked`) · TASK-193 L11(복제 계약 · 수명 주기 칩 · 실행 중 솔루션 선택기 · 출처 줄 · 복제 다이얼로그) · 메모리 정리 · B97 ~ B99 · REQ-040 · 마지막 게이트 미완 | project_state 핸드오프 메모 | session_2026-10-05_006.md |
| #251 | 2026-10-05 | (Pulse) robot-serve 안전 장치 배선 · ADR-079 Am.4(브레이크 체결 · 해제 소유) · 가상 브레이크 · 스캐너 · 운영 스위치 · 리뷰 003 R1 ~ R4 · 가상 BMS · 컨택터 · merge = #252 | — | session_2026-10-05_005.md |
| #250 | 2026-10-05 | (Pulse) 리뷰 2026-10-05 001 R3 ~ R8 수정 · TASK-195 P7(브레이크 API · 장치 복구 분리) · 필드버스 포트 · ADR-006 개정 · merge = #247 (R3 ~ R8) / 다음 세션 (P7) | — | session_2026-10-05_004.md |
| #249 | 2026-10-05 | (Pulse) S9 스캐너 필드 세트 · 확인 기한 200 ms · 정지 상태 감사(자동 해제 = 경로 위 정지 · 운영 스위치 · ADR-018 개정) · TPM 켬/끔 점검 · merge = #247 | — | session_2026-10-05_003.md |
| #248 | 2026-10-05 | (Pulse) 리뷰 001 R7 · R8 · TASK-199 S9 안전 입력(Danger 일시정지 · 측위 저하 · BMS · 접촉기 · 어태치먼트) · `QuerySafety` · ADR-079 Am.2 · ADR-011 개정 · TPM 끔 145 분 SMI 0 · merge = #247 | — | session_2026-10-05_002.md |
| #247 | 2026-10-05 | 리뷰 001 처리(관제가 거둔 일 = 취소 · 세션 기록 순서 · 호출 전체 기한 + 같은 꼴 넷 · R4 = 패치 안 함 B94) · CI 풀런이 멈춘 시험에 ≈ 990 소모 → 원인 = tokio 워커를 막는 액터 호출(`off_worker`) · CI 잡 기한 · 잔여 ≈ 146 · Pulse merge 다섯 · 리뷰 2026-10-05 001 처리 · 002 반입(수정 = 다음) | §#247 하베스트 이관분 | session_2026-10-05_001.md |
| #246 | 2026-10-04 | 브리핑 `du64` 규칙 → 진입점 · 리뷰 007 실결함 4 처리(R1 작업양식 핀 스냅샷 판정 · R2 오버레이 버전 펜스 + 저장의 솔루션 행 공유 잠금 · R3 롤백 = 팩 포트 판정 + Advisory `recorded_ports_current`(Master) · R4 `PackError`) · ADR-020 규칙 · REQ-036 · 리뷰 001 반입 · 8 건 + R2b 검증(수정 = 다음) | §#246 하베스트 이관분 | session_2026-10-04_001.md |
| #245 | 2026-10-03 ~ 04 | 질의응답(Q1 ~ Q9 · F1 ~ F5) → ADR-084(서비스 세션 · 대기 요청 티켓 · 세대) · 리뷰 006 실결함 6 처리(R1 티켓 · R4 세션 · R2 기한 · R3 경로 복구 · R5 풀 반납 · R6 권한 숨김) · 취소 ≠ 실패(업데이트 취소 · 운영자 취소) · 「포기」 → 「취소」 · Pulse merge + REQ-034 · REQ-035 | §#245 하베스트 이관분 | session_2026-10-03_009.md |
| #244 | 2026-10-03 | (Pulse) TASK-195 P6 — 격리 측정 · 메모리 정책 · 조용한 측정 · 모든 CPU 동시 정지 = 펌웨어 SMI · TPM 끄자 SMI 0(정황) · merge 는 #245 | — | session_2026-10-03_008.md |
| #243 | 2026-10-03 | 리뷰 005(REQ-025 ~ 029) 실결함 10 처리(늦은 옛 오버라이드 전송 = 세대 판정 · ADR-068 Am.5 · 옛 스키마 리스 · 답 없는 DB · 관제 · 전달 상태 조회 · 게이트 판정) · TASK-199 S8 = 승격 · 고정 집행(라이브에는 언제나 팩 · 롤백 = 기록된 팩 · 작업양식 = 핀 · SW 핀 드리프트 · ADR-020 Am. · ADR-065 Am.2) · Pulse 좌석 · worktree · 이월 B91 · B92 · REQ-032 · 033 | §#243 하베스트 이관분 | session_2026-10-03_007.md |
| #242 | 2026-10-03 | TASK-199 S6 = 재시작 뒤 교통 경로 재구성(보낸 경로 `Task.route` 원장 · 보고된 멈춤 다시 들기 · 못 세우면 Pause + 알람 · ADR-051 Am.3) · S7 = SW 업데이트 실패 사람 대기 + 알람(`SoftwareUpdateSettled` · 양방향 재전송 · 시한 20분 관제 설정 · 「업데이트 기록」 탭 · ADR-048 Am.6 · Solution 쪽 서브에이전트) · SW 권한 정리(클라 `solution:sw:install`) · 서식 사고 원복 · REQ-030 · 031 | — (본문 = project_state 최근 3) | session_2026-10-03_006.md |
| #241 | 2026-10-03 | 리뷰 003(Step1 재검사) 실결함 3(자동 롤백 설치 잠금 · 짝의 리스 길이 0012 · 격리 저장 재시도) · TASK-199 S5 = 스텝 대상 판정 · 현장 옵션 `order_targets` · 출발 직전 보류 + `fleet_route_unavailable` · Solution 어휘 닫기(ADR-037 Am.2) · 리뷰 004(Step2) 실결함 3(리스 재취득 세탁 · 원장 대기 예산 · 인터럽트 회수) · CI 풀런 초록 · REQ-027 ~ 029 | — (본문 = project_state 최근 3) | session_2026-10-03_005.md |
| #240 | 2026-10-03 | (Claude 데스크탑 · #237 ~ #239 와 병행) 실물 RT 타겟 PC 구축 · 측정 — PREEMPT_RT 커널 · 기준선 · 원인 추적(스왑 → NVMe) · ADR-078 Amendment 1 · `docs/hardwares/` · 실시간 스레드 = 첫 격리 CPU · 격리 적용 | — (본문 = project_state 최근 3) | session_2026-10-03_004.md |
| #239 | 2026-10-03 | 메모리 · 지식 정리 — 메모리 92 → 12 · 전역 CLAUDE.md · `domain_principles.md` 신설 · KB 165 → 75 KB(`knowledge_base_archive.md`) · dev guide 함정 · 훅 여섯(한국어 판정 · git 가드 · 주석 스킬 · 메모리 점검) | — (본문 = project_state 최근 3) | session_2026-10-03_003.md |
| #238 | 2026-10-03 | TASK-199 S3 = 운영 꺼짐 전달 복구(ADR-068 Am.4 — `solution_override_delivery` 세대 번호 · 0094 · 통지 · 수동 sync(이제 오버라이드 포함) · 5 s 일꾼 · `InitFleet` 이 같은 기록 · 사유 셋 · `GET …/overrides/delivery`) · 「지금 꺼진 것」 배지에 「관제 미반영」 · 대역 관제 `Answer` · H19 종결 · REQ-025 | `## #241 하베스트 이관분` | session_2026-10-03_002.md |
| #237 | 2026-10-03 | TASK-199 S2 = 침묵한 로봇의 Offline 판정(ADR-052 Am.3 — conduit 박동 1 s · 보고 나이로 `silent` · 명단 Offline · 할당 제외 · `robot_comms_lost` · 든 작업은 그 로봇에 · 액터 panic 보호 · 큐에 못 넣은 교통 인터럽트 재무장) · 판정 시간 = 관제 설정(기본 10 s · `/config/comms` · 관제 DB `ledger.fleet_settings` · 보존도 이동 — ADR-056 Am.) · 콘솔 「관제 설정」 · 리뷰 2026-10-03 001 실결함 4 · 드릴 `conduit_comms_lost.rs` · H9 종결 · REQ-024 | `#239 하베스트 이관분` | session_2026-10-03_001.md |
| #236 | 2026-10-02 | TASK-199 S1 = conduit 인터럽트 · 태스크 끝 · `paused`(ADR-052 Am.2 — 세 어댑터가 보내고 답을 기다림 · 최소 로봇 처리 · 전달 못 한 교통 Pause/Resume 재무장 `interrupt_undelivered`) · 차단기 곁가지 결함(`ended_by_fleet`) · 드릴 `conduit_interrupts.rs` · B79 · H3 종결 · REQ-023 | `#239 하베스트 이관분` | session_2026-10-02_002.md |
| #235 | 2026-10-02 | 리뷰 셋 처리(2026-09-30 002 · 2026-10-02 001 · 002 — 반쪽 CA `refuse_half_a_ca` · 점유된 브로커 포트 `start_broker` · 멈춘 기록기 · 거절 주문이면 `keeps_up` 거짓 · 한 틱의 같은 취소 한 번 · 원장에 없는 주문의 취소는 큐에 안 넣음 · 밀린 문서 주석) · 리셋 뒤 CI 풀런 셋(≈ 628 환산분 · 테스트 쪽 실패 넷 수정) · `review.py` 처리 전 정정 · 요청 닫힘 판정 · CI 정기 2주(Master) · REQ-022 | `## #238 하베스트 이관분` | session_2026-10-02_001.md |
| #234 | 2026-09-30 | 리뷰 2026-09-30 001(REQ-019 회신) 실결함 3 처리 — 복원이 미처리 취소 · 최근 끝난 작업을 두 경로 모두 가져온다(`FleetPersistSnapshot` · `ledger_restore::load`) · 취소는 그 주문을 받아들일 때까지 기다린다(`waiting_withdrawals`) · 명령 관문은 밀린 원장을 한 번만 기다리고 주문 단위로 판정한다(ADR-077 Am.2 보강) · 디자인 회신 35 의 💬 답 판 반입 · REQ-021 · 리뷰 좌석이 보고서 반입을 되돌렸다가 되살림 · `worker-sonnet` effort high | `## #237 하베스트 이관분` | session_2026-09-30_002.md |
| #233 | 2026-09-30 | RSK-015 해소 = TASK-200(로봇마다 인증서 · rumqttd `validate-tenant-prefix` · 토픽 `/tenants/{로봇}/conduit/…` · 관제는 프로세스 안 링크 `ConduitHub` · ADR-053 Am.1) · 교통(TASK-134 · 135)은 관제 정책 논의로 보류 · VDA5050 3.0 이상만 · rumqttd 패치 안 함 · 타사 로봇은 로봇 곁 중계 쪽 · `target/` 60 GB · REQ-020 | `#236 하베스트 이관분` | session_2026-09-30_001.md |
| #232 | 2026-09-29 | 리뷰 2026-09-28 002 처리(원장 표 되살림 `0010` · 끊긴 복귀 재개 · 위조 보고 방어 `--from` · 설치 경합 · 출력 유예) · `Exec` 후손 옵션 · 디자인 회신 35 반입 · 로봇 명령 · 취소를 원장에 적은 뒤에(ADR-077 Am.2) · 재접속 「다를 때」 가지(ADR-051 Am.2) · ADR 빈 가지 감사(영향 높음 19) · TASK-199 · REQ-019 | `#235 하베스트 이관분` | session_2026-09-29_001.md |
| #231 | 2026-09-28 | TASK-193 §22 N1~N4(라이브 관제는 배경의 것 — 복제는 관제를 복사하지 않음 · `fleet_live_reserved` · 승격이 관제를 물려받음 · 은퇴 행은 짝 규칙에서 빠짐 · 0092 / 게이트 `live_fleet` / 호스트 대소문자 0093 · 설치본 id 를 `Configure` 로 → 인계 / 라이브 시나리오 읽기 전용 · 복제 때 따라감) · 디자인 요청 35 · TASK-198 파일 채널 등록 · PROP-008 기각 | `#234 하베스트 이관분` | session_2026-09-28_003.md |
| #230 | 2026-09-28 | TASK-197 A1 게이트 = 드릴 `r11c_rejoin.py` 개편 34/34(관제 A = 에이전트 서명 설치본 · 스캔 · 승인 · `Stage` · `Install` 개체값 · 감시자 판정 → `Exec` `db-rejoin` → 실 DB 되감기) · 업데이트가 개체값을 지우던 결함 수정 | `#233 하베스트 이관분` | session_2026-09-28_002.md |
| #229 | 2026-09-28 | 에이전트 = 표준 동작만 가진 도구(ADR-083 · TASK-197) · A0 `Exec` · A1 옛 주 DB 판정을 감시자로(리뷰 2026-09-28 R1 · R4 해소) · §22 라이브 관제는 배경의 것 · 라이브 = 실물 로봇(ADR-082 D9) · REQ-018 | `#232 하베스트 이관분` | session_2026-09-28_001.md |
| #228 | 2026-09-27 | 리뷰 005 처리(실결함 5 · 리스로 승격한 타임라인만 되감기) · 디자인 반입(34 회신) · B90 M4 콘솔 · 등록 신원 확인 · 승격이 시뮬레이터를 풂 · ADR-082 D8(솔루션 = 배경 하나 · 크로스맵 = 솔루션 사이 · 배경 ≠ 층) | `#231 하베스트 이관분` | session_2026-09-27_006.md |
| #227 | 2026-09-27 | 리뷰 004 처리(짝의 리스 길이는 하나 · 감시자 입구 mTLS · 주석 흔적) · TASK-193 R11c 옛 주 DB 자동 복귀(에이전트 타임라인 판정 · 되감기 · Solution DB 역할 · `fleet_db_rejoined` · 드릴 30/30) · 에이전트 상태 파일 원자적 쓰기 · REQ-016 | `#230 하베스트 이관분` | session_2026-09-27_005.md |
| #226 | 2026-09-27 | 디자인 반입(요청 33 · 32 맞춤 · 🧭 열셋) · 리뷰 003 처리(읽지 못한 주문 이중 정리 · 주석 · `serve` 없는 빌드) · TASK-193 R10b-2 관제 간 박동(드릴 13/13) · R11b 동기 목록 맞추기 · 전환 드릴 17/17 · 「DB 느리면 리스 잃음」 결함 · REQ-014 · 015 · B90 관제 짝 여럿 · R17 설명서(Master) | `#229 하베스트 이관분` | session_2026-09-27_004.md |
| #225 | 2026-09-27 | TASK-193 R10 설계(§19 · R10a 지금 / R10b 감시자 리스는 R11 과 함께 · Master 승인) · R10a 멈춤 울타리(루프 박동 · 종료 코드 4) · 클라이언트 주소 둘(Solution · order-sim · 로봇 · 콘솔) · 드릴 `--builtin` 30/30 + 루프 멈춤 단계 · ADR-081 #225 개정(D8) | — (본문 = project_state 최근 3) | session_2026-09-27_003
| #224 | 2026-09-27 | 리뷰 002 실결함 셋(승인 순서 · Solution 역할 인증서 `solution-client.crt` · 대기 표면 먼저 바인드) · TASK-193 R16 전환 알람 `fleet_failover`(드릴 23/23) · R15 K4 읽지 못한 주문 정리 API(`unreadable_record`) · 문자열 줄 이음 복구 · 디자인 요청 33 · REQ-013 | [#227 하베스트 이관분](#227-하베스트-이관분) | session_2026-09-27_002.md |
| #223 | 2026-09-27 | 리뷰 요청 REQ-008 ~ 012 · TASK-193 R8 이중화 드릴(대기 하위 축 · `respawn_exit_codes` ADR-048 Am.4 · 발견 소켓 상속) · 리뷰 기준점 규칙 · 리뷰 001 실결함 넷(리스 단조 시계 · 시간 동기화 성공 판정 · 예외 대기 조치 커밋 뒤 응답 · 소속 토큰) · 버전이 다른 짝 정책(ADR-077 Am.1) · R15 대부분 | [#226 하베스트 이관분](#226-하베스트-이관분) | session_2026-09-27_001.md |
| #222 | 2026-09-26 | 오늘 업무일지 · 링크드인 요약(대화) · 디자인 회신 31 · 32 반입(계약 둘 · 29 · 30 · 🧭 둘 archive `arc-69`~`72`) · TASK-193 R7 원장 활성 리스 · ⓪ 대기 · 리스 상실 = 종료 · 드릴 둘 · ADR-081(부팅 · 종료 · 이중화 · ADR-077 개정) | `## #225 하베스트 이관분` | session_2026-09-26_005.md |
| #221 | 2026-09-26 | TASK-195 P3 · P4 + REQ-007 리뷰 실결함 4 · ADR-079 Am.1 · TASK-169 백엔드 전부(S4b~S6 · 현장 옵션 · 다시 운반 · 원장 집계) · TASK-194 T1 · T3(ADR-080) · 에이전트 등록 ADR-047 Am.2 · Docker 티어 둘 | `#224 하베스트 이관분` | session_2026-09-26_004.md |
| #219 | 2026-09-26 | 디자인 회신 29 · 30 · 예외 대기 두 층(S4b) · TASK-193 R4 종료 시퀀스 · R12 재기동 · 반복 죽음 · 부팅 격리 · 드릴 · 리뷰 003 · B84 종결 · TASK-196 Done(알람 · 언어 저장 · 거부 사유 · 임무 이름) · PROP-002 D2 · D3 · D1 A안 결정 | #219 하베스트 이관분 · 본문 원문(스트림 · 결정) = `#222 하베스트 이관분` | session_2026-09-26_002.md |
| #218 | 2026-09-26 | 리뷰 006 · 001 · 002 처리 · TASK-169 S0-g 재개 커서 · S1~S4 · S2 종결 사유 · 짐 위치 · 재시작을 부팅 · 종료 시퀀스로 분리(TASK-193) · 이중화 설계(메인 · 백업 · 다수결 리스 · 에이전트 = 자원 에이전트) · 시간 동기화(TASK-194 · T0 시계 점프 수정) · ADR-078 PREEMPT_RT(TASK-195) · MS-014 · 스케줄 재편 · TASK-193 R0~R3 Done(실행 기록 · 부팅 단계 · 인계 요청 · 로컬 스택 드릴) · D6 정지 경로 | `## #218 하베스트 이관분` | session_2026-09-26_001.md |
| #217 | 2026-09-26 | 푸시 · 리뷰 005 처리(실결함 10 · 공백 11) · TASK-169 설계 확정 · 최상위 원칙 「오더를 잃지 않는다」 → PROP-005 승인 · ADR-077(관제 TimescaleDB 원장 · 적고 나서 수락 · outbox · Redis 는 커밋된 행만) · S0 여섯 조각 Done(재시작 복원 · 보존 90일 · 노출 기한 벽시계) · 곁가지(중복 덮어쓰기 · Dropped 침묵 · 빈 양식 / 빈 target InitFleet 거절 · order-sim id 재사용) · 승격 게이트 `job_templates_have_steps` | `## #217 하베스트 이관분` | session_2026-09-25_004.md |
| #216 | 2026-09-25 | PROP-003 막힘 판별(사라진 로봇에 묶인 복원 미션 → ADR-051 Am.1) · 로컬 스택 저장소 비움 · D2 C3a(`off_graph` · 로봇 크기) · C3b(교체 전 이동) · D5 정지 순서 본체(ADR-070 Am.3 · `Stopping` · `FleetReleased` · `confirm-stop`) · REQ-005 · PROP-007 Approved(짐을 든 채 멈춘 주문 = 예외 대기 · ADR-035 재논의 1차) · TASK-169 재정의 | `## #216 하베스트 이관분` | session_2026-09-25_003.md |
| #215 | 2026-09-25 | dot-cowork 1.5.1 · Gemini 리뷰 001 · `review.py` 왕복 · 규칙 30 개정 · PROP-003 B1 · B2 · 결정 D1~D5 · D5 계약 정리 · D1 운영 중 동기화 · D3 채널 capability · D4 OTA 이어받기 · D2 월드 인계 C1 · C2(예약 교체 · `/world`) · 리뷰 002~004 처리(401 복구 · 외부 바인드 CA 필수 · SW 업데이트 콘솔 전용) · REQ-001~004 | `## #215 하베스트 이관분` | session_2026-09-25_002.md |
| #214 | 2026-09-25 | 디자인 회신 26~28 반입 · TASK-190 S5~S7 → Done(client 주석 영문 · i18n 5곳 · 한글 10,733 → 0 · 추적 2,020 → 0 · 분량 +1.3% · Sonnet 독립 표본 검토 29/32) · 곁가지 결함(알람 해제 건수 · e2e 가 tsc 밖 · 목록 100건 절단 약 30곳) · PROP-003 보안 셋(A1 SW 주문 Administrator · A2 브로커 mTLS 필수 · A3 agent 다운로드 TLS) · ADR-053 개정 · ADR-040 #180 개정 기록 · PROP-002~006 커밋 · PROP-006 리뷰 클론 구축(Master) · B87 · B88 | `## #214 하베스트 이관분` | session_2026-09-25_001.md |
| #213 | 2026-09-24 | TASK-189 종료(B76) · TASK-190 계획 · 주석 규칙 스킬 · 판정기/lint 도구 · S0~S4(백엔드 전체 주석 영문 · 사실 교정 약 600 · 실결함 약 35 수정) · ADR-076 · Master 결정(마지막 Administrator 가드 · 활동 이력) · B77~B86 | `## #213 하베스트 이관분` | session_2026-09-24_001.md |
| #212 | 2026-09-23~24 | TASK-189 S2 공통 조각(A1~A12 · `FilterField` · 폼 층 · 단위 셀 · 빈 상태 · `fs` 토큰 298곳) · S3 화면 열넷 · 디자인 리뷰 오퍼스 넷 → 결정 R1~R26 + 결함 약 60 반영(공통 층 · 화면 넷 병렬) · 사용자 권한 범위 보안 · Signup 은퇴 철회 → TASK-191 등재 · 서브에이전트 정의 둘 | `## #212 하베스트 이관분` | session_2026-09-23_001.md |
| #211 | 2026-09-22 | TASK-165 S4 배터리 어림셈(0079 · 카탈로그 23) · 규약 §2 로컬 읽기 정정 · 요청 24 반입(33장 · 디자인 시스템 저장소 사본) · TASK-189 S1 테마 층(`tokens.ts` · `theme.ts` · DataGrid 로케일) + 잔차 목록 · 요청 25(시안 불일치 일곱) · TASK-190 등재 | `## #211 하베스트 이관분` | session_2026-09-22_001.md |
| #210 | 2026-09-21 | TASK-165 S3(운반물 선언 0078 · 적재 봉투 · service_point 왕복 · 대기 노드 · 카탈로그 22) + B9 벽 통과 링크 + B74 툴바 검색 · 관제 e2e 픽스처 여섯 수리 · B75 밀도 정렬 등재(분리 시점에) | — | session_2026-09-21_002.md |
| #209 | 2026-09-21 | 승격 게이트 정직화 TASK-165 S0 · S1 · S2(ADR-075 · 카탈로그 19) · 용량 다이어트 · 방화벽 프롬프트 · 진입점 넷 재작성 · dot-cowork 1.4.0 · project_state 다이어트 | — | session_2026-09-21_001.md |
| #208 | 2026-09-20 | TASK-162 선언 → 핀(0073) · B47 SW 릴리즈 핀(0074) · B11 · B19 · B37 · B72 · B73 해소 | `## #211 하베스트 이관분`(스트림 한 줄) | session_2026-09-20_002.md |
| #207 | 2026-09-20 | 디자인 🧭 지시 반입(시안 열하나) · B55 · B48(CI `solution-db`) · B70 · HEAD 적색 2건 정정 · 9/20 풀런(288 환산분) | — | session_2026-09-20_001.md |
| #206 | 2026-09-18 | B69 · B67 · B68 · B66 종결 · ADR-074 고정 어휘 · 디자인 반입(요청 22 · 23) · 개발 DB purge 248 | — | session_2026-09-18_001.md |
| #205 | 2026-09-17 | Claude Design MCP 읽기 경로 · TASK-175 S1 · S2 · S3 Done(배경 편집기) · B65 · B62 종결 | — | session_2026-09-17_002.md |
| #204 | 2026-09-17 | TASK-188 S3 · S4 · S5 Done(행 액션 한 벌 · RBAC 행렬 · 🧭 운반물 원장) · 디자인 회신 반입 · 규칙 38 · 39 | #206 마무리 하베스트 이관분 | session_2026-09-17_001.md |
| #203 | 2026-09-16 | ADR-068 Amendment 3(고아 오버라이드) · `bidirectional` 은퇴 · 디자인 6차 규칙 셋 | #206 마무리 하베스트 이관분 | session_2026-09-16_002.md |
| #202 | 2026-09-16 | TASK-187 Done — 편집기 다섯 카드 한 틀 · id 편집 · 다중 선택 정렬 | #205 마무리 하베스트 이관분 | session_2026-09-16_001.md |
| #201 | 2026-09-15 | 디자인 4차 회신 반입 · ADR-073 개체 배정 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8 | #205 마무리 하베스트 이관분 | session_2026-09-15_001.md |
| #200 | 2026-09-14 | 디자인 4차 요청 · ADR-072 링크 방향 · ADR-066 통합본 · UX 규칙 36 · 37 · TASK-184 · 185 Done | #204 마무리 하베스트 이관분 | session_2026-09-14_001.md |
| #199 | 2026-09-13 | — | #202 마무리 하베스트 이관분 | session_2026-09-13_002.md |
| #198 | 2026-09-13 | 포트 축 완결 · ADR-071 · TASK-179 · 181 Done · 낱말 「영역」. | #201 마무리 하베스트 이관분 | session_2026-09-13_001.md |
| #197 | 2026-09-12 | 시뮬레이터 트리거 실사 → ADR-070 · 규약 소유자 이전(ADR-063 A1) · 양방향 규약(TASK-182 S1). | #200 마무리 하베스트 이관분 | session_2026-09-12_003.md |
| #196 | 2026-09-12 | 솔루션 섹션 이름 정정 + TASK-180 S8~S11. | #199 마무리 하베스트 이관분 | session_2026-09-12_002.md |
| #195 | 2026-09-12 | 3차 시안 요청 회차 · TASK-180 S1~S7 · S12 · TASK-178 S0 ①. | #199 마무리 하베스트 이관분 | session_2026-09-12_001.md |
| #194 | 2026-09-08 | — | — | session_2026-09-08_001.md |
| #193 | 2026-09-07 | TASK-177 S1 공통 조각 + S2 넷 화면 정합 → TASK-177 Done. | #196 마무리 하베스트 이관분 | session_2026-09-07_002.md |
| #192 | 2026-09-07 | TASK-176 완주(다이얼로그 · 안내 드로어 · 주문 프레임 · 「잠김」 칩 · 브레드크럼) + TASK-177 S0 서버 정합(0053). | #196 마무리 하베스트 이관분 | session_2026-09-07_001.md |
| #191 | 2026-09-06 | 디자인 회신 16파일 반입 + TASK-176 설비 슬라이스(0051 · 포트 배열) + 배경 슬라이스(0052). | #194 마무리 하베스트 이관분 | session_2026-09-06_003.md |
| #190 | 2026-09-06 | design-context 정리 · 검수 10건 판정 · 결정 4(보관 · enable · 버전 설명 제거 · 접두어 전역) · TASK-176 로봇 슬라이스. | #193 마무리 하베스트 이관분 | session_2026-09-06_002.md |
| #189 | 2026-09-06 | 디자인 3판 + 후속 2판 반입 · ADR-067 · 역할 부여 규칙 · TASK-176 사용자/조직/운반물 화면 · TASK-177/178 신설. | #192 마무리 하베스트 이관분 | session_2026-09-06_001.md |
| #188 | 2026-09-05 | 디자인 2차 요청 3분할(A·B·C) + ADR-064/065/066 + TASK-175 S0 · TASK-176 서버 계약(0046·0047) + A 회신 반입. | #191 마무리 하베스트 이관분 | session_2026-09-05_003.md |
| #187 | 2026-09-05 | TASK-174 후속 ⓐ~ⓔ · 디자인 1차 수정 반입 · 배경 버전 핀 0045 · ADR-064 · TASK-175/176 신설. | #190 마무리 하베스트 이관분 | session_2026-09-05_002.md |
| #186 | 2026-09-05 | — | #189 마무리 하베스트 이관분 | session_2026-09-05_001.md |
| #185 | 2026-09-04 | 디자인 회신 17파일 반입 + 「이재」·「적재」 라벨 결정 + git 인덱스 복구·푸시. | #188 마무리 하베스트 이관분 | session_2026-09-04_003.md |
| #184 | 2026-09-04 | 클라이언트 전수 코드리뷰 + 결함/경고 4건 수정(5a654063, Gemini 실험 세션). | #187 마무리 하베스트 이관분 | session_2026-09-04_002.md |
| #183 | 2026-09-04 | ADR-063 Accepted(규약 = 고객사 조직 기준정보) + Master 시안 검수 3건 + ADR-060 Slice 2 포트 소유 Done · e2e 11. | #186 마무리 하베스트 이관분 | session_2026-09-04_001.md |
| #182 | 2026-09-03 | ADR-062 설비 세 층 확정 + TASK-173 S1·S2·S3 완주 · e2e 50. | #185 마무리 하베스트 이관분 | session_2026-09-03_002.md |
| #181 | 2026-09-03 | — | — | session_2026-09-03_001.md |
| #180 | 2026-09-02 | ADR-061 직접 통신 프로파일 모델 + Security green + CI 백로그 #166~#179 크로스OS 그린. | #185 마무리 하베스트 이관분 | session_2026-09-02_001.md |
| #179 | 2026-08-30 | — | #183 마무리 하베스트 이관분 | session_2026-08-30_002.md |
| #178 | 2026-08-30 | — | #182 마무리 하베스트 이관분 | session_2026-08-30_001.md |
| #177 | 2026-08-29 | — | — | session_2026-08-29_005.md |
| #176 | 2026-08-29 | — | — | session_2026-08-29_004.md |
| #175 | 2026-08-29 | — | #182 마무리 하베스트 이관분 | session_2026-08-29_003.md |
| #174 | 2026-08-29 | — | #182 마무리 하베스트 이관분 | session_2026-08-29_002.md |
| #173 | 2026-08-29 | — | #182 마무리 하베스트 이관분 | session_2026-08-29_001.md |
| #172 | 2026-08-28 | — | — | session_2026-08-28_001.md |
| #171 | 2026-08-23 | — | #182 마무리 하베스트 이관분 | session_2026-08-23_005.md |
| #170 | 2026-08-23 | — | #182 마무리 하베스트 이관분 | session_2026-08-23_004.md |
| #169 | 2026-08-23 | — | #182 마무리 하베스트 이관분 | session_2026-08-23_003.md |
| #168 | 2026-08-23 | B20 프론트 관통(알람 탭 「활성」 필터) + VDA5050 논의 종결 + TASK-067 슬라이스 C(콘솔 합류·실 알람 end-to-end) + 실사용 발견 결함 4건 배치 수정. | #171 마무리 하베스트 이관분 | session_2026-08-23_002.md |
| #167 | — | 로봇 fault 축 B20 착수: 알람 계약 배선 백엔드 6크레이트 관통(ADR-054 · `FleetUpdate.alarms`+`RobotLive.alarm_grade` · 첫 AlarmCleared 발행자 · conduit 첫 발행자 · tracer `conduit_alarms`). | #170 마무리 하베스트 이관분 | — |
| #166 | 2026-08-23 | TASK-160 B46-B 강제 종료 액션 관통(`CONTROL_FORCE_STOP` verb · `kill_matching` pid kill · `POST /force-stop` developer · 개체 결속 409 · 확인 다이얼로그 · 실 hung 프로세스 브라우저 관통). | #170 마무리 하베스트 이관분 | session_2026-08-23_001.md |
| #165 | 2026-08-22 | TASK-170 S3b+S3+S5 → S0~S5 Done · ADR-051(SQLite durable · 미션 재구성 명시 진행도·fan-in · 실 프로세스 재시작 "restored 12 orders, 12 missions"). | #170 마무리 하베스트 이관분 | session_2026-08-22_004.md |
| #164 | 2026-08-22 | TASK-067 슬라이스 A+B(3서버 mTLS 왕복 `run-local-stack.ps1` · conduit MQTT 로봇 실배선 ADR-053 · F1 Windows ephemeral 포트 충돌 · F2 mTLS 미강제). | #170 마무리 하베스트 이관분 | session_2026-08-22_003.md |
| #163 | 2026-08-22 | B2 = conduit MQTT+protobuf 전송 실배선(워크스페이스 최초 실 MQTT·`MqttConduitAdapter`/`MqttConduitRobot`·연결방향 역전) + 앱-레벨 ack + mTLS + 오더 래퍼 전선 + adapter I/O 전용 스레드 → Phase 2 코어 닫힘. | #167 마무리 하베스트 이관분 | session_2026-08-22_002.md |
| #162 | 2026-08-22 | conduit Phase 0 심(ADR-052·capability 축·`recovery_policy_for` 조각) + Phase 1 gRPC tracer(삼각모순 해소→ADR-052 Accepted) + Phase 2 매처 게이트·dispatch 완전충실도 · 전송 B 확정(§D6) · 실 DB 검증(docker on). | #165 마무리 하베스트 이관분 | session_2026-08-22_001.md |
| #161 | 2026-08-21 | VDA5050 논의 → `conduit` 네이티브 프로토콜 설계(삼각모순 해소·gRPC L0 형제 어댑터·충실도=Capability·스키마 공개·MVP=gRPC·프로덕션 전송 유보). Phase 0~1 승인. | #164 마무리 하베스트 이관분 | session_2026-08-21_004.md |
| #160 | 2026-08-21 | 후보 A(order-sim 대조 뷰: `deadline_exceeded` 칸+`orphaned` 줄+`inFlight` 버그수정) + 후보 B(TASK-170 재시작 복구 ADR-051 + S0~S4: `reconcile_binding`→보고계약→`RecoveryPolicy`/`PersistPort` seam·복원 단위=미션·(미션+태스크)⊃VDA5050). | #163 마무리 하베스트 이관분 | session_2026-08-21_003.md |
| #159 | 2026-08-21 | TASK-066 ③(a:deadline+b:알람 ADR-050) + ④(재시작 생존 관측 tracer) 백엔드 관통 + 미푸시 21커밋 푸시 → TASK-066 종결·TASK-170 신설. | #162 마무리 하베스트 이관분 | session_2026-08-21_002.md |
| #158 | 2026-08-21 | TASK-064 공식 종결 + 상태/메모리 정리(docs·housekeeping·코드 0). | #161 마무리 하베스트 이관분 | session_2026-08-21_001.md |
| #157 | 2026-08-14 | TASK-064 ④-d Done → ④ 전부 완성(콘솔 SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지 · 실 브라우저 E2E 6/6). | #160 마무리 하베스트 이관분 | session_2026-08-14_003.md |
| #156 | 2026-08-14 | TASK-064 ④-c-②-a(신호→설치) + ④-c-③(완료 loopback) + ②-b(전송 mTLS) → ④ 백엔드 축 관통. 실사가 두 번 계획 정정(③ 전용 포트→기존 채널 · ②-b loopback 이미 경화). | #159 마무리 하베스트 이관분 | session_2026-08-14_002.md |
| #155 | 2026-08-14 | TASK-064 ④-b-②b 주차·hold(service_point 최근접 핀·Order:Mission 1:N) + ④-c-① Fleet→Solution 준비 신호(전용 포트 47421·tracer). | #158 마무리 하베스트 이관분 | session_2026-08-14_001.md |
| #154 | 2026-08-12 | TASK-064 ④-b-②a 배차 전 로봇 핀 + `Move.robot` 소비처(미션 서는 즉시 선-바인딩·배정 코드 무변경·`UnknownRobot`). | #157 마무리 하베스트 이관분 | session_2026-08-12_002.md |
| #153 | 2026-08-12 | TASK-064 ④-b-① 작업양식 펼치기 엔드투엔드(InitFleet 인계 → TemplateRegistry + `{자리}` 치환 → 미션 · `SubmitOrder` 전선 확장 D6 · 신규 13, 전 게이트 그린). | #156 마무리 하베스트 이관분 | session_2026-08-12_001.md |
| #152 | 2026-08-11 | — | — | session_2026-08-11_001.md |
| #151 | 2026-08-10 | TASK-167 잔여 · TASK-168 로봇 층 세 축 분리 + teleop 결선 · TASK-064 ④-a(`OrderIntent` 4변형 포트 계약, 이동 주문 접수). | #154 마무리 하베스트 이관분 | session_2026-08-10_002.md |
| #150 | 2026-08-10 | — | — | session_2026-08-10_001.md |
| #149 | 2026-08-09 | — | — | session_2026-08-09_004.md |
| #148 | 2026-08-09 | — | #151 마무리 하베스트 이관분 | session_2026-08-09_003.md |
| #147 | 2026-08-09 | — | — | session_2026-08-09_002.md |
| #146 | 2026-08-09 | ADR-030 Amendment 1 + 슬라이스 1 + 시안 왕복 4회 | #199 마무리 하베스트 이관분 | session_2026-08-09_001.md |
| #145 | 2026-08-08 | TASK-160 슬라이스 0 + 시안 왕복 | #199 마무리 하베스트 이관분 | session_2026-08-08_004.md |
| #144 | 2026-08-08 | — | — | session_2026-08-08_003.md |
| #143 | 2026-08-08 | — | — | session_2026-08-08_002.md |
| #142 | 2026-08-08 | — | — | session_2026-08-08_001.md |
| #141 | 2026-08-06 | 거버넌스 개정 + ADR-046·047 + TASK-159·161 + 시안 프롬프트 | #199 마무리 하베스트 이관분 | session_2026-08-06_001.md |
| #140 | 2026-08-05 | — | — | session_2026-08-05_006.md |
| #139 | 2026-08-05 | — | — | session_2026-08-05_005.md |
| #138 | 2026-08-05 | 아이콘 단일화 + ADR-045 + CI 정책 + 디자인 채널 | #146 마무리 하베스트 이관분 | session_2026-08-05_004.md |
| #137 | 2026-08-05 | — | — | session_2026-08-05_003.md |
| #136 | 2026-08-05 | — | — | session_2026-08-05_002.md |
| #135 | 2026-08-05 | — | — | session_2026-08-05_001.md |
| #134 | 2026-08-04 | — | — | session_2026-08-04_002.md |
| #133 | 2026-08-04 | 5건 처리 + CI 정산 | #145 마무리 하베스트 이관분 | session_2026-08-04_001.md |
| #132 | 2026-08-03 | — | — | session_2026-08-03_001.md |
| #131 | 2026-08-02 | — | — | session_2026-08-02_006.md |
| #130 | 2026-08-02 | TLS 관통 검증 + B31 ⓐ | #145 마무리 하베스트 이관분 | session_2026-08-02_005.md |
| #129 | 2026-08-02 | B29 슬라이스 1+2 | #145 마무리 하베스트 이관분 | session_2026-08-02_004.md |
| #128 | 2026-08-02 | B12 robots scope | #145 마무리 하베스트 이관분 | session_2026-08-02_003.md |
| #127 | 2026-08-02 | ADR-039 + F1·F2 | #145 마무리 하베스트 이관분 | session_2026-08-02_002.md |
| #126 | 2026-08-02 | — | — | session_2026-08-02_001.md |
| #125 | 2026-08-01 | — | — | session_2026-08-01_005.md |
| #124 | 2026-08-01 | — | — | session_2026-08-01_004.md |
| #123 | 2026-08-01 | — | — | session_2026-08-01_003.md |
| #122 | 2026-08-01 | — | — | session_2026-08-01_002.md |
| #121 | 2026-08-01 | — | — | session_2026-08-01_001.md |
| #120 | 2026-07-31 | — | — | session_2026-07-31_001.md |
| #119 | 2026-07-29 | — | — | session_2026-07-29_001.md |
| #118 | 2026-07-28 | — | — | session_2026-07-28_002.md |
| #117 | 2026-07-28 | — | — | session_2026-07-28_001.md |
| #116 | 2026-07-27 | — | — | session_2026-07-27_002.md |
| #115 | 2026-07-27 | — | — | session_2026-07-27_001.md |
| #114 | 2026-07-26 | A6·A11·A4-a 해소 | #127 마무리 하베스트 이관분 | session_2026-07-26_005.md |
| #113 | 2026-07-26 | A3·A8·A4-b 해소 + ADR-031 | #127 마무리 하베스트 이관분 | session_2026-07-26_004.md |
| #112 | 2026-07-26 | — | #127 마무리 하베스트 이관분 | session_2026-07-26_003.md |
| #111 | 2026-07-26 | A1 종결 — 기준정보 9/9 2단 | #127 마무리 하베스트 이관분 | session_2026-07-26_002.md |
| #110 | 2026-07-26 | A1 시안↔실화면 동기화 착수 | #113 이관분 | session_2026-07-26_001.md |
| #109 | 2026-07-25 | TASK-060 관제 상세 tracer + 공통 빈 상태 | #112 이관분 | session_2026-07-25_003.md |
| #108 | 2026-07-25 | 갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4 | #111 이관분 | session_2026-07-25_002.md |
| #107 | 2026-07-25 | TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028 | #110 이관분 | session_2026-07-25_001.md |
| #106 | 2026-07-23 | 이월 백로그 A1~A4 청산 + 프레임 정합 ADR | #109 이관분 | session_2026-07-23_001.md |
| #105 | 2026-07-21 | 소규모 이월 2건 + 4앵글 리뷰 | #108 이관분 | session_2026-07-21_002.md |
| #104 | 2026-07-21 | 지속 이월 일괄 청산 스위프 | #107 이관분 | session_2026-07-21_001.md |
| #103 | 2026-07-20 | — | — | session_2026-07-20_002.md |
| #102 | 2026-07-20 | — | — | session_2026-07-20_001.md |
| #101 | 2026-07-19 | — | — | session_2026-07-19_001.md |
| #100 | 2026-07-18 | — | — | session_2026-07-18_006.md |
| #099 | 2026-07-18 | — | — | session_2026-07-18_005.md |
| #098 | 2026-07-18 | — | — | session_2026-07-18_004.md |
| #097 | 2026-07-18 | — | — | session_2026-07-18_003.md |
| #096 | 2026-07-18 | — | — | session_2026-07-18_002.md |
| #095 | 2026-07-18 | — | — | session_2026-07-18_001.md |
| #094 | 2026-07-17 | — | — | session_2026-07-17_003.md |
| #093 | 2026-07-17 | — | — | session_2026-07-17_002.md |
| #092 | 2026-07-17 | — | — | session_2026-07-17_001.md |
| #091 | 2026-07-16 | — | — | session_2026-07-16_001.md |
| #090 | 2026-07-15 | — | — | session_2026-07-15_003.md |
| #089 | 2026-07-15 | — | — | session_2026-07-15_002.md |
| #088 | 2026-07-15 | — | — | session_2026-07-15_001.md |
| #087 | 2026-07-14 | — | — | session_2026-07-14_002.md |
| #086 | 2026-07-14 | — | — | session_2026-07-14_001.md |
| #085 | 2026-07-09 | — | — | session_2026-07-09_001.md |
| #084 | 2026-07-08 | — | — | session_2026-07-08_003.md |
| #083 | 2026-07-08 | — | — | session_2026-07-08_002.md |
| #082 | 2026-07-08 | — | — | session_2026-07-08_001.md |
| #081 | 2026-07-06 | — | — | session_2026-07-06_001.md |
| #080 | 2026-07-03 | — | — | session_2026-07-03_003.md |
| #079 | 2026-07-03 | — | — | session_2026-07-03_002.md |
| #078 | 2026-07-03 | — | — | session_2026-07-03_001.md |
| #077 | 2026-07-02 | — | — | session_2026-07-02_001.md |
| #076 | 2026-07-01 | — | — | session_2026-07-01_003.md |
| #075 | 2026-07-01 | — | — | session_2026-07-01_002.md |
| #074 | 2026-07-01 | — | — | session_2026-07-01_001.md |
| #073 | 2026-06-30 | — | — | session_2026-06-30_003.md |
| #072 | 2026-06-30 | — | — | session_2026-06-30_002.md |
| #071 | 2026-06-30 | — | — | session_2026-06-30_001.md (파일명 순 추정) |
| #070 | 2026-06-29 | — | — | session_2026-06-29_001.md (파일명 순 추정) |
| #069 | 2026-06-25 | — | — | session_2026-06-25_004.md (파일명 순 추정) |
| #068 | 2026-06-25 | — | — | session_2026-06-25_003.md (파일명 순 추정) |
| #067 | 2026-06-25 | — | — | session_2026-06-25_002.md (파일명 순 추정) |
| #066 | 2026-06-25 | — | — | session_2026-06-25_001.md (파일명 순 추정) |
| #065 | 2026-06-24 | — | — | session_2026-06-24_002.md |
| #064 | 2026-06-24 | — | — | session_2026-06-24_001.md |
| #063 | 2026-06-16 | — | — | session_2026-06-16_001.md |
| #062 | 2026-06-15 | — | — | session_2026-06-15_002.md |
| #061 | 2026-06-15 | — | — | session_2026-06-15_001.md |
| #060 | 2026-04-25 | — | — | session_2026-04-25_007.md |
| #059 | 2026-04-25 | — | — | session_2026-04-25_006.md |
| #058 | 2026-04-25 | — | — | session_2026-04-25_005.md |
| #057 | 2026-04-25 | — | — | session_2026-04-25_004.md |
| #056 | 2026-04-25 | — | — | session_2026-04-25_003.md |
| #055 | 2026-04-25 | — | — | session_2026-04-25_002.md |
| #054 | 2026-04-25 | — | — | session_2026-04-25_001.md |
| #053 | 2026-04-24 | — | — | session_2026-04-24_004.md |
| #052 | 2026-04-24 | — | — | session_2026-04-24_003.md |
| #051 | 2026-04-24 | — | — | session_2026-04-24_002.md |
| #050 | 2026-04-24 | — | — | session_2026-04-24_001.md |
| #049 | 2026-04-23 | — | — | session_2026-04-23_002.md |
| #048 | 2026-04-23 | — | — | session_2026-04-23_001.md |
| #047 | 2026-04-22 | — | — | session_2026-04-22_003.md |
| #046 | 2026-04-22 | — | — | session_2026-04-22_002.md |
| #045 | 2026-04-22 | — | — | session_2026-04-22_001.md |
| #044 | 2026-04-20 | — | — | session_2026-04-20_007.md |
| #043 | — | — | — | — |
| #042 | — | — | — | — |
| #041 | — | — | — | — |
| #040 | — | — | — | — |
| #039 | 2026-04-20 | — | — | session_2026-04-20_002.md |
| #038 | 2026-04-20 | — | — | session_2026-04-20_001.md |
| #037 | 2026-04-18 | — | — | session_2026-04-18_009.md |
| #036 | 2026-04-18 | — | — | session_2026-04-18_008.md |
| #035 | 2026-04-18 | — | — | session_2026-04-18_007.md |
| #034 | 2026-04-18 | — | — | session_2026-04-18_006.md |
| #033 | 2026-04-18 | — | — | session_2026-04-18_005.md |
| #032 | 2026-04-18 | — | — | session_2026-04-18_004.md |
| #031 | 2026-04-18 | — | — | session_2026-04-18_003.md |
| #030 | 2026-04-18 | — | — | session_2026-04-18_002.md |
| #029 | 2026-04-18 | — | — | session_2026-04-18_001.md |
| #028 | 2026-04-16 | — | — | session_2026-04-16_003.md |
| #027 | 2026-04-16 | — | — | session_2026-04-16_002.md |
| #026 | 2026-04-16 | — | — | session_2026-04-16_001.md |
| #025 | 2026-04-15 | — | — | session_2026-04-15_001.md |
| #024 | 2026-04-14 | — | — | session_2026-04-14_001.md |
| #023 | 2026-04-13 | — | — | session_2026-04-13_001.md |
| #022 | 2026-04-12 | — | — | session_2026-04-12_001.md |
| #021 | 2026-04-10 | — | — | session_2026-04-10_001.md |
| #020 | 2026-04-09 | — | — | session_2026-04-09_001.md |
| #019 | 2026-04-08 | — | — | session_2026-04-08_002.md |
| #018 | — | — | — | — |
| #017 | 2026-04-07 | — | — | session_2026-04-07_001.md |
| #016 | 2026-04-06 | — | — | session_2026-04-06_002.md |
| #015 | 2026-04-06 | — | — | session_2026-04-06_001.md |
| #014 | 2026-04-05 | — | — | session_2026-04-05_002.md |
| #013 | 2026-04-05 | — | — | session_2026-04-05_001.md |
| #012 | 2026-04-04 | — | — | session_2026-04-04_004.md |
| #011 | 2026-04-04 | — | — | session_2026-04-04_003.md |
| #010 | 2026-04-04 | — | — | session_2026-04-04_002.md |
| #009 | 2026-04-04 | — | — | session_2026-04-04_001.md |
| #008 | — | — | — | — |
| #007 | 2026-04-03 | — | — | session_2026-04-03_001.md |
| #006 | 2026-04-02 | — | — | session_2026-04-02_001.md |
| #005 | 2026-04-01 | — | — | session_2026-04-01_001.md |
| #004 | 2026-03-31 | — | — | session_2026-03-31_002.md |
| #003 | 2026-03-31 | — | — | session_2026-03-31_001.md |
| #002 | 2026-03-30 | — | — | session_2026-03-30_002.md |
| #001 | 2026-03-30 | — | — | session_2026-03-30_001.md |

---
## project_state.md 이관분 (#074 다이어트, 2026-07-01)

### 핵심 필드 "상태" 셀 — 과거 세션 서사 (원본 line 22, 원문 보존)

| 상태 | **Green** — **#073: TASK-051 Fleet Server E2E Done(Sage Review Pass) → MS-005 MVP 9/9 종결.** `servers/fleet/tests/e2e.rs` 신규(통합 테스트, 추가 의존성 0): **async(FleetRuntime+SimAdapter 실 물리) 5종**(미션 완주+ZoneEntryGranted / 충전 사이클 20%→≥90%·ChargingStarted+Completed·charger Available 복귀 / 미션+충전 동시 / zone 경합 2/2 완주 / 미션 취소→Cancelled) + **sync(FleetServer+ScriptedPort 결정 드라이버) 5종**(미션 라이프사이클 / 취소→CancelTask interrupt+Cancelled / 저SoC reserve+nav-to-dock dispatch / healthy 미충전 / zone 경합 r2 Pause). 설계 사실: sync tick은 advance 미호출+세션 mut 미노출이라 sim 물리 미구동(실 어댑터 I/O-driven) → 상태 주입 방식. Sage 리뷰(/code-review high, 4 finder): CONFIRMED 2 수정(불필요 `#[allow(dead_code)]` 제거·sync 경합 단언 강화), 나머지 REFUTED/저심각 이월. 62 tests(52 lib + 10 e2e), clippy 0, fmt clean. ──── **#072: TASK-104 Part D Done → TASK-104 종결(8/9).** FleetCore 전용 에너지 정책(scheduler 바깥 housekeeping, 저SoC 그 로봇에 핀): 커널 `ChargingStarted/ChargingCompleted`(20→22 variants) + `RobotInput.battery` + charger 레지스트리·`ChargeAssignment` 상태머신(Dispatching→EnRoute→Docking→Charging→Releasing; nav route/traffic 재사용, 합성 charge 태스크 mission 스트림 미오염, 트립 시 charger 누수 abort). 버그수정: `SimAdapter::flush_events` battery/velocity 미보고(항상 1.0)→실측. sim charge 분기(battery 상승·자기완료 안 함·플릿 CancelTask 종료). 예제 충전 사이클 20%→100% 실측. fleet_core+6/sim+1/event+2, clippy 0, 워크스페이스 0 failed. Essence Human 승인(Q1 에너지 루프/Q2 플릿-주도 종료). ──── **#071: ① SAC off 확정+클린 풀빌드 그린(28.6s)→빌드 안정화·#0 종결. ② TASK-049 Sage Review Pass→Done. ③ TASK-050 Redis Stream Done(7/9, Review Pass).** ──── **MS-005 진행: TASK-044~048 Done + 049 코어+async 런타임+(d) planner/traffic+(c) WebSocket/gRPC 슬라이스(#070)**. **TASK-049 (c) WebSocket+gRPC(#070)**: `serve` 피처(optional probe-proto/tonic/axum, 도메인 빌드 protoc 불요) — Command 채널 통합(tick 루프 단독 FleetRuntime 소유 + mpsc 명령 + broadcast fanout): `FleetGrpc`(proto FleetService: SubmitMission/CancelMission/GetFleetStatus 실구현, 6 RPC unimplemented) + axum `ws_router(/ws)` positions/events fanout + `bin/serve.rs`(gRPC 51061+WS 8081). 도메인 `MissionState::Cancelled`+`cancel_mission`(soft). 오케스트레이션 3 포트 `: Send`. serve 45 tests, clippy 0, 바이너리 기동 확인. **TASK-049 (d) planner/traffic 자동결선(#070)**: Optional `with_world`(graph+zones) + `RouteGraph::nearest_node` + FleetCore `WorldContext`(zone_of/next_hop_zone) + RobotInput.position + TickDecision.interrupts. begin_tick = **per-hop traffic 게이팅**(occupancy=pose zone, request=경로 다음 hop, Grant=ZoneEntryGranted+Resume/Wait·Deny=Pause) + **plan-at-dispatch**(pose 최근접 origin→task.target dest→route 저장·spec 부착). 43 tests(+3 per-hop), world 48, clippy 0. example 4노드 2로봇 큐잉 2/2 완주. **TASK-049 async 런타임 슬라이스(#070)**: `fleet_core.rs` `FleetCore` 추출(순수 결정 코어, I/O 무소유) → `FleetServer`(동기, 공개 API·38 tests 무변경) + `runtime.rs` `FleetRuntime`(async) = FleetCore + 퍼-로봇 `RobotActor`(tokio task, ADR-015 §2~§5). 채널 §3: watch<RobotReport>/mpsc<Command>/mpsc<SafetyEvent>. 브리지=sub-tick try_recv 폴링(블로킹 스레드 0, ADR-015 §5; KB #8 3단 진화경로). **Fast Path seam** + `interrupt_robot`(§10). 포트 `advance()` 가산 기본 no-op→런타임 sim-agnostic. `examples/serve.rs`(SimAdapter 3대 end-to-end). 40 tests, clippy 0, fmt clean. **TASK-049 코어 슬라이스(#069)**: FleetServer.tick = ADR-015 Dual-Loop 틱(Reconcile→Gather→scheduler.allocate→Dispatch→mission complete→EventLog) + RobotSession + Supervisor(circuit breaker) + **RSK-011 RobotHealthSnapshot 원자 스왑** + 3 plugin Box<dyn> 결선. 잔여: planner/traffic tick 자동결선·WebSocket/gRPC·Fast Path 실 반응. **TASK-048** `probe-traffic-basic` + TrafficContext occupancy 확장. 6 tests. **TASK-047** `probe-router-astar`(RouteGraph A* 재사용). 4 tests. **TASK-046** `probe-scheduler-greedy`. 5 tests. **TASK-045** `ports/probe-orchestration`. 5 tests. **TASK-044** ADR-015 §8 Amendment + `probe-fleet-server` 도메인. 26 tests. clippy 0, fmt clean. ──── **MS-003 종결(#068, 6/6)**. (develop CI 그린 #066 유지) |

### 한 줄 상태 — 과거 누적 서사 (#051~#073, 원본 line 45, 원문 보존)

**Build Phase — MS-010 종결 (Green).** **세션 #065 (2026-06-24, MS-010 잔여 089/103S/110 Done)**: Human "MS-010 잔여 모두 진행". (1) **TASK-103S** Safety Brake Binding — `core/probe-runtime/brake_binding.rs`(`BrakeBinding`, SafetyThread 내부 결선 Essence 승인): one-way override(`Engaged` only, `Released` 는 모션제어 위임) + `engage_demanded=estop||is_full_stop(Emergency/Critical)` + 고장 에스컬레이션(`ENGAGE_TIMEOUT`→Critical / 기타·`RELEASE_TIMEOUT`·snapshot Fault→Danger, worst-wins 피드포워드) + panic·정상종료 safe-rest engage. RobotProcessConfig `with_brake`. (2) **TASK-089** Recording/Maintenance — DeviceInfo `maintenance()`(MaintenanceCounters) 확장 + **`ports/probe-recording` 신설**(RecordingSink/MaintenanceStore async-trait + RecordPoint/MaintenanceRecord + Memory stubs) + RecordingTask/MaintenanceTask(tokio, bounded 채널·배치·best-effort 드롭·종료 final-drain) + RobotProcess attach/shutdown-last + **실 드라이버 2종**: `plugins/adapters/recording/probe-recording-influxdb`(순수 line-protocol 인코더 + reqwest `default-features=false` 평문 HTTP `/api/v2/write`, **mock TcpListener 서버 테스트**), `plugins/adapters/maintenance/probe-maintenance-sqlite`(rusqlite bundled, spawn_blocking + ON CONFLICT upsert). **환경**: VS2026 Community C++ 툴체인 보유 확인(cl.exe via vswhere) → rusqlite bundled 빌드 OK. (3) **TASK-110** 통합테스트 — `core/probe-tests/ms010_device_attachment.rs`: VirtualBattery+VirtualLift+Brake+Recording(MemorySink)+Maintenance(**실 SqliteStore in-memory**) 1 RobotProcess end-to-end(LiftUp→Holding·brake safe-rest engage·recording 캡처·sqlite 영속). (4) 드리프트 정리: `motion.rs:1062` unnecessary_trailing_comma(#064 노트 후보) + `sim_robot.rs` import 순서 — 2건 fmt/clippy 해소. workspace 1533 → **1586 (+53)**, clippy 0, fmt clean. **MS-010 종결**. (5) **셀프 코드리뷰(`/code-review high`) + 발견 10건 전량 수정**: #1 InfluxSink reqwest 타임아웃(종료 hang 방지) / #2·#6·#9·#10 → recording·maintenance 중복 루프를 제네릭 **`core/probe-runtime/batch_task.rs`**(own stop-signal로 producer join 후 tail 캡처 + Notify 즉시깨우기 + config sanitize + greedy drain)로 추출(핸들 `record`→`submit`) / #3 InfluxSink per-point 인코딩(불량 1개가 배치 전체 드롭하던 것 skip) / #4 brake escalation을 engage 결정에 피드포워드(Critical 래치 실구현) / #5 포트 문서 정정(샘플러 follow-up 명시) / #7 line-protocol 개행 거부 / #8 write URL percent-encoding. **repo URL `lim8603/probe`→`lim8603/dot-probe`**(GitHub 리포명 변경). 1586 → **1600 tests**, clippy 0. ──── **세션 #064 (2026-06-24, MS-010 Phase 2+3)**: TASK-085 후속으로 **Phase 3(086/087/088) 통합 수직 슬라이스** 완료 — 가상 디바이스(카테고리별: `attachments/probe-attachment-lift-virtual` VirtualLift 시간적분 + `bms/probe-device-bms-virtual` VirtualBattery SoC 드레인, ADR-017 "디바이스 계층만 스왑") + `core/probe-runtime/config.rs`(ModelConfig serde 스키마, plugin 무의존) + `servers/robot`(toml→Algo/Device/Attachment Factory→RobotProcess 기동→LiftUp 데모 Active→Holding→shutdown). 계층 규칙: core ⊄ plugins → 구체 레지스트리는 servers/robot, feature-gate(default=[reflector,virtual]). bundle 추출·mppi 조립은 후속/MS-009. workspace 1512 → **1533 (+21)**. ──── (같은 세션 선행) TASK-085 (ControlRuntime\<T\> 일반화) Done — Human Essence 승인(범위=골격+AttachmentProfile, 실행=tokio task). `control_runtime.rs`(`ControlRuntime<P>` + `RuntimeMode{Idle/Active/Holding/Error/EStop}` fail-safe 상태머신 골격) + `attachment_runtime.rs`(`AttachmentProfile`/`DirectActuator` seam/`LiftActuator` 레퍼런스/`AttachmentRuntime` + tokio task spawn) + RobotProcess `attach_attachment_runtime`(다중 어태치먼트, safe-rest shutdown). ControlProfile 최소 유지(ADR-014) — mobile 통합·ManipulatorProfile 은 MS-009 로 연기(회귀 0). workspace 1496 → **1512 tests (+16)**, clippy 0, fmt clean. ──── **세션 #062 (2026-06-15)**: 보류 MS/TASK 문서를 ADR-016/017 룰북에 대조(5문서 병렬 감사) → MS-003/005/010/011 + task/milestone registry 정합화 수정 (R4 단일크레이트·R3 plugins 종류·`core/`→`ports/`·fleet-interface rename·Solution=`SimulatorControlPort` driver 본문·unblock 노트). **Review(Sage) 실측 6/6 → Human Review Pass → TASK-128 Done.** 코드 0(docs-only). ──── **세션 #061 (2026-06-15)**: TASK-128 핵심 완료 — **ADR-016 (Probe Variant Hexagonal Architecture) Accepted** (룰북 R0~R4 + 목표 트리 + D1~D6, robot hexagon 얇은 슬라이스로 컴파일 검증) → 6 Port 전부 `ports/` 이주 + `plugins/` 3종(strategies/adapters/devices) 정리 + **ADR-001/004/006/013 hard reset** (amendment trail 청산) + `probe-adapter`→`probe-fleet-interface` / `RobotAdapter`→`FleetInterfacePort` rename (DD-002 Resolved). 신규 PC Rust(winget)+protoc 설치, **전체 워크스페이스 1432 tests 0 failed**. 커밋 6개(4e2397c·347e1e4·f627edb·ccc4989·70e177d·5cc6265). 보류 milestone(MS-005/010 Phase2~3/011/MS-003) 전부 UNBLOCK — 재설계 불필요. TASK-128 Review/Done 전환 가능. ──── (이전 맥락) 세션 #060 (2026-04-25) 에서 두 본질 발견으로 긴급 스프린트 TASK-127A~D 전면 취소 + **TASK-128 Architecture Refactoring 신설 (long-running)**. 발견 1: Adapter/Interface/Port 단어의 사전적 정의가 AI/Human 사이 불일치 + Hexagonal 정통 driving/driven 이분법이 Probe 의 양방향 메시지 도메인에 부적합 + Strategy/Adapter Pattern 이 분류축에 혼합. 발견 2: probe_concept_design.md §6 재확인 결과 Probe = 5 hexagon (fleet/robot/simulator/agent/host) 비대칭 시스템 (도메인 3 + 외부시뮬 1 + 운영 1). TASK-128 룰북 (Probe Variant Hexagonal Architecture ADR) 확정 전까지 다른 TASK 진행 보류. 기존 작업 (1432 tests, clippy 0, MS-004 Phase 5 종결 + Infra/Quality 종결, MS-010 Phase 1 TASK-082/107/108 Done, 12 Port DeviceInfo 통일) 은 모두 보존. **세션 #055 (2026-04-25, TASK-107 Done)**: ProtectiveStopPort + PowerStatePort 행동 요약 포트 2종 구현. `protective_stop/` + `power_state/` 각 4-파일 slot 모듈 8 신규. Telemetry frame 미적용 (bool/scalar 질의). `SafetyZone` 4 variants (`HardwareProtective`/`SoftwareProtective`/`Warning`/`Custom` — Human 리뷰에서 Warning 추가 + `Ord` derive 긴급도 순 확정 + probe-device 배치 확정). workspace 1310 → **1355 tests (+45)**, clippy 0, fmt clean. 호출처 touch 0. **세션 #054 (2026-04-25, HC-2026-04-24-001 Resolved)**: ADR-012 Layer 1 행동 포트 `SafetyZonePort` → **`ProtectiveStopPort`** 리네임 (IEC 61800-5-2 / ISO 13849 Protective Stop 매핑). ADR-012 Amendment 2026-04-25 + 12 파일 문서/doc-comment 치환 완료 (ADR-006 매핑 표, ADR-013 슬롯 예시, task_registry TASK-107, MS-010 milestone, TASK-081A/B, knowledge_base 인사이트 #2/#3, project_state, my_state, `core/probe-device/src/{device_info,iomap/{mod,types,port}}.rs`). 메서드 시그니처 + `SafetyZone` enum 무변경. 실제 Rust `trait` 선언은 TASK-107 Planned 라 아직 없음 — 저비용 리네임. **세션 #053 (2026-04-24, TASK-081B Done — 단일 세션 A→B→C)**: MS-010 Phase 1 **VisionPort + IoMapPort 신규 정의 + `Point3D`/`CameraIntrinsics` `crate::types` 승격 (YAGNI 해제)** 완료. `vision/` + `iomap/` 각 4-파일 slot 모듈 8 신규. `VisionFrame` enum (Rgb/RgbDepth/Stereo) + `PixelFormat` 5 variants + VisionCapability 5 flags + StubVision. `IoMap` HashMap + `IoSignalValue` 5 variants + IoMapCapability 5 flags + StubIoMap. `ValidationError` 에 3 variants 신규 (`VisionBufferLengthMismatch` / `StereoBaselineInvalid` / `IoMapEmptySignalKey`). **7 Port 전부 `: DeviceInfo` 통일** (BMS/Contactor/Brake/Scanner/IMU + Vision/IoMap). workspace 1256 → **1310 tests (+54)**, clippy 0 warnings (초기 31건 doc_markdown/redundant_closure 해소 후), fmt clean. 호출처 touch 0. Human 2026-04-24 요청으로 **SafetyZonePort 리네임 논의** HC-2026-04-24-001 Open 등록 (TASK-107 착수 전 별도 세션 권장). **세션 #052 (TASK-081C Done)**: scanner + imu slot 모듈 분리. 기존 `sensor.rs` single-file (1252 lines) 을 `scanner/` + `imu/` 각 4-파일 slot 모듈로 분리, `types.rs` 는 3종 공통 (SensorStatus/SensorHealth/MountingPosition) 만 유지 (754→210 lines). scanner/imu domain 타입 각 slot/types.rs 이동. top-level `lib.rs` re-export 유지로 호출처 4곳 touch 0, `probe-robot/src/lib.rs:51` 단 1줄만 경로 갱신. workspace 1255 → **1256 tests (+1 `stub_imu_health_override` 대칭 추가)**, clippy 0 warnings (초기 4건 doc_markdown 해소 후), fmt clean. **세션 #051 (TASK-081A Done)**: MS-010 Phase 1 **DeviceInfo supertrait 흡수** (BMS/Contactor/Brake 3 Port) 완료. Human 브리핑 승인 → TASK-081 (umbrella) 을 Phase-series 로 분할 (**TASK-081A** supertrait 흡수 본 세션 / TASK-081B VisionPort·IoMapPort / TASK-081D 크레이트 해체). Essence Q1~Q7 Human 승인 — Q3 `DeviceInfo` 최소 3 메서드 (`device_id() -> &str` / `update_rate_hz() -> f64` / `health() -> SensorHealth`), Q4 ADR-012 Layer 1 과 직교, Q5 Connectable 는 TASK-082 위임. 산출물: `core/probe-device/src/device_info.rs` 신규 (trait + 8 단위 테스트) + `lib.rs` export + 3 Port (`bms`/`contactor`/`brake`/port.rs) supertrait 전환 + 4 Stub impl DeviceInfo 분리 + MinimalPort test fixture 갱신. edition 2024 trait upcasting 으로 `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 cast. 호출처 (safety_thread/runtime/probe-tests) **touch 없음** (snapshot 경유 구조 덕분). workspace **1247 → 1255 tests (+8)**, clippy 0 warnings 유지, fmt clean.

### 현재 작업 스트림 — MS-004 TASK-123A~H clippy drift 시리즈 등 (원본 line 50~64, 원문 보존)

- **TASK-123H Done (2026-04-22 #045)**: Clippy Drift Cleanup 시리즈 **Phase H — 최종 종결**. (H1) Human 요청 기반 over-allow 전수 감사 — 101건 fn-level `#[allow(clippy::...)]` 를 3 subagent 병렬 감사 (cast_* / float_cmp / 기타) → 14건 실제 조치: (i) `core/probe-device/types.rs` `pixel_to_point` 의 **불필요한 `#[allow(cast_precision_loss)]` 제거** (실제 `as` cast 없음, `f64::from(u32)` 만 사용 — stale allow), (ii) `cast_precision_loss` SAFETY 주석 9건 보강 (`lwma.rs` 3 + `odometry.rs:72` + `runtime.rs:396` + `sim_robot.rs` 3 + `astar.rs:390`), (iii) `cast_possible_truncation` + `cast_possible_wrap` SAFETY 1건 (`astar.rs:428 simplify_collinear` dir_of 8-neighbor delta ∈ {-1,0,+1}), (iv) stub `unnecessary_literal_bound` RATIONALE 3건 (`StubLocalization/Navigation/Perception::name` — trait `&str` vs `&'static str` contract), (v) float_cmp 7건 "missing RATIONALE" agent false positive 재검증 확인 (모두 이미 `// RATIONALE:` 주석 존재). commit `55fa969` (9 files +38/-1). (H2) CI `-D warnings` gate 실상 확인 — `.github/workflows/ci.yml:52` 이미 존재했으나 537 warnings 상태에서 실질 효과 없었고 **Phase G 완료로 실제 regression-gate 로 작동 시작**. `proto/probe-proto` (tonic-build auto-generated — 117 pedantic warnings 발생) 을 workspace lints 예외로 명시화 (Cargo.toml NOTE + Appendix C.9). **Appendix C.8 Verified pin at commit `55fa969`**. 최종 검증 4항: clippy 0 + 1162 tests + fmt clean + release build clean. **시리즈 종결** — 누적 537 → 0 warnings, 100건 `#[allow]` 전부 rationale, module-level `#![allow]` 0건, approx 크레이트 미도입 (시리즈 74건 float_cmp 전부 sentinel)
- **TASK-123G Done (2026-04-22 #045)**: Clippy Drift Cleanup 시리즈 Phase G — probe-tests + probe-adapter-vda5050 + probe-adapter + probe-adapter-sim + probe-event + probe-filter 수동 트리아지 → 0 warnings. **10 files +77/-0**. 실측 30 warnings (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1). float_cmp 27건 fn-level `#[allow]` + RATIONALE — **3 패턴**: (i) literal pass-through 19건 (TaskSpec param / AgvPosition / JSON serde 가 적재한 literal 이 필드 strict 비교), (ii) paused-state snapshot 4건 (Pause 인터럽트 contract — byte-for-byte freeze), (iii) determinism 3건 (같은 seed=42 두 실행의 (x,y,battery) triple byte-identical). too_many_lines 2건 (`all_variants_serde_roundtrip` 112/100 + `type_name_matches_serde_tag_for_all_variants` 119/100 — exhaustive variant enum) fn-level `#[allow]` + RATIONALE. cast_precision_loss 1건 (`lwma.rs:368` `(i+1) as f64`, `i ≤ window_size=5`) fn-level `#[allow]` + SAFETY. **approx 크레이트 5차 연기 — 최종**: 시리즈 누적 74건 중 후보 0건. knowledge_base 인사이트 #5 에 "Phase G 3-sub-patterns" 추가. workspace 잔여 30 → 0 (**시리즈 누적 537 → 0**). 1162 tests 유지
- **TASK-123F Done (2026-04-20 #044)**: Clippy Drift Cleanup 시리즈 Phase F — probe-navigation-hierarchical-mppi + probe-runtime 수동 트리아지 → 0 warnings. **9 files +162/-19**. 실측 79 warnings (navigation 34 + runtime 45). cast_* 21건 fn-level `#[allow]` + SAFETY (A* 좌표 wrap, cost normalization bounded, epoch.elapsed u128→u64), similar_names 3건 (A* search + 통합 테스트 planner/smoother), float_cmp 4건 sentinel `#[allow]` (same-cell 0.0, determinism bit-exact seed), **manual_let_else 4건 실제 fix** (node_link.rs 3 + mppi.rs 1), **needless_pass_by_value 20건 fn-level `#[allow]`** (thread body 소유 자원), **# Panics/# Errors 섹션 15건 추가**, **used_underscore_binding 2건 rename** (async_bridge test). **approx 4차 연기** — float_cmp 4건 전부 bit-exact sentinel. workspace 잔여 114 → 30. 1162 tests 유지. knowledge_base 인사이트 #5 4번째 분기
- **TASK-123E Done (2026-04-20 #043)**: Clippy Drift Cleanup 시리즈 Phase E — probe-localization-reflector + probe-perception-traversal-grid 수동 트리아지 → 0 warnings. **5 files**. 실측 43 warnings (localization 18 + perception 25). cast_* 30건 fn-level `#[allow]` + SAFETY (grid 좌표 wrap, f64→u8/i64/usize 변환), similar_names 6건 (Procrustes centroid / AABB / weighted sum / 삼각 거리), **manual_let_else 2건 실제 fix** (let-else 변환), **missing_fields_in_debug** impl-level `#[allow]` (TraversalGrid cells Vec 의도적 생략). **approx 3차 연기** — float_cmp 0건. workspace 잔여 157 → 114. 1162 tests 유지. knowledge_base 인사이트 #5 에 "float_cmp 없음" 3번째 분기 추가
- **TASK-123D Done (2026-04-20 #041)**: Clippy Drift Cleanup 시리즈 Phase D — probe-robot 수동 트리아지 → 0 warnings. **10 files +118/-14**. float_cmp 37건 (15개 test 함수 — envelope/motion/motor/odometry/path_follower/runtime/safety/types) 전부 bit-exact sentinel 로 판명 → 함수/블록 단위 `#[allow]` + RATIONALE. cast_* 11건 (runtime battery drain, types world↔grid 2방향, odometry test literal) SAFETY + `#[allow]`. similar_names 2건 (quadsteer FK) 는 `fn forward` level `#[allow]`. many_single_char_names 1건 (bicycle-model IK 닫힌형 해), too_many_lines 1건 (shape_with_envelope), unused_self 1건 (max_steer_angle) `#[allow]`+RATIONALE. missing_errors_doc 1건 `# Errors` 섹션 추가, items_after_statements 1건 실제 fix. **approx 크레이트 2차 연기** (인사이트 #5 견고성 확인). 1162 tests 유지
- **TASK-123C Done (2026-04-20 #040)**: Clippy Drift Cleanup 시리즈 Phase C — probe-device (7) + probe-math (6) 수동 트리아지 → 0 warnings. 4 files +63/-5. 5x `missing_errors_doc` 는 `# Errors` 섹션 추가로 해결 (doc quality 향상), 5x `float_cmp` 는 모두 bit-exact sentinel 로 판명 → `#[allow]` + RATIONALE, 쿼터니언/Euler 네이밍 관례 3건 `#[allow]`. **approx 크레이트 도입 연기 결정** (Phase D~G 중 첫 non-sentinel 비교 지점으로). 1162 tests 유지. knowledge_base 인사이트 #5 승격
- **TASK-123B Done (2026-04-20 #039)**: Clippy Drift Cleanup 시리즈 Phase B — Workspace Auto-fix Pass. `cargo clippy --fix --workspace --allow-dirty --all-targets` + `cargo fmt --all`. 39 files changed (+374/-384), warning 537→247 (-290). 회귀 0 (1162 tests 유지). 성공기준 (≥200 감소) 초과 달성. Phase C~G 크레이트별 잔여 집계표 `tasks/TASK-123B.md` 에 기록. Commits: `c3b3a42` (refactor) + docs sync
- **TASK-123A Done (2026-04-20 #038)**: Clippy Drift Cleanup 시리즈 Phase A — Policy & Convention. `coding_convention.md` Appendix C 확정. TASK-123A~H 시리즈 등록
- **TASK-103 Done (2026-04-18 #037)**: Safety Degrade + Health Demand 체계 **10/10 완료 + Human Review 승인**. 전체 설계 + 실제 산출물 + Review Findings (RV-103-01~09) 는 `tasks/TASK-103.md` 에 보존. 부수 산출: ADR-005 Amendment #2 (MotionEnvelope 직교 축), TASK-101 Amendment (DCL/CCL + CURRENT_LIMIT_REPORTING), **RSK-009/010/011 (risk_register 승격)**, TASK-103R (RV-103-06 분리)
- **TASK-102 완료 (2026-04-18 #031)**: ContactorPort trait + types + StubContactorBank, `core/probe-device/src/contactor/` 모듈, 83 tests. Welded semantic 분리
- **TASK-101 Done + Amendment (2026-04-18 #030 원 + #032 amendment)**: BmsPort trait + 데이터 타입 + StubBms, `core/probe-device/src/bms/` 모듈, 58 tests. Amendment (세션 #032): DCL/CCL Option<f32> + `CURRENT_LIMIT_REPORTING` capability (12개째) + 8 tests → 66
- **ADR-013 Amendment 2026-04-18**: device 카테고리 Port 슬롯은 신규 크레이트 신설 X, `probe-device::{slot}` 모듈로 시작 (BMS + Contactor 두 사례 적용) — MS-010 일괄 해체 시점에 분리
- **ADR-005 Amendment #2 (2026-04-18 post-TASK-103)**: MotionEnvelope 직교 축 추가 — SafetySpeedLimit 과 독립 조합. VelocityShaper 단계에서 `safety_limit.apply → shape_with_envelope` 순으로 합성. 별도 ADR 승격 조건 명시
- **MS-004 Phase 5** 완료 (TASK-103) → **MS-004 Infra/Quality (TASK-123A~H)** 착수
- MS-003과 MS-004는 **병렬 진행 가능**

### 다음 시작점 — 과거 세션 블록 (#072/#071/#068/#066/#065, 원본 line 104~136, 원문 보존)

──── (이전 #072 결과 아래 보존) ✅ **완료(#072): TASK-104 Part D** — FleetCore 전용 에너지 정책(scheduler 바깥 housekeeping, 저SoC 그 로봇에 핀). 커널 `ChargingStarted/ChargingCompleted`(20→22 variants) + `RobotInput.battery` + charger 레지스트리·`ChargeAssignment` 상태머신(Dispatching→EnRoute→Docking→Charging→Releasing): 저SoC 감지→reserve→nav-to-dock(route/traffic 재사용)→Charge→SoC 목표 관측→release+CancelTask→복귀. 합성 charge 태스크는 mission 스트림 미오염, 트립 시 charger 누수 abort. 버그수정: `SimAdapter::flush_events` battery/velocity 미보고(항상 1.0)→실측 보고. sim charge 분기(battery 상승·자기완료 안 함). 예제 충전 사이클 20%→100% 실측. fleet_core+6/sim+1/event+2, clippy 0, 워크스페이스 0 failed. **이월(Part D 후속)**: 실드라이버(FINETECH TCP/In2Power wireless), Releasing-stage 타임아웃, SoC 목표 오버슈트(취소 지연), opportunity charging, 다중 charger 최적 배정/큐잉, 무선 패드 정렬.

──── (이전 #071 결과 아래 보존) **#071 종결: SAC off 확정+빌드 안정화 → TASK-049 Done → TASK-050 Done → TASK-104 Part A/B/C Done(RSK-010·012 Closed).** 우선행동 결과:

0. ✅ **완료(#071): Smart App Control off 확정 + 검증** — `SmartAppControlState=Off` 확인, `cargo clean` + 풀 워크스페이스 빌드(`--all-targets`, PROTOC 명시) 28.6s 그린(proc-macro DLL/protoc/rusqlite 전부 fresh 컴파일, E0463/os 4551 미발생). `cargo clean -p <proc-macro>` 회피 절차 불필요 확정. `--workspace`는 `$env:PROTOC`만 필요. SAC-off 지시 메모리 삭제, [[env-no-rust-toolchain]] RESOLVED 갱신.
1. ✅ **완료(#071): TASK-049 Done** — Sage Review Pass(default 44/serve 46 passed 0 failed, clippy 0 serve --all-targets, 수락기준 RSK-011 atomic-swap·Dual-Loop·3 plugin·WS/gRPC·EventLog 충족) → Master 승인 Done. 4 RPC(InitFleet/RunBundle/ListRunBundles/FetchWorkInstructionPack)는 타 마일스톤 unimplemented 유지. **리뷰 노트 3건 이월**(task_robot 누수·interrupt send 타임아웃·rate hot-loop, 저심각 → TASK-134/135 후속).
2. ✅ **완료(#071): TASK-050 Redis Stream Done** — ADR-003 layer 2 MVP=Producer+Live Rewind seam. 포트 `probe-event-stream`(EventStream publish/read_range + MemoryStream) + 어댑터 `probe-event-stream-redis`(XADD `{ms}-*`/XRANGE, 캐시드 conn) + serve.rs 디커플링 publisher(bounded mpsc→XADD 베스트에포트) + bin REDIS_URL 게이트 + deploy redis. WSL 라이브 라운드트립 실측. `/code-review high` 4수정(conn 캐싱·fail-loud·serde warn·단조성 doc). 이월: 단조성 run-scoped key·publisher final-drain·TimescaleDB consumer/File SSOT/WS-from-Redis/KPI.
3. ▶ **TASK-104 진행 중 (Part A/B/C Done, RSK-010·012 Closed).** A: `ports/probe-charger`(`aa2836f`). B: RSK-010 `is_expected_charging_interlock` 플래그(`00f1b53`) — grade Emergency 유지(모션 0)+표현 플래그(안전 회귀 회피, UI 소비 MS-007). C: RSK-012 `MotionEnvelope.max_regen_accel`+ADR-005 Amendment #4(`9313e94`) — regen cap=정상 제동만, 비상정지=기계식 브레이크. **다음 Part D:** FleetCore charger 레지스트리 + 저SoC 감지→reserve→충전 미션 디스패치(경로→dock→start_charge→SoC 목표→stop_charge→release→복귀) + sim 충전 거동(충전 중 SoC 상승). **그 후 TASK-051 E2E**(충전 사이클 + fleet 플로우). MS-005 MVP 완성까지 Part D + 051.
2. (또는) **TASK-050 Redis Stream** / **TASK-104 Charger** / **TASK-051 E2E**.
2. (또는) **TASK-050 Redis Stream**(ADR-003 이벤트 팬아웃)으로 진행 — EventLog→Redis. 104 Charger(RSK-010) → 051 E2E.
3. (참고) `FleetCore`(`fleet_core.rs`)가 sync(`FleetServer`)/async(`FleetRuntime`) 공유 결정 코어 + Optional `WorldContext`(graph+zones). (d) per-hop: pose→노드 스냅(`RouteGraph::nearest_node`), occupancy=pose zone, request=경로 다음 hop zone, Grant/Wait/Deny→Resume/Pause interrupt. dispatch 시점 plan-at-dispatch(route 저장·spec param 부착). **(d) 한계(후속)**: 이동중 재계획 없음, 1존1로봇(우선순위/예약 미구현), head-on 데드락 미해소.
3. (도메인 후속) TrafficIncident/ResourceLease/EnergySchedule 는 소비자 Task(048/104)에서 정의. 도메인 이벤트는 커널 `probe-event::ProbeEvent` 에 이미 존재(재정의 금지). Optional plugin(Energy→104/LoadBalancer)도 소비자와 함께.

> **#068: MS-003 Solution Server MVP 종결 (TASK-014~019, 6/6).** 다음 우선 행동:

1. **다음 milestone 선택** (Human) — 후보:
   - **MS-005 Fleet Server MVP** — 관제 서버(Dual-Loop, Robot Session Actor, FleetInterfacePort). MS-003/MS-002 의존 충족. Maintenance 생산자 결선·Redis 도입 동반.
   - **MS-006 Simulation & Replay** — servers/simulation + Event Log 3계층 + Replay. **TASK-129 SimulatorControlPort**(ADR-017 평면②, Solution↔Simulator 관리)가 여기서 Solution의 driver 역할 완성.
   - **MS-007 Solution Client** — React+WASM 6뷰+편집기(World Pack 편집기가 TASK-018 IR 생성 입력 제공). MS-003+MS-005 의존.
   - **MS-009 Advanced Kinematics** — QuadSteer/Legged/PostureControl(#064/#085에서 연기된 mobile ControlRuntime 통합 포함).
2. (MS-003 후속/위임) TASK-129 SimulatorControlPort는 MS-006에서. OTA 에이전트 rollout(S-SOL-05 4~6)은 MS-008 servers/agent(TASK-064/065)가 TASK-017 deploy 게이트 소비. lifecycle.rs/ota.rs의 world_packs 직접 시드를 새 엔드포인트로 교체(선택).
3. **데이터티어/서버 실행**: `cd deploy && docker compose up -d`(PG·Influx healthy). `OTA_PUBLIC_KEY=<64hex> DATABASE_URL=... cargo run -p probe-solution-server --bin serve`. 통합테스트: `TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution cargo test -p probe-solution-server`(미설정 시 skip → CI 무해). Ed25519 키페어 필요 시 `uv run --with cryptography python`(bare python은 Store 스텁).
4. (MS-010 후속 — Recording 생산자 결선) InfluxDB+Grafana 가동 중 → control tick→pose/속도 RecordPoint 샘플러 결선 가능. Maintenance 생산자는 MS-005 Fleet와 묶음 유지.

> **#066: develop CI 그린화 완료** — run 28154476074 5/5 통과. WSL Ubuntu 24.04 상시 검증 환경 보유(푸시 전 Linux clippy/wasm/client 사전검증). 미결: CI ANNOTATION Node20→24 deprecation 경고(비차단).

**#065: MS-010 종결 (잔여 TASK-089/103S/110 Done).** 다음 우선 행동:

1. **신규 milestone 선택** — MS-003 (Solution Server MVP, PG/REST/SimulatorControlPort, PostgreSQL 필요 시 Docker 데이터티어 스캐폴딩) / MS-005 (Fleet Server MVP) / MS-006 (Simulation & Replay) / MS-009 (Advanced Kinematics·bundle — #064/#085 에서 연기된 mobile ControlRuntime 완전통합 포함).
2. (MS-010 후속 — #065 결정: 소비자 생기는 milestone에서 결선, MS-010 §"생산자 와이어링" 표 참조) **Recording 생산자**(control tick→pose/속도 RecordPoint)는 Docker InfluxDB+Grafana 세울 때(**MS-003 인프라**) / **Maintenance 생산자**(device `maintenance()` 폴링→record; 가상 디바이스 카운터 override 선행)는 **MS-005 Fleet**와 묶음. 기타: 실 브레이크 드라이버(`plugins/devices/brake/*`), InfluxDB HTTPS(reqwest TLS feature, 원격 시).
3. (환경) `--workspace` 빌드/테스트 시 `$env:PROTOC` 지정 필요. **rusqlite bundled / 기타 C 의존 크레이트는 VS2026 Community C++ 툴체인(cl.exe via vswhere)으로 빌드됨** — PATH 등록 불필요.

> 룰북(R0~R4) + 목표 트리 + D1~D6 은 **ADR-016 (Accepted)** 에 확정. #060 의 개별 결정 후보 목록(분류축/디렉토리/명명/4단 동치 등)은 PROP-001→ADR-016 으로 해소됨.

### AI 핸드오프 메모 — 과거 세션 (#033~#067, 원본 line 143~184, 원문 보존)

- **세션 #067 (2026-06-25, MS-003 착수 — Phase 0 + TASK-014 Done)**: 브리핑 → Human **MS-003 선택**. Docker 미설치 확인 → Human이 **Docker Desktop 설치 + 재시작**(Docker 29.5.3 + Compose v5.1.4, WSL 통합 동작). 범위 결정(AskUserQuestion): **이번 세션 = Phase 0 + Phase 1**, **Redis 보류**(MS-005 영역). **Phase 0 — 데이터티어**: `deploy/docker-compose.yml`(`timescale/timescaledb:2.17.2-pg16` + `influxdb:2.7` + `grafana:11.3.1`) + `.env.example`(+`.gitignore` `.env`) + Grafana datasource provisioning + `deploy/README.md`. `docker compose up -d` → **PG·Influx healthy**, Grafana up. **Phase 1 — TASK-014**: 신규 크레이트 `servers/solution`(`probe-solution-server`) — `migrations/0001~0014`(data_model.md §2 14테이블 1:1, FK/UNIQUE/partial-index 포함) + `lib.rs`(`MIGRATOR`=`sqlx::migrate!` + `connect_and_migrate`) + `bin/migrate.rs`(DATABASE_URL→적용). 워크스페이스 `sqlx 0.8`(default-features=false, runtime-tokio + **tls-rustls** + postgres/uuid/chrono/json/migrate) 의존 등록 + 멤버 추가. 실 PG 적용 → **15 relations**(14테이블+`_sqlx_migrations`), 원장 14건 success. 단위 3 tests, clippy 0, fmt clean. **커밋 `101507b`**(develop). **인사이트: sqlx tls-rustls → ring C 빌드는 VS2026 vswhere 툴체인으로 통과(rusqlite와 동일 경로).** **TASK-015 (REST CRUD)**: 결정=**sqlx 런타임 `query_as`**(빌드타임 DB 의존 회피, CI 마찰 0; #066 CI 정리 직후라 선택) + 대상 기준정보 **6종**(robot_models/robot_instances/equipments/payloads/payload_instances/layouts). `app.rs`/`error.rs`(ApiError 404/409(23505)/422(23503,23514)/500)/`entities/<6>` CRUD/`serve` 바이너리. `tests/crud.rs` 통합 4(실 DB 게이트 `TEST_DATABASE_URL`, 미설정 skip→CI 무해). JSONB=`serde_json::Value`, layouts version 서버측 증가. 라이브 HTTP 스모크(curl) 검증·정리. clippy 0(doc_markdown 백틱 다수 처리), fmt clean. 단위 3+통합 4. dev-dep tower/http-body-util(oneshot). **TASK-016 (라이프사이클)**: `solutions` CRUD+상태머신(`state` Created→Running(Simulation|Live)→Stopped+Error; start/stop/environment-profile 전이) + 가드(BR-SOL-01 Running삭제금지 409 / BR-SOL-02 프로파일전환 Running금지 409 / LIVE기동=최신게이트통과 요구 422). `promotion_gates`(/solutions/{id}/promotion-gates, 통과=4체크∨force, BR-SOL-03 force사유 422, `latest_gate_passes`). 솔루션 삭제는 트랜잭션으로 게이트 동반제거. `struct_excessive_bools`는 DB컬럼 1:1이라 RATIONALE allow. `tests/lifecycle.rs` 통합 3(시드 teardown 포함). 커밋 `101507b`(P0+014)+`31e237e`(015), 016은 후속 커밋. **다음: TASK-017 OTA(Ed25519).**
- **세션 #066 (2026-06-25, develop CI 그린화)**: Human이 #065 푸시 후 CI 실패 페이지 확인 요청. private 리포라 **gh CLI 2.95.0 설치(winget)+Human 인증** 후 조회 → 5잡 중 3 실패(Win/macOS Rust만 통과). **근본 원인: #065 로컬 검증이 Windows Rust만 커버 → Linux clippy(cfg 분기)/WASM/client 미검증.** **WSL Ubuntu-24.04 설치 + 전체 툴체인 구축**(rustc/clippy 1.96.0=러너동일, wasm-pack, protoc, libudev-dev, Node 22; `CARGO_TARGET_DIR=/root/probe-target`)로 러너 동형 환경 마련. **픽스 6건**: ① probe-world/probe-event `crate-type=["cdylib","rlib"]` 복원(wasm-pack 요구) ② ci.yml rust잡 Linux한정 libudev-dev/pkg-config step(gilrs→libudev-sys) ③ theme.ts `@mui/x-data-grid/themeAugmentation` import(MuiDataGrid) ④ main.tsx 죽은 `./index.css` import 제거(③ 고친 뒤 vite가 드러냄; CssBaseline가 리셋) ⑤ probe-system io_backend.rs PSI `parse_some_avg10` `never_loop`→`else{continue}`(Linux전용 cfg, Win/macOS clippy 미관측) ⑥ probe-runtime thread.rs `tick_timer_wait_compensates` 상한 70→200ms de-flake(macOS 러너 오버슬립; 제 변경 무관 기존 flaky). WSL 검증: clippy 0, fmt clean, `cargo test --workspace` **1606/0 failed**, wasm-pack×2, client build OK. 커밋 `ab939ff`(6 files)+`7796215`(de-flake) → **CI run 28154476074 5/5 그린**. **인사이트: 단일 OS 로컬검증은 CI의 Linux/WASM/client 면을 못 잡음 → 향후 푸시 전 WSL Ubuntu 1회 사전검증.** **다음: 신규 milestone(MS-003/005/006/009).**
- **세션 #065 (2026-06-24, MS-010 종결 — TASK-089/103S/110 Done)**: Human "MS-010 잔여 모두 진행" + DB/Docker 질문 → **지금 PG·Docker 불필요**(SQLite 내장, InfluxDB 로컬 평문 HTTP, PG 는 MS-003) 안내, Docker 는 MS-003 진입 시 권장(tech_stack 이미 명시). Essence 2지선다 승인: 089 InfluxDB=Port+실 line-protocol 드라이버 / 103S=SafetyThread 내부 결선. **C 툴체인 발견**: cl.exe PATH 부재로 처음 "C 크레이트 빌드 불가" 오판 → Human "VS2026 깔려있음" → vswhere 로 VC Tools 14.51 확인 → rusqlite bundled 빌드 OK(`cc`+vswhere). 산출: brake_binding.rs / ports/probe-recording / runtime recording.rs·maintenance.rs / plugins/adapters/recording/probe-recording-influxdb(reqwest 무TLS) / plugins/adapters/maintenance/probe-maintenance-sqlite / probe-tests ms010 통합. 신규 크레이트 3(probe-recording, 2 plugins) + async-trait·reqwest·rusqlite 의존. workspace 1533→**1586**, clippy 0, fmt clean. **피드백 적용**: SQLite 를 "나중에"로 미루지 않고 실 구현(C 툴체인 확인 후) — 반사적 YAGNI 지양. **(후반) 셀프 코드리뷰 10건 수정**: 종료 경로 견고화(InfluxSink 타임아웃 + recording/maintenance 를 제네릭 `batch_task` 로 추출해 own-signal·producer-join-후-drain·Notify 즉시깨우기·config sanitize·greedy drain), per-point 인코딩, brake escalation 피드포워드(Critical 래치 실구현), line-protocol 개행 거부, write URL percent-encoding, 포트 문서 정정. **repo URL → `lim8603/dot-probe`**. 1586→**1600 tests**. **MS-010 후속 미결: recording/maintenance 생산자 샘플러 결선(인프라만 완성).** **다음: 신규 milestone(MS-003/005/006/009).**
- **세션 #064 Phase 3 (2026-06-24, MS-010 Phase 3 완료 — TASK-086/087/088 Done)**: 통합 수직 슬라이스 — toml→Factory→RobotProcess 가상 부팅. **TASK-087** 가상 디바이스를 처음엔 단일 `devices/probe-device-virtual` 로 작성했으나 **Human 검토로 카테고리별 분리**(`attachments/probe-attachment-lift-virtual` + `bms/probe-device-bms-virtual`) — `<group>/<category>/<package>` 불변식 준수, 명명 `probe-{slot}-{type}-virtual`(MS-010 §3.2 규약 갱신). **TASK-086** `core/probe-runtime/config.rs` ModelConfig(plugin 무의존) + `servers/robot/factory.rs` 구체 레지스트리(core⊄plugins, feature-gate). **TASK-088** `servers/robot` 부팅+LiftUp 데모(Active→Holding) 실행검증. workspace 1533. **피드백: 반사적 YAGNI 지양**(메모리 저장). **adapters/interfaces 이관 + plugins/ 구조 일관성 정리 Done(#064)**: 전 plugin 크레이트가 `<group>/<category>/<package>` 3단 통일(interfaces flat, attachments flat, 4단 sub-category 제거). **ADR-019 (Framework Consumption) Accepted** — `.probe` 서브모듈 vendor + 헥사곤×모드(extend/adopt) 6 프로파일 소비 모델 + `downstream_integration_guide.md`. **Human: 다음 세션(#065)은 새로 시작.** **다음 우선: MS-010 잔여** 089/110/103S 또는 신규 milestone(MS-003 Solution/005 Fleet/006 Sim/009 Kinematics·bundle).
- **세션 #064 (2026-06-24, MS-010 Phase 2 완료 — TASK-085 Done)**: Human 브리핑→TASK-085 선택→Essence 2지선다 승인(**범위=골격+AttachmentProfile**, **실행=tokio task**)→계획 승인→Execute. **핵심 설계 판단**: ADR-006 §3 `ControlRuntime<T>` 완전 통합(mobile 재작성)은 ControlProfile 확장 필요 → MS-009(kinematics/bundle) 영역 침범 + 고churn → **ADR-014 의 bundle 연기 정책에 맞춰 MS-009 로 연기**. 이번엔 (A) `control_runtime.rs` 제네릭 골격(`ControlRuntime<P: ControlProfile>` + `RuntimeMode{Idle/Active/Holding/Error/EStop}` — Error/EStop fail-safe 어디서든 도달·clear 로만 탈출, 운영 3-모드 자유전이) (B) `attachment_runtime.rs` 첫 구체 인스턴스 — `AttachmentProfile`(family=Attachment) + `DirectActuator` seam(AttachmentAction→구체포트 매핑+snapshot) + `LiftActuator<L: LiftPort>` 레퍼런스 + `AttachmentRuntime`(handle 은 interlock veto→actuator→sync_mode, EStop 래칭/Clear, 순수·동기 테스트) + `spawn`=tokio task(명령 drain→handle→publish→sleep, shutdown 시 safe rest) (C) RobotProcess `attach_attachment_runtime`(Vec, 다중 어태치먼트, shutdown 순서 device→attachment→joystick→...). mobile ControlThread 는 `ControlRuntime<MobileProfile>` de-facto 레퍼런스로 doc 명시(재작성 0). 크로스-어태치먼트 인터록 주입 + TeleopCommand.actions 라우팅은 control 통합 후속. workspace 1496 → **1512 (+16)**: control_runtime 7 + attachment_runtime 9 + process 1 (-1 baseline 집계차). probe-runtime 91 + probe-attachment 20, clippy 0(match_same_arms 병합), fmt clean. probe-runtime 에 probe-attachment·probe-profile 의존 추가.
- **세션 #063 (2026-06-16, MS-010 Phase 1 완료 — TASK-082 + TASK-083 Done)**: Human "MS-010 진행하자". (1) **TASK-082 종결**: registry In Progress vs task Review 불일치 발견 → `cargo test` 그린 확인 → 구현·리뷰는 #056 완료, Phase D(docs sync)만 잔여였음 → 5문서 동기화 → **TASK-082 Done**. (2) **TASK-083 (JoystickThread)** 단일 세션 A→B→C→D: Essence Q1~Q7 Human 승인 (Q3 staleness OR deadman→중립, Q6 control 중재 후속 분리). **Phase A** `ports/probe-device/src/joystick/` 4-파일 slot (JoyAxes/JoyButtons/JoystickCapability/JoystickState + JoystickPort: DeviceInfo + StubJoystick 풀스택 + StubJoystickNone, 13번째 device 포트, 16 tests). **Phase B** `core/probe-runtime/src/joystick_thread.rs` — 전용 std::thread RT(safety_thread 골격 재사용), JoystickCommand + SharedJoystickState + spawn + joystick_loop **staleness/deadman fail-safe→NEUTRAL** + catch_unwind, 6 tests. **Phase C** RobotProcess `attach_joystick` post-spawn + `joystick_command` + shutdown join 순서(device→joystick→supervisor→control→safety) + 1 통합 test. **검증**: workspace 1432 → **1455 tests (+23)**, 2-crate clippy 0, fmt clean, 전체 워크스페이스 build 통과(PROTOC). float_cmp 15건은 literal pass-through 로 fn-level `#[allow]`+RATIONALE (Appendix C 패턴). (3) **ADR-018 (Teleop Input Binding) Accepted** — Human 현장 경험("게임패드 매핑이 키네마틱스×어태치먼트마다 달랐다") 반영: 패드 입력 매핑을 3계층 분리(① JoystickPort 원시 입력·불변 / ② gilrs 게임패드 드라이버·보편 / ③ TeleopBinding ModelConfig·모델별). JoyAxes 차량의미축은 원시축으로 amendment 필요(TASK-131), gilrs 드라이버(TASK-132), TeleopBinding(TASK-133) 신규 등록. deadman=enable 버튼 홀드(teleop_twist_joy 선례). (4) **ADR-018 Teleop 3계층 전부 구현 (TASK-131/132/133 Done)**: ① JoystickState 원시축(left/right stick+triggers)+button 표준 인덱스 모듈, ② `plugins/devices/joysticks/probe-device-gamepad` (gilrs 0.11, Gilrs !Sync→Mutex 래핑, GamepadReader trait 로 순수 매핑 테스트), ③ `probe-runtime::teleop` TeleopBinding (serde toml config → apply→TeleopCommand, 비-omni lateral 무시, deadman 게이팅). workspace 1455 → **1470 tests (+15)**, 신규 3 크레이트/모듈 clippy 0. control 중재(TeleopCommand 소비)는 control 통합 후속. (5) **ADR-018 Amendment — 2-모드 안전 게이팅(#063)**: Human 안전점검 + 현장 안전모델 대조로 단일 deadman 이 미충족임을 확인 → `TeleopMode{Idle/Drive/Attachment}` (drive=`L1 && !R1`, attachment=`R1`, 동시 불가) + `TeleopInterlock`(veto, 구체조건 Phase2 AttachmentPort) + yaw invert + 게임패드 enable_buttons 다중([L1,R1]) 으로 재작성. 근거 ISO 3691-4 hold-to-run/ISO 12100/IEC 60204-1. workspace 1470 → **1472 tests**. (6) **MS-010 Phase 2 진입 — TASK-084 Attachment Ports (#063)**: D2=신규 크레이트 `ports/probe-attachment`(Human 승인), GripperPort 포함(4종, Human 승인). `AttachmentPort: DeviceInfo`(type/state/control_mode/cancel) + Lift/Conveyor/Gripper/Manipulator(Motion/Capability/Stub) + AttachmentState{Idle/Working/Holding/Error} + ControlMode{Direct/Command}. **`AttachmentInterlock`(probe-runtime)** 로 ADR-018 인터록 seam 을 현장 규칙(포트적재 시 Lift Up+grip 전 이동금지, 그립 중 lift 금지)으로 완성 — snapshot 은 control 통합 시 AttachmentPort 질의로 빌드. workspace 1472 → **1490 tests (+18)**. ⚠️ 선행 드리프트: probe-robot/motion.rs:1062 clippy 1.96.0 신규 lint 1건(무관).
- **세션 #062 (2026-06-15, 보류 milestone 정합화 + TASK-128 Done)**: 대기 MS/TASK 문서를 ADR-016/017 룰북에 대조(5 병렬 감사) → **MS-010**(R4 단일크레이트+R3 `plugins/devices/`, ADR-013→016 인용 이관, §3.2 크레이트구조 교체), **MS-011**(별도크레이트→`ports/`모듈+`plugins/adapters/`, `probe-adapter*`/`RobotAdapter`→fleet-interface/FleetInterfacePort, `builtins/`→`plugins/adapters/builtins/`), **MS-005**(`core/`→`ports/` Trait, orchestration→`plugins/strategies/`, Fleet sim-agnostic), **MS-003**(ADR-017 Solution=`SimulatorControlPort` driver 책임 본문 신설 — GAP 해소), **task/milestone registry**(naming/unblock/현재-진실 주석) 정합화. **Review(Sage) 실측**: `ports/` 6종·`RobotAdapter`/`probe-adapter` 잔존 0·ADR-013 Superseded·git 9커밋 일관 → 검증기준 6/6 → **Human Review Pass → TASK-128 Done**. F1(Cargo.toml:23 주석 정정). 코드 0(docs-only).
- **세션 #061 (2026-06-15, TASK-128 진행 방식 전환 + ADR-016 Accepted + robot 슬라이스 검증)**: 7주 공백 후 재개. AI(4.8) 진단 — churn 의 원인은 틀린 결정이 아니라 **middle-out 시공(servers/ 공백) + 층 안정성 역전(amendment trail) + 박스 개수 드리프트(#060 "5 hexagon"조차 §6.1 7컴포넌트 중 solution/client 누락) + 4단 동치 과명세**. → **PROP-001** (최소 룰북 R0~R4 + 목표 트리 + 얇은 슬라이스 검증 + D1~D6) 작성 → Master "권고대로 다 승인". → **ADR-016 (Probe Variant Hexagonal Architecture)** 신설. **검증**: 신규 PC Rust 툴체인 설치(winget Rustlang.Rustup) 후 robot hexagon 수직 슬라이스 — `core/probe-localization`→`ports/`, reflector→`plugins/strategies/`, `servers/robot` 신규 — `cargo build/run` 성공(exit 0, 1 tick) + 영향 4 크레이트 test 0 failed → **R1~R4 컴파일러 증명, ADR-016 Accepted**. E2(Strangler Fig) 첫 씨앗, 나머지 22 크레이트 기존 위치 유지(회귀 0). ⚠️ protoc 미설치로 전체 워크스페이스(1432) 미실행. 미커밋. 산출물: PROP-001, ADR-016, adr_registry, TASK-128, 슬라이스 코드, project_state/my_state/세션로그.
- **세션 #060 (2026-04-25, 긴급 스프린트 전면 취소 + TASK-128 신설)**: TASK-127B Phase B2 (probe-adapter*→interface* 리네임) 착수 직전, 디렉토리/명명 충돌 해결 과정에서 두 본질 발견. **(1) Hexagonal 정통/변종 의식화 누락**: AI/Human 이 Adapter/Interface/Port 단어 정의 다르게 사용 + 정통 driving/driven 이 Probe 양방향 도메인에 부적합 + Strategy/Adapter Pattern 이 분류축에 혼합. **(2) 5 hexagon 비대칭 시스템**: probe_concept_design.md §6 (line 322-330) + §7 (line 481-488) 재확인 → fleet (관제) / robot (주행) / simulator (주행시뮬, robot 코드 공유) / agent (SW 에이전트, OTA 운영) / host (order-sim, MES/MCS 시뮬) — 도메인 3 + 외부시뮬 1 + 운영 1 의 비대칭. Human 결정: 긴급 스프린트 전면 취소 (TASK-127A Done 유지, 127B/C/D Cancelled) + **TASK-128 Architecture Refactoring 신설 (long-running, In Progress)** + 룰북 확정 전까지 다른 TASK 진행 보류. 코드 변경 0. 산출물: TASK-128.md 신규, 127B/C/D Cancelled 처리, task_registry/project_state/my_state 동기화, 세션 로그 #060.
- **세션 #059 (2026-04-25, TASK-127B Phase B0/B1/B4 Done)**: Human 결정 **DD-002 = B1 즉시 실행** + **DD-004 = D2 전 ADR hard reset 정책화**. Phase 분할 결정 (B0 운영 룰 / B1 stale 정리 / B4 deferred 재확인 / B2 코드 리네임 별도 세션 / B3 ADR hard reset 별도 세션 / B5 sync+Done). **B0**: `decision_authority_matrix.md` 끝에 운영 룰 섹션 신설, **Rule 1 (ADR Hard Reset 원칙)** + **Rule 2 (Deferred Precedent 인용 금지)** 등록. 신규 ADR 즉시 적용, 기존 trail 은 B3+127C 정리. **B1**: `tasks/TASK-081D.md` 본문 재작성 (Cancelled, Phase 박스 제거), `milestones/MS-010:235` 갱신 (분리 → 영구 유지). ADR-013 amendment 박스 제거는 127C hands-off. **B4**: 외부 auto memory `project_slot_common_pattern.md` 갱신 (해제 트리거 MS-005/MS-012 명시 + Rule 2 적용 명시), MEMORY.md:17 인덱스 동기화. **DD-006 은 stale 인벤토리** — TASK-126 (Done #055) 으로 이미 4건 승격 완료. 인벤토리 본문에 stale 표기. 코드 변경 0. 다음 #060 B2 코드 리네임.
- **세션 #058 (2026-04-25, TASK-127A Done)**: 긴급 스프린트 첫 TASK 완료. `deferred_decisions_inventory.md` 신규 (6 entries). **DD-001** TASK-081D Cancelled 잔재 (TASK-081D.md:12 status=Planned + MS-010:235 stale) / **DD-002** adapter→interface 리네임 deferred (#022 추정) / **DD-003** slot-common 패턴 ADR-013 amendment 예정 (외부 auto memory) / **DD-004** ADR Amendment trail 누적 정책 적용 범위 미정 (ADR-013 한정 vs 전 ADR vs 신규 ADR부터) / **DD-005** probe-device 분리(2026-04-18) ↔ 영구 유지(2026-04-25) amendment 번복 — 메타 패턴 표본 / **DD-006** knowledge_base 인사이트 승격 후보 누적. Sage 리뷰 (Explore 5영역) 누락 0건 + ADR-004:160 / ADR-011:121 좌표 보강 + DD-006 좌표 정정. **127B 시작 시 Human 결정 2개**: DD-002 처리 후보 / DD-004 정책 범위. 코드 변경 0.
- **세션 #057 (2026-04-25, 긴급 스프린트 계획)**: TASK-086 진입 시도 중 deferred 결정 부채 2건 발견 (TASK-081D Cancelled 잔재, adapter→interface deferred) — 둘 다 새 결정의 잘못된 precedent 로 인용됨. Human 지시: 긴급 스프린트로 **TASK-127A~D 4 TASK 안에 누적 부채 전량 해소**. ADR 번복 amendment 누적 거부 → **hard reset** 방식 ("원래부터 이 결정이었던 것처럼" 재작성). 본 세션은 4 TASK 계획 + 파일 생성 + 세션 마감. 코드 변경 0.
- **세션 #056 (2026-04-25, TASK-082 Phase B~D)**: **DeviceTask + SensorUpdateTask + DeviceManager + RobotProcess 통합**. `device_task.rs` + `device_manager.rs` 신규. `Connectable::reset()` trait 추가 + dirty reconnect 계약. 이중 카운터 (`connect_failures`/`cycle_failures`) + auto_connect 옵션 (reconnect만 제어, 현재 연결 불간섭). shutdown 순서: DeviceManager → Supervisor → Control → Safety. workspace 1408 → **1432 tests (+24)**, clippy 0, fmt clean.
- **세션 #055 (2026-04-25, TASK-107+108 Done)**: **ADR-012 Layer 1 행동 포트 5종 전부 완성**. TASK-107: `ProtectiveStopPort` + `PowerStatePort`. TASK-108: `IdentificationPort` + `IndicatorPort` + `PositionFeedbackPort`. `protective_stop/` + `power_state/` + `identification/` + `indicator/` + `position_feedback/` 각 4-파일 slot 모듈 20 신규. IndicatorPort = 유일한 출력(command) 포트 (`set_mode(&self)` + Mutex). Human 리뷰: SafetyZone `Warning` 추가 + `Ord` derive 긴급도 순 + probe-device 배치 확정 + 관제 E-Stop은 `Interrupt` 별도 경로. **12 Port `: DeviceInfo` 통일**. workspace 1310 → **1397 tests (+87)**, clippy 0, fmt clean. 호출처 touch 0. 이전 #055 TASK-107 단독 블록 ↓ 삭제.
- **(이전 #055 TASK-107 단독)**: `ProtectiveStopPort` + `PowerStatePort` 행동 요약 포트 구현. `protective_stop/` + `power_state/` 각 4-파일 slot 모듈 8 신규. Telemetry frame 미적용 — 소비자가 bool/scalar 질의만 (기존 7 Port의 device-level 텔레메트리와 구별되는 새 패턴). `SafetyZone` 3 variants (`SoftwareProtective`/`HardwareProtective`/`Custom(u8)`) — Human 현장 도메인 지식 기반 reset 메커니즘 분류 (Warning/ProtectiveField 학술 분류 기각). ProtectiveStopCapability (`E_STOP`/`ZONE_MONITORING`/`MUTING`) + PowerStateCapability (`SOC_REPORTING`/`CHARGING_DETECTION`/`TEMPERATURE_AWARE`) 각 3 flags. Stub 4종. **9 Port `: DeviceInfo` 통일**. workspace 1310 → **1353 tests (+43)**, clippy 0, fmt clean. 호출처 touch 0. 다음: TASK-108 (Operational 3종) / TASK-014 / TASK-081D
- **세션 #047 (2026-04-22, TASK-100 + redesign + TASK-124 연속)**: **TASK-124 Done — probe-system I/O saturation 실구현**. TASK-100 Q7 redesign 에서 `IoIndicators::saturation` 가 sysinfo 0.38 미지원으로 `None` 이월된 것을 정식 TASK 로 승격 후 완료. `core/probe-system/src/io_backend.rs` 신규 (~300 LOC): `IoBackend` 공개 진입점 + `IoBackendImpl` enum 3 variant (Linux `Psi(PsiBackend)` / Windows `Pdh(PdhBackend)` / `Unsupported`). **Linux**: `/proc/pressure/io` 존재 확인 + `parse_some_avg10` free function (6 PSI parser unit tests). **Windows**: `PdhOpenQueryW` → `PdhAddEnglishCounterW(\\PhysicalDisk(_Total)\\% Disk Time)` → warmup Collect → sample 마다 Collect + `PdhGetFormattedCounterValue(PDH_FMT_DOUBLE)` + `clamp(0,100)/100` + `Drop::PdhCloseQuery`. `windows = "0.62"` target-gated dep (sysinfo transitive 와 major 일치, lock file 중복 없음). **workspace `unsafe_code="forbid"` 예외 처리**: probe-system Cargo.toml 에서 `[lints]` workspace 상속 해제, `unsafe_code="deny"` 로 완화 + FFI 모듈만 `#[allow(unsafe_code, reason="Windows PDH FFI...")]` (Appendix C.9 proto 선례 패턴 재사용). 각 `unsafe` 블록에 `// SAFETY:` 주석 부착. clippy `borrow_as_ptr` 2건은 `&raw mut _` 변환으로 대응. probe-system 27 → **30 tests** (+3 Win io_backend / +6 Linux PSI parser cfg-gated). workspace 1189 → **1192 tests pass**. clippy 0 warnings 유지 (Appendix C.8 regression-gate). fmt clean. 다음: ADR-005 Amendment #3 (RSK-009)
- **세션 #047 (2026-04-22, TASK-100 완료 + mid-session redesign)**: **TASK-100 Done**. (1) 초기 구현: `core/probe-system/` 신규, `sysinfo = "0.38"` 래핑, `SystemMonitorPort` + `SysinfoBackend` + `StubSystemMonitor`, raw `LoadAverage { one, five, fifteen }` 필드 포함 19 tests. (2) **Human 지적 → 전면 재설계** ("소비자가 플랫폼 분기 = 추상화 실패, Agent 의 본질 역할이 이런 정규화 아닌가?"). 소비자 질문부터 역순 설계 — Q7 신설: probe-system 이 플랫폼 의미 정규화를 수행, 소비자는 OS 무관 단일 임계값. (3) 재설계 결과 타입: `SystemSnapshot { timestamp_ms, core_count, uptime_seconds, cpu: Option<CpuIndicators>, memory: Option<MemoryIndicators>, disks: Option<Vec<DiskIndicators>>, io: Option<IoIndicators> }`. `CpuIndicators { utilization [0,1], pressure [0,∞), global_usage_raw_percent }` — pressure 는 Unix `max(0, load/core - 1)` / Windows `queue/core` 플랫폼 정규화 (의미: "초과 대기 비율"). `MemoryIndicators` 에 `available_ratio` + `swap_in_use_ratio`. `DiskIndicators` per-mount `available_ratio`. `IoIndicators::saturation` 은 **sysinfo 0.38 미지원으로 항상 None** (후속 TASK: Linux `/proc/pressure/io` PSI + Windows PDH `PhysicalDisk`). raw `LoadAverage` 타입 제거 (5/15분 이동평균은 원격 측 시계열에서 집계). (4) 크레이트 doc 에 지표 카탈로그 표 + 임계값 가이드 표 + 플랫폼 정규화 공식 기록. (5) 최종: 6 files / +~900 LOC / **27 신규 tests** (types 8 + stub 10 + sysinfo backend 9 — pressure 산술 cfg-gated 단위 테스트 포함). workspace 1162 → 1189 tests. clippy 0 warnings 유지 (`cast_precision_loss` SAFETY 4 + `cast_possible_truncation` SAFETY 1). **성능 주의**: `snapshot()` 수 ms syscall — 100Hz safety_thread 금지. 다음: ADR-005 Amendment #3 (RSK-009)
- **세션 #046 (2026-04-22)**: 개념 설계서(`probe_concept_design.md`)와 현재 진행 상황 크로스 체크 리뷰. Simulation-First, Capability 기반 확장, Rust 통일 및 Plugin 아키텍처 등 초기 컨셉이 훼손 없이 단단히 구현되고 있음을 확인. 향후 MS-003 및 클라이언트 연동(INT-005) 준비 제언. 다음 작업: ADR-005 Amendment #3.
- **세션 #045 (2026-04-22, TASK-123G + TASK-123H 연속)**: **TASK-123H Done — 시리즈 종결**. Human 요청 "과도한 allow 잘 판단" 기반 전수 감사. 3 subagent (cast_* / float_cmp / 기타) 병렬 감사로 101건 → 14건 실제 조치. **핵심 발견**: `probe-device/src/types.rs` `pixel_to_point` 의 `#[allow(cast_precision_loss)]` 이 완전히 불필요 (실제 `as` cast 없음, `f64::from()` 만 사용) — 이전 Phase 잔존. 제거 + clippy 재실행으로 확인. 그 외 cast_* SAFETY 주석 9건 보강 (lwma.rs recompute_sums/weight_total/update, odometry.rs update_from_wheels, runtime.rs step, sim_robot.rs tick/tick_navigate/tick_work inline, astar.rs octile_heuristic, astar.rs simplify_collinear dir_of), stub `unnecessary_literal_bound` RATIONALE 3건 (3 core port stubs). float_cmp 7건 "missing RATIONALE" agent finding 은 전부 false positive (이미 `// RATIONALE:` 주석 존재). H1 commit `55fa969` (9 files +38/-1). H2 CI gate 실상: `.github/workflows/ci.yml:52` 에 이미 `-D warnings` 존재 — 537 warnings 상태에서는 실질 효과 없었고 Phase G 완료로 regression-gate 로 실제 작동 시작. `probe-proto` (tonic-build auto-generated) 은 workspace lints 예외로 명시 (Cargo.toml NOTE + Appendix C.9). Appendix C.8 에 "Verified at commit 55fa969" pin. 최종: `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings + `cargo test --workspace` 1162 passed + `cargo fmt --all -- --check` clean + `cargo build --workspace --release` clean. 시리즈 누적: 537 → 0 warnings, `#[allow]` 100건 rationale 전수, module-level `#![allow]` 0건, approx 미도입. 다음: ADR-005 Amendment #3 (RSK-009)
- **세션 #045 (2026-04-22, TASK-123G 진행 단계)**: **TASK-123G Done** — probe-tests + probe-adapter-vda5050 + probe-adapter + probe-adapter-sim + probe-event + probe-filter 수동 트리아지. 실측 **30 warnings → 0** (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1). **10 files +77/-0**. (a) float_cmp 27건 fn-level `#[allow]` + RATIONALE — **3 sub-pattern**: (i) **literal pass-through 19건** — `TaskSpec.with_param` / `AgvPosition` literal / JSON serde 로 주입된 f64 가 변환 없이 `pos.x / updated.x / state.x` 등 strict 비교 (`mapper.rs:238-239, 370-372, 399-400`, `types.rs:350`, `vda5050_mapping.rs:34-35, 104-106`, `state.rs:179-183`, `sim_adapter.rs:401-402`, `sim_robot.rs:310`, `vda5050 types.rs:350`), (ii) **paused-state snapshot 4건** — Pause 인터럽트 contract 로 position 이 byte-for-byte freeze (`adapter_robot.rs:75`, `sim_adapter.rs:363`, `sim_robot.rs:376`), (iii) **determinism 3건** — `sim_adapter_position_determinism` 이 같은 seed=42 두 실행의 (x,y,battery) triple byte-identical 검증 (tolerance 사용 시 determinism 회귀 은폐 — approx 부적절). (b) too_many_lines 2건 (`event.rs:231 all_variants_serde_roundtrip` 112/100 + `event.rs:352 type_name_matches_serde_tag_for_all_variants` 119/100) fn-level `#[allow]` + RATIONALE — exhaustive variant enum. (c) cast_precision_loss 1건 (`lwma.rs:368 (i+1) as f64`, `i ≤ 5`) fn-level `#[allow]` + SAFETY. **approx 크레이트 5차 연기 — 최종**: 시리즈 누적 (C+D+E+F+G = 74건 float_cmp) 중 후보 0건. production path tolerance 비교 첫 등장 시점 (TASK-123H 이후 또는 MS-005) 으로 최종 이월. knowledge_base 인사이트 #5 에 "Phase G 3 sub-pattern + 최종 결론" 추가. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` **0 warnings** (시리즈 누적 537 → 0). 다음: TASK-123H (CI `-D warnings` gate)
- **세션 #044 (2026-04-20)**: **TASK-123F Done** — probe-navigation-hierarchical-mppi + probe-runtime 수동 트리아지. 실측 **79 warnings → 0** (navigation 34 + runtime 45). **9 files +162/-19**. (a) cast_* 21건: astar.rs `fn search` (usize↔i32 bounds guard + usize→u8 direction idx in 0..8) / mppi.rs 8 cost fn impls (`usize as f64` for `traj.len()-1` ≤ MppiConfig time_steps ~100) / smoother.rs `compute_fillet_arc` (`.ceil() as usize` bounded arc steps) / control_thread.rs 4 thread bodies (`Duration::as_millis() as u64` + control_loop clamped delta_ms) 각각 SAFETY + `#[allow]`. (b) similar_names 3건: A* `search` fn (sx/sy/gx/gy/nx/ny 좌표 관례) + `planned_path_feeds_into_waypoint_planner` test + `astar_output_to_smooth_to_planner` test (planner/smoother/planned/smoothed) fn-level `#[allow]` + RATIONALE. (c) float_cmp 4건: `same_cell_returns_single_waypoint` (0.0 sentinel) / `planner_deterministic_with_seed` (bit-exact seed match) / `goal_cost_activates_near_goal` (far-goal 0.0 early-return) — 전부 bit-exact sentinel. (d) **manual_let_else 4건 실제 fix**: node_link.rs:393/397/401 (`compute_transition` 3 연속 match→let-else) + mppi.rs:851 (`MppiNavigator::update` goal 언래핑). (e) **needless_pass_by_value 20건 fn-level `#[allow]`**: spawn + control_loop + localization_loop + navigation_loop + perception_loop + safety_loop + SafetyThreadHandle::spawn — 모든 by-value arg 가 thread closure 로 move (channel endpoint / Arc / ShutdownSignal / Heartbeat / SharedState). 모듈 레벨 silence 회피, 최소 단위 유지. (f) **missing_panics_doc 11건 # Panics 섹션 추가**: SafetyInputs battery_status/contactor_status × 4 (mutex poisoning) + SharedHealthState envelope/demand × 4 + SafetyThreadHandle::spawn + RobotProcess::spawn + TickTimer::from_ms. (g) **missing_errors_doc 4건 # Errors 섹션 추가**: ControlThreadHandle::join + SafetyThreadHandle::join + RobotProcess::send_command + RobotProcess::shutdown. (h) **used_underscore_binding 2건 rename fix**: async_bridge.rs 2 tests 의 `_sync_cmd_tx` (실제 spawn arg 로 사용됨) → `sync_cmd_tx`. **approx 크레이트 4차 연기** — Phase F 4건도 전량 sentinel. 시리즈 누적 47건 (C+D+E+F) 에서 `approx` 후보 0건, Phase G 가 마지막 기회. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` 잔여 **114 → 30** (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1). knowledge_base 인사이트 #5 4번째 분기 추가. 다음: TASK-123G (30건)
- **세션 #043 (2026-04-20)**: **TASK-123E Done** — probe-localization-reflector + probe-perception-traversal-grid 수동 트리아지. 실측 **43 warnings → 0** (localization 18 + perception 25). **5 files**. 부수: 세션 #042 Low finding 정정 (`TASK-123D.md` + `project_state.md` + `my_state.md` 의 "12 test 함수" 표기 → 실측 "15 test 함수" 로 일괄 정정, 8곳). 본 작업: (a) cast_* 30건: perception `InflationLayer::build_kernel`/`apply` (usize↔isize wrap × 8, cell_radius precision × 4), `compute_window_meta` (f64→usize with `.ceil()` × 3), `cost_at_distance` (f64→u8 decay bound), `center` (width/height precision) + localization `match_by_triangle` (f64→i64 hash key × 2), `detect_reflectors` (hit_count u32), `compute_center` (count/i precision × 2), test fixture 전량 SAFETY + `#[allow]`. (b) similar_names 6건: perception `polygon_grid_bounds` (AABB `min_wx/min_wy/max_wx/max_wy`) + localization `solve_pose` (Procrustes `cx_d/cy_d/cx_l/cy_l`) + `compute_center` (weighted sum `wx_sum/wy_sum`) + `match_by_triangle` (삼각 거리 `d_ik/d_jk`) — 전부 fn-level `#[allow]` + RATIONALE. (c) **manual_let_else 2건 실제 fix**: `reflector.rs:97` (`Some(ScanData::Scan2D(scan)) = &input.scan else { ...; return; }`) + `reflector_matcher.rs:79` (`Some(candidates) = dist_hash.get(&key) else { continue }`). semantic 등가 (TASK-123B 의 mppi.rs 선례와 동일 패턴, 회귀 0). (d) **missing_fields_in_debug**: `impl Debug for TraversalGrid` 에 impl-level `#[allow]` + RATIONALE (`cells: Vec<u8>` 최대 10^5 bytes 의도적 생략, `.finish_non_exhaustive()` 대안 대신 기존 `.finish()` 유지). **approx 크레이트 3차 연기** — Phase E 는 `float_cmp` 0건 (반사판 알고리즘 `.abs() < TOL` 패턴 선점). Phase F/G 에서 재평가. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` 잔여 **157 → 114** (navigation 40 + runtime 45 + tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2). knowledge_base 인사이트 #5 에 "float_cmp 없음" 3번째 분기 추가. 다음: TASK-123F (navigation + runtime, 85건)
- **세션 #042 (2026-04-20)**: TASK-123D Post-Commit Review — `b7ee72c` + `0cce979` 커밋 재검증. `cargo clippy -p probe-robot --all-targets` 0 warnings 확인, `cargo test --workspace` 1162 passed 재확인. **Low finding 1건 식별**: `float_cmp` triage 요약 "12 test 함수" 가 실측 15곳 (`rg "#\[allow\(clippy::float_cmp" core/probe-robot/src` 기준) 과 불일치. 정정 위치 8곳 (`TASK-123D.md:77` + `project_state.md:45/50/92/102` + `my_state.md:76/94/167`). Closed. 세션 #043 에서 일괄 정정 수행
- **세션 #041 (2026-04-20)**: **TASK-123D Done** — probe-robot 수동 트리아지. **54 warnings → 0**, **10 files +118/-14**. (a) float_cmp 37건: 15개 test 함수 (`min_coerces_nan_inputs_to_zero` / `min_speed_dead_zone` / `scurve_stop_resets_acceleration` / `sanitize_accel_cap_behaviour` / `sanitize_velocity_factor_behaviour` / `readiness_3stage_default` / `readiness_custom_thresholds` / `readiness_blocks_drive_when_misaligned` / `initial_position` / `reset_position` / `advance_on_arrival` / `differential_ignores_lateral` / `config_builder` / `speed_limit_none_no_restriction` / `velocity_command_zero`) 에 함수/블록 단위 `#[allow(clippy::float_cmp)]` + RATIONALE — 생성자 pass-through / 대수 통과 / stepwise 함수 / 아키텍처 contract / sentinel 반환의 5 패턴 중 해당 사유 명시. (b) cast_* 11건: `runtime.rs` battery drain (u64→f64, delta_ms ≤ 10^4) / `types.rs` world_to_grid (`f64→usize` with `is_finite()` + `<0.0` + `>=width` 3단 가드) / `types.rs` grid_to_world (`usize→f64`, ≤ 2^52) / `odometry.rs` test literal `FRAC_PI_2*1000` 각각 SAFETY + `#[allow]`. (c) similar_names 2건 (quadsteer FK): `fn forward` level `#[allow]` + RATIONALE (front/rear axle vx/vy domain). (d) many_single_char_names (bicycle-model IK 닫힌형 해 `v, omega, e, a, b, c`) / too_many_lines (`shape_with_envelope` 3축×2모드 pipeline) / unused_self (`max_steer_angle` 향후 per-robot 확장 보존) 각각 `#[allow]` + RATIONALE. (e) missing_errors_doc (`set_battery_thresholds`) → `# Errors` 섹션 추가. (f) items_after_statements (`ancestors`) → const 를 let 위로 이동 (실제 fix). **approx 크레이트 2차 연기** — Phase D 37건도 전량 bit-exact sentinel 로 판명, 인사이트 #5 견고성 확인. Phase E~G 로 재이월. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` 잔여 157건 = Phase E/F/G 대상. 다음: TASK-123E (localization 17 + perception 25)
- **세션 #040 (2026-04-20)**: **TASK-123C Done** — probe-device + probe-math 수동 트리아지. **13 warnings → 0**, **4 files +63/-5**. (a) probe-device 7건: `missing_errors_doc` 5건 (types.rs `LaserScan2D/PointCloud3D/DepthImage/ScanData::validate` + `ImuData::validate_for_capabilities`) 는 `# Errors` 섹션 추가로 해결, `float_cmp` 2건 (sensor.rs `MountingPosition::ORIGIN.x/yaw == 0.0` — const literal reads) 은 bit-exact sentinel 로 판단 `#[allow(clippy::float_cmp)]` + RATIONALE. (b) probe-math 6건: `many_single_char_names` (`Quaternion::new(w,x,y,z)`) + `similar_names` 2건 (`to_euler` 의 `sinr_cosp/siny_cosp`, `cosr_cosp/cosy_cosp`) + `float_cmp` 3건 (odometry `inverse_odometry_zero_dt` — `if dt.abs() < DT_EPSILON { return (0.0,0.0,0.0); }` short-circuit) 모두 `#[allow]` + RATIONALE. **approx 크레이트 도입 연기** — 계획서의 "첫 도입 예상" 은 실제 5건 float_cmp 전부 bit-exact sentinel 로 판명되어 Appendix C.3 상 `#[allow]` 가 올바름. 첫 non-sentinel 비교 지점 (Phase D~G 중) 으로 도입 연기. (c) knowledge_base 인사이트 #5 승격 — "float_cmp triage: bit-exact sentinel vs. tolerance 분기". (d) 대화 규칙 피드백 — Human "대화체가 마음에 들지 않는다" → `.cowork` communication_convention 확인 후 존댓말 convention 준수 메모리 저장 (`feedback_tone_formal_korean.md`). 1162 tests 유지 (0 failed). 다음: TASK-123D (probe-robot 54)
- **세션 #039 (2026-04-20)**: **TASK-123B Done** — Workspace Auto-fix Pass. `cargo clippy --fix --workspace --allow-dirty --all-targets` 일괄 + `cargo fmt --all`. 실측 baseline **537 warnings** (TASK-123A 추정 ~400 대비 +137). Post-fix **247 warnings** — **-290 (-54%)**, 성공기준 (≥200) 초과 달성. 39 files changed, +374/-384. 회귀 0 (1162 passed / 0 failed / 2 ignored, baseline 동일). Policy 위배 점검 통과 — `#[allow]`/`#![allow]` 신규 추가 0, 신규 `as` cast 0. 자동 변환된 주요 lint: `doc_markdown` / `uninlined_format_args` / `cast_lossless` / `single_match_else` / `manual_midpoint` / `range_plus_one` / `cloned_instead_of_copied` / `bool_to_int_with_if` / `#[must_use]` / trait impl `&str` → `&'static str`. semantic-touching 변환 (`match X { A => .., _ => .. }` → `if let A = X { .. } else { .. }`) 은 kinematics.rs 4건 + mppi.rs 1건 + reflector_detector 1건 — 회귀 테스트로 등가성 확인. Phase C~G 입력용 per-crate 잔여 집계: robot 54 / navigation 40 / runtime 45 / device 7 / tests 9 / perception 25 / localization 17 / math 6 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 / profile 0. Commits: `c3b3a42` (refactor) + docs sync. 다음: TASK-123C (probe-device 7 + probe-math 6, `approx` 도입)
- **세션 #038 (2026-04-20)**: **TASK-123A Done** — Policy & Convention. `coding_convention.md` Appendix C 확정 + TASK-123A~H 시리즈 등록. Essence Q1~Q7 Human 승인
- **세션 #037 (2026-04-18)**: **TASK-103 Step 10 완료 → Review 전환** — 문서 동기화. (1) `TASK-103.md` Phase I ✅ + 실제 산출물 섹션 (safety.rs 폴더 전환 미이행 명시). (2) `TASK-101.md` Amendment 2026-04-18 (#032) 박스 — DCL/CCL Option<f32> + `CURRENT_LIMIT_REPORTING` capability + 8 tests, 사유: TASK-103 PowerEnvelope DCL-first 요구. (3) `ADR-005` Amendment #2 (post-TASK-103) — 파이프라인 다이어그램 갱신 + MotionEnvelope 직교 축 정의 + 분리 의도 (AlarmGrade discrete vs BMS 연속, commanded velocity clamp vs accel cap, decel 영향 없음 등) + 별도 ADR 승격 조건 3가지. (4) `task_registry.md` TASK-103 Review 전환. (5) MS-004 milestone TASK-101 Amendment 표기 + TASK-103 Review + 누적 1162 tests. **테스트 델타 0 (문서 전용)**. 산출물은 TASK-103.md, TASK-101.md, ADR-005, task_registry.md, MS-004, project_state.md, my_state.md, 세션 로그 #037
- **세션 #036 (2026-04-18)**: **TASK-103 Step 9 완료** — probe-tests 통합 시나리오 4건. `safety_bms_integration.rs` 신규, `SafetyTestRig` + `wait_until` 폴링. 4 scenarios (battery drain / charge stagnation / contactor Closed / ThermalRunaway) 10× flake-free. 추가 발견: Rust/clippy 1.94.0 drift ~70건 → `TASK-clippy-drift-1.94` 후보. **1162 tests (+4), 0 failed**
- **세션 #035 (2026-04-18)**: **TASK-103 Step 8 완료** — VelocityShaper dynamic cap. `shape_with_envelope` + `tick_with_envelope` + control_thread envelope 플로우. 브레이크 power-logic 미모델링 발굴 → `TASK-089B` 후보. **1158 tests (+23)**
- **세션 #034 (2026-04-18)**: **TASK-103 Step 7 완료** — SafetyInputs atomic snapshot + SharedHealthState + 3 monitor 통합
- **세션 #033 (2026-04-18)**: **TASK-103 Step 6 완료** — SafetyMonitor 리팩터, SoC band hysteresis, worst-wins 집계
- **세션 #048 (2026-04-23, TASK-125 Phase A~E 전량 단일 세션)**: (i) 4대 진입점 컨텍스트 5-field 복원 (`4f72091` + `dbe52db`). (ii) **ADR-005 Amendment #3 + TASK-125 Done — RSK-009 Closed**. Phase A (Essence Q1~Q7 + ADR 섹션 + Driver contract 서브섹션 + TASK 등록, `545e9f7` + `bbc4ce5`): Q1 소스 = `battery.max_cell_temp_c` 스칼라 (snapshot.rs 가 이미 `max(cell_temps.max(), pack_temp)` 상한 집계 완료), Q2 3단계 Warning/Danger/Emergency (Caution 은 DerateTable factor 0.8 과 중복), Q3 기본 50/55/60/-10°C + **`set_thermal_thresholds()` API + UI 설정 가능** (Human 수정), Q4 MotionEnvelope 와 직교 (accel cap vs velocity cap), Q5 BMS flag 와 worst-wins 독립 bump, **Q6 Human 재정의**: NaN/Inf 만 Emergency, "데이터 부재" 는 driver 책임 경계 (serial 간헐 패킷 손실을 Emergency false-positive 로 확대 금지, Human 지적), Q7 단위 8~10 + 통합 1. Phase B (`safety.rs` 코드, `a7c0ea7`): `ThermalBand` enum + 4 field + `set_thermal_thresholds` (finite + monotonic + hysteresis gap validation) + `classify_thermal` (NaN/Inf 가드 + 고온 ladder + 저온 sentinel + 2°C Danger→Warning hysteresis) + `check()` bump 추가. snapshot.rs 무변경. Phase C (probe-robot 단위 16, `054d586`): threshold 5 + sensor fault 2 + hysteresis 3 + worst-wins 1 (RSK-009 regression + inverse) + validation 5. Phase D (probe-tests 통합 1, `d111d70`): `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` — flag empty ladder 25→47→52→57→62°C, dual-axis `climb()` helper (grade + thermal demand 둘 다 수렴), 축 독립성 (47°C: AlarmGrade=None + ThermalDemand=Monitor) + RSK-009 core (62°C + flag empty → Emergency) + 10× flake-free. Phase E (docs sync): risk_register RSK-009 Closed, TASK-103 RV-103-01 Resolved, task_registry / MS-004 / TASK-125 / project_state / my_state / session log. workspace 1192 → **1209 tests** (+17). clippy 0 warnings 유지 (Appendix C.8 regression-gate).
- **재개 지점**: TASK-081B Done + HC-2026-04-24-001 Resolved (`ProtectiveStopPort` 확정) — Human 방향 선택 대기. 후보: TASK-014 / TASK-107·108 / TASK-081D / knowledge_base 인사이트 승격.
- **세션 #054 (2026-04-25, HC-2026-04-24-001 Resolved — `SafetyZonePort` → `ProtectiveStopPort` 리네임)**: 이전 세션 #053 에서 열린 HC-2026-04-24-001 을 본 세션에서 처리. Human 승인: "1순위 승인, Zone 이라는 단어가 목적 전부 반영 못함" → **`ProtectiveStopPort`** 확정. **근거**: (1) IEC 61800-5-2 SS1/SS2 + ISO 13849 "Protective Stop" 산업 표준 매핑, (2) Port 본질 (정지 trigger 소스 — E-Stop + Zone 침범 통합) 이 이름으로 드러남, (3) `SafetyMonitor`(소비자) ↔ `ProtectiveStopPort`(입력 소스) 역할 분리가 명확, (4) "Zone" 이 메서드 파라미터에 이미 등장 (중복 제거). 후보 5개 비교 (ProtectiveStopPort / SafetyStopPort / HazardDetectionPort / StopSourcePort / SafeguardPort) 후 1순위 채택. **변경 범위**: ADR-012 Amendment 2026-04-25 신규 섹션 + trait 정의 line 43/74/85 + Tier 표 line 95 + ADR-006 매핑 표 line 115 + ADR-013 슬롯 예시 (`probe-port-safety-zone/` → `probe-port-protective-stop/`) / task_registry TASK-107 행 / MS-010 milestone TASK-107 행 + Layer 1/2 다이어그램 / TASK-081A (장점 설명 + Q4) / TASK-081B (추가 결정 + 후속 표) / knowledge_base 인사이트 #2 + #3 / project_state (HC Resolved + 표/재개 지점/다음) / my_state / `core/probe-device/src/{device_info,iomap/{mod,types,port}}.rs` doc comments 5곳. 메서드 시그니처 **무변경** (`emergency_stop_active()` + `is_zone_violated(zone: SafetyZone)` 유지). `SafetyZone` enum 자체도 유지 (분류 데이터 성격). 실제 Rust `trait` 선언은 TASK-107 Planned 라 아직 없음 — 전부 문서/doc-comment 수준 저비용 리네임. 다음: Human 방향 선택 대기
- **세션 #053 (2026-04-24, TASK-081B Done — 단일 세션 A→B→C)**: Human 지시 "커밋하고 TASK-081B 시작하자" → 이전 세션 #052 (TASK-081C Done) 2 커밋 (`f6deca1` refactor + `842ea7d` docs) 생성 후 본 세션 시작. Essence Q1~Q7 + 주의점 3건 제시. Human "제안대로 승인, Point3D는 권장안대로 types로 승격" → Q1~Q7 권장안 + 주의점 3 수용, 주의점 2 기각 (Point3D 도 승격). Human 질문 "SafetyZonePort가 뭐하는거였지?" → ADR-012 설명 후 "나중에 리네임 논의 한번 해야겠네" → HC-2026-04-24-001 Open 등록 (#054 에서 Resolved). Phase A (scaffolding: TASK-081B 상태 In Progress + registry/milestone/state + TASK-107 비고 + HC Open + 세션 로그 #053) → Phase B (B.1 Point3D+CameraIntrinsics 승격 + scanner/types.rs import 전환, B.2 vision/ 4 신규, B.3 iomap/ 4 신규, B.4 lib.rs re-export + 초기 31건 doc_markdown/redundant_closure 해소 + workspace 검증) → Phase C (docs sync + Done 마킹). `VisionFrame` 3 variants 중 `RgbDepth` 는 Scanner 의 `DepthImage` 재사용 (타입 일관성). `IoSignalKey = String` (tag 의미론적). 7 Port 전부 `: DeviceInfo` 통일 완성. workspace 1256 → **1310 passed / 0 failed / 6 ignored**. clippy 0 warnings (Appendix C.8 regression-gate 유지). fmt clean. 다음: TASK-014 / SafetyZonePort 리네임 / TASK-107·108 / TASK-081D / knowledge_base 인사이트 승격
- **세션 #052 (2026-04-24, TASK-081C Done — 단일 세션 A→B→C)**: Human 지시 "브리핑 건너뛰고 TASK-081C 진행" → Essence Q1~Q7 + MountingPosition 소속 + types.rs 이름 유지 권장안 Human 승인. Phase A (scaffolding: TASK-081C 상태 In Progress 전환 + registry/milestone/state/my_state/세션 로그 #052 sync) → Phase B (code: scanner/ + imu/ 각 4-파일 slot 모듈 신규 + types.rs 3종 축소 + lib.rs re-export 갱신 + probe-robot/src/lib.rs:51 1줄 touch + sensor.rs 삭제 + 초기 4건 doc_markdown warning 해소) → Phase C (docs sync + Done 마킹). 5 Port 전부 `: DeviceInfo` 로 통일 완성 (BMS/Contactor/Brake + Scanner/Imu). `Point3D`/`CameraIntrinsics` 는 scanner/types.rs 내부 유지 (VisionPort 설계 시 공용화 재평가). test 재배치 시 imu 의 `stub_imu_health_override` 대칭 추가 +1 test. workspace 1255 → **1256 passed / 0 failed / 4 ignored**. clippy 0 warnings (Appendix C.8 regression-gate). fmt clean. 다음: TASK-014 / TASK-081B / TASK-107·108 / knowledge_base 인사이트 승격
- **참조**: TASK-103R 는 `tasks/TASK-103R.md`. 구현은 `core/probe-tests/src/safety_bms_integration.rs` 의 module-level `converge_to` helper + scenario 5~9. 선행 TASK-125 의 continuous thermal path (`safety.rs` `classify_thermal`) 와 ADR-005 Amendment #3 에 의존. CI `-D warnings` gate (`.github/workflows/ci.yml:52`) + Appendix C.8 Verified at `55fa969` 유지.
- **세션 #049 (2026-04-23)**: (i) RSK-010 / RSK-011 cross-ref 각인 — MS-005 milestone "설계 시 해소해야 할 Open Risks" 섹션 신설, task_registry TASK-049 / TASK-104 비고 명시. (ii) **TASK-103R Done 단일 세션 완료 (A → C → D)** — Essence Q1~Q7 Human 승인 + Q3 discovery (b) 현 `ServiceDemand` 우선순위 유지 (code 수정 없음), 4 신규 통합 시나리오 (S-6 SoC recovery hysteresis / S-7 Critical→Emergency ladder-down / S-8 calibration + stagnation axis 독립 / S-9 BatteryStateBlocksMotion release), `climb` → module-level `converge_to` helper 승격, scenario 5 refactor. workspace 1209 → **1213 tests** (+4). 각 신규 시나리오 10× flake-free. clippy 0 / fmt clean. RV-103-06 Resolved.
- **세션 #051 (2026-04-24, TASK-081A Done — 단일 세션 A→B→C)**: MS-010 Phase 1 **DeviceInfo supertrait 흡수** 완료. TASK-081 umbrella 를 Phase-series 로 분할 (**TASK-081A** 본 세션 / TASK-081B VisionPort+IoMapPort / TASK-081D 크레이트 해체). Essence Q1~Q7 Human 승인. Phase A (scaffolding: TASK-081A/B/D.md 신규 + registry/milestone/state sync) → Phase B (code: `device_info.rs` 신규 + 3 Port supertrait 전환 + 4 Stub impl 분리 + MinimalPort fixture 갱신 + `DeviceInfo` import 3 mod.rs test 모듈) → Phase C (docs sync). edition 2024 trait upcasting 으로 `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 cast 확인. `Send + Sync` 는 `DeviceInfo` supertrait 으로 전파. 호출처 (safety_thread / runtime / probe-tests) 는 snapshot (`BatteryStatus` / `ContactorBankStatus`) 경유라 **touch 0**. `cargo test -p probe-device --lib` 254 → **262 passed** (+8 신규 in `device_info::tests`: object safety / 각 Stub 호환성 4건 / trait upcasting / heterogeneous collection / health override). `cargo test --workspace` 1247 → **1255 passed / 0 failed / 2 ignored**. `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings (used_underscore_items 1건 해소 후). `cargo fmt --all -- --check` clean. 다음: TASK-014 / TASK-081B / TASK-107/108 / knowledge_base 인사이트 승격
- **세션 #050 (2026-04-24, TASK-089B Done — 단일 세션 A→B→C + 후속 트리거 3건 각인)**: MS-010 신규 TASK **TASK-089B (BrakePort + power-logic 옵션)** 완료. Phase A (Essence Q1~Q7 Human 승인 + scaffolding), Phase B (`core/probe-device/src/brake/{mod,types,port,stub}.rs` 신규 + `lib.rs` / `error.rs` 수정 + 34 신규 tests), Phase C (docs sync + task_registry / MS-010 / project_state / my_state Done 마킹). **세션 말미 후속 트리거 3건 정식 각인** (Human 지적 → Option A 전수 등록): (1) TASK-103S 신규 등록 (Safety Integration Brake Binding, Planned), (2) TASK-081 비고 보강 (DeviceInfo supertrait 흡수 범위에 `BrakePort` 포함), (3) TASK-104 비고 보강 (회생 제동 CCL 통합) + **RSK-012 신규 risk_register 등록** (Medium). Essence 요지: (Q1) **소비자는 `desired=Engaged/Released` 의미 기반만, driver 가 power-wiring 내부 처리** — `BrakeCapability::POWER_LOGIC_REPORTING` + `BrakePowerLogic::{SpringEngaged, PowerEngaged}` enum 으로 reporting-only. fail-safe: off-브레이크 (spring-engaged, 전원 차단 시 engage) 가 ISO 13849 기본. (Q2) state-based `set_desired_state` + idempotent + 주기적 re-assert (Contactor TASK-102 선례 답습, missed-edge wrong-state latch 회피). (Q3) Bank 추상화 `BrakeId::{DriveAxleFront, DriveAxleRear, Parking, MotorIntegrated(u8), Custom(u8)}`. (Q4) `BrakeMounting::{Embedded, External}` — 현장 3분류를 따르되 `None` 은 변형이 아니라 `StubBrakeNone` (empty `supported_ids`) 로 표현. (Q5) `BrakeCapability` 5 flags + `BrakeProtectionFlags` 6 flags / 3 groups (Coil/Sequence/Supply). (Q6) 현 TASK 범위 = Port + types + Stub + tests만 (Safety runtime 통합은 후속). workspace **1213 → 1247 tests (+34)**, probe-device 254 passed. clippy 0 warnings, fmt clean. `BrakeState::Fault.is_holding() == true` safe-default semantic. 후속 트리거 3건: (a) Safety runtime 통합 (E-Stop → Engaged, Emergency AlarmGrade → parking latch), (b) DeviceInfo supertrait 흡수 (MS-010 TASK-081), (c) 회생 제동 CCL 통합 (TASK-104 또는 ADR-005 후속).
- **다음**: TASK-014 (PostgreSQL 스키마, MS-003 병렬) / TASK-107 (`ProtectiveStopPort` + `PowerStatePort`) / TASK-108 (Operational 3종) / TASK-081D (probe-device 크레이트 해체 — 081B/C Done 으로 7 slot 모두 4-파일 구조 통일됨) / knowledge_base 인사이트 승격 중 Human 선택

### 최근 변경 파일 / 산출물 — 이력 (TASK-020 ~ TASK-123D, 원본 line 239~331, 표 헤더 포함, 원문 보존)

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| `core/probe-robot/src/kinematics.rs` (신규) | ForwardKinematics trait + 4 구현체, 편심 오프셋, ICC | TASK-020~023 |
| `core/probe-robot/src/motion.rs` | VelocityShaper, 4사분면 ramp, arrival_speed_limit, apply_arrival_limit | TASK-025~026 |
| `core/probe-robot/src/safety.rs` | SafetySpeedLimit (ISO 3691-4), 4단계 AlarmGrade, 이중 속도 제한 | TASK-027 |
| `core/probe-robot/src/types.rs` | AlarmGrade Emergency/Caution 추가, VelocityCommand scaled/clamped | TASK-027 |
| `core/probe-device/` (신규 크레이트) | 센서 타입 + Port traits + Stubs + MountingPosition, 25 tests | TASK-034, 크레이트 분리 |
| `core/probe-robot/src/types.rs` | 센서 타입 → probe-device re-export | TASK-034 |
| `docs/research/sensor_interface_survey.md` (신규) | 5종 스캐너 + IMU Capability + 센서 상태 관리 리서치 | TASK-034 |
| `docs/research/general_device_gap_analysis.md` (신규) | 30종 디바이스 GAP 분석, 신규 TASK 11건 | GAP 분석 |
| `core/probe-math/` (신규 크레이트) | angle, coord, distance, geometry, odometry 유틸 | TASK-024 |
| `core/probe-robot/src/port.rs` (신규) | LocalizationPort, NavigationPort, PerceptionPort trait + Stub 3종 | TASK-028 |
| `core/probe-runtime/` (신규 크레이트) | 프로세스 아키텍처: 6스레드 + Supervisor + AsyncBridge | TASK-028 |
| `core/probe-robot/src/traversal.rs` (신규) | TraversalGrid + 3 Layer (Static/Dynamic/Inflation), 19 tests | TASK-029 |
| `core/probe-robot/src/types.rs` | traversal_cost 상수, GridMetadata, ObstaclePoint 추가 | TASK-029 |
| `core/probe-robot/src/astar.rs` (신규) | AStarPlanner, Cost-Aware A* 8방향 탐색, 26 tests | TASK-030 |
| `core/probe-robot/src/smoother.rs` (신규) | PathSmoother, Circular Arc + Iterative Smoothing, 16 tests | TASK-031 |
| `core/probe-robot/src/types.rs` | Pose, RobotVelocity, DoubleSteerMode, DriveMethod, DriveProfile | TASK-020~025 |
| `core/probe-robot/src/motor.rs` | SteeringServo PID, axle_ik, 편심 IK, Mecanum 3축 | TASK-020~023 |
| `core/probe-robot/src/localization.rs` | Exact 원호 적분, 휠 속도 직접 입력 | TASK-020 |
| `core/probe-robot/src/planner.rs` | KinematicsModel 인지, Mecanum lateral, 도착 감속 통합 | TASK-021, 026 |
| `core/probe-robot/src/runtime.rs` | FK+VelocityShaper+SteeringServo tick 파이프라인 | TASK-020~025 |
| `core/probe-tests/src/kinematics_integration.rs` (신규) | 15 통합 테스트 | TASK-020~022 |
| `.cowork/03_design_artifacts/adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` (신규) | 슬롯 단위 룰, C-2 카테고리, 명명/마이그레이션/이전 ADR 관계 | ADR-013 Phase 1 |
| `core/probe-port-localization/`, `probe-port-navigation/`, `probe-port-perception/` (신규 크레이트) | LocalizationPort, NavigationPort, PerceptionPort + I/O 타입 + Stub | ADR-013 Phase 1 |
| `plugins/localizations/probe-localization-reflector/` (이동+rename) | algorithms/probe-localization 에서 이동, package name 변경 | ADR-013 Phase 1 |
| `plugins/navigations/probe-navigation-hierarchical-mppi/` (이동+rename) | algorithms/probe-navigation 에서 이동, Hierarchical MPPI stack | ADR-013 Phase 1 |
| `plugins/perceptions/probe-perception-traversal-grid/` (신규 크레이트) | TraversalGrid 추출, PerceptionPort 영역 | ADR-013 Phase 1 |
| `core/probe-robot/src/odometry.rs` (rename + 정리) | localization.rs → odometry.rs, LocalizationEngine → OdometryEngine, dead field 제거 | ADR-013 Phase 1 (F1-a) |
| `core/probe-robot/src/path_follower.rs` (rename) | planner.rs → path_follower.rs, PathPlanner → PathFollower, doc 갱신 | ADR-013 Phase 1 (F2-a) |
| `core/probe-robot/src/port.rs` (삭제) | trait 들이 별도 core/probe-port-* 로 이동 | ADR-013 Phase 1 |
| `core/probe-robot/src/runtime.rs` | OdometryEngine/PathFollower 적용, RobotRuntime field rename, RobotRuntimeConfig.localization 제거 | ADR-013 Phase 1 |
| `core/probe-runtime/src/{control_thread,process}.rs` | import 경로 갱신 (probe_robot::port → probe_port_*) | ADR-013 Phase 1 |
| 청사진 폴더 (devices/, attachments/, kinematics/, orchestration/, facilities/, builtins/, services/, streams/, interfaces/) + README + .gitkeep | 미래 슬롯 청사진 시각화 | ADR-013 Phase 1 (G) |
| `.cowork/03_design_artifacts/adrs/ADR-004/006/011/012` | amendment box 추가 (옵션 B) | ADR-013 Phase 1 |
| `.cowork/03_design_artifacts/adrs/ADR-014_Bundle_Architecture.md` (신규) | Bundle 빌드 단위, ControlProfile 위치, 이기종 fleet, 옵션 4 | ADR-014 Phase 2 |
| `core/probe-port-control-profile/` (신규 크레이트) | ControlProfile trait + ProfileFamily enum + tests | ADR-014 Phase 2 |
| `bundles/` (신규 디렉토리) | bundle 청사진 + README + .gitkeep | ADR-014 Phase 2 |
| `.cowork/03_design_artifacts/adrs/ADR-006_Robot_Port_Architecture.md` | §3 위에 ADR-014 amendment box 추가 | ADR-014 Phase 2 |
| `.cowork/03_design_artifacts/adrs/ADR-015_Fleet_Server_Internal_Architecture.md` (신규) | Fleet Server 내부 아키텍처: Dual-Loop, Robot Session Actor, Plugin 분리, Host/Client 연동 | ADR-015 |
| `core/probe-filter/` (신규 크레이트) | ScalarFilter trait + Ewma + Lwma + PoseFilter (각도 원형 평균), 33 tests | TASK-039 |
| `core/probe-device/src/bms/{mod,types,port,stub}.rs` (신규 모듈) | BmsPort trait + BmsTelemetry + BmsCapability(11) + BmsProtectionFlags(23) + ChargeState(6) + StubBms + 58 tests | TASK-101 |
| `core/probe-device/src/contactor/{mod,types,port,stub}.rs` (신규 모듈) | ContactorPort trait + ContactorTelemetry + ContactorId(4) + ContactorState(6, Fault trap) + RequestableState + TransitionResult + ContactorCapability(11) + ContactorProtectionFlags(12) + StubContactorBank + ContactorCommandError + StubInjectionError + 83 tests | TASK-102 |
| `core/probe-device/src/error.rs` | ValidationError 에 BMS 4 + Contactor 4 variants 추가 (BMS: ValueOutOfRange/CellCountMismatch/MissingCapabilityField/DerivedVoltageInconsistent, Contactor: ValueOutOfRange/DuplicateId/SnapshotMissingId/CapabilityFieldMissing) | TASK-101+102 |
| `core/probe-device/src/lib.rs` | bms + contactor 모듈 등록 | TASK-101+102 |
| `.cowork/03_design_artifacts/adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` | Amendment 2026-04-18 — device 카테고리 Port 슬롯은 신규 크레이트 신설 X, `probe-device::{slot}` 모듈로 시작 (BMS + Contactor 두 사례) | ADR-013 amend |
| `core/probe-math/src/angle.rs` | clippy `manual_range_contains` 수정 (`(0.0..2.0*PI).contains(&a)`) | clippy F1 |
| `plugins/localizations/probe-localization-reflector/src/reflector_detector.rs` | clippy `neg_cmp_on_partial_ord` 수정 (NaN 가드 의도 보존: `is_finite() && > 0.0`) | clippy F2 |
| `plugins/navigations/probe-navigation-hierarchical-mppi/src/mppi.rs` | clippy `needless_range_loop` 수정 (`weights.iter().enumerate().take(k)`) | clippy F3 |
| `core/probe-runtime/src/control_thread.rs` | clippy `collapsible_if` 수정 (edition 2024 let-chain `if let ... && let ...`) | clippy F4 |
| `core/probe-device/src/bms/{types,stub,mod}.rs` | BmsTelemetry DCL/CCL Option<f32> 필드 + `CURRENT_LIMIT_REPORTING` capability (12개째) + validate/validate_for_capabilities 연동 + idle_frame 기본값 + 8 신규 tests | TASK-103 Step 2 (TASK-101 amendment) |
| `core/probe-robot/src/snapshot.rs` (신규) | BatteryStatus + ContactorBankStatus — safety 측 lean DTO, From<&BmsTelemetry/ContactorTelemetry>, 15 tests | TASK-103 Step 3 |
| `core/probe-robot/src/health.rs` (신규) | HealthDemand + ChargeDemand/ThermalDemand/ServiceDemand (3축 각 4단계, Ord, Serialize), union() pointwise max, 4 tests | TASK-103 Step 3 |
| `core/probe-robot/src/envelope.rs` (신규) | MotionEnvelope (linear/angular accel + velocity_factor), UNRESTRICTED/FULL_STOP 상수, min() NaN fail-safe, 5 tests | TASK-103 Step 3 |
| `core/probe-robot/src/mapping.rs` (신규) | bms_protection_to_grade + contactor_protection_to_grade + contactor_state_to_grade + check_interlocks (3 rules) + InterlockViolation enum, 30 tests | TASK-103 Step 3 |
| `core/probe-robot/src/power_envelope.rs` (신규) | DerateTable (SoC×Temp lookup) + PowerEnvelope (DCL-first / table fallback) + PowerEnvelopeConfig, 기본값 AMR 1C 가정, 18 tests | TASK-103 Step 4 |
| `core/probe-robot/src/charge_progress.rs` (신규) | ChargeProgressMonitor stateful + ChargeProgressFault (SocStagnant/NoCurrentFlow) + 95% CV suppress + Inactive/Tracking 상태 머신, 14 tests | TASK-103 Step 5 |
| `core/probe-robot/src/lib.rs` | 6 신규 모듈 등록 + re-export | TASK-103 Step 3~5 |
| `core/probe-robot/src/safety.rs` | SafetyMonitor 시그니처 교체 (`check(&BatteryStatus, &ContactorBankStatus, estop_active)`), SocBand hysteresis, worst-wins 집계 (BMS/Contactor flag + weld + interlocks + estop), set_battery_thresholds 시 band latch 리셋, +16 tests | TASK-103 Step 6 |
| `core/probe-robot/src/runtime.rs` | `battery_status()` 헬퍼 신설 + `safety.check` 2 호출점 시그니처 갱신 (ContactorBankStatus::UNKNOWN, estop=false) | TASK-103 Step 6 |
| `core/probe-runtime/src/safety_thread.rs` | `battery_status_from_scalar()` 헬퍼 신설 + `monitor.check` 시그니처 갱신 (estop 파라미터 전달 방식으로 `activate_estop/clear_estop` 미러링 제거 — `SafetyInputs` 단일 소스 원칙) | TASK-103 Step 6 |
| `core/probe-robot/src/power_envelope.rs` | Step 4 잔여 clippy `manual_range_contains` 4건 cleanup (`!(-10.0..=60.0).contains(&t)` 등) | TASK-103 Step 6 cleanup |
| `core/probe-robot/src/mapping.rs` | `check_interlocks` 의 `BatteryStateBlocksMotion` 룰을 `PreCharging \| Balancing \| Fault` 로 축소 (`Charging` 제외 — 회생 제동 허용). `InterlockViolation` / `check_interlocks` doc 에 rationale 추가. 신규 테스트 3건 | TASK-103 Step 7 (리스크 1) |
| `core/probe-robot/src/safety.rs` | `set_battery_thresholds` 에 band-width validation 2건 (`caution - warning ≥ 0.03`, `caution + 0.03 ≤ 1.0`). `check()` doc 에 `&mut self` 부작용 (SoC band latch 전진) 명시. 테스트 2건 | TASK-103 Step 7 (리스크 3 + 5) |
| `core/probe-robot/src/snapshot.rs` | `BatteryStatus` doc 에 단일 팩 aggregated view + 멀티팩/hot-swap 확장 여지 메모 (MS-009 / MS-010 후속) | TASK-103 Step 7 |
| `core/probe-robot/src/health.rs` | `HealthDemand::from_signals()` + `SocThresholds` + `ChargeDemand::from_soc` + `ThermalDemand::from_battery` + `ServiceDemand::from_signals`. NaN/Inf → 각 축 최악 분류, THERMAL_RUNAWAY 는 ThermalDemand::Evacuate 로만 라우팅 (ServiceDemand 제외). 20 신규 tests | TASK-103 Step 7 |
| `core/probe-robot/src/charge_progress.rs` | `ChargeProgressFault::grade()` 헬퍼 — 두 variant 모두 `AlarmGrade::Warning` 고정 (worst-wins 집계용) | TASK-103 Step 7 |
| `core/probe-robot/src/lib.rs` | `SocThresholds` + `BmsProtectionFlags` / `ChargeState` / `ContactorState` re-export | TASK-103 Step 7 |
| `core/probe-runtime/src/thread.rs` | `SharedHealthState` 신설 — `Mutex<MotionEnvelope>` + `Mutex<HealthDemand>`, setter/getter, `Clone`, `Default`. 3 신규 tests | TASK-103 Step 7 |
| `core/probe-runtime/src/safety_thread.rs` | `SafetyInputs` 에 `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` 필드 + snapshot API. `SafetyThreadConfig` 에 `power_envelope` / `charge_progress` / `soc_thresholds` 추가. `safety_loop` 에서 3 monitor 구동 + worst-wins alarm + demand 조립. `SafetyThreadHandle` 에 `health_state` + `motion_envelope()` / `health_demand()` accessor. panic 가드 `FULL_STOP` envelope 추가. 기존 `battery_status_from_scalar` 통합. 7 신규 tests | TASK-103 Step 7 |
| `.cowork/04_implementation/tasks/TASK-103.md` (신규) | 전체 essence 결정 Q1~Q9 + 10단계 구현 계획 + 산출물 리스트 | TASK-103 Step 1 |
| `.cowork/04_implementation/task_registry.md` + `milestones/MS-004_Robot_Control_Enrichment.md` | TASK-103 제목 갱신 (Safety Degrade + Health Demand 구조 명시) | TASK-103 Step 1 |
| `core/probe-robot/src/motion.rs` | `shape_with_envelope(target, envelope, dt)` 신규. `shape()` 는 `shape_with_envelope(UNRESTRICTED)` delegate. accel cap = profile × envelope min, decel 은 profile 유지 (브레이크 무게), velocity_factor 가 target scale + max-speed clamp 이중 적용, 매 tick stale accel 상태 clamp, dead-zone `min` 을 effective `max` 로 clip (clamp_speed debug_assert 회피). `sanitize_accel_cap` / `sanitize_velocity_factor` 헬퍼. 17 신규 tests | TASK-103 Step 8 |
| `core/probe-robot/src/runtime.rs` | `tick_with_envelope(delta_ms, envelope)` 신규. `tick(delta_ms)` 는 UNRESTRICTED delegate. Navigating 분기의 `shaper.shape` → `shaper.shape_with_envelope`. Emergency/Critical short-circuit 은 envelope 과 독립 (early-return 보존). 5 신규 tests | TASK-103 Step 8 |
| `core/probe-runtime/src/control_thread.rs` | `spawn(...)` 시그니처에 `health_state: SharedHealthState` 파라미터 추가. `control_loop` 가 매 tick `health_state.envelope()` 읽어 `runtime.tick_with_envelope` 에 전달. 기존 spawn 테스트 3건 업데이트 + `envelope_flows_into_control_loop` smoke test (FULL_STOP envelope → PositionUpdated.velocity=0). control_loop 섹션 넘버 4~7 → 5~8 정리 | TASK-103 Step 8 |
| `core/probe-runtime/src/process.rs` | `RobotProcess::spawn` 이 `safety_handle.health_state.clone()` 을 `control_thread::spawn` 에 전달 | TASK-103 Step 8 |
| `core/probe-tests/src/safety_bms_integration.rs` (신규) | 4 cross-crate 통합 시나리오 (battery drain / charge stagnation / charge contactor Closed / ThermalRunaway). `SafetyTestRig` Drop 기반 shutdown/join 자동화, `wait_until` 폴링 (2ms × 200ms 예산), `ChargeProgressMonitor` 의 synthetic `timestamp_ms` now-source 를 활용해 5분 stagnation window 를 2 tick 재생, baseline `max_linear_accel` finite pin 으로 초기 UNRESTRICTED trap 해소. 10× flake-free. | TASK-103 Step 9 |
| `core/probe-tests/Cargo.toml` | `probe-device` + `probe-runtime` dev-dep 추가 (통합 시나리오가 `SafetyInputs` snapshot 채널 + `ChargeState`/`ContactorState`/`BmsProtectionFlags` enum 을 사용) | TASK-103 Step 9 |
| `core/probe-tests/src/lib.rs` | `safety_bms_integration` 모듈 등록 | TASK-103 Step 9 |
| `core/probe-device/src/types.rs` | 5x `# Errors` 섹션 추가 — `LaserScan2D/PointCloud3D/DepthImage/ScanData::validate` + `ImuData::validate_for_capabilities` | TASK-123C |
| `core/probe-device/src/sensor.rs` | `mounting_position_origin` 테스트에 `#[allow(clippy::float_cmp)]` + bit-exact sentinel RATIONALE | TASK-123C |
| `core/probe-math/src/transform.rs` | `Quaternion::new` 에 `#[allow(clippy::many_single_char_names)]` + Hamilton 관례 RATIONALE, `to_euler` 에 `#[allow(clippy::similar_names)]` + ZYX Euler 공식 관례 RATIONALE | TASK-123C |
| `core/probe-math/src/odometry.rs` | `inverse_odometry_zero_dt` 테스트에 `#[allow(clippy::float_cmp)]` + `if dt.abs() < DT_EPSILON { return (0.0,0.0,0.0); }` short-circuit sentinel RATIONALE | TASK-123C |
| `core/probe-robot/src/transform.rs` | `ancestors` 의 `const MAX_DEPTH` 를 let 위로 이동 (items_after_statements) | TASK-123D |
| `core/probe-robot/src/safety.rs` | `set_battery_thresholds` doc 에 `# Errors` 섹션 추가 + `speed_limit_none_no_restriction` test 에 pass-through sentinel `#[allow]` | TASK-123D |
| `core/probe-robot/src/kinematics.rs` | `impl ForwardKinematics for DoubleSteerFK::forward` 에 `#[allow(clippy::similar_names)]` + quadsteer 도메인 RATIONALE | TASK-123D |
| `core/probe-robot/src/motor.rs` | `compute_single_steer` 에 `#[allow(clippy::many_single_char_names)]` + bicycle-model IK RATIONALE, `max_steer_angle` 에 `#[allow(clippy::unused_self)]` + 향후 per-robot 확장 doc, 3개 readiness 테스트에 sentinel `#[allow]` + RATIONALE | TASK-123D |
| `core/probe-robot/src/motion.rs` | `shape_with_envelope` 에 `#[allow(clippy::too_many_lines)]` + 3축×2모드 pipeline RATIONALE, `min_speed_dead_zone` / `scurve_stop_resets_acceleration` / `sanitize_accel_cap_behaviour` / `sanitize_velocity_factor_behaviour` 4 tests 에 sentinel `#[allow]` + RATIONALE | TASK-123D |
| `core/probe-robot/src/envelope.rs` | `min_coerces_nan_inputs_to_zero` 테스트에 sentinel `#[allow]` + NaN fail-safe RATIONALE | TASK-123D |
| `core/probe-robot/src/runtime.rs` | battery drain 계산에 SAFETY + `#[allow(clippy::cast_precision_loss)]` (u64→f64, delta_ms bound), `config_builder` 테스트에 pass-through sentinel `#[allow]` | TASK-123D |
| `core/probe-robot/src/types.rs` | `world_to_grid` 에 `is_finite()` 가드 추가 + SAFETY + `#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]`, `grid_to_world` 에 SAFETY + `#[allow(clippy::cast_precision_loss, clippy::similar_names)]` + `gx_f/gy_f` 도메인 대응 RATIONALE, `velocity_command_zero` 테스트에 sentinel `#[allow]` | TASK-123D |
| `core/probe-robot/src/odometry.rs` | `curved_path_exact_integration` test literal cast SAFETY + `#[allow]`, `initial_position` / `reset_position` 2 tests 에 생성자/reset pass-through sentinel `#[allow]` + RATIONALE | TASK-123D |
| `core/probe-robot/src/path_follower.rs` | `advance_on_arrival` 에 `Waypoint::new` literal sentinel 블록 `#[allow]`, `differential_ignores_lateral` 에 architectural contract (differential → lateral `0.0`) 블록 `#[allow]` | TASK-123D |

---

## my_state.md 이관분 (#074 다이어트, 2026-07-01)

> lim8603 개인 상태 문서의 과거 세션 누적분. 원문 바이트 보존.

### 현재 담당 작업 — Done/Cancelled Task 상세 (원본 line 22~77, 원문 보존)

| Task ID | 제목 | 관련 Milestone | 상태 | 진행률 | 블로커 |
|---------|------|----------------|------|--------|--------|
| TASK-049 | Fleet Server 조립 (런타임 코어 + async Actor + planner/traffic 자동결선 + WebSocket/gRPC) | MS-005 | **Done (2026-06-30 #071, Sage Review Pass)** | 100% (코어/async/(d)per-hop/(c)WS·gRPC + 잔여5종 + `/code-review high` 5수정. SAC off 확정 후 클린 빌드 그린: default 44/serve 46, clippy 0. 4 RPC 타 마일스톤 unimplemented. 리뷰 노트 3건 저심각 이월→TASK-134/135) | 없음 |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | MS-005 | **Done (2026-06-30 #071, Review Pass)** | 100% (ADR-003 layer 2 MVP=Producer+Live Rewind seam. 포트 `probe-event-stream` + 어댑터 `probe-event-stream-redis`(XADD/XRANGE 캐시드 conn) + serve.rs 디커플링 publisher(bounded mpsc→XADD 베스트에포트) + bin REDIS_URL 게이트 + deploy redis. port 3/adapter 3(WSL 라이브 라운드트립 실측)/serve 47, clippy 0. `/code-review high` 4수정. 이월: 단조성 run-scoped key·final-drain·TimescaleDB/File SSOT 후속) | 없음 |
| TASK-104 | ChargerPort + WirelessChargerPort + 충전 스케줄링 | MS-005 | **Done (Part A/B/C/D #072)** | 100% (Part A `aa2836f` `ports/probe-charger`. Part B `00f1b53`(RSK-010 Closed) expected_interlock. Part C `9313e94`(RSK-012 Closed, ADR-005 Amd#4) max_regen_accel. **Part D #072: FleetCore 전용 에너지 정책** — charger 레지스트리+ChargeAssignment 상태머신(저SoC→reserve→dock→charge→SoC목표→release→복귀), 커널 ChargingStarted/Completed, sim charge 거동, `SimAdapter` battery 보고 버그수정. fleet_core+6/sim+1/event+2, clippy 0, 워크스페이스 0 failed, 예제 20%→100% 실측. 실드라이버(FINETECH/In2Power)는 후속) | 없음 |
| TASK-051 | Fleet Server E2E 테스트 | MS-005 | **Done (2026-06-30 #073, Sage Review Pass)** | 100% (`servers/fleet/tests/e2e.rs` 10종 — async(SimAdapter 실물리) 5 + sync(ScriptedPort) 5: 충전 사이클·미션 완주·미션+충전 동시·zone 경합·취소. 62 tests, clippy 0, fmt clean. **→ MS-005 종결**) | 없음 |
| TASK-123A | Clippy Drift Cleanup — Phase A (Policy & Convention) | MS-004 (Infra/Quality) | **Done** | 100% | 없음 |
| TASK-123B | Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass) | MS-004 (Infra/Quality) | **Done** | 100% (537→247) | 없음 |
| TASK-123C | Clippy Drift Cleanup — Phase C (probe-device + probe-math) | MS-004 (Infra/Quality) | **Done** | 100% (13→0) | 없음 |
| TASK-123D | Clippy Drift Cleanup — Phase D (probe-robot) | MS-004 (Infra/Quality) | **Done** | 100% (이 세션 내 완료, 54→0) | 없음 |
| TASK-123E | Clippy Drift Cleanup — Phase E (probe-localization-reflector + probe-perception-traversal-grid) | MS-004 (Infra/Quality) | **Done** | 100% (43 → 0, 1162 tests 유지) | 없음 |
| TASK-123F | Clippy Drift Cleanup — Phase F (probe-navigation-hierarchical-mppi + probe-runtime) | MS-004 (Infra/Quality) | **Done** | 100% (79 → 0, 1162 tests 유지) | 없음 |
| TASK-123G | Clippy Drift Cleanup — Phase G (probe-tests + vda5050 + adapter + adapter-sim + event + filter) | MS-004 (Infra/Quality) | **Done** | 100% (30 → 0, 10 files +77/-0, 1162 tests 유지, approx 5차 연기 최종) | 없음 |
| TASK-123H | Clippy Drift Cleanup — Phase H (Over-allow Audit + Final Verification + CI `-D warnings` Gate) | MS-004 (Infra/Quality) | **Done** | 100% (101 `#[allow]` 전수 감사 → 14건 실제 조치, Appendix C.8 Verified at `55fa969`, 시리즈 종결) | 없음 |
| TASK-100 | probe-system (OS 모니터링 유틸: 정규화 지표, sysinfo 래핑) | MS-004 (Phase 5) | **Done** | 100% (6 files +~900 LOC, 27 신규 tests, workspace 1189 tests, clippy 0, mid-session redesign — Q7 플랫폼 정규화) | 없음 |
| TASK-124 | probe-system I/O saturation (Linux PSI + Windows PDH) | MS-004 (Phase 5) | **Done** | 100% (io_backend.rs ~300 LOC, +3~6 tests, workspace 1192 tests, clippy 0, unsafe_code 예외 Appendix C.9 선례) | 없음 |
| TASK-125 | Thermal Safety Grade 독립 경로 (RSK-009) — ADR-005 Amendment #3 수반 | MS-004 (Phase 5) | **Done** | 100% (단일 세션 #048, Phase A~E 전량 완료, RSK-009 Closed, TASK-103 RV-103-01 Resolved, workspace 1209 tests, clippy 0) | 없음 |
| TASK-103R | Safety Integration Test Scenarios 확장 (recovery / multi-axis mix / BatteryStateBlocksMotion release / Critical→Emergency 이행) | MS-004 (Phase 5) | **Done (2026-04-23 #049)** | 100% (단일 세션 A → C → D 완료, RV-103-06 Resolved, workspace 1209 → 1213 tests, clippy 0, fmt clean. S-6/S-7/S-8/S-9 4 신규 + `converge_to` helper 승격 + scenario 5 refactor, Q3 (b) 현 ServiceDemand 우선순위 유지로 code 수정 없음) | 없음 |
| TASK-089B | BrakePort + power-logic 옵션 (Off-브레이크 / On-브레이크 fail-safe semantic) — MS-010 Phase 1 Layer 1 | MS-010 (Phase 1) | **Done (2026-04-24 #050)** | 100% (단일 세션 A→B→C 완료. `core/probe-device/src/brake/{mod,types,port,stub}.rs` 4 files + lib.rs + error.rs 4 variants. StubBrake + StubBrakeNone. workspace 1213 → 1247 tests (+34), clippy 0 warnings, fmt clean. 소비자는 의미 기반 명령만, driver 가 power-wiring 내부 처리) | 없음 |
| TASK-081A | DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / BrakePort 3종 통합) — MS-010 Phase 1 | MS-010 (Phase 1) | **Done (2026-04-24 #051)** | 100% (단일 세션 A→B→C 완료. `core/probe-device/src/device_info.rs` 신규 + 3 Port supertrait 전환 + 4 Stub impl 분리. workspace 1247 → 1255 tests (+8), clippy 0 warnings, fmt clean. edition 2024 trait upcasting 활용, 호출처 touch 0) | 없음 |
| TASK-081C | Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 — MS-010 Phase 1 | MS-010 (Phase 1) | **Done (2026-04-24 #052)** | 100% (단일 세션 A→B→C 완료. scanner/ + imu/ 8 신규 + types.rs 754→210 축소 + sensor.rs 1252 lines 삭제. 5 Port `: DeviceInfo` 통일 완성. workspace 1255 → 1256 tests (+1), clippy 0, fmt clean. 호출처 touch 1줄) | 없음 |
| TASK-081B | VisionPort + IoMapPort 신규 정의 — MS-010 Phase 1 | MS-010 (Phase 1) | **Done (2026-04-24 #053)** | 100% (단일 세션 A→B→C 완료. vision/ + iomap/ 각 4-파일 slot 모듈 8 신규 + Point3D/CameraIntrinsics `crate::types` 승격 + error.rs 3 variants. VisionFrame 3 variants / IoMap HashMap. 7 Port `: DeviceInfo` 통일 완성. workspace 1256 → 1310 tests (+54), clippy 0, fmt clean. 호출처 touch 0) | 없음 |
| TASK-107 | Layer 1: Protective Stop/Power 행동 포트 (ProtectiveStopPort, PowerStatePort) — MS-010 Phase 1 | MS-010 (Phase 1) | **Done (2026-04-25 #055)** | 100% (단일 세션 A→B→C 완료. protective_stop/ + power_state/ 각 4-파일 slot 모듈 8 신규. Telemetry frame 미적용 (행동 요약 포트). SafetyZone 4 variants (HW/SW/Warning/Custom, Ord derive). 9 Port `: DeviceInfo` 통일. workspace 1310 → 1355 tests (+45), clippy 0, fmt clean. 호출처 touch 0. Human 리뷰 승인) | 없음 |
| TASK-108 | Layer 1: Operational 행동 포트 (IdentificationPort, IndicatorPort, PositionFeedbackPort) — MS-010 Phase 1 | MS-010 (Phase 1) | **Done (2026-04-25 #055)** | 100% (단일 세션. identification/ + indicator/ + position_feedback/ 각 4-파일 12 신규. IndicatorPort = 유일한 출력 포트. ADR-012 Layer 1 5종 완성. 12 Port DeviceInfo 통일. workspace 1355 → 1397 tests (+42), clippy 0, fmt clean. Human 리뷰 승인) | 없음 |
| TASK-082 | SensorUpdateTask + DeviceManager (Connectable lifecycle) — MS-010 Phase 1 인프라 | MS-010 (Phase 1) | **Done (2026-06-16 #063)** | 100% (착수 #055, 구현+리뷰 #056, Phase D 종결 #063. `device_task.rs` + `device_manager.rs` 신규 + DeviceDriver/Connectable trait + 이중 카운터 + auto_connect + RobotProcess 통합. workspace → 1432 tests (+24), clippy 0. #063 에서 그린 재확인 후 docs sync) | 없음 |
| TASK-083 | JoystickThread RT 스레드 (10ms 전용) + JoystickPort — MS-010 Phase 1 | MS-010 (Phase 1) | **Done (2026-06-16 #063)** | 100% (단일 세션 A→B→C→D. joystick/ 4-파일 slot(13번째 포트) + joystick_thread.rs 전용 std::thread staleness/deadman fail-safe→NEUTRAL + RobotProcess attach_joystick. workspace 1432 → 1455 tests (+23), clippy 0, fmt clean. Essence Q1~Q7 Human 승인) | 없음 |
| TASK-131 | JoyAxes amendment — 차량 의미축 → 원시 게임패드 축 (ADR-018 ①) | MS-010 | **Done (2026-06-16 #063)** | 100% (JoystickState 원시축 + button 표준 인덱스 모듈, 전 참조 갱신, fail-safe 불변. clippy 0) | 없음 |
| TASK-132 | probe-device-gamepad 드라이버 (gilrs, ADR-018 ②) | MS-010 | **Done (2026-06-16 #063)** | 100% (신규 크레이트, gilrs 0.11, Gilrs !Sync→Mutex, GamepadReader 순수 매핑 7 tests, deadman=enable 버튼) | 없음 |
| TASK-133 | TeleopBinding — 모델별 입력 바인딩 프로파일 (ADR-018 ③ +Amendment) | MS-010 | **Done (2026-06-16 #063)** | 100% (teleop.rs. **2-모드 안전 게이팅**: drive=`L1 && !R1`/attachment=`R1` 상호배타 hold-to-run + TeleopInterlock veto(구체조건 Phase2). yaw invert. ISO 3691-4/12100 근거. 8 tests) | 없음 |
| TASK-084 | Attachment Ports (AttachmentPort + Lift/Conveyor/Gripper/Manipulator + AttachmentState) — MS-010 Phase 2 | MS-010 (Phase 2) | **Done (2026-06-16 #063)** | 100% (D2=신규 `ports/probe-attachment`. 4 포트+Stub+AttachmentState/ControlMode. `AttachmentInterlock`(probe-runtime)로 ADR-018 인터록 규칙 완성. workspace 1490 tests, clippy 0. Human 승인 D2+GripperPort) | 없음 |
| TASK-109 | ValveControllerPort (유압 비례 밸브, Layer 2 actuator) — MS-010 Phase 2 | MS-010 (Phase 2) | **Done (2026-06-16 #063)** | 100% (`probe-attachment/valve.rs`. ValveControllerPort: DeviceInfo(setpoint + current/pressure 피드백) + Capability + Stub. Layer 2(AttachmentPort 아님). HAWE 비례 밸브 대조. 6 tests, workspace 1496) | 없음 |
| TASK-085 | ControlRuntime\<T\> 일반화 (제네릭 골격 + AttachmentProfile 서브런타임) — MS-010 Phase 2 | MS-010 (Phase 2) | **Done (2026-06-24 #064)** | 100% (단일 세션 A→B→C→D. `control_runtime.rs`(`ControlRuntime<P>`+`RuntimeMode` fail-safe 골격) + `attachment_runtime.rs`(`AttachmentProfile`/`DirectActuator` seam/`LiftActuator`/`AttachmentRuntime`, **tokio task**) + RobotProcess `attach_attachment_runtime`. ControlProfile 최소 유지(ADR-014), mobile 통합·Manipulator 는 MS-009. workspace 1496 → 1512 (+16), clippy 0, fmt clean) | 없음 |
| TASK-087 | 가상 디바이스 (리치 행동, 카테고리별) — MS-010 Phase 3 | MS-010 (Phase 3) | **Done (2026-06-24 #064)** | 100% (카테고리별 분리(Human 검토): `attachments/probe-attachment-lift-virtual`(VirtualLift 시간적분, Active→Holding) + `bms/probe-device-bms-virtual`(VirtualBattery SoC 드레인). 명명 `probe-{slot}-{type}-virtual`, §3.2 규약. ADR-017. 12 tests, clippy 0) | 없음 |
| TASK-086 | DeviceFactory + AlgoFactory (ModelConfig.toml → 동적 조립) — MS-010 Phase 3 | MS-010 (Phase 3) | **Done (2026-06-24 #064)** | 100% (`core/probe-runtime/config.rs` ModelConfig serde 스키마(plugin 무의존, teleop 재사용) + `servers/robot/factory.rs` 구체 레지스트리(feature-gate, UnknownKind/FeatureDisabled). 계층 core⊄plugins. config 4 + factory 5 tests) | 없음 |
| TASK-088 | Robot Server 단일 바이너리 조립 (servers/robot + feature flag) — MS-010 Phase 3 | MS-010 (Phase 3) | **Done (2026-06-24 #064)** | 100% (`servers/robot` #[tokio::main]: toml→Factory→RobotProcess→가상 디바이스/리프트→Initialize+LiftUp 데모(Active→Holding)→shutdown. feature default=[reflector,virtual]. #061 thin slice 대체. workspace 1512 → 1533 (+21), 실행 검증) | 없음 |
| TASK-103S | Safety Integration — Brake Binding (SafetyThread 내부 결선) — MS-010 | MS-010 | **Done (2026-06-24 #065)** | 100% (`core/probe-runtime/brake_binding.rs` 신규. one-way override(Engaged only) + engage_demanded=estop‖is_full_stop + 고장 에스컬레이션(ENGAGE_TIMEOUT→Critical/기타→Danger 피드포워드) + panic·종료 safe-rest. RobotProcessConfig with_brake. Essence: SafetyThread 내부. brake_binding 13 + safety 2 tests) | 없음 |
| TASK-089 | RecordingTask(InfluxDB) + MaintenanceTask(SQLite) + DeviceInfo maintenance() — MS-010 | MS-010 | **Done (2026-06-24 #065)** | 100% (DeviceInfo maintenance()/MaintenanceCounters + `ports/probe-recording`(RecordingSink/MaintenanceStore async-trait + Memory stubs) + runtime recording.rs/maintenance.rs(tokio best-effort) + 실드라이버 `plugins/adapters/recording/probe-recording-influxdb`(line-protocol+reqwest 무TLS, mock 서버) · `plugins/adapters/maintenance/probe-maintenance-sqlite`(rusqlite bundled). VS2026 C++ 툴체인으로 빌드. clippy 0) | 없음 |
| TASK-110 | MS-010 통합 테스트 (Device/Attachment/Factory 전체 플로우) — MS-010 | MS-010 | **Done (2026-06-24 #065)** | 100% (`core/probe-tests/ms010_device_attachment.rs` — VirtualBattery+VirtualLift+Brake+Recording+Maintenance(실 SqliteStore) 1 RobotProcess end-to-end. LiftUp→Holding·brake safe-rest·recording 캡처·sqlite 영속) | 없음 |
| TASK-127A | 긴급 스프린트 — Deferred Decision Audit | MS-004 (Infra/Quality) | Done (2026-04-25 #058) | 100% (`deferred_decisions_inventory.md` 6 entries 보존, TASK-128 룰북 결정 시 재참고) | 없음 |
| TASK-127B | 긴급 스프린트 — Deferred Decision Resolution | MS-004 (Infra/Quality) | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | B0/B1/B4 산출물 보존 (Rule 1+2, TASK-081D stale 정리, slot_common 메모리). B2/B3/B5 미실행 | TASK-128 룰북 |
| TASK-127C | 긴급 스프린트 — Device Crate Architecture Hard Reset | MS-010 | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 4단 동치 예외 정책이 룰북 결정 항목 | TASK-128 룰북 |
| TASK-127D | 긴급 스프린트 마무리 — TASK-086 DeviceFactory | MS-010 (Phase 3) | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 룰북 확정 후 MS-010 Phase 3 재계획 시 재정의 | TASK-128 룰북 |
| **TASK-128** | **Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)** | 전 milestone | **Done (#062, Human Review Pass)** | ADR-016 Accepted + 슬라이스 검증 + 6 ports 이주 + plugins 3종 + ADR hard reset + fleet-interface rename + 보류 milestone 문서 정합화(#062). 잔여 22 크레이트 이주는 E2 per-MS | 없음 |
| TASK-014 | PostgreSQL 스키마 마이그레이션 (data_model §2) | MS-003 | **Done (2026-06-25 #067)** | 100% (`servers/solution` 신설 + sqlx migrations 0001~0014 14테이블 + `migrate` 바이너리. 데이터티어 `deploy/` compose(PG+Influx+Grafana) 선행. 실 PG 적용·검증, 단위 3 tests, clippy 0) | 없음 |
| TASK-015 | REST API 기준정보 CRUD | MS-003 | **Done (2026-06-25 #067)** | 100% (Axum + sqlx 런타임쿼리. 기준정보 6종(robot_models/robot_instances/equipments/payloads/payload_instances/layouts) + ApiError(404/409/422/500) + `serve` 바이너리. 통합 4 tests(실 DB 게이트). 라이브 HTTP 스모크) | 없음 |
| TASK-016 | 솔루션 라이프사이클 + Promotion Gate | MS-003 | **Done (2026-06-25 #067)** | 100% (solutions 상태머신 Created→Running(Sim/Live)→Stopped + start/stop/profile 전이, BR-SOL-01/02 가드 + LIVE 게이트 게이팅. promotion_gates(통과=4체크∨force, BR-SOL-03). 삭제 시 게이트 트랜잭션 동반제거. 통합 3 tests, clippy 0) | 없음 |
| TASK-017 | OTA API (업로드 + Ed25519 서명검증 + 배포) | MS-003 | **Done (2026-06-25 #068)** | 100% (`entities/sw_packages.rs` multipart 업로드 + Ed25519 서명검증(BR-SOL-04 실패 즉시 422) + SHA-256 + 로컬 storage_root 저장 + list/get/delete + `POST /deploy`(파일 재검증 해시+서명+호환성, S-SOL-05 1~3). `config.rs` OtaConfig(env). 에이전트 rollout(S-SOL-05 4~6)은 MS-008. 단위 7 + 통합 10(ota 3 포함). clippy 0, fmt clean) | 없음 |
| TASK-018 | World Pack 생성 파이프라인 | MS-003 | **Done (2026-06-25 #068)** | 100% (`entities/world_packs.rs` — `POST /layouts/{id}/world-packs`: layout확인(404) → IR 정규화 → `probe-world::WorldModel::from_json` 검증(422) → `WorldPack::compute_hash`(시스템 공용 결정적, 재현성) → INSERT(201). list/get. 불변 BR-SOL-07(동일내용=409, update/delete 없음). probe-world 재사용. 통합 3) | 없음 |
| TASK-019 | Solution Server E2E 테스트 | MS-003 | **Done (2026-06-25 #068)** | 100% (`tests/e2e.rs` `full_solution_lifecycle_flow` — layout→World Pack→robot_model→solution(LIVE)→게이트없이 start 422→gate 통과→Running(Live)→stop→OTA 업로드+deploy→teardown. 교차-엔티티 통합. **MS-003 종결 6/6**) | 없음 |
| TASK-044 | probe-orchestrator (Mission, Task DAG, Order — fleet 도메인) | MS-005 | **Done (2026-06-25 #069)** | 100% (ADR-015 §8 Amendment: `core/probe-fleet`→`servers/fleet`. `servers/fleet`(`probe-fleet-server`) lib: ids 3 newtype + Task/TaskState 가드전이·TaskDag 비순환 smart constructor(Kahn topo·ready_tasks·roots) + Mission/MissionState(is_completable) + Order/OrderState/Source/Spec. Rich 도메인, `to_task_spec()` 포트변환, 이벤트는 커널 probe-event 재사용. Essence 3결정 Human 승인(범위 Mission/Task/Order만·Rich·단일크레이트). 26 tests, clippy 0, fmt clean) | 없음 |
| TASK-045 | Plugin Port Trait (Scheduler, Planner, Traffic) | MS-005 | **Done (2026-06-25 #069)** | 100% (`ports/probe-orchestration` 단일 크레이트 R4: SchedulerPort/PlannerPort/TrafficPort. 경계=Uuid(선례), Capabilities 재사용, seam-first 최소 컨텍스트, object-safe Box<dyn> 검증. Essence 3결정 Human 승인(단일크레이트·Required 3종·최소 seam). 구현은 plugins/strategies/orchestration/. 5 tests, clippy 0, fmt clean) | 없음 |
| TASK-046 | probe-scheduler-greedy (TaskAllocation 참조구현) | MS-005 | **Done (2026-06-25 #069)** | 100% (`plugins/strategies/orchestration/probe-scheduler-greedy`. `GreedyScheduler` first-fit: Capability 전부 매칭+available 첫 로봇, 로봇당 tick 1개, 결정적(BR-004 입력순서). cost/nearest 는 위치 컨텍스트 확장 후. README 단일 ports/probe-orchestration 정정. 5 tests, clippy 0, fmt clean) | 없음 |
| TASK-047 | probe-router-astar (PathPlanning 참조구현) | MS-005 | **Done (2026-06-25 #069)** | 100% (`plugins/strategies/orchestration/probe-router-astar`. `AstarRouter` 얇은 어댑터 — `probe-world::RouteGraph::shortest_path` 커널 A* 재사용, PlannerPort 구현, PathResult→ExecutionPlan waypoints + WorldError→PlanError 매핑. A* 재구현 안 함(세계 IR 일관성). graph 생성자 주입. 4 tests, clippy 0, fmt clean) | 없음 |
| TASK-048 | probe-traffic-basic (TrafficManagement 참조구현) | MS-005 | **Done (2026-06-25 #069)** | 100% (`plugins/strategies/orchestration/probe-traffic-basic`. `BasicTrafficManager` 1구역 1로봇: 재진입 Grant/빈 구역 Grant+틱예약/타로봇 Wait. 포트 seam 확장: TrafficContext에 occupancy(서버 매 틱 계산) → 순수함수. 결정적. Essence: occupancy 필드 추가(Human 승인). 6 tests, clippy 0, fmt clean) | 없음 |
| TASK-049 | Fleet Server 조립 (Dual-Loop + Actor + plugin 결선 + WebSocket) | MS-005 | **In Progress (코어 슬라이스 Done 2026-06-25 #069)** | 런타임 코어(Human 승인 MVP=수직슬라이스): `servers/fleet` health/snapshot/session/supervisor/server. FleetServer.tick = Dual-Loop 틱(Reconcile→Gather→allocate→Dispatch→complete→EventLog), RobotSession(포트 소유·reconcile), Supervisor(circuit breaker), RSK-011 RobotHealthSnapshot 원자 스왑, 3 plugin Box<dyn> 결선. 38 tests, clippy 0, fmt clean. 잔여: tokio Actor/async run-loop·Fast Path·WebSocket/gRPC·planner/traffic tick 자동결선·bin 데모 | 없음 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | **Planned** | ADR-017 신설 | TASK-052/087/016 |
| TASK-130 | probe-adapter-sim → 테스트 stub de-sim | MS-006 | **In Progress** | 크레이트 rename Done(#061), struct명 de-sim + 거취 잔여 | TASK-129 |

### 오늘의 세션 Intent — #001~#067 (원본 line 85~142, 원문 보존)

| 세션 | 날짜 | 세션 Intent | 대상 Milestone | 대상 Task | 결과 |
|------|------|------------|----------------|-----------|------|
| #001 | 2026-03-30 | Probe 프로젝트 착수, DEFINE 단계 진입 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #002 | 2026-03-30 | INT-003~007 상세 등록, 전체 Approved, 도메인 이관, deliverable_plan, 팀 구성 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #003 | 2026-03-31 | ADR 2건, requirement_spec, functional_spec, tech_stack 확정 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #004 | 2026-03-31 | Gate 2 점검, risk_register 8건, user_story 9건, Design Phase 진입 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #005 | 2026-04-01 | Git 브랜치 전략, domain_model v1.1 작성·리뷰, 용어 일괄 반영 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #006 | 2026-04-02 | interface_contract.md v1.0 작성 (gRPC/MQTT/REST/WebSocket/WASM 계약) | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #007 | 2026-04-03 | ADR-003 + data_model v1.0 + ui_spec v1.0 + front-end-design 분석 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #008 | 2026-04-04 | ui_spec 리뷰, Storybook 세팅, Gate 3 통과, Build Phase 전환 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #009 | 2026-04-04 | TASK-001~005 (workspace, proto, world, event, clock) | MS-001 | TASK-001~005 | 완료 |
| #010 | 2026-04-04 | TASK-006~008 (WASM, 단위 테스트, 통합 테스트) — MS-001 완료 | MS-001 | TASK-006~008 | 완료 |
| #011 | 2026-04-04 | TASK-009~013 (adapter, sim, robot, vda5050, 통합 테스트) — MS-002 완료 | MS-002 | TASK-009~013 | 완료 |
| #012 | 2026-04-04 | 로봇 제어 도메인 심층 분석, MS-004 삽입, MS/TASK 리넘버링 | MS-004 준비 | 도메인 분석 | 완료 |
| #013 | 2026-04-05 | TASK-020~025 (FK/IK 4타입, probe-math, DriveProfile) — MS-004 Phase 1+2 | MS-004 | TASK-020~025 | 완료 |
| #014 | 2026-04-05 | TASK-026 비대칭 가감속 + 도착 감속 | MS-004 | TASK-026 | 완료 |
| #015 | 2026-04-06 | TASK-028 프로세스 아키텍처 | MS-004 | TASK-028 | 완료 |
| #016 | 2026-04-06 | ADR-006 커버리지 검사 + GAP 10건 해소 | MS-004~011 | 문서 보강 | 완료 |
| #017 | 2026-04-07 | TASK-030/030A/031 + ADR-007/008/009 + docs/algorithms/ | MS-004 | TASK-030~031 | 완료 |
| #018 | 2026-04-08 | TASK-032 리서치 + DWA→MPPI 전환 + ADR-010 | MS-004 | TASK-032 | 완료 |
| #019 | 2026-04-08 | TASK-034 센서 인터페이스 trait + probe-device 신설 | MS-004 | TASK-034 | 완료 |
| #020 | 2026-04-09 | TASK-035/036/038 반사판 로컬라이제이션 + 퓨전 + TransformTree | MS-004 | TASK-035/036/038 | 완료 |
| #021 | 2026-04-10 | ADR-013 Plugin Architecture & Directory Layout (Phase 1) | MS-004 | ADR-013 | 완료 |
| #023 | 2026-04-13 | ADR-015 Fleet Server Internal Architecture 확정 (Dual-Loop, Robot Session Actor, Host/Client) |
| #022 | 2026-04-12 | ADR 회고 + 명칭/구조 정합성 개선 (HMI, builtins, HostInterface, HostSim) | 공통 | 공통 | 완료 |
| #023 | 2026-04-13 | ADR-015 Fleet Server Internal Architecture 확정 | MS-005 | ADR-015 | 완료 |
| #025 | 2026-04-15 | 도메인 3크레이트 코드 리뷰 + core 리네이밍 | MS-004 | 리뷰/리팩토링 | 완료 |
| #026 | 2026-04-16 | 루트 구조 개선 — plugins/ 도입 + 경고 정리, navigation 코드 리뷰 31건 | 공통, MS-004 | 리팩토링/리뷰 | 완료 |
| #026 | 2026-04-16 | 루트 구조 개선 — plugins/ 도입 + 경고 정리 | 공통 | ADR-013 amend | 완료 |
| #027 | 2026-04-16 | navigation 크레이트 리네이밍 + 코드 리뷰 31건 수정 | MS-004 | 리뷰/리팩토링 | 완료 |
| #028 | 2026-04-16 | fleet-planners→routers 리네이밍 + localization/perception 코드 리뷰 39건 | 공통, MS-004 | 리뷰/리팩토링 | 완료 |
| #029 | 2026-04-18 | 5 core 크레이트 코드 리뷰 32건 + kinematics 부호 버그 1건 = 33건 / 847 tests | 공통, MS-004 | 리뷰/리팩토링 | 완료 |
| #030 | 2026-04-18 | clippy 잔여 4건 cleanup + TASK-101 (BmsPort) 완성 + ADR-013 Amendment 2026-04-18 | MS-004 | clippy + TASK-101 | 완료 |
| #031 | 2026-04-18 | TASK-102 (ContactorPort) 완성 — 본질 결정 5건 + Phase A~F 체계 + Fault trap + is_conducting/is_controllably_closed 분리, 988 tests | MS-004 | TASK-102 | 완료 |
| #032 | 2026-04-18 | TASK-103 본질 결정 Q1~Q9 승인 + Step 1~5/10 구현 (BmsTelemetry DCL/CCL + snapshot/health/envelope/mapping + PowerEnvelope + ChargeProgressMonitor, +94 tests → 1082) | MS-004 | TASK-103 | 중단 (Step 6~10 이월) |
| #033 | 2026-04-18 | TASK-103 Step 6 완료 — SafetyMonitor 리팩터 (`check(&BatteryStatus, &ContactorBankStatus, estop_active)`) + SocBand hysteresis + worst-wins 집계 + runtime/safety_thread 연동 + power_envelope clippy 4건 cleanup, +16 tests → 1098 | MS-004 | TASK-103 | 진행 중 (Step 7~10 이월) |
| #034 | 2026-04-18 | TASK-103 Step 7 완료 — Step 6 이월 리스크 1/3/5 해결 + SafetyInputs `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` snapshot + SharedHealthState 신설 (envelope + demand) + HealthDemand::from_signals 3축 매핑 + safety_thread 에 SafetyMonitor + PowerEnvelope + ChargeProgressMonitor 3 monitor 통합 + BatteryStatus doc 멀티팩 확장 여지 명시, +37 tests → 1135 | MS-004 | TASK-103 | 진행 중 (Step 8~10 이월) |
| #035 | 2026-04-18 | TASK-103 Step 8 완료 — VelocityShaper dynamic cap 결선: `shape_with_envelope(target, envelope, dt)` + `shape()` UNRESTRICTED delegate, `RobotRuntime::tick_with_envelope` + `tick()` delegate, `control_thread::spawn` 에 `SharedHealthState` 파라미터 + 매 tick `envelope()` → `tick_with_envelope`, `RobotProcess` 가 `health_state.clone()` 연결, envelope_flows_into_control_loop smoke test. 추가 발견: 브레이크 power-logic (off/on) 미모델링 → MS-010 `TASK-089B` 후보, +23 tests → 1158 | MS-004 | TASK-103 | 진행 중 (Step 9~10 이월) |
| #036 | 2026-04-18 | TASK-103 Step 9 완료 — probe-tests 통합 시나리오 4건 (`safety_bms_integration.rs` 신규). `SafetyTestRig` Drop 기반 shutdown/join 자동화, `wait_until` 2ms × 200ms 폴링, synthetic `timestamp_ms=0→300_000` 으로 5분 stagnation window 를 2 tick 재생 (config 축소 불필요), initial `MotionEnvelope::UNRESTRICTED` trap 을 baseline wait 의 finite nominal pin 으로 해소. 4 scenarios: battery drain ladder / charge stagnation / charge contactor Closed interlock / ThermalRunaway routing. `probe-tests/Cargo.toml` 에 `probe-device` + `probe-runtime` 의존성 추가. 10× flake-free. 추가 발견: Rust/clippy 1.94.0 업그레이드로 기존 파일 ~70건 drift → `TASK-clippy-drift-1.94` 후보. +4 tests → 1162 | MS-004 | TASK-103 | 진행 중 (Step 10 만 잔여) |
| #037 | 2026-04-18 | **TASK-103 Done (Human Review 승인)**. 단일 세션에 3작업 병행 — (a) Step 10 문서 동기화 (Phase I ✅, TASK-101 Amendment, ADR-005 #2), (b) Review Findings 관리 체계 도입 (Option C 하이브리드, RV-103-01~09, RSK-009/010/011 승격, RV-103-07/-08/-09 Resolved, knowledge_base 3 entries), (c) 6-섹션 Human Review Pass → Done 전환. TASK-103R 분리 (RV-103-06), ADR-005 Amendment #3 단기 착수 확정. close-out 사이클 패턴 확립. 1162 tests 유지 | MS-004 | TASK-103 | **Done** |
| #038 | 2026-04-20 | **TASK-123A 착수 + 완료** — Clippy Drift Cleanup 시리즈 Phase A (Policy & Convention). 가칭 `TASK-clippy-drift-1.94` 를 정식 네이밍 규약 (TASK-번호{Phase letter}) 에 따라 **TASK-123A~H 8-Phase 시리즈** 로 재편. Scope 재확인: 메모리 "~70건 drift" 는 1.94 신규 lint 부분집합, 추정 전체 = **~400건 (14 크레이트, `pedantic="warn"` 이 TASK-001 부터 누적)**. Essence Q1~Q7 Human 승인 (Hybrid 전략 / No ADR / min scope `#[allow]` / mandatory rationale / `approx` crate for test float_cmp / SAFETY-style cast comments / tests 포함). 산출물: (1) `coding_convention.md` Appendix C (Clippy Policy + `#[allow]` Convention + Lint Triage Matrix, C.1~C.8) (2) `tasks/TASK-123A.md` full + TASK-123B~H.md stubs (3) `task_registry.md` MS-004 Infra/Quality 서브섹션 + 8 rows (4) `MS-004` milestone Infra/Quality 섹션 (5) project_state / my_state / 세션 로그 sync. **테스트 델타 0 (문서 + task 등록 only)**. | MS-004 Infra/Quality | TASK-123A | **Done (Phase A)** |
| #039 | 2026-04-20 | **TASK-123B Done** — Workspace Auto-fix Pass. baseline 실측 **537 warnings** (TASK-123A 추정 ~400 대비 +137, 대부분 robot/navigation/runtime 3 크레이트 집중). `cargo clippy --fix --workspace --allow-dirty --all-targets` + `cargo fmt --all` 일괄. **39 files +374/-384**. Post: **247 warnings** (-290, -54%, 성공기준 ≥200 초과). 회귀 0 (1162 passed / 0 failed / 2 ignored). Policy 점검 통과 — `#[allow]`/`#![allow]` 신규 0, 신규 `as` cast 0. 변환된 주요 lint: doc_markdown / uninlined_format_args / cast_lossless / single_match_else (→if let else, semantic 등가) / manual_midpoint / range_plus_one / cloned_instead_of_copied / bool_to_int_with_if / #[must_use] / trait impl `&str`→`&'static str`. Phase C~G 입력용 per-crate 잔여 집계표 `tasks/TASK-123B.md` 에 기록 (robot 54 / navigation 40 / runtime 45 / device 7 / tests 9 / perception 25 / localization 17 / math 6 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 / profile 0). Commits: `c3b3a42` (refactor) + docs sync. 다음: TASK-123C (device + math, `approx` 첫 도입) | MS-004 Infra/Quality | TASK-123B | **Done (Phase B)** |
| #040 | 2026-04-20 | **TASK-123C Done** — Phase C (probe-device + probe-math). 13 warnings → 0 (device 7 + math 6). **4 files +63/-5**. probe-device: 5x `missing_errors_doc` 를 `# Errors` 섹션 추가로 해결 + 2x `float_cmp` 는 `MountingPosition::ORIGIN` bit-exact sentinel `#[allow]` + RATIONALE. probe-math: `many_single_char_names` (Quaternion `w,x,y,z`) + `similar_names` 2건 (`sinr_cosp/siny_cosp`, `cosr_cosp/cosy_cosp` Euler ZYX 관례) + `float_cmp` 3건 (`inverse_odometry_exact` dt=0 short-circuit sentinel) 모두 `#[allow]` + RATIONALE. **approx 크레이트 도입 연기 결정** — 계획서의 "첫 도입 예상" 은 실제 triage 결과 모두 bit-exact sentinel 로 판명되어 Appendix C.3 상 `#[allow]` 가 올바름. 첫 non-sentinel 비교 지점 (Phase D~G 중) 으로 도입 연기. 1162 tests 유지 (0 failed). knowledge_base 인사이트 #5 승격 (float_cmp bit-exact vs. tolerance 분기 규약). 대화 규칙 피드백 수용 — 한국어 존댓말 대화체 메모리 저장 (`feedback_tone_formal_korean.md`). 다음: TASK-123D (probe-robot 54) | MS-004 Infra/Quality | TASK-123C | **Done (Phase C)** |
| #047 | 2026-04-22 | **TASK-124 Done — probe-system I/O saturation 실구현**. TASK-100 Q7 redesign 에서 이월된 `IoIndicators::saturation` 공백을 정식 TASK 로 승격 후 완료. `io_backend.rs` 신규 (~300 LOC): `IoBackend` + `IoBackendImpl` enum 3 variant (Linux `Psi` / Windows `Pdh` / `Unsupported`). Linux `/proc/pressure/io` `some avg10` 파서 (6 unit tests). Windows PDH `\PhysicalDisk(_Total)\% Disk Time` 쿼리 (Open → AddEnglishCounter → warmup Collect → Collect+FormattedValue 루프 + Drop::PdhCloseQuery). `windows = "0.62"` target-gated dep. **workspace `unsafe_code="forbid"` 예외 처리**: probe-system Cargo.toml `[lints]` workspace 상속 해제 + `unsafe_code="deny"` + FFI 모듈만 `#[allow]` (Appendix C.9 proto 선례 재사용). clippy `borrow_as_ptr` 2건 `&raw mut _` 변환. probe-system 27 → **30 tests** (+3 Win / +6 Linux PSI parser cfg-gated). workspace 1189 → **1192 tests**. clippy 0 warnings 유지 | MS-004 Phase 5 | TASK-124 | **Done** |
| #047 | 2026-04-22 | **TASK-100 Done (mid-session redesign 포함)** — `core/probe-system/` 신규. **1차 구현 → Human 지적 → 2차 재설계**. (1차) raw `LoadAverage { one, five, fifteen }` 필드 포함 19 tests. (Human 지적) "소비자가 플랫폼 분기 = 추상화 실패, Agent 의 본질 역할이 이런 정규화 아닌가?" — 초기안 전면 폐기. (2차 재설계) 소비자 질문부터 역순 — "CPU 바쁜가 / 수요 초과인가 / 메모리 여유 / 스왑 / 디스크 / 스토리지 병목 / 가동시간" 을 OS 무관 단일 의미 지표로 표준화. **Q7 신설**: probe-system 이 플랫폼 의미 정규화 수행. `CpuIndicators { utilization [0,1], pressure [0,∞), global_usage_raw_percent }` — pressure 공식: Unix `max(0, load/core - 1)`, Windows `queue/core`. `MemoryIndicators` 에 `available_ratio` + `swap_in_use_ratio`. `DiskIndicators` per-mount `available_ratio`. `IoIndicators::saturation` 1차에서 항상 `None` (후속 TASK: Linux `/proc/pressure/io` PSI + Windows PDH `PhysicalDisk`). 크레이트 doc 에 지표 카탈로그 표 + 플랫폼 무관 임계값 가이드 (caution/warning/danger 3단) 기록. 최종: **6 files / +~900 LOC / 27 신규 tests** (types 8 + stub 10 + sysinfo 9 — pressure 산술 cfg-gated 단위 검증 포함). **workspace 1162 → 1189 tests pass**. clippy 0 warnings 유지 (SAFETY 4 cast_precision_loss + 1 cast_possible_truncation). `snapshot()` 수 ms syscall — 100Hz safety_thread 금지. 다음: ADR-005 Amendment #3 / TASK-103R / TASK-014 | MS-004 Phase 5 | TASK-100 | **Done** |
| #045 | 2026-04-22 | **TASK-123H Done — 시리즈 종결**. Human 요청 "과도한 allow 잘 판단" 기반 전수 감사. (H1) 3 subagent 병렬 감사로 101건 `#[allow]` → 14건 조치: (i) `probe-device/types.rs pixel_to_point` 불필요 allow **제거** (실제 cast 없음), (ii) cast_* SAFETY 9건 보강 (lwma / odometry / runtime / sim_robot / astar), (iii) stub unnecessary_literal_bound RATIONALE 3건 (3 core port stubs), (iv) float_cmp 7건 agent false positive 재검증 확인. commit `55fa969` (9 files +38/-1). (H2) CI `-D warnings` gate 실상 확인 (`.github/workflows/ci.yml:52` 이미 존재), `probe-proto` tonic-build auto-generated 예외 명시화 (Cargo.toml NOTE + Appendix C.9). Appendix C.8 **Verified at commit `55fa969`** pin. 최종: clippy 0 + 1162 tests + fmt clean + release build clean. 시리즈 누적 **537 → 0 warnings**, `#[allow]` 100건 rationale 전수, module-level `#![allow]` 0건, approx 미도입 | MS-004 Infra/Quality | TASK-123H | **Done (Phase H — 시리즈 최종)** |
| #045 | 2026-04-22 | **TASK-123G Done** — Phase G (probe-tests + probe-adapter-vda5050 + probe-adapter + probe-adapter-sim + probe-event + probe-filter). 30 → 0 warnings. **10 files +77/-0**. (a) float_cmp 27건 fn-level `#[allow]` + RATIONALE — **3 sub-pattern**: (i) **literal pass-through 19건** (`TaskSpec.with_param` / `AgvPosition` literal / JSON serde → 필드 strict 비교), (ii) **paused-state snapshot 4건** (Pause 인터럽트 contract — byte-for-byte freeze), (iii) **determinism 3건** (`sim_adapter_position_determinism` seed=42 두 실행 byte-identical 검증 — tolerance 시 determinism 회귀 은폐). (b) too_many_lines 2건 (`all_variants_serde_roundtrip` 112/100 + `type_name_matches_serde_tag_for_all_variants` 119/100 — exhaustive variant enum) fn-level `#[allow]`. (c) cast_precision_loss 1건 (`lwma.rs:368 (i+1) as f64`, `i ≤ 5`) fn-level `#[allow]` + SAFETY. **approx 크레이트 5차 연기 — 최종** — 시리즈 누적 (C+D+E+F+G = 74건 float_cmp) 중 approx 후보 0건. production path tolerance 비교 첫 등장 시점으로 최종 이월. knowledge_base 인사이트 #5 에 "Phase G 3 sub-pattern + 최종 결론" 추가. **workspace 누적 537 → 0 warnings 달성**. 1162 tests 유지 | MS-004 Infra/Quality | TASK-123G | **Done (Phase G)** |
| #044 | 2026-04-20 | **TASK-123F Done** — Phase F (probe-navigation-hierarchical-mppi + probe-runtime). 79 → 0 warnings. **9 files +162/-19**. (a) cast_* 21건 fn-level `#[allow]` + SAFETY (A* 좌표 wrap + usize→u8 direction idx + cost normalization bounded + epoch.elapsed u128→u64). (b) similar_names 3건 (A* search + planner/smoother 통합 테스트). (c) float_cmp 4건 sentinel `#[allow]` (same-cell 0.0, determinism bit-exact seed, GoalCost far-early-return). (d) **manual_let_else 4건 실제 fix** (node_link.rs 3 + mppi.rs 1). (e) **needless_pass_by_value 20건** fn-level `#[allow]` (thread body 소유 자원). (f) **# Panics/# Errors 섹션 15건 추가** (mutex poisoning, spawn panic, join error). (g) **used_underscore_binding 2건 rename fix** (async_bridge test). **approx 4차 연기** — Phase F float_cmp 4건 전부 bit-exact sentinel. 시리즈 누적 47건에서 approx 후보 0건, Phase G 마지막 기회. workspace 잔여 114 → 30. 1162 tests 유지 | MS-004 Infra/Quality | TASK-123F | **Done (Phase F)** |
| #043 | 2026-04-20 | **TASK-123E Done** — Phase E (probe-localization-reflector + probe-perception-traversal-grid). 세션 #042 Low finding 정정 8곳 ("12 test 함수" → "15 test 함수") 선행 수행. 실측 43 → 0 warnings (localization 18 + perception 25). cast_* 30건 SAFETY + `#[allow]`, similar_names 6건 (Procrustes / AABB / weighted sum / 삼각 거리) fn-level `#[allow]`+RATIONALE, **manual_let_else 2건 실제 fix** (let-else 변환), **missing_fields_in_debug** impl-level `#[allow]` (TraversalGrid cells Vec 의도적 생략). **approx 3차 연기** — float_cmp 0건. knowledge_base 인사이트 #5 "float_cmp 없음" 3분기 추가. workspace 잔여 157 → 114. 1162 tests 유지 | MS-004 Infra/Quality | TASK-123E | **Done (Phase E)** |
| #042 | 2026-04-20 | TASK-123D Post-Commit Review — `b7ee72c` + `0cce979` 커밋 재검증. clippy -p probe-robot 0 warnings + workspace 1162 passed 재확인. **Low finding 1건** 식별 (`float_cmp` triage 요약 "12 test 함수" vs 실측 15곳 불일치, 8곳 표기 정정 필요). 세션 #043 으로 이월 후 일괄 정정 | MS-004 Infra/Quality | TASK-123D | Closed |
| #041 | 2026-04-20 | **TASK-123D Done** — Phase D (probe-robot). 54 warnings → 0. **10 files +118/-14**. (a) float_cmp 37건: 15 test 함수 (`min_coerces_nan_inputs_to_zero` / `min_speed_dead_zone` / `scurve_stop_resets_acceleration` / `sanitize_accel_cap_behaviour` / `sanitize_velocity_factor_behaviour` / `readiness_3stage_default` / `readiness_custom_thresholds` / `readiness_blocks_drive_when_misaligned` / `initial_position` / `reset_position` / `advance_on_arrival` / `differential_ignores_lateral` / `config_builder` / `speed_limit_none_no_restriction` / `velocity_command_zero`) 에 함수/블록 단위 `#[allow(clippy::float_cmp)]` + RATIONALE — 5 패턴 (생성자 pass-through / 대수 통과 / stepwise 함수 / architectural contract / sentinel 반환). (b) cast_* 11건: `runtime.rs` battery drain (u64→f64, delta_ms bound) / `types.rs` world_to_grid (`f64→usize` with `is_finite()` + `<0.0` + `>=width` 3단 가드) / `types.rs` grid_to_world (`usize→f64`, ≤ 2^52) / `odometry.rs` test literal `FRAC_PI_2*1000` 각각 SAFETY + `#[allow]`. (c) similar_names 2건 (quadsteer FK `vx_f/vy_f/vx_r/vy_r`) → `fn forward` level `#[allow]`. (d) many_single_char_names (bicycle-model IK 닫힌형 해 `v, omega, e, a, b, c`) / too_many_lines (`shape_with_envelope` 3축×2모드 pipeline) / unused_self (`max_steer_angle` 향후 per-robot 확장 보존) 각각 `#[allow]` + RATIONALE. (e) missing_errors_doc (`set_battery_thresholds`) → `# Errors` 섹션 추가. (f) items_after_statements (`ancestors`) → const 이동 (실제 fix). **approx 크레이트 2차 연기** — Phase D 37건도 전량 sentinel 로 판명, 인사이트 #5 견고성 확인. `cargo clippy --workspace` 잔여 157 = Phase E/F/G 대상. 1162 tests 유지. 다음: TASK-123E (localization 17 + perception 25 = 42) | MS-004 Infra/Quality | TASK-123D | **Done (Phase D)** |
| #051 | 2026-04-24 | **TASK-081A Done — 단일 세션 A→B→C**. MS-010 Phase 1 DeviceInfo supertrait 흡수. TASK-081 umbrella 를 Phase-series 로 분할 (081A 본 / 081B VisionPort·IoMapPort / 081D 크레이트 해체). Essence Q1~Q7 Human 승인 — Q3 `DeviceInfo` 3 메서드 (`device_id` / `update_rate_hz` / `health`), Q4 ADR-012 Layer 1 과 직교, Q5 Connectable 는 TASK-082 위임. `core/probe-device/src/device_info.rs` 신규 (trait + 8 tests) + 3 Port supertrait 전환 + 4 Stub impl 분리 (StubBms / StubContactorBank / StubBrake / StubBrakeNone) + MinimalPort fixture 갱신 + 3 mod.rs test 모듈 DeviceInfo import. edition 2024 trait upcasting 으로 `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 cast 확인. 호출처 (safety_thread/runtime/probe-tests) snapshot 경유 덕분 touch 0. workspace 1247 → **1255 tests** (+8), clippy 0 warnings (used_underscore_items 1건 해소 후) | MS-010 Phase 1 | TASK-081A | **Done** |
| #052 | 2026-04-24 | **TASK-081C Done — 단일 세션 A→B→C**. MS-010 Phase 1 Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 + ScannerPort/ImuPort `: DeviceInfo` 흡수 (5 Port 통일 완성). Human 지시 "브리핑 건너뛰고 진행" 수용. Essence Q1~Q7 승인 — Q1 `Point3D`/`CameraIntrinsics` scanner/types.rs 유지 (YAGNI) / Q2 Full absorb / Q3 sensor.rs 즉시 삭제 / Q4 slot-local test 배치 / Q5 test ±0 / Q6 `probe-robot/src/lib.rs:51` 1줄 touch / Q7 단일 commit. 부가: MountingPosition 공통 `types.rs` 유지 + `types.rs` 이름 유지 + 3종 축소. 산출물: `scanner/{mod,types,port,stub}.rs` 4 신규 + `imu/{mod,types,port,stub}.rs` 4 신규 + `types.rs` 축소 (754→210 lines) + `lib.rs` re-export 갱신 + `sensor.rs` 1252 lines 삭제 + `probe-robot/src/lib.rs:51` 1줄 경로 갱신. 초기 clippy 4건 doc_markdown (LiDAR/ToF backtick) 해소. workspace 1255 → **1256 tests** (+1 imu 대칭 추가 `stub_imu_health_override`), clippy 0 warnings, fmt clean. 호출처 4곳 touch 0 (top-level re-export 유지 덕분) | MS-010 Phase 1 | TASK-081C | **Done** |
| #054 | 2026-04-25 | **HC-2026-04-24-001 Resolved — `SafetyZonePort` → `ProtectiveStopPort` 리네임**. 이전 세션 #053 에서 열린 HC 를 본 세션에서 처리. Human 승인: "1순위 승인, Zone 이라는 단어가 목적 전부 반영 못함" → `ProtectiveStopPort` 확정 (IEC 61800-5-2 SS1/SS2 + ISO 13849 Protective Stop 매핑). 후보 5개 비교 (ProtectiveStopPort / SafetyStopPort / HazardDetectionPort / StopSourcePort / SafeguardPort) 후 1순위 채택. **변경 범위**: ADR-012 Amendment 2026-04-25 신규 섹션 + trait 정의 3곳 + Tier 표 + ADR-006 매핑 표 + ADR-013 슬롯 예시 / task_registry TASK-107 / MS-010 milestone TASK-107 + Layer 1/2 다이어그램 / TASK-081A (장점 + Q4) / TASK-081B (추가 결정 + 후속 표) / knowledge_base 인사이트 #2/#3 / project_state (HC Resolved + 표/재개 지점/다음/한 줄 상태) / my_state / `core/probe-device/src/{device_info,iomap/{mod,types,port}}.rs` doc comments 5곳. 메서드 시그니처 + `SafetyZone` enum **무변경**. 실제 Rust `trait` 선언은 TASK-107 Planned 라 아직 없음 — 전부 문서/doc-comment 수준 저비용 리네임. `cargo build -p probe-device` clean (exit 0) | MS-010 Phase 1 | HC-2026-04-24-001 | **Resolved** |
| #053 | 2026-04-24 | **TASK-081B Done — 단일 세션 A→B→C**. MS-010 Phase 1 VisionPort + IoMapPort 신규 + `Point3D`+`CameraIntrinsics` `crate::types` 승격 (TASK-081C Q1 YAGNI 해제 발동 — VisionPort 실제 소비자 확정). 이전 세션 #052 2 커밋 (`f6deca1` refactor + `842ea7d` docs) 생성 후 착수. Essence Q1~Q7 + 주의점 3건 — Human "제안대로 승인, Point3D 권장안대로 승격" → Q1 VisionPort 별도 유지 (Scanner=거리, Vision=RGB/Stereo) / Q2 VisionFrame 3-variant (`Rgb`/`RgbDepth`/`Stereo`) + `PixelFormat` 5 variants + `RgbFrame` / Q3 IoMapPort read-only 최소 (write path 후속) / Q4 VisionCapability 5 + IoMapCapability 5 / Q5 `Point3D`+`CameraIntrinsics` 둘 다 승격 / Q6 StubVision + StubIoMap / Q7 feat+docs 2 커밋. Human 질문 "SafetyZonePort가 뭐하는거였지?" → ADR-012 설명 + **HC-2026-04-24-001 (SafetyZonePort 리네임 논의, Medium, Open)** 등록. 산출물: `vision/{mod,types,port,stub}.rs` 4 + `iomap/{mod,types,port,stub}.rs` 4 + `types.rs` Point3D+CameraIntrinsics 승격 + `scanner/types.rs` import 전환 + `scanner/mod.rs` re-export 조정 + `lib.rs` 2 module + 12 re-export + `error.rs` 3 variants (VisionBufferLengthMismatch / StereoBaselineInvalid / IoMapEmptySignalKey). 초기 clippy 31건 (doc_markdown RealSense/Kinect/OpenCV/IoMap/EtherCAT/Modbus backtick 누락 + `any(|k| k.is_empty())` → `any(String::is_empty)`) 해소. **7 Port 전부 `: DeviceInfo` 통일** (BMS/Contactor/Brake/Scanner/IMU + Vision/IoMap). workspace 1256 → **1310 tests** (+54 — vision 25 + iomap 29), clippy 0 warnings (Appendix C.8 regression-gate), fmt clean. 호출처 touch 0 | MS-010 Phase 1 | TASK-081B | **Done** |
| #050 | 2026-04-24 | **TASK-089B Done — 단일 세션 A→B→C + 후속 트리거 3건 각인**. MS-010 신규 TASK (BrakePort + power-logic 옵션). Phase A/B/C 전량 완료. workspace 1213 → **1247 tests** (+34). 핵심 설계: 소비자는 `desired=Engaged/Released` 의미 기반만 (driver 가 power-wiring 숨김). BrakeId / BrakeState / BrakeCapability 5 flags / BrakeProtectionFlags 6 flags / StubBrake + StubBrakeNone. knowledge_base 패턴 #2 승격 (meaning-based Port API for polarity hiding). **세션 말미 Human 지적 "후속 트리거 계획에 등록 안 됨"** → Option A 전수 등록: (1) **TASK-103S 신규** (Safety Integration Brake Binding, Planned, MS-010 귀속), (2) **TASK-081 비고 보강** (DeviceInfo supertrait 흡수 범위에 BrakePort 포함), (3) **TASK-104 비고 보강** + **RSK-012 신규** (회생 제동 CCL — `MotionEnvelope` 단일 `max_accel` 필드 한계, ADR-005 후속 Amendment 후보, Medium) | MS-010 Phase 1 | TASK-089B | **Done** |
| #048 | 2026-04-23 | (i) **4대 진입점 프로젝트 컨텍스트 5-field 복원** (CLAUDE/GEMINI/AGENTS/copilot-instructions, 프로젝트/기술 스택/주 언어/시각화 모드/핵심 문서). commit `4f72091` + `dbe52db` (linter normalize). (ii) **TASK-125 Done — RSK-009 Closed**. ADR-005 Amendment #3 수반. **Phase A~E 전량 단일 세션 완료**. (A) Essence Q1~Q7 Human 승인 — 소스 `battery.max_cell_temp_c` 스칼라 (snapshot.rs 이미 `max(cell_temps.max(), pack_temp)` 상한 집계 완료), 3단계 Warning/Danger/Emergency, 기본 50/55/60/-10°C + **`set_thermal_thresholds()` API + UI 설정 가능**, MotionEnvelope 와 직교, BMS flag 와 worst-wins 독립 bump, 2°C Danger→Warning hysteresis. **Q6 세션 내 Human 재정의**: "serial 간헐 패킷 손실은 driver 책임, SafetyMonitor 가 Emergency false-positive 로 확대 금지" → NaN/Inf 만 Emergency, "데이터 부재" 는 driver 의 last-known-good / `CommunicationLost` / `SensorFault` 경로. ADR-005 Amendment #3 섹션 + Driver contract 서브섹션. commit `545e9f7` + `bbc4ce5`. (B) `safety.rs` 코드: `ThermalBand` enum + 4 field + `set_thermal_thresholds` validation + `classify_thermal` + `check()` bump. snapshot.rs 무변경. commit `a7c0ea7`. (C) probe-robot 단위 16 tests (threshold 5 + sensor fault 2 + hysteresis 3 + worst-wins 1 RSK-009 + validation 5). commit `054d586`. (D) probe-tests 통합 1 `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` — flag empty ladder 25→47→52→57→62°C, dual-axis `climb()` helper, 10× flake-free. commit `d111d70`. (E) docs sync — risk_register RSK-009 Closed, TASK-103 RV-103-01 Resolved, task_registry / MS-004 / TASK-125 / project_state / my_state / session log. **workspace 1192 → 1209 tests** (+17), clippy 0 warnings 유지. 다음: TASK-103R / TASK-014 / MS-010 TASK-089B | MS-004 Phase 5 | TASK-125 | **Done** |
| #064 | 2026-06-24 | **MS-010 Phase 2+3 완료 (TASK-085/086/087/088 Done)**. Phase 3 통합 수직 슬라이스: TASK-087(가상 디바이스 카테고리별 분리 — attachments/probe-attachment-lift-virtual VirtualLift 시간적분 Active→Holding + bms/probe-device-bms-virtual VirtualBattery SoC 드레인, ADR-017, `<group>/<category>/<package>` 불변식) + TASK-086(core/probe-runtime config.rs ModelConfig 스키마 plugin 무의존 + servers/robot factory.rs 구체 레지스트리, 계층 core⊄plugins, feature-gate) + TASK-088(servers/robot #[tokio::main] toml→Factory→RobotProcess→데모→shutdown, 실행 검증). workspace 1512 → **1533 (+21)**. 디렉토리 규격 확인: probe-device-virtual 루트 배치 = MS-010 §3.2 정합(크로스 카테고리). adapters/interfaces 이관 + plugins/ 구조 3단 일관성 정리(interfaces/attachments flat). **ADR-019 (Framework Consumption) Accepted** — `.probe` vendor + 헥사곤×모드(extend/adopt) 6 프로파일 소비 모델 + `downstream_integration_guide.md`. **피드백 수용: 반사적 YAGNI 지양**. ──── (선행) **TASK-085 — ControlRuntime\<T\> 일반화 (제네릭 골격 + AttachmentProfile)**. Essence 2지선다 Human 승인(범위=골격+AttachmentProfile / 실행=tokio task) → 계획 승인 → Phase A~D. **A** `control_runtime.rs`: `ControlRuntime<P: ControlProfile>` + `RuntimeMode{Idle/Active/Holding/Error/EStop}` fail-safe 상태머신(Error/EStop 어디서든 도달·clear 로만 탈출). **B** `attachment_runtime.rs`: `AttachmentProfile`(family=Attachment) + `DirectActuator` seam + `LiftActuator<L:LiftPort>` 레퍼런스 + `AttachmentRuntime`(handle=interlock veto→actuator→sync_mode, EStop 래칭/Clear) + `spawn`=tokio task. **C** RobotProcess `attach_attachment_runtime`(Vec, safe-rest shutdown). **D** docs. ControlProfile 최소 유지(ADR-014) — mobile 통합·Manipulator 는 MS-009 연기(회귀 0). workspace 1496 → **1512 (+16)**, probe-runtime 91 + probe-attachment 20, clippy 0, fmt clean. probe-runtime 에 probe-attachment·probe-profile 의존 추가 | MS-010 Phase 2 | TASK-085 | **Done** |
| #067 | 2026-06-25 | **MS-003 착수 — Phase 0(데이터티어) + TASK-014/015/016 Done (3/6)**. Human이 MS-003 선택 + Docker Desktop 설치(29.5.3, WSL 통합). 범위: Phase 0+1 → 후속 Human "진행" 2회로 015·016까지. **Phase 0**: `deploy/docker-compose.yml`(PG `timescale/timescaledb:2.17.2-pg16` + InfluxDB 2.7 + Grafana 11, Redis 보류) + `.env.example`(+gitignore) + Grafana provisioning + README. PG·Influx healthy. **TASK-014**: `servers/solution`(`probe-solution-server`) + sqlx migrations 0001~0014(data_model §2 14테이블) + `migrate` 바이너리. 워크스페이스 sqlx 0.8(tls-rustls; ring C빌드=VS2026 vswhere). 실 PG 적용 검증, 단위 3. **TASK-015**: Axum REST — 결정=런타임 `query_as`(빌드타임 DB 의존 회피, CI 마찰 0) + 기준정보 6종 CRUD + ApiError(404/409(23505)/422/500) + `serve` 바이너리. 통합 4(실 DB 게이트 `TEST_DATABASE_URL`, 미설정 skip). **TASK-016**: solutions 상태머신(Created→Running(Sim/Live)→Stopped+Error) + start/stop/profile 전이 + 가드(BR-SOL-01/02, LIVE=게이트 통과 422) + promotion_gates(통과=4체크∨force, BR-SOL-03). 삭제=게이트 트랜잭션 동반제거(FK 갭 해결). 통합 3(시드 teardown). **검증**: 단위 3 + 통합 7, clippy 0, fmt clean, dev DB orphan 0. 커밋 3 `101507b`/`31e237e`/`ef83b31` push(develop). **다음: TASK-017 OTA(Ed25519)** | MS-003 | TASK-014/015/016 | **Done** |
| #066 | 2026-06-25 | **develop CI 그린화 (코드 픽스 6건, run 28154476074 5/5 통과)**. #065 푸시가 CI 5잡 중 3 실패(Win/macOS Rust만 통과) — 원인은 #065 로컬 검증이 Windows Rust만 커버해 Linux clippy(cfg)/WASM/client 미검증. **gh CLI 2.95.0 설치(winget)+인증** 후 조회. **WSL Ubuntu-24.04 + 러너 동형 툴체인(clippy 1.96.0)** 구축. 픽스: ① probe-world/event `crate-type=["cdylib","rlib"]`(wasm-pack) ② ci.yml Linux한정 libudev-dev/pkg-config(gilrs→libudev-sys) ③ theme.ts x-data-grid themeAugmentation(MuiDataGrid) ④ main.tsx 죽은 `./index.css` 제거(③ 후 vite가 드러냄; CssBaseline) ⑤ probe-system io_backend.rs PSI `never_loop`→`else{continue}`(Linux cfg) ⑥ probe-runtime thread.rs `tick_timer_wait_compensates` 상한 70→200ms de-flake(macOS 오버슬립, 무관 기존 flaky). WSL 검증: clippy 0, fmt clean, `cargo test --workspace` 1606/0 failed, wasm×2, client build. 커밋 `ab939ff`+`7796215`. **인사이트: 단일 OS 로컬검증은 CI Linux/WASM/client 면 미포착 → 향후 푸시 전 WSL 1회 사전검증**(메모리 `wsl-ubuntu-ci-verify-env`). 비차단 잔여: Node20→24 deprecation 경고 | (유지보수) | CI green-up | **Done** |

### 최근 결정/작업 메모 — #061~#031 (원본 line 159~186, 원문 보존)

- **세션 #061 (2026-06-15) — TASK-128 핵심 완료 + 시뮬레이션 아키텍처 정리 (커밋 9개, 1432 tests 0 failed)**: 7주 공백 후 재개. AI(4.8) 진단 — churn 원인은 틀린 결정이 아니라 middle-out 시공(servers/ 공백) + 층 안정성 역전(amendment trail) + 박스 개수 드리프트(#060 "5 hexagon"조차 §6.1 7컴포넌트 단순화 과잉) + 4단 동치 과명세. → **PROP-001**(최소 룰북 R0~R4 + 목표 트리 + 얇은 슬라이스 + D1~D6) Master "권고대로 다 승인" → **ADR-016 Accepted**. 신규 PC Rust(winget)+protoc 설치. **실행**: (1) robot hexagon 얇은 슬라이스(servers/robot + ports/probe-localization + plugins/strategies/.../reflector) 빌드+1tick 검증 → R1~R4 컴파일러 증명. (2) **6 Port 전부 `ports/` 이주** (localization·navigation·perception·device·adapter·profile). (3) **plugins/ 3종 재그룹** (strategies/adapters/devices). (4) **ADR hard reset** — ADR-013 Superseded, ADR-004/006 amendment 청산(위치 정본 ADR-016 일원화), ADR-001 FleetInterfacePort rename 반영. (5) **DD-002 Resolved** — `probe-adapter`→`ports/probe-fleet-interface`, `RobotAdapter`→`FleetInterfacePort`, impl 크레이트→`probe-fleet-interface-{stub,vda5050}`. (6) **ADR-017 신설** — 시뮬레이션 2평면(제어 통일 vs 관리 별도), `SimulatorControlPort`(Solution↔Simulator), probe-adapter-sim=테스트 stub(de-sim). TASK-129/130 등록, knowledge_base #7. (7) **보류 milestone 전부 UNBLOCK** → 프로젝트 Green. 커밋: 4e2397c·347e1e4·f627edb·ccc4989·70e177d·5cc6265·263e0f9·927bb11·565461f. **이월**: TASK-128 Human Review→Done, 보류해제 milestone 우선순위 선택, TASK-129/130, struct-level de-sim.
- **세션 #043 (2026-04-20) — TASK-123E Clippy Drift Cleanup Phase E Done + 세션 #042 Low finding 정정**: 세션 시작 시 세션 #042 (#005 post-commit review, Open 상태) 마감 + Low finding 일괄 정정 — `float_cmp` triage 요약 "12 test 함수" → 실측 15곳 (8파일 `rg` 검증). 정정 위치: `TASK-123D.md:77` + `project_state.md:45/50/92/102` + `my_state.md:76/94/167`. 숫자만 교체, 의미 무변경. 본 작업: Phase E 수동 트리아지, 실측 43 warnings → 0 (localization 18 + perception 25, TASK-123B 집계 17 대비 +1 — 테스트 중복 보정). **5 files**. (1) **cast_* 30건**: perception `InflationLayer::build_kernel`/`apply` (usize↔isize wrap), `compute_window_meta` (f64→usize `.ceil()`), `cost_at_distance` (f64→u8 decay bound), `center` (width/height precision), 각 fn-level `#[allow]` + SAFETY. localization `match_by_triangle` (f64→i64 hash key), `detect_reflectors` (hit_count u32), `compute_center` (count/i precision), test fixture `make_scan` / `scan_with_reflectors_at` / `rms` 전량 SAFETY + `#[allow]`. (2) **similar_names 6건**: perception `polygon_grid_bounds` AABB (`min_wx/min_wy/max_wx/max_wy`, `w` = world prefix RATIONALE), localization `solve_pose` Procrustes centroid (`cx_d/cy_d/cx_l/cy_l`, `_d`/`_l` suffix 관례), `compute_center` weighted sum (`wx_sum/wy_sum`), `match_by_triangle` 삼각 거리 (`d_ik/d_jk`) — 전부 fn-level `#[allow]` + RATIONALE. (3) **manual_let_else 2건 실제 fix**: `reflector.rs:97` (`Some(ScanData::Scan2D(scan)) = &input.scan else { ...; return; }`) + `reflector_matcher.rs:79` (`Some(candidates) = dist_hash.get(&key) else { continue }`). 의미 등가 — TASK-123B 의 mppi.rs 선례와 동일 패턴, 회귀 0 검증. (4) **missing_fields_in_debug**: `impl Debug for TraversalGrid` 에 impl-level `#[allow]` + RATIONALE — `cells: Vec<u8>` 최대 10^5 bytes 의도적 생략. `.finish_non_exhaustive()` 대안 대신 기존 `.finish()` 유지 (diagnostic UX 변화 최소화). 처음 impl-level `#[allow]` 시도는 fn level 에 붙여 warning 유지 → impl-level 로 이동하여 해결 (신규 관찰). (5) **approx 크레이트 3차 연기**: Phase E 는 `float_cmp` 0건 — 반사판 알고리즘은 production/test 양쪽 `.abs() < TOL` 패턴으로 이미 표현, clippy 트리거 자체 없음. knowledge_base 인사이트 #5 에 3번째 분기 ("float_cmp 없음 — tolerance 패턴 기존 사용") 추가. Phase F/G 재평가. **검증**: `cargo clippy -p probe-perception-traversal-grid --all-targets` 0 warnings ✓, `cargo clippy -p probe-localization-reflector --all-targets` 0 warnings ✓, `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일) ✓. `cargo clippy --workspace --all-targets` 잔여: navigation 40 + runtime 45 + tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 = **114 warnings** (이전 157 대비 -43). **산출물 요약**: 5 src files (perception lib.rs + localization pose_solver.rs/reflector.rs/reflector_detector.rs/reflector_matcher.rs) + TASK-123E.md 실행 결과 섹션 + task_registry + MS-004 milestone + knowledge_base 인사이트 #5 update + project_state + my_state + 세션 로그 #006. **다음**: TASK-123F (navigation 40 + runtime 45 = 85, `approx` 도입 1차 후보 지점).
- **세션 #042 (2026-04-20) — TASK-123D Post-Commit Review (Closed)**: `b7ee72c` + `0cce979` 커밋 2건 재검증. `cargo clippy -p probe-robot --all-targets` 0 warnings 재확인, `cargo test --workspace` 1162 passed 재확인. **Low finding 1건 식별**: `float_cmp` triage 요약 "12 test 함수" 표기가 실제 15곳 (`rg "#\[allow\(clippy::float_cmp" core/probe-robot/src` 으로 검증) 과 불일치 — 8곳 표기 정정 필요 (`TASK-123D.md:77` + `project_state.md:45/50/92/102` + `my_state.md:76/94/167`). Human 지시로 세션 #042 는 finding 식별까지로 Closed, 세션 #043 에서 일괄 정정.
- **세션 #041 (2026-04-20) — TASK-123D Clippy Drift Cleanup Phase D Done**: probe-robot 수동 트리아지. 54 warnings → 0. **10 files +118/-14**. (1) **float_cmp 37건**: 15 test 함수에 함수/블록 단위 `#[allow(clippy::float_cmp)]` + RATIONALE. 5 패턴: (a) 생성자 pass-through (`OdometryEngine::new(…,1.0,2.0,0.5)` → 게터가 literal 반환) — `initial_position`, `reset_position`, `config_builder`, (b) 대수 통과 (`SafetySpeedLimit::for_grade(None).apply(…linear=10.0).linear == 10.0`) — `speed_limit_none_no_restriction`, (c) stepwise 함수 (`readiness_factor` 반환 `0.0/0.3/0.6/1.0` discrete levels) — 3 readiness tests, (d) architectural contract (`differential cmd.lateral ≡ 0.0`) — `differential_ignores_lateral`, (e) sentinel 반환 (`NaN→0.0`, `dead-zone → 0.0`, `stop() → 0.0`, `sanitize_accel_cap(NaN)→0.0`, `VelocityCommand::ZERO.speed()==0.0`, `Waypoint::new(2.0,…).x==2.0`) — envelope + motion 4 tests + motor `readiness_blocks_drive_when_misaligned` + path_follower `advance_on_arrival` + types `velocity_command_zero`. (2) **cast_* 11건**: `runtime.rs` battery drain (`delta_ms as f64`, ≤ 10^4 ms) SAFETY + `#[allow(clippy::cast_precision_loss)]` on intermediate binding. `types.rs::world_to_grid` 에 `is_finite()` 3rd guard 추가 + SAFETY + `#[allow(cast_possible_truncation, cast_sign_loss)]`. `types.rs::grid_to_world` SAFETY + `#[allow(cast_precision_loss, similar_names)]` + `gx_f/gy_f` 도메인 대응 RATIONALE. `odometry.rs::curved_path_exact_integration` test literal cast SAFETY + `#[allow]`. (3) **similar_names 2건** (`vx_f/vy_f/vx_r/vy_r` quadsteer FK) → `impl ForwardKinematics for DoubleSteerFK::forward` level `#[allow]` + RATIONALE (front/rear axle velocity components domain convention). (4) **many_single_char_names** (`compute_single_steer` — bicycle-model IK 닫힌형 해 `A·sin(δ) + B·cos(δ) = C` 의 `v, omega, e, a, b, c`) → fn-level `#[allow]`. (5) **too_many_lines** (`shape_with_envelope` 3축 (linear/lateral/angular) × 2모드 (jerk/no-jerk) state machine 105 lines) → `#[allow]` + RATIONALE (분할 시 sanitize→clamp→ramp→cap pipeline 가독성 저하). (6) **unused_self** (`max_steer_angle` 현재 fixed 45°) → `#[allow]` + RATIONALE (향후 per-robot 기구 한계 config 확장을 위한 receiver 보존). (7) **missing_errors_doc** (`set_battery_thresholds`) → `# Errors` 섹션 추가 (4가지 violation 사유 나열). (8) **items_after_statements** (`ancestors` const) → const 를 let 위로 이동 (실제 fix). **approx 크레이트 2차 연기** — Phase D 37건도 전량 sentinel 패턴으로 판명, 인사이트 #5 견고성이 두 번째 크레이트 세트에서도 유지됨을 확인. Phase E~G 로 재이월. **검증**: `cargo clippy -p probe-robot --all-targets` 0 warnings ✓, `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일) ✓, `cargo clippy --workspace` 잔여 probe-robot 제거 확인 (localization 17 / perception 25 / navigation 40 / runtime 45 / tests 9 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 = 157건). **산출물 요약**: 10 src files (envelope/kinematics/motion/motor/odometry/path_follower/runtime/safety/transform/types) + TASK-123D.md 실행 결과 섹션 (12 test 함수 triage 표 포함) + task_registry + MS-004 milestone + project_state + my_state + 세션 로그. **다음**: TASK-123E (localization 17 + perception 25).
- **세션 #040 (2026-04-20) — TASK-123C Clippy Drift Cleanup Phase C Done**: probe-device + probe-math 수동 트리아지. 13 warnings → 0. **4 files +63/-5**. (1) **probe-device 7건**: 5x `missing_errors_doc` (types.rs `LaserScan2D/PointCloud3D/DepthImage/ScanData::validate` + `ImuData::validate_for_capabilities`) — `# Errors` 섹션 추가로 `#[allow]` 회피, 호출자 도움 doc 확보. 2x `float_cmp` (sensor.rs `MountingPosition::ORIGIN.x/yaw == 0.0`) — ORIGIN 이 `const { x: 0.0, y: 0.0, z: 0.0, yaw: 0.0 }` literal 이므로 bit-exact 비교가 의도 → `#[allow(clippy::float_cmp)]` + RATIONALE. (2) **probe-math 6건**: 1x `many_single_char_names` (`Quaternion::new(w, x, y, z)`) — Hamilton 관례 → `#[allow]` + RATIONALE. 2x `similar_names` (`to_euler` 의 `sinr_cosp/siny_cosp`, `cosr_cosp/cosy_cosp`) — ZYX Euler 공식 표준 중간변수 → `#[allow(clippy::similar_names)]` on `to_euler` + RATIONALE. 3x `float_cmp` (odometry.rs `inverse_odometry_zero_dt`) — `if dt.abs() < DT_EPSILON { return (0.0, 0.0, 0.0); }` literal sentinel 반환 → `#[allow]` + RATIONALE. (3) **approx 크레이트 도입 연기 결정** — Phase C 계획서는 "첫 도입 예상" 이었으나 5건 float_cmp 전부 bit-exact sentinel 로 판명, Appendix C.3 상 `#[allow]` 가 올바름. `approx = "0.5"` workspace `[dev-dependencies]` 등록은 첫 **non-sentinel** 비교 지점 (Phase D~G 중) 으로 연기. (4) **knowledge_base 인사이트 #5 승격** — "float_cmp triage: bit-exact sentinel vs. tolerance 분기". (5) **대화 규칙 피드백 수용** — Human "대화체가 마음에 들지 않는다" → `.cowork/01_cowork_protocol/communication_convention.md` 확인 (정중/겸손/명확/협력 + 권장 표현 전부 존댓말) → 반말 사용이 convention 위반이라 판단, 이후 전체 대화 존댓말 전환 + `feedback_tone_formal_korean.md` 메모리 저장. (6) `cargo clippy -p probe-device --all-targets` / `-p probe-math --all-targets` 각각 0 warnings 확인, `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). **산출물 요약**: 4 src files (types.rs / sensor.rs / transform.rs / odometry.rs) + TASK-123C.md 실행 결과 섹션 + task_registry + MS-004 milestone + knowledge_base + project_state + my_state + 세션 로그 + 메모리 1건 신규. **다음**: TASK-123D (probe-robot 54, 가장 큰 볼륨).
- **세션 #039 (2026-04-20) — TASK-123B Clippy Drift Cleanup Phase B Done**: Workspace auto-fix pass. **TASK-123A 추정 vs 실측**: 추정 ~400 → 실측 **537** (+137, ≈+34%) — 주 원인은 `probe-robot` (169) + `probe-navigation-hierarchical-mppi` (103) + `probe-runtime` (82) 3 크레이트에 전체의 66% 가 집중된 것 + `--all-targets` 가 포함하는 test 모듈에서 중복 계상. Phase A 추정은 보수적 과소평가였으나 목표 기준(`0 warnings`)은 동일이므로 Phase B~G 계획엔 영향 없음. **실행**: `cargo clippy --fix --workspace --allow-dirty --all-targets` → `cargo fmt --all`, 39 files +374/-384, post-fix 247 warnings (-290). **회귀 0** (1162 passed, baseline 동일). **Policy 점검**: `#[allow]`/`#![allow]` 추가 0, 신규 `as` cast 0. **semantic-touching 변환 검증**: (a) `match X { A => .., _ => debug_assert; ZERO }` → `if let A = X { .. } else { debug_assert; ZERO }` (kinematics.rs 4개 FK 구현 전부) — semantic 등가, 테스트 통과. (b) `let goal = match self.goal { Some(g) => g, None => { .. return; } }` → `let goal = if let Some(g) = self.goal { g } else { .. return; }` (mppi.rs) — semantic 등가. (c) `(left + right) / 2.0` → `f64::midpoint(left, right)` (kinematics, health) — 수학 등가 + 극값에서 overflow 안전성 향상. (d) trait impl `fn name(&self) -> &str` → `&'static str` — trait 선언은 `&str` 유지 (subtyping 안전, 일부 impl 은 legacy `&str` 유지됨 — Phase F 에서 정돈 검토). **Phase C~G 입력용 잔여 집계**: robot 54 / navigation 40 / runtime 45 / device 7 / tests 9 / perception 25 / localization 17 / math 6 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 / profile 0 (`^warning:` 총 합 247 vs `generated N` 합 224 는 sub-target 이중 계상 — Phase C~G 는 `generated N` 기준으로 트리아지). **커밋 분리**: (1) `c3b3a42 refactor(clippy-1.94): TASK-123B workspace auto-fix pass — 537 → 247 warnings (-290)` — 39 code files (2) docs sync commit — TASK-123B.md + task_registry + MS-004 milestone + project_state + my_state + 세션 로그. **다음**: TASK-123C (device 7 + math 6, `approx` 첫 도입).
- **세션 #038 (2026-04-20) — TASK-123A Clippy Drift Cleanup Phase A 착수 + 완료**: 가칭 `TASK-clippy-drift-1.94` 를 **TASK-번호{Phase letter}** 규약 (Human 제안) 에 따라 **TASK-123A~H 8-Phase 시리즈** 로 재편 (번호 = 현재 마지막 TASK-122 다음 = 123, letter = Phase). **Scope 재확인**: 실측 workspace pedantic drift = **~400건 (14 크레이트)**, TASK-001 부터 `pedantic="warn"` 누적, 기존 세션 로그의 "workspace clippy 0 errors" 는 **error 만 0**. **본질 결정 (Q1~Q7, Human 승인)**: Hybrid 전략 (Phase 0 policy → Phase 1 auto-fix → Phase 2~N per-crate) / No ADR / `coding_convention.md` Appendix C 로 통합 / minimal `#[allow]` scope / mandatory rationale 주석 / `approx` crate 도입 for test float_cmp / SAFETY-style `// SAFETY:` 주석 for domain cast / tests 포함. **산출물**: (1) `coding_convention.md` Appendix C — 8개 하위 섹션 (Lint Group Policy / `#[allow]` 5원칙 / Lint Triage Matrix by 카테고리 / Auto-fix 프로세스 / Module `#![allow]` 허용 사례 / `approx` 사용 가이드 / 시리즈 참조 / 검증 상태). (2) `tasks/TASK-123A.md` full + TASK-123B~H.md stubs (각각 scope / 의존 / 성공기준 포함). (3) `task_registry.md` "MS-004 Infra/Quality" 서브섹션 + 8 rows. (4) `MS-004` milestone 에 Infra/Quality 섹션 추가. (5) project_state / my_state / 세션 로그 sync. **테스트 델타 0** (문서 + task 등록만). **다음**: TASK-123B (workspace auto-fix pass). 메모리 갱신 예정: `project_probe_init.md` 에 "~70 drift" → "~400 drift (14 crates)" 정정.
- **세션 #037 (최종) — TASK-103 Done (Human Review 승인)**: 6-섹션 순차 리뷰 (§1 본질 결정 준수 / §2 코드 산출물 / §3 테스트 커버리지 / §4 문서 정합성 / §5 Review Findings Landing / §6 최종 판정) 전부 Pass. §4 에서 Phase I pointer 보완 (Option A), §5 에서 RV-103-07 즉시 해결 (thread-id debug guard) + knowledge_base 패턴 등록. Human 명시 승인 → Done 전환 (TASK-103.md 상태 + task_registry + MS-004 milestone + project_state / my_state 활성 Task 제거 + 메모리 갱신 + 세션 로그 마감). **재사용 가능한 close-out 사이클 패턴 확립** — 단일 세션에 (1) 본체 완성 Step 10 + (2) Review Findings 관리 + (3) Human Review + Done 전환 을 묶어 처리. 이후 TASK-104/105 등에서도 동일 close-out 패턴 재사용 가능. **MS-004 Phase 5 TASK-103 본체 완료 — 남은 Phase 5 = TASK-100 + TASK-103R**.
- **세션 #037 (후반부) — Post-Implementation Review Findings 관리 도입**: Step 10 완료 후 Human 의 "TASK-103 구현 핵심사항 리뷰" 요청으로 R1~R9 식별. Human 이 "별도 체크리스트 파일로 관리" 제안 → AI 비판적 검토 (framework 이중화 우려, document_role_inventory 위반, 유지비용) + Option A (risk_register 통합 — scale/성격 mix 문제) / Option B (신규 파일 — 이중화) / Option C (하이브리드) 비교 제시 → **Option C 승인**. 실행: (1) TASK-103.md 에 `§ Post-Implementation Review Findings` 섹션 — RV-103-01~09 + 심각도 + Landing + 상태 + 운영 규약. (2) **risk_register.md 승격 3건**: RSK-009 Thermal grade BMS flag 종속 (High) / RSK-010 충전 세션 Emergency 오탐 presentation contract (Medium) / RSK-011 Fleet health snapshot consistency (Low). (3) **RV-103-08 즉시 해결**: `BmsTelemetry::timestamp_ms` 필드 doc + `BmsPort` trait doc 에 clock source 규약 (`std::time::Instant` local monotonic, BMS IC 내장 clock 금지 — drift/power-cycle jump 방지). (4) **RV-103-09 spec input 등록**: task_registry TASK-104 비고에 rate throttling 의무 + charging-session UX presentation contract 메모. 재사용 가능한 TASK-level 리뷰 컨벤션 확립 — TASK-104/105 에서도 동일 패턴 적용 가능.
- **세션 #037 (전반부)**: **TASK-103 Step 10 완료 → Review 전환** — 문서 동기화 전용 세션 (테스트 델타 0). (1) `TASK-103.md` Phase I ✅ + 실제 산출물 섹션 — safety.rs 폴더 전환 미이행 사실 반영 (실제는 단일 `safety.rs` 유지, snapshot/envelope/mapping 은 probe-robot 루트 모듈로 실현), BmsSnapshot/ContactorSnapshot 이름은 실명 `BatteryStatus` / `ContactorBankStatus` 로 리네이밍된 사실 기록. (2) `TASK-101.md` Amendment 2026-04-18 (#032) 박스 — `discharge_current_limit_a` / `charge_current_limit_a` Option<f32> + `BmsCapability::CURRENT_LIMIT_REPORTING` (12개째) + 8 tests, 사유: TASK-103 Phase C PowerEnvelope 의 DCL-first 경로 구현 요구. source-breaking 범위 / wire-format 영향 / 호환성 영향 섹션 포함. (3) `ADR-005` Amendment #2 (post-TASK-103) — 파이프라인 다이어그램 `planner → safety_limit.apply → shape_with_envelope → motor → FK` 로 갱신, MotionEnvelope 직교 축 정의 (AlarmGrade discrete vs BMS 연속 트리거, commanded velocity clamp vs accel cap, decel 영향 없음, jerk 독립, Emergency early-return 보존), 별도 ADR 승격 조건 3가지 (BMS 외 출처 주입, 스키마 확장, 다른 서브시스템 참조). adr_registry.md 비고에도 Amendment #1/#2 표기. (4) `task_registry.md` TASK-103 `In Progress` → `Review` 전환, 비고에 실제 산출물 요약. (5) MS-004 milestone 헤더 테스트 수 574 → 1162, 관련 ADR 에 ADR-005 Amendment / ADR-013 Amendment 표기, Phase 5 TASK-101 Amendment 표기 + TASK-103 Review. (6) project_state.md / my_state.md 다음 시작점 재정렬 (TASK-103 리뷰 → Done → clippy-drift → TASK-100/014). 컴파일/테스트 변화 없음
- **세션 #036**: **TASK-103 Step 9 완료** — probe-tests 통합 시나리오 4건. (1) `core/probe-tests/src/safety_bms_integration.rs` 신규 — `SafetyTestRig` (Drop 기반 자동 shutdown/join), `wait_until(pred, msg)` (2ms × 100회 폴링, 200ms 예산), `discharging_at_soc` / `charging_at` fixture. (2) 4 scenarios: (a) battery drain (SoC 0.50→0.12→0.05 로 grade `None→Warning→Danger` + envelope factor `1.0→0.8→0.5` + ChargeDemand ladder 동시 tighten, thermal/service 축 비오염), (b) charge stagnation (`timestamp_ms=0→300_000` synthetic 으로 5분 window 2 tick 재생, config 축소 불필요 — grade=Warning + service=ChargerNotProgressing), (c) charge contactor Closed (Emergency + `HealthDemand::NONE` + envelope factor 1.0 — interlock 은 AlarmGrade 전용 경로 증명), (d) ThermalRunaway (Critical + ThermalDemand::Evacuate + service != ChargerNotProgressing/ProtectionTripped — routing 분리). (3) `probe-tests/Cargo.toml` 에 `probe-device` + `probe-runtime` 의존성 추가. (4) 초기 `MotionEnvelope::UNRESTRICTED` (max_linear_accel=∞) trap 을 baseline wait 에 finite nominal pin 추가로 해소. (5) 추가 발견 — Rust/clippy 1.94.0 업그레이드 drift ~70건 기존 파일 (별도 cleanup TASK 후보). 10× flake-free. **1162 tests (+4), 0 failed, 신규 파일 clippy 0, fmt clean**
- **세션 #035**: **TASK-103 Step 8 완료** — VelocityShaper dynamic cap 결선 (상세: shape_with_envelope + tick_with_envelope + control_thread envelope 플로우 + brake power-logic 발굴). **1158 tests (+23), 0 failed, workspace clippy 0 errors**
- **세션 #034**: **TASK-103 Step 7 완료** — SafetyInputs atomic snapshot + SharedHealthState + 3 monitor 통합. (1) Step 6 이월 리스크 선행 처리: `BatteryStateBlocksMotion` 룰을 `PreCharging|Balancing|Fault` 로 축소 (`Charging` 제외, 회생 제동 허용), `set_battery_thresholds` 에 band-width validation, `check()` 부작용 doc 보강. (2) `SafetyInputs` 에 `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` 추가 (arc-swap 보류, std Mutex 선택 — 100Hz × μs critical section 에서 contention 미미). (3) `SharedHealthState` 신설 (envelope + demand Mutex, Clone). (4) `HealthDemand::from_signals()` + `SocThresholds` + sub-enum 빌더. (5) safety_thread 에서 3 monitor 구동, worst-wins alarm (safety ⊕ progress), demand 조립. (6) `BatteryStatus` doc 에 멀티팩/hot-swap 확장 여지 메모 (MS-009/MS-010 후속 TASK). **1135 tests (+37), 0 failed, clippy 0 errors**
- **세션 #033**: **TASK-103 Step 6 완료** — SafetyMonitor 리팩터. `check(&BatteryStatus, &ContactorBankStatus, estop_active) -> Option<AlarmGrade>` 시그니처 교체, 내부 `SocBand` 상태 + 3pp hysteresis (Caution 20↔23%, Warning 15↔18%), worst-wins 집계 (`critical_fault` + contactor weld + BMS/Contactor flag + interlocks + E-Stop), `BAND_HYSTERESIS_DELTA` 상수로 custom thresholds 호환, `set_battery_thresholds` 시 band latch 리셋. runtime/safety_thread 호출처 갱신 (`ContactorBankStatus::UNKNOWN` 기본 + scalar-from-f64 헬퍼 — Step 7 에서 실 snapshot 연결). power_envelope `manual_range_contains` clippy 4건 cleanup. **1098 tests (1082 → +16), 0 failed, workspace clippy 0 errors**
- **세션 #032 (중단)**: **TASK-103 본질 결정 Q1~Q9 승인 + Step 5/10 까지 구현**. Step 6 (SafetyMonitor 리팩터) 이전에 의도적 중단 — 컨텍스트 여유 확보 후 재개. 전체 essence 는 `tasks/TASK-103.md` 에 보존. **1082 tests (988 → +94), 0 failed**. 제목 변경 확정: "BMS/Contactor → Safety Degrade + Charge/Health Demand Signal" (실제 충전 복귀 오케스트레이션은 TASK-104 Fleet 로 범위 분리 명확화)
- **세션 #032 신규 모듈 (probe-robot)**: `snapshot`(BatteryStatus+ContactorBankStatus)/`health`(HealthDemand+3 demand enums)/`envelope`(MotionEnvelope)/`mapping`(flag→grade + interlocks)/`power_envelope`(DerateTable+PowerEnvelope)/`charge_progress`(ChargeProgressMonitor). 총 6 모듈
- **BmsTelemetry amendment (TASK-101 확장)**: DCL/CCL Option<f32> 필드 + `CURRENT_LIMIT_REPORTING` capability (12개째) 추가. validate/validate_for_capabilities 연동. +8 BMS tests
- **세션 #031**: **TASK-102 ContactorPort 완성** — 본질 결정 5건 사전 합의 후 Phase A~F 체계로 진행. `core/probe-device/src/contactor/{mod,types,port,stub}.rs` 모듈, 83 신규 tests, **988 tests 통과 (기준점 905 → +83)**, 0 failed, workspace clippy 0 errors, contactor fmt clean
- **본질 결정 (Contactor, #031)**: Q1 Bank + ContactorId enum / Q2 desired-state + feedback / Q3 BMS 독립 adapter 가능 / Q4 Main+Charge+Precharge(cap)+Custom(u8) / Q5 Interlock 상위 (TASK-103)
- **세부 결정 (사용자 승인)**: 
  - `is_conducting()` (Closed∪Welded, 에너지 흐름) vs `is_controllably_closed()` (Closed only, 제어권) 분리 — Welded "conducting but uncontrollable" 안전 semantic 명시
  - `Fault → Welded` 금지 — Fault state를 trap state로. weld 검출은 정상 운영 중에만. driver 재초기화 경로 강제
  - ContactorCapability 11개 (BMS와 동수): PRECHARGE / WELD_DETECTION / AUX_FEEDBACK / COIL_CURRENT_MONITOR / COIL_TEMPERATURE / CYCLE_COUNTING / CONTROLLER_TEMPERATURE / SUPPLY_VOLTAGE_MONITOR / CHARGE_SEPARATION_INTERLOCK / EMERGENCY_STOP_INPUT / REMOTE_RESET
  - ContactorProtectionFlags 12개 (4그룹: Coil 3 / Aux 2 / Sequence 3 / Controller 4), 전부 fault (BMS와 달리 informational state 그룹 없음)
  - 상수: COIL_TEMPERATURE_MIN_C=-40 / MAX_C=150 / COIL_CURRENT_MAX_MA=5000 / CONTROLLER_SUPPLY_VOLTAGE_MIN_V=9 / MAX_V=32 (외부 수정 X, 하드코드)
- **Stub 설계**: 이중 mutability 패턴 — `&mut self` (telemetry 주입/clear/inject) + `&self` + `Mutex<CommandState>` (desired state 기록, trait `&self` 계약 충족). 자동 전이 시뮬 배제 (테스트 결정성 우선), idle_frame factory, inject_weld/inject_fault 편의 제공
- **Trait object safety**: MinimalPort inline impl 로 default `reset_bank` 동작 독립 증명


### 참조 세션 로그 — #001~#043 (원본 line 203~237, 원문 보존)

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| #001 | 2026-03-30 | Probe 프로젝트 착수, INT-001~002 상세 등록 |
| #002 | 2026-03-30 | INT-003~007 상세 등록·리뷰, 전체 Approved, 도메인 이관, deliverable_plan, 팀 구성 |
| #003 | 2026-03-31 | ADR 2건, requirement_spec, functional_spec, tech_stack 확정, 프론트엔드 전환 |
| #004 | 2026-03-31 | Gate 2 점검·통과, risk_register 8건, user_story 9건, Design Phase 진입 |
| #005 | 2026-04-01 | Git develop 브랜치, domain_model v1.1 (10BC/19Agg), 용어 일괄 반영 |
| #006 | 2026-04-02 | interface_contract v1.0 (5 gRPC/9 MQTT/~55 REST/WS 채널/WASM), OQ-DM-003 해소 |
| #007 | 2026-04-03 | ADR-003 (3계층 파이프라인), data_model v1.0, domain_model Approved, ui_spec v1.0, front-end-design, Cargo→Payload, 프론트엔드 라이브러리 확정 |
| #008 | 2026-04-04 | ui_spec 리뷰 6건, Storybook 세팅, 크로스플랫폼 규칙, Gate 3 통과, Build Phase 전환, 7MS/42Task |
| #009 | 2026-04-04 | TASK-001~005 완료 (workspace+proto+world+event+clock), 44 tests, 10 commits |
| #010 | 2026-04-04 | TASK-006~008 완료 (WASM+단위+통합), MS-001 Complete, 120 tests |
| #011 | 2026-04-04 | TASK-009~013 완료 (adapter+sim+robot+vda5050+통합), MS-002 Complete, 272 tests |
| #012 | 2026-04-04 | 로봇 제어 도메인 6영역 심층 분석, MS-004 삽입, MS/TASK 리넘버링 (8MS/66TASK) |
| #013 | 2026-04-05 | TASK-020~025 완료 (FK/IK 4타입+probe-math+DriveProfile), MS-004 Phase 1+2, 361 tests |
| #014 | 2026-04-05 | TASK-026~027B 완료 (모션 제어 Phase 2) + MS-009 등록, 403 tests, 5 commits |
| #015 | 2026-04-06 | TASK-028 프로세스 아키텍처, probe-runtime 크레이트, Algorithm Port Traits, 392 tests |
| #016 | 2026-04-06 | ADR-006 커버리지 검사, GAP 10건 해소, 신규 TASK 22건, MS-010/011 세분화 |
| #017 | 2026-04-07 | TASK-030/030A/031 구현, ADR-007/008/009, docs/algorithms/ 신설, 507 tests |
| #018 | 2026-04-08 | TASK-032 리서치, DWA→MPPI 전환, ADR-010, NPU/GPU 가속 아키텍처 |
| #019 | 2026-04-08 | TASK-034 센서 인터페이스 trait (3종 ScanData + ImuCapability + SensorHealth), 574 tests |
| #020 | 2026-04-09 | TASK-035/036/038 반사판 로컬라이제이션 + 퓨전 + TransformTree, 크레이트 분리, 668 tests |
| #021 | 2026-04-10 | ADR-013 Plugin Architecture (Phase 1) + ADR-014 Bundle Architecture (Phase 2) — 슬롯 단위 룰, C-2 카테고리, bundles/ + ControlProfile, ADR-004/006/011/012 amend, 674 tests |
| #030 | 2026-04-18 | clippy 잔여 4건 cleanup + TASK-101 BmsPort 완성 (`probe-device::bms` 모듈, 58 tests) + ADR-013 Amendment 2026-04-18, 905 tests |
| #031 | 2026-04-18 | TASK-102 ContactorPort 완성 — 본질 결정 5건 + Phase A~F 체계 + is_conducting/is_controllably_closed 분리 + Fault trap, 83 신규 tests → 988 tests |
| #032 | 2026-04-18 | TASK-103 본질 결정 Q1~Q9 + Step 1~5/10 — BmsTelemetry DCL/CCL + probe-robot 6 신규 모듈 (snapshot/health/envelope/mapping/power_envelope/charge_progress), 94 신규 tests → 1082 tests |
| #033 | 2026-04-18 | TASK-103 Step 6 — SafetyMonitor 리팩터 (`check(&BatteryStatus, &ContactorBankStatus, estop_active)`) + SocBand hysteresis + worst-wins 집계 + runtime/safety_thread 연동, 16 신규 tests → 1098 tests |
| #034 | 2026-04-18 | TASK-103 Step 7 — SafetyInputs snapshot + SharedHealthState + HealthDemand::from_signals 3축 매핑 + safety_thread 3 monitor 통합 + Step 6 리스크 1/3/5 해결 (Charging 회생 제동 허용, band-width validation, check() doc 보강) + BatteryStatus 멀티팩 확장 여지 메모, 37 신규 tests → 1135 tests |
| #035 | 2026-04-18 | TASK-103 Step 8 — VelocityShaper dynamic cap 결선 (`shape_with_envelope` + `tick_with_envelope` + `control_thread` envelope 플로우), `shape`/`tick` UNRESTRICTED delegate, accel cap 만 envelope 적용 (decel 은 profile 유지 — 브레이크 무게), velocity_factor 이중 적용, stale accel clamp, dead-zone vs effective max 상호작용 해소, `envelope_flows_into_control_loop` smoke test, 브레이크 power-logic 옵션 발굴 → MS-010 `TASK-089B` 후보, 23 신규 tests → 1158 tests |
| #036 | 2026-04-18 | TASK-103 Step 9 — probe-tests 통합 시나리오 4건 (`safety_bms_integration.rs`). `SafetyTestRig` Drop 기반 cleanup, `wait_until` 폴링, synthetic `timestamp_ms` 로 5분 stagnation window 2 tick 재생 (config 축소 불필요), 초기 UNRESTRICTED envelope trap 해소 (baseline wait finite pin). 4 scenarios: drain ladder / stagnation / contactor Closed interlock / ThermalRunaway routing 분리. `probe-device` + `probe-runtime` probe-tests 의존성 추가. 10× flake-free. Rust/clippy 1.94.0 drift ~70건 발견 (기존 파일, 별도 TASK 후보), 4 신규 tests → 1162 tests |
| #037 | 2026-04-18 | **TASK-103 Done (Human Review 승인)**. 단일 세션에 3 개 체계적 작업 병행 — (1) Step 10 문서 동기화 (Phase I ✅, TASK-101 Amendment, ADR-005 #2), (2) Review Findings 관리 체계 도입 (Option C 하이브리드, RV-103-01~09 분배, RSK-009/010/011 승격, RV-103-07/-08/-09 Resolved — safety.rs thread-id guard + BmsPort clock source 규약 + TASK-104 spec input, knowledge_base 3 entries), (3) 6-섹션 Human Review Pass → Done 전환. RV-103-06 → TASK-103R 분리, RV-103-01 → ADR-005 Amendment #3 단기 착수 확정. 재사용 가능 close-out 사이클 패턴 확립. 1162 tests 유지 |
| #038 | 2026-04-20 | **TASK-123A Clippy Drift Cleanup Phase A** — 가칭 `TASK-clippy-drift-1.94` 를 TASK-123A~H 8-Phase 시리즈로 재편. 추정 drift ~400건 (메모리 ~70 정정). Essence Q1~Q7 Human 승인. `coding_convention.md` Appendix C (Clippy Policy + `#[allow]` 5원칙 + Lint Triage Matrix 8개 섹션) + TASK-123A~H 8 문서 + registry/milestone 등록. 테스트 델타 0. 다음: TASK-123B auto-fix |
| #039 | 2026-04-20 | **TASK-123B Clippy Drift Cleanup Phase B** — Workspace auto-fix pass. 실측 baseline **537** (추정 ~400 보다 +137). `cargo clippy --fix` + `fmt`, 39 files +374/-384, **537→247 (-290, -54%)**. 회귀 0 (1162 유지). `#[allow]` / `#![allow]` / `as` cast 신규 추가 0. semantic-touching 변환 (single_match_else, manual_midpoint 등) 모두 테스트 통과로 등가성 확인. Phase C~G 입력용 per-crate 잔여 집계표 기록. 커밋: `c3b3a42` + docs sync |
| #040 | 2026-04-20 | **TASK-123C Clippy Drift Cleanup Phase C** — probe-device + probe-math 수동 트리아지. 13 → 0 warnings, 4 files +63/-5. device: 5x `missing_errors_doc` `# Errors` doc 추가 + 2x `float_cmp` bit-exact sentinel `#[allow]`. math: `many_single_char_names` (quaternion w,x,y,z) + 2x `similar_names` (ZYX Euler sinr_cosp/siny_cosp) + 3x `float_cmp` (zero-dt short-circuit sentinel) 모두 `#[allow]` + RATIONALE. **approx 도입 연기** — 모두 bit-exact sentinel. knowledge_base 인사이트 #5 승격. 대화 규칙 feedback 수용 (존댓말 메모리 저장). 1162 tests 유지 |
| #041 | 2026-04-20 | **TASK-123D Clippy Drift Cleanup Phase D** — probe-robot 수동 트리아지. 54 → 0 warnings, 10 files +118/-14. float_cmp 37건 (15 test 함수, 5 sentinel 패턴) + cast_* 11건 (battery drain / world↔grid 2방향 / test literal) + similar_names 2건 (quadsteer FK) + many_single_char_names (bicycle-model IK) + too_many_lines (shape_with_envelope) + unused_self (max_steer_angle) `#[allow]` + RATIONALE, missing_errors_doc `# Errors` 섹션 추가, items_after_statements const 이동 (실제 fix). **approx 2차 연기** — 인사이트 #5 견고성 확인. workspace 잔여 157건 (Phase E/F/G 대상). 1162 tests 유지 |
| #042 | 2026-04-20 | TASK-123D Post-Commit Review — `b7ee72c` + `0cce979` 재검증. clippy 0 warnings + 1162 passed 재확인. Low finding 1건 (float_cmp triage 요약 "12 test 함수" vs 실측 15곳) 식별, 8 파일 정정 위치 목록. 세션 #043 이월 후 일괄 처리 |
| #043 | 2026-04-20 | **TASK-123E Clippy Drift Cleanup Phase E** — 세션 #042 Low finding 정정 8곳 선행 후 본 작업 수행. probe-localization-reflector + probe-perception-traversal-grid 수동 트리아지. 실측 43 → 0 warnings (localization 18 + perception 25). 5 files. cast_* 30건 SAFETY + fn-level `#[allow]`, similar_names 6건 RATIONALE (Procrustes / AABB / weighted sum / 삼각 거리), manual_let_else 2건 **실제 fix** (let-else 변환), missing_fields_in_debug impl-level `#[allow]` (TraversalGrid cells 생략). **approx 3차 연기** — float_cmp 0건 (`.abs() < TOL` 패턴 선점). knowledge_base 인사이트 #5 "float_cmp 없음" 3분기 추가. workspace 잔여 157 → 114. 1162 tests 유지 |

---

## task_registry.md 이관분 (#074 다이어트, 2026-07-01)

> MS-005 완료 Task(TASK-049/050/104/051)의 거대 비고 셀 원문. registry 본문은 요약+이 포인터로 축약. 원문 바이트 보존.

| TASK-049 | Fleet Server 조립 (core + plugins + WebSocket) | MS-005 | INT-004 | Forge | **Done (2026-06-30 #071, Sage Review Pass)** | TASK-044~048 | `servers/fleet` 런타임 코어(Human 승인 MVP 범위=수직슬라이스): `health.rs`(**RSK-011 RobotHealthSnapshot{grade,battery} 단일값 원자 스왑** — 3 Mutex 분산 해소, envelope/demand 는 포트 노출 시 합류) + `snapshot.rs`(RobotSnapshot 디지털트윈, mode/battery→HealthGrade) + `session.rs`(RobotSession: 포트 소유, reconcile=state/event 드레인→snapshot+task event 반환, dispatch) + `supervisor.rs`(세션 레지스트리 + circuit breaker) + `server.rs`(**FleetServer.tick = ADR-015 §1 Dual-Loop 틱 path: Reconcile→Gather→Decide(scheduler.allocate)→Dispatch→mission complete→EventLog 기록**). 3 plugin Box<dyn> 결선(scheduler 자동 + planner/traffic 보유·plan_route/evaluate_traffic 로 실사용). 38 단위 테스트(통합: ScriptedPort 로 mission 전 라이프사이클 — allocate→dispatch→TaskStarted→TaskCompleted→MissionCompleted + EventLog 검증), clippy 0, fmt clean. **async 런타임 슬라이스 추가 (2026-06-29 #070)**: `fleet_core.rs` `FleetCore` 추출(순수 결정 코어: begin_tick→TickDecision/confirm_dispatch/finish_tick, I/O 무소유) → `FleetServer`(동기) = FleetCore+Supervisor 위임(공개 API·38 tests 무변경) + `runtime.rs` `FleetRuntime`(async) = FleetCore + 퍼-로봇 `RobotActor`(tokio task). 채널 ADR-015 §3: watch<RobotReport>(Actor→Tick) / mpsc<Command>(Tick→Actor, Dispatch oneshot-ack·Interrupt·Shutdown) / mpsc<SafetyEvent>(Fast Path). 브리지=sub-tick try_recv 폴링(블로킹 스레드 0, ADR-015 §5; KB #8 진화경로). **Fast Path seam**(estop rising-edge→즉시 기록) + `interrupt_robot`(운영자, §10). 포트 `advance()` 가산 기본 no-op(SimAdapter override)→런타임 sim-agnostic. `examples/serve.rs`(SimAdapter 3대 end-to-end). 40 tests(+runtime async 2), clippy 0, fmt clean. **planner/traffic 자동결선 슬라이스 추가 (2026-06-29 #070, (d))**: world 주입=Optional `with_world`(graph+zones, 없으면 자동결선 skip→기존 동작 보존). `probe-world::RouteGraph::nearest_node`(pose→노드 스냅). FleetCore에 `WorldContext`(zone_of point-in-polygon·next_hop_zone)+routes/paused/last_grant + `RobotInput.position` + `TickDecision.interrupts`. begin_tick: **per-hop traffic 게이팅**(occupancy=pose zone, request=경로 다음 hop zone → Grant=ZoneEntryGranted 엣지+Resume / Wait·Deny=Pause) + **plan-at-dispatch**(origin=pose 최근접·dest=task.target→planner.plan→route 저장·spec param 부착). 완료시 route 클리어. server/runtime은 position 채움+interrupt 적용. 43 tests(+3 per-hop), world 48, clippy 0. example: 4노드 라인 2로봇 큐잉 2/2 완주. **WebSocket+gRPC 슬라이스 추가 (2026-06-29 #070, (c))**: `serve` 피처(optional probe-proto/tonic/axum, 도메인 빌드는 protoc 불요) — `serve.rs` Command-채널 통합(tick 루프 단독 FleetRuntime 소유, 핸들러 mpsc 명령+broadcast fanout): `ServerCommand`(Submit/Cancel/Status oneshot)+`FleetUpdate`(positions+events) broadcast+`spawn_fleet_loop`+`FleetGrpc`(proto FleetService impl: SubmitMission/CancelMission/GetFleetStatus 실구현, 6 RPC unimplemented)+axum `ws_router(/ws)`. `bin/serve.rs`(gRPC 51061+WS 8081, sim 2대). 도메인: `MissionState::Cancelled`+`Mission::cancel`+`FleetCore::cancel_mission`(soft)+`MissionNotFound`. 오케스트레이션 3 포트에 `: Send`(spawn 위해). serve 45 tests, clippy 0, 바이너리 기동 확인. **잔여 5종 마무리 + 리뷰 (2026-06-29 #070):** hard-cancel(task_robot 추적→CancelTask), GetFleetStatus 리치(RobotSummary/MissionSummary)+GetMissionStatus, ShutdownFleet(graceful), **Fast Path 실 반응**(broadcast estop 버스→전 로봇 즉시 정지, fail-safe), **probe-clock cadence**(FleetCore SimClock+rate/pause). 4 RPC(InitFleet/RunBundle/ListRunBundles/FetchWorkInstructionPack)는 타 마일스톤 unimplemented. `/code-review high` 5수정(cancel clear_route·clock.tick pause 동결·estop 피드백 래치·Lagged fail-safe·TaskSummary proto 어휘). default 44/serve 46, clippy 0, fmt clean. **Review Pass→Done 후보.** 리뷰 노트 3건 이월(task_robot 누수·send 타임아웃·rate hot-loop, 저심각). **VSCode 근본원인=Smart App Control(서명없는 proc-macro DLL 차단)**, RA는 `.vscode` PROTOC로 해결. **Sage Review Pass (2026-06-30 #071):** SAC off 확정 후 클린 빌드 그린 — default 44/serve 46 passed 0 failed, clippy 0(serve --all-targets), 수락 기준(RSK-011 atomic-swap·Dual-Loop·3 plugin·WS/gRPC·EventLog) 충족, 이월 노트 3건 저심각(TASK-134/135 스케줄)→Done 차단 아님. **Master 승인 → Done.** |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | MS-005 | INT-004 | Forge | **Done (2026-06-30 #071, Review Pass)** | TASK-049 | ADR-003 layer 2. MVP=**Producer + Live Rewind seam**(Essence 2결정 Human 승인, 3계층 중 Redis 계층만 — TimescaleDB consumer/File SSOT 별도 후속). 신규 포트 `ports/probe-event-stream`(`EventStream` async-trait publish/read_range + 중립 `StreamEvent{sim_time_ms,kind,payload}` 도메인 무의존, recording RecordPoint 미러 + `MemoryStream` 스텁, 3 tests). 신규 어댑터 `plugins/adapters/eventstream/probe-event-stream-redis`(`RedisEventStream`: XADD `{ms}-* MAXLEN ~` 시간순 id + XRANGE bare-ms inclusive+COUNT, `StreamRangeReply` 디코딩, redis 0.27 tokio-comp+streams no-TLS, **캐시드 MultiplexedConnection**, 3 tests). `servers/fleet` serve.rs: `spawn_fleet_loop`에 `Option<Arc<dyn EventStream>>` — **디커플링 publisher**(bounded mpsc+전용 task, ADR-003 mpsc→XADD): tick 루프 non-blocking try_send, 백프레셔 drop(베스트에포트, SSOT 파일 권위). `to_stream_event`(ProbeEvent→JSON, 실패 시 warn+드롭). bin REDIS_URL 게이트(없으면 in-process 팬아웃만). WS는 기존 broadcast 유지(저지연). deploy docker-compose redis:7-alpine 활성화+healthcheck, .env REDIS_PORT/REDIS_URL. **검증:** port 3/adapter 3(**WSL redis 라이브 라운드트립 실측**)/fleet default 44·serve 47/clippy 0/fmt clean/workspace 0 failed. **`/code-review high`(3 finder) 4수정:** ① conn-per-call→캐시드 MultiplexedConnection(OnceCell), ② read_range unwrap_or_default→누락필드 Codec 에러(fail-loud), ③ to_stream_event serde실패 무로그→warn, ④ 단조성 invariant 문서화. **이월(후속):** XADD `{ms}-*` 단조성=재시작/sim-reset 시 run-scoped key 필요, publisher final-drain 미보장(채널 close 시 암묵 드레인), TimescaleDB consumer/File SSOT/WS-from-Redis/KPI는 별도 Task |
| TASK-104 | ChargerPort + WirelessChargerPort trait + 충전 스케줄링 (Fleet 배정 → 충전 → 복귀) | MS-005 | INT-004 | Forge | **Done (Part A/B/C/D, #072) — TASK-051 E2E 잔여** | TASK-049, TASK-101 | **Part D Done (#072):** FleetCore 전용 에너지 정책(scheduler 바깥 housekeeping, 저SoC 그 로봇에 핀). Essence Human 승인(Q1=FleetCore 전용 에너지 루프 / Q2=플릿-주도 종료 + SimRobot charge 분기). 산출물: 커널 `ChargingStarted`/`ChargingCompleted` 이벤트 2종(20→22 variants) + `RobotInput.battery` + `FleetCore` charger 레지스트리·`ChargeAssignment` 상태머신(Dispatching→EnRoute→Docking→Charging→Releasing) — 저SoC 감지→reserve→nav-to-dock(route/traffic 재사용)→Charge→SoC 목표 관측→release+CancelTask→복귀, 합성 charge 태스크는 mission 스트림 미오염·트립 시 charger 누수 방지 abort. **버그 수정:** `SimAdapter::flush_events`가 battery/velocity 미보고(항상 1.0) → 실측 보고. sim 충전: SimRobot `"charge"` 분기(충전 중 battery 상승, 자기완료 안 함·플릿이 CancelTask로 종료). 양 I/O(server/runtime) battery gather + charger/energy 위임 + `charger_readouts`. 예제 serve.rs 충전 사이클(20%→100%) 실측. **테스트:** fleet_core +6(에너지) / sim +1(charge) / event +2. clippy 0, fmt clean, 워크스페이스 0 failed. **잔여 TASK-051 E2E.** ──── **이전 Essence Human 승인:** 범위=ChargerPort+Fleet 충전 디스패치 슬라이스 / RSK-010+RSK-012 둘 다 / RSK-010=grade Emergency 유지+expected_interlock 플래그(안전 회귀 회피) / RSK-012=`max_regen_accel`+ADR-005 Amendment #4. **Part A(`aa2836f`):** `ports/probe-charger`(ChargerPort state-based ChargeCommand+ChargerReadout, contactor 패턴 sync reconcile + WirelessChargerPort + StubCharger, 9 tests). **Part B(`00f1b53`, RSK-010 Closed):** `mapping.rs::is_expected_charging_interlock` 순수함수 — charge 접촉기 도통+BMS Charging이면 expected(true). **안전 발견:** 모션차단이 AlarmGrade 경로에만 의존(for_grade(Emergency)=0.0 vs Warning=0.5) → grade 다운=주행 허용 회귀. 해법=grade Emergency 유지(모션 0 불변)+표현 플래그(UI 소비 MS-007). 3 tests. **Part C(`9313e94`, RSK-012 Closed, ADR-005 Amendment #4):** `MotionEnvelope.max_regen_accel`(CCL→regen, FULL_STOP/new() 기본 INFINITY로 멈춤보장+기존 동작 보존) + power_envelope CCL 결선 + shaper 정상감속 캡. **비상정지=기계식 브레이크(regen 무관)** 안전 경계. 8 tests, 381 회귀 0. **잔여 Part D:** FleetCore charger 레지스트리 + 저SoC 감지→reserve→충전 미션 디스패치→복귀 + sim 충전 거동. **TASK-051 E2E:** 충전 사이클 + fleet 플로우. FINETECH TCP, In2Power, BmsPort 연동 (구 TASK-050A). **TASK-103 Review inputs**: (1) HealthDemand publish rate 1~5 Hz throttling 의무 구현 (RV-103-09), (2) charging-session UX — 정상 충전 중 `contactor Closed → Emergency` 오탐 방지 presentation contract (RSK-010 / RV-103-02), (3) charge recovery orchestration 본체 범위. **TASK-089B Review input (2026-04-24 #050 각인)**: (4) **회생 제동 CCL 통합** — 현 `MotionEnvelope` 는 단일 `max_accel` 필드라 "discharging accel cap ≠ regen(charging) accel cap" 구분 불가. TASK-104 spec 시점에 (a) `max_regen_accel` 분리 필드 추가 or (b) `PowerEnvelope` 에 regen 전용 DerateTable 추가 검토. BMS CCL (`charge_current_limit_a`) 이 이미 TASK-101 Amendment 로 확보됨 — 남은 작업은 motion 계층 연결. **ADR-005 후속 Amendment 후보** (RSK-012 참조) |
| TASK-051 | Fleet Server E2E 테스트 | MS-005 | INT-004 | Sage | **Done (#073, Review Pass)** | TASK-049, TASK-104 | **Done(#073):** `servers/fleet/tests/e2e.rs` 신규(통합 테스트, 추가 의존성 0) — E2E 10종을 **양 런타임**으로 검증. **async(FleetRuntime+SimAdapter, 실 물리) 5종:** 미션 완주+ZoneEntryGranted / 충전 사이클(20%→≥90%·ChargingStarted+Completed·charger Available 복귀) / 미션+충전 동시 / zone 경합 2/2 완주(데드락 없음) / 미션 취소→Cancelled. **sync(FleetServer+ScriptedPort, 결정 드라이버) 5종:** 미션 라이프사이클 / 취소→CancelTask interrupt+Cancelled / 저SoC reserve+nav-to-dock dispatch / healthy 미충전 / zone 경합 r2 1회 Pause+ZoneEntryGranted. **설계 사실:** sync tick은 advance 미호출+세션 mut 미노출이라 sim 물리 구동 불가(실 어댑터 I/O-driven·advance no-op) → sync는 상태 주입 방식. **Sage Review(/code-review high, 4 finder):** CONFIRMED 2 수정(불필요 `#[allow(dead_code)]` 제거·sync 경합 단언 강화), 나머지 REFUTED/저심각 이월(실시간 sleep=기존 runtime.rs 관례·헬퍼 중복=향후 support 모듈). **62 tests(52 lib + 10 e2e), clippy 0, fmt clean. → MS-005 MVP 9/9 종결.** |

---

## 이관분 (#103 다이어트, 2026-07-20)

> #102까지 누적된 project_state.md 다음시작점·AI 핸드오프 메모, my_state.md 세션 Intent·결정 메모·참조 로그, task_registry.md 비대 Done 셀의 **원문**을 사실 손실 없이 이관한다. 현재 상태는 project_state.md·task_registry.md 본문(요약+포인터). 상세 서사의 1차 SSOT는 각 세션 로그.

### project_state.md — 다음 시작점 (#099~#073, 원문 보존)

**✅ 완료(#099) — TASK-059A 레이아웃 편집기 tracer + ADR-024 명명 + layouts→maps.** 4커밋(`1de8b56` 리네임 소스 · `eb46137` ADR/브리프 · `29d8825` 서버 overlays · `2b40429`+`736448a` 클라 편집기). **① ADR-024**(#097 백로그 D1 해소): 배경/`Map`/레이아웃 3층 명명, 서버·클라 전면 리네임, 하위호환 별칭 없음. 판별력 실증 — `promotion_gates.layout_integrity_passed`(합성 무결성)와 `WorldPackManifest.layout_id`(공유 크레이트·팩 해시 구성요소)는 **의도적 유지**. **② 서버 overlays**(migration 0020): 1:1 단일 문서 GET/PUT, 행 없음=version 0 빈 오버레이(GET이 행 생성 안 함), draft 전용 SQL 술어 가드, 구조검증 422. **③ 클라 편집기**: OpenLayers 최초 실채택(`Projection{units:'m'}` 네이티브 — ADR-023 전제 실증), 뷰 줌 계단=타일 피라미드 해상도 배열 파생, 내장 Draw/Modify/Snap(오버레이+배경 벽 스냅), Command Pattern 델타 이력(ui_spec §4의 스냅샷 기각 준수), 편집기 라우트 lazy 분리(메인 번들 1654→1383kB). **④ ZoneTaxonomy 캐노니컬 개정**(Master 결정): 제약종류축(Physical/Semantic/…) → **운영용도축**(work/route/restricted/charge/wait/safety) — 시안 리뷰가 축 불일치를 드러냄(원인=AI 브리프가 캐노니컬 미확인). **버그 3건(브라우저 구동이 발견)**: setState 업데이터 안 setState → redo 이중적용(undo는 멱등이라 은폐) → useReducer 원자화 / 그리기 완료 더블클릭의 후행 click 이 새 존 선택 해제 → OL `singleclick` / Undo·Redo 접근성 이름 부재. **검증**: 서버 실DB 72 · 클라 vitest 67 · E2E 19/19.

**🆕 #097 리뷰 백로그(이월 — 전체 흐름 코드리뷰):** **B1 users·승인 워크플로우 audit 기록(HIGH)** · **B2 maps.created_by 토큰 유래로(HIGH, #096 근본원인 — 구 layouts)** · B3 audit_log.ip_address 죽은컬럼 · B4 WI 액션 라우트 If-Match · C1 서버 8종 CRUD 스캐폴드(매크로/제네릭) · C2 클라 MasterFormDialog 래퍼(8뷰 prop 복붙) · C3 CrudTable 제네릭화(9뷰 이중캐스트) · C4 경로 타입/레지스트리(A1 근본) · ~~D1 layouts↔map↔배경 3중명~~ **→ ADR-024 로 해소(#099)** · D2 DTO 접미사 규칙 통일 · D3 EditStep 동명 인터페이스 분리 · D4 소소(chip 헬퍼·인스턴스 i18n 키). **B1·B2는 관제 상세 전 Forge 세션(TASK-154 묶음) 권장.** 상세 = 세션 로그 #097.

**✅ 완료(#097) — 기준정보 전체 흐름 코드리뷰 + 실기능 버그 2건 수정.** Master 지시 = 한 축 아닌 흐름 관통(클라→DTO→서버→DB·역방향·이벤트) 중복·적절성·네이밍 점검. 3스트림 병렬 리뷰 + 상위 직접 검증. **판정 = 흐름 골격 건강**(codegen 드리프트 0·ETag/Paged 균일·SQL 가드·낙관락·폼 미표시 필드 보존 일관). Master 결정(3택→옵션1) = **버그 2건만 수정, 나머지 백로그**. **A1(HIGH)** `JobTemplatesView` 잘못된 `/work-instruction-packs`(→`/work-instructions`) — PackRef 스텝 팩 영구 미노출 수정. **A2(MED 잠복)** WI `update()`가 zone_binding NULL 소실(#096 created_by 동형) — update 미터치로 수정, create만 설정. **회귀 2건**(서버 `crud.rs` zone_binding 보존·클라 E2E PackRef 노출). openapi 재생성(doc 주석→description). 검증 클라 tsc·lint·vitest 67·E2E 16/16 · 서버 fmt·clippy -D·실DB 전체(crud 8 포함) 그린. 코드 커밋 대기.

**✅ 완료(#096) — 기준정보 잔여 2종 Done → 기준정보 9/9 완결.** Master 결정(스코프 4택→옵션1) = **작업양식 풀스택 완결 + 배경 얇은 카탈로그**. **배경(Map)**: 순수 클라 `BackgroundsView`(Pattern A on `/layouts` + world_pack 버전/해시 계보 읽기전용 + 이연 배너) — 임포트·타일 미리보기·MapLibre 편집기는 명시 이연(TASK-138/059, RSK-014). **작업양식(JobTemplate)**: 풀스택 — 서버 migration 0018(mission_skeleton JSONB+version 낙관락)·`job_templates.rs`(구조 검증 422)·mod/app/openapi 등록·마이그레이션 카운트 17→18·crud 테스트 / 클라 `MissionSkeletonEditor`(tracer 스텝 리스트, Primitive/PackRef, 위·아래 이동)·`JobTemplatesView`·`jobTemplateMeta`(원본 필드 보존). **통합 Sage(8앵글) HIGH 1 수정**: 배경 편집이 매 저장 `created_by:null` 전송→외부 생성 배경 소유자 소실(058D 보존 규칙 위반)→`originalCreatedBy` 보존. **검증 전부 그린**: 클라 tsc·lint·vitest 67 / 서버 fmt·clippy -D·실DB(lib 32·crud 7·auth 8·lifecycle 8·list_contract 4·ota 3·world_packs 3) / E2E 15/15(신설 배경·작업양식 2).

**✅ 완료(#095) — TASK-137 작업지시서 클라 포션 Done (서버+클라 통합 Sage Pass).** W1 시안 리치 에디터 재작업 리뷰 클린 → **클라 신규 5종**(`workInstructionMeta`·`ApprovalWorkflowHeader`(BR-SOL-08 확인 다이얼로그)·`InstructionStepEditor`(Draft 리치 스텝, 위·아래 이동 재정렬)·`WorkInstructionDetailPanel`(PackDetail+ETag·편집/읽기·submit/approve/reject/clone/delete)·`WorkInstructionsView`(마스터 목록+생성+상세)) + 라우트(placeholder 분리) + i18n 3언어 + E2E 승인 라이프사이클. **임피던스 정합**: 리스트=useCrudResource / 생성·상세·액션·삭제=apiClient 직접(PackDetail 중첩). **통합 Sage(8앵글) — HIGH 1·MEDIUM 1 수정**: ⓐ **서버 `delete` FK 순서 버그**(팩을 스텝보다 먼저 삭제 → 스텝 있는 팩 삭제 시 FK 위반 422 — #094 스코프 B 결함, cleanup DELETE 상태 미단언으로 놓침. E2E가 표면화) → 스텝 먼저 삭제(같은 tx)+`crud.rs` 204 회귀 가드 ⓑ 생성/clone 자동선택이 사용자 재정렬 시 페이지 밖→편집기 미개방 → `revealNewest`(최신순 스냅). LOW 2 수용(본문 비어있음 미강제·copied setTimeout=React18 no-op). **검증 = 클라 tsc·lint·vitest 67·E2E 13/13 · 서버 fmt·clippy -D·실DB 전체(auth 8·crud 6·lifecycle 8·list_contract 4·ota 3·world_packs 3·e2e 1) 그린.** **이월(§F)**: required_capabilities·승인이력 UI·버전 계보 패널·첨부(스코프 A)·zone_binding.

**✅ 완료(#094) — TASK-155 조직 뷰 Done + TASK-137 작업지시서 서버 Done + 콘텐츠 모델 설계 확정.** ① **TASK-155**(조직 기준정보, 풀스택 Pattern A) — migration 0016+entity+뷰+i18n+E2E, 검증 그린(클라 67·서버 실DB 9/9·E2E 12/12), Sage 결함 0. 커밋 `f8d796d`/`42bf1e2`. ② **TASK-137 서버**(스코프 B — 승인 워크플로우 Draft→Review→Approved+clone·서버 SHA-256 해시·**BR-SOL-08 계보 자동 비활성**·migration 0017 family_id·Draft 전용 편집), 검증 clippy -D클린·실DB lib 32/crud 6/list_contract 4·fmt. 커밋 `915cef9`/`4731022`. **정정**: TASK-155 때 놓친 마이그레이션 카운트 lib 테스트를 카운트 중립화. ③ **작업지시서 콘텐츠 모델 확정**(design_decisions_task_command §F): **리치=작업지시서 / 구조 스텝=작업양식** 책임 분할 → WI Pack=로봇이 읽는 해석형 리치 가이드(Opt 1). **"이행 가능=활용 조건 합성"**(Capability는 한 축) → required_capabilities·매칭·활용 조건 일체 = 관제(MS-006) 이월. W1 시안 재작업 브리프 v2 작성.

**✅ 완료(#093) — 이월 백로그 정리 (클라 5건 + Sage 리뷰 반영, Done).** Master 선택(브리핑 4택)으로 세션 방향 확정, 보류 3건은 **TASK-154**(Solution 서버 백로그 스위프 — 쓰기 역할 티어·seed_pose·admin 가드·target 허용목록·promote 병렬화·**전이 응답 ETag 통일**)로 격상 등재. **구현** = ① `useWorldPacks` 훅(3곳 복제 제거·최신순 통일·키 전환 시 캐시 폐기+truncated 신호) ② 탭 사전 lazy 활성화+실패 시 탭 재진입 재시도(리마운트 재조회 제거 유지) ③ act 명시적 sync 모드('apply'/'reload'/'none')+`putWithMeta`(PUT 2종 응답 직반영, clone 구 화면 재조회 생략) ④ Playwright storageState 로그인 1회화(모듈 기준 절대 경로) ⑤ `FormDialogFrame` 골격 추출(CrudFormDialog 래퍼화·SW 업로드 복제 프레임 제거). **Sage /code-review high**: 8앵글 28후보→검증 CONFIRMED 9·PLAUSIBLE 5·REFUTED 2, 상위 10건 Master 승인 후 전건 반영/등재. 이월 = usePagedList 일반화(다음 소비자 때). **검증 = lint·build·vitest 67·E2E 11/11 그린.** 커밋 `922b950`/`263b2b2` 푸시.

**✅ 완료(#092) — TASK-058E 솔루션 라이프사이클 (Done, Sage Review 반영).** 스코프=C안(Master 승인): **서버** = migration 0015(승격 축 lifecycle·layout_integrity 5번째 체크·배경당 단일 라이브 partial unique) + promote(서버 평가형 게이트+원자 스위칭, Admin 전용, retired 재승격=롤백) + clone + live/retired 불변(배정만 예외) + 재핀(draft·same-layout 검증) + audit_log 최초 배선(history API). **클라** = SolutionsView·SolutionDetailView(J5 탭 4종)·PromotionGateDialog(J6 강제 승인)·VersionLineagePanel(J2)·solution:promote(Admin만)·i18n 3언어. **Sage /code-review high 확정 10건 전건 반영**(핵심: 실행 중 라이브 스위칭 409 · set_profile draft 전용 · 게이트 자가신고 위조 차단 · start Live 자격=lifecycle(실패 promote가 시작 자격 뺏던 결함 해소) · 클라 412 conflict 안무 · SW 핀 사전 밖 보존). **검증 = 서버 실DB 그린·클라 vitest 67·E2E 10/10.** 커밋 `92854e7`/`3260058`. 이월 = 탭 사전 리프트·useWorldPacks·서버 쓰기 역할 티어(Forge) — 세션 로그 #092.

**✅ 완료(#092) — TASK-151 CI 액션 Node 20 deprecation 선제 상향 (Done).** `ci.yml` 단일 파일(`90f7051`): checkout v4→v7(3곳) · cache v4→v6(2곳) · setup-node v4→v7(1곳) — changelog 전수 확인, 우리 워크플로우 해당 breaking change 없음. **setup-protoc = (a) 경고 수용**(업스트림 main조차 node20 실측 → (b) SHA 핀 무효, (c) 수동 설치는 3-OS 분기 부담; deprecation = 차단 아닌 Node 24 강제 실행) + ci.yml 인라인 추적 주석. **수락 기준 충족 = develop CI 5잡 전부 그린**(Rust 3-OS·WASM·Client).

**✅ 완료(#091) — Fable 5 아키텍트 종합 리뷰 (코드 변경 0, 문서만).** Master 지시로 프로젝트 진행과 별개 수행. 병렬 Explore 3전선(core/ports 35 trait · plugins/servers 조립 14 plugin · 클라이언트/계약) + 설계 문서 교차 검증. **평가 기준 = "계획 등재분은 OK"(Master 결정)** → 판정 "계획-코드 정합 중간 단계". 산출: **TASK-152**(ports API 표면 경화 — semver 이행 장치, OQ-DM-002 해소 경로 포함, 트리거=첫 실어댑터/다운스트림 전) · **TASK-153**(Fleet 실시간 채널 계약화 + `/fleet?robot=` 딥링크 배선, 트리거=관제 상세 전) · 문서 정정 4건(domain_model **v1.3** §1 ADR-016 정합 + RobotAdapter→FleetInterfacePort 표기 정리 / ADR-019·다운스트림 가이드 Profile B·D "계획"→"본체 가용, 절차 문서화 잔여" / tech_stack rumqttd·rumqttc·VDA5050 미도입 표기(구현=TASK-142) / milestone_registry MS-002 범위 주기) · **KB #13**(YAGNI 예외 = API 형태 속성). 강점 확인 = Fleet 오케스트레이션 포트 3종 진짜 확장점·FleetInterfacePort 프로토콜 중립·Capability 개방 스키마·계약/리뷰 규율 상위권. 상세 = 세션 로그 #091.

**TASK-058E(솔루션 라이프사이클 뷰) 범위:** 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭) + Promotion Gate(Layout Integrity 포함) + 복사(clone) + VersionLineagePanel(J2 시안, 배경/WI/SW 버전 계보). ADR-020 핀 통일 상태 모델(Draft→Live⇄스위칭→Retired). 신규 패턴(탭 상세·게이트 체크리스트) → JIT 시안 확인 판단. 이후 솔루션 그룹 → 관제 상세(§13).

**✅ 완료(#090) — TASK-058D 로봇·페이로드 Pattern B (Done).** **Master 결정 2건**: JIT 시안=기존 임포트 선택 → RobotMasterDetail 캔버스가 DesignSync(design-system 타입) 밖임 확인 → **스펙+디자인시스템 토큰으로 진행**. **구현(순수 클라·서버 변경 0)**: 서버 4종(robot_models/instances·payloads/instances) 완비 재사용 → `RobotsView`(모델 factsheet+능력 Chip Autocomplete)→`RobotInstancePanel`(model_id 필터·능력 오버라이드·운영 딥링크) · `PayloadsView`(instance_tracking 게이팅)→`PayloadInstancePanel`(상태 칩·운영 딥링크) + `CrudTable` onRowClick/selectedRowId 확장 + `InstanceRuntimeLink`(§10.5 재사용, 헤더="운영"·런타임 복제 금지) + 라우트 2종 + solution i18n 3언어. **AI 스코프 판단**: robot_instances에 seed_pose 필드 부재 → "초기 위치(시드/미지정)" 영속은 서버 확장 이월, 현재는 등록정보+"운영" 딥링크(§11.3). **검증 = 클라 build/lint/vitest 67·E2E 8/8**(신설 로봇·페이로드 2 + 회귀 단언 2, Docker+캐시 serve 실서버 관통). **Sage /code-review high 9건 확정·전건 반영**: 능력 비문자열 보존(`capabilityList` 신설 — 이름만 고쳐도 구조화 능력이 지워지던 데이터 손상 차단, 058C "강제 변환 제거"와 동형) · `max_usage` int32 검증(장비용 소수 허용 규칙 오용) · 액션 셀 stopPropagation(편집 클릭이 상세 패널을 닫던 문제) · freeSolo 중복 제거 · 추적 off 경고 · `useMasterDetailSelection` 추출 · `CrudTable.title` 옵셔널. **선택 수명 1건은 되돌림** — 최초 수정안이 디바운스된 필터가 직전 선택을 지우는 레이스를 유발(E2E가 잡음), 원 finding이 과대평가였다고 판단.

**✅ 완료(#089) — TASK-058C 장비 동적 폼 + SW 패키지 뷰 (Done, Sage Review 반영).** **Master 결정 4건**: 스코프=단순 CRUD(2-tier 이월) · 동적 폼 스키마=**서버 제공**(`GET /equipment-types`) · JIT 시안=프롬프트→Master 제작 · AGENTS.md 그대로 커밋. **시안 J3/J4 리뷰 클린**(콘텐츠 확정 3건 서버 스키마 반영 — 반송 방향 3종·전압/속도 필수). **구현**: `schemaSpec`+`SchemaFields`(JSON Schema 동적 폼 공용 — `x-unit` 어도먼트·`x-field-order`) + EquipmentsView 동적 폼(no-schema JSON 폴백) + SwPackagesView/업로드 다이얼로그(multipart+Ed25519 검증 표시·해시+검증 칩) + **공통 훅 3종 추출**(useCrudGridModels·useDebouncedCallback·patchFilter — 058B 백로그 이행) + **E2E 3종 신설**(장비 동적 폼 / SW 업로드 성공[E2E 픽스처 키 실서명]·실패 배너) + `e2e/helpers.ts`. **Sage /code-review high 10건 확정·8건 반영**: 스키마 도착 레이스(로드 게이트) · 미등록 타입 강제 변환 제거(데이터 손상 차단) · 업로드 에러 422 구분 · 타입 전환 JSON 재시드 · 파일 재선택 · enum 원문 보존 · 256MiB 마진 · no-op 필터 가드. **검증 = 서버 실DB 58·클라 59·E2E 6/6 그린.** 이월 = 세션 로그 #089 리뷰 백로그(서버 target 허용목록=Forge 등).

**✅ 완료(#088) — TASK-058B 사용자 관리 뷰 + 실서버 E2E (Done, Sage Review 반영).** **Master 결정 3건**: IA-Q1 = `users:manage` 신설(A안) · JIT 시안 생략(Pattern A 재사용) · 논리삭제 기본 Active 필터. **Master 지시 2건**: 부트스트랩 기본 admin/admin(env 미설정 시) + 예약 사용자명(admin·역할명 4종, 대소문자 무시) 생성/개명 422. **구현**: UsersView(역할/상태 필터·비번 로테이션·412 안무·자기삭제/삭제행 아이콘 비활성) + `useCrudEditDialog` 추출(Equipments 리팩터 포함) + **Playwright 실서버 E2E 하네스 신설**(`client/e2e/`, 3 시나리오) + `useCrudResource` initialQuery/함수형 setFilters + CrudTable editableRow/deletableRow(컨텍스트 액션 셀). **E2E가 발견한 실버그**: `sidebarOpen:true` 초기값 → 열린(안 보이는) temporary Drawer Modal이 #root aria-hidden → 앱 전체 접근성 트리 소실 — uiSlice 초기값 + SideNav `open && !isDesktop` 근본 수정. **Sage /code-review high(8앵글) 10건 확정·전건 반영**: 시더를 "활성 Administrator 부재 시만"으로 게이트(개명→재시작 admin/admin 재시드 백도어 차단 + 마지막 admin 삭제 복구 부수효과) · keep-own-name 정확 일치('admin'→'ADMIN' 차단) · 반변수 env 폴백 경고 · 필터 stale 클로저(함수형 setFilters+필터 단일소스) · 삭제행 편집 데드엔드 · 비번 min 바이트 단위(서버 정합) · 컬럼 참조 안정화(컨텍스트 셀) · 예약검사 404 계약 정렬 · 경고 스팸/기동 bcrypt 제거 · SideNav 근본 수정. **검증 = 서버 실DB 56 tests·fmt/clippy 클린·클라 build/lint/vitest 52·E2E 3/3 그린.** 이월 = 세션 로그 #088 리뷰 백로그.

**✅ 완료(#087 종반) — TASK-058A Sage 리뷰 + 반영 → Done.** /code-review high(파인더 8앵글 41후보 → 검증 CONFIRMED 17·PLAUSIBLE 6·REFUTED 4). Top10 전부 + 다듬기 반영: **원자 If-Match**(선검사→UPDATE/DELETE WHERE 술어, TOCTOU 소멸) · **version 유래 ETag**(layouts/solutions) · **타입형 필터 ExactKind**(대문자 UUID 무음 0건→네이티브 바인드, 오값=400) · OFFSET checked_mul→400 · **설정 메뉴 SideNav 복원** · 삭제 If-Match+412 UX · 페이지 클램프 · getForEdit 에러 토스트 · **화이트리스트 스윕 테스트**(10 엔드포인트 전 칼럼) · **openapi.json 드리프트 테스트 + CI gen:api 가드** · crud.rs 플레이크 픽스 · DataGrid 참조 안정화·디바운스 클린업·footerCaption 배선 등. 리뷰 백로그(의도적 이월) = 테스트 헬퍼 common 승격·라우트-navConfig 단일화·useCrudEditDialog(058B)·RFC 7232 목록. 검증 = 실DB 47·클라 51 tests 그린. 커밋 분리 원칙 준수(소스/문서 분리 — 직전 혼입은 리뷰 지적으로 기록).

**✅ 완료(#087 후반) — TASK-058A 구현 (커밋 예정, Review 대기).** **Master 결정 2건**: G1 계약 = **스키마 우선**(utoipa ToSchema → `servers/solution/openapi.json` → `npm run gen:api` → `client/src/api/generated.ts`; coding_convention "API 계약" 절 신설) · 기준정보 라우트 = **`/master/*` 확정**(IA-Q4 해소). **서버**: `page.rs`(Paged 봉투·ListSpec 화이트리스트·QueryBuilder — 미허용 sort/filter=400) + ETag/If-Match 낙관 잠금(`PreconditionFailed` 412) → 11종 list 전환 + 8종 ETag, `list_contract.rs` 통합 테스트 2종, **실DB 47 tests 그린**(Docker postgres). **클라**: `useCrudResource` + `CrudFormDialog`(rhf+zod, 시안 정합)+`ConfirmDeleteDialog`+스토리 6종 + CrudTable 컨트롤드 서버 정렬/페이징 + SideNav 3섹션 트리 + 전 IA 노드 라우트(Placeholder) + `solution` i18n ns(한/영/중) + **장비 레퍼런스 뷰**(트레이서 불릿). build/lint/vitest 50 그린. deps 추가: utoipa(서버) · react-hook-form/zod/@hookform/resolvers/openapi-typescript(클라).

**✅ 완료(#087) — TASK-141 캐노니컬 반영.** design_decisions §1~13 + ADR-020/021/022 → ① **ia_map v1.0 신설**(3섹션 IA 사이트맵·SideNav 트리·노드별 RBAC·화면↔데이터소스·패턴 매핑, 구 #078 Draft 대체) ② **ui_spec v2.0**(AppBar 탭 폐지+SideNav 3섹션 §2 · 기준정보 패턴 카탈로그 §3.1.1 · 솔루션 라이프사이클 핀 통일 §3.1.2 · 배포 하이브리드 §3.1.3 · 비교 이동 §3.1.5 · 관제 라이브 셀렉터+통합 타임라인 §3.2 · 규칙 뷰 신설 §3.5 · 편집기=배경 핀+오버레이 §4) ③ **domain_model v1.2**(Map(배경) 애그리거트가 구 Layout 대체 · Solution=핀 합성 소유자+승격 축+불변식 · Organization/JobTemplate/MissionGroup 신설 · OrderPattern 소유 HostSim→Solution 이관 · Task StepKind · RunBundle=핀 매니페스트) ④ adr_registry 020/021/022 "반영 완료" 표기 ⑤ 데이터모델 상세 이월(OQ-DM-008/009) + task_registry 141 Done/058A 비고 갱신. 코드 변경 0(문서만). 라우트 경로(`/master/*` 등)는 잠정 — 058A에서 확정.

**✅ 완료(#086) — 1차 뎁스 시안 완성 + 게이트 해제.** #085 이월 해소(수정 5건 확인·§11 확정 3건·Claude Design 18파일 정리) + 미제작 6종(규칙/분석/솔루션 관리/비교/승격/배포) 프롬프트→제작→**전수 리뷰 클린** + §12 확정(벤치마크=비교 소속·배포=하이브리드·조직=중립 라벨) + 다듬기 4건 재검증 + **구현 전략 §13**(순차 구현 로그인→기준정보→솔루션→관제 + JIT 시안 — 2차 시안 34건 전량 선행 안 함, 신규 패턴만 착수 직전). 2차 백로그 트리 = 세션 로그 #086. 코드 변경 0.

**✅ 완료(#084) A — CI 정식 수정 2건.** **TASK-147** Done(`ci.yml`에 chromium 설치, storybook vitest=실제 Chromium) + **TASK-148** Done(`safety_thread::brake_binding_engages_on_estop` heartbeat 폴링으로 결정론화). develop CI 전 잡 그린 검증.

**✅ 완료(#084) B — 대량 디자인 이터레이션(문서만).** AppShell 메뉴 완결성 점검 → 근본 논의 다수. **결정 누적 = `design_decisions §7~10`.** (1) **ADR-020 본문 개정**: 축4·5 "참조/스냅샷 분리"→**"핀 통일"**(Draft·Live 배경 버전 핀, 게이트=검증+전환·빌드없음, 명시 "배경 업데이트", Run Bundle에 상시규칙 핀). 구현 전이라 Amendment 아닌 직접 개정. (2) **SideNav 확정**: 운영=관제·**규칙**·분석 / 기준정보 9종=**조직**·사용자·배경·로봇·장비·페이로드·작업지시서·작업템플릿·SW. (3) **규칙**(OrderPattern)=솔루션 소유·운영 배치(셀렉터 필수), §1 근거 "3서버→3접근모드". (4) **조직**=그룹/식별 라벨(격리 아님, 테넌시 파킹). (5) **기준정보 UI 패턴 카탈로그**(§10, 2 아키타입 A/B)→TASK-058A 입력. 배경 라벨=역할 기반(맵/CAD·도면·BIM 소스 중립). 기준정보 9종 시안 프롬프트 작성. KB #12 승격. **다음 = 기준정보 시안 세부 콘텐츠 다듬기 + 운영 그룹 논의 계속. TASK-141 게이트 유지.**

**#080 완료: 시안(Claude Design) 검토 → 도메인 모델 결정 ADR-020 (코딩 없음).** TASK-058A 착수 전 Master가 만든 시안(프로젝트 "프로브")을 DesignSync로 임포트·검토 → **맵/레이아웃 누락** 발견 계기로 솔루션↔레이아웃 도메인 재정련. 결정(ADR-020, Accepted): 하이브리드 레이아웃(배경 마스터 공유참조 + 오버레이 솔루션 소유) · 재사용=복사 · 현장당 단일 라이브 + 게이트=전환 관문 · Draft=참조/Live=불변 Run Bundle(무음 전파 소멸 + Replay 아티팩트) · 배경 버전 불변+해시 핀 · 게이트 Layout Integrity 일반화. 현행 ui_spec(솔루션 전용 레이아웃)과 상충 → **TASK-141**(스펙/IA/시안 반영) 신설.

**#079 완료: Fable 5 프로젝트 전반 리뷰 (코딩 없음)** — 논평 요약은 세션 로그 #079. 조치: **RSK-014**(depth-first 순서 리스크, 트리거 3종) 신설 + 트립와이어 Task 등재: **TASK-138**(맵 스파이크 — TASK-059 필수 선행) / **TASK-139**(결정론 회귀 CI — MS-006 착수 전 조기 권장) / **TASK-140**(clippy unwrap 게이트 — 실드라이버 필수 선행). 해당 트리거 Task 착수 판단 시 자동 점검 대상.

**#078 완료: TASK-058 분해(A~E) + registry/milestone/state 반영. 코딩 없음(분해 반영만).**

**부트스트랩 메모:** serve 기동 시 `BOOTSTRAP_ADMIN_USERNAME`/`BOOTSTRAP_ADMIN_PASSWORD` env로 첫 admin 시드(소스에 시크릿 무저장). dev 데이터티어 = `deploy/` compose(postgres). 서버 env: `DATABASE_URL`·`OTA_PUBLIC_KEY`·`JWT_SECRET`(≥32B)·`PROTOC`.

**(#076) MS-007 Slice 0 + Foundation Sprint(P1~P4) + i18n + Claude Design 연동 완료 (develop 8커밋 그린).**

**#074 완료 요약(`.cowork` 다이어트):** project_state 119KB→22KB / my_state 89KB→5KB / task_registry MS-005 거대셀 요약 / `state_archive.md`(Log) 신설로 과거 서사 바이트 이관(사실 손실 0) / Context Loading Guide에 역방향 인덱스+archive 등록 / ADR-013 "(최종)" 구 트리→ADR-016 포인터(Rule 1). ADR-004/006/015는 #061/#062에서 이미 정리됨(무변경).

**후속 이월(저심각):** TASK-134 고급 traffic(priority/예약/head-on 데드락), TASK-104 실드라이버(FINETECH/In2Power)·Releasing 타임아웃·opportunity charging, e2e 테스트 헬퍼 `tests/support.rs` 추출(2번째 통합 테스트 생길 때).

- ✅ **완료(#073): TASK-051 Fleet Server E2E** — `servers/fleet/tests/e2e.rs` 신규(통합 테스트, 추가 의존성 0). **async(FleetRuntime+SimAdapter, 실 물리) 5종**: 미션 완주+ZoneEntryGranted / 충전 사이클(20%→≥90%·ChargingStarted+Completed·charger Available 복귀) / 미션+충전 동시 / zone 경합 2/2 완주(데드락 없음) / 미션 취소→Cancelled. **sync(FleetServer+ScriptedPort, 결정 드라이버) 5종**: 미션 라이프사이클 / 취소→CancelTask interrupt+Cancelled / 저SoC reserve+nav-to-dock dispatch / healthy 미충전 / zone 경합 r2 Pause+ZoneEntryGranted. **설계 사실**: sync tick은 advance 미호출+세션 mut 미노출 → sim 물리 미구동(실 어댑터 I/O-driven·advance no-op), 상태 주입 방식이 sync E2E 정석. **Sage 리뷰(/code-review high, 4 finder)**: CONFIRMED 2 수정(불필요 `#[allow(dead_code)]` 제거·sync 경합 단언 r1=0/r2=1 강화), REFUTED(충전 타이밍 오산·cancel 동기 전이·spec 실사용·헬퍼 doc-comment 비대상), 이월(실시간 sleep=기존 runtime.rs 관례·헬퍼 중복). 62 tests(52 lib + 10 e2e), clippy 0, fmt clean. **→ MS-005 MVP 종결.**

### project_state.md — AI 핸드오프 메모 (#096~#071, 원문 보존)

- **세션 #096 (2026-07-18, 기준정보 잔여 2종 Done → 9/9 완결)**: **배경**=순수 클라 얇은 카탈로그(`BackgroundsView`, `/layouts`+world_pack 계보, 임포트·미리보기·편집기 이연=TASK-138/059). **작업양식**=풀스택 Pattern A(migration 0018 mission_skeleton JSONB+version, `job_templates.rs` 구조검증, `MissionSkeletonEditor` tracer 스텝 리스트 Primitive/PackRef). **환경 메모**: openapi 재생성=`cargo run -p probe-solution-server --bin openapi > openapi.json`+`npm run gen:api`, 마이그레이션 추가 시 **lib `MIGRATION_COUNT` 수동 bump 필수**(#094 교훈 반복). 통합 Sage: 배경 created_by 소실 수정. **다음(#097)=미정 3택**(솔루션 그룹/관제(Forge 선행)/TASK-138). 상세 = 세션 로그 #096.
- **세션 #095 (2026-07-18, TASK-137 작업지시서 클라 Done)**: 마스터-디테일+승인 워크플로우+리치 스텝 신규 5종 + i18n 3언어 + E2E 라이프사이클. **통합 Sage가 #094 서버 결함 표면화·수정**: `delete`가 팩을 스텝보다 먼저 지워 FK 위반(스텝 있는 팩 삭제 불가) → 스텝 먼저 삭제+crud.rs 204 가드. 생성/clone 최신순 스냅(재정렬 시 편집기 미개방 해소). **환경 메모**: E2E=Docker postgres→serve(env DATABASE_URL·JWT_SECRET·OTA fixture)→playwright, 13/13. **다음(#096)=미정**(기준정보 잔여/TASK-138/솔루션 그룹/관제 4택). 상세 = 세션 로그 #095.
- **세션 #094 (2026-07-17, 기준정보 잔여 스위프 → 작업지시서)**: **TASK-155 조직 뷰 Done**(풀스택 Pattern A, Sage 결함 0) + **TASK-137 작업지시서 서버 Done**(스코프 B — 승인 워크플로우·SHA-256 해시·BR-SOL-08 계보·family_id migration 0017). **작업지시서 콘텐츠 모델 확정**(design_decisions_task_command §F): 리치=작업지시서/구조 스텝=작업양식, "이행 가능=활용 조건 합성"(Capability 한 축), 활용 조건 일체=관제 이월. **다음(#095) = TASK-137 클라** — W1 시안 리치 에디터 **재작업 선행**(브리프 v2), 이후 WorkInstructionsView. 커밋 4개(f8d796d·42bf1e2·915cef9·4731022) 로컬. 상세 = 세션 로그 #094.
- **세션 #093 (2026-07-17, 이월 백로그 정리)**: 클라 5건(훅·사전·act·E2E·프레임) + Sage high 10건 반영, **TASK-154 신설**(서버 이월 6항목). E2E는 이제 storageState 로그인 1회. 상세 = 세션 로그 #093.
- **세션 #091 (2026-07-16, Fable 5 아키텍트 리뷰)**: 코드 변경 0. **TASK-152/153 등재**(task_registry "#091 트리거 게이트" 섹션 — 152=ports API 표면 경화(첫 실어댑터 전), 153=Fleet 실시간 계약화(관제 상세 전)) + 문서 정정 4건(domain_model v1.3·ADR-019 B/D·tech_stack MQTT·MS-002) + KB #13. **다음(#092) = TASK-151 → 058E**(변동 없음). 참고: TASK-138·139 트리거 도래 중 — 058E 전후 착수 판단. 코드 실사 참고 사실(SimRobot=점질량 Fidelity Low·robot factory 다수 arm stub·클라 뷰당 ~350줄 복제 — 전부 계획/백로그 커버)은 세션 로그 #091 리뷰 요약 참조.
- **세션 #090 (2026-07-15, TASK-058D Done)**: 로봇·페이로드 Pattern B 마스터-디테일 신설 — **서버 완비(4종)라 순수 클라 작업**. RobotsView→RobotInstancePanel(model_id 필터·`key={model.id}` 재마운트로 초기 필터 고정) · PayloadsView→PayloadInstancePanel(payload_id 필터·instance_tracking=true만 개체 tier). CrudTable에 onRowClick/selectedRowId 추가. InstanceRuntimeLink(§10.5, "/fleet?robot=|payload=serial"). **다음(#091) = 058E**(솔루션 라이프사이클). **E2E 기동법**: Docker Desktop→`docker compose -f deploy/docker-compose.yml up -d postgres`→캐시 `target/debug/serve`(env: DATABASE_URL·JWT_SECRET·OTA_PUBLIC_KEY 픽스처키·BOOTSTRAP admin/admin)→`npx playwright test`. E2E 판정 = 다이얼로그 닫힘+행 등장(연속 생성 시 토스트 스택 strict 위반 회피). **Sage 리뷰 9건 전건 반영 완료** — 폼이 못 보는 값(비문자열 능력·런타임 필드)은 저장 시 원본 보존이 이 프레임의 규칙(`capabilityList.mergeCapabilities`). **이월(중요)**: robot_instances.seed_pose 서버 필드(Forge) · 인스턴스 override 동적 폼(058C schemaSpec 재사용) · 마스터-디테일 **레이아웃** 공통화(3번째 Pattern B 뷰에서 — 선택 로직은 `useMasterDetailSelection`으로 이미 공통화).
- **세션 #089 (2026-07-15, TASK-058C Done)**: 장비 동적 폼(서버 스키마 SSOT — `GET /equipment-types`, 클라 목록은 폴백 강등) + SW 업로드(`apiClient.postForm`). E2E 실행법 동일(`npm run e2e`) — **SW 성공 경로는 서버를 픽스처 OTA 키로 기동해야 돔**(playwright.config 헤더, 아니면 자동 skip). **다음(#090) = 058D** — Pattern B 마스터-디테일 JIT 시안 확인부터. 리뷰 이월: CrudFormDialog 프레임 재사용 슬롯화 · 서버 target_device_type 허용목록(Forge) · schema minimum 매핑 — 세션 로그 #089. 종반 신규 등재 = **TASK-149**(서명 발급 CLI+키 관리, MS-008 선행 갭) · **TASK-150**(배포 개방성 — 설치 매니페스트+신뢰 모델, Master 방향=타사 SW 수용).
- **세션 #088 (2026-07-15, TASK-058B Done)**: 사용자 뷰 + `users:manage` + useCrudEditDialog + **Playwright 실서버 E2E**(`client/e2e/`, `npm run e2e` — Docker postgres + `cargo run --bin serve` 선기동, config 헤더 참조) + 부트스트랩 admin/admin(활성 admin 부재 시만 시드) + 예약 사용자명. Sage 10건 전건 반영. **다음(#089) = 058C** — 착수 시 useCrudGridModels/useDebouncedCallback 추출 + JIT 시안(동적 폼·업로드 신규 패턴) Master 확인. 리뷰 이월: E2E storageState 로그인 1회화 · 서버 자기삭제/마지막 admin 가드(Forge) · 예약명/비번정책 계약화(openapi 주석) — 세션 로그 #088.
- **세션 #087 (2026-07-14, TASK-141 Done + JIT 시안 + TASK-058A 구현)**: ① TASK-141 — 캐노니컬 3종(ia_map v1.0 / ui_spec v2.0 / domain_model v1.2) + ADR 표기 (`8cdf279`) ② JIT 시안 2장(CrudFormFrame·VersionLineagePanel) 프롬프트→제작→리뷰 클린(다듬기 1건: "능력"→"기능") ③ **TASK-058A 구현 완료(Review)** — 스키마 우선 계약 + G1 페이지네이션(11종) + 낙관 잠금 + 클라 프레임(useCrudResource/CrudFormDialog/CrudTable) + 3섹션 셸 + 장비 레퍼런스 뷰. 실DB 47 tests·클라 vitest 50 그린. **다음(#088) = 058A Sage 리뷰 → 058B**(브라우저 E2E 포함). 잔여 극경미: 시안 "능력"→"기능" 라벨(구현은 "기능" 사용).
- **세션 #086 (2026-07-14, 1차 뎁스 완성 + TASK-141 게이트 해제)**: 로그인 이후 1차 뎁스 16페이지 시안 완성·리뷰 클린. 확정 = design_decisions **§11**(배경 미리보기=배경만·딥링크 헤더 "운영"·초기 위치) / **§12**(벤치마크 비교=솔루션>비교·**배포=하이브리드**·**조직=용도 중립 라벨**) / **§13**(구현 전략 = 순차 구현+JIT 시안). **#087 첫 작업 = TASK-141**(§1~13 → ia_map 신설+ui_spec+domain_model, ADR-020 개정본·021·022 정합). 2차 뎁스 백로그 트리(34건·★14) = 세션 로그 #086. Claude Design "프로브"는 현행 세트 16파일로 정리됨.
- **세션 #083 (2026-07-08, 작업 명령 도메인 설계)**: 관제 메뉴 검토 → 작업 명령 도메인 전체 설계. **VDA5050 3.0=L0 경계, 우리 도메인 L1~L4.** 기존 `Order`/`Mission`/`Task` 3-tier 채택(새 타입 없음), 신규는 `JobTemplate`+`MissionGroup`/`CompositeRobot`. 고정작업(primitive)/지시작업(pack-ref). **폭발반경 스캔 = 재작업 거의 없음**(캐노니컬 domain_model이 ResourceLease(Elevator)·WorkInstructionPack·EnergySchedule 등 ~80% 보유). 산출: `task_command_use_cases/blast_radius/design_decisions/domain_model`(4종) + **ADR-021/022 + ADR-002 Amendment** + 도메인사전 8종 + 정합 백로그 **TASK-142~146**(AB-4→137 흡수). 도메인 초안은 큰 줄기만 확정(속성=구현 때). 캐노니컬 편입은 TASK-141 게이트. 코드 변경 0.
- **세션 #082 (2026-07-08, 정합성/검증/CI 보완)**: MS-007 registry/detail 상태를 In Progress로 정렬하고 TASK-057 Done(#076)을 반영. `verification_evidence.md`에 최근 Green 검증(`cargo test`, fmt/clippy, client build/lint/Vitest, Storybook build)을 EV-001~006으로 승격. CI client job에 `npx vitest run` 추가. 코드 기능 변경 없음.
- **세션 #080 (2026-07-03, ADR-020 결정)**: 시안(Claude Design "프로브") 검토 → 맵/레이아웃 누락 발견 → 솔루션↔레이아웃 도메인 재정련. **ADR-020 Accepted**: 하이브리드 레이아웃 · 재사용=복사 · 현장당 단일라이브+게이트=전환 · Draft참조/Live=불변 Run Bundle · 배경 불변+해시핀 · 게이트 Layout Integrity. **TASK-141**(스펙/IA/시안 반영) 신설. 다음 = TASK-141 → TASK-058A. 코딩 없음.
- **세션 #073 (2026-06-30, TASK-051 Done → MS-005 종결)**: `servers/fleet/tests/e2e.rs` E2E 10종(async 5 + sync 5) 양 런타임 검증(충전 사이클·미션·zone 경합·취소). Sage 리뷰(/code-review high) Pass — CONFIRMED 2 수정. 62 tests, clippy 0, fmt clean. → **MS-005 MVP 9/9 종결.**
- **세션 #072 (2026-06-30, TASK-104 Part D Done)**: FleetCore 전용 에너지 정책 — charger 레지스트리 + ChargeAssignment 상태머신(reserve→dock→charge→SoC목표→release→복귀) + sim charge 거동 + 커널 ChargingStarted/Completed. Essence Human 승인. → TASK-104 종결(8/9).
- **세션 #071 (2026-06-29, 빌드 안정화 + TASK-049/050/104 A~C)**: SAC off 확정 + 클린 풀빌드 그린. TASK-049(Fleet 코어+async 런타임+WS/gRPC) Done, TASK-050(Redis Stream) Done, TASK-104 Part A/B/C(RSK-010·012 Closed).

### my_state.md — 오늘의 세션 Intent (#092~#071, 원문 보존)

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #092 | 2026-07-17 | **TASK-151 Done + TASK-058E Done** — CI 액션 상향(5잡 그린) → 058E C안(최소 서버 확장+클라): JIT 시안 J5/J6 제작→임포트→구현, 서버 승격 축(단일 라이브·서버 평가형 게이트·audit 배선) + 클라 탭 상세/게이트/계보 + Sage /code-review high 확정 10건 전건 반영(핵심: start Live 자격=lifecycle 재정의) | MS-007 / CI+코드+E2E | 완료 (서버 실DB 그린·클라 67·E2E 10/10, 6커밋 push) |
| #091 | 2026-07-16 | **Fable 5 아키텍트 종합 리뷰** (Master 지시, 진행과 별개) — SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성 평가. 기준 = "계획 등재분은 OK". 병렬 Explore 3전선 코드 실사 + 설계 문서 교차 | 전 영역 / 문서만 | 완료 (TASK-152/153 등재 + 문서 정정 4건 + KB #13, 코드 변경 0) |
| #090 | 2026-07-15 | **TASK-058D Done** — 로봇·페이로드 Pattern B 마스터-디테일 신설(순수 클라, 서버 완비 재사용) + CrudTable 행선택 확장 + InstanceRuntimeLink(§10.5) + E2E 2종 신설. JIT=스펙+디자인시스템 토큰(RobotMasterDetail 캔버스 DesignSync 밖) | MS-007 / 코드+E2E | 완료 (Sage 9건 전건 반영, 클라 67·E2E 8/8 그린) |
| #089 | 2026-07-15 | **TASK-058C Done** — JIT 시안 2장(J3/J4) 프롬프트→Master 제작→리뷰 클린 + 장비 동적 폼(서버 스키마 SSOT) + SW 업로드(Ed25519 검증 표시) + 공통 훅 3종 추출 + E2E 3종 신설(픽스처 키 실서명) + Sage 리뷰 10건 확정·8건 반영 | MS-007 / 코드+E2E | 완료 (서버 58·클라 59·E2E 6/6 그린) |
| #088 | 2026-07-15 | **TASK-058B Done** — 사용자 뷰 + users:manage(IA-Q1) + useCrudEditDialog + **Playwright 실서버 E2E 신설**(aria-hidden 실버그 발견·근본수정) + 부트스트랩 admin/admin·예약 사용자명(Master 지시) + Sage 리뷰 10건 전건 반영 | MS-007 / 코드+E2E | 완료 (서버 56·클라 52·E2E 3/3 그린) |
| #087 | 2026-07-14 | **TASK-141 Done** + JIT 시안 2장 + **TASK-058A Done(Sage Review Pass)** — 스키마 우선 계약·원자 If-Match·타입형 필터·클라 프레임·3섹션 셸·장비 레퍼런스 + 리뷰 Top10 반영 | MS-007 / 문서+코드 | 완료 (서버 47·클라 51 tests 그린, 5커밋 push) |
| #086 | 2026-07-14 | #085 이월 해소 + 1차 뎁스 완성(6종 프롬프트→제작→전수 리뷰 클린) + 결정 §11~13 + **TASK-141 게이트 해제** | MS-007 / 디자인 | 완료 (코드 변경 0) |
| #085 | 2026-07-09 | 기준정보 9종+AppShell 시안 리뷰(결정위반 2·경계 3·제안 4·확인 1) — 후속 처리는 #086 이월 | MS-007 / 디자인 | 리뷰 완료, 미마감 이월 |
| #084 | 2026-07-08 | A: CI 정식 수정(TASK-147/148 커밋·CI그린) / B: AppShell 메뉴 완결성 점검 → ADR-020 핀 통일 개정 + SideNav 확정 + 기준정보 패턴 카탈로그(§10) + 9종 프롬프트 | MS-007 / 디자인·CI | 완료 (CI 2건 외 코드 변경 0) |
| #083 | 2026-07-08 | 작업 명령 도메인 설계(유즈케이스·폭발반경·도메인모델) + ADR 3건 + 도메인사전 + 정합 백로그 등재 | MS-007 / 도메인 | 완료 (코딩 없음) |
| #082 | 2026-07-08 | MS-007 상태 정합화 + 검증 근거 승격 + CI 프론트 테스트 추가 | 문서/CI | 완료 (코드 기능 변경 없음) |
| #081 | 2026-07-06 | 시안 검토 기반 SideNav IA 재설계(운영/솔루션/기준정보) + 관제 뷰 구조(라이브 셀렉터·운영현황 통합 타임라인) 결정 | MS-007 / IA·관제 | 완료 (디자인 이터레이션, 코딩 없음) |
| #080 | 2026-07-03 | TASK-058A 착수 전 시안(Claude Design) 검토 → 도메인 divergence(맵 누락) → 도메인 모델 결정 ADR-020 + TASK-141 신설 | MS-007 / 도메인 | 완료 (코딩 없음) |
| #079 | 2026-07-03 | Fable 5 프로젝트 전반 리뷰(아키텍처/코드/설계 산출물) + 조치(RSK-014·TASK-138~140·KB #11) | 전 영역 | 완료 (코딩 없음) |
| #078 | 2026-07-03 | TASK-058 분해(A~E) + registry/milestone/state 반영 (착수 전 정합: 클라 공통 기반 확인 + 갭 G1 발견) | MS-007 | 분해 반영 완료 / IA·화면설계 논의 진행 중 |
| #077 | 2026-07-02 | MS-007 계획 정합화(백엔드 갭 발견) → TASK-136 users+auth 구현 + 클라 실 로그인 + Sage 리뷰 반영 | MS-003 갭 / MS-007 | 완료 |
| #075 | 2026-07-01 | 문서 내용 ↔ 구현(코드) 일치성 분석 + 정리 (활성 산출물 표 포인터화 + ADR 경로 정정) | 문서 정합 | 완료 |
| #074 | 2026-07-01 | `.cowork` 문서 다이어트(project_state/my_state/archive) + ADR 번복 잔재 정리 + 포인터 가이드 업그레이드 | 문서 위생 | 완료 |
| #073 | 2026-06-30 | TASK-051 Fleet Server E2E → MS-005 종결 | MS-005 | 완료 |
| #072 | 2026-06-30 | TASK-104 Part D (FleetCore 에너지 정책) | MS-005 | 완료 |
| #071 | 2026-06-29 | SAC off 확정 + TASK-049/050 Done + TASK-104 A~C | MS-005 | 완료 |

### my_state.md — 최근 결정/작업 메모 (#086~#071, 원문 보존)

- **#086 (2026-07-14)**: **1차 뎁스 완성 + 게이트 해제 세션.** #085 리뷰 결과 반영 확인(수정 5건, 결정위반 0) → 신규 관찰 3건 확정(§11: 배경 미리보기=배경만 / 딥링크 헤더 "운영" / "실측"=런타임→"초기 위치") → Claude Design 정리 18파일(빈 파일·쇼케이스 래퍼 6·구 IA SolutionHub+HubCard·탐색 잔재·스크린샷) → 미제작 6종 프롬프트 제작·전달 → Master 제작 후 전수 리뷰(§12: 벤치마크 비교=솔루션>비교 / **배포=하이브리드**(소속 솔루션 칩·필터+"솔루션에서 채우기") / **조직=용도 중립 그룹 라벨**(고객사 고정 아님, 계층은 파킹)) → 다듬기 4건(GatePanel props·레이더 3축·핀 버전 연동·"기능" 통일) 재검증 완료 → **구현 전략 §13**(순차 구현+JIT 시안, 2차 시안 전량 선행 ✗) → **TASK-141 게이트 해제(다음 세션 착수)**. 2차 백로그 트리 34건(★14) 세션 로그 기록. 코드 변경 0.
- **#084 (2026-07-08)**: **A(CI) + B(디자인 이터레이션 대량).** A: TASK-147(vitest chromium)·TASK-148(brake 테스트 heartbeat 결정론화) 커밋·push·CI 전잡 그린. B: AppShell 왼쪽 메뉴 적절성 검토가 근본 논의로 확대 → **ADR-020 축4·5 핀 통일 본문 개정**(구현 전이라 Amendment 아닌 직접 개정, KB #12-(1)). SideNav "3섹션=3서버"→**3접근모드** 재정식화(규칙 소유≠섹션 노출 계기). **규칙**=솔루션 소유·운영 배치·셀렉터 필수·Run Bundle 핀. **조직**=그룹/식별 라벨(격리 아님, 테넌시 파킹, 시뮬 서버 고객 데이터셋 그룹화 근거). **배경** 라벨=역할 기반(소스/표현 중립). **기준정보 UI 패턴 카탈로그**(§10): 2 아키타입(A 단일/B 레퍼런스+인스턴스)+2 서브(버전계보/인스턴스 딥링크), 기준정보=존재/운영=런타임. RobotMasterDetail=Pattern B 레퍼런스 확인. 9종 시안 프롬프트 작성(2 베이스+엔티티 스펙). 문서: ADR-020·design_decisions §4/5/7~10·adr_registry·KB #12. 코드 변경=CI 2건뿐.
- **#083 (2026-07-08)**: **작업 명령 도메인 설계 세션.** 관제 메뉴 검토 → "작업/작업지시서=기준정보?" 논의 → 작업(Order/Mission)=운영 / 작업지시서(Pack)=기준정보 분할. Capability(ADR-002)↔Task type↔Pack 체인 + 고정작업(primitive)/지시작업(pack-ref) 축. VDA5050 **3.0** 확정을 L0 경계로, 우리 도메인 L1~L4. 다중스텝/군집/크로스맵 유즈케이스로 stress test → **UC 31종 카탈로그**. **폭발반경 스캔**(병렬 Explore 3전선): 재작업 거의 없음 — ADR-002 Capabilities·Task DAG·payload_instances·work_instruction 스키마·ResourceLease(Elevator)·VDA5050 "3.0" 스탬프 이미 존재. **AB-7 해소**: 실코드 확인 → 기존 `Order`/`Mission`/`Task` 3-tier 채택, 새 JobOrder 폐기, 신규는 JobTemplate+MissionGroup만. 캐노니컬 domain_model이 이미 ~80% 보유. **ADR 3건 승격**(021 레이어링/022 크로스맵/002 Amendment) + 도메인사전 8종 + 정합 백로그 TASK-142~146(AB-4→137 흡수). 4문서 신규. 코드 변경 0. Master 방향: 포괄 모델 지금 수립(v1 최소화 아님), 도메인 초안은 이대로 두고 구현 때 다듬기.
- **#082 (2026-07-08)**: 분석 결과 중 즉시 적용 가능한 1/3/4 항목 반영. MS-007 registry/detail 상태를 In Progress로 정합화하고 TASK-057 Done(#076)을 반영. `verification_evidence.md`에 EV-001~006 추가(cargo test/fmt/clippy, client build/lint/Vitest, Storybook build, WASM 로컬 deferred). CI client job에 `npx vitest run` 추가. `npx vitest run` 재검증 통과(9 files / 44 tests). 코드 기능 변경 없음.
- **#081 (2026-07-06)**: **디자인 이터레이션 모드 진입.** #080 ADR-020 후, TASK-141 착수 전 시안을 계속 다듬기로. 시안 임포트(AppShell·OperationsPanel)·리뷰 → **SideNav IA 재설계**: 대분류 `기준정보/솔루션/배포`의 이질감 → **운영/솔루션/기준정보 3섹션**(비클릭 헤더·균일 뎁스·빈도 내림차순)로 확정. 근거 = 클라=3서버(솔루션/관제/로봇) 인터페이스. "현장" 단어 배제. **관제 뷰**: 라이브 셀렉터 바(라이브 복수=CAD당 1개) + **운영현황 통합 타임라인**(오더·미션·알람=이벤트 스트림 / 로봇=상태 로스터). **충전=로봇 필터 흡수, 트래픽/충전소/상세KPI=후속, 실시간KPI=선택, "맵/CAD" 네이밍.** 확정분 → 신규 `design_decisions_solution_client.md`(Log). **TASK-141 게이트 = Master 명시 신호.** 코딩 없음. [[ms007-design-iteration-gate]]
- **#080 (2026-07-03)**: **시안(Claude Design "프로브") 검토 세션.** TASK-058A 착수 전 Master가 만든 시안을 DesignSync로 임포트·검토 → **맵/레이아웃 누락** 발견 계기로 솔루션↔레이아웃 도메인 재정련. **ADR-020 Accepted**: ① 하이브리드 레이아웃(배경 CAD+CRS=전역 기준정보 공유참조 / 오버레이=솔루션 소유) ② 재사용=복사(clone) ③ 트래픽=독립 축 ④ 현장당 단일 라이브 + 게이트=전환 관문(롤백=직전 번들) ⑤ Draft=최신참조 / Live=게이트시점 얼린 **불변 Run Bundle(World Pack)** → 무음 전파 소멸 + Replay 아티팩트 공짜 ⑥ 배경 버전 불변+해시 핀(GB 복제 회피) ⑦ 게이트 Layout Integrity 추가·"변경 승격 관문" 일반화. 현행 ui_spec(솔루션 전용 레이아웃, Option A)과 상충 → **TASK-141**(스펙/IA/시안 반영) 신설. 데이터모델 상세(오버레이 소유 경계·복사 계보·트래픽 서브엔티티)는 이월. 다음 = TASK-141 → TASK-058A.
- **#079 (2026-07-03)**: **Fable 5 프로젝트 전반 리뷰 세션.** 총평 = 아키텍처 규율·코드 품질 상위권, 핵심 리스크는 코드가 아닌 진행 순서(depth-first). 조치: **RSK-014**(트리거 3종) + **TASK-138/139/140**(트립와이어) + **KB #11**(아키텍처 타이밍 3원칙: 구조는 늦게·핵심 속성은 일찍·계약은 한 곳에). 아키텍처 평가: Probe Variant Hexagonal + Shared Kernel 구조는 이 요구 조합(sim/real 공유+결정론+다중 서버)에 최적 판정 — 관찰 2건(ports/ 외부 소비자 시 semver, core/ 입주 심사 일관성). project_state 드리프트 수정(RSK-010/012 Closed). Change Proposal(tracer bullet 기본값 등 3종)은 미승인 보류.
- **#078 (2026-07-03)**: TASK-058(솔루션 관리 뷰) **분해** → 058A(공통 CRUD 프레임+기준정보 셸)/058B(사용자)/058C(장비·SW)/058D(로봇·페이로드)/058E(라이프사이클). 착수 전 정합에서 클라 공통 기반(apiClient+buildPageQuery·CrudTable·RBAC·i18n·AppShell) 확인 + **갭 G1(서버 list 11종 페이지네이션 부재)** 발견 → Master 결정으로 058A 포함. 이번 세션은 분해 반영만. Master가 **IA/화면설계(와이어프레임) 선행 여부** 제기 → 논의 진행.
- **#077 (2026-07-02)**: MS-007 기능 뷰 착수 전 계획 정합화 논의 → **MS-003이 6/6 종결됐으나 users(auth)·WI packs 미구현**(마이그레이션만 존재) 발견. **TASK-136** Solution 서버 users+JWT auth 구현 + 클라 스텁→실 로그인 교체. **Sage /code-review high(8 finder→9 confirmed)** — 최상위 **전 CRUD 미인증(권한상승)** 등 반영: require_auth 게이팅·user관리 admin-only·env 부트스트랩 admin·잠금 원자화·상수시간 로그인·비번정책·TokenResponse에 user_id+role(/me 왕복 제거). 실 DB 34 tests·클라 그린·스모크(operator→admin 403). develop 3커밋 pushed. work_instruction 도메인 정합(AGI 해석형 상세 가이드).
- **#075 (2026-07-01)**: 문서↔코드 일치성 분석(워크스페이스 52 크레이트 지도 + cargo 실측 대조). Fleet "62 tests(52+10)" cargo로 정확 확인(grep 오카운트 반증). 수정: project_state 활성 산출물 표 MS-003/005/010 stale(Planned→실제 Done) → **표 자체를 registry 포인터화**(중복 drift 제거), MS-004 문구 갱신, ADR-011/014 비고 구경로 정정. 테스트 수 전수검증은 막판 보류.
- **#074 (2026-07-01)**: `.cowork` 다이어트 — `state_archive.md`(Log) 신설, project_state/my_state 과거 서사 바이트 이관(사실 손실 0), task_registry 거대셀 요약, Context Loading Guide 역방향 인덱스, ADR-013 구 트리 정리(Rule 1). 다이어트 커밋 후 세션 종료.
- **#073 (2026-06-30)**: TASK-051 Fleet Server E2E Done(Sage Review Pass) → MS-005 MVP 9/9 종결. `servers/fleet/tests/e2e.rs` 10종(async 5 + sync 5).
- **#072 (2026-06-30)**: TASK-104 Part D — FleetCore 전용 에너지 정책(charger 레지스트리 + ChargeAssignment 상태머신 + sim charge). Essence Human 승인.
- **#071 (2026-06-29)**: SAC off 확정 + 클린 풀빌드 그린. TASK-049(Fleet 조립) Done, TASK-050(Redis Stream) Done, TASK-104 A/B/C(RSK-010·012 Closed).

### my_state.md — 참조 세션 로그 (#086~#067, 원문 보존)

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| #086 | 2026-07-14 | 1차 뎁스 16페이지 완성(신규 6종)·전수 리뷰 클린 · §11~13 확정(배경 미리보기=배경만·운영 헤더·초기 위치·벤치마크=비교·배포 하이브리드·조직 중립·구현 전략 JIT) · Claude Design 18파일 정리 · **TASK-141 게이트 해제** |
| #085 | 2026-07-09 | 기준정보 9종+AppShell 시안 리뷰 — 지적 10건 도출(#086에서 해소) |
| #084 | 2026-07-08 | A: CI 정식 수정(TASK-147/148 커밋·그린) / B: AppShell 메뉴 → ADR-020 핀 통일 개정 · SideNav 확정(운영3+기준정보9) · 규칙=솔루션소유·운영배치 · 조직=그룹라벨 · 기준정보 패턴 카탈로그 §10 · 9종 프롬프트 · KB #12 |
| #083 | 2026-07-08 | 작업 명령 도메인 설계 — UC 31종·폭발반경·도메인모델 초안 · ADR-021/022/002A · 도메인사전 8종 · 정합 백로그 TASK-142~146 |
| #082 | 2026-07-08 | MS-007 상태 정합화 · verification_evidence EV 승격 · CI Vitest 추가 |
| #081 | 2026-07-06 | 디자인 이터레이션 진입 — 시안 임포트·리뷰 → SideNav IA 3섹션 + 관제 구조 확정 · design_decisions 로그 신설 · TASK-141 게이트 |
| #080 | 2026-07-03 | 시안 검토 → ADR-020(Layout/Solution/Bundle) 결정 + TASK-141 신설 |
| #079 | 2026-07-03 | Fable 5 전반 리뷰 → RSK-014 + TASK-138~140(트립와이어) + KB #11(타이밍 3원칙) + state 드리프트 수정 |
| #078 | 2026-07-03 | TASK-058 분해(A~E) + registry/milestone/state 반영 · 갭 G1 발견 · IA/화면설계 선행 논의 |
| #077 | 2026-07-02 | TASK-136 Solution 서버 users+auth + 클라 실 로그인 + Sage 리뷰(9 findings) 반영 → develop 3커밋 pushed |
| #075 | 2026-07-01 | 문서↔코드 일치성 분석 + 활성 산출물 표 포인터화 + ADR-011/014 경로 정정 |
| #074 | 2026-07-01 | `.cowork` 문서 다이어트 + ADR 번복 잔재 정리 + 포인터 가이드 업그레이드 |
| #073 | 2026-06-30 | TASK-051 Fleet Server E2E Done → MS-005 종결(9/9) |
| #072 | 2026-06-30 | TASK-104 Part D — FleetCore 에너지 정책 |
| #071 | 2026-06-29 | SAC off 확정 + TASK-049/050 Done + TASK-104 A~C |
| #068 | 2026-06-25 | MS-003 종결(TASK-017/018/019) |
| #067 | 2026-06-25 | MS-003 착수 — 데이터티어 + TASK-014/015/016 |

### task_registry.md — 비대 Done 셀 원문 (TASK-137·058A~E·141·155·059, 원문 보존)

| Task ID | 제목 | 관련 Milestone | 관련 Intent | 담당 | 상태 | 의존 | 비고 |
|---------|------|----------------|-------------|------|------|------|------|
| TASK-137 | Solution 서버 work_instruction_packs + instruction_steps + 작업지시서 뷰 (MS-003 갭 → MS-007 기준정보) | MS-003→MS-007 | INT-001, INT-005 | Forge + Lux | **Done (#095, 서버+클라 통합 Sage Pass)** | TASK-015, TASK-136 | 📌 **#077 발견**: 설계 기준정보 12종 중 미구현. DB 마이그레이션(`0009`/`0010`) 완비, 핸들러 빔. work_instruction = **AGI 휴머노이드가 읽고 해석해 수행하는 상세 가이드**(로봇 내부 해석 층 — Fleet Task와 분리). **#094 활성화(기준정보 잔여 스위프, Master 결정)**: **스코프 B** = packs+steps CRUD + **서버 평가형 승인 워크플로우**(Draft→Review→Approved, `approved_by`→users, `approved_at`) + **서버 SHA-256 해시 계산**(콘텐츠 유래, BR-ROB-06 표시) + **BR-SOL-08 이전버전 자동 비활성**(→Superseded) + **Step 편집기**(순서 drag-and-drop) + 버전/승인 계보(J2 준용). **버전 식별 = family_id 컬럼 신설**(migration 0017, Master 결정 — 명시적 계보). **zone_binding·pack_data 블롭 업로드 = 이월**(A 스코프, Zone/맵=배경·관제 영역). **JIT 시안 제작**(Master 결정) = `design_brief_137_wi.md`(W1 Step 편집기·W2 승인 워크플로우 헤더) → Claude Design "프로브" 제작 → DesignSync 임포트·리뷰 후 클라 구현. **진행**: 서버(#094) → 클라(시안 리뷰 후). 📌 **#083 AB-4 흡수**: StepKind.PackRef 콘텐츠 층(ADR-021). 관리 UI = 리치 콘텐츠 에디터+승인 중심(opcode 빌더 아님). 📌 **#094 콘텐츠 모델 확정(design_decisions_task_command §F)**: **리치=작업지시서 / 구조 스텝=작업양식** 책임 분할 → WI Pack = 로봇이 읽는 **해석형 리치 가이드**(Opt 1, `parameters={body}`·`step_type`=선택 서술 카테고리). "이행 가능"=활용 조건 합성(Capability ∧ 승인 ∧ 바인딩 ∧ 스케줄링), Capability는 한 축 → **required_capabilities 선언·매칭·활용 조건 일체 = 관제(MS-006)로 이월**(주체 비대칭: 작업양식=관제/계획, WI Pack=로봇/실행). **서버 포션 Done(#094)**. ✅ **클라 포션 Done(#095)**: W1 시안 리치 에디터 재작업 리뷰 클린 → 신규 5종(`workInstructionMeta`·`ApprovalWorkflowHeader`·`InstructionStepEditor`(위·아래 이동 재정렬)·`WorkInstructionDetailPanel`·`WorkInstructionsView`) + 라우트 + i18n 3언어 + E2E 승인 라이프사이클. 리스트=useCrudResource / 생성·상세·액션·삭제=apiClient 직접(PackDetail 중첩). **통합 Sage(8앵글) HIGH 1·MEDIUM 1 수정**: ⓐ 서버 `delete` FK 순서 버그(팩을 스텝보다 먼저 삭제→스텝 있는 팩 삭제 시 FK 위반 422, #094 스코프 B 결함·cleanup DELETE 미단언으로 놓침) → 스텝 먼저 삭제(같은 tx)+crud.rs `204` 회귀 가드 ⓑ 생성/clone 자동선택이 재정렬 시 페이지 밖→편집기 미개방 → 최신순 스냅. 검증 = 클라 tsc·lint·vitest 67·E2E 13/13, 서버 fmt·clippy -D·실DB 전체 그린. **이월(§F)**: required_capabilities·승인이력 UI·버전 계보 패널·첨부 블롭(스코프 A)·zone_binding |
| TASK-058A | 공통 CRUD 프레임 + 기준정보 셸 | MS-007 | INT-005 | Lux | **Done (#087, Sage Review Pass — /code-review high 반영)** | TASK-057, TASK-136, TASK-141 | **#087 구현 완료.** ⓪ JIT 시안 2장(CrudFormFrame·VersionLineagePanel) 제작·리뷰 클린. **Master 결정 2건: G1 계약 = 스키마 우선**(utoipa ToSchema → `servers/solution/openapi.json` → `npm run gen:api` → `generated.ts`, coding_convention "API 계약" 절 신설) · **라우트 = `/master/*` 확정(IA-Q4 해소)**. ① `page.rs`(Paged 봉투+ListSpec 화이트리스트+QueryBuilder, 미허용 sort/filter=400) + **ETag/If-Match 낙관 잠금**(412 `PreconditionFailed`, updated_at 유래) — **11종 list 전환 + 8종 ETag 배선**, 통합 테스트 `list_contract.rs` 2종 신규, **실DB 47 tests 그린** ② `useCrudResource`(페이징·정렬·필터 상태+CRUD+412 패스스루+토스트) ③ `CrudFormDialog`(rhf+zod, 시안 conflict/saving 상태)+`ConfirmDeleteDialog`+스토리 6종 ④ CrudTable 컨트롤드 서버 정렬/페이징+toolbarSlot ⑤ SideNav 3섹션 트리+전 노드 라우트/Placeholder+`solution` i18n ns(3개 언어)+**장비 레퍼런스 뷰**(트레이서 불릿: 훅+테이블+폼+삭제+낙관 잠금 관통). **Sage 리뷰(/code-review high, 8앵글 41후보→검증 C17/P6/R4) 반영 완료**: 원자 If-Match(UPDATE/DELETE WHERE 술어+`stale_or_missing`, TOCTOU 소멸) · version 유래 ETag(layouts/solutions) · 타입형 필터 `ExactKind`(uuid/bool 네이티브 바인드 — 대문자 UUID 무음 0건 해소, 잘못된 값=400) · OFFSET `checked_mul`→400 · 설정 메뉴 SideNav 복원 · 삭제 If-Match+412 UX · 페이지 클램프 · getForEdit 에러 토스트 · 화이트리스트 스윕 테스트(10 엔드포인트) · openapi.json 드리프트 테스트+CI gen:api 가드 · crud.rs 플레이크 픽스 · DataGrid 참조 안정화 등. 검증 = 실DB 47 tests·클라 51 tests 그린. **이월**: 브라우저 E2E(로그인→장비 CRUD 실서버)는 058B 검증에 포함 · VersionLineagePanel 구현은 배경/WI/SW 뷰에서 · properties JSON 동적 폼은 058C · 리뷰 백로그(테스트 헬퍼 common 승격·라우트-navConfig 단일화·useCrudEditDialog 추출=058B) |
| TASK-058B | 사용자 관리 뷰 | MS-007 | INT-005 | Lux | **Done (#088, Sage Review 반영)** | TASK-058A | UsersView(역할/상태 필터·비번 로테이션·412 안무·자기삭제 가드) + `users:manage`(IA-Q1 해소) + `useCrudEditDialog` 추출(2뷰 적용) + **Playwright 실서버 E2E 신설 3종**(로그인→CRUD→412→논리삭제 / 예약명 / 자기삭제) + Master 지시 2건(부트스트랩 기본 admin/admin·예약 사용자명 422). Sage /code-review high 10건 반영: 시더 "활성 admin 부재 시만"(재시드 백도어 차단)·keep-own-name 정확일치·필터 stale 클로저 소멸(함수형 setFilters)·삭제행 편집 비활성·비번 바이트 단위·컨텍스트 액션 셀(컬럼 안정화)·SideNav aria-hidden 근본 차단. 검증 = 서버 실DB 56·클라 52·E2E 3/3 그린 |
| TASK-058C | 장비 / SW 패키지 뷰 | MS-007 | INT-005 | Lux | **Done (#089, Sage Review 반영)** | TASK-058A | 📌 **Master 결정**: 스코프=단순 CRUD(Pattern B 2-tier는 서버 확장 시점 이월, ui_spec §3.1.1 표기) · 동적 폼 스키마 원천=**서버 제공**(`GET /equipment-types` — 스키마+`x-unit`/`x-field-order`, Charger·Conveyor 정의/나머지 null=JSON 폴백). JIT 시안 2장(J3 `DynamicPropertiesForm`·J4 `SwPackageUploadDialog`, `design_brief_058C.md`) 리뷰 클린. **구현**: `schemaSpec`+`SchemaFields`(공용 동적 폼) + EquipmentsView 동적 폼 + SwPackagesView/업로드 다이얼로그(multipart+Ed25519 검증 표시) + 리뷰 백로그 이행(useCrudGridModels·useDebouncedCallback·patchFilter 추출) + E2E 3종 신설(장비 동적 폼·SW 업로드 성공[픽스처 키 실서명]/실패)+`e2e/helpers.ts`. **Sage /code-review high 10건 확정·8건 반영**(스키마 레이스 게이트·타입 원문 유지·422 구분 배너·JSON 재시드·파일 재선택·enum 보존·256MiB 마진·no-op 필터). 검증 = 서버 58·클라 59·E2E 6/6 그린. 이월 = 세션 로그 #089 리뷰 백로그 |
| TASK-058D | 로봇 모델·인스턴스 / 페이로드 뷰 | MS-007 | INT-005 | Lux | **Done (#090)** | TASK-058A | **Pattern B 마스터-디테일 2종 신설(순수 클라, 서버 완비 재사용)** — RobotsView(모델 factsheet+능력 Chip Autocomplete → RobotInstancePanel: model_id 필터·능력 오버라이드·운영 딥링크) · PayloadsView(타입 규격 → PayloadInstancePanel: instance_tracking 게이팅·상태 칩·운영 딥링크). CrudTable onRowClick/selectedRowId 확장 + InstanceRuntimeLink(§10.5 재사용 서브컴포넌트, 헤더="운영"·런타임 복제 금지). JIT 시안=스펙+디자인시스템 토큰(RobotMasterDetail 캔버스 DesignSync 밖). **Sage /code-review high 9건 확정·전건 반영**(능력 비문자열 보존=capabilityList·max_usage int32 검증·액션 셀 stopPropagation·freeSolo 중복제거·추적off 경고·useMasterDetailSelection 추출·CrudTable title 옵셔널; 선택 수명 1건은 디바운스 레이스로 되돌림). 클라 vitest **67**·**E2E 8/8**(회귀 단언 2종) 그린. 이월=robot_instances.seed_pose 서버 필드(Forge)·인스턴스 override 동적 폼·마스터-디테일 레이아웃 공통화(3번째 뷰). ui_spec §3.1.1 |
| TASK-058E | 솔루션 라이프사이클 뷰 | MS-007 | INT-005 | Lux + Forge | **Done (#092, Sage Review 반영)** | TASK-058A, TASK-058B~D | **#092 구현** (`92854e7`, 스코프=C안 Master 승인): **서버**(Forge) = migration 0015(lifecycle 승격 축 + layout_integrity 5번째 체크 + 배경당 단일 라이브 partial unique) · `promote`(서버 평가형 게이트 — integrity/compat 실검사, replay/benchmark/contract는 MS-006 엔진 전까지 공허 통과 — + 기존 라이브 retire 원자 스위칭, **Admin 전용**, retired 재승격=롤백) · `clone`(핀 유지+deep copy) · live/retired 정의 불변(robot_assignments만 예외, 전용 PUT) · 재핀(UpdateSolution.world_pack_hash, draft 전용) · **audit_log 최초 배선**(start/stop/promote/retire/clone → `GET history`) — **클라**(Lux) = SolutionsView + SolutionDetailView(J5 탭 4종) + PromotionGateDialog(J6 강제 승인 경로 포함) + VersionLineagePanel(J2 배경 변형) + `solution:promote` 권한(Admin만) + i18n 3언어. **검증** = 서버 실DB 63(신규 5) · 클라 vitest 67 · E2E 10/10(신규 2: 전주기+스위칭 / 게이트 실패→강제 승인). **Sage /code-review high(8앵글 37후보→확정 10건) 전건 반영**(`3260058`): 밀려나는 라이브 실행 중 승격 409 · set_profile draft 전용 · promotion-gates POST Admin 게이트(자가신고 위조 차단) · **start Live 자격 = lifecycle**(latest_gate_passes 제거 — 실패 promote가 시작 자격을 뺏던 결함 해소, 게이트=순수 감사 기록) · CreateGate::passes 공유 · start/stop audit 동일 tx · 재핀 same-layout 422 · 클라 412 conflict 안무+ETag 상시 갱신 · SW 핀 사전 밖 보존(058D 규칙) · HistoryTab version 갱신. 이월 = 탭 사전 리프트·useWorldPacks 추출·서버 쓰기 역할 티어(Forge) — 세션 로그 #092 |
| TASK-141 | design_decisions §1~13 캐노니컬 반영 (ia_map/ui_spec/domain_model) | MS-007 | INT-005, INT-001 | Master + Lux | **Done (#087)** | 없음 (ADR-020/021/022) | 📌 **#080 신설, #081~#086 디자인 이터레이션으로 범위 확장(§1~13), #087 완료.** ① **`ia_map.md` v1.0**: 3섹션 IA(운영 관제·규칙·분석 / 솔루션 관리·비교·승격·배포 / 기준정보 9종) + 노드별 RBAC·데이터소스 + 패턴 매핑 ② **`ui_spec` v2.0**: §2 IA(AppBar 탭 폐지·SideNav 3섹션·라우트 잠정) · §3.1 기준정보 패턴 카탈로그(2 아키타입+2 서브) + 솔루션 라이프사이클(핀 통일) + 배포 하이브리드 · §3.2 관제 개편(라이브 셀렉터 §3.2.0 + 운영현황 통합 타임라인) · §3.1.5 비교(벤치마크 §3.4.2에서 이동) · §3.5 규칙 뷰 신설 · §4 편집기=배경 핀+오버레이 ③ **`domain_model` v1.2**: Map(배경, 구 Layout 대체)·Solution(핀 구성+승격 축+불변식)·Organization·JobTemplate·OrderPattern(소유=Solution 이관)·MissionGroup·Task StepKind·RunBundle 핀 매니페스트 ④ adr_registry ADR-020/021/022 비고 반영 완료 표기 ⑤ **데이터모델 상세 이월 확정**(OQ-DM-008/009): 오버레이 소유 경계 최종형·복사 계보·트래픽 정책 서브엔티티화·배경버전/번들 스키마 |
| TASK-059 | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) | MS-007 | INT-005 | Lux | **In Progress — 059A Done (#099) · 059B-A Done (#100)** | TASK-057, TASK-138 | ui_spec §4. 📌 **#080 ADR-020**: 편집기 = **참조한 배경(전역 마스터) 로드 위에 오버레이(노드·링크·경로·포트·존) 편집**. 배경(CAD+CRS)은 기준정보 맵 마스터(전역·버전·불변), 오버레이는 솔루션 소유. 📌 **ADR-023(#098): OpenLayers 기준** — 네이티브 m CRS + `Modify/Draw/Snap` 내장, 배경=래스터 타일 피라미드, TASK-138 스파이크 완료(게이트 해제). ✅ **059A tracer Done (#099)**: 서버 `overlays`(migration 0020, 단일 문서 GET/PUT + ETag + draft 가드 + 구조검증) · 클라 `features/layout/*`(m CRS 투영·타일 피라미드 해상도·**존 폴리곤 Draw/Modify/Snap**·Command Pattern Undo/Redo 100단계·5패널 셸·RBAC 읽기전용·i18n 3언어) · 라우트 `/solutions/:id/layout`(lazy) · E2E 3종. ✅ **059B 스트림 A Done (#100)**: 오버레이 5종 확장 — 도구 5종 활성(노드 `N`·링크 `L`·앵커 `A`·장비 `E`·측정 `M`, 좌표계 `C`만 잠금) · **overlay 스키마 = `probe_world::entity` 캐노니컬 준수**(RouteNode/RouteLink/Anchor/Equipment — 합성 시 필드 변환 0) · 서버 구조검증 확장(교차참조 — 끊어진 링크 422) · 미니맵(OL `OverviewMap`) · 명령 컬렉션 제네릭 + **batch**(노드 삭제 = 딸린 링크 동반, undo 1회 복원) · 레이어 가시성 토글 · 속성 패널 4종(방향/제한속도/비용·제약 칩·방향각°·장비 타입 서버 유래) · 측정은 읽기 전용에서도 허용. 검증 = 서버 실DB 74·클라 vitest 79·E2E 21/21. **059B 스트림 B 이월**: CAD/도면/BIM 임포트 · 타일 피라미드 생성 파이프라인 · CRS 설정 UI(도구 `C`) · DXF 레이어→Semantic 매핑 · 배경 extent 서버 유래(현재 800×600m 고정) · Layout Integrity 실검사(route graph 생겼으므로 도달불가 검사 설계 가능) — 임포트 UI 신규 패턴 = JIT 시안 선행 |
| TASK-155 | 조직(Organization) 기준정보 뷰 — 풀스택 Pattern A | MS-007 | INT-005 | Forge + Lux | **Done (#094, Sage Review 결함 0)** | 없음 | ✅ **#094 완료.** 기준정보 잔여 4종 중 조직부터(Master 결정). **성격 = Pattern A 단일 마스터 풀스택**(058D와 달리 서버 미구비 → 신설 포함). 스코프 = **라벨 CRUD만**(org 참조 스레딩 제외 — 소비처 없음=YAGNI, domain_model "선택적·파킹" 정합). **JIT 시안 = 착수 후 철회**(Master: 조직 속성 단출 → 시안 없이 진행, 패턴 시안은 더 복잡한 도메인으로 이월). **서버**(payloads 템플릿) = migration 0016_create_organizations(name·code(unique)·contact·notes) + `entities/organizations.rs`(list/get/create/update/delete + ETag/If-Match 412 + ListSpec sortable name·code·created_at·updated_at / filter_like name·code) + 배선 3곳 + openapi.json 재생성 + `crud.rs` 통합 테스트(전주기·중복 code 409·code null 갱신) + `list_contract` SWEEP 행. **클라** = gen:api + `OrganizationsView.tsx`(Pattern A, 컬럼 명칭·코드(mono)·연락처·등록일 / 폼 명칭(필수)·코드·연락처·메모) + App.tsx 라우트(placeholder 분리) + i18n 3언어 + E2E `organizations.spec.ts`(필수검증→생성→편집→API 결속→삭제). **검증 = 서버 fmt/clippy 클린·실DB 9/9(신규 조직 전주기+SWEEP)·openapi 드리프트 가드 그린 / 클라 lint 0err·build·vitest 67 / E2E 12/12**(신규 조직 1). **Sage /code-review high** = correctness 결함 0(저심각 nit 3건 전건 비적용 — code filter_like·E2E LIKE·길이검증 공유관례). 도메인 = domain_model §Organization. 이월 = 배경/작업지시서/작업템플릿 착수 시 패턴 JIT 시안 1장 제작 |

### my_state.md — 다음 시작점 완료 블록 (#102~#081, 원문 보존)

>
> **✅ #102 완료 — 이월 백로그 스위프 + Sage 4앵글 + 이월 추가 처리.** 서버: trusted-proxy CIDR(`AUTH_TRUSTED_PROXY_CIDRS`, IPv4-mapped `to_canonical`) · `authz_sweep.rs`(소스 스캔 인벤토리 **fail-closed** + 49변이×4역할 양방향 — 새 변이 라우트는 EXPECTED 분류 강제) · WI 전이 `finalize_approval` 단일 골격 · `validate_pose_value` 공유 · `TargetDeviceType` enum 계약화(클라 `swPackageMeta`=generated 유도, Record 전수성) · 0022 world_packs 캐스케이드+E2E afterEach teardown(잔여 0) · FK 핀 거부 409+제약류 에러 제약명 기반(PG 원문 차단) · 테스트 헬퍼 common 승격. D: PUT 의미론(coding_convention §API 계약) · **ZoneTaxonomy 운영용도축 재작성**(probe-world — 3중 정의 미러 테스트로 고정). **#101 Sage 이월 7건 중 6건 해소**(잔여=robot_id↔serial). **환경 메모 추가**: ⑪ sed 일괄 치환이 헬퍼 자기 자신을 재귀로 만들 수 있음 — 치환 후 정의부 확인 ⑫ 리뷰 반영으로 DTO doc comment만 바꿔도 openapi 재생성 필요(드리프트 가드가 잡음, 2회 재현).
>
> **✅ #101 완료 — TASK-153+154 + #097 B1~B4 (관제 선행 Forge 스위프).** ADR-025(utoipa 편입 — `wire.rs` 분리로 CI 기본 빌드 드리프트 가드, `gen:api:fleet`, `parseFleetUpdate` 런타임 가드, `/fleet?robot=` 배선) + 역할 티어 캐노니컬 미러링(기준정보 변이=미들웨어 Dev/Admin·operate=+Manager) + audit 확장(users·WI, ip=IpAddr 검증 홉만) + 마지막 관리자/자기삭제 가드 + 전이 ETag/If-Match(클라 apply) + created_by/approved_by 토큰 유래 + seed_pose(0021) + stop 멱등 no-op. **Sage 교훈**: ⓐ 외부 입력을 DB 컬럼에 넣을 땐 파싱 검증(XFF→varchar 500) ⓑ 서버-클라 권한 미러는 **양방향** 점검(서버만 열면 UI 가 막는다 — Manager 버튼) ⓒ 0행 조건부 쓰기의 오류 분류는 "비재시도 조건 먼저"(가드→409, 그다음 412/404) — 사전검사 대신 0행 재진단이 정답. **환경 메모 추가**: ⑩ `cargo test` 전 백그라운드 serve 종료(파일 잠금 — #101 에서도 재현).
>
> **✅ #100 완료 — TASK-059B 스트림 A: 오버레이 도구 확장.** 도구 8/9 활성(N/L/A/E/M 신규, `C`=스트림 B). overlay 스키마 = `probe_world::entity` 캐노니컬 그대로(합성 무변환) + 서버 교차참조 검증(끊어진 링크 422). 명령 컬렉션 제네릭 + batch(노드 삭제=링크 동반·undo 1회 복원, **index 는 순차 시뮬레이션으로 기록**). 링크 선 = 노드 위치 **파생 채널**(renderKey 밖 — 드래그 즉시 추종). 미니맵=OL `OverviewMap`(소스 공유). 측정은 읽기 전용 허용. **환경 메모 추가**: ⑥ `npx tsc --noEmit` 는 솔루션 스타일 tsconfig 라 **아무것도 검사 안 함** — 타입 게이트는 `npm run build`(tsc -b) ⑦ 와일드카드 i18n 템플릿 키(`t(\`ns.${string}\`)`)는 그 ns 에 보간 필수 키가 추가되면 타입 불통 — 키 배열은 `as const` 리터럴 유니언으로 ⑧ E2E 전체 런 첫 시도의 무더기 실패는 vite dev 콜드 트랜스폼 타임아웃 — 웜업 후 재실행 ⑨ 미니맵 도입 후 `.ol-viewport canvas` 는 2개 — E2E 로케이터 `.first()`. 3커밋(`17f873a`·`f5e851e`·`cd3f0de`).
>
> **환경 메모(#099 갱신)**: E2E=Docker postgres→serve(env DATABASE_URL·JWT_SECRET·OTA fixture·BOOTSTRAP admin/admin)→playwright(vite 자동). openapi 재생성=`cargo run -p probe-solution-server --bin openapi > servers/solution/openapi.json`+`npm run gen:api` — **DTO/스키마 추가 시 재생성 필수**(드리프트 가드 테스트가 잡는다, #099에서도 실제로 잡힘). 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump. **신규**: ① `cargo test` 전에 백그라운드 `serve.exe` 를 반드시 종료(파일 잠금으로 링크 실패) ② E2E 에서 OL 폴리곤 그리기는 **클릭 사이 간격 필수**(연속 클릭을 브라우저가 더블클릭으로 병합) ③ **도구 전환 후 힌트 문구를 기다린 뒤 클릭**(첫 클릭이 Draw 부착 전에 떨어져 정점 유실) ④ 캔버스 클릭 좌표는 boundingBox **비율**로(고정 px 는 폭 좁은 실행에서 바깥) ⑤ MUI `Tooltip` 은 접근성 이름을 주지 않는다 — 아이콘 버튼엔 `aria-label` 필수. **React 교훈**: setState 업데이터 안에서 다른 setState 를 호출하지 말 것(업데이터 재실행 시 이중 적용) — 맞물린 상태는 `useReducer` 로.
>
> **✅ #099 완료 — TASK-059A 편집기 tracer + ADR-024 + layouts→maps.** ADR-024 3층 명명(배경/`Map`/레이아웃) → #097 D1 해소, 서버·클라 전면 리네임(별칭 없음). 유지 판단 2건 = `layout_integrity_passed`(합성 무결성 검사) · `WorldPackManifest.layout_id`(공유 크레이트·팩 해시 구성요소라 개명 시 기존 해시 무효화). 서버 `overlays`(0020) 단일 문서 GET/PUT·행없음=version 0·draft 전용 SQL 가드·구조검증 422. 클라 `features/layout/*` OL 최초 실채택. **ZoneTaxonomy 캐노니컬 개정**(제약종류축→운영용도축, Master 결정 — 원인은 AI 브리프가 캐노니컬 미확인). 5커밋.
>
> **🆕 #097 리뷰 백로그(전체 흐름 코드리뷰 이월 11건):** B1 users·승인 audit 기록(HIGH) · B2 layouts.created_by 토큰 유래(HIGH, #096 근본) · B3 audit ip_address 죽은컬럼 · B4 WI 액션 If-Match · C1 서버 8종 CRUD 스캐폴드 · C2 MasterFormDialog 래퍼 · C3 CrudTable 제네릭 · C4 경로 타입/레지스트리(A1 근본) · D1 layouts↔map ADR · D2 DTO 접미사 통일 · D3 EditStep 이름 분리 · D4 소소. **B1·B2 = 관제 상세 전 Forge 세션(TASK-154 묶음) 권장.** 상세 = 세션 로그 #097.
>
> **✅ #097 완료 — 기준정보 전체 흐름 코드리뷰 + 버그 2건 수정.** 흐름 골격 건강 판정(codegen 드리프트 0·ETag/Paged 균일·SQL 가드·폼 미표시 필드 보존 일관). A1(`JobTemplatesView` 잘못된 엔드포인트→PackRef 팩 영구 미노출)·A2(WI update가 zone_binding NULL 소실, #096 동형) 수정 + 회귀 2건. 나머지 백로그. 검증 클라 vitest 67·E2E 16/16·서버 실DB 전체 그린.
>
> **✅ #096 완료 — 기준정보 잔여 2종 Done → 9/9 완결.** 배경=순수 클라 얇은 카탈로그(`BackgroundsView`, layouts+world_pack 계보, 임포트·미리보기·편집기 이연). 작업양식=풀스택(migration 0018·`job_templates.rs` 구조검증·`MissionSkeletonEditor` tracer 스텝 Primitive/PackRef). 통합 Sage HIGH 1(배경 created_by 소실→`originalCreatedBy` 보존). 검증 클라 vitest 67·서버 실DB 전체·E2E 15/15. **이월**: 서버 layouts→maps 리네임·PackRef Approved 서버 검증·layouts delete FK 가드·작업양식 시각 DAG(TASK-146).
>
> **✅ #095 완료 — TASK-137 작업지시서 클라 Done (서버+클라 통합 Sage Pass).** 클라 신규 5종(`workInstructionMeta`·`ApprovalWorkflowHeader`·`InstructionStepEditor`·`WorkInstructionDetailPanel`·`WorkInstructionsView`)+라우트+i18n 3언어+E2E 라이프사이클. 리스트=useCrudResource / 생성·상세·액션·삭제=apiClient(PackDetail 중첩). **통합 Sage: 서버 delete FK 순서 버그(#094 스코프 B) 수정**(스텝 먼저 삭제+crud.rs 204 가드)+생성/clone 최신순 스냅. 검증 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린. 이월(§F)=required_capabilities·승인이력 UI·계보 패널·첨부(스코프 A)·zone_binding.
>
> **#094 완료 — 기준정보 잔여 스위프(조직) + 작업지시서 서버 + 콘텐츠 모델 확정.** **TASK-155 조직**(풀스택 Pattern A, Sage 결함 0) + **TASK-137 서버**(스코프 B — 승인 워크플로우·SHA-256 해시·BR-SOL-08 계보 자동 비활성·family_id migration 0017·Draft 전용 편집). 검증 그린. **작업지시서 콘텐츠 모델**: 시안 리뷰·논의 → **리치=작업지시서/구조 스텝=작업양식**(§F), "이행 가능=활용 조건 합성"(Capability 한 축), required_capabilities·활용 조건 = 관제 이월. 커밋 4개 로컬(f8d796d·42bf1e2·915cef9·4731022). **환경 메모**: E2E 기동=Docker postgres→캐시/재빌드 serve(env DATABASE_URL·JWT_SECRET·OTA fixture)→playwright. openapi 재생성=`cargo run -p probe-solution-server --bin openapi > openapi.json` + `npm run gen:api`. **fmt/clippy 검증 시 `| tail` 파이프 exit 오독 주의**(FMT_EXIT 별도 확인). 상세 = 세션 로그 #094.
>
> **① TASK-151 (Master 지시 #090 — 058E 착수 전 먼저):** CI 전 잡의 "Node.js 20 is deprecated" 경고 선제 대응. `.github/workflows/ci.yml`: checkout v4→v7 · cache v4→v6.1 · setup-node v4→v7. **`arduino/setup-protoc`는 v3이 최신인데도 Node 20 → 상향 불가**(3안 = 경고 수용/SHA 핀/protoc 수동 설치). 지금은 경고일 뿐이나 강제 실행이 끊기면 5잡 동시 붕괴. 수락 = develop CI 5잡 그린. 상세 = `task_registry.md` TASK-151.
>
> **② TASK-058E(솔루션 라이프사이클 뷰).** 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭) + Promotion Gate(Layout Integrity) + 복사(clone) + VersionLineagePanel(J2 시안, 버전 계보). ADR-020 핀 통일 상태 모델(Draft→Live⇄스위칭→Retired). 신규 패턴(탭 상세·게이트 체크리스트) → JIT 시안 확인 판단([[design-mockups-always-ask]]). 구현 전략 §13: 로그인✅→기준정보(사용자✅·장비✅·SW✅·로봇✅·페이로드✅; 조직·배경·작업지시서·작업템플릿 미착수)→**솔루션(지금)**→관제.
>
> **#090 완료 — TASK-058D Done.** Master 결정: JIT 시안=기존 임포트 → RobotMasterDetail 캔버스가 DesignSync(design-system 타입) 밖 확인 → **스펙+디자인시스템 토큰 진행**. 서버 4종 완비라 **순수 클라**: RobotsView(능력 Chip Autocomplete·factsheet)→RobotInstancePanel(model_id 필터) · PayloadsView(instance_tracking 게이팅)→PayloadInstancePanel(payload_id 필터) + CrudTable onRowClick/selectedRowId + InstanceRuntimeLink(§10.5, 헤더="운영"). **초기 위치 시드 pose 영속은 서버 확장 이월**(robot_instances에 필드 부재, §11.3 = 운영 딥링크). 클라 build/lint/**vitest 67**·E2E 8/8(신설 2, Docker+캐시 serve 실서버) 그린. **Sage /code-review high 9건 전건 반영** — 능력 비문자열 보존(`capabilityList.mergeCapabilities`)·max_usage int32 검증·액션 셀 stopPropagation·freeSolo 중복제거·추적off 경고·`useMasterDetailSelection` 추출·CrudTable title 옵셔널. 선택 수명 1건은 디바운스 레이스 유발로 되돌림(원 finding 과대평가). 이월 = seed_pose 서버필드(Forge)·override 동적폼·레이아웃 공통화(3번째 뷰).
>
> **#089 완료 — TASK-058C Done (Sage Review 반영).** Master 결정 4건(스코프=단순 CRUD·스키마=서버 제공·시안=프롬프트→제작·AGENTS.md 그대로 커밋). 신설: `GET /equipment-types`(스키마 SSOT — Charger/Conveyor 정의, 나머지 null=JSON 폴백, `x-unit`/`x-field-order`) · `schemaSpec`+`SchemaFields`(공용 동적 폼) · SwPackagesView+업로드 다이얼로그(`apiClient.postForm`) · 공통 훅 3종(useCrudGridModels/useDebouncedCallback/patchFilter) · `e2e/helpers.ts`+E2E 3종(SW 성공 경로 = **서버를 픽스처 OTA 키로 기동해야 돔**, playwright.config 헤더). Sage 8건 반영(스키마 레이스 게이트·타입 원문 유지·422 구분·JSON 재시드·파일 재선택·enum 보존·256MiB 마진·no-op 필터). 리뷰 이월 = CrudFormDialog 슬롯화·서버 target 허용목록(Forge)·schema minimum 매핑·레거시 숫자 완화 — 세션 로그 #089. 종반 등재 = **TASK-149**(서명 발급 CLI+키 관리) · **TASK-150**(배포 개방성 — 매니페스트+신뢰 모델, Master=타사 SW 수용 지향).
>
> **#088 완료 — TASK-058B Done (Sage Review 반영).** Master 결정: IA-Q1=`users:manage` 신설 · 시안 생략 · 기본 Active 필터. Master 지시: **부트스트랩 admin/admin**(활성 admin 부재 시만 시드 — 리뷰 반영으로 재시드 백도어 차단+마지막 admin 삭제 복구) + **예약 사용자명**(admin+역할명 4종, 대소문자 무시, keep-own-name 정확 일치만). 신설: `client/e2e/` Playwright 하네스(`npm run e2e`, 서버 선기동 필요 — config 헤더에 절차) + useCrudEditDialog + CrudTable editableRow/deletableRow(컨텍스트 액션 셀) + useCrudResource initialQuery/함수형 setFilters. **E2E 발견 실버그**: sidebarOpen:true → 안 보이는 Drawer Modal이 #root aria-hidden(접근성 전체 소실) → uiSlice+SideNav 근본 수정. 리뷰 이월 = E2E storageState·서버 자기삭제/마지막 admin 가드(Forge)·예약명/비번정책 계약화·서버 발행 권한(장기).
>
> **#087 후반 완료 — TASK-058A 구현(Review).** Master 결정: **G1 계약 = 스키마 우선**(utoipa → `servers/solution/openapi.json` → `npm run gen:api` → `generated.ts`; coding_convention "API 계약" 절) · **라우트 = `/master/*` 확정**(IA-Q4). 서버 `page.rs`(Paged·ListSpec 화이트리스트·400)+ETag/If-Match(412) → 11종 전환+8종 ETag+`list_contract.rs`, **실DB 47 tests**(Docker postgres 기동). 클라 `useCrudResource`+`CrudFormDialog`/`ConfirmDeleteDialog`(+스토리)+CrudTable 컨트롤드+SideNav 3섹션+전 노드 라우트+`solution` ns(3언어)+**EquipmentsView**(트레이서 불릿). build/lint/vitest 50 그린. deps: utoipa / rhf·zod·resolvers·openapi-typescript. 이월: 브라우저 E2E(058B)·VersionLineagePanel 구현(배경/WI/SW 뷰)·JSON 동적 폼(058C)·시안 "능력"→"기능" 라벨(극경미).
>
> **#087 완료 — TASK-141 Done (캐노니컬 반영).** ① `ia_map.md` v1.0 전면 개정(구 #078 Draft 대체 — 3섹션 사이트맵·SideNav 트리·RBAC·데이터소스·패턴 매핑·열린 항목 IA-Q4~7) ② `ui_spec` v2.0(§2 IA 3섹션+AppBar 탭 폐지 · §3.1.1 기준정보 패턴 카탈로그 · §3.1.2 핀 통일 라이프사이클 · §3.1.3 배포 하이브리드 · §3.1.5 비교 이동 · §3.2 관제 개편(§3.2.0 라이브 셀렉터) · §3.5 규칙 뷰 신설 · §4 편집기=배경 핀+오버레이 · §7.1 RBAC 갱신) ③ `domain_model` v1.2(Map(배경)이 Layout 대체 · Solution=핀 합성+승격 축 · Organization/JobTemplate/MissionGroup 신설 · OrderPattern 소유 HostSim→Solution · StepKind · RunBundle 핀 매니페스트 · OQ-DM-008/009 이월) ④ adr_registry 020/021/022 반영 완료 표기 ⑤ task_registry 141 Done + 058A 비고 갱신, project_state 구시효 "다음 시작점" 2건 정리. 코드 변경 0.
>
> **#086 완료 — 1차 뎁스 시안 완성 + 게이트 해제.** A: #085 이월 해소(수정 5건 확인 + §11 확정 3건 + Claude Design 파일 18종 정리). B: 미제작 6종(규칙/분석/솔루션 관리/비교/승격/배포) 프롬프트→제작→전수 리뷰 클린 + §12 확정(벤치마크=비교, 배포=하이브리드, 조직=용도 중립 라벨) + 다듬기 4건 재검증. C: 구현 전략 §13 + TASK-141 게이트 해제. **로그인 이후 1차 뎁스 16페이지 완성.** 코드 변경 0.
>
> **#084 완료 — A(CI 정식 수정 TASK-147/148, 커밋·CI그린) + B(대량 디자인 이터레이션).** B: AppShell 메뉴 완결성 점검 → ADR-020 축4·5 **핀 통일** 본문 개정 · SideNav 확정(운영=관제·규칙·분석 / 기준정보 9종=조직·사용자·배경·로봇·장비·페이로드·작업지시서·작업템플릿·SW) · 규칙=솔루션 소유·운영 배치(셀렉터 필수, §1 근거 3접근모드) · 조직=그룹 라벨(테넌시 파킹) · 기준정보 UI 패턴 카탈로그(§10, 2 아키타입)→TASK-058A 입력 · 배경 라벨=역할 기반 · 9종 시안 프롬프트 · KB #12. 결정 누적 = `design_decisions §7~10`.
>
> **#083 완료 — 작업 명령 도메인 설계.** 디자인 이터레이션 중 관제 메뉴 검토 계기로 작업/작업지시서 도메인을 설계: 유즈케이스 31종 · 폭발반경 스캔(재작업 거의 없음, 기존 3-tier+캐노니컬 ~80% 보유) · 도메인 모델 초안(델타: 확장 E1~4/신규 N1~3) · **ADR-021(L0~L4 레이어링·3-tier 채택)/ADR-022(크로스맵)/ADR-002 Amendment(factsheet)** · 도메인사전 8종 · 정합 백로그 TASK-142~146 등재. **도메인 모델 초안은 "큰 줄기 확정, 속성은 구현 때 다듬기"로 두고 캐노니컬 편입은 TASK-141 게이트.** 문서: `task_command_*`(4종). 코딩 없음.
>
> **#081 — 디자인 이터레이션 모드.** 시안 임포트·리뷰 → SideNav IA 3섹션(운영/솔루션/기준정보) + 관제 뷰(라이브 셀렉터 + 운영현황 통합 타임라인). 확정분은 `design_decisions_solution_client.md` 누적. [[ms007-design-iteration-gate]]

0. ~~(구 모드) 디자인 이터레이션~~ — **#086 종료.** 시안 임포트 루프는 JIT로만 유지 ([[claude-design-designsync]], [[design-mockups-always-ask]])
1. ~~TASK-141~~ — **Done (#087).** 캐노니컬 = ia_map v1.0 / ui_spec v2.0 / domain_model v1.2.
2. **(#088 첫 작업) TASK-058A — 공통 CRUD 프레임 + 기준정보 셸** — ⓪ JIT 시안 2장(CRUD 폼 프레임·버전/승인 계보, Master 제작) ① 서버 페이지네이션 계약(G1) ② `useCrudResource` ③ 폼 다이얼로그(rhf+zod) ④ CrudTable 정렬/필터 ⑤ 기준정보 셸(SideNav 3섹션 + `/master/*` 라우트 확정 + `solution` i18n). 클라 공통 기반(apiClient+CrudTable+RBAC+i18n+AppShell) + dev 프록시(`/api`→:8080) 완비.
2. **TASK-137(work_instructions)** 후속 — AGI 해석형 상세 가이드(승인/해시/콘텐츠 UX).
3. **환경:** dev 데이터티어 = `deploy/` compose(postgres, Docker Desktop). serve env: `DATABASE_URL`·`OTA_PUBLIC_KEY`·`JWT_SECRET`(≥32B)·`PROTOC`·부트스트랩 `BOOTSTRAP_ADMIN_USERNAME/PASSWORD`. 프론트 = Windows nvm node v24([[frontend-build-via-wsl]]).
4. **저심각 이월(TASK-136 후속):** for_tests 게이팅(cfg/feature), refresh 토큰 revocation(token_version, 비번변경 시 무효화), 401 자동 refresh 인터셉터, users list 페이지네이션.
2. **(#076 완료)** Claude Design(DesignSync) 연동 + 로그인 핸드오프(`1104755`). claude_design MCP는 local 스코프 등록(OAuth 인증만 남음). 프론트 빌드는 Windows nvm node([[frontend-build-via-wsl]]).
3. **환경:** Rust(stable-msvc)+protoc 설치됨. `--workspace`/`--features serve` 빌드 시 `$env:PROTOC` 필요. SAC off 확정(#071, 클린 풀빌드 그린). WSL Ubuntu CI 사전검증 환경 보유([[wsl-ubuntu-ci-verify-env]]).

### project_state.md — 다음 시작점 #100 (R1 최근3 유지로 이관, 원문 보존)

**✅ 완료(#100) — TASK-059B 스트림 A: 편집기 오버레이 도구 확장.** Master 결정 2건(슬라이스=스트림 A 선행 / JIT 시안 생략 — 기존 셸 범위 내). **① overlay 스키마 5종**: 클라 타입·파서(끊어진 링크 drop, 미지 키 보존) + 서버 구조검증(`probe_world::entity` 형태 — 노드 position·앵커/장비 pose·링크 from/to **교차참조 422**·방향 3종·음수 speed_limit/cost 거부). **② 명령 일반화**: 컬렉션 제네릭 add/delete/edit/move + reshape-zone + **batch**(`deleteNodeCommand` — 링크 index 를 순차 시뮬레이션으로 기록해 revert 정확 복원). **③ 캔버스**: 레이어 8종(배경/존/링크/노드/앵커/장비/핸들/측정), 링크 선 = 노드 위치 **파생**(노드 드래그 시 즉시 추종, renderKey 무관), 방향 화살표(중점), Draw Point 배치·링크 2클릭 연결(`singleclick`+pending ref)·측정(LineString 2점, 읽기 전용 허용), 미니맵 = OL `OverviewMap`(소스 공유). **④ 뷰**: 선택 일반화({kind,id})·속성 패널 4종 신설·레이어 가시성 토글·단축키 N/L/A/E/M·장비 타입 서버 유래(`GET /equipment-types` 세션 캐시, 목록 밖 값 원문 유지=058C 규칙). **표면화 결함 2건**: 미니맵 캔버스 2개→E2E strict `.first()` · i18n 보간 필수 키(`layers.toggle`) 추가가 `${string}` 템플릿 키를 불통시킴→리터럴 유니언 좁힘(`as const`). **검증**: 서버 fmt·clippy -D·실DB 74 / 클라 build·lint·vitest 79·**E2E 21/21**.

---

## 이관분 (#104 마무리 하베스트, 2026-07-21)

### project_state.md — 다음 시작점 완료 블록 #101 (R1 최근3 유지로 이관, 원문 보존)

**✅ 완료(#101) — TASK-153 + TASK-154 + #097 B1~B4: 관제 선행 Forge 스위프.** Master 결정 3건(세션=③ 선행분+시안 프롬프트 병행 / ADR-025=utoipa 편입 / 역할 티어=캐노니컬 미러링 — Plan 표 충돌 3곳 AI 질의로 기각). **① Fleet 계약화(ADR-025)**: `wire.rs` 분리(serve feature 밖 → CI 기본 빌드 드리프트 가드)+`fleet-openapi` bin+`gen:api:fleet`+CI diff 가드+`parseFleetUpdate` 런타임 가드+`/fleet?robot=` 배선(강조+시드 프리필). **② 역할 티어**: 기준정보 13라우터 메서드 인지 미들웨어(변이=Dev/Admin)+solutions 핸들러별(operate=+Manager·promote=Admin). **③ 거버넌스**: users·WI 전이 audit(+ip — XFF 는 IpAddr 파싱 검증)·자기삭제/마지막 관리자 가드(0행 재진단 409)·전이 ETag+If-Match(클라 apply 전환)·maps.created_by/promotion_gates.approved_by 토큰 유래·seed_pose(0021, 폼+컬럼)·promote 게이트 병렬 평가·stop 멱등 no-op. **Sage high 34후보→10검증(C8·P2) 전건 처리**(반영 8·이월 2). 시안 `BackgroundImportWizard` 임포트·리뷰 클린. **검증**: 서버 실DB 80·fleet 64·clippy -D / 클라 build·lint·vitest 89 / E2E 21/21.

### project_state.md — AI 핸드오프 메모 #097 (R1 최근3 유지로 이관, 원문 보존)

- **세션 #097 (2026-07-18, 기준정보 전체 흐름 코드리뷰 + 버그 2건 수정)**: 3스트림 병렬 리뷰(클라/서버-DB/계층관통). **수정** = A1(`JobTemplatesView`가 없는 `/work-instruction-packs` 호출 → `/work-instructions`, PackRef 팩 영구 미노출) · A2(WI `update()`가 `zone_binding = $4` 무조건 바인딩 + 클라 body 누락 → NULL 소실; **#096 layouts.created_by 동형**; update 미터치·create만 설정으로 수정). **회귀** = 서버 `crud.rs::work_instruction_pack_update_preserves_zone_binding`(실DB) + 클라 E2E job-templates PackRef 노출. **환경 메모**: A2 doc 주석이 utoipa description으로 openapi 드리프트 유발 → `cargo run --bin openapi`+`npm run gen:api` 재생성 필수. E2E는 serve(:8080, env DATABASE_URL·JWT_SECRET·OTA fixture·BOOTSTRAP admin/admin) 선기동 후 playwright(vite 자동). **백로그 이월(11건)**: B1 audit 비대칭·B2 created_by 토큰유래·C1~C4 중복(서버 CRUD 스캐폴드·MasterFormDialog·CrudTable 제네릭·경로 타입)·D1~D4 네이밍 — 세션 로그 #097. **다음(#098)=미정 3택(변동 없음)**.

### my_state.md — 오늘의 세션 Intent #094·#093 (최근10 유지로 이관, 원문 보존)

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #094 | 2026-07-17 | **기준정보 잔여 스위프(조직) + 작업지시서 서버 + 콘텐츠 모델 확정** — TASK-155 조직 뷰(풀스택 Pattern A) + TASK-137 서버(스코프 B: 승인 워크플로우·SHA-256·BR-SOL-08 계보·family_id) + 시안 리뷰 후 콘텐츠 모델 논의(§F: 리치=작업지시서/구조=작업양식, 이행가능=활용조건 합성) | MS-007 / 코드+설계 | 완료 (클라 67·서버 실DB 9/9·E2E 12/12·clippy -D클린, 커밋 4개 로컬→푸시) |
| #093 | 2026-07-17 | **이월 백로그 정리** — 클라 5건(useWorldPacks·사전 lazy+재시도·act sync 모드·E2E storageState·FormDialogFrame) + Sage /code-review high(28후보→확정 10건 승인·전건 반영) + TASK-154 신설(서버 이월 격상, Master 지시) | MS-007 / 코드+E2E+문서 | 완료 (lint·build·vitest 67·E2E 11/11 그린, 커밋 `922b950`/`263b2b2` 푸시) |

### my_state.md — 최근 결정/작업 메모 #087 (최근6 유지로 이관, 원문 보존)

- **#087 (2026-07-14)**: **TASK-141 완료 세션 (캐노니컬 반영, 문서만).** design_decisions §1~13 + ADR-020/021/022 → ia_map v1.0(3섹션 IA — 신규 열린 항목 IA-Q4 라우트 확정/IA-Q5 규칙 라벨/IA-Q6 플릿 전역 큐/IA-Q7 SW 라벨) · ui_spec v2.0 · domain_model v1.2. 도메인 모델 주요 변화: **Map(배경) 애그리거트가 구 Layout 대체**(버전 불변+해시), **Solution = [배경 핀+Overlay+TrafficPolicy+규칙+배정+SW 핀] 합성 소유자**(PromotionState 승격 축 신설), **Organization**(용도 중립 라벨)·**JobTemplate**·**MissionGroup/CompositeRobot** 신설, **OrderPattern 소유 HostSim→Solution 이관**(HostSim=Generator), Task **StepKind{Primitive|PackRef}**, RunBundle=**핀 매니페스트**(Draft·Live 균일). 데이터모델 상세 이월 = OQ-DM-008/009. 잠정 값(058A 확정): `/master/*` 라우트·i18n 키·규칙 노드 권한. 코드 변경 0.

### my_state.md — 참조 세션 로그 #087 (최근9 유지로 이관, 원문 보존)

| #087 | 2026-07-14 | **TASK-141 Done**(캐노니컬 3종) + JIT 시안 2장 + **TASK-058A Done**(공통 CRUD 프레임+셸, Sage /code-review high 반영 — 원자 If-Match·version ETag·타입형 필터·스윕 테스트·openapi 드리프트 가드). 다음 = TASK-058B |

---

## 이관분 (#105 마무리 하베스트, 2026-07-21)

> R1 규칙: project_state·my_state 완료 서사 최근 3세션 초과분 원문 이관.

### project_state.md — ✅ 완료(#102) (원문 보존)

**✅ 완료(#102) — 이월 백로그 스위프(A 서버 7건 + D 2건) + Sage 4앵글 리뷰 + 이월 3건 동세션 처리.** Master 선택 = A+D(브리핑 4그룹 중), 이후 "남은 이월도 처리" 지시로 확장. **① 서버 스위프**: 테스트 헬퍼 common 승격(9스위트) · trusted-proxy CIDR(`AUTH_TRUSTED_PROXY_CIDRS`, 우측 비신뢰 홉, IPv4-mapped `to_canonical` 정규화) · sw target 허용목록→**enum 계약화**(`TargetDeviceType` openapi 노출, 클라 generated 유도 = 수기 미러 소멸) · WI 전이 골격 전면 통합(`finalize_approval`) · pose 검증 공유 · **403 전수 스윕**(`authz_sweep.rs` — 소스 스캔 인벤토리 fail-closed + 49변이×4역할 양방향) · E2E teardown(0022 world_packs 캐스케이드 + afterEach 정리, 잔여 0 실측). **② D**: PUT 의미론 명문화(coding_convention §API 계약 — PATCH 미도입 사유 코드 주석, Master 지시) · **ZoneTaxonomy 코드-캐노니컬 정합**(probe-world 구 제약종류축 → 운영용도축 6종 snake_case, 3중 정의 미러 테스트, 글로서리·INT-002 갱신). **③ Sage 4앵글(정확성·보안·계약·테스트) 반영 9건**: 스캐너 fail-closed(HIGH) · IPv4-mapped 정규화 · CIDR 운영 함정 문서화 · ClientIp ConnectInfo 통합 테스트 · teardown 단언 · 택소노미 미러 테스트 · 0022 경로 테스트 · FK 핀 거부 409 계약화(+제약류 에러 PG 원문 차단). **검증**: fmt·clippy -D 워크스페이스 · **실DB 워크스페이스 1805/0** · 클라 build·lint 0err·vitest 89 · **E2E 21/21**.

### project_state.md — AI 핸드오프 메모 #098 (최근3 유지로 이관, 원문 보존)

- **세션 #098 (2026-07-18, TASK-138 맵 엔진 스파이크 → ADR-023 OpenLayers)**: MapLibre 채택이 개념설계(OL 선정, SDD §7.6.2)를 **ADR 없이 뒤집은 반전**(2026-03-31, Claude 품질저하 구간·git 2026-05 중단과 정합)임을 발견. 비교형 스파이크(격리 dev 하네스, 정합+성능 2모드, Playwright 실측): OL 비지리 m CRS·z0~z9 피라미드·편집(Modify/Draw/Snap) 내장 우세 / 성능은 실규모(40k노드·30k링크·300로봇) AOI에서 OL 컬링 47·Canvas2D 40·MapLibre 61(둘다 usable), render-all(비현실)만 OL 저조 → 실 아키텍처=래스터타일(동등, ui_spec §5.2). **결정=OL 단일 엔진**(편집기+모니터링; 분리는 유지보수 이중화로 기각). **정정**: 대형(수만 노드) 사례는 OL 이 아닌 다른 엔진(느렸음), prior-art=패턴 실증만. **컴플라이언스**: 커밋/기록 문서 고객사명·국가·산업 특정 금지→익명화. **결정범위**: 실외 GPS면 MapLibre 유리(재평가 트리거, MapRenderer 추상화 보존). 산출=ADR-023·tech_stack 정정·registry·maplibre-gl 제거·스파이크 폐기(tsc·lint·build 0). 상세=세션 로그 #098.

### my_state.md — 오늘의 세션 Intent #095 (최근10 유지로 이관, 원문 보존)

| #095 | 2026-07-18 | **TASK-137 작업지시서 클라 포션** — W1 시안 리치 에디터 재작업 리뷰 → WorkInstructionsView(마스터-디테일)+승인 워크플로우+리치 스텝 5종+i18n+E2E → 서버+클라 통합 Sage | MS-007 / 코드+E2E | 완료 (통합 Sage HIGH 1(서버 delete FK)·MEDIUM 1 수정, 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린) |

### my_state.md — 최근 결정/작업 메모 #090 (최근6 유지로 이관, 원문 보존)

- **#090 (2026-07-15)**: **TASK-058D 로봇·페이로드 Pattern B 세션.** 브리핑→"진행하자"→Plan(서버 4종 완비 발견=순수 클라)→JIT 시안 결정 2건(기존 임포트→캔버스 DesignSync 밖→스펙+토큰)→구현. 신규: RobotsView·RobotInstancePanel·PayloadsView·PayloadInstancePanel·InstanceRuntimeLink + CrudTable 행선택 확장 + 라우트 2 + i18n 3언어 + E2E 2. **마스터-디테일 구현 관용구**: 인스턴스 패널을 `key={parent.id}`로 렌더 → useCrudResource 초기 필터(model_id/payload_id)가 부모 전환마다 재고정(effect 불필요). **AI 스코프 판단(우려 표명 없이 tracer)**: robot_instances에 seed_pose 없음 → 초기 위치 영속 이월, 운영 딥링크로 대체. 검증 클라 59·E2E 8/8. Sage 리뷰는 미실행(다음 후보). 코드 커밋 대기.

### my_state.md — 참조 세션 로그 #088 (최근9 유지로 이관, 원문 보존)

| #088 | 2026-07-15 | **TASK-058B Done** — 사용자 뷰·users:manage·useCrudEditDialog·Playwright E2E 신설(aria-hidden 버그 발견) · 부트스트랩 admin/admin+예약 사용자명 · Sage 10건 반영. 다음 = TASK-058C |

---

## 이관분 (#106 마무리 하베스트, 2026-07-23)

> R1 규칙: project_state·my_state 완료 서사 최근 3세션 초과분 원문 이관.

### project_state.md — ✅ 완료(#103) (원문 보존)

**✅ 완료(#103) — `.cowork` 상태 문서 다이어트 + 재발방지 규칙(#074 후 2차).** 진단: 매 세션 로딩 ~214 KB 단조증가 · 다세션 Task가 TASK 파일 없이 registry 셀 누적(TASK-137 셀 2,905자, 파일 69 vs 참조 188). 조치: **① 청소(무손실 하베스트 → state_archive `#103 이관분`)** — project_state 67→33 KB · my_state 57→20 KB · task_registry 89→79 KB, 매 세션 로딩 **214→131 KB(−39%)**. **② 비대 Task** — 진행 중 TASK-059 파일 신설(`tasks/TASK-059.md`) · Done 비대 셀 9종(137·058A~E·141·155) 세션 로그 포인터 축약. **③ 재발방지 규칙 교체(변경형, Master 지시)**: `task_registry` §셀 비대 방지 규칙 R2(정리 시점 게이트 = **현재 작업에 맥락이 영향을 주는 Task는 유지**, 종료+기간경과 시만 압축) · `project_state` §작성/유지 R1(완료 서사 최근 3세션 + `마무리` 하베스트) · `CLAUDE.md` 자동화 규칙 2행 변경. 사실 손실 0(특징 문자열 대조) · 테이블 정합 검증. 코드 변경 0. 상세 = 세션 로그 #103.

### project_state.md — AI 핸드오프 메모 #099 (최근3 유지로 이관, 원문 보존)

- **세션 #099 (2026-07-18, TASK-059A 편집기 tracer + ADR-024 명명 + layouts→maps)**: 브리핑 3택 중 **TASK-059**(게이트 해제 직후) 착수. Master 결정 3건 = tracer 요소 **Zone 폴리곤** · D1 명명 **결정+리네임 즉시 실행** · JIT 시안 **신규 프롬프트→Master 제작**. **ADR-024** 3층 명명(배경/`Map`/레이아웃) — 캐노니컬은 이미 `Map` 이었고 **코드만 `layouts` 로 남은 드리프트**였음. 리네임이 명명 규칙의 판별력을 실증(합성 의미의 `layout_integrity`·공유 크레이트 `WorldPackManifest.layout_id` 는 유지). **시안 리뷰가 콘텐츠 결함 발견**: 브리프가 캐노니컬 `ZoneTaxonomy` 미확인 → 시안이 용도축 6종을 그림 → Master 결정으로 **캐노니컬을 용도축으로 개정**(운영자가 실제로 고르는 축). **서버 overlays** 단일 문서 계약 + draft 가드. **클라 편집기 = OL 최초 실채택**. **환경 메모**: E2E 폴리곤 그리기 클릭 간격·도구 전환 힌트 대기·`cargo test` 전 serve.exe 종료. 상세 = 세션 로그 #099.

### my_state.md — 오늘의 세션 Intent #096 (최근10 유지로 이관, 원문 보존)

| #096 | 2026-07-18 | **기준정보 잔여 2종(배경·작업양식) → 9/9 완결** — 스코프 4택(Master=옵션1: 작업양식 풀스택+배경 얇은 카탈로그) → 배경 `BackgroundsView`(순수 클라, world_pack 계보) + 작업양식 풀스택(migration 0018·`job_templates.rs`·`MissionSkeletonEditor` tracer) + 통합 Sage(created_by 소실 수정) | MS-007 / 코드+E2E | 완료 (클라 vitest 67·서버 실DB 전체·E2E 15/15 그린) |

### my_state.md — 최근 결정/작업 메모 #091 (최근3 유지로 이관, 원문 보존)

- **#091 (2026-07-16)**: **Fable 5 아키텍트 리뷰 세션.** 브리핑(TASK-151→058E 제시) 후 Master가 리뷰 모드로 전환. **Master 결정 = 평가 기준 "계획 등재분은 OK"** → 잔존 갭 2건만 조치: TASK-152(ports API 표면 경화 — KB #13 "YAGNI 예외=API 형태 속성" 근거, OQ-DM-002 해소 경로) · TASK-153(Fleet 실시간 계약화 — `FleetUpdate` openapi 밖·`/fleet?robot=` 죽은 딥링크). 문서 정정 4건(domain_model v1.3 등). **트리거 알림: TASK-138·139 도래 중.** 다음(#092) = TASK-151 → 058E 그대로.

### my_state.md — 참조 세션 로그 #089 (최근9 유지로 이관, 원문 보존)

| #089 | 2026-07-15 | **TASK-058C Done** — 시안 J3/J4 리뷰 클린 · 장비 동적 폼(서버 스키마 SSOT)·SW 업로드(서명 검증)·공통 훅 3종·E2E 3종 신설(픽스처 키 실서명) · Sage 10건 확정·8건 반영. 다음 = TASK-058D |

---

## 이관분 (#107 마무리 하베스트, 2026-07-25)

### project_state.md — ✅ 완료(#104) (원문 보존)

**✅ 완료(#104) — 지속 이월 일괄 청산 스위프 (5묶음).** Master "지속 이월 한번에" 질의 → AI 판정(게이트 미도래 3건 제외 5묶음 가능) 승인, 결정 2건(152-⑤ 분리 이월 / **sans-IO 규율 채택 → ADR-026**). **① TASK-139**: `servers/fleet/tests/determinism.rs` — sync FleetServer+ScriptedPort(핀 UUID) 동일 스크립트 2회 → UUID 첫등장 정규화 후 이벤트 로그 diff=0(미션+동시 충전 2·ZM 경합 시나리오). CI 자동 편입(실DB 불요). **실비결정 발견·수정**: energy_tick `charge_assignments.keys()` HashMap 순회 → 정렬. **② TASK-152 ①~④**: non_exhaustive=에러 13종+도메인 enum 24곳+KinematicsModel(낙진 wildcard 9곳 보수적 폴백 — 미지 Interrupt=정지·미지 TrafficDecision=비허가 등; **의도 제외**=device 상태기계 enum·pub struct) · DeviceError/AttachmentError thiserror 전환 · 3포트 update→Result+set_goal 사유 채널 · subscribe exactly-once panic 규범화. **③ 클라 공통화**: CrudEditFormDialog(8-prop 배선 흡수, common `crud.lastEdited` 신설)·CrudConfirmDeleteDialog·MasterDetailShell → 10곳 전환, locale 중복 키 21개 제거. 정당 스킵=WorkInstructionsView(edit 비기반)·SolutionsView 폼(생성 전용). **④** governance 실소켓 스모크(audit ip=실peer 고정) **⑤** TargetDeviceType 소급 무영향 기록(레거시 0건 실측, doc 주석 → openapi 누수로 일반 주석 전환 — 드리프트 가드가 적발). **검증**: fmt·clippy -D · 실DB 워크스페이스 **1807/0** · 클라 build·lint·vitest 71 · **E2E 21/21**. **환경**: Docker afunix 좀비 소켓(오류 1920) — 원인=AI 샌드박스 셸에서 Docker Desktop 실행, 재부팅 해소. **교훈: Docker Desktop 은 Human 이 직접 실행.**

### project_state.md — AI 핸드오프 메모 #104 (최근3 유지로 이관, 원문 보존)

- **세션 #104 (2026-07-21, 지속 이월 일괄 청산 스위프)**: 5묶음 청산(139 결정론 CI·152 ①~④·클라 공통화·실소켓 스모크·소급 기록) — 상세는 위 ✅완료(#104). **환경 메모**: ① **Docker Desktop 을 AI 셸에서 실행 금지** — 샌드박스 권한으로 생성된 afunix 소켓이 오류 1920 좀비가 되어 이후 기동을 연쇄 차단(재부팅만이 해소, 실패 기동마다 좀비 증식). Human 이 직접 실행할 것. ② doc 주석은 utoipa description 으로 누수(#097 재확인) — 내부 유지보수 기록은 `//` 일반 주석에. ③ E2E serve 기동 env = DATABASE_URL·JWT_SECRET·OTA_PUBLIC_KEY(픽스처 032fcd…)·BOOTSTRAP admin/admin, `cargo test` 전 serve.exe 종료(파일 잠금). **설계 메모**: non_exhaustive 낙진 wildcard 는 항상 보수적 폴백(정지·비허가·Error 모드) — determinism gate 와 클라 공통화 래퍼는 후속 뷰/플러그인의 기본 관용구.

### my_state.md — 오늘의 세션 Intent #105~#097 (최근3 유지로 이관, 원문 보존)

| #105 | 2026-07-21 | **소규모 이월 2건 + 4앵글 리뷰** — Master 지시(#103·#104 확인→소규모 2건→변경분 리뷰) → ① RBAC 읽기전용 E2E ② ports pub struct 감사(~92 전수: 무의미 51·생성자 동반 ~15 이월·무료 9 적용) ③ 4앵글 병렬 파인더→상위 교차 검증: HIGH 0·반영 7·기각 1. fusion 랭킹 설계 1건 = Master 대기 | 워크스페이스 전반 / 코드+E2E+리뷰 | 완료 (실DB 1810/0 · E2E 22/22) |
| #104 | 2026-07-21 | **지속 이월 일괄 청산 스위프** — 결정 2건(152-⑤ 분리 이월 / sans-IO 채택→ADR-026) → TASK-139 결정론 게이트 · TASK-152 ①~④ · 클라 공통화 · 실소켓 스모크 · 소급 기록 | 워크스페이스 전반 / 코드+ADR+E2E | 완료 (실DB 1807/0·E2E 21/21) |
| #103 | 2026-07-20 | **`.cowork` 상태 문서 다이어트 + 재발방지** — 정량 진단 → 청소(무손실 하베스트)+TASK-059 파일화+규칙 교체(R1/R2) | `.cowork` 위생 / 문서만 | 완료 (214→131 KB −39%, 사실손실 0) |
| #102 | 2026-07-20 | **이월 백로그 스위프** — A 서버 7건 + D 2건 → Sage 4앵글 리뷰 → 확정 12건 중 9건 반영 → 동세션 3건 추가 | MS-007+core / 코드+E2E+문서 | 완료 (실DB 1805/0 · E2E 21/21) |
| #101 | 2026-07-19 | **TASK-153+154 관제 선행 Forge 스위프 + #097 B1~B4** — ADR-025 결정 → 티어 정책 캐노니컬 미러링 재결정 → Sage high 전건 처리 | MS-007 / ADR+코드+E2E | 완료 (서버 80·fleet 64·클라 89·E2E 21/21) |
| #100 | 2026-07-18 | **TASK-059B 스트림 A — 편집기 오버레이 도구 확장** — 스트림 A/B 분할, overlay 5종 확장·명령 제네릭+batch·미니맵·측정 | MS-007 / 코드+E2E | 완료 (서버 74·클라 79·E2E 21/21, 3커밋) |
| #099 | 2026-07-18 | **TASK-059A 레이아웃 편집기 tracer** — ADR-024 3층 명명 + `layouts`→`maps` 리네임 → 서버 overlays → 클라 편집기(OL 최초 실채택) | MS-007 / ADR+코드+E2E | 완료 (서버 72·클라 67·E2E 19/19, 5커밋) |
| #098 | 2026-07-18 | **TASK-138 맵 엔진 스파이크 → 결정** — 비교형 스파이크 다축 실측 | MS-007 / 스파이크+ADR | 완료 (ADR-023 OpenLayers 단일) |
| #097 | 2026-07-18 | **기준정보 전체 흐름 코드리뷰** — 3스트림 병렬 + 상위 직접검증, 실기능 버그 2건 수정 | MS-007 / 리뷰+코드 | 완료 (백로그 11건 이월) |

### my_state.md — 최근 결정/작업 메모 #104~#095 (최근3 유지로 이관, 원문 보존)

- **#104 (2026-07-21)**: **지속 이월 일괄 청산 스위프 세션.** Master 질의("한번에 끝낼 수 있겠어?")에 AI가 **게이트 미도래 3건 제외 + 5묶음 + 컷라인** 판정 제시 → "판단한대로" 승인. 결정 2건 = 152-⑤ 분리 이월 / **sans-IO 규율 채택(ADR-026)**. **TASK-139 게이트가 구축 중 실비결정 발견**(energy_tick HashMap 순회 → 정렬). **UUID 첫등장 정규화 diff** 관용구. **non_exhaustive 낙진 규율** = wildcard 는 항상 보수적 폴백. **클라 공통화 실측 교훈**: 이월 항목(usePagedList)이 이미 해소된 상태일 수 있다. 검증 = 실DB 1807/0·E2E 21/21.
- **#098 (2026-07-18)**: **맵 엔진 결정 세션.** Master 질문이 결정 이력의 반전을 드러냄(개념설계 OL → tech_stack MapLibre, ADR 부재, 2026-03-31 품질저하 구간). 비교형 스파이크 실측 → **결정=OpenLayers 단일**(ADR-023). 정정 3건(대형 사례=다른 엔진 / 커밋문서 고객사명 금지 → 익명화 / 결정범위=실내 비지리 CAD). **교훈**: 스택 결정을 뒤집을 땐 실측으로. 품질저하 구간 결정 코호트는 재검토 후보.
- **#096 (2026-07-18)**: **기준정보 잔여 2종 Done → 9/9 완결 세션.** 배경 얇은 카탈로그(순수 클라) + 작업양식 풀스택. **교훈 반복**: 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump. 통합 Sage 자체 8앵글이 배경 created_by 소실 발견·수정.
- **#095 (2026-07-18)**: **TASK-137 작업지시서 클라 Done 세션.** 마스터-디테일 + 승인 워크플로우 + 리치 스텝. **임피던스 정합 관용구**(리스트만 useCrudResource, 나머지는 apiClient 직접). 통합 Sage 가 #094 서버 delete FK 순서 결함 발견·수정. **교훈**: 실서버 E2E 가 단위/통합이 못 본 FK 순서 결함을 잡았다.

## 이관분 (#108 마무리 하베스트, 2026-07-25)

### project_state.md — ✅ 완료(#105) (원문 보존)

**✅ 완료(#105) — 소규모 이월 2건 + 4앵글 리뷰.** Master 지시(#103·#104 확인 → 소규모 2건 → 변경분 리뷰). **① 편집기 RBAC 읽기전용 E2E**: 클라 읽기전용 UI 는 완비 상태 실측(`usePermission('solution:write')` 도구 잠금·저장 부재·캡션) — Operator 시드(admin API)→빈 storageState UI 로그인→도구 레일 잠금·403 단언 E2E 신설. **② ports pub struct non_exhaustive 감사**: 전수 ~92 — 무의미 51(private 필드) · 생성자 동반+호출부 대량 수정 ~15 분리 이월(실드라이버 전) · **무료 9 즉시 적용**(ChargerReadout+new·Capabilities·MaintenanceRecord·RecordPoint·MaintenanceCounters+new·MountingPosition·IoMap·JoyStick·JoyTriggers). **③ 4앵글 리뷰**(`e57b432..HEAD`+작업 트리, 병렬 파인더→상위 교차 검증): HIGH 0 · **반영 7** — traffic 미지 verdict **fail-closed floor**(종전 `_=>{}` 는 Pause 미발행=침묵 진입, 주석과 정반대였음 — Grant 미수신 요청자 전원 pause) · reflector 에러 시 estimate 완전 불변(동결 pose 신선 위장 차단) · determinism **6-run**(2-run 검출력 ~50% 보완)+ZM 경합 단언 · 실소켓 스모크 10s 타임아웃(CI 행 방지) · RobotTaskEvent in-crate 전수 match **트립와이어**(종결성 variant 침묵 흡수 방지) · E2E 시드 부분 실패 잔여물 창 폐쇄 · subscribe exactly-once should_panic 2종 · **기각 1**(set_goal has_goal 주장 — 556행 미확인 오탐). **검증**: fmt·clippy -D · **실DB 1810/0** · 클라 lint·tsc · **E2E 22/22**(1차에서 셀렉터 strict 중복 1건 → `.first()`). Docker 는 Master 직접 기동(#104 교훈 준수).

### project_state.md — AI 핸드오프 메모 #105 (최근3 유지로 이관, 원문 보존)

- **세션 #105 (2026-07-21, 소규모 이월 2건 + 4앵글 리뷰)**: RBAC E2E·non_exhaustive 무료 9 적용·리뷰 반영 7 — 상세는 위 ✅완료(#105). **핵심 교훈**: ① 리뷰 파인더의 "보수적 폴백" 판정은 **정지 메커니즘까지 추적해야** 한다 — 로봇은 Pause 를 받아야 멈추므로 "무시" 폴백은 침묵 진입이었다(두 앵글이 "일치" 오판, 한 앵글만 메커니즘 추적으로 발견). ② in-process 2-run 결정론 비교는 검출력이 확률적(소형 맵 ~50%) — N-run 전일치가 관용구. ③ 이월 트리거 중 "새 크레이트 추가"류(실드라이버 전 묶음)는 어떤 문서도 자동으로 열리지 않는 클래스 — 인벤토리 fail-closed 테스트로 구조화하는 제안 계류 중. **다음(#106) = 미정 3택 + fusion 랭킹 Master 결정.**

### my_state.md — 오늘의 세션 Intent #105 (원문 보존)

| #105 | 2026-07-21 | **소규모 이월 2건 + 4앵글 리뷰** — Master 지시(#103·#104 확인→소규모 2건→변경분 리뷰) → ① RBAC 읽기전용 E2E(읽기전용 UI 완비 실측, Operator 시드→로그인→잠금+403 단언) ② ports pub struct 감사(~92 전수: 무의미 51·생성자 동반 ~15 이월·무료 9 적용) ③ 4앵글 병렬 파인더→상위 교차 검증: HIGH 0·반영 7(traffic fail-closed floor — 종전 폴백은 침묵 진입 · reflector 에러 불변 · determinism 6-run · 스모크 타임아웃 · RobotTaskEvent 트립와이어 · E2E 시드 창 · should_panic 2)·기각 1(has_goal 오탐). fusion 랭킹 설계 1건 = Master 대기 | 워크스페이스 전반 / 코드+E2E+리뷰 | 완료 (실DB 1810/0 · E2E 22/22 · fmt·clippy -D·클라 lint·tsc 클린. Docker=Master 직접 기동) |

### my_state.md — 최근 결정/작업 메모 #105·#104·#098·#096·#095 (R1 최근3 유지로 이관, 원문 보존)

- **#105 (2026-07-21)**: **소규모 이월 2건 + 4앵글 리뷰 세션.** **리뷰 교훈 3건**: ① 파인더의 "보수적 폴백" 판정은 **정지 메커니즘까지 추적**해야 — 로봇은 Pause 를 받아야 멈추므로 traffic 미지 verdict "무시"는 keep-waiting 이 아니라 침묵 진입이었다(4앵글 중 2앵글이 "일치" 오판·1앵글만 발견 → 교차 검증의 가치, 반대로 has_goal 건은 파인더 오탐을 상위 검증이 기각). ② in-process 2-run 결정론 비교는 검출력 확률적(2-엔트리 맵 ~50% — 회귀가 통과 후 무관 PR 간헐 적색) → **N-run 전일치 관용구**. ③ non_exhaustive struct 는 생성자 완비가 전제 — 무료 9곳만 즉시, 생성자 동반 ~15곳은 실드라이버 전 묶음으로. **트리거 구조화 논의**: "새 크레이트 추가"류 트리거는 문서가 자동으로 안 열리는 클래스 → plugins 인벤토리 fail-closed 테스트 제안(계류, 미지시). E2E 셀렉터: 같은 i18n 캡션이 2곳 렌더되면 strict 위반 — `.first()`. 검증 = 실DB 1810/0·E2E 22/22.
- **#104 (2026-07-21)**: **지속 이월 일괄 청산 스위프 세션.** Master 질의("한번에 끝낼 수 있겠어?")에 AI가 **게이트 미도래 3건 제외 + 5묶음 + 컷라인** 판정 제시 → "판단한대로" 승인. 결정 2건 = 152-⑤ 분리 이월 / **sans-IO 규율 채택(ADR-026)** — 결정론을 검증 속성→구조적 자명 속성으로. **TASK-139 게이트가 구축 중 실비결정 발견**(energy_tick HashMap 순회 — 다중 충전 시 이벤트 순서 흔들림 → 정렬): 게이트의 존재 가치를 구축 당일 실증. **UUID 첫등장 정규화 diff** 관용구 = event_id/미션/태스크 id 의 신규성 은 흡수하되 **참조 구조**(같은 id 재등장 패턴)는 보존 — 로봇/태스크 뒤바뀜은 잡힌다. **non_exhaustive 낙진 규율** = wildcard 는 항상 보수적 폴백(미지 Interrupt=정지·미지 TrafficDecision=비허가·미지 AttachmentState=Error). **클라 공통화 실측 교훈**: 이월 항목(usePagedList)이 이미 해소된 상태일 수 있다 — 착수 전 실측이 공수를 지웠다. **환경**: Docker Desktop 을 AI 셸에서 실행하면 afunix 좀비 소켓(1920) 연쇄 — Human 직접 실행([[docker-desktop-no-ai-shell]]). openapi 드리프트 가드 1회 실작동(doc 주석 누수 적발). 검증 = 실DB 1807/0·E2E 21/21.
- **#098 (2026-07-18)**: **맵 엔진 결정 세션.** 브리핑 3택 중 TASK-138 착수. **Master 질문이 결정 이력의 반전을 드러냄**: 개념설계 SDD §7.6.2(OpenLayers 선정)를 tech_stack(2026-03-31)이 **ADR 없이 MapLibre로 뒤집음** — 그 날짜가 공개 문서화된 Claude Code 품질저하 구간 중앙, git 2026-05 중단과 정합. **비교형 스파이크(격리 dev 하네스, Playwright 실측)**: 정합(OL 비지리 m CRS·z0~z9·편집 내장 우세) + 성능(실규모 40k/30k AOI = OL 컬링 47·Canvas2D 40·MapLibre 61, render-all만 OL 저조=비현실). **핵심 통찰**(Master의 C# 기억): 정적 콘텐츠=래스터 타일 피라미드(두 엔진 동등, ui_spec §5.2)라 "7만 live 벡터" 시나리오 자체가 비현실. **결정=OpenLayers 단일**(편집기+모니터링; 분리는 유지보수 이중화로 기각). **정정 3건**: 대형 사례=다른 엔진(웹엔진 아님)·prior-art=패턴 실증만 / 커밋문서 고객사명 금지→익명화([[no-customer-names-in-records]]) / 결정범위=실내 비지리 CAD(실외 GPS면 MapLibre 유리, 재평가 트리거). 산출=ADR-023·tech_stack·registry·task_registry·maplibre-gl 제거·스파이크 폐기(tsc·lint·build 0). 2커밋(6bfebce·7491323). **교훈**: 스택 결정을 뒤집을 땐 실측으로. 품질저하 구간(2026-03~04) 결정 코호트는 재검토 후보([[map-engine-decision-suspect]]).
- **#096 (2026-07-18)**: **기준정보 잔여 2종 Done → 9/9 완결 세션.** 브리핑→"기준정보 잔여 시작"→병렬 Explore 2(서버/설계)로 배경=서버 완비·작업양식=서버 부재 판별→**우려 1회(RSK-014: 배경 핵심이 MapLibre 스파이크 게이트)**→스코프 4택(Master=옵션1)→Plan 승인→구현. **배경 얇은 카탈로그 관용구**: 서버 완비(layouts+world_packs) 위 순수 클라, world_pack 계보=`useWorldPacks` 재사용 읽기전용, 이연 배너로 스코프 명시. **작업양식 풀스택**: 조직(TASK-155)과 동형 + JSONB mission_skeleton, tracer 스텝 에디터(#095 `InstructionStepEditor` 위·아래 이동 재사용), PackRef=Approved 팩 셀렉트(존재성 서버 검증은 이월). **교훈 반복**: 마이그레이션 추가 시 lib `MIGRATION_COUNT` bump(clippy `doc_markdown`=`job_templates`/`PackRef` 백틱). 통합 Sage 자체 8앵글이 배경 created_by 소실(058D 보존 규칙 위반) 발견·수정. 다음(#097)=미정 3택.
- **#095 (2026-07-18)**: **TASK-137 작업지시서 클라 Done 세션.** 브리핑→승인→W1 시안 프롬프트→재제작·리뷰 클린→구현. 마스터-디테일(수직 스택 관용구)+승인 워크플로우(BR-SOL-08 확인)+리치 스텝(위·아래 이동 재정렬)+생성 다이얼로그. **임피던스 정합 관용구**: 리스트만 useCrudResource, 생성/상세/액션/삭제는 apiClient 직접(서버 create/get이 PackDetail 중첩이라 CRUD 프레임의 평면 T와 어긋남). **통합 Sage(자체 8앵글)가 #094 서버 결함 발견**: `delete`가 팩→스텝 순서라 FK 위반(스텝 있으면 삭제 불가) — 스텝 먼저 삭제로 수정, crud.rs cleanup에 204 단언 추가(원 테스트가 상태 미단언으로 놓쳤음). MEDIUM: 생성/clone 자동선택이 재정렬 시 페이지 밖→편집기 미개방 → setSort 최신순 스냅. **교훈**: 실서버 E2E가 단위/통합 테스트가 못 본 FK 순서 결함을 잡았다(스텝 없는 팩만 삭제 커버됐던 갭). 다음(#096)=미정 4택.


---

## 이관분 (#109 마무리 하베스트, 2026-07-25)

> R1 규칙 — `project_state.md`·`my_state.md` 는 최근 3세션(#109·#108·#107)만 본문 유지. 그보다 오래된 #106 완료 서사·핸드오프를 원문 그대로 옮긴다.

### project_state.md — 완료 서사 (#106)

**✅ 완료(#106) — 이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR 신설.** Master 지시("트리거 대기 말고 A1~A4"). 결정 3건(AskUserQuestion): A1=하이브리드 / A3=얇은 슬라이스 / A4=전체 문구 정리. **① A1 fusion 랭킹 하이브리드**(`fusion.rs`): 에러 스트릭(`consecutive_lost>0`) 소스를 랭킹에서 rank 0 강등(살아있는 소스 못 이김)하되 timeout 전까진 후보 유지(전소스 다운 시 최고우선 동결 pose 폴백). `effective_rank` 자유함수+`select_best_quality`·`select_sticky` 반영. **종전 버그**: 동결 Tracking(rank 2)이 live Degraded(rank 1)를 이기고, `lost_timeout_cycles=0`이면 영구 — 이제 안전. 신규 테스트 3종. **② A2 plugins 인벤토리 fail-closed**(`core/probe-tests/src/plugin_inventory.rs`): 디스크 14크레이트 vs EXPECTED 집합+members 교차, 새 크레이트=실패로 B2 안내(무방비 트리거 구조화). **③ A3 Layout Integrity**(`solutions::promote`): layout_integrity=핀 pack AND 오버레이 존재+구조 재검증(`overlays::validate` pub(crate) 재사용). 신규 테스트 2종(존재 요구·SQL주입 방어심층). **④ A4 기록 문구 정리**: 추적 파일 33건→0(코드+설계/요구/ADR+로그+state 문서). imported_context는 gitignored 봉인 원문이라 보존(Master 지시). **⑤ ADR-027+TASK-156 프레임 정합**: A1 문의 중 Master가 좌표계 정합 상기→별개 주제 확인(A1=소스 선택, 이건 프레임 변환)→"지금 설계로 확정"→로봇 프레임→CAD 기준 프레임 정적 SE(2) 강체변환(스케일 1 고정·N점 대응·점별 평균·폐형 Umeyama·순수 적용, fusion 전·A1과 직교). MS-012 Planned. **Docker 방침 교정**: VSCode 확장(대화형)=AI 직접 실행, 샌드박스만 부탁(#104 과잉 일반화 정정, 메모리+my_state 갱신). **검증**: fmt·clippy -D(영향 3크레이트) · reflector 64/0 · probe-tests 57/0 · **solution DB 전체 그린**(lifecycle 10 신규 2 포함, 0 failed) · 클라 tsc·eslint. **DB 실행이 컴파일 못 잡는 형식 결함 적발**: seed_overlay가 overlay PUT `{"data":{...}}` 봉투 누락→422, 수정 후 그린. **커밋 완료**(`d86d045`~`17abba1`, 6커밋).

### project_state.md — AI 핸드오프 메모 (#106)

- **세션 #106 (2026-07-23, 이월 백로그 A1~A4 청산 + 프레임 정합 ADR)**: A1 fusion 하이브리드·A2 인벤토리 트립와이어·A3 오버레이 재검증·A4 기록 문구 정리·ADR-027/TASK-156 신설 — 상세는 위 ✅완료(#106). **핵심 교훈**: ① **Docker/DB는 VSCode 확장에선 AI 직접 실행**(#104 "금지"는 샌드박스 한정 과잉 일반화 — Master 교정, 메모리 [[docker-desktop-no-ai-shell]] 갱신). ② **실DB 실행이 컴파일 못 잡는 형식 결함 적발**(overlay PUT `{"data":{...}}` 봉투 누락→422) — 계약 있는 엔드포인트 테스트는 봉투 형식까지 실행 검증. ③ A1(소스 랭킹)과 프레임 정합(ADR-027 좌표 변환)은 **직교 층** — 정합이 랭킹보다 선행(정합 틀리면 랭킹 옳아도 pose 틀림). ④ fusion 동결 소스 격파는 랭킹 강등+폴백 유지 하이브리드로, `lost_timeout_cycles=0`에서도 안전. **다음(#107) = 미정 3택**(059B 스트림 B/솔루션 그룹/관제 상세).

### my_state.md — 최근 결정/작업 메모 (#106)

- **#106 (2026-07-23)**: **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR 세션.** A1 fusion 하이브리드·A2 인벤토리 트립와이어·A3 오버레이 재검증·A4 기록 문구 정리·ADR-027/TASK-156. **교훈 4건**: ① **Docker/DB는 VSCode 확장에선 AI 직접 실행** — #104 "금지"는 샌드박스 한정이었음(Master 교정, [[docker-desktop-no-ai-shell]] 갱신). ② **실DB 실행이 컴파일 못 잡는 형식 결함 적발**(overlay PUT `{"data":{...}}` 봉투 누락→422) — 계약 있는 엔드포인트는 봉투 형식까지 실행 검증. ③ **A1(소스 랭킹)과 프레임 정합(ADR-027)은 직교 층** — 정합이 선행(정합 틀리면 랭킹 옳아도 pose 틀림). ④ fusion 동결 소스 격파 = 랭킹 강등+폴백 유지 하이브리드(`lost_timeout_cycles=0`에서도 안전). ⑤ A4 imported_context는 gitignored 라 대상 아님(미배포). 검증 = reflector 64·probe-tests 57·**solution DB 전체 그린 0 failed**.


---

## 이관분 (#110 마무리 하베스트, 2026-07-26)

> R1 규칙: `project_state.md` 의 `다음 시작점`·`AI 핸드오프 메모` 는 최근 3세션만 본문 유지. #110 마감 시점에 3세션(#110/#109/#108)을 넘어선 **#107** 서사를 원문 이관한다.

### project_state.md — 다음 시작점 (#107 완료 서사)

**✅ 완료(#107) — TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028.** Master 지시("TASK-059B 시작"). 브리핑에서 **문서 간 상충 1건 우려 표명**(OQ-UI-001 Open 인 채 tech_stack=클라 WASM 파싱 vs ui_spec §5.2·시안=서버 렌더) → 결정 3건 전부 권장안 승인(AskUserQuestion): **실행 위치=서버 전량 / 자산=파일시스템+DB 메타 / 스코프=tracer 종단 관통**. **① ADR-028 신설**: 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각 — 파서 이중 존재·버전 스큐, 해시 산출 주체가 흔들리면 ADR-020 콘텐츠 주소화 전제가 깨짐) · `MapVersion` 실체화(캐노니컬 domain_model §3.7 에는 1급이나 DB·API 미구현이던 갭) · 자산 = `sw_packages.storage_path` 선례 · 타일 = 256px z0~z9 사전 렌더 + 빈 타일 스킵 · 레이어 시맨틱 3종(미매핑 기본=도면) · CRS 는 버전에 고정, extent 는 산출값. **OQ-UI-001 Closed** + tech_stack·ui_spec §4.3 "WASM" 표기 정정. **② 서버**: migration 0023 `map_versions` · `cad/parse.rs`(dxf 크레이트 — 레이어 인벤토리 이름순 정렬·고정 5° tessellation = 결정론) · `cad/tiles.rs`(tiny-skia — **격자 순회로 희소** 피라미드, bbox 근사였다면 z9 대각선 하나가 전체 격자를 채웠을 것 · **깊이는 현장 규모가 정한다**(1 cm/px 목표, 256 m 현장=z7·10 m 셀=z2) — 고정 z9 였을 때 테스트 1건이 108초였다) · `entities/map_versions.rs`(스테이징 → **재파싱** 발행 → 타일 서빙, 없는 타일 = 투명 PNG). **③ 클라**: `BackgroundImportWizard` 4단계(시안 정합) · `BackgroundsView` 임포트 진입점 + 배경 버전 계보(월드팩 계보와 분리 표기) · **extent 서버 유래 전환** · `LayoutCanvas` 타일 레이어(인증 tileLoadFunction + objectURL 회수, 다크 테마 필터 반전) · 도구 `C` 툴팁을 "후속 제공"→"기준정보 임포트에서 설정"으로(CRS 는 배경 버전에 고정 = 편집기 소관이 아니다). **④ 실행이 적발한 결함 2건**(단위·통합 테스트 전부 통과했는데 브라우저 E2E 가 잡음): ⓐ 콘텐츠 해시 유일 인덱스가 **전역**이라 같은 도면을 다른 배경에 임포트하면 409 — `(map_id, content_hash)` 스코프로 수정(+회귀 테스트) ⓑ **`clone` 이 오버레이를 복사하지 않았다**(ADR-020 축 2 "나머지 deep copy" 위반) — A3(#106)가 게이트를 오버레이 인지로 바꾼 뒤부터 **복사본은 영영 승격 불가**였는데 #106 이 E2E 를 돌리지 않아 지금 표면화 → 같은 트랜잭션 복사 + lifecycle 회귀 테스트. **⑤ 트립와이어 2건 실작동**: openapi 드리프트 가드(스키마 추가 → 재생성 강제) · authz 스위프 인벤토리(신규 변이 라우트 2건 티어 분류 강제). **검증**: fmt·clippy -D · **solution 실DB 전 스위트 0 failed**(map_versions 8 신규) · 클라 tsc·lint·vitest 89 · **E2E 23/23**(임포트 위저드 1종 신규 — DXF 픽스처는 손으로 쓴 ASCII, 서버 테스트가 상시 검증). **커밋 완료**(`aadd347`~`438eaab`, 8커밋 — 세션 마감 후 위저드 시안 정합·KB 안티패턴 2건 포함).

### project_state.md — AI 핸드오프 메모 (#107)

- **세션 #107 (2026-07-25, TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028)**: 상세는 위 ✅완료(#107). **핵심 교훈**: ① **미결(OQ) 이 열린 채 캐노니컬 두 문서가 서로 다른 답을 쓰고 있으면 착수 전에 못 박아야 한다** — OQ-UI-001(타일 생성 위치)이 Open 인데 tech_stack 은 클라 WASM, ui_spec §5.2·시안은 서버였다. 그대로 구현했으면 배경 해시의 산출 주체가 흔들려 ADR-020 콘텐츠 주소화가 무너졌다. F-09(결정 반전·드리프트 점검)가 겨냥한 바로 그 클래스. ② **브라우저 E2E 가 단위·통합이 전부 통과한 결함 2건을 잡았다** — 해시 유일성 범위(전역 → 계보)와 **clone 오버레이 미복사**. 후자는 #106 A3 가 게이트를 오버레이 인지로 바꾸면서 생겼는데 **#106 이 E2E 를 돌리지 않아** 두 세션을 묻혀 있었다 → **게이트/불변식을 바꾼 세션은 E2E 를 반드시 돌린다.** ③ **비용이 규모를 따라가게 설계한다** — 타일 깊이를 고정 z9 로 두니 소형 픽스처 테스트 1건이 108초였다. "1 cm/px 까지"라는 물리 목표로 바꾸자 1.6초. 같은 이유로 격자 순회(bbox 근사 아님)가 희소 피라미드의 전제다. ④ 인증 뒤 타일은 `<img src>` 로 못 받는다 — OL `tileLoadFunction` + objectURL(로드 후 회수)이 관용구. **다음(#108) = 2택(솔루션 그룹/관제 상세) + 스트림 B 심화(D1~D4).**

## 이관분 (#111 마무리 하베스트, 2026-07-26)

> R1 — `project_state.md` 최근 3세션(#111·#110·#109) 초과분 원문 이관.

### 다음 시작점 — ✅ 완료(#108)

**✅ 완료(#108) — 갭 2건 청산 + 프레임워크 v1.3.0 발행 + 스트림 B 심화 D1~D4 전건.** Master 지시("갭 2건 먼저, 그다음 ③ 스트림 B"). 결정 2건 전부 권장안(AskUserQuestion): **B 슬라이스 = D1+D4** / **백포트 = v1.3.0 정식 릴리즈 + 흡수**. **Master 예외 승인 1건**("이번에 한해 미검증을 미리 공지하면 진행 가능") → AI 방향 = 예외를 **검증 축소가 아니라 미검증 명시**에 쓴다(소비자 목록 선언 · 컷라인은 D4 우선 이월 · 미검증 발생 시 즉시 공지+등재). **결과적으로 예외는 사용되지 않았다** — 전 소비자 검증 완료.
**① 갭 A1** 상태문서 stale "커밋 대기" 9곳 정리(#106 `d86d045`~`17abba1` · #107 `aadd347`~`438eaab`; state_archive 2건은 append-only 원문이라 보존). **② 갭 A2 = dot-cowork v1.3.0** — **F-11**(게이트·불변식 변경의 종단 재검증: `quality_gate.md` 신설 섹션 + 게이트 4 판정 행 + `session_protocol` §2 소비자 목록·§4 종료 체크) · **F-12**(미결 위의 분기: `decision_authority_matrix.md` 신설 섹션 + `session_protocol` §6 — F-09 가 *결정된 것*의 드리프트를 본다면 이건 *미결정 위*의 분기라 안 걸린다). ko/en 양쪽 + VERSION/CHANGELOG/upgrade_manifest, PR #8 squash 머지 → **태그 v1.3.0 push**. Probe 흡수는 파일 교체가 아니라 **동일 편집 MERGE**(인스턴스 커스터마이즈·개행 보존). **③ D1 비동기 발행**(ADR-028 §7): `202` + `map_version_jobs`(0024) — **동기/비동기 경계를 "판정 가능한 것 / 비싼 것"으로** 갈라 파싱·검증·중복 판정은 요청 안에 남기고(404/422/409 전부 보존) 래스터화·기록만 작업으로. 작업 상태는 **DB**(인메모리면 재시작 시 위저드가 영원히 폴링) + 기동 시 고아 작업 실패 마킹(단일 인스턴스 가정 명시). 위저드는 폴링하며 **서버 보고 단계**를 표시(경과 시간 추정 제거). **④ D4 자산 위생**: 스테이징 TTL 24h janitor(기동 1회 + 매시) · 버전 삭제 시 자산 회수 · **참조 배경의 최신 버전 삭제 거부**(편집기가 계보 최신을 깔므로 저장된 오버레이 좌표 밑에서 CRS·extent 가 바뀐다). **⑤ D3 Layout Integrity 실검사**(ADR-020 §6 Amendment): 판정 3겹 = 핀 무결성 + 오버레이 구조 재검증 + **경로 그래프 강한 연결성**. 약한 연결성이면 **일방통행 함정**(들어가는 간선만 있는 노드)을 놓친다 — 캔버스에선 멀쩡히 이어져 보이는데 로봇이 갇힌다. 노드 0~1개는 통과(존만 그린 레이아웃은 정당한 산출물), **검사는 승격 시점만**(저장에 걸면 편집 불가 — 그리는 중 그래프는 정의상 끊겨 있다). 실패 사유 = 도달 불가 노드 이름을 `layout_integrity_detail`(0025)에 기록 → 게이트 다이얼로그 표시. **⑥ D2 PNG 래스터 소스**(ADR-028 §8 Amendment): 바이트(매직 넘버)로 포맷 판별 · **레이어 없음** → 위저드 매핑 단계 스킵(레이어 실어 보내면 422) · **축척은 운영자 입력**(이미지는 단위를 선언하지 않는다) · 깊이는 이미지 해상도가 결정(넘으면 순수 업샘플링) · extent·해시·피라미드·서빙은 전부 공유. 새 크레이트 0(tiny-skia `decode_png`). **⑦ 트립와이어 3건 실작동**: openapi 드리프트 가드 2회 · authz 인벤토리(신규 DELETE 라우트 티어 분류 강제) · **E2E 가 i18n 배너 문구 소비자 적발**. **검증**: fmt·clippy -D · **solution 실DB 전 스위트 0 failed**(lib 69 · map_versions 11 · lifecycle 12) · 클라 tsc·lint·vitest 89 · **E2E 24/24**. 5커밋 푸시 완료.

### AI 핸드오프 메모 — 세션 #108

- **세션 #108 (2026-07-25, 갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4)**: 상세는 위 ✅완료(#108). **핵심 교훈**: ① **자기가 만든 규칙을 그 세션에 먼저 적용해 본다** — F-11(게이트 변경 시 소비자 목록 + 종단 재검증)을 프레임워크에 올린 직후 D1·D3 계약 변경에 그대로 적용했고, 소비자 4건을 착수 전에 적어 두니 검증 누락 여부가 판정 가능해졌다(예외 승인을 받고도 쓰지 않게 된 이유). ② **비동기화의 경계는 "느린 것"이 아니라 "판정 가능한 것 / 비싼 것"** — 요청 전체를 작업으로 넘기면 404/422/409 의 의미가 HTTP 밖으로 새고 클라가 4xx 를 폴링으로 알아내야 한다. 파싱·검증·중복은 요청 안(밀리초~초), 래스터화만 작업. ③ **작업 상태를 인메모리에 두면 재시작이 클라를 무한 폴링에 가둔다** — DB 행 + 기동 시 고아 마킹이 폴링을 닫는 유일한 장치(단일 인스턴스 가정은 문서에 명시). ④ **게이트 판정이 깊어지면 불린으로는 안내가 안 된다** — "Layout Integrity 실패"를 멀쩡해 보이는 레이아웃 위에서 받으면 고칠 자리를 못 찾는다. 도달 불가 노드 이름을 기록(0025)하는 컬럼 하나가 게이트를 "막는 장치"에서 "고치게 하는 장치"로 바꾼다. ⑤ **도달성은 유향으로 봐야 한다** — 무향 연결성은 일방통행 함정(들어가는 간선만 있는 노드)을 놓치고, 그건 캔버스에서 가장 멀쩡해 보이는 결함이다. ⑥ 검사 시점 선택이 곧 기능 제약 — 도달성을 저장에 걸면 편집 자체가 불가능하다(그리는 중 그래프는 정의상 끊겨 있다). **다음(#109) = 2택(솔루션 그룹 / 관제 상세)**.

## 이관분 (#112 마무리 하베스트, 2026-07-26)

> R1 — `project_state.md` 최근 3세션(#112·#111·#110) 초과분 원문 이관.

### 다음 시작점 — ✅ 완료(#109)

**✅ 완료(#109) — TASK-060 관제 상세 tracer + 공통 빈 상태 표면.** Master 지시("② 관제 상세 착수"). 결정 3건 전부 권장안(AskUserQuestion): **데이터 경로 = WS 계약 확장 단일 경로**(REST 신설 기각 — ADR-025 노선·드리프트 가드 재사용) / **맵 배경·오버레이 결선 포함** / **시안 = 기존 프레임 임포트 후 판단**(→ `AppShell.dc.html` 이 #084 이후 변경까지 반영되어 **제작 요청 불요**). 세션 중 **Master 추가 지시 2건**: `/ws` 인증은 이월이 아니라 **#110 확정 착수** · **빈 상태 공통 표면 신설**("데이터 없을 때 빈 여백 대신 대표 마크/안내").
**① Fleet WS 계약 확장**: `RobotPosition`→**`RobotLive`**(serial_number·velocity·mode·health·battery·current_task·**status**) · `events: Vec<String>`→**`Vec<FleetEvent>`**(sim_time·kind·**category 5레인**·robot/mission/order id·severity·detail) · **`MissionLive`** 신설. **판정을 서버에 모았다** — `roster_status` 우선순위 Offline>Fault>Charging>Working>Ready. 판정이 두 곳이면 맵의 로봇 색과 로스터 칩이 어긋나는 순간이 생긴다. **Offline 을 5번째 상태로 추가**(ui_spec 4종 → 5종): 보고 없는 로봇을 "준비"로 두면 배차 가능처럼 보이고 "오류"로 두면 없는 고장을 만든다. **충전 판정은 fanout 에서 join** — 충전 사이클은 `fleet_core` 소유라 로봇 스냅샷이 알 수 없다(`charging_robots()` 신설). **이벤트 문구는 서버가 만들지 않는다**(ids+detail 만 전송, 라벨은 클라 i18n `event.<kind>`) — 언어 추가가 서버 릴리즈를 요구하지 않게. openapi 재생성 + `gen:api:fleet`, **드리프트 가드가 먼저 실패**(의도된 작동).
**② B3 해소**: `RobotSession::with_serial_number` → 핸들 → fanout, 클라 `matchRobot` 이 runtime id·serial 양쪽 해석. 실 플릿의 공급원은 `InitFleet`(미구현, MS-003/008 — B12 로 등재), 지금은 러너가 `SIM-01/02`.
**③ 관제 맵 = 편집기 `LayoutCanvas` 공용**: `robots`/`selectedRobotId`/`onSelectRobot` prop + 로봇 레이어(**5 Hz 라 피처 재사용**, clear/add 하면 매 틱 피처를 새로 만든다) · 방향 삼각형·상태색·시드 반투명 · 클릭 히트테스트는 로봇 우선(존 위 로봇을 누르면 로봇이 잡혀야 한다). 배경·오버레이 출처 = **선택된 라이브 솔루션**. **구 `CanvasRenderer`/`MapRenderer` 폐지** → **ui_spec §5.4 개정**(ADR-023 단일 엔진으로 "구현체 교체" 전제 소멸 + 임시 2D 캔버스는 배경·오버레이 렌더 불가).
**④ 운영현황 통합 패널**: 칩 5 · **통계 행은 필터마다 재구성**(전체=규모 / 로봇=상태 분포 / 알람=미확인) · 타임라인 **링버퍼 200**(5 Hz 무한 누적 = 누수) · 로스터(`role=listbox/option`+`aria-selected` — 선택이 접근성 트리에 남아 E2E 가 딥링크를 확인) · 컨트롤 바(오더/미션 추가는 비활성으로 **자리만 유지** — #084 §7.1 "작업 명령의 홈" 배치를 화면에 남긴다). 라이브 셀렉터 = **승격축 `lifecycle=live` AND 실행축 `Running(...)`** 동시 참(한 축만 보면 안 도는 솔루션이 딸려온다).
**⑤ 공통 빈 상태(Master 지시)**: `EmptyState`(브랜드 마크+제목+설명+액션, 점선 박스 = 시안 `phWrap`) + `BrandMark`(AppBar 로고와 단일 출처). **`CrudTable.slots.noRowsOverlay` 로 배선** → 기준정보 11뷰가 한 번에 얻는다(뷰마다 붙이면 반드시 몇 개는 빈 여백으로 남는다). i18n 3개국어.
**⑥ 실행이 적발: 클라 타입체크 게이트가 증분 캐시로 통과 중이었다.** `tsc -b` 는 `.tsbuildinfo` 를 신뢰해 변경 없는 파일을 다시 보지 않는다 — **HEAD(내 변경 0)에서 `tsc -b --force` 를 돌리자 2건 실패**(`LayoutCanvas` TileLayer 제네릭 추론 · `BackgroundImportWizard` i18n 템플릿 키가 `string` 으로 넓어짐). 둘 다 수정. 이후 클라 검증은 `--force` 로 돌린다.
**⑦ 후반부 — Master 가 실제 화면을 열자 결함 7건 노출.** "검증 전부 그린" 보고는 사실이 아니었다: 테스트는 통과했지만 **내가 고른 경로만** 덮었고 앱을 실행해 보지 않았다. ⓐ 캔버스가 창 전체를 덮어 로그인 첫 화면이 회색(positioned 조상 부재 — 관제 E2E 3종이 전부 "라이브 없음" 경로라 캔버스 분기 미실행) ⓑ 컨트롤 바가 칩을 안 따라감(시안은 칩당 1액션) ⓒ 통계 행 고정·클릭 불가(시안은 칩별 재구성 + 각 칸이 필터) ⓓ 로봇 마커 미표시(배경 도착 → extent 변경 → 맵 재생성인데 피처 캐시가 폐기된 소스를 붙듦) ⓔ 유령 로봇(프레임에서 빠진 로봇 미정리 → 2대가 4대로) ⓕ 리사이즈를 OL 에 미통지 → 화면↔현장 좌표 어긋나 클릭 불발 ⓖ **401 미처리**(TTL 900초) → 세션 만료가 "빈 목록"으로 보임 + 무인증 WS 라 "라이브 없음 + 연결됨 2대" 자기모순. **전부 수정 후 브라우저에서 직접 확인**(칩 5종·로봇 수 서버 대조·마커 클릭 선택·세션 3경우). 부수 정리: E2E 다국어 종속 해소(`data-chip`/`data-stat` + ko 번들 참조 — 한국어 문구 하드코딩이라 문구만 고쳐도 깨지고 en/zh 는 아무도 검증하지 않았다) · **로케일 ko/en/zh 키 정합성 테스트 신설** · `deploy/purge-test-data.mjs` + DB 정리(솔루션 43→1 · 사용자 439→1). **미구현 잔여는 #110 전수 점검으로 이월**(SideNav 접기·뒤로/앞으로·브레드크럼 등).
**검증**: fmt · clippy -D · **fleet 69/0**(wire 9·serve 2 신규) · 클라 `tsc -b --force`·eslint 0 err·**vitest 117**(89→117) · **E2E 29/29**(관제 5종 — `page.routeWebSocket` 으로 계약 프레임을 주입해 두 서버를 띄우지 않고 계약→가드→store→로스터/타임라인 전 구간 확인) · **브라우저 육안·기능 확인**(칩 5종 전환 · 로봇 수 서버 대조 · 마커 클릭 선택 · 세션 만료 3경우).
**컷(→ B11 등재)**: Live Rewind · 오더/미션 다이얼로그 · 장비 오버레이·경로/궤적·Zone 점유 색상 · 복수 라이브+검색(IA-Q6) · KPI 스트립 · WebRTC(TASK-106).

### AI 핸드오프 메모 — 세션 #109

- **세션 #109 (2026-07-25, TASK-060 관제 상세 tracer + 공통 빈 상태)**: 상세는 위 ✅완료(#109). **핵심 교훈**: ① **게이트를 캐시된 상태로 돌리면 "그린"이 사실이 아니다** — `tsc -b` 가 `.tsbuildinfo` 를 믿고 건너뛰는 바람에 사전 결함 2건이 여러 세션 동안 통과했다. 검증 명령은 **무엇을 실제로 다시 보는지**까지 확인해야 한다(`--force`). ② **판정은 한 곳에** — 로봇 상태를 클라가 조합하면 같은 로봇이 맵에서는 초록, 로스터에서는 회색이 되는 순간이 반드시 생긴다. 서버가 정하고 클라는 표시만. ③ **상태 어휘는 "없는 값"까지 이름을 줘야 한다** — 보고 없는 로봇을 준비/오류 어디에 접어도 오보다(→ Offline 신설). ④ **문구는 서버가 만들지 않는다** — 프레임은 ids+detail 만, 라벨은 클라 i18n. 언어 추가가 서버 릴리즈를 요구하면 안 된다. ⑤ **추상화는 교체가 실제로 일어날 때만 값을 한다** — ADR-023 이 엔진을 단일로 못 박은 뒤 `MapRenderer` 는 유지비만 남았고, 그 자리를 편집기 캔버스 공용화로 대체하니 배경·오버레이가 공짜로 따라왔다. ⑥ **빈 화면은 공통 표면 한 곳에서 세운다** — `CrudTable` 오버레이 슬롯 하나로 11뷰가 동시에 해결됐다. ⑦ E2E 는 서버를 다 띄우지 않고도 계약을 지킬 수 있다(`routeWebSocket` 으로 실계약 프레임 주입 — 모양이 어긋나면 런타임 가드가 버리므로 정합까지 검사된다). **다음(#110) = `/ws` 인증(Master 확정)**.

---

## 이관분 (#113 마무리 하베스트, 2026-07-26)

> R1 규칙 — `project_state.md` 는 최근 3세션(#113/#112/#111)만 본문 유지. 아래는 그보다 오래된 #110 원문.

### 완료 서사

**✅ 완료(#110) — A1 시안 ↔ 실화면 동기화 착수(공통 프레임 · 관제 · 기준정보 Pattern B).** Master 지시("A1부터 시작, 범위는 공통프레임 + 관제") → 이어서 "남겨둔 화면들 진행" → 결정 1건(AskUserQuestion): **기준정보는 Pattern B 2뷰 먼저**(실물을 보고 나머지 7뷰 확산 판단).
**① 방법이 결과를 갈랐다 — 대조의 첫 단계는 실환경 기동이었다.** Docker → 두 서버 → vite 를 띄우고 Playwright 로 실화면을 캡처·조작했다. 그 결과 **#109 가 남긴 "미구현" 목록부터 틀렸다**(미니맵 뷰포트 드래그는 이미 OL `OverviewMap` 으로 동작 중). 반대로 목록에 없던 **실결함 3건**이 즉시 드러났다.
**② 실결함 3건.** ⓐ **Fleet WS 가 클라 Close 를 안 읽었다** — fanout 이 쓰기 전용 루프라 브라우저가 CLOSING 에 갇혀 `onclose` 미발화. 관제를 떠나도 5 Hz 스트림이 흐르고, 재방문마다 소켓이 쌓이고, 다른 화면 하단이 "연결됨 · 로봇 2대"라 말했다(→ `split()` + `select!`, `futures-util` 직접 의존 추가). ⓑ **초기 뷰가 현장을 못 담았다**(이월 A5 의 실체) — 브라우저에서 `getPixelFromCoordinate([0,0])` = `[-145.5, 675]`. 줌 상수 + OL `View({extent})` 가 해상도 상한을 **짧은 변**에 맞춰 잘라 10 m 현장이 7.4 m 만 보였다(→ `fitResolution`·`paddedExtent`·`showFullExtent`). ⓒ **맵 재생성 시 스타일·피처 유실** — extent 가 바뀌면 OL 지도·레이어·소스가 새 객체인데 설정 effect 들이 `extent` 를 deps 에 안 물어, 존·경로·앵커가 통째로 사라지고 로봇은 OL 기본 점으로 퇴화해 있었다. **증상이 조용했다**: 지도는 그려지고 히트테스트도 통과한다. 고치자 관제 맵에 솔루션 레이아웃이 **처음으로** 나타났다.
**③ 공통 프레임**: 브랜드(마크 + `Probe` + `Fleet Console` — 구 `app.title`="Probe 관제"가 기준정보 화면에서도 "관제"라 SideNav 항목과 충돌) · SideNav 접기(240↔64, 지속) · 뒤로/앞으로(**세션 히스토리 위치** `history.state.idx` 로 판정 — 자체 스택은 브라우저 뒤로 제스처와 갈라진다) · 브레드크럼(라벨 출처 = SideNav 와 같은 트리) · StatusBar(연결·로봇 요약·sim_time·알림 — **연결 중일 때만** 로봇/시간 표시) · 알림 벨.
**④ 관제**: 맵 툴바(확대/축소/화면맞춤/표시옵션 — 검색은 컷) · 로봇 팝업(배터리·구역·연결, OL `Overlay` 라 5 Hz 이동에 React 리렌더 없음, **붙는 방향을 화면 위치로 뒤집는다**) · 미니맵에 배경 타일(소스 공유).
**⑤ 기준정보 Pattern B 2뷰**: 시안은 **좌우 2단**(좌 452 px 목록 / 우 상세)인데 실제는 상하 배치였다. `MasterDetailLayout` 신설 + `MasterDetailShell` 을 시안 우측 골격(헤더·**3열 속성 격자**·본문)으로 개편 + `CrudTable.titleBadge`/`fillHeight` + `EmptyState` `panel` variant. 목록 컬럼은 **고르기 위한 정보만**으로 줄이고 나머지는 속성 격자로 이관, 초기 위치는 칩(지정/미지정). 공용 셸 한 곳을 고쳐 두 뷰가 함께 정렬됐다.
**⑥ 솔루션·편집기**: 육안 대조까지 — 솔루션 상세(헤더+핀+탭 4종)·편집기(도구·레이어·속성·상태바) 모두 구조 정합, 이번 맵 수정에 회귀 없음. 세부 대조(시안 임포트)는 **A1 잔여**로 이월.
**검증**: fmt · clippy `-D warnings` · **fleet 80/0** · 클라 `tsc -b --force` · eslint 0 error · **vitest 123**(+6, `mapProjection.test.ts` 신설) · **E2E 33/33**(+4, `app-shell.spec.ts` 신설 — 접기·히스토리·브레드크럼이 조용히 되돌아가지 않게) · **브라우저 육안·기능 확인**(셸 전 항목 · 관제 툴바/팝업/레이어 토글 · WS 종료 · Pattern B 2뷰 선택 흐름). 문서 = `ui_spec` §2.2·§3.2.1 개정, KB 인사이트 2 + 안티패턴 2.



### AI 핸드오프 메모

- **세션 #110 (2026-07-26, A1 시안↔실화면 동기화 — 공통 프레임·관제·기준정보 Pattern B)**: 상세는 위 ✅완료(#110). **핵심 교훈**: ① **대조의 첫 단계는 문서 열람이 아니라 실환경 기동이다** — 실행하지 않은 대조는 있는 것을 없다 하고(미니맵 드래그는 이미 동작 중이었다) 없는 것을 못 본다(실결함 3건은 목록에 없었다). ② **쓰기 전용 스트림 루프는 종료를 배우지 못한다** — 읽기 반쪽을 함께 구동해야 Close 가 성립하고, 증상은 서버가 아니라 **클라 화면의 자기모순**("연결됨"이 안 꺼짐)으로 먼저 나타난다. ③ **재생성되는 외부 객체(OL 지도)에 걸어 둔 설정은 재생성 트리거를 deps 에 물어야 한다** — 이 클래스의 본질은 **조용함**이다: 지도는 그려지고 히트테스트도 통과하므로 테스트도 육안도 "뭔가 그려져 있다"에서 멈춘다. ④ **계단형 뷰에서 `view.fit` 은 자르는 쪽으로 스냅한다** — 담기는 계단 중 가장 확대된 것을 고르도록 방향을 뒤집어야 하고, OL `View({ extent })` 는 그 위에 해상도 상한까지 **짧은 변**에 맞춰 자른다(`showFullExtent` 필요). ⑤ **판정 근거는 픽셀에서 가져온다** — `getPixelFromCoordinate` / `forEachFeatureAtPixel` 이 "안 보인다"를 "화면 밖이다 / 그려졌는데 기본 스타일이다"로 갈라 줬다. 추측 대신 좌표를 물어보는 것이 가장 빨랐다. ⑥ **속성은 문장이 아니라 격자에** — 대상을 바꿔 가며 볼 때 격자는 값만 갈아 끼워 읽히고, 문장형은 매번 처음부터 다시 읽어야 한다. ⑦ **공용 표면 한 곳을 고치면 여러 뷰가 함께 정렬된다** — #109 의 `EmptyState` 에 이어 이번엔 `MasterDetailShell`/`MasterDetailLayout` 하나로 Pattern B 두 뷰가 동시에 맞았다. **다음(#111) = 3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증).


### my_state 결정/작업 메모 (#113 하베스트 — #110 원문)

- **#110 (2026-07-26)**: **A1 착수 세션.** **교훈 7건**: ① **대조의 첫 단계는 실환경 기동** — 실행 없는 대조는 있는 것을 없다 하고(미니맵 드래그) 없는 것을 못 본다(실결함 3건). ② **쓰기 전용 스트림 루프는 종료를 못 배운다**(→ [[knowledge_base]] #17) — 증상이 서버가 아니라 클라 화면의 자기모순으로 나타난다. ③ **재생성되는 외부 객체에 건 설정은 재생성 트리거를 deps 에 물어야** — 이 클래스는 **조용하다**(지도는 그려지고 히트테스트도 통과). ④ **계단형 뷰에서 `fit` 은 자르는 쪽으로 스냅**(→ KB #18) + OL `View({ extent })` 는 해상도 상한을 짧은 변으로 자른다. ⑤ **판정은 픽셀에서** — `getPixelFromCoordinate`/`forEachFeatureAtPixel` 이 "안 보인다"를 두 갈래로 갈랐다. ⑥ **속성은 문장이 아니라 격자에**. ⑦ **공용 표면 한 곳** — `MasterDetailShell` 하나로 Pattern B 두 뷰가 동시에 맞았다. **운영**: 대조용 스크립트는 `client/node_modules/.probe-*.mjs`(모듈 해석 + gitignore), git bash 는 `MSYS_NO_PATHCONV=1`, 빌드 전 `fleet-serve.exe` 종료. 검증 = fleet 80 · vitest 123 · E2E 33/33.
- **#109 (2026-07-25)**: **TASK-060 관제 상세 tracer + 공통 빈 상태 세션.** **교훈 7건**: ① **캐시된 게이트는 그린이 아니다** — `tsc -b` 가 `.tsbuildinfo` 로 건너뛴 사이 사전 결함 2건이 통과해 있었다(`--force` 로 적발·수정). 검증 명령은 *무엇을 다시 보는지*까지 확인. ② **판정은 한 곳에** — 로봇 상태를 클라가 조합하면 맵 색과 로스터 칩이 어긋나는 순간이 생긴다(서버 `roster_status` 단일 권위). ③ **"없는 값"에도 이름을** — 보고 없는 로봇을 준비/오류 어디에 접어도 오보(→ Offline 5번째 상태). ④ **문구는 서버가 만들지 않는다** — ids+detail 만 보내고 라벨은 클라 i18n(언어 추가 ≠ 서버 릴리즈). ⑤ **추상화는 교체가 실제로 일어날 때만 값을 한다** — ADR-023 단일 엔진 이후 `MapRenderer` 는 유지비뿐, 편집기 캔버스 공용화로 대체하니 배경·오버레이가 따라왔다. ⑥ **빈 화면은 공통 슬롯 한 곳에서** — `CrudTable.noRowsOverlay` 하나로 11뷰 동시 해결. ⑦ **5 Hz 스트림은 상한·재사용이 기본** — 타임라인 링버퍼 200, 마커 피처 재사용. 검증 = fleet 69 · vitest 97 · E2E 27/27.
- **#108 (2026-07-25)**: **갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4 세션.** **교훈 6건**: ① **자기가 방금 만든 규칙을 그 세션에 먼저 적용해 본다** — F-11(게이트 변경 시 소비자 목록+종단 재검증)을 프레임워크에 올린 직후 D1·D3 계약 변경에 적용했다. 소비자를 착수 전에 적어 두니 "검증했나"가 판정 가능해졌고, Master 가 준 예외(미검증 공지 조건부 진행)를 **쓸 일이 없어졌다**. ② **비동기화의 경계 = 판정 가능한 것 / 비싼 것** — 요청 전체를 작업으로 넘기면 4xx 의미가 HTTP 밖으로 샌다([[knowledge_base]] #15). ③ **작업 상태 인메모리 금지** — 재시작이 클라를 무한 폴링에 가둔다. DB 행 + 기동 시 고아 마킹. ④ **깊은 게이트 판정에는 사유를 동봉**(KB #16) — 불린만으로는 멀쩡해 보이는 레이아웃을 고칠 수 없다. ⑤ **도달성은 유향으로** — 무향 연결성은 일방통행 함정을 놓치고, 그게 캔버스에서 가장 멀쩡해 보이는 결함이다. ⑥ **검사 시점 선택이 곧 기능 제약** — 도달성을 저장에 걸면 편집 자체가 불가능(그리는 중 그래프는 정의상 끊김) → 승격 시점 전용. **운영**: `release.ps1 publish` 는 main+clean 요구(PR 머지 후 실행), 인스턴스 흡수는 MERGE(교체 아님). 검증 = 실DB 0 failed · E2E 24/24.
- **#107 (2026-07-25)**: **TASK-059B 스트림 B 배경 파이프라인 tracer 세션.** ADR-028(서버 전량 파싱·렌더·해시 / 파일시스템 자산 / `MapVersion` 실체화) → 0023 마이그레이션 · `cad/{parse,tiles}.rs` · 임포트 위저드 · extent 서버 유래 · 편집기 실배경 타일. **교훈 4건**: ① **열린 OQ 위에 캐노니컬 두 문서가 다른 답을 쓰고 있으면 착수 전에 못 박는다** — OQ-UI-001 이 Open 인 채 tech_stack(클라 WASM)과 ui_spec §5.2(서버)가 갈려 있었고, 그대로 갔으면 배경 해시 산출 주체가 흔들려 ADR-020 콘텐츠 주소화가 무너졌다. ② **게이트·불변식을 바꾼 세션은 E2E 를 반드시 돌린다** — #106 A3 가 Layout Integrity 를 오버레이 인지로 바꾸면서 `clone` 이 오버레이를 복사하지 않는 기존 결함(ADR-020 축2 위반)이 "복사본 영구 승격불가"로 승격됐는데, #106 이 E2E 를 안 돌려 두 세션 묻혀 있었다. 함께 잡힌 ⓑ 콘텐츠 해시 전역 유일 인덱스도 단위·통합은 전부 통과했다. ③ **비용이 규모를 따라가게** — 타일 깊이 고정 z9 는 소형 픽스처 테스트 1건을 108초로 만들었다(→ "1 cm/px 까지" 물리 목표로 1.6초). 희소 피라미드는 bbox 근사가 아니라 **격자 순회**가 전제(z9 대각선 하나가 전 격자를 채운다). ④ 인증 뒤 타일은 `<img src>` 로 못 받는다 → OL `tileLoadFunction` + objectURL(로드 후 회수). 검증 = solution 실DB 전 스위트 0 failed · E2E 23/23.

## 이관분 (#115 마무리 하베스트, 2026-07-27)

> R1 규칙(완료 서사 최근 3세션만 본문 유지)에 따라 `project_state.md` §✅완료 의 **#112-B · #112-A · #111** 블록을 원문 그대로 이관한다. 본문에는 포인터만 남는다.

**✅ 완료(#112-B) — 이월 A7 해소: 조직 도메인 확정 + 라벨 스레딩 (ADR-030).** Master 지시("A7 조직 도메인 재정의 시작"). 5축 질문에 Master 답변 → **AI 이견 1건 채택**(계층은 분리) + **조건부 1건**(사용자 필수는 DB NOT NULL 대신 **폼 필수**) → ADR-030. **기록 정정(Master 확인)**: 생성 권한을 "AI 이견으로 Admin 전용 철회"라고 적었던 것은 오독이다 — Master 의 "Administrator"는 **관리자 티어**를 뜻했고 이 프로젝트에서 Developer 가 그 상위라 Dev 를 함축한다. **의도와 구현은 처음부터 일치**했고 번복은 없었다.
**① 결정의 뼈대는 "라벨이다"** — 격리·권한·과금 경계가 아니고, **어떤 쿼리도 조직으로 행을 숨기지 않는다**. 조직에 담당자 같은 사람 필드를 두지 않는 이유도 같다(조직이 권한을 가진 것처럼 읽혀 결정을 자해한다).
**② 스레딩 대상은 목록이 아니라 원칙으로 갈랐다** — *"특정 현장·고객의 것인가, 벤더 카탈로그인가"*. **8종**(사용자·배경·로봇 **개체**·페이로드 **개체**·장비·작업지시서·작업 템플릿·솔루션) / **제외 3종**(로봇 모델·페이로드 모델·SW 패키지). 로봇·페이로드가 개체에만 붙는 것이 이 원칙의 시금석이다.
**③ 되돌리기 쉬운 방향을 골랐다** — 전부 nullable. 사용자만 **폼에서** 필수(운영 정책은 폼에 산다). `NOT NULL` 은 조직 없는 모든 유입 경로에 sentinel 조직을 만들어 내고, 필수→선택은 그 오염 뒤라 되돌릴 수 없다. 필요해지면 백필 1회 + `ALTER SET NOT NULL`.
**④ 삭제를 FK 에 맡기지 않았다** — 제약 위반은 **테이블 하나만 지목하고 멈춘다**. 운영자가 그것만 치우고 재시도하면 다음이 또 거부한다. `GET /organizations/{id}/references` 가 8종을 한 왕복으로 세고 **그 숫자가 그대로 거부 다이얼로그의 문구**가 된다. 0 도 내려보낸다(빠진 키 = "못 셌다"). `SET NULL` 은 기각 — 어느 라벨이었는지가 조용히 증발한다.
**⑤ 상태(`Active`/`Inactive`) 는 RESTRICT 의 짝이다** — 참조가 남으면 지울 수 없으니 은퇴시킬 자리가 필요하다. 비활성 = 새 참조 거부, **기존 참조 유지**(은퇴가 그 라벨을 달았던 이력을 다시 쓰면 안 된다). 선택기는 활성 + **현재 값**(빠지면 저장이 곧 의도치 않은 라벨 제거).
**⑥ 화면**: 조직 상세의 인스턴스 목록 자리를 **통계 카드 8종**이 대신한다(조직에는 인스턴스 tier 가 없다). 카드 클릭 = `?organization=<id>` 로 해당 목록 이동 — 여덟 뷰가 같은 파라미터를 읽도록 `useOrganizationFilter` 한 곳에서 배선. 참조 수는 **목록 컬럼이 아니다**(행마다 8집계).
**⑦ 시안이 결정을 전부 반영했다**(Master 가 프롬프트로 갱신) — 담당자 제거 · 데이터셋 컬럼 제거(3열) · 통계 8종 클릭 카드 · 삭제 거부 다이얼로그 · 비활성 안내 바 · 샘플에 내부 부서 혼합.
**⑧ 검증이 잡은 것 3건**: ⓐ 첫 서버 테스트가 `DATABASE_URL` 만 주고 돌아 **통합 스위트가 통째로 skip 된 채 "그린"** 이었다(#109 클래스) → `TEST_DATABASE_URL` 로 재실행 ⓑ 린트가 두 훅의 effect 내 동기 `setLoading` 을 지적 → 이 리포의 기존 관용구(`useMapVersions`)대로 **loading 을 파생**으로 전환 ⓒ **E2E 의 동시 수정 PUT 이 조직을 지우고 있었다** — PUT 은 전체 교체라 필드를 빼면 라벨이 날아간다. 테스트를 고쳤지만 **모든 API 소비자에 해당하는 성질**이다.
**⑨ 브라우저가 잡은 것 1건**: 상태 칩 컬럼을 더하자 **행 액션(삭제)이 452 px 패널 밖으로 밀려 잘렸다** — 앞 두 컬럼을 좁혀 해소(기하로 확인).
**검증**: fmt · clippy `-D` · **solution 실DB 전 스위트 그린**(lib 69 · crud 8→**9**) · openapi 재생성 · tsc `--force` · eslint 0 error · **vitest 129** · **E2E 41/41**(+1) · **실서버 7경로**(라벨 부착·통계 8종·필터·409 사유·비활성 유지·정리 후 삭제) · **브라우저 육안**(통계 카드 8종 · 카드 클릭 → 필터 걸린 목록 · 컬럼 기하).

**✅ 완료(#112-A) — 이월 A2 해소: Fleet WS `/ws` 인증 (ADR-029).** Master 승인("승인" — 권장안 A2 착수). 결정 3건 전부 권장안(AskUserQuestion): **① 전달 = `Sec-WebSocket-Protocol` 서브프로토콜** · **② 검증 = HS256 공유 시크릿**(비대칭은 후속) · **③ 만료 = 서버가 `exp` 에 close**.
**① 계약이 이미 답을 갖고 있었다.** `interface_contract` §2.4 가 "WebSocket: 핸드셰이크 시 `Sec-WebSocket-Protocol` 또는 첫 메시지로 토큰 전달"이라 적어 두었는데 구현이 따라가지 않은 상태였다. 반대로 §6.1 은 "`Authorization` 헤더"라고 적어 **브라우저가 할 수 없는 일**을 명세하고 있었다 — 같은 문서 두 곳이 서로 다른 말을 했고, 실행 가능한 쪽이 맞았다. 두 절 모두 구현에 맞춰 개정.
**② 서버**: `ws_auth.rs` 신설(검증·`bearer.` 접두 추출·잔여 수명 계산). `bearer.` 는 **위치가 아니라 접두사로** 찾는다(프록시가 순서·공백을 바꾼다). `token_type=access` 만 통과 — refresh 는 발급용 자격이지 플릿을 읽을 자격이 아니다. 실패는 종류 불문 **업그레이드 전 401**(사유는 서버 로그에만). `ws.protocols([WS_SUBPROTOCOL])` **에코가 계약**이다 — 서브프로토콜을 제시한 브라우저는 서버가 아무것도 선택하지 않으면 스스로 연결을 실패시킨다.
**③ fail-closed 기동**: `fleet-serve` 는 `JWT_SECRET`(≥32B, Solution 과 같은 기준) 없이 뜨지 않는다. 검증할 수 없는 Fleet 에게 안전한 폴백은 없다 — 그냥 뜨는 것이 곧 이 작업이 막으려는 상태다. **실행으로 확인**(에러 후 종료).
**④ 수명**: 소켓이 자격보다 오래 살지 않게 `select!` 에 만료 팔을 하나 더 달아 close **4401**(비공개 범위)로 닫는다. 클라는 4401 을 "재발급 후 재연결", 그 외를 "같은 토큰으로 재접속"으로 가른다.
**⑤ 클라**: 토큰을 **값이 아니라 공급자**로 넘긴다 — 연결 시점 값을 붙잡으면 재발급 뒤 재연결이 방금 늙은 그 토큰을 다시 쓴다. 재발급은 REST 401 복구와 **단일 비행 공유**(`recoverSession()`): 서버가 refresh 를 회전시키므로 두 경로가 각자 재발급하면 늦은 쪽이 폐기된 토큰으로 실패하고 **멀쩡한 세션이 로그아웃된다**.
**⑥ 검증 위치를 옮겼다.** 콘솔 E2E 는 `page.routeWebSocket` 으로 `/ws` 를 가로챈다 — **브라우저 테스트는 이 핸드셰이크에 영원히 도달하지 않는다**. 그래서 `servers/fleet/tests/ws_auth.rs` 가 **실 TCP 리스너 + 실 WS 클라이언트**(`tokio-tungstenite`, dev-only)로 에코와 4401 을 지킨다. 라우터 단언으로는 둘 다 못 지킨다: 에코가 빠져도 서버는 멀쩡해 보이고 실패는 브라우저 안에서만 일어난다.
**⑦ 실행이 확인한 것**(테스트가 아니라 실서버): 무프로토콜 · 프로토콜만 · 위조 · refresh 토큰 → **전부 401**, 정상 access → **101 + `probe.fleet.v1` 에코 + 실프레임**(`robots=2 SIM-01/Ready, SIM-02/Ready`). 브라우저에서는 fleet 소켓 URL 이 `ws://127.0.0.1:8081/ws` 로 **토큰 흔적 0**(같이 잡힌 `?token=` 소켓은 vite HMR 이다), `AUTH_ACCESS_TTL_SECS=30` 으로 낮춰 재시도하니 **소켓 #1 이 29.6초에 닫히고 #2 가 즉시 붙어** 50초 뒤에도 "연결됨", 로그인 화면으로 튕기지 않았다.
**⑧ 부수 정정**: `interface_contract` §2.4 액세스 토큰 수명 표기 **30분 → 15분**(`AUTH_ACCESS_TTL_SECS` 기본 900 이 실제 값).
**검증**: fmt · clippy `-D warnings` · **fleet 91/0**(80 → 91: ws_auth 유닛 7 + 통합 4) · 클라 tsc `-b --force` · eslint **0 error** · **vitest 129**(+6) · **E2E 40/40** · **실서버·브라우저 실측**(위 ⑦).

**✅ 완료(#111) — A1 종결: 기준정보 9/9 2단 + 솔루션·편집기 세부 대조.** Master 지시("미커밋 먼저 푸시하고, 기준정보 나머지 7뷰 2단, 솔루션 편집기 세부 대조 진행하고 상황 봐서 이월 A2 진행할지 말지 결정하자"). 결정 2건(AskUserQuestion): **① 계약에 없는 시안 요소는 "레이아웃 + 클라 파생까지"**(권장안 — 서버 변경 0) **② org 참조 스레딩은 가장 뒤로**(org 자체를 먼저 정의하고 도메인+시안 일괄 결정 → 신규 이월 **A7**).
**① 실사가 계획을 바꿨다.** 시안 캔버스에 기준정보 **9종 전부** `*MasterDetail` 프레임이 있었다(제작 요청 불요). 한 장을 열어 보니 **조직(ui_spec 상 Pattern A)도 좌 452 px 2단**이었다 — 즉 **A/B 아키타입은 *인스턴스 tier 유무*이지 배치가 아니다**. "Pattern A 는 2단이 아니다"라는 내 전제가 틀렸고, 7뷰 전부가 대상이 맞았다.
**② 되는 것은 파생으로 전부 채웠다(서버 변경 0).** 사용자 **RBAC 유효 권한 격자**(`rbac.ts ROLE_PERMISSIONS` — 서버는 역할 문자열만 주지만 권한 매트릭스의 SSOT 가 클라다) · SW **버전 계열**(`name` 그룹핑 — 계약에 "계열" 엔티티가 없다. 목록에서 모으지 않고 따로 조회하는 이유는 **같은 이름의 다른 버전이 다음 페이지에 있으면 계열이 하나뿐인 것처럼 보이기** 때문이고, 서버 `name` 이 LIKE 라 **정확 일치 재필터**가 필수다) · 작업 템플릿 **스텝 체인**(`mission_skeleton`, 끊긴 PackRef 는 id 를 밝힌다 — 빈칸이면 "스텝이 비었다"로 읽히지만 실제로는 참조 문제다) · 배경 **"핀한 솔루션" + "업데이트 가능"**(`GET /solutions?map_id=` 가 이미 exact 필터, 핀 판정 = `world_pack_hash` vs 최신 월드팩. **계보 로딩 중에는 칩을 띄우지 않는다** — 빈 배열을 최신으로 읽으면 모든 솔루션이 한순간 "업데이트 가능"이 되어 없는 작업을 만든다).
**③ 안 되는 것은 빈칸 대신 사유를 적었다.** 장비 설치 유닛(서버 확장 이월) · SW 배포 인스턴스(MS-008) · 작업 템플릿 분기 DAG(TASK-146). ui_spec 이 이미 이월로 못 박은 항목들이라, 자리를 비우는 대신 **왜 없는지**를 화면에 쓴다.
**④ 솔루션 구성 매니페스트에 오버레이 행 신설.** ADR-020 합성 5요소 중 **솔루션이 유일하게 소유·편집하는 부분**이 매니페스트에서 빠져 있었다 — "이 번들이 고정한 구성"을 읽고도 레이아웃을 그렸는지조차 알 수 없었다. 노드/링크/존 수 + 편집기 링크(기존 오버레이 문서 엔드포인트 파생).
**⑤ 대조가 잡은 실결함 6건.** ⓐ **`Map.version` 을 발행 버전처럼 노출** — 목록 배지가 `v2` 인데 발행 계보에는 `v1` 뿐이었다. `Map.version` 은 편집마다 +1 되는 **낙관적 잠금 카운터**다(서버 주석 명시). 계약이 행마다 발행 번호를 주지 않으므로 목록에서 빼고 상세 배지는 계보에서 직접 가져왔다. ⓑ **작업 템플릿 제목만 "작업양식"으로 드리프트** — 네비·브레드크럼·ui_spec 은 전부 "작업 템플릿". 한 이름으로 이동해 다른 이름에 도착한다(#110 브랜드 라벨 충돌과 같은 클래스). ⓒ **공용 툴바가 필터 3개를 3줄로 쌓음** — `fillHeight` 규칙이 필드마다 `width:100%` 를 강제했는데, 검색 하나짜리 목록을 전제한 규칙이었다. ⓓ **이름 셀 서브라인이 gridcell 접근성 이름을 오염** — "1층 피킹장"이 "1층 피킹장 DXF · site-plan.dxf"가 되어 이름 기반 조회가 전부 어긋났다(E2E 가 적발). `aria-hidden` 으로 제외 — 낭독기가 한 덩어리로 읽던 것도 함께 고쳐졌다. ⓔ **상세 제목이 heading 이 아니었다** — 크게 보이지만 접근성 트리에서는 본문 문단이라 제목 이동에도 조회에도 안 잡혔다(→ level 2). ⓕ **배경 임포트 안내가 선택 전에는 안 보였다** — 상세로 옮겼는데, 그건 임포트가 무엇을 받는지에 대한 안내이고 임포트하려는 사람은 아직 아무것도 고르지 않은 상태다.
**⑥ 시안 자체의 오류 2건.** ⓐ `SolutionDetailFrame` 이 **Live 솔루션에도 "배경 업데이트"** 를 그렸다 — ADR-020 이 Live·Retired 번들을 동결하고 서버가 거부하므로 **구현이 맞고 시안이 앞서갔다**. ⓑ 시안 3장이 **org 참조 스레딩**을 전제 — #094 결정과 정면 충돌(→ A7).
**⑦ 편집기는 오히려 구현이 앞섰다.** `LayoutEditorFrame` 이 노드·링크·앵커·장비를 "후속 제공(0건)"으로 그려 뒀는데 실화면은 전부 동작하며 실 카운트를 낸다.
**검증**: tsc `--force` · eslint **0 error** · **vitest 123** · **E2E 40/40**(33 → 40). 신설 `master-layout.spec.ts` 7건 = **배치를 문구가 아니라 기하로 고정**한다(상세 패널이 목록 오른쪽에서 시작하는가) — 세로로 쌓아도 화면은 멀쩡히 그려지고 뷰별 테스트는 전부 통과하므로, 이 회귀는 조용하다. 실제로 #110 이전에 그 상태로 여러 세션이 지나갔다. 브라우저 육안·기능 확인 = 9뷰 선택 흐름 · 솔루션 4탭 · 편집기. 문서 = `ui_spec` §3.1.1·§3.1.2 개정.

---

## 이관분 (#116 마무리 하베스트, 2026-07-27)

> R1(최근 3세션 본문 유지) 적용 — #116 완료 서사 추가로 **#113 원문**을 여기로 이관. project_state 본문에는 #116 · #115 · #114 가 남는다.

**✅ 완료(#113) — 이월 A3 · A8 · A4-b 해소 + ADR-031 신설.** Master 지시("A3에 대해 논의후 A3 시작" → "A8 진행" → "A4 진행" → "측위 프로파일 ADR 저장까지 가자"). 커밋 9건 전량 푸시.

**〔A3 — 테스트 데이터 누적〕**
**① 해법이 두 번 바뀌었고, 두 번 다 Master 쪽이 옳았다.** AI 원안은 **테스트 DB 격리**였다(문제를 *옮긴다*). Master 가 **고정 시드**를 냈고(문제를 *줄인다*), 이어서 **테스트 전용 강제 삭제 API** 를 냈다(원인을 *제거한다*). AI 가 본 축은 *어디에 쓰느냐*였고 Master 가 본 축은 *무엇을 쓰느냐* → *왜 안 지워지느냐* 였다. 최종안은 spec 재구성이 0 이다.
**② 누적은 게으름이 아니라 구조였다.** `users` 삭제는 `UPDATE ... SET state='Deleted'`(BR-SOL-05) — **API 가 허용하는 최대치를 다 해도 행이 남는다**. 지울 수 없는 부류가 **넷**(논리삭제 사용자 · 단일 라이브 승격 솔루션 · `RESTRICT` 조직·배경 · **승인 팩 불변**) — 착수 시엔 셋으로 봤고 넷째는 실측이 찾았다. 넷 다 운영에서 옳으므로 제품 규칙은 손대지 않고 **테스트에만 뒷문**을 냈다.
**③ 노출 방식이 이 작업의 핵심 안전 결정이다 — cargo feature(런타임 플래그 아님).** `test-support` 가 꺼지면 코드가 **바이너리에 존재하지 않는다**. `if env == "test"` 류는 설정 실수 한 번이면 켜지고, 이 엔드포인트는 단일 라이브 보호·감사 추적·라벨 가드를 **전부 우회**한다. 켜진 빌드는 기동 시 `THIS BUILD MUST NOT BE DEPLOYED` 를 찍고, 릴리즈는 `--all-features` 금지.
**④ 폭발 반경을 좁혔다.** 대상 + **대상이 소유한 것만** 지운다(솔루션→오버레이·게이트 / 배경→버전·잡·월드팩 + **디스크 자산 회수** / 조직→라벨 **분리**). 대상을 가리키는 **형제 행은 불가침** — 공유 개발 DB 에서 한 spec 의 정리가 남의 데이터를 부수면 안 된다. 소유 경계 밖이 막으면 **409 로 무엇이 막는지 이름을 댄다**.
**⑤ 부재를 테스트로 고정했다.** `tests/test_support_gate.rs` 의 두 반쪽은 절대 같이 컴파일되지 않는다 — **feature 없음 = 404**(출하 빌드에 없다는 것을 *실패할 수 있는 형태*로 고정. 주석은 실패할 수 없다), feature 있음 = 실제로 지워지는지 + **공개 경로는 여전히 거부하는지**까지 단언.
**⑥ 실측이 범위를 세 번 넓혔다.** AI 가 "잔재 남기는 spec = 3개"로 잡았는데, **실행 전후 행 수 delta** 를 재니 **7개**였다. `layout-editor` 의 사용자 정리는 **204 를 받고도 행을 남기고 있었다**(논리삭제). 문서·코드 읽기가 아니라 숫자가 판정했다.
**⑦ AI 가 자기 제안 하나를 철회했다.** purge 규칙을 "시드에 없으면 쓰레기"로 바꾸자고 했는데, 그건 **안전 방향이 뒤집힌다**(지금은 "모르면 안 지운다" = 사람 데이터 보호, 새 규칙은 "모르면 지운다" = 사람 데이터가 곧 시드 밖). 추측 기반 유지 + 조직만 보강.
**⑧ skip-그린도 동봉 해소.** `PROBE_REQUIRE_DB=1` 이면 `TEST_DATABASE_URL` 부재가 **panic**(맨몸 `cargo test --workspace` 는 skip 유지). #109·#112 2회 발생, 변수가 하나 더 느는 이 시점이 3회차 확률 최고였다.
**⑨ AI 오류 1건**: Master 가 "논의하자"고 했는데 `AskUserQuestion` 으로 선택지부터 들이밀었다("나도 말좀하자"). 논의 요청 ≠ 선택지 요청.
**검증**: fmt · clippy `-D warnings` **양쪽 feature 구성** · solution 서버 **139**(default) / **145**(feature, gate 7 신설) · tsc `--force` · eslint **0 error** · **E2E 42**(41 + 신규 setup 1) · `PROBE_REQUIRE_DB` 게이트 실발화(9건 즉시 실패) · **feature 없는 서버로 E2E → 40건 미실행**(의도된 정지) · **핵심 판정 = 전체 E2E 전후 16개 테이블 행 수 delta 0**(배선 전 같은 측정 = `+1 sol +1 map +1 usr +1 mapver`, 다음 라운드 `+2 wi`).

**〔serve / serve-test 바이너리 분리 — Master 제안〕** AI 가 "`cargo test` 뒤엔 재빌드 필요"를 **문서 4곳에 경고로** 적었더니 Master 가 되물었다: *"바이너리 이름 자체를 테스트 전용으로 바꾸면 되지 않아?"* 맞는 지적이고, **AI 가 cargo feature 를 고를 때 쓴 논리("끄는 게 아니라 없애는 것으로 막는다")를 정작 바이너리에는 적용하지 않았다.** `src/serve.rs` 로 본문 추출 → `serve`(출하) / `serve-test`(`required-features`) 두 bin. **기본 빌드·`cargo test` 가 타깃을 아예 건너뛴다** — md5 로 실증(테스트 전후 해시 동일). 방금 쓴 경고 문서 4곳은 **되돌렸다**(없어진 함정에 대한 경고는 그 자체가 잘못된 기록).

**〔잔재 청소 + 범위 정정〕** 새 강제 삭제 API 로 치웠다(SQL 경로와 달리 **디스크 자산까지 회수**). **255행 + 고아 자산 96디렉터리**(3.2M → 109K). 청소가 **실결함 1건**을 잡았다 — `test-admin` 이 422 로 막혔고, 원인은 그 사용자가 승인한 팩의 `approved_by` 참조였다. 조직 라벨과 같은 성질인데 놓쳤다: **작성자 스탬프는 소유가 아니다** → 5종 NULL 분리 + 그 형태를 테스트로 고정. **그리고 "delta 0" 은 E2E 한정이었다** — Rust 통합 스위트는 여전히 쌓인다(3회 실행에 사용자 +30) → 신규 이월 **A10**.

**〔A8 — 계약 부재 필드 `*` 표기〕** Master 아이디어대로 서버 확장 없이 표기로 처리. `DetailAttribute.pending` → 라벨 `*`(장식, `aria-hidden`) + 값 자리 **"계약 준비 중"** + 격자당 범례 1줄. **별표만으로는 부족하다** — 낭독기는 "표시명, —"만 듣는다. **뜻은 글이 진다**. **대상이 실사로 줄었다**: 조직 상태·사용자 계정 잠금은 이미 구현됐고, **조직 담당자는 ADR-030 이 의도적으로 기각**한 것이라 `*` 로 표시하면 **없는 계획을 광고**하게 된다 → 최종 8칸. 세 종류를 섞지 않는 규칙을 `ui_spec` §3.1.1 에 기록(계약 부재 *속성* = `*` / *기능·액션* = 사유 문구 / *기각된 것* = 표시 안 함).

**〔툴바 세로 쪼개짐 — 육안 적발〕** A8 스크린샷에서 `임포트` 가 "임/포/트"로 렌더. `BackgroundsView` 만 `toolbarSlot` 을 `<Stack>` 으로 감싸 공용 규칙이 검색 필드에 닿지 못했다. 8뷰와 같은 형태로 되돌리고 공용 층에서 버튼 수축 금지 + **기하로 고정**.

**〔A4 — 대조 + A4-b 구현〕** 착수 조건대로 먼저 대조했고, **초기 위치 지정이 두 벌이며 양쪽 다 반쪽**임이 드러났다(기준정보 `seed_pose` = 저장되나 **소비처 없음** / 관제 폼 = **새로고침에 소멸** + 로봇 ID 타이핑). 폼 제거 → **로봇 팝업 → 지도 2클릭** → `seed_pose` 영속·하이드레이트. 0021 마이그레이션이 "소비처 = 관제 맵"이라 적어 둔 자리가 처음으로 채워졌다. **브라우저가 AI 의 버그를 잡았다**: `setState` **업데이터 안에서** dispatch·저장을 호출 → StrictMode 이중 호출 → **PUT 두 번** → 늦은 쪽이 낡은 ETag 로 **412**. 테스트로는 못 잡는다. **남는 한계(명시)**: 저장된 시드는 **아직 안 보인다**(`livePose` 가 항상 이긴다) — 그게 **A4-a**.

**〔ADR-031 — 측위 프로파일 도메인〕** Master 가 A4 논의 중 제기. **ADR-027 §5 의 결함을 정확히 짚었다** — 저장 키 `(robot, frame, map)` 은 8점 방문을 **로봇 수에 비례**시켜(100대 = 100회) 현장 절차를 실행 불가능하게 만든다. 아무도 수행하지 않는 동안 드러나지 않았을 뿐이다. AI 가 "각자 만든 SLAM 맵이면 프레임이 갈린다"는 **관측 문제**를 제기했고, Master 가 **소유로 해소**했다 — 우리가 맵을 배포하면 묻지 않아도 안다. 그 결과 **배포가 곧 재정합 트리거**가 되어 ADR-027 §6 의 staleness 가 처음으로 판정 가능해진다. 명명은 `Package`(SW 패키지 충돌)·`Set`(불명) 기각 → **측위 프로파일**. ADR-027 은 **Superseded 아님** — 키 하나만 정정.

**전체 검증**: 서버 fmt·clippy 양쪽 구성 · **139(default) / 146(feature)** · 클라 tsc `--force` · eslint **0 error** · vitest **114** · **E2E 45** · **실서버 브라우저 실조작**(시드 제스처 → DB 기록 → 재진입 복원).


---

## 이관분 (#117 마무리, 2026-07-28)

> R1 하베스트: project_state.md ✅완료(#114) 원문 + my_state.md 세션 Intent(#112-B 이하)·결정/작업 메모(#113 이하) 원문. 사실 손실 없이 이관. 현재 상태는 각 본문(요약+포인터), 상세 1차 SSOT 는 각 세션 로그.

### project_state.md — ✅완료(#114) 원문

**✅ 완료(#114) — 이월 A6 · A11 · A4-a 해소.** Master 승인("권장대로") — AI 권장 순서(작은 것 둘 먼저 → A4 종결) 그대로.

**〔A6 — 미니맵 겹침〕**
**① 겹침을 위치로 피하지 않았다.** 좌하단에서 다른 데로 옮겨도 그 자리의 대상과 겹친다 — 지도는 어디나 대상이 있다. Master 방침대로 지도 도구의 표준 관용구를 그대로 썼다: **사용자가 치울 수 있게 하고 그 선택을 기억한다**.
**② OL 이 토글은 주고 이벤트는 안 준다.** `OverviewMap.collapsible` 은 버튼까지 만들어 주지만 `handleToggle_` 이 사설 필드만 뒤집어 **`change:collapsed` 같은 것이 없다**. 그래서 버튼 클릭을 직접 듣는다 — OL 자신의 리스너가 생성자에서 먼저 등록되므로(같은 대상·같은 단계) 우리 핸들러가 도는 시점에는 `getCollapsed()` 가 이미 새 값이다.
**③ 지속을 `uiSlice` 에 두지 않았다.** 리포의 관용구는 uiSlice + store 리스너(테마·SideNav)지만, `LayoutCanvas` 는 스토어를 모르는 leaf 캔버스이고 **Storybook preview 에 redux Provider 가 없다**. 읽는 곳이 캔버스 하나뿐인 값을 위해 그 결합과 스토리 깨짐을 만들 이유가 없다 — 소비처가 늘면 그때 승격한다(그 판단을 모듈 주석에 적어 뒀다).
**④ 화살표는 접근성 이름이 될 수 없다.** `«`/`»` 를 낭독기가 읽어 봐야 무엇이 접히는지 알 수 없다 → `aria-hidden` 장식으로 두고 이름은 글로(`미니맵 접기`/`미니맵 펼치기`), 상태는 `aria-expanded`. #113 A8 의 "별표만으로는 부족하다, 뜻은 글이 진다"와 같은 규칙이다.
**⑤ 접히면 상자 장식도 함께 접는다.** ol.css 가 미니맵 본체만 숨기므로 테두리·그림자를 그대로 두면 **22 px 버튼 둘레에 빈 액자**가 남는다.

**〔A11 — 바이너리 이름 정규화〕**
**① 문제는 충돌이 아니라 주인 없음이었다.** 아직 충돌하지 않지만 `serve`·`migrate`·`openapi` 는 일반명사라 프로세스 목록·`target/debug/` 에서 무엇인지 알 수 없고, **모든 크레이트의 bin 이 같은 디렉터리에 떨어진다** — #113 이 실제로 당한 덮어쓰기와 같은 클래스다. `<서버>-<동사>` 로 통일(solution 4종 개명 · `robot-serve` 신설 · fleet 은 이미 정합).
**② 당시 기록은 손대지 않았다.** 세션 로그·`state_archive`·Done Task 셀의 옛 이름은 **그때 사실**이다. 고치면 기록이 아니라 위조가 된다. 갱신한 것은 지금 실행되는 것(Cargo·스크립트·설정)과 지금 읽히는 지침(README·doc comment·컨벤션)뿐.
**③ 구 이름 산출물을 지웠다.** `target/debug/` 에 `serve.exe` 가 남아 있으면 그게 정확히 A11 이 없애려던 혼동이다 — 이제 옛 이름으로 실행하면 그냥 실패한다(조용히 옛 바이너리가 뜨는 것보다 낫다).
**④ 규칙을 등재해 드리프트를 막았다.** `coding_convention.md` §Rust 에 한 행 추가 — 이름을 고치는 것만으로는 다음 크레이트가 또 자기 방식을 만든다.

**〔A4-a — `localized` 계약 관통, A4 전건 종결〕**
**① 좌표를 `Option` 으로 만들지 않았다.** 후보는 셋이었다(플래그 동행 / x,y,theta 각각 Option / pose 객체 Option). **VDA5050 자신이 쓰는 모양**(`agvPosition{x,y,theta,localized}`)을 그대로 나르는 쪽을 골랐다 — 원천 프로토콜과 같은 모양이면 어댑터가 번역할 것이 없고, 클라 런타임 프레임 가드가 `x/y/theta` 를 **필수 숫자**로 요구하는 규율도 그대로 산다.
**② 핵심은 "원점은 실재하는 자리"다.** 측위 전 로봇은 원점을 보고한다(프로토콜상 좌표를 안 보낼 방법이 없다). 플래그가 없으면 **"모른다"와 "(0,0) 에 있다"가 같은 값**이 되고, 운영자가 찍은 시드는 아무도 재지 않은 (0,0) 에 영구히 진다 — #113 이 저장을 열어 놓고도 화면이 아무 일도 안 하던 이유가 이것이다.
**③ 5홉을 관통했다.** `mapper.rs`(**`agv_position` 부재도 `localized:false` 로 접는다** — 없는 것과 못 믿는 것은 하류에서 같은 판정이다) → ports `RobotStateUpdated.localized`(**serde default `true`** — 필드 이전에 쓰인 페이로드는 전부 "이 pose 는 의미가 있다"는 뜻이었으므로 `false` 로 읽으면 과거를 왜곡한다) → `RobotSnapshot::initial` = **false**(한 번도 보고하지 않은 로봇은 원점에 서 있는 게 아니다) → `RobotLive` → **드리프트 가드가 openapi 재생성을 강제**(설계대로 빨갛게 떴다) → 클라 `livePose = localized ? pose : null`.
**④ 클라의 판별자가 틀리게 됐고 함께 고쳤다.** 유령 스윕과 시드 해제가 `livePose !== null` 로 **"서버가 아는 로봇"**을 판정하고 있었다. A4-a 이후로는 **측위 전 로봇도 `livePose` 가 null** 이라 시드 전용(클라 소유) 항목과 구분되지 않는다 → 프레임에서 사라져도 유령으로 남고, 시드를 지우면 서버가 아는 로봇이 삭제됐다가 다음 틱에 되살아난다(선택도 풀린다). `lastLiveMs` → **`lastFrameMs`** 로 개명해 뜻을 바로잡고 판별을 그쪽으로 옮겼다.
**⑤ 구현이 회귀를 낳았고 같은 커밋에서 막았다.** 팝업은 마커에 앵커돼 있는데 측위 전 로봇은 마커가 없다 → **초기 위치 지정이 그 로봇에게만 닿지 않는다.** 시드가 가장 필요한 로봇이 정확히 그 로봇이라, 이대로면 A4-a 는 A4-b 를 막는 변경이 된다. 앵커를 **현장 extent 중앙**으로 두고(뷰 중심이 아니라 extent 중심 — 팬·줌에 미끄러지지 않는다) 팝업이 구역 대신 **"위치 미상"**을 직접 말하게 했다. 자리를 비우면 "존 밖"과 "위치 자체를 모름"이 구분되지 않는다.
**⑥ 계약 문서의 예시가 구현과 달랐다.** `interface_contract` §6.3.1 이 `map_id`·`driving`·`battery_soc` 를 적고 있었는데 셋 다 구현에 없다(실제는 `mode`·`health`·`battery`(0–1)·`status`·`current_task`). `localized` 를 더하는 김에 예시 전체를 실 `RobotLive` 로 교체하고 SSOT 가 어디인지 명시했다.
**⑦ 실서버 검증은 시뮬을 뒤집어서 했다.** 시뮬 플릿은 접지 진실을 알아 **항상 `localized: true`** 다 — 즉 이 경로는 실 VDA5050 어댑터가 붙기 전에는 제품에서 자연 발생하지 않는다. 그래서 sim 어댑터를 **일시적으로** `false` 로 뒤집어 실서버(`fleet-serve`)로 굴리고, 확인 후 **되돌린 것을 `git diff` 로 확인**했다. 관측: WS 프레임 `SIM-01/SIM-02 x=0 y=0 localized=false` → 시드 있는 SIM-01 은 **시드 위치에 반투명 마커**, 시드 없는 SIM-02 는 **마커 없이 팝업이 "위치 미상" + 초기 위치 지정 액션**.

**〔환경 함정 — 실측〕** `npm run dev` 가 말없이 5175 로 올라갔다. 원인은 **이전 세션의 죽지 않은 vite 두 개**(4:23·6:06 자)가 5173·5174 를 물고 있던 것. Playwright 는 5173 만 보므로 그대로 뒀으면 **E2E 가 옛 코드를 테스트**한다 — 전부 초록인 채로. 죽이고 5173 에서 다시 띄운 뒤 스위트를 돌렸다.

**커밋 4건 전량 푸시 완료**(`0e83bd9` A6 · `568acd8` A11 · `d2ab1de` A4-a · `eadb2c8` 마감 — `origin/develop` HEAD = `eadb2c8`).

**검증**: fmt · clippy `-D warnings`(workspace, all-targets) · **cargo test --workspace 전 스위트 그린** · fleet openapi 재생성 + `gen:api:fleet` · tsc `-b --force` · eslint **0 error** · **vitest 131**(+4) · **E2E 47**(45 → 47, `fleet-monitor` A4-a 2건 신설 + `layout-editor` 렌더 테스트에 A6 기하·지속 단언 추가) · **실서버 브라우저 실측**(A6 = 170×128 → 26×26 → 새로고침 후에도 접힘, `localStorage` `true` / A4-a = 위 ⑦).

### my_state.md — 최근 결정/작업 메모 원문 (#113 · #112-B · #112-A · #111)

- **#113 (2026-07-26)**: **A3 · A8 · A4-b 해소 + ADR-031 신설 세션(커밋 9건).** **방향을 세 번 바꿨고 세 번 다 Master 쪽이 옳았다** — A3 해법(AI: DB 격리=문제를 옮김 / Master: 강제 삭제 API=원인 제거) · 함정 제거 방식(AI: 경고 문서 4곳 / Master: 바이너리 이름 분리=충돌 물리적 불가) · ADR-027 저장 키(AI: A4 를 계약 필드 문제로만 봄 / Master: 정합의 **소유 단위**가 틀렸다). 공통점은 **AI 가 문제를 다루려 한 자리에서 Master 는 문제를 없앴다**는 것. AI 기여는 그 방향 위의 **안전 조건**이었다(런타임 플래그가 아닌 컴파일 배제 · 소유 경계에서 멈추는 폭발 반경 · 부재를 고정하는 테스트 · 별표에 글을 함께 · 측위 맵 원점 문제 제기 → Master 의 소유 해법을 끌어냄). **교훈 6건(신규)**: ① **누적이 구조면 정리 로직으로 못 닫는다**(논리삭제·불변기록·보호규칙 위에서는 성실한 teardown 도 행을 남긴다 → [[knowledge_base]] #27) ② **위험은 끄지 말고 없앤다**(cargo feature + 바이너리 분리 → KB #28) ③ **"없다"를 테스트로 고정**(주석은 실패할 수 없다 → KB #29) ④ **성공 응답 ≠ 사라짐**(204 받고도 논리삭제 → KB #30) ⑤ **범위는 숫자로 산정**(내 목록이 세 번 틀렸고 행 수 delta 가 고쳤다 → KB #31) ⑥ **관측이 어려우면 소유를 검토**(맵을 묻는 대신 배포 → 재정합 트리거까지 따라옴 → KB #34). **AI 가 범한 것**: "논의하자"에 선택지 메뉴로 답함("나도 말좀하자") · "delta 0" 을 범위 한정 없이 보고(E2E 한정 → A10 등재) · `setState` 업데이터 부수효과로 412 유발(→ 안티패턴 #12) · 이월 표 기술 부정확(`localized` 위치) · 메모리 **인덱스** 한 줄만 보고 판단(본문은 이미 교정돼 있었다). 검증 = 서버 139/146 · vitest 114 · **E2E 45** · 실서버 브라우저 실조작.
- **#112-B (2026-07-26)**: **이월 A7 해소 세션 — 조직 라벨 스레딩(ADR-030).** **교훈 9건**: ① **YAGNI 판단은 뒤집는 게 아니라 트리거를 기록하는 것** ② **대상 목록이 아니라 판별 원칙**(원칙이 "로봇은 개체에만"이라는 비직관적 결론까지 끌어냈다) ③ **되돌리기 쉬운 방향**(필수는 폼=운영정책, 스키마는 열어 둔다) ④ **제약 위반을 사용자 메시지로 쓰지 않는다**(FK 는 테이블 하나만 지목하고 멈춘다 → 미리 전부 세어 그 숫자를 문구로) ⑤ **지울 수 없게 만들면 은퇴시킬 자리를 함께**(RESTRICT ↔ 비활성은 한 쌍, 은퇴가 기존 참조를 다시 쓰면 안 된다) ⑥ **선택기에서 현재 값을 빼면 저장이 곧 삭제** ⑦ **PUT 전체 교체에서는 필드를 빼는 것이 지우는 것**(E2E 의 동시 수정 PUT 이 라벨을 지웠다 — 모든 API 소비자의 성질) ⑧ **게이트 환경변수 미확인 = 거짓 그린**(TEST_DATABASE_URL, #109 와 같은 클래스 재발) ⑨ **컬럼 하나가 그 줄의 기하를 바꾼다**(상태 칩이 행 액션을 패널 밖으로 밀었고 테스트는 전부 통과 — Playwright 는 스크롤해서 클릭한다).
- **#112-A (2026-07-26)**: **이월 A2 해소 세션 — Fleet WS `/ws` 인증(ADR-029).** **교훈 8건**: ① **매체가 인증 방식을 정한다**(브라우저 WS 는 커스텀 헤더 불가 → 남는 통로는 서브프로토콜) ② **에코는 장식이 아니라 계약**(서버가 서브프로토콜을 안 고르면 브라우저가 스스로 실패 — 서버는 멀쩡해 보인다) ③ **인증은 핸드셰이크에서 안 끝난다**(15분 자격 위 몇 시간짜리 소켓 → 만료·로그아웃·역할 강등이 영영 반영 안 됨) ④ **복구 경로는 하나**(refresh 회전을 REST·WS 가 나눠 가지면 늦은 쪽이 폐기 토큰으로 실패 → 멀쩡한 세션 로그아웃) ⑤ **자격은 값이 아니라 공급자**(연결 시점 값을 붙잡은 재연결 = 방금 만료된 토큰 재사용) ⑥ **가로채는 테스트는 가로채는 경로를 못 지킨다**(E2E `routeWebSocket` → 인증 경로 커버리지 0, 전부 초록이라 빠진 줄 모른다) ⑦ **인증 컴포넌트에 "설정 없으면 통과" 폴백 금지**(fail-closed 기동) ⑧ **계약 문서가 서로 다른 말을 하면 실행 가능한 쪽이 맞다**(§2.4 서브프로토콜 vs §6.1 `Authorization` 헤더 — 후자는 브라우저가 못 하는 일). 검증을 테스트에서 멈추지 않고 실서버 5경로 + TTL 30초 만료 재연결까지 굴렸다.
- **#111 (2026-07-26)**: **A1 종결 세션 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조.** **교훈 8건**: ① **분류어는 무엇을 가르는 축인지부터** — Pattern A/B 를 배치로 읽어 "A 는 2단 아님"으로 오판했는데 시안 한 장이 바로잡았다(→ [[knowledge_base]] #19). ② **시안↔계약 격차 = 결정 목록**, 뷰마다 묻지 말고 모아서 한 번에(→ KB #20). ③ **못 채우는 칸엔 사유를** — 빈 자리는 "없음"과 "고장"을 구분 못 한다. ④ **낙관적 잠금 카운터를 버전으로 띄우지 말 것**(`Map.version`, → KB 안티패턴 #10). ⑤ **셀 보조 텍스트가 접근성 이름을 오염**시킨다(→ 안티패턴 #8) — E2E 가 적발. ⑥ **크게 보이는 것 ≠ 제목**(스타일만 준 `<p>`). ⑦ **배치 회귀는 조용하다 → 기하로 고정**(→ 안티패턴 #9, `master-layout.spec.ts`). ⑧ **안내는 설명하는 동작 옆에**(→ 안티패턴 #11). **적발**: 실결함 6건 + **시안 오류 2건**(Live 배경 업데이트 = ADR-020 위반 · org 스레딩 = #094 위반). 검증 = vitest 123 · E2E 40/40 · eslint 0 err.

### my_state.md — 세션 Intent 원문 (#112-B · #112-A · #111 · #110 · #109 · #108 · #107 · #106)

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #112-B | 2026-07-26 | **이월 A7 해소 — 조직 도메인 확정 + 라벨 스레딩** — Master "A7 시작" → 현황 조사 보고(결정 이력·구현·어긋난 곳) → 5축 질문 → Master 답변 + **AI 이견 1건 채택**(계층은 분리) + 조건부 1건(사용자 필수 = DB 아닌 **폼**) → ADR-030 → 서버(0026 마이그레이션·8엔티티·참조 통계·삭제 가드) → **Master 요청으로 시안 수정 프롬프트 3종 작성** → 시안 갱신 확인 → 클라 9뷰 배선 + 공용 표면 4종 | MS-007 / ADR + 마이그레이션 + 8엔티티 + 9뷰 + E2E + 캐노니컬 3문서 | **Done** — solution 실DB 전 스위트 그린(crud 9) · vitest 129 · **E2E 41/41**(+1) · 실서버 7경로 · 브라우저 육안. 커밋 3(미푸시) |
| #112-A | 2026-07-26 | **이월 A2 해소 — Fleet WS `/ws` 인증** — 브리핑 → Master "승인"(권장안 A2). 설계 3축을 착수 전 한 번에 올려 전부 권장안 확정(전달=서브프로토콜 / 검증=공유 HS256 / 만료=서버 close) | Fleet 서버 · 클라 소켓 · ADR-029 · interface_contract | **Done** — fleet 91 · vitest 129 · E2E 40/40 · 실서버 5경로 + 브라우저 만료 재연결 실측. 커밋 3(미푸시) |
| #111 | 2026-07-26 | **A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조** — Master "미커밋 먼저 푸시하고, 기준정보 나머지 7뷰 2단, 솔루션 편집기 세부 대조, 상황 봐서 A2" → 푸시(`8020250..a1f2201`) → 실환경 기동 → **시안 7장 전수 임포트 + 계약 대조** → 결정 2건(**파생까지 구현** / **org 스레딩은 뒤로**) → 2-A 재배치 2뷰(배경·작업지시서) → 2-B 신규 5뷰(사용자 RBAC 격자·장비 제원·작업 템플릿 스텝 체인·SW 버전 계열·조직) → 솔루션·편집기 대조 → **오버레이 매니페스트 행 신설** → E2E 회귀 2건 수정 + **배치 기하 가드 신설** | MS-007 / 기준정보 9뷰 + 솔루션 상세 + 공용 셸 + E2E + 문서 | 완료 (tsc `--force` · eslint 0 err · **vitest 123** · **E2E 40/40**(+7) · 브라우저 확인. 3커밋 + 마감, 푸시 전) |
| #110 | 2026-07-26 | **A1 시안 ↔ 실화면 동기화 착수** — Master "A1부터 시작, 범위는 공통프레임 + 관제" → **실환경 기동**(docker→서버 2종→vite)+ Playwright 로 실화면 캡처·조작 → 갭 목록화(공통 6 · 관제 7) → 공통 프레임 구현(브랜드·접기·뒤로/앞으로·브레드크럼·StatusBar·알림) → **실결함 3건 적발·수정**(WS Close 미읽음 · 초기 뷰 fit · 맵 재생성 시 스타일/피처 유실) → 관제(툴바·팝업·미니맵 타일) → Master "남겨둔 화면들 진행" → 결정 1건(**기준정보는 Pattern B 2뷰 먼저**) → `MasterDetailLayout`/`MasterDetailShell` 개편 + 로봇·페이로드 적용 → 솔루션·편집기 육안 대조 | MS-007 / 셸+관제+기준정보+서버 WS+문서 | 완료 (fmt·clippy -D · **fleet 80/0** · tsc·lint 0 err · **vitest 123** · **E2E 33/33** · 브라우저 확인. 6커밋, 푸시 전) |
| #110 | 2026-07-26 | **A1 시안↔실화면 동기화** — 공통 프레임(브랜드·SideNav 접기·뒤로/앞으로·브레드크럼·StatusBar·알림 벨) · 관제(맵 툴바·로봇 팝업·미니맵 배경 타일) · 기준정보 Pattern B 2단 재구성(`MasterDetailLayout`/`MasterDetailShell`/`CrudTable.titleBadge`·`fillHeight`/`EmptyState` panel) · **실결함 3건**(Fleet WS 미종료 · 초기 뷰 fit · 맵 재생성 스타일·피처 유실). fleet 80 · vitest 123 · **E2E 33/33** · 6커밋 |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태** — Master "② 관제 상세" → 브리핑에서 **우려 표명 1회**(`/ws` 무인증) → Master "이월 아님, #110 바로 착수" → 결정 3건 권장안(WS 계약 확장 단일 경로 / 맵 결선 포함 / 시안 기존 프레임 임포트 → **갭 없어 제작 불요**) → 세션 중 Master 추가 지시(**빈 상태 공통 표면**) → 서버 계약 확장(`RobotLive`·`FleetEvent`·`MissionLive`, 로스터 판정 서버 단일 권위 + Offline 신설) · B3 해소 · 맵을 편집기 `LayoutCanvas` 공용으로(구 2D 렌더러 폐지) · 운영현황 패널 · `EmptyState`/`BrandMark` + `CrudTable` 일괄 · **타입체크 게이트 증분 캐시 문제 적발·수정** → **후반부: Master 실화면 점검에서 결함 7건**(캔버스가 창 전체 덮음 · 컨트롤 바/통계 행이 칩 미추종 · 마커 미표시 · 유령 로봇 · 리사이즈 좌표 어긋남 · 401 미처리 · 라이브 없는데 연결됨) 전부 수정 + E2E 다국어 종속 해소 + 로케일 정합성 테스트 + DB 정리 | MS-007 / 계약+뷰+공통 컴포넌트+문서 | **부분 완료 + 재작업** — 전반부 "검증 그린" 보고가 사실이 아니었다(테스트가 내가 고른 경로만 덮음, 앱 미실행). Master 가 화면을 열자 결함 7건 노출 → 전부 수정·브라우저 확인. 최종 fleet 69 · vitest 117 · **E2E 29/29** · ui_spec v2.1 |
| #108 | 2026-07-25 | **갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4** — Master "갭 2건 먼저, 그다음 ③" → 결정 2건 권장안(B 슬라이스 = D1+D4 / 백포트 = v1.3.0 정식 릴리즈+흡수) → **Master 예외 승인**("미검증을 미리 공지하면 진행 가능") 에 대해 AI 방향 = 예외를 **미검증 명시**에 쓴다(소비자 목록 선언·컷라인 D4·즉시 공지) → A1 stale 표기 9곳 정리 · A2 **F-11/F-12 프레임워크 승격**(ko/en, PR #8, 태그 v1.3.0) + Probe MERGE 흡수 → D1 비동기 발행(202+`map_version_jobs`, 경계=판정가능/비싼것) · D4 자산 위생(janitor·회수·삭제가드) · D3 Layout Integrity 강한 연결성+사유 기록(0025) · D2 PNG 래스터 소스 | MS-007 + 프레임워크 / ADR Amendment 3 + 마이그레이션 2 + 코드 + E2E | 완료 (실DB 전 스위트 0 failed · **E2E 24/24** · 5커밋 푸시 · **예외 미사용** — 전 소비자 검증) |
| #107 | 2026-07-25 | **TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028** — Master "TASK-059B 시작" → 브리핑에서 문서 상충 우려 1회(OQ-UI-001 Open 인데 tech_stack=클라 WASM vs ui_spec·시안=서버) → 결정 3건 권장안 승인(서버 전량 / 파일시스템+DB 메타 / tracer 종단 관통) → ADR-028 신설 + OQ-UI-001 Close + tech_stack·ui_spec 정정 → 서버(0023 `map_versions`·dxf 파싱·tiny-skia 희소 피라미드·스테이징→재파싱 발행→타일 서빙) → 클라(위저드 4단계·계보·extent 서버 유래·캔버스 타일) → **E2E 가 결함 2건 적발**(해시 유일성 전역→계보 스코프 · clone 오버레이 미복사=ADR-020 축2 위반) 수정 | MS-007 / ADR+마이그레이션+코드+E2E | 완료 (fmt·clippy -D · solution 실DB 전 스위트 0 failed · 클라 tsc/lint/vitest 89 · **E2E 23/23**. 커밋 완료 `aadd347`~`438eaab`) |
| #106 | 2026-07-23 | **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR** — Master "트리거 대기 말고 A1~A4" → 결정 3건(하이브리드/얇은 슬라이스/전체 문구 정리) → A1 fusion 랭킹 하이브리드(동결 소스 격파 해소, 신규 3테스트) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증(신규 2테스트) · A4 기록 문구 정리(추적 33건→0, imported_context 보존). 이어 Docker 방침 교정(AI 직접)·DB 직접 실행(seed 형식 버그 적발·수정)·로그/state 문구 정리·ADR-027+TASK-156 프레임 정합 신설(MS-012) | 워크스페이스 / 코드+ADR+TASK+문서 | 완료 (reflector 64·probe-tests 57·**solution DB 전체 그린 0 failed**·클라 tsc/eslint. 커밋 완료 `d86d045`~`17abba1`) |

---

## 이관분 (#118 마무리 하베스트, 2026-07-29 — #119 세션에서 소급 실행)

> #118 세션이 마감(`마무리`) 없이 종료되어 #119 세션 시작 시 소급 마감했다. R1 규칙(완료 서사 최근 3세션 = #118·#117·#116 본문 유지)에 따라 초과분을 원문 이관한다.

### project_state.md ✅완료(#115) 원문

**✅ 완료(#115) — 이월 A10 · A9 해소 + 측위 프로파일 B14 이관 + `storages/` 재편.** "지시만 하면 착수" 목록이 **비었다**.

**〔측위 프로파일 — 논의 후 이월〕**
**① 실사가 전건을 정정했다.** Master 관측("core 에 node/link/port 가 안 보인다")을 확인했더니 `core/probe-world/src/entity.rs` 에 `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 가 **전부 있었다**(열어 두신 `world_pack.rs` 는 팩/매니페스트라 안 보이는 게 맞다). 반대로 Master 의 **추론은 정확**했다 — 정합 아티팩트의 실체는 "제어점의 CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균" 대응 표이고 ADR-027 §2 와 일치한다.
**② AI 판단 오류 1건 — "막혔다"가 틀렸다.** AI 는 "sim 이 접지 진실을 알아 정합이 항등이므로 검증 경로가 닫혔다"고 했는데, Master 지적대로 **시뮬레이터에 측위 오차·누적 드리프트 모델을 넣으면** 실로봇 없이 전 구간이 검증된다. sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. #114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화인데 AI 가 그것을 일반화하지 못했다. **이 정정이 등재 문구를 바꿨다** — 트리거를 "첫 실어댑터"로만 적었으면 잘못된 자물쇠가 된다(B14 트리거 = 둘 중 먼저 오는 쪽).
**③ 미루는 근거.** 지금 만들면 아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개가 생기고, 실제 프로파일 두세 개를 보기 전에 스키마가 다시 정해질 공산이 크다. "빈 클래스 선점"은 더 나쁘다 — ADR-031 이 이미 모양을 기록했고, 소비처 없는 타입은 **검증을 늘리지 않으면서 관성만** 만든다.

**〔A10 — Rust 통합 스위트〕**
**① 범위를 숫자로 잡았다.** 2회 연속 delta 로 **멱등 시드 8행**(누수 아님)과 **진짜 누수 16행 + audit 29**를 분리했다.
**② 축이 둘이고 독립이라 둘 다 걸었다.** 격리 = `TEST_DATABASE_URL` 이 이미 독립 변수였고 가리키는 곳만 개발 DB 였다 → **`probe_solution_test`**(코드 변경 0). 회수 = **픽스처 진입 시**. Rust 엔 async Drop 이 없어 패닉한 테스트는 후행 정리에 도달하지 못하고, teardown 기반 정리는 **실패한 실행에서만 정확히 샌다**.
**③ 구조로 막았다.** `common::name(tag)` 가 **`t-<suite>-…`** 를 찍고 `SUITE = env!("CARGO_CRATE_NAME")` 이라 바이너리마다 자동으로 갈린다 — 회수 범위와 생성 범위가 **정의상 일치**한다. 바이너리들이 한 DB 를 공유하며 동시 실행되므로 더 넓게 지우면 **형제 스위트의 살아 있는 픽스처를 지운다**.
**④ 최대 누수가 예상과 달랐다.** `audit_log` +29 가 가장 컸고 그 행 주인은 **고정 시드 사용자**였다 → 시드까지 `stable_name` 으로 네임스페이스에 넣어야 회수됐다.
**⑤ 실행이 잡은 것 2건**: ⓐ 전 테이블이 `name` 인 줄 알았으나 **개체는 `serial_number`**(42703 으로 터짐) ⓑ **깨끗한 DB 가 잠복 순서 의존을 드러냈다** — `admin_user_id` 가 시드를 보장하지 않고 조회만 했는데 **이전 실행이 남긴 행**이 그 구멍을 메우고 있었다.
**판정**: default 3회 · feature 2회 연속 **19테이블 delta 0** · 개발 DB 무변경 · 잔재 36건 청소 후 세션 시작 스냅샷 복원.

**〔A9 — E2E 화면 결정론〕**
**① AI 가 B 를 비권장했다가 정정했다.** 반대 근거(크래시가 남긴 고정 이름이 409 를 낸다)는 **A10 에서 이미 푼 문제**였고, B 의 값(**스크린샷 비교의 전제**)도 과소평가했다. Master 질문에 정정하고 A → 검증 → B 순으로 진행.
**② A = 고정 시드.** setup 을 `auth → seed → chromium` 으로 확장, 타임스탬프 없는 데이터셋을 **멱등** 생성(조회 후 없을 때만 — **갱신은 안 한다**, 갱신하면 사람이 만져 둔 상태를 매번 되돌린다). 접두사 **`demo-`**: `e2e-` 를 쓰면 정리가 곧 **시드 파괴**다.
**③ 실사가 실결함 1건.** `master-layout.spec.ts` 가 여섯 뷰에서 그리드 **첫 행**을 잡았다 — 통과 이유는 이 머신에 마침 행이 있어서였고, 뷰가 비면 **조용히 skip** 되어 회귀를 놓친다. 즉 **데이터가 테스트 결과를 정했다**.
**④ B = 이름 고정.** `Date.now()` 전건 제거(12 spec · 29곳 → 0), 409 는 **`Cleanup.reclaim()`** 으로 해소. 이름은 **spec 마다 유일**하게(A10 과 같은 교훈 — `solutions` 와 `backgrounds` 가 둘 다 `e2e-bg` 를 차지할 뻔했다).
**⑤ 남은 것(범위 밖, 기록)**: 실행 간 개발 DB delta 는 **`audit_log` +17** 하나 — `admin` 행위의 감사 기록이라 사용자 삭제로 회수되지 않는다. #113 의 "16개 테이블 delta 0" 이 19개 중 16개였던 이유다.

**〔`storages/` 재편 — Master 지시〕** `map-storage/`·`ota-storage/` → **`storages/map/`·`storages/ota/`**(환경변수 이름 유지, 기본값만 이동). **딸려 온 것**: `storage_path` 가 DB 에 **루트 포함 전체 경로**로 저장돼 **7행 재작성**이 필요했다 — `config.rs` 주석은 정반대("루트를 바꿔도 로컬 변경")를 적고 있었고, 이 비용은 B10 에 등재했다. 검증은 실서버로: 타일 핸들러가 **파일 부재를 빈 투명 PNG 로 조용히 대체**하므로 200 은 증명이 아니다 → 환경변수 **없이** 기동해 타일 **md5 동일**(빈 PNG 아님) + `deploy` 200(저장 파일 재읽기 + SHA-256 + Ed25519 재검증).

**커밋 5건 전량 푸시**(`92b4318` storages · `fe0df9f` A10 · `a72296a` 기록 · `74cebb0` A9 · `63c5eb4` 기록 — `origin/develop` HEAD = `63c5eb4`).

**검증**: fmt · clippy `-D warnings` **워크스페이스 + 양쪽 feature 구성** · **cargo test --workspace 1876** · solution **139**(default) / **146**(feature) · tsc `--force` · eslint **0 error** · **vitest 131** · **E2E 48**(47 + seed).

### my_state.md 최근 결정/작업 메모 #114 원문

- **#114 (2026-07-26)**: **A6 · A11 · A4-a 해소 세션.** Master 승인("권장대로")으로 AI 권장 순서 그대로 — 방침이 이미 선 작은 것 둘을 먼저 치우고 A4 를 종결했다. **교훈 10건**: ① **겹침은 위치로 못 푼다**(지도는 어디나 대상이 있다 → 치울 수 있게 + 기억) ② **내장 위젯이 토글은 줘도 이벤트는 안 줄 수 있다**(OL `OverviewMap` 은 `change:collapsed` 가 없다 — 밖에서 지속하려면 *알림이 있는가*부터) ③ **원점은 실재하는 자리다**(부재를 나타내려면 좌표 밖에 자리를 만들어야 한다 → [[knowledge_base]]) ④ **원천 프로토콜의 모양을 이기려 하지 않는다**(좌표 `Option` 대신 VDA5050 의 플래그 동행 — 어댑터에 번역이 없고 클라 가드 규율도 산다) ⑤ **의미가 좁아진 필드는 그것을 프록시로 쓰던 자리를 전부 깨뜨린다**(`livePose` → 유령 스윕·시드 해제 두 곳이 조용히 틀려졌다 → `lastFrameMs` 로 이관. **계약을 좁힐 때는 프록시 사용처를 찾는 것이 본 작업**) ⑥ **접근성 이름은 글이어야 한다**(화살표 `«` 는 이름이 될 수 없다 — #113 A8 별표와 같은 규칙) ⑦ **개선이 낳은 회귀는 같은 커밋에서 막는다**("가장 필요한 대상이 가장 먼저 막힌다"는 형태를 의심한다) ⑧ **제품에서 자연 발생하지 않는 경로는 뒤집어서 굴린다**(sim 을 일시 반전 → 실서버 확인 → 되돌리고 `git diff` 로 증명) ⑨ **죽지 않은 dev 서버는 조용히 옛 코드를 테스트한다**(vite 가 말없이 포트를 옮기고 Playwright 는 5173 만 본다) ⑩ **당시 기록은 개명 대상이 아니다**(A11 에서 세션 로그·archive 의 옛 이름은 그대로 — 고치면 위조다). **AI 가 스스로 잡은 것 2건**: 팝업 접근 회귀 · 클라 판별자 오류. 검증 = 워크스페이스 전 스위트 그린 · vitest **131** · **E2E 47** · 실서버 브라우저 실측.

---

## 이관분 (#119 마무리 하베스트, 2026-07-29)

> R1 규칙(완료 서사 최근 3세션 = #119·#118·#117 본문 유지)에 따라 초과분을 원문 이관.

### project_state.md ✅완료(#116) 원문

**✅ 완료(#116) — Storybook 은퇴(ADR-032).** Master 가 "이제 사용 안 하게 된 것 같은데 확인해 보자" → 실사 → "불필요한 스토리북은 은퇴시키자".

**① Master 가 먼저 알아챘다.** AI 는 직전 세션까지 **`vitest 131`** 을 아무 의심 없이 보고했고, 그 131 이 **무엇의 합인지 물은 적이 없었다** — 실사해 보니 **unit 118 + storybook 13** 이었다.
**② 값을 못 하는데 게이트로는 돌고 있었다.** 스토리 **5파일/13개**(`play`·단언 **0**, 렌더 스모크), 커버리지 **56 컴포넌트 중 5**, #109 이후 신설 표면(MasterDetailShell·EmptyState·LayoutCanvas·기준정보 9뷰·RobotPopup·OperationsPanel)은 **스토리 0**. 그런데 `vite.config` 의 `storybook` vitest 프로젝트가 실 Chromium 을 쓰는 탓에 **CI 가 매 실행 Chromium 을 설치**하고 있었다.
**③ 결정의 수명이 다한 이유(Master 진술).** 최초 채택(#007~#008)은 **Claude Design 이 없던 시절**이라 코드 카탈로그가 AI 와 시안을 주고받는 유일한 표면이었다. 출시 후 병행(Design + Storybook 역연동)을 AI 가 권고해 채택했으나(`design_decisions` §13 기준 ②) **실행되지 않았다** — 이 프로젝트의 UI 결함이 #109~#111 이 보여 주듯 **격리에서 보이지 않는 종류**(실 데이터 결선·배치 기하·맵 피처 유실·401·소켓 수명)라 검증 무게가 실앱 E2E 로 옮겨 갔기 때문이다.
**④ 결합점 0 이라 깨끗하게 빠졌다.** `src/` 의 storybook import 0건 · preview 는 앱 자산을 **단방향** 참조 · `@vitest/browser-playwright` 는 storybook 전용(E2E 는 `@playwright/test`) → **앱 무영향**. 부수 발견 = `@storybook/addon-themes` 가 **`dependencies`(프로덕션 목록)에 오배치**.
**⑤ ignore 를 걷어내자 잔재가 드러났다(실행이 잡은 것).** eslint 가 갑자기 **에러 13건** — 코드가 아니라 디스크의 **`client/storybook-static/`(9.8 MB, 07-14 빌드 산출물)**, `.gitignore` + eslint ignore **두 겹이 덮고 있었다**. #114 가 `target/debug/` 구 바이너리를 지운 것과 같은 클래스. **교훈: ignore 는 "없음"을 뜻하지 않는다** — 은퇴 목록에는 그동안 ignore 가 가리던 산출물도 넣는다.
**⑥ 죽은 코드가 딸려 나왔다.** `theme.ts` 기본 내보내기 `probeTheme` 의 **유일한 소비처가 `.storybook/preview.ts`** 였다(앱은 `createAppTheme`). 주석 *"Storybook 등 하위호환용"* 은 사실 **"Storybook 전용"** 이었다 → 제거.
**⑦ 설계 근거 하나가 소멸했다.** #114 가 미니맵 상태를 `uiSlice` 에 안 둔 근거로 *"Storybook preview 에 Provider 가 없다"* 를 인용했었다. 전제는 사라졌고 **결정은 다른 근거(leaf 캔버스·소비처 1곳)로 유지**하되 주석에 소멸을 명시. **안 쓰는 도구가 아키텍처 논거로 인용되던 상태**가 끝났다.
**⑧ 문서는 두 갈래(#114 교훈).** 정정 = `tech_stack` 행 교체(디자인 협업 Storybook → **UI 검증 표면 Playwright**) · MS-007 개요 방식 전환 박스 · `verification_evidence` **EV-004 = Superseded**(삭제 아님) + **EV-007 신설**(실앱 E2E 48). 보존 = TASK-057 Done 셀 · task_registry #076 셀 · `design_decisions` §13 · `deliverable_plan` · 세션 로그 · archive.
**⚠ 보고 숫자 변경**: **`vitest 131` → `118`**. 131 = unit 118 + storybook 13 이었으므로 **회귀가 아니다**.
**⚠ 잃은 것(기록)**: 접근성 자동 점검 표면(`addon-a11y`, 강제되지 않던 상태)이 **0** 이 됐다. 현재는 E2E 역할 기반 셀렉터 + 리뷰가 실질적으로 지킨다. **재도입 트리거** = 디자인 시스템 외부 배포 · 접근성 자동 게이트 결정(ADR-032).
**검증**: tsc `-b --force` **0** · eslint **0 error**(warning 1 = 기존) · **vitest 118** · `npm run build` 통과 · **E2E 48/48**(실 `solution-serve-test` + vite). 의존성 **113 패키지 제거**. 커밋 `6f502da`.

### my_state.md 세션 Intent #116 원문

| #116 | 2026-07-27 | **Storybook 은퇴(ADR-032)** — 브리핑(이월 "지시만 하면 착수" 0건, 권장 = B11) → Master **"스토리북 이제 안 쓰게 된 것 같은데 확인해 보자"** → 실사 보고(5파일/13스토리·단언 0·커버리지 56 중 5·`vitest 131`=118+13·CI Chromium) → Master **"불필요한 스토리북은 은퇴시키자"**(배경: Claude Design 출시 전 결정 → 출시 후 병행 권고 채택 → 실사용 미발생) → ADR-032 + 절단 + 문서 두 갈래 정정 | 클라 설정·CI·캐노니컬 3문서 | **Done** — tsc 0 · eslint 0 error · **vitest 118** · build · **E2E 48/48** · 113 패키지 제거. 커밋 `6f502da` |

### my_state.md 최근 결정/작업 메모 #116 원문

- **#116 (2026-07-27)**: **Storybook 은퇴 세션(ADR-032).** **Master 가 먼저 꺼낸 항목**이고 이월 표에는 없던 것이다 — AI 는 `vitest 131` 을 세 세션째 보고하면서 **그 숫자가 무엇의 합인지 한 번도 묻지 않았다**(실은 unit 118 + storybook 13). **교훈 5건**: ① **이월 표에 없다 ≠ 볼 것이 없다** — 표는 등재된 부채만 담고, *안 쓰는 도구가 게이트에 남아 있는* 종류는 표에 오르지 않는다 ② **집계 숫자는 구성을 물어야 한다** — 합계만 보고하면 안 쓰는 절반이 그 안에 숨는다 ③ **ignore 는 "없음"을 뜻하지 않는다** — `storybook-static/` 9.8 MB 가 `.gitignore` + eslint ignore 두 겹 뒤에 살아 있다가, 걷어내자 eslint 에러 13건으로 드러났다(#114 `target/debug/` 와 같은 클래스). 은퇴 목록에는 **ignore 가 덮고 있던 산출물**도 넣는다 ④ **"등 하위호환용" 같은 주석은 실사 대상** — `probeTheme` 의 소비처는 정확히 하나(`preview.ts`)였고 "등"은 없었다 ⑤ **도구를 은퇴시키면 그 도구를 인용한 설계 근거를 찾아 정정한다** — #114 가 `uiSlice` 를 피한 근거 하나가 소멸했다(결정은 다른 근거로 유지, 주석에 명시). **결정 배경(Master)**: 최초 채택은 Claude Design 이 없던 시절이고, 출시 후 병행 권고는 AI 가 했으나 **실행되지 않았다** — 격리 렌더로는 이 프로젝트의 결함 유형이 안 보였기 때문. 검증 = tsc 0 · eslint 0 error · **vitest 118** · build · **E2E 48/48**.

---

## 이관분 (#120 마무리 하베스트, 2026-07-31)

> R1 규칙(완료 서사 최근 3세션 = #120·#119·#118 본문 유지)에 따라 #117 초과분을 원문 이관.

### project_state.md ✅완료(#117) 원문

**✅ 완료(#117) — 저심각 C1~C3 전량 청산 + B11 슬라이스 1(맵 표현 심화) 착수 준비.** Master "저심각 끝내고 B11" → 실사 → 범위 결정(AskUserQuestion) → 청산 → B11 준비.

**〔착수 전 실사 — C 줄은 균질하지 않았다〕** 세 줄을 열어 보니 **큰 작업 3건이 저심각 줄에 얹혀** 있었다(TASK-134 고급 traffic = MS-006급 기능 · TASK-104 실드라이버 후속 = 실하드웨어 선행 · 2차 시안 트리 = §13 JIT 상 소진 금지 목록). Master 승인으로 **B15 신설 · B2 병합 · B17 신설**. **표의 심각도 라벨은 실사 대상이다** — "쉬우니까"로 묶인 줄에 착수 전 크기를 재야 한다.

**〔C1 — #105 리뷰 묶음 5건〕** ⓐ governance 누적은 **이미 A10 이 해소한 상태**였다(확인만 하고 종결 — 해소 여부부터 실사) ⓑ determinism in-process 한계를 `determinism.rs` 독 코멘트로(CI 전용 diff = flake 아니라 블라인드스팟) ⓒ "미확증"이던 action_id 중복은 실재 → 발행마다 유일화 ⓓ 삭제 다이얼로그 잔상 = 단일 관통점에서 마지막 이름 유지 ⓔ RBAC E2E: Manager 파라미터화 + **캔버스 Modify 프로브** — DEV 훅으로 월드→화면 변환·기하 비교, **쓰기 모드 양성 대조를 먼저 세워 프로브 공허(빗나가도 통과)를 차단**.

**〔C2 — 3건 해소〕** TASK-049 노트 3건: 트립 로봇 in-flight 태스크 스윕(에너지 경로 패리티 — 핀·미션 영구 정체 차단) · interrupt `send_timeout` 1s · **고배율 rate 틱 배치**(가속은 "덜 자기"가 아니라 **한 번 깨서 여러 틱** — 1ms hot-loop 소멸). fleet e2e 헬퍼 추출. TASK-130 `Sim*`→`Stub*` 개명 완결(기록 보존, 거취만 TASK-052+ 잔존).

**〔C3 — #097 잔존, 실사가 선행〕** 오래된 백로그는 **실사부터** — #097 이후 2단 개편으로 지형이 양방향으로 변해 있었다(MasterFormDialog 는 9/11 이미 흡수 / CrudTable 이중캐스트는 9→**12곳으로 악화**). 처리 = CrudTable 제네릭화(캐스트 12→0, 내부 1곳) · EditStep 동명 분리 · SolutionsView 마지막 1건 교체 · chip 공용화(`components/chips.ts`) · `CrudResource` 유니온(#097 A1 재발 클래스 컴파일 차단; 임시 경로 20여 곳 paths 코드젠은 미착수 기록). **서버 CRUD 스캐폴드는 no-action 종결**(공용 기계는 이미 page.rs — 잔여는 엔티티 고유 SQL·타입, 순수형 ~4개뿐이라 매크로는 가치<비용). **no-action 종결도 근거를 적으면 청산이다.** D2(DTO 명명)는 서버 동반이라 **B16**.

**〔B11 준비〕** 슬라이스 = **맵 표현 심화**(Master 선택, 권장안). 시안: 기존 관제 시안 실사(4요소 전부 부재) → 갱신 브리프 `design_brief_060_map_depth.md` 작성 → **Master 제작 완료·재임포트 대조 클린**(NODES/LINKS 배열에서 폴리라인 생성 = **경로가 노드 체인을 경유**, 점유 사선 패턴, 충전기 3기 상태, `$preview` 2종). **Master 방침 2건은 구현에서 흡수**: 네비형 로봇 아이콘(원+방향 화살표) = 마커 스타일 코드 / **순환 경로** = 레이아웃 라우트 그래프 데이터(시안 재작업 불요). **예제 DXF**: 자동차 조립/부품 라인 60×40 m 을 **생성기로 자작**(`--example gen_example_dxf` → `deploy/examples/auto-assembly-60x40.dxf`) — 익명화·라이선스·단위 통제 + **파서 고정 테스트**(체크인 자산과 파서를 상호 고정 — dxf 크레이트 기본 R12 가 `$INSUNITS` 를 조용히 떨어뜨리는 것을 이 테스트가 즉시 적발, R2013 으로 해소). 조립 라인 A/B + U-리턴 Arc + 랙 + 충전 도크 3기 + 기둥 그리드, 외곽·크로스 통로는 **순환(밀크런) 라우트 그래프 자리로 비워 둠**.

**검증**: fmt · clippy `-D` 3구성 · **워크스페이스 1878/0**(+신규 2) · solution feature 146 · cad 21 · tsc 0 · eslint 0 error · vitest 119 · **E2E 50/50**(+2: Modify 양성 대조 · Manager). **커밋 10건**(`4ffb644`…`2ab302e`) + 마감 커밋.

### my_state.md 세션 Intent #117 원문

| #117 | 2026-07-28 | **저심각 C1~C3 청산 + B11 슬라이스 1 준비** — Master "저심각 끝내고 B11" → 실사(큰 작업 3건 발견) → Master 승인 "트리거 이동"(B15·B17 신설, B2 병합) → C1 5건·C2 3건·C3 처리(해소 12 + no-action 1 + D2→B16) → 검증 전 게이트 → Master "B11 슬라이스?" 답 = 맵 표현 심화 + 갱신 시안 브리프 요청 → 브리프 작성 → **Master 시안 제작·대조 클린** → Master "CAD 예제가 먼저" + 타겟 = 자동차 조립/부품 라인 → **예제 DXF 생성기 + 자산 + 파서 고정 테스트** | 서버(fleet·vda5050·stub·solution cad) + 클라(CrudTable 제네릭 등) + E2E + 시안 브리프 + DXF | **Done(준비 단계)** — 워크스페이스 1878/0 · feature 146 · vitest 119 · **E2E 50/50** · 커밋 11건 |

### my_state.md 최근 결정/작업 메모 #117 원문

- **#117 (2026-07-28)**: **저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비 세션(커밋 11건 푸시).** **교훈 6건**: ① **표의 심각도 라벨은 실사 대상** — "저심각" 줄에 MS-006급 기능·하드웨어 선행·JIT 금지 목록이 얹혀 있었다. "쉬우니까 끝내자"는 지시도 착수 전에 줄의 실제 크기를 재고 범위를 Master 와 확정한 뒤에야 이행 가능했다(B15·B16·B17 신설 + B2 병합) ② **오래된 백로그는 실사부터** — #097 기록과 현재 지형이 양방향으로 어긋나 있었다(MasterFormDialog 9/11 이미 흡수 vs CrudTable 캐스트 9→12 악화). 기록 시점 목록을 그대로 착수하면 이미 한 일을 다시 하거나 커진 일을 작게 본다 ③ **no-action 종결도 청산이다** — 서버 CRUD 스캐폴드는 "공용 기계는 이미 page.rs, 잔여는 엔티티 고유 분화"라는 근거를 적고 닫았다. 근거 없는 방치와 근거 있는 기각은 다르다 ④ **프로브 테스트는 양성 대조가 먼저** — 읽기전용에서 캔버스 Modify 가 죽어 있음을 드래그로 검증하려면, 같은 드래그가 쓰기 모드에서 실제로 기하를 바꾸는 테스트를 먼저 세워야 한다. 음성 단언만 있는 프로브는 빗나가도 통과한다(E2E DEV 훅 `__probeLayoutTest` 신설) ⑤ **가속은 "덜 자기"가 아니라 "몰아서 하기"** — 고배율 rate 의 1ms hot-loop 는 슬립을 줄여서가 아니라 깨어날 때마다 여러 틱을 돌려서 푼다(유효 가속 유지 + wake 1/10) ⑥ **리포 자산은 생성기로 만들고 테스트로 고정한다** — 예제 DXF 를 스크립트 자작(익명화·라이선스·단위 통제·재현)하고 파서 고정 테스트를 박자, dxf 크레이트 기본 버전(R12)이 `$INSUNITS` 를 조용히 떨어뜨리는 결함을 그 테스트가 즉시 적발했다. **B11 준비 확정 사항**: 슬라이스 = 맵 표현 심화 · 시안 갱신 완료(경로 = 노드 체인 경유, Master 방침) · 네비형 로봇 아이콘·순환 경로는 구현·레이아웃 데이터에서 흡수 · 예제 = 자동차 조립/부품 라인 60×40 m(순환 밀크런과 궁합). 검증 = 워크스페이스 1878/0 · feature 146 · vitest 119 · **E2E 50/50**.

---

## 이관분 (#121 마무리 하베스트, 2026-08-01)

> R1 규칙(최근 3세션 = #121·#120·#119) 초과분. project_state.md 본문에서 원문 이관.

### project_state.md ✅완료(#118) 원문

**✅ 완료(#118) — B11 슬라이스 1(맵 표현 심화, TASK-060) 구현.** #117 승인 순서 ②~⑤ 전량 실행 — ② 예제 DXF 실서버 발행(`demo-1층-레이아웃` v1 @4709d97c, ×1.0 프리필, #107 파이프라인 첫 실소비) ③ 밀크런 링 레이아웃(16노드·16링크·존 5·충전기 3) 승격 live+start — **실사가 계획 문구를 정정**(동측 x≈55 연결은 도면 U-리턴 아크와 교차, 도면이 비워 둔 순환 = 창고 양문 링. Master 사후 확인 대상) ④ `demo-world.ir.json` 단일 SSOT(e2e 시드 + fleet 런너 `WORLD_IR_PATH` 가 같은 파일 소비, 핀 테스트 2건) ⑤ WS 계약 확장(`RobotLive.route` 노드 id 체인 — 좌표는 싣지 않는다 · `zones` 재실/예약 · `chargers`) + 스텁 웨이포인트 주행(`route_points` — 계획만 꺾이고 궤적이 직선이면 원칙이 화면에서 거짓이 된다) + 런너 월드 로드·`DEMO_PATROL` + 클라 레이어 4종·네비형 마커·범례 7종. 잠복 결함 1건 수정(존 핸들 스타일이 `item(6)` 위치 인덱스로 **장비 레이어**를 칠하고 있었다 — 레이어 삽입 실사가 적발, ref 로 교정). **검증** = clippy `-D` 2구성 · fleet 80 · vitest **124** · **E2E 51/51** · **브라우저 실확인**(실서버+실WS+패트롤 — 경로가 노드 체인 경유로 꺾임 육안). 커밋 4건 푸시(`07d2948`~`e182843`). ⚠ 세션이 `마무리` 없이 종료되어 **마감은 #119 세션에서 소급 처리**(2026-07-29). 상세 = session_2026-07-28_002.md.

### my_state.md 최근 결정/작업 메모 #118 원문

- **#118 (2026-07-28)**: **B11 슬라이스 1(맵 표현 심화) 구현 세션(커밋 4건 푸시 · 마감은 #119 소급).** **교훈 4건**: ① **기하가 산문을 이긴다** — 계획 문구(동측 x≈55 연결)를 도면 실측(U-리턴 아크 r7 이 x=55 에서 y≈14.2/26.8 통과)이 뒤집었다. 자산 위에서 하는 작업은 문구가 아니라 기하를 실측하고 시작한다(창고 양문 밀크런 링으로 확정, Master 사후 확인 대상) ② **위치 인덱스는 레이어 삽입에 무너진다** — `getLayers().item(6)` 이 존 핸들 스타일을 **장비 레이어**에 칠하고 있었다(새 레이어를 끼워 넣는 실사가 적발 → ref 참조로 교정). 컬렉션 위치 참조는 잠복 결함 클래스 ③ **계획을 꺾었으면 주행도 꺾어야 한다** — 계획 경로만 노드 체인을 경유하고 궤적이 직선이면 "경로는 그래프에서 나온다" 원칙이 화면에서 거짓이 된다(스텁 웨이포인트 주행을 같은 슬라이스에 동반) ④ **한 파일 두 소비자 = SSOT** — `demo-world.ir.json` 을 e2e 시드와 fleet 런너가 같이 읽어 화면의 그래프와 플릿의 그래프가 어긋날 수 없다(+파서·자산 상호 핀 테스트 2건). 검증 = fleet 80 · vitest **124** · **E2E 51/51** · 브라우저 실확인(실서버+패트롤).

## 이관분 (#122 마무리 하베스트, 2026-08-01)

### project_state.md ✅완료(#119) 원문

**✅ 완료(#119) — B11 슬라이스 2(Live Rewind) 구현 + 실사 연동 다듬기 + #118 소급 마감.** Master 상주 실사형 세션 — 지시가 실시간으로 방향을 줬고, 그때마다 실측→수정→재실측으로 돌았다.
- **서버**: 프레임 적재(`kind="Frame"`, 팬아웃과 동일 wire — 재생이 라이브 프레임 경로 재사용) · `GET /rewind`(Bearer, **CORS 수공** — 5173→8081 fetch 는 WS 와 달리 CORS 대상, preflight 포함 테스트 고정) · 기동 시 키 clear · `REWIND_WINDOW_MIN` · `wall_time_ms` · **이벤트 보강**(wire 평탄화는 레지스트리가 안 닿는 순수 함수라 UUID 뿐이었다 → 틱 루프에서 미션 이름·담당 로봇·"작업→목적지" 주입, 완료 미션의 로봇은 **같은 틱 task 이벤트의 증언**으로 귀속 — 핀은 이미 걷혀 있다) · Redis **ConnectionManager**(끊긴 연결 캐시가 fleet 수명 전체의 되감기를 죽였다 — 실재시작 관통 증명).
- **클라**: RewindBar(트랙·틱+툴팁·배속·배지·라이브 복귀·role=slider) + 과거 오버레이(주황 프레임·필·앱바 접미사·패널 인디케이터·hidden-ahead) · **표시 원천 전환** · 마커 토글 · 타임라인 **"무엇 · 누가" + 작은 추가정보 2줄** · 로컬시간(sim→벽시계 앵커 근사).
- **구조 결함 2건**(Master 실사가 적발): 앱 셸 `min-height:100vh` → **100vh 고정+아울렛 스크롤**(뷰포트 맞춤 화면이 긴 피드에 기준을 잃고 수천 px 로 폭파 — 되감기 피드가 처음 드러낸 잠복 클래스) · OL `showFullExtent` 클램프가 padding 을 모른 채 fit 을 덮어씀 → `constrainOnlyCenter`+뷰 `padding`+정확 맞춤(**뷰 상태를 쓰는 코드가 실행돼도 최종 상태의 주인은 제약이다 — 설정 후 실측으로 판정**).
- **운영/인프라**: compose Redis `noeviction`(+`REDIS_MAXMEMORY`) — LRU 는 스트림 **키째** 조용히 축출한다. 실측 계산식(740B+300B/로봇): 100대·1시간≈1.6GB→2gb. KB **#26**(시각은 증거 — 분쟁 대응 3요구).
- 검증 = fleet 84 · vitest 133 · **E2E 52/52** · 브라우저 실확인 다수 · 실Redis 재시작 관통. 커밋 14건 푸시. 상세 = session_2026-07-29_001.md.

### my_state.md 세션 Intent #119 · #118 원문

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #119 | 2026-07-29 | **B11 슬라이스 2(Live Rewind) + 실사 연동 다듬기** — #118 소급 마감 → 데모 스택 기동(사후 확인) → Master "ⓐ B11 후속" = Live Rewind(결정 3건 권장안) → 서버 선행(Frame 적재·/rewind·CORS) → Master 시안 제작 → 스펙 추출·대조 클린 → 클라 구현 → **실사 피드백 연쇄 반영**(핏 가림→OL 제약 진범 · 레이아웃 폭파→셸 100vh · 로컬시간→wall_time_ms · UUID→이벤트 보강 · 2줄 문법 · 창 길이 env · Redis 사이징) → Redis 재생성이 만든 되감기 사망 → ConnectionManager | 서버(fleet wire/serve/core/runtime·eventstream 플러그인) + 클라(fleet/layout/AppShell) + deploy + E2E | **Done** — fleet 84 · vitest 133 · **E2E 52/52** · 실브라우저·실Redis 재시작 관통 · 커밋 14건 푸시 |
| #118 | 2026-07-28 | **B11 슬라이스 1(맵 표현 심화) 실행** — #117 승인 순서대로: ② 예제 DXF 실서버 임포트→발행(×1.0 프리필, #107 파이프라인 첫 실소비) → ③ 밀크런 링 레이아웃(실사가 계획 문구 정정 — 동측 x≈55 는 U-리턴 아크와 교차, 창고 양문 링으로 확정) → ④ `demo-world.ir.json` 단일 SSOT 시드 + 핀 테스트 → ⑤ WS 계약 확장(route 노드 체인·zones·chargers) + 스텁 웨이포인트 주행 + 런너 월드·`DEMO_PATROL` + 클라 레이어 4종·네비형 마커·범례 | 서버(fleet wire/core/runtime/stub) + 클라(fleet/layout/i18n) + E2E 시드 + 데모 자산 2종 | **Done** — fleet 80 · vitest **124** · **E2E 51/51** · 브라우저 실확인 · 커밋 4건 푸시. **마감은 #119 소급**(세션 전환 시 `마무리` 누락) |


## 이관분 (#123 마무리 하베스트, 2026-08-01)

> R1 규칙(최근 3세션 = #123·#122·#121) 초과분. project_state.md · my_state.md 본문에서 원문 이관.

### project_state.md ✅완료(#120) 원문

**✅ 완료(#120) — AppShell 210건 종결 + 개발환경 도커 필수 정책 확정 + 재현 체계 구축.** 논의 중심 세션(Master "오늘은 이것저것 논의만") — 논의가 두 건의 정책 확정으로 이어졌다.
- **AppShell 문제 210건 종결**: 가설(삭제된 시안 사본 린터 진단) 실측 확정 — **다른 세션 스크래치패드 2곳의 `AppShell.dc.html` 잔재 추가 발견·삭제**(#119 는 당시 세션 사본 1개만 지웠었다), tsc 0·eslint 0 error 로 소스 결백 확정. 루트 가짜 `node_modules`(vitest 캐시 잔재 — #119 중 리포 루트 vitest 오실행 흔적)도 정체 규명 후 삭제.
- **정책 ①(도커 필수)**: 서드파티 인프라의 개발 공급 경로 = **compose 단일**, 태그 **패치 단위 완전 고정**(redis `7.4.10-alpine` · influxdb `2.7.12` — 실검증본 기준), 승격은 게이트 후 단독 커밋. 범위 = 인프라 공급 경로만(코드 루프는 도커 무관 유지). **개발 도커 필수 ≠ 현장 배포 형상**(후자는 B8·B10 트리거 별도). `deploy/README.md` §Dev-infra policy 등재 + stale 정정(Redis "의도적 생략" 문장이 #119 실서비스화와 어긋나 있었다).
- **정책 ②(새 머신 재현)**: **구축 가이드가 없다는 실사 결론**(후보 3문서 전부 소관 다름) → `dev_environment_guide.md` 신설(설치 순서 + 함정 8종 — **gitignore 유일 사본이던 protoc 4551 함정 구출**) · `.vscode/extensions.json` 체크인(gitignore 정밀화) · **`rust-toolchain.toml` 1.96.0 고정**(CI 도 rustup shim 경유 적용) · client `engines >=24` · **`deploy/doctor.ps1`**(PS 5.1 호환, 이 머신 14/14 PASS). 풀 설치 스크립트는 기각(1회성 실행에 대화형 단계 — 썩는다) — **가이드(순서) + doctor(검증)** 조합 확정.
- 검증 = doctor 14/14 · tsc 0 · eslint 0 error · compose 4/4 healthy(고정 태그 재기동) · cargo 1.96.0 핀 관통. 커밋 3건 푸시. 상세 = session_2026-07-31_001.md.

### my_state.md 세션 Intent #120 원문

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #120 | 2026-07-31 | **논의·정비 세션** — 브리핑 → AppShell 210건 확인(Master: "지금은 문제 없음, 혹시 모르니 확인") = 잔재 시안 사본 2곳 추가 발견·삭제 + tsc/eslint 결백 실측 → 루트 가짜 `node_modules` 정체 규명(vitest 루트 오실행 캐시)·삭제 → 도커 논의("편해서 쓰는 게 맞지? 현장은?") → Master "개발은 도커 필수로 지정" + AI 동의·범위 경계 2건 → **"클로드 말대로 하자"** = 태그 고정 + 정책 명문화 → 구축 가이드 싱크 실사 = **가이드 부재 판정** → Master "새 환경에서 재현 가능하게 만들자, 스크립트도?" → 가이드+extensions.json+툴체인 핀+doctor 신설(풀 스크립트는 근거 기각) | deploy(compose·README·doctor) + 루트(rust-toolchain·.gitignore·.vscode) + client(engines) + .cowork(가이드·인벤토리) | **Done** — doctor 14/14 · compose 4/4 healthy · cargo 핀 관통 · 커밋 3건 푸시 |

### my_state.md 최근 결정/작업 메모 #120 · #119 원문

- **#120 (2026-07-31)**: **논의·정비 세션(커밋 3건 푸시).** **교훈 5건**: ① **"삭제했다"는 그 세션의 사본만 뜻할 수 있다** — #119 가 지운 시안 사본은 1개였고 같은 파일이 다른 세션 스크래치패드 2곳에 더 있었다. 잔재 청소는 파일명이 아니라 **패턴으로 전 범위를 훑는다**(find 로 `*AppShell*` 전수) ② **집계 경로도 실측 대상** — 루트 `node_modules` 의 정체는 폴더명이 아니라 안의 파일(캐시 results.json 의 `:client/` 접두사·생성 시각)이 말해 줬다. vitest 는 실행 위치 기준으로 캐시를 만든다 — **반드시 `client/` 에서 실행** ③ **"필수 지정"은 현실의 승격일 때 가장 싸다** — 도커 필수 정책은 새 제약이 아니라 이미 검증되는 유일 경로의 명문화였고, 그래서 실행 항목이 태그 고정 3줄로 끝났다. 단 **범위 경계를 같이 긋는다**(인프라 공급 경로만 / 배포 형상 별개) ④ **부동 태그는 정책 문서보다 세다** — `redis:7-alpine` 은 문서가 뭐라 하든 머신마다 다른 마이너를 준다. 고정은 **실검증본 버전으로**(임의 최신 아님) ⑤ **지식의 유일 사본이 gitignore 안에 있으면 이미 유실 중이다** — protoc 4551 함정이 머신별 settings.json 주석에만 살았다. 실사 산출물: 배치 정정(정책 자리 = tooling_environment_guide 아닌 deploy/README — **문서는 열어 보고 등재한다**), pwsh 미설치(release 절차 기록과 불일치, 릴리즈 시 재확인), 풀 설치 스크립트 기각 근거(1회성 + 대화형 = 썩는다 → 가이드+doctor 조합).
- **#119 (2026-07-29)**: **B11 슬라이스 2(Live Rewind) + 실사 연동 세션(커밋 14건 푸시).** **교훈 6건**: ① **크로스오리진 REST 는 CORS 를 계약처럼 테스트로 고정** — WS 옆에 fetch 표면을 새로 낼 때 브라우저에서만 조용히 죽는 클래스(`cross_origin_fetch_is_allowed`) ② **뷰 상태를 쓰는 코드가 실행돼도 최종 상태의 주인은 제약이다** — OL `showFullExtent` 클램프가 fit 을 덮어써 종전의 "꽉 참" 핏도 사실 클램프 소행이었다. 설정 후엔 실측(getPixelFromCoordinate)으로 판정 ③ **min-height 셸은 뷰포트 맞춤 화면의 기준을 뺏는다** — 내용이 자라면 셸째 자라고, 그 폭파는 긴 피드가 처음 만들 때까지 잠복한다(100vh+아울렛 스크롤) ④ **연결을 캐시하는 어댑터는 재접속까지가 계약** — Redis 컨테이너 재생성이 fleet 수명 전체의 되감기를 죽였다(ConnectionManager, 실재시작 관통 증명). **실드라이버(B2)의 MQTT 어댑터에 그대로 적용될 항목** ⑤ **단일 스트림 워크로드에 allkeys-lru 는 "버퍼 통째 증발"이다** — noeviction 으로 요란하게 실패시키는 쪽이 옳다 ⑥ **UUID 는 화면 정보가 아니다** — 평탄화가 순수 함수라 못 채우면, 레지스트리가 닿는 자리(틱 루프)에서 보강한다(완료 미션의 로봇 = 같은 틱 task 이벤트의 증언). KB #26(시각은 표시가 아니라 증거 — 분쟁 대응 3요구).

---

## #124 마무리 하베스트 이관분 (R1 — 최근 3세션 = #124·#122·#123 유지)

> `project_state.md` §완료 서사 · `my_state.md` §오늘의 세션 Intent / §최근 결정·작업 메모 에서 이관. 원문 보존.

### project_state.md 완료 서사 #121 원문

**✅ 완료(#121) — Master "고쳐야 할 것" 목록 접수·처리 (관제 화면 실사형 세션).** Master 상주, 항목별 즉시 수정 + 실환경 기동 확인.
- **로봇 마커** — "시안은 마우스 포인터(화살촉)인데 실제는 삼각형이라 앞을 모르겠다". 첫 수정에서 원판까지 없앴다가, **시안(`AppShell.dc.html`) 임포트로 판정이 뒤집혔다**: 시안은 원판 + 화살촉이고 **결함은 화살촉 형태 하나**였다(구현이 시안 `navArrow` 를 `RegularShape points:3` 정삼각형으로 근사 — 정삼각형은 회전해도 앞을 말하지 않는다). 시안 원문 치수로 재구현(원판 21/26 · 흰 테두리 2 · 그림자 · 후광 3 · 화살촉 12/15). 그림자·후광은 CSS box-shadow 문법이라 `CircleStyle` 로 못 그려 원판째 SVG `Icon`, 화살촉은 별도 아이콘(회전은 OL 이 맡아야 각도마다 이미지가 안 생긴다). 범례도 동형 교체.
- **미니맵** — "조망이 아니라 어정쩡한 돋보기". OL `OverviewMap` 이 조망 뷰를 본 지도의 약 2.6배로 계속 다시 맞추는 것이 원인(설계 의도가 "조금 넓은 이웃"이다). 사설 메서드를 덮지 않고 **허용 해상도를 값 하나로 제약**해 고정(#119 교훈 재사용) + 빈 곳 클릭 이동(OL 기본은 상자 드래그뿐) + `MINIMAP_INSET`. **테두리 지적은 3왕복 끝에 원인이 나왔다** — `ol.css` 가 `.ol-overviewmap-map` 에 주는 1 px 테두리를 우리가 덮지 않고 있었고, 그 요소가 **사각형**이라 라운드 컨테이너의 `overflow:hidden` 에 네 모서리만 잘려 "코너에만 테두리가 없는" 모양이 됐다. **교훈: 서드파티 컨트롤을 CSS 로 덮을 때 같은 선택자의 나머지 선언은 살아 있다.**
- **운영 현황 stats 시안 대조** — 오더 탭이 1칸(시안 2칸)·미션 탭 클릭 필터 부재·로봇 탭 색 2건 불일치를 확인. **오더 축은 서버에 없다**(`Order` 타입은 있으나 런타임에서 아무도 만들지 않고 `FleetUpdate` 에 `orders` 부재) → Master 판단으로 **시뮬레이터 작업 뒤**로. 다만 **화면은 선행**(Master 지시) — 배정됨/미배정 2칸 + 이월 A8 관용구(`*` + 범례)로 계약 부재를 화면이 말하게 했다.
- **헤더 중복 제거** — 로봇 수·sim_time·WS 주소는 하단 상태표시줄이 이미 말한다. 빈 자리 = **B19**(KPI or 긴급 알람 전광판).
- **이월 등재 2건**: **B18** 관제 설정(기어) 다이얼로그(자리만 예약 — 항목 1개짜리 빈 다이얼로그를 만들지 않는다) · **B19** 헤더 자리 활용.
- **주석 정책**(Master 지시) — 핵심만, 장황한 서사형 금지, 다른 작업 중 발견해도 그 자리에서 정리. 이번 세션 주석 전량 축약.
- 검증 = tsc 0 · eslint 0 error · vitest **133** · **E2E 52/52** · 브라우저 실확인 다수. **E2E 가 화면 변경이 옮긴 계약 2건을 잡았다**(헤더에서 읽던 로봇 수 → 상태바 / 오더 stat 칸 수 1→2). 커밋 2건(`e5d4a49`·`b8fccac`). 상세 = session_2026-08-01_001.md.

### my_state.md 오늘의 세션 Intent #121 원문

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| #121 | 2026-08-01 | **Master "고쳐야 할 것" 목록 접수·처리(관제 실사형)** — 브리핑 → ① 마커 방향 식별 불가 → 화살촉 단독으로 과교정 → **시안 임포트로 원판+`navArrow` 원문 복원** → ② 미니맵 "어정쩡한 돋보기" → 해상도 단일 제약 + 클릭 이동 → 테두리 지적 **3왕복** 끝에 `ol.css` 기본 border 적발 → ③ stats 시안 대조 → **오더 축 서버 부재** 확인, Master "시뮬레이터 뒤로" + "화면은 만들어 놓자" → 2칸 + A8 별표 → ④ 헤더 중복 제거 → ⑤ 주석 정책 지시 → 세션 주석 축약 + 메모리 등재 → Master "세세한 건 전체 기능 후에" 로 마감 | 클라(fleet 4파일·layout·locales 3) + e2e + .cowork(이월 B18·B19) | **Done** — tsc 0 · eslint 0 error · vitest **133** · **E2E 52/52**(마감 전 일괄이 화면 변경분 2건 적발) · 커밋 2건 |

### my_state.md 최근 결정/작업 메모 #121 원문

- **#121 (2026-08-01)**: **Master "고쳐야 할 것" 목록 접수·처리 세션(커밋 2건).** **교훈 5건**: ① **시안이 답을 갖고 있으면 논쟁하지 말고 원문을 연다** — 마커를 "화살촉 단독"으로 과교정했다가 `AppShell.dc.html` 임포트로 되돌렸다. 시안은 처음부터 원판+화살촉이었고 결함은 **화살촉 형태 하나**(시안 `navArrow` 를 `RegularShape points:3` 로 근사)였다. Master 의 최초 지적이 글자 그대로 정확했는데 내가 넓게 읽었다 ② **서드파티 컨트롤을 CSS 로 덮을 때 같은 선택자의 나머지 선언은 살아 있다** — 미니맵 "검은 테두리" 지적을 세 번 왕복한 끝에 정체가 `ol.css` 의 `.ol-overviewmap-map { border: 1px }` 였다. 우리는 그 선택자의 width/height 만 덮고 있었고, 사각 요소라 라운드 컨테이너의 `overflow:hidden` 에 **네 모서리만 잘려** "코너에만 테두리가 없는" 모양이 됐다. 두 번째·세 번째 지적을 내가 각각 다른 대상으로 오독한 것이 왕복의 원인 — **지적이 반복되면 대상부터 다시 확정한다** ③ **화면에서 무언가를 걷어내면 그 값을 읽던 spec 이 함께 옮겨야 한다** — 헤더의 로봇 수를 제거하자 `fleet-monitor.spec.ts` 가 정확히 그 자리에서 실패했다(상태바로 이전). 마감 전 일괄 E2E 가 이것과 오더 stat 칸 수 2건을 잡았다 ④ **UI 결함처럼 보이는 것이 축 부재일 수 있다** — "오더 아래 상태 표기가 하나뿐"은 클라 문제가 아니라 **Fleet 이 `Order` 를 런타임에서 만들지 않고 `FleetUpdate` 에 `orders` 가 없는** 것이었다. 화면만 선행하되 `*`(이월 A8 관용구)로 계약 부재를 화면이 말하게 했다 ⑤ **뷰 상태의 주인은 제약이다**(#119 재사용) — OL `OverviewMap` 의 줌 추종을 사설 메서드 override 대신 **허용 해상도 단일 제약**으로 눌렀다. **Master 지시 등재**: 주석은 핵심만(장황한 서사형 금지, 다른 작업 중 발견해도 정리) — 메모리 `comment-brevity-discipline`. 검증 = tsc 0 · eslint 0 error · vitest 133 · **E2E 52/52**.

## #125 마무리 하베스트 이관분 (R1 — 최근 3세션 = #125·#124·#123 유지)

> #125 마감 시 `project_state.md` 본문에서 이관. #122 이하 완료 서사 원문.

### project_state.md 한 줄 상태 — #122 이하 원문

〔직전 #122〕 **관제 헤더가 비어 있던 자리를 채웠다(B19 + B11 KPI).** Master 가 ⓒ(B11 잔여)를 골랐고, 셋을 코드로 재 보니 **자립적인 것은 KPI 스트립 하나**였다 — 복수 라이브는 IA-Q6 가 아니라 **계약**에 막혀 있었다(클라→fleet 은 `/ws`·`/rewind` **읽기 둘뿐**, `InitFleet` unimplemented, 주석이 소관을 MS-003/008 로 적어 뒀다). 이 세션의 반복되는 발견은 **"타입은 있는데 만드는 사람이 없다"** 였다: 알람 축이 #121 오더 축과 정확히 같은 상태여서(실발행은 `TaskFailed` 하나) 전광판이 말할 수 있는 것은 "현재 활성"이 아니라 **"최근"**까지였고, 그래서 문구 축을 그것에 맞추고 이월 **B20** 을 세웠다. 반대 방향의 발견도 있었다 — `health` 는 미소비 신호처럼 보였지만 **mode+battery 파생**이라 KPI 로 놓으면 상태·배터리의 재포장이었고(내가 쓴 브리프의 중복 금지에 내가 걸렸다), 진짜 미소비 신호는 **`velocity`** 하나였다(스톨 감지 — #118 SIM-02 관측을 화면이 처음 센다). 시안은 KPI 4종을 골랐고 내가 선행해 둔 6종과 계산식까지 일치했다. 메뉴는 시안이 15개를 채웠지만 **실행 경로가 있는 것은 일부**여서 Master 결정으로 되는 것만 담았다. 교훈 2건: **E2E 가 또 화면 변경이 옮긴 계약을 잡았다**(알람이 피드·스트립 양쪽에 뜨며 strict 위반 · `button.first()` 가 새 접기 버튼을 집음 → 전용 훅) · **위치로 고르는 선택자는 버튼 하나만 늘어도 조용히 다른 것을 잰다**. 검증 = vitest **163** · **E2E 56/56** · 실환경 브라우저(가동률 50 % · 최저 배터리 94 % SIM-02 · 패널 338→42 px). 〔직전 #121〕 Master 실사형 세션 — 관제 화면이 시안과 다시 맞았다.** 지적 네 건이 전부 "시안이 이미 답을 갖고 있는" 자리였고, 그래서 이 세션의 방법은 논쟁이 아니라 **원문 확인**이었다. 마커는 내가 한 번 과교정했다가(원판 폐지) 시안 임포트로 되돌렸다 — 시안은 처음부터 원판+화살촉이었고 **결함은 화살촉 형태 하나**(시안 `navArrow` 를 정삼각형으로 근사)였다. 미니맵은 OL 이 조망 뷰를 본 지도 줌에 계속 맞추는 기본 동작이 원인이었고, 사설 메서드 대신 **제약**으로 고정했다. 테두리는 **세 번 왕복한 끝에** `ol.css` 가 `.ol-overviewmap-map` 에 주는 1 px 이 정체였다 — 우리가 그 선택자의 width/height 만 덮고 border 를 남겨 뒀고, 사각 요소라 라운드 컨테이너에 **네 모서리만 잘려** 나갔다. 운영현황 stats 대조는 오더 축이 **서버에 아예 없다**는 사실을 드러냈다(`Order` 타입은 있으나 런타임 미사용, `FleetUpdate` 에 `orders` 부재) — Master 판단으로 축은 시뮬레이터 뒤로 미루고 **화면만 선행**해 `*` 로 계약 부재를 말하게 했다. 교훈 2건: **서드파티 컨트롤을 CSS 로 덮을 때 같은 선택자의 나머지 선언은 살아 있다** · **화면에서 무언가를 걷어내면 그 값을 읽던 spec 이 함께 옮겨야 한다**(E2E 가 끝에서 2건을 잡았다). **다음(#122) = 큰 기능 구현 복귀**(Master: 세세한 화면 손질은 전체 기능 구현 후로). 〔직전 #120〕 논의·정비 세션 — AppShell 210건 종결 + 개발환경이 정책과 문서를 가졌다. 210건의 정체는 코드가 아니라 **삭제된 시안 사본에 대한 린터 진단**이었고(스크래치패드 잔재 2곳 추가 삭제로 재발 경로 차단), 도커 논의가 두 정책으로 확정됐다: ① **서드파티 인프라는 compose 유일 경로 + 태그 패치 고정**(redis 7.4.10 · influxdb 2.7.12 — 실검증본 기준, `deploy/README.md` §Dev-infra policy) ② **새 머신 재현 체계** — 구축 가이드가 아예 없다는 실사 결론에서 출발해 `dev_environment_guide.md`(설치 순서 + 함정 8종, gitignore 에만 살던 protoc 4551 함정 구출) · `rust-toolchain.toml` 1.96.0 · `.vscode/extensions.json` · `deploy/doctor.ps1`(PS 5.1 호환, 14/14 PASS)를 세웠다. 풀 설치 스크립트는 근거를 적고 기각(1회성 실행 + 대화형 단계 = 썩는다). **다음(#121) = Master "고쳐야 할 것" 목록 접수(이월).** 〔직전 #119〕 B11 슬라이스 2(Live Rewind) — 관제가 "방금 그 장면"으로 되돌아갈 수 있게 됐다. 서버(프레임 적재·/rewind+CORS·창 길이 env·벽시계·이벤트 보강·Redis 자가 복구)와 클라(타임라인 바·과거 모드 3중 신호·표시 원천 전환·마커 토글·2줄 타임라인·로컬시간)가 종단으로 서고, Master 실사가 잠복 구조 결함 2건을 드러내 함께 해소됐다: ① **앱 셸이 min-height 라 내용 따라 자라던 것**(되감기 피드가 맵을 수천 px 로 밀어냄 → 100vh+아울렛 스크롤) ② **OL extent 제약이 fit 을 조용히 덮어쓰던 것**(종전의 "꽉 참" 핏도 사실 클램프 소행 → constrainOnlyCenter+padding). 운영 관점 교훈 2건이 KB 로: **시각은 표시가 아니라 증거다**(KB #26 — 현장 분쟁은 "몇시 몇분에 누가"로 온다, wall_time_ms 는 첫 조각) · **연결을 캐시하는 어댑터는 재접속까지가 계약**(Redis 재생성이 fleet 수명 전체의 되감기를 죽였다 → ConnectionManager, 실재시작 관통 증명). 검증 = fleet 84 · vitest 133 · **E2E 52/52** · 브라우저 실확인 다수. 〔직전 #118〕 B11 슬라이스 1 — 예제 DXF 발행→밀크런 링 live→demo-world.ir.json 단일 SSOT→WS route/존/충전기+스텁 웨이포인트 주행→클라 4표현+네비 마커. 교행 통과·SIM-02 스톨 관측은 **B15 트리거 도래 신호**로 기록. 〔직전 #117〕 저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비(시안·예제 DXF·트리거 이동 B15~B17).


### project_state.md 활성 Task 셀 — #122 이하 원문

〔직전 #122〕 **B11 잔여(ⓒ) → 관제 헤더 KPI/알람 스트립.** Master 선택(시뮬레이터 축은 "전체 구현 내용·향후 방향 재논의" 별도 세션으로). ⓐ ⓒ 세 항목 실측으로 **복수 라이브의 진짜 블로커 = Solution↔Fleet 라이프사이클**(클라→fleet 은 `/ws`·`/rewind` 읽기 둘뿐, `InitFleet` unimplemented, MS-003/008) 확인 → KPI 스트립만 자립적 ⓑ 알람 축도 **#121 오더 축과 같은 상태**(`AlarmRaised`/`Cleared`/`EmergencyTriggered` 발행자 부재, 실발행은 `TaskFailed` 하나) → 이월 **B20** ⓒ `health` 는 mode+battery 파생이라 KPI 후보 자체 기각, 진짜 미소비 신호는 `velocity`(스톨 감지) ⓓ 시안 임포트·대조 → Master 지시 3건 반영 확인 + **메뉴 15항목 중 실행 경로 있는 것만** 채택(Master 결정) ⓔ 운영현황 **접기**·"실시간" 제거·휴지통→⋯ 메뉴. 검증 = vitest **163** · **E2E 56/56** · 실환경 브라우저. 상세 = session_2026-08-01_002.md. 〔직전 #121〕 Master "고쳐야 할 것" 목록 접수·처리(관제 화면 실사형). ⓐ 로봇 마커 = **시안 원문(원판 + `navArrow` 화살촉)** 으로 재구현 — 결함은 배치가 아니라 화살촉 형태 하나(정삼각형 근사)였고 시안 임포트가 판정을 뒤집었다 ⓑ 미니맵 = **현장 전체 고정**(허용 해상도 단일 제약) + 빈 곳 클릭 이동 + **테두리 정체 = `ol.css` 의 `.ol-overviewmap-map` 1px** ⓒ 운영현황 stats 시안 대조(오더 1→2칸 · 미션 클릭필터 부재 · 로봇 색 2건 불일치) ⓓ **오더 축은 서버에 없다** → 시뮬레이터 뒤로(Master), 화면만 선행 + `*` 표기 ⓔ 헤더 중복 제거 ⓕ 이월 **B18·B19** 등재 ⓖ 주석 정책(핵심만). 검증 = vitest 133 · **E2E 52/52** · 커밋 2건. 상세 = session_2026-08-01_001.md. 〔직전 #120〕 AppShell 210건 종결 + 개발환경 도커 필수 정책 + 재현 체계(dev_environment_guide·doctor 14/14). 〔직전 #119〕 B11 슬라이스 2(Live Rewind) 구현 + 구조 결함 2건 해소(앱 셸 100vh · OL 제약이 fit 을 덮어씀). 〔직전 #118〕 B11 슬라이스 1(맵 표현 심화).

### my_state.md 오늘의 세션 Intent #122 원문

| #122 | 2026-08-01 | **B11 잔여(ⓒ) 착수 → 관제 헤더 KPI/알람 스트립** — 브리핑 → Master "a·b·c 중 뭐가 먼저 끝나나" → 코드 실측 답변 → **"시뮬레이터는 재논의 한번 하고, C부터"** → ⓒ 세 항목 실측(**복수 라이브 = 계약 블로커**, 화면 작업 아님) → KPI 스트립 선정 + B19 = KPI/알람 겸용 → 알람 축 실사(**발행자 부재 → B20**) → `health` 는 mode+battery 파생 판명, 후보 자체 기각 → 1단계 순수 함수 선행 → 시안 도착·임포트·대조(Master 지시 3건 반영 확인) → **메뉴 15항목 계약 대조 → 되는 것만**(Master 결정) → 구현·게이트·E2E·실환경 → Master "접기 버튼 괜히 넣었나" 문답 후 유지 | 클라(fleet 신규 3 + 수정 3 · ui/store · locales 3) + e2e + .cowork(브리프·B20) | **Done** — tsc 0 · eslint 0 error · vitest **163** · **E2E 56/56**(회귀 2건 적발·수정) · 실환경 확인 |

### my_state.md 최근 결정/작업 메모 #122 원문

- **#122 (2026-08-01)**: **KPI/알람 스트립 + 시뮬레이터 축 재논의(커밋 3건 푸시).** **교훈 4건**: ① **"타입은 있는데 만드는 사람이 없다"가 이 프로젝트의 반복 패턴이다** — #121 오더 축에 이어 알람(`AlarmRaised`/`Cleared`/`EmergencyTriggered`, 실발행은 `TaskFailed` 하나 → B20) · `SimulationFidelity`/`DeterminismLevel`(소비처 0) · `HostInterfacePort`(trait 미생성). **새 화면을 붙이기 전에 그 축의 발행자를 먼저 센다** ② **미소비처럼 보이는 신호가 파생일 수 있다** — `velocity`·`health` 둘 다 소비처가 없었지만 `health` 는 `grade_for` 가 mode+battery 로 계산한 것이라 KPI 로 놓으면 재포장이었다(내가 쓴 브리프의 중복 금지에 내가 걸렸다). **진짜 미소비는 `velocity` 하나** ③ **위치로 고르는 선택자는 표면이 하나만 늘어도 다른 것을 잰다**(KB 함정 #27) — 접기 버튼 추가로 `button.first()` 가 어긋났고, 같은 세션에서 알람 문구가 피드·스트립 양쪽에 뜨며 전역 선택자도 깨졌다 ④ **재현 가능한 실행 ≠ 재현 가능한 생성기**(KB #45, Master 정정) — 결정론을 이유로 host-sim 을 끌어안으려 했으나, 시간이 내 시스템 경계에서 정의되면 재현의 근거는 **기록된 로그**다. 이 정정이 오히려 **분리 유지**의 강한 근거가 됐다(외부다움이 곧 기능). **Master 원칙 등재**: 애매한 것은 옵션화하되 **현장 변이만**, 내부 미결은 결정한다(KB #46).


## #126 마무리 하베스트 이관분 (R1 — 최근 3세션 = #126·#125·#124 유지)

> #126 마감 시 `project_state.md`·`my_state.md` 본문에서 이관. #123 이하 완료 서사 원문.

### project_state.md 활성 Task 셀 — #123 원문

〔직전 #123〕 **TASK-066 슬라이스 ① 완료 — 오더가 흐른다(서버 관통, ADR-033).** `ports/probe-host-interface`(폴링 포트 — 오더가 우리 세계에 들어오는 순간은 **틱이 정한다**) · `order_manager`(모드 A = 2구간 이송, `Order → Vec<Mission>`) · **미션-로봇 결속**(계획 밖 갭 — first-fit 이 하역을 다른 로봇에 줬다, 충전 사이클과 같은 선례) · **실패 태스크 → 미션 실패**(잠복 결함: 미션이 영영 `Running` 이라 오더가 종결 불가였다) · `FleetUpdate.orders` · **관제 `*` 제거** · `servers/order-sim`(**별도 프로세스**, 단위는 전역 주기가 아니라 **예약**) · `OrderSource::OrderSimulator` 개명. **Master 지시 3건** = 어휘(오더 시뮬레이션) · 시안 예약 목록 부재 · 시안 구성/셀렉터 → **브리프 v2 작성, 재제작 대기**. 검증 = fleet 87+14 · order-sim 12 · vitest **166** · E2E **57** · clippy 0 · **실환경 관통**(다른 프로세스가 발행한 오더가 Completed 로 돌아옴). 상세 = session_2026-08-01_003.md.

### project_state.md 한 줄 상태 — #123 원문

〔직전 #123〕 **오더가 흐른다.** 두 세션 연속으로 *"타입은 있는데 만드는 사람이 없다"* 를 봤고(#121 오더 · #122 알람), 이번엔 그 중 하나에 **만드는 사람을 붙였다.** 세 가지가 함께 결정됐다(ADR-033): 상위 시스템은 **폴링 포트**로 들어온다(어댑터는 비동기로 받아도 되지만 **오더가 우리 세계에 들어오는 순간은 틱이 정한다** — #122 Master 의 "시간의 권위" 정정이 그대로 계약이 됐다) · 오더 시뮬레이터는 **별도 프로세스**다(외부다움이 곧 기능) · 미션은 **첫 배정 로봇에 결속**된다. 마지막 것은 계획에 없던 실사 소득이다 — `GreedyScheduler` 가 first-fit 이라 2구간 이송의 **하역이 다른 로봇에게 갈 수 있었고**, 그건 페이로드를 두고 가는 것이다. 딸려서 **잠복 결함 하나도 풀렸다**: 실패 태스크는 재배정되지 않으므로 미션이 영영 `Running` 이었고, 그 위의 오더는 종결에 **도달할 수 없었다**. Master 가 시뮬레이터의 이름(**오더 시뮬레이션**)과 형태를 세 번 고쳤는데, 그 중 하나가 화면 모델을 바꿨다 — *"1번 포트→4번 포트 10분, 2번 포트→4번 포트 12분… 벌써 3개잖아?"* → 시뮬레이터의 단위는 전역 주기가 아니라 **예약**이고, 주기는 오더가 아니라 **출발 설비의 성질**이다. 실행이 두 번 가르쳤다: **경계 있는 스트림을 앞에서 자르면 "없다"가 아니라 "아직 아니다"를 본다**(`/rewind?limit=400` 이 오더 발행 전 구간만 읽어 인테이크 실패로 오독할 뻔했다) · **데모 주기가 처리량을 넘으면 큐가 발산한다**(2대에 미션 12건 — 시안의 "시간당 예상 건수" 줄이 왜 필요한지를 실물이 보여 줬다). 검증 = fleet **87+14** · order-sim 12 · vitest **166** · E2E **57** · clippy 0 · **실환경 관통**.

### my_state.md 오늘의 세션 Intent #123 원문

| #123 | 2026-08-01 | **TASK-066 슬라이스 ① 착수 — 오더가 흐른다(서버 관통)** — 브리핑 → 코드 실사(`HostInterfacePort` **trait 미생성** · `Order::new` 호출자 테스트뿐 · 발행자만 없는 이벤트 3종) → **계획 밖 갭 발견**(first-fit 이 하역을 다른 로봇에) → Master 2택(어휘 = **오더 시뮬레이션** · 이송 = **2구간 + 로봇 핀**) → 포트·Order Manager·코어 결속·wire·gRPC `OrderService`·`servers/order-sim` → **양성 대조**(핀 끄면 실패 확인) → 게이트·E2E·실환경 관통 → **ADR-033** → 〔세션 후반〕 **시안 라운드 4회**: 예약 목록 부재 → 배치(대조 상단/좌우 2표) → **실패 주입 소속 근본 정정**(Master: *"왜 주문 시뮬레이터에 있을까"*) → 전역 하나 + 문구 정리 + 배속 → **확정** | 서버(ports 신규 1 · fleet 8파일 · order-sim 신규 · proto 소비) + 클라(fleet 4 + 테스트) + deploy + .cowork(ADR-033 · 브리프 · KB 4건) | **Done** — clippy 0 · fleet 87+14 · order-sim 12 · vitest **166** · **E2E 57** · 실환경 관통 · 커밋 9건 |

---

## #127 마무리 하베스트 이관분 (R1 — 최근 3세션 = #127·#126·#125 유지)

### project_state.md 완료 서사 — #124 · #123 · #122 원문

**✅ 완료(#124) — TASK-066 슬라이스 ②-a: IA 4섹션 셸 + order-sim 읽기 표면 + 오더 시뮬레이션 뷰 골격.**
- **실사 발견 — 뷰에 데이터 원천이 없었다.** `servers/order-sim` 은 헤드리스 CLI 였다(예약은 프로세스 메모리, 발행 기록은 `println!`, 조회 표면 0). 시안이 그린 세 표면 중 밖에서 읽을 수 있는 것이 **하나도 없었다.** #122·#123 이 두 번 본 *"타입은 있는데 만드는 사람이 없다"* 의 **거울상** — 만드는 사람은 있는데 **읽을 길이 없다.** 규칙에 한 줄 붙는다: 새 화면을 붙이기 전에 그 축의 **발행자**와 **소비 경로**를 함께 센다.
- **`GET /state` 신설(order-sim 직접 HTTP, Master 승인).** 관제가 fleet `/ws`·`/rewind` 를 직접 읽는 것과 같은 관용구 — Solution 프록시는 **외부 시스템을 우리가 대리하는 경로**라 실 MES 에 없다. 인증은 fleet 과 같은 규칙(ADR-029): `JWT_SECRET` 없으면 **기동 거부**. 로컬 바인딩은 대안이 아니다 — 콘솔이 읽게 하는 CORS 헤더가 운영자가 방문한 아무 페이지나 127.0.0.1 에 닿게 한다.
- **엔드포인트는 하나다** — 대조는 **같은 순간에 표집된** 숫자를 비교한다. 따로 받은 반쪽들은 자기들 간의 시차를 불일치로 보고한다.
- **경계 있는 창에 무엇을 묶으면 안 되는가 — 두 번 배웠다.** ⓐ 대조 **카운터**를 링에서 세면 오래된 행이 밀린 뒤 **줄어드는 역사**를 사실로 보고한다(선반영, 테스트로 고정) ⓑ **자체 리뷰가 반쪽을 잡았다** — 카운터는 분리했으면서 **재조정 대상 집합은 여전히 링에 묶여** 있었다. 밀려난 오더가 나중에 완료되면 **영영 못 센다**(실측이 이미 `published 221 / recent 200`). → `pending` 집합을 링과 독립으로 분리. **실환경 증명**: rate 60 으로 링(200)을 넘긴 뒤 `완료 10건` 인데 **링에 보이는 완료 행은 0건** — 전량이 화면에서 사라진 뒤 세어졌다(수정 전이라면 `수용 269 / 완료 0`).
- **실환경이 결함 하나를 잡았다 — 재조정 굶주림.** 패스가 항상 **가장 오래된 50건**만 집는데 큐가 발산해 그 50건이 끝나지 않으니 **그 뒤는 영영 조회되지 않았다**(화면이 전부 `접수됨` 으로 굳음). 그리고 그 상태가 정확히 **화면이 가장 최신이어야 할 때**다. → 회전 커서 + 굶주림 방지 테스트. 재확인: 전부 `진행 중` 갱신.
- **IA 4섹션 셸** — 시안이 요구 3건(어휘 「오더 시뮬레이션」 · 「환경」 추가 · sticky 헤더)을 전건 반영. `simulation:read` 는 **Developer/Administrator**(시안의 `Engineer` 축은 우리 역할 4종에 없다 → IA-Q8). 권한 없으면 **섹션 자체가 부재**.
- **E2E 가 잠복 구멍을 드러냈다** — 새 테스트가 실패했는데 화면은 맞았다. 스코프 `.MuiDrawer-permanent` 가 **존재하지 않는 클래스**였고(MUI 는 `MuiDrawer-docked`), 기존 접기 테스트가 통과해 온 이유는 단언이 `toHaveCount(0)` 이라 **빈 스코프에서도 항상 참**이었기 때문이다. → `data-nav="desktop"` 안정 훅 + **양성 대조** 추가.
- **뷰는 읽기 전용으로 한정.** 제어(시작/정지·예약 편집·주입)는 계약이 없어 **그리지 않았다** — 비활성 버튼도 약속이다. 거부·취소만 `*`(실패는 `OrderFailed` 실발행이라 **진짜 0**). 사유별 분포는 ②-b.
- 이월 등재 = **B23**(JWT 검증 3중복 → 추출) · **B24**(작업 템플릿↔작업양식 어휘) · **IA-Q8**(Engineer 역할) · **IA-Q9**(order-sim 이 역할을 안 본다 — 제어 API 시 즉시 도래).
- 검증 = order-sim **30**(12 → 30) · clippy **0** · tsc 0 · eslint 0 error · vitest **176**(+10) · **E2E 64/64**(+7) · **실환경 브라우저**(콘솔 실토큰으로 200, 4섹션 네비, 예약 3건 카운트다운, 대조 6칸). 상세 = session_2026-08-01_004.md.

**✅ 완료(#123) — TASK-066 슬라이스 ① 오더가 흐른다(서버 관통, ADR-033) + 오더 시뮬레이션 시안 확정.**
- **`ports/probe-host-interface` 신설 — 폴링 계약.** 어댑터는 비동기로 받아도 되지만 **오더가 우리 세계에 들어오는 순간은 틱이 정한다**(#122 Master "시간의 권위" 정정이 그대로 계약이 됐다). 구독 채널은 도착 시각 권위가 송신자로 새고, 핸들러 직결은 실 MES 프로토콜마다 같은 로직을 다시 쓴다.
- **`order_manager` — 발행 모드 A = 2구간 이송**(집하 → 하역). `Order → Vec<Mission>`(모드 A 는 1건이지만 카디널리티는 인터페이스 성질, KB #13).
- **계획 밖 갭 1건 — 미션-로봇 결속.** `GreedyScheduler` 가 first-fit 이라 **하역이 다른 로봇에게 갈 수 있었다**(페이로드를 두고 가는 것). 코어가 결속하고 결속 로봇이 바쁘면 **기다린다** — 충전 사이클과 같은 선례·같은 이유(BR-008). `AllocationContext` 확장은 기각(모든 스케줄러가 지켜야 하는 규약이 되고, 안 지키는 구현이 조용히 페이로드를 흘린다). **양성 대조 실시** — 핀을 끄면 두 단위 테스트가 실제로 실패함을 확인하고 복원.
- **잠복 결함 동반 해소** — 실패 태스크는 재배정되지 않으므로 `is_completable` 이 영영 거짓이고, 미션이 **영영 `Running`** 이라 그 위의 오더가 종결에 도달할 수 없었다.
- **`servers/order-sim` — 별도 프로세스.** 외부다움이 곧 기능. 단위는 전역 주기가 아니라 **예약**(Master: *"1번 포트→4번 포트 10분 · 2번 포트→4번 포트 12분 · 3번 포트→4번 포트 10분, 벌써 3개잖아?"* — 주기는 오더가 아니라 **출발 설비**의 성질).
- **시안 확정** — 라운드에서 바뀐 것 중 **셋은 화면 문제가 아니라 도메인 문제**였다: ① 예약이라는 **단위**가 없었다 ② **실패 주입의 절반이 남의 것**이었다(거부 7종은 전부 Fleet 판정 — 상위가 자기 거부율을 정하면 하위의 답을 스크립팅, KB #47) ③ **배속이 두 가지를 한 단어로** 부르고 있었다(관제 = 되감기 재생, 시뮬 = sim clock — ADR-017 함정의 세 번째 사례).
- **AI 제안 3회 접힘**(주입 스코프 셀렉터 · 예약별 오버라이드 · 화면 설명 문구) — 셋 다 **설정 축을 늘리는 쪽**이었고 Master 가 줄인 쪽이 맞았다(KB 함정 #28).
- 검증 = fleet **87 + e2e 14** · order-sim 12 · host-interface 5 · clippy **0** · tsc 0 · eslint 0 error · vitest **166** · **E2E 57** · **실환경 관통**(다른 프로세스가 발행한 오더가 `Completed` 로 돌아옴). 상세 = session_2026-08-01_003.md.

**✅ 완료(#122) — 관제 헤더 KPI/알람 스트립 (B19 + B11 KPI).** Master 선택 = ⓒ(B11 잔여), 시뮬레이터 축은 재논의 세션으로 예약.
- **ⓒ 세 항목 실측 → 자립적인 것은 하나뿐**: **복수 라이브**의 블로커는 IA-Q6 가 아니라 **계약**이었다 — `FLEET_WS_URL` 은 환경변수 고정 상수 1개이고 fleet 서버는 **솔루션 개념이 없다**(`WORLD_IR_PATH` = 1프로세스 1플릿). 라이브를 바꿔도 배경·오버레이만 바뀌고 로봇은 같은 플릿이다(라이브가 하나뿐이라 아직 안 드러났다). 잇는 계약 `InitFleet` 은 `unimplemented` 이고 주석이 소관을 **MS-003/MS-008** 로 적어 뒀다 → **화면 작업이 아니라 라이프사이클 작업**(B12 와 같은 자리). **WebRTC** 는 영상 소스 부재. **KPI 스트립**만 서버 변경 0.
- **알람 축 = #121 오더 축과 같은 상태 → 이월 B20**: Alarm 레인 4종 중 **런타임 발행자가 있는 것은 `TaskFailed`(Critical) 하나**. `EmergencyTriggered`·`AlarmRaised`·`AlarmCleared` 는 타입·평탄화만 있다. 귀결 = **"현재 활성 알람"이 성립하지 않는다**(raise→clear 지속 상태도 해제 경로도 없다) → 문구 축을 **"최근 알람"**으로 두고, 발행자 없는 종류가 뜨면 계약 부재를 함께 적는다. 스트립이 알람을 **시간 창(60 s)으로** 접는 이유도 이것이다 — 확인 여부로 접으면 아무도 안 누른 알람이 화면을 영구 점유한다.
- **미소비 신호 실사 — 하나는 가짜였다**: `velocity`·`health` 둘 다 매 프레임 도착하는데 소비처가 테스트 픽스처뿐이었다. 그런데 `health` 는 `snapshot.rs` `grade_for` 가 **mode+battery 로 계산**한 파생이라(`EmergencyStop`/`Fault`→Critical · `battery<0.1`→Degraded), KPI 로 놓으면 로봇 상태·최저 배터리의 재포장이다 — **내가 쓴 브리프의 중복 금지에 내가 걸려** 후보에서 자체 기각했다. 진짜 미소비 신호는 **`velocity`** 하나(스톨 감지 — #118 SIM-02 관측을 화면이 처음 센다, B15 트리거 신호).
- **시안 검증**(DesignSync `AppShell.dc.html` 임포트): Master 지시 3건(운영현황 접기 · "실시간" 제거 · 휴지통→메뉴 아이콘) **전부 반영**돼 있었고 잔재 2건만 남아 있었다 — `panelModeText` 의 "실시간" **죽은 문자열**, 아이콘은 바뀌었으나 **변수명이 `trashIcon`** 그대로. 둘 다 구현에 안 가져갔다. **KPI 는 시안이 4종을 골랐고 선행해 둔 6종과 계산식까지 일치**했다(존 경합·충전기 점유는 Master 지시로 유지).
- **메뉴 15항목 계약 대조 → 되는 것만**(Master 결정): 지금 됨 2 · 문구가 거짓말 4(내보내기 — 최근 창만) · **B18 과 충돌 1**("표시 항목 설정") · gRPC 에만 있음 1 · **계약 자체 없음 7**. 최종 = 모두 읽음 · 보이는 범위 내보내기 · 피드 비우기.
- **공용화 2건**(복제 정리): `robotLabel`(3곳→1) · `batteryTone`(2곳→1). **i18n 죽은 키 4개 제거**(`ops.live`·`control.deleteSelected/deleteAll/clear`).
- **교훈 2건**: **E2E 가 또 화면 변경이 옮긴 계약을 잡았다**(#121 에 이어 2세션 연속) — 알람이 피드·스트립 **양쪽**에 뜨며 전역 선택자가 strict 위반 · `ops.locator('button').first()` 가 **새로 넣은 접기 버튼**을 집었다. 후자에서 **위치로 고르는 선택자는 버튼 하나만 늘어도 조용히 다른 것을 잰다** → `data-primary-action` 전용 훅.
- 검증 = tsc 0 · eslint 0 error · vitest **163**(+30) · **E2E 56/56**(+4) · **실환경 브라우저**(가동률 50 % 1/2대 · 최저 배터리 94 % SIM-02 · 정지 중 0대 · 미션 진척 0 % · 패널 338→42 px · 메뉴 2항목). **알람 점유 상태는 데모에 알람이 없어 실화면으로 못 봤다 — E2E 가 덮는다.** 상세 = session_2026-08-01_002.md.


### project_state.md AI 핸드오프 메모 — #114 · #113 · #112-B · #112-A · #111 원문

- **세션 #114 (2026-07-26, A6·A11·A4-a 해소)**: 상세는 위 ✅완료(#114). **핵심 교훈**: ① **겹침은 위치로 못 푼다** — 지도는 어디나 대상이 있어 어느 자리로 옮겨도 다른 것과 겹친다. 답은 자리가 아니라 **치울 수 있게 하고 그 선택을 기억하는 것**이다. ② **라이브러리가 토글은 줘도 이벤트는 안 줄 수 있다** — OL `OverviewMap` 은 버튼까지 만들어 주면서 `change:collapsed` 를 발화하지 않는다(사설 필드). 내장 위젯의 상태를 밖에서 지속해야 할 땐 *알림이 있는가*부터 확인한다. ③ **원점은 실재하는 자리다** — 측위 전 로봇은 (0,0) 을 보고하므로, 플래그가 없으면 "모른다"와 "원점에 있다"가 같은 값이 되고 사람이 찍은 값이 아무도 재지 않은 값에 진다. 부재를 나타내려면 **좌표 밖에** 자리를 만들어야 한다. ④ **원천 프로토콜의 모양을 이기려 하지 않는다** — 좌표를 `Option` 으로 바꾸는 대신 VDA5050 자신이 쓰는 플래그 동행 형태를 그대로 날랐고, 그 덕에 어댑터에 번역이 없고 클라 프레임 가드의 필수 필드 규율도 그대로 살았다. ⑤ **의미가 바뀐 필드는 그 필드로 판정하던 곳을 전부 깨뜨린다** — `livePose` 가 "실측 있음"에서 "측위된 실측 있음"으로 좁아지는 순간, 그것으로 "서버가 아는 로봇"을 판정하던 두 곳이 조용히 틀려졌다(유령·시드 해제). 계약을 좁힐 때는 **그 값을 프록시로 쓰던 자리**를 찾는 것이 본 작업이다. ⑥ **접근성 이름은 글이어야 한다** — 화살표 `«` 를 낭독기가 읽어도 무엇이 접히는지 알 수 없다(#113 A8 별표와 같은 규칙). ⑦ **개선이 낳은 회귀는 개선과 같은 커밋에서 막는다** — A4-a 는 팝업 접근을 끊어 A4-b 를 무력화할 뻔했다. "가장 필요한 대상이 가장 먼저 막힌다"는 형태를 의심한다. ⑧ **제품에서 자연 발생하지 않는 경로는 뒤집어서 굴린다** — 시뮬은 항상 측위돼 있으므로 sim 을 일시적으로 반전해 실서버로 확인하고 되돌린 뒤 `git diff` 로 되돌림을 증명했다. ⑨ **죽지 않은 dev 서버는 조용히 옛 코드를 테스트한다** — vite 가 말없이 포트를 옮기고 Playwright 는 5173 만 본다. 스위트를 돌리기 전에 포트 주인을 확인한다. ⑩ **당시 기록은 개명 대상이 아니다** — A11 에서 세션 로그·archive 의 옛 바이너리 이름은 그대로 뒀다. 고치면 기록이 아니라 위조다. **다음(#115) = 측위 프로파일 / A10 / A9 — Master 지시 대기**.
- **세션 #113 (2026-07-26, A3·A8·A4-b 해소 + ADR-031 — 커밋 9건)**: 상세는 위 ✅완료(#113). **핵심 교훈**: ① **"테스트가 안 치운다"를 의심하기 전에 *치울 수 있는지*를 본다** — 논리삭제·불변 기록·단일 라이브 보호는 전부 옳은 규칙이고, 그 위에서는 아무리 성실한 teardown 도 행을 남긴다. 누적이 구조일 때 정리 로직 보강은 영원히 안 닫힌다. ② **위험한 기능은 끄는 게 아니라 없애는 것으로 막는다** — 런타임 플래그는 설정 실수로 켜지지만 cargo feature 는 코드가 바이너리에 없다. 언어가 주는 이 선택지를 쓰지 않을 이유가 없었다. ③ **없다는 것을 테스트로 고정한다** — "테스트 전용"이라는 주석은 실패할 수 없다. 기본 빌드에서 404 를 단언하는 테스트는 실패할 수 있다. ④ **정리 도구의 폭발 반경은 소유 경계에서 끊는다** — 공유 개발 DB 에서 "막는 것을 다 지운다"는 한 spec 의 정리가 남의 데이터를 부수는 길이다. 막히면 지우지 말고 **무엇이 막는지 이름을 대라**. ⑤ **판정은 숫자로** — "잔재 남기는 spec 3개"라는 내 목록은 세 번 틀렸고(실제 7개), 매번 **행 수 delta** 가 고쳐 줬다. `layout-editor` 는 **204 를 받고도** 사용자를 남기고 있었다(성공 응답 ≠ 사라짐). ⑥ **인라인 정리는 실패한 테스트를 못 치운다** — 본문 끝의 teardown 은 앞 단언 하나만 깨져도 안 돈다. #112 잔재 2건이 그 경로였고, 픽스처 teardown 은 실패해도 돈다. ⑦ **안전 방향을 뒤집는 리팩터링을 조심한다** — purge 를 "시드에 없으면 쓰레기"로 바꾸면 "모르면 안 지운다"가 "모르면 지운다"가 되고, 사람이 손으로 만든 데이터가 정확히 그 집합이다(자기 제안 철회). ⑧ **"논의하자"는 선택지 요청이 아니다** — 결정 메뉴를 들이밀어 대화를 끊었고, 실제로 그 뒤 논의에서 내 원안보다 나은 답이 두 번 나왔다. ⑨ **문서로 경고하는 대신 구조로 없앤다** — 재빌드 함정을 경고 4곳에 적었으나 Master 지적으로 **바이너리 이름을 분리**해 충돌 자체를 제거했다. 그리고 없어진 함정의 경고는 **같은 커밋에서 되돌린다**(오래된 경고는 없는 위험을 가르친다). ⑩ **성공 응답 ≠ 사라짐** — 정리가 204 를 받고도 논리삭제라 행이 살아 있었다. ⑪ **기각한 것을 "아직 없음"으로 표시하지 않는다** — A8 의 `*` 대상에서 조직 담당자를 뺀 이유. 표시하면 없는 계획을 광고한다. ⑫ **setState 업데이터는 순수해야 한다** — 안에서 저장을 부르면 StrictMode 이중 호출이 요청을 두 번 보내고 늦은 쪽이 412 를 받는다. 브라우저에서만 드러난다. ⑬ **비용이 사람의 물리적 작업인 결정은 "몇 번 해야 하나"를 세어 본다** — ADR-027 의 저장 키가 8점 방문을 로봇 수에 비례시키고 있었다. ⑭ **관측이 어려우면 소유를 검토한다** — 로봇에게 맵을 묻는 대신 우리가 배포하니 알 수 있게 됐고, 재정합 트리거까지 딸려 왔다. **다음(#114) = 측위 프로파일 구현 / A4-a / A6 / A10 / A9 — Master 지시 대기**.
- **세션 #112-B (2026-07-26, 이월 A7 해소 — 조직 라벨 스레딩 + ADR-030)**: 상세는 위 ✅완료(#112-B). **핵심 교훈**: ① **YAGNI 판단은 뒤집는 것이 아니라 트리거를 기록하는 것이다** — #094 가 "소비처 없음"으로 스레딩을 미뤘고 그건 옳았다. 이번에 한 일은 그 판단을 부정하는 것이 아니라 **소비처가 생겼음을 적는 것**이다. ② **대상 목록이 아니라 판별 원칙을 세운다** — *"현장·고객의 것인가, 벤더 카탈로그인가"* 하나로 열한 엔티티가 자동으로 갈렸고, 로봇·페이로드가 **개체에만** 붙는다는 비직관적 결론까지 원칙이 끌어냈다. 목록으로 정했으면 다음 엔티티마다 다시 물어야 한다. ③ **되돌리기 쉬운 방향을 고른다** — 선택→필수는 백필로 올라가지만 필수→선택은 sentinel 오염 뒤다. 필수는 **폼(운영 정책)** 에 두고 스키마는 열어 둔다. ④ **제약 위반을 사용자 메시지로 쓰지 않는다** — FK 는 테이블 하나만 지목하고 멈춰서, 운영자가 치우고 재시도하기를 반복하게 만든다. 막을 것이면 **미리 전부 세어 그 숫자를 화면 문구로** 쓴다. ⑤ **지울 수 없게 만들면 은퇴시킬 자리를 함께 준다** — `RESTRICT` 와 비활성 상태는 한 쌍이다. 그리고 은퇴는 **기존 참조를 다시 쓰지 않는다**. ⑥ **선택기에서 현재 값을 빼면 저장이 곧 삭제다** — 비활성 조직이 붙은 데이터를 편집할 때 그 항목이 사라지면, 사용자가 건드리지 않은 라벨이 조용히 날아간다. ⑦ **PUT 전체 교체 계약에서는 필드를 빼는 것이 지우는 것이다** — E2E 의 동시 수정 PUT 이 정확히 그렇게 라벨을 지웠다. 테스트만의 문제가 아니라 **모든 API 소비자의 성질**이다. ⑧ **게이트 환경변수를 확인하지 않으면 "그린"이 거짓이다** — `TEST_DATABASE_URL` 없이 돌린 첫 실행에서 통합 스위트가 통째로 skip 됐다(#109 와 같은 클래스, 두 번째 발생). ⑨ **컬럼 하나를 더하면 그 줄의 기하가 바뀐다** — 상태 칩이 행 액션을 452 px 패널 밖으로 밀어냈고, 테스트는 전부 통과했다(Playwright 는 스크롤해서 클릭한다). 브라우저에서 좌표를 재서야 드러났다. **다음(#113) = A3 / A8 2택**.
- **세션 #112-A (2026-07-26, 이월 A2 해소 — Fleet WS `/ws` 인증 + ADR-029)**: 상세는 위 ✅완료(#112-A). **핵심 교훈**: ① **매체가 인증 방식을 정한다** — REST 의 `Authorization` 관용구를 WS 로 옮기려 하면 막힌다(브라우저는 커스텀 헤더를 못 싣는다). 남는 통로가 무엇인지부터 보면 선택지는 셋뿐이고, 그중 **로그에 남지 않는 것**이 답이었다. ② **에코는 장식이 아니라 계약이다** — 서브프로토콜을 제시한 클라는 서버가 아무것도 선택하지 않으면 **스스로** 연결을 실패시킨다. 서버 코드는 완벽해 보이는데 모든 브라우저가 붙지 못하는 상태가 성립한다. ③ **인증은 핸드셰이크에서 끝나지 않는다** — 15분 자격 위에 몇 시간 사는 소켓을 얹으면, 만료·로그아웃·역할 강등이 열린 연결에 영원히 반영되지 않는다. 소켓 수명을 자격 수명에 묶고, **왜 닫혔는지**를 코드로 말해 줘야 클라가 "재발급"과 "재접속"을 가른다. ④ **복구 경로는 하나여야 한다** — refresh 회전을 두 경로(REST·WS)가 나눠 가지면 늦게 도착한 쪽이 폐기된 토큰으로 실패해 **멀쩡한 세션이 로그아웃된다**. 단일 비행을 공유하는 것이 핵심이고, 이건 테스트로 잡기 어려운 종류의 경합이다. ⑤ **자격은 값이 아니라 공급자로 넘긴다** — 연결 시점 값을 붙잡은 재연결은 방금 만료된 그 토큰을 다시 들고 간다. ⑥ **가로채는 테스트는 가로채는 경로를 못 지킨다** — E2E 가 `routeWebSocket` 으로 `/ws` 를 대신 응답하므로 인증 경로는 브라우저 테스트에 영원히 안 잡힌다. 커버리지의 빈 자리를 **다른 층**(실 TCP + 실 WS 클라)에 세워야 한다. ⑦ **검증할 수 없으면 뜨지 않는다** — 인증 컴포넌트에 "설정이 없으면 통과"라는 폴백을 두면, 그 폴백이 정확히 이 작업이 막으려던 상태다. ⑧ **계약 문서가 서로 다른 말을 하고 있으면 실행 가능한 쪽이 맞다** — 같은 문서 §2.4 는 서브프로토콜, §6.1 은 `Authorization` 헤더(브라우저가 못 하는 일)를 적고 있었다. **다음(#113) = A7 / A3 / A8 3택, Master 지시 대기**.
- **세션 #111 (2026-07-26, A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조)**: 상세는 위 ✅완료(#111). **핵심 교훈**: ① **분류 축을 배치로 착각하지 않는다** — ui_spec 의 Pattern A/B 를 화면 배치로 읽어 "A 는 2단이 아니다"라고 판단했는데, 시안을 한 장 열어 보니 A 도 2단이었다. A/B 가 가르는 것은 **우측 본문에 인스턴스 목록이 오느냐**뿐이다. 문서의 분류어를 만나면 *무엇을 가르는 축인지*를 먼저 확인한다. ② **시안은 계약보다 앞서 그려져 있고, 그 격차가 곧 결정 목록이다** — 일곱 장을 계약과 한 줄씩 대조하니 "파생으로 되는 것" / "서버가 없어 못 하는 것" / "이미 내린 결정과 충돌하는 것"(org 스레딩 · Live 배경 업데이트) 세 갈래로 갈렸다. 뷰마다 묻지 않고 **일곱 장치를 모아 한 번에** 올린 것이 결정을 한 번으로 줄였다. ③ **못 채우는 칸에는 사유를 적는다** — 빈 자리는 "아직 없음"과 "고장"을 구분해 주지 않는다. 이월로 못 박힌 항목일수록 화면이 그 이유를 말해야 다음 사람이 다시 조사하지 않는다. ④ **낙관적 잠금 카운터를 버전으로 보여 주지 않는다** — `Map.version` 은 편집 횟수인데 "v2" 로 띄우니 발행 계보 v1 과 정면으로 어긋났다. 같은 단어(version)가 두 층위에 있으면 화면에서 반드시 충돌한다. ⑤ **셀 안의 보조 텍스트는 접근성 이름을 오염시킨다** — 이름 아래 서브라인 한 줄이 gridcell 의 이름을 "이름 + 보조값" 덩어리로 바꿔 이름 기반 조회가 전부 깨졌다(E2E 가 적발). 장식은 `aria-hidden`. ⑥ **크게 보이는 것과 제목인 것은 다르다** — 상세 제목이 스타일만 준 `<p>` 라 접근성 트리에 없었다(→ level 2). ⑦ **배치 회귀는 조용하다** — 세로로 쌓아도 렌더는 정상이고 뷰별 테스트는 전부 통과한다. 그래서 문구가 아니라 **기하**로 고정했다(`master-layout.spec.ts`). ⑧ **안내는 그것이 설명하는 동작 옆에 둔다** — 임포트 안내를 상세로 옮겼더니 아직 아무것도 고르지 않은 사람에게는 보이지 않았다. **다음(#112) = A2 `/ws` 인증 판단(Master 대기)**.

---

## #129 마무리 하베스트 이관분 (R1 — 최근 3세션 = #129·#128·#127 유지)

### project_state.md 한 줄 상태 — #126 원문

〔#126〕 **능력 관통 + 가변 시퀀스.** **#126 후반 = 능력이 상수에서 관통하는 속성이 됐다.** Master 지시가 방향을 바꿨다 — AI 는 `capability::LOAD_HANDLING` **상수 하나 + 러너 하드코딩**으로 가려던 참이었고, 그건 관통이 아니라 **끊긴 상태를 한 칸 더 늘리는 것**이었다. 실사가 끊긴 곳 둘을 특정했다: 로봇 능력은 DB·DTO·UI 까지 이어져 있는데 **Fleet 이 안 읽었고**(배정용 `Capabilities` 가 전부 러너·테스트 하드코딩), **설비는 능력 개념 자체가 없었다.** 그리고 **검증을 붙이자마자 이미 갈라져 있던 것이 드러났다** — 픽스처 `NAVIGATION` ↔ Fleet `navigation`. 아무도 소비하지 않아 아무도 몰랐던 드리프트다. ADR-038 이 넷을 박았다 — **카탈로그 하나**(`Capabilities` 타입 옆, Solution 이 그 포트를 의존) · **`x-` 벤더 확장**(표식이 없으면 오타와 확장이 같은 "모르는 문자열"이라 검증이 둘 다 받거나 둘 다 막는다) · **설비도 로봇과 같은 모양**(`properties` 안이면 (로봇×설비) 쌍 판정이 표현 안 된다) · **`InitFleet` 이행**(이미 계약에 있던 `RobotConfig.capabilities` 를 이어감, **선언이 어댑터 보고를 이긴다** — 반대로도 작용해서 잘못 커미셔닝된 로봇은 못 하는 일을 받는다). 호출 시점은 **계약이 이미 정하고 있었다**(Master: *"솔루션에서 Fleet 을 시작할 때"*) → `POST /solutions/{id}/start`. ADR-037 이 시퀀스를 가변 길이로 풀었다 — 모드 A 는 분기가 아니라 **기본값**이고, **같은 노드 연속이면 이동을 만들지 않아** 연속 적재가 *두 번 받되 두 번 가지 않는다*. **Master 정정 3건이 전부 AI 프레임을 고쳤다**: ⓐ *"안 읽는 계약 필드는 나쁜 게 아니라 이어갈지 확인하면 되는 것"* — 한 세션에 **두 번 값을 받았다**(`extra_params` · `RobotConfig.capability_params`) → KB 함정 #32 재작성 + **패턴 #9 신설** ⓑ **주석은 계약과 사유만 짧게**(#121 지적 재발 → 세션분 전량 축소) ⓒ **proto 7번은 지금 공짜로 회수 가능**(`reserved` 는 배포된 리더를 지키는 장치인데 그런 리더가 없다) → ADR-036 Amendment. 검증 = clippy 0 · workspace 전량 · fleet **129** · solution **80** · vitest 182 · tsc 0. **⚠ 실환경 미검증** — 3프로세스 관통·`NoCapableRobot` 거부·연속 적재 전개는 다음 세션 첫 항목. 〔#126 전반〕 **상위가 보낸 것이 버려지지 않는다(ADR-036).** 자리는 **계약에 이미 있었다** — proto `SubmitOrderRequest.extra_params` 는 처음부터 있었고 **아무도 읽지 않았다**. 그래서 상위가 무언가를 넣어 보냈다면 조용히 사라졌을 것이고, 그것이 Master 가 지목한 *"높이값이 안 왔다"* 의 실물이다. 결정 셋(ADR-036): **형태는 JSON 문서 한 덩어리**(`reserved 7` + `string extra_json = 8`) — `map<string,string>` 은 중첩·타입이 눌리고 `google.protobuf.Struct` 는 **모든 수를 `double` 로** 만들어 lot id·wafer id 급 정수를 조용히 손상시킨다. **불투명하게 나르겠다고 해 놓고 값을 왜곡하는 표현을 고르면 약속이 성립하지 않는다** — 이 한 문장이 세 옵션을 갈랐다 · **거처는 `OrderSpec`**(`rejection`·`cancellation` 은 *우리가 판정한 것*이라 애그리거트에 살고, 엑스트라는 *받은 것*이다) · **깨진 JSON 은 `invalid_argument`**(ADR-034 의 거부 7종은 **세계에 대한 판정**이라 문법 오류를 섞으면 사유별 분포가 두 종류를 합산한다). **실사가 셋을 드러냈다** — ⓐ **`Eq` 가 진짜로 깨진다**(`Value` 는 `Eq` 가 아니다. #125 의 *"enum 이면 `Copy` 가 깨진다"* 는 부정확했지만 이번엔 사실이고, `Task`·`MissionSpec` 이 이미 같은 이유로 `PartialEq` 만 파생하고 있었다) ⓑ **키 충돌은 드물어선 안 되고 불가능해야 한다** — `Task.parameters` 에는 우리 키가 이미 살고(`target_x`·`route_points`), **상위는 우리 키 목록을 알 의무가 없다** → 예약 단일 키 `host_extra` ⓒ **순수 이송에는 VDA5050 상 운반체가 없다**(액션이 없으면 액션 파라미터도 없다) — 우리 결함이 아니라 모드 A 의 성질이라 **핀 테스트로 가시화**하고 발행 모드 B/C 로 넘겼다. 필드명은 Master 재판단 지시로 리포 선례를 확인해 **`extra_json`** — `policy_json` 이 이미 `string`→`Value`→`jsonb` 를 **같은 이름으로 건너고 있어서**, *"타입이 바뀌면 이름이 거짓말이 된다"* 는 내 우려가 선례로 반증됐다. 실환경이 관통을 보여 줬다: 두 프로세스로 굴려 **같은 오더의 두 구간이 각각** 중첩 JSON 을 무손실 수신(`{"lift":{"height_mm":350,"slow":true},"lot_id":"…"}`). 관측 함정 1건 — 데모 3예약 + rate 20× 로는 **큐가 발산해 엑스트라 예약의 오더가 창 안에 배차되지 않는다**(#123 이 기록한 발산이 관측을 가린다). 검증 = clippy 0 · workspace 전량 · fleet **125**+16 · order-sim 35 · host-interface 10 · probe-tests 59 · 클라 변경 0.

### project_state.md 활성 Task 셀 — #126 원문

〔#126 후반〕 **능력이 상수에서 관통하는 속성이 됐다(ADR-038) + 가변 길이 작업 시퀀스(ADR-037).** Master 지시 = *"capability 가 완전히 정의돼 있지 않다고 가정하고, 없으면 추가하면서 (…) 전체를 관통하게 만들고 mission planner 를 짜야지."* 실사 결과 **끊긴 곳이 둘** — 로봇 능력은 DB·DTO·UI 까지 이어져 있는데 **Fleet 이 안 읽었고**(배정용 `Capabilities` 는 전부 러너·테스트 하드코딩), **설비는 능력 개념 자체가 없었다.** 검증을 붙이자 **이미 갈라져 있던 것이 드러났다**(픽스처 `NAVIGATION` ↔ Fleet `navigation`). 지금 = 카탈로그 하나(`x-` 벤더 확장으로 오타와 확장을 가른다) · `equipments.capabilities`(0027) · 신규 2종(`load_handling` · **`payload_presence_detection` = 로봇·설비 양쪽**) · **`InitFleet` 이행**(이미 계약에 있던 `RobotConfig.capabilities` 를 이어감 — **선언이 어댑터 보고를 이긴다**) · **Solution `start` 가 커미셔닝**(호출 시점은 계약이 이미 정하고 있었다) · `GET /capabilities` 로 폼이 제안 · 가변 길이 시퀀스(연속 적재 = 두 번 받되 두 번 안 간다). **proto 7번 회수**(ADR-036 Amendment — `reserved` 는 배포된 리더를 지키는 장치인데 그런 리더가 없다). 검증 = clippy 0 · workspace 전량 · fleet **129** · solution **80** · vitest 182 · tsc 0. **⚠ 실환경 미검증**(§다음 시작점 상단). 상세 = session_2026-08-02_001.md. 〔#126 전반〕 **②-b2 항목 0 완료 — 상위가 보낸 것이 버려지지 않는다(ADR-036).** proto `extra_params` 는 **계약에 있으면서 아무도 안 읽던 필드**였다. 이제 `string extra_json` 한 덩어리가 gRPC → `HostOrder` → `OrderSpec` → **모든 태스크** → 로봇까지 간다(예약 단일 키 `host_extra` — 평탄 병합이면 상위의 `target_x` 가 주행 목표를 조용히 덮는다). **`Struct` 기각이 결정의 핵심** = 모든 수가 `double` 이라 lot id 급 정수가 손상된다. **실사가 셋을 드러냈다** — `Value` 는 `Eq` 가 아니라 세 타입이 **`Eq` 를 잃었고**(#125 의 `Copy` 건과 달리 사실), 키 충돌은 "드물게"가 아니라 **불가능**해야 하며, **VDA5050 순수 이송에는 운반체가 없다**(액션이 없으면 액션 파라미터도 없다 — 발행 모드 B/C 가 만든다, 핀 테스트로 고정). 필드명은 리포 선례(`policy_json`)대로 **`extra_json` 을 층을 건너 유지**. 검증 = clippy 0 · workspace 전량 그린 · fleet **125**+16 · order-sim 35 · host-interface 10 · probe-tests 59 · **실환경 관통**(두 구간이 각각 중첩 JSON 무손실 수신). 클라 변경 0. 상세 = session_2026-08-02_001.md.

---

## #128 마무리 하베스트 이관분 (R1 — 최근 3세션 = #128·#127·#126 유지)

### project_state.md 한 줄 상태 — #125 · #124 원문

〔직전 #125〕 **발행한 오더가 조용히 사라지지 않는다.** 그전까지 인테이크는 실패를 `tracing::warn!` 한 줄로 삼켰고, **그 침묵이 계약이었다.** ADR-034 가 세 가지를 박았다 — 거부 사유는 **애그리거트에 살고 이벤트로도 흐른다**(상태에 안기면 wire·proto·클라가 각자 "사유를 잃는 평탄화"를 해야 하고, 이벤트에만 두면 **경계 있는 링에서 분포를 세게 된다** — #124 가 두 번 걸린 그 함정) · **판정자는 Fleet 이다**(실 MES 는 자기가 거부당할 확률을 정하지 않고 받는다 — 오더 시뮬의 "거부 8 %" 다이얼은 그래서 없다) · **취소는 폴링으로 들어온다**(취소가 우리 세계에 들어오는 순간도 틱이 정한다). 계획서가 선결 과제로 적어 둔 *"enum 이면 `Copy` 가 깨진다"* 는 **부정확했고**(무필드 enum 은 `Copy` 다), 진짜 갈림길은 평탄화 경로의 수였다. **실행이 ADR 을 한 번 고쳤다** — `CancelKind` 원안은 상태 기반이었는데 **`Received` 가 한 틱도 지속되지 않아**(인테이크가 계획·링크를 한 호출에 끝낸다) 두 값짜리 필드가 상수가 될 참이었다. Master 가 기준을 확인해 줬다: *"이송작업에서 운반물의 위치가 중요한 판단기준이 되지."* 그래서 판정은 **`mission_robot` 바인딩**으로 가고, `OrderCancelled` 가 **운반 로봇을 지목**하며, 상위도 `cancel_kind` 를 읽는다(만들어 놓고 아무도 안 읽던 반쪽 계약이 그 지적으로 드러났다). 실환경이 두 형태를 다 보여 줬다 — 큐가 발산한 런에서는 취소가 전부 `before_start`, 속도를 맞춘 런에서는 전부 `in_flight` 였고, **그 차이가 곧 그 필드의 뜻**이다. 없는 노드를 가리킨 예약 하나가 발행분 전량을 `DestinationUnavailable` 로 되돌려받아 **확률 없이 상관된 거부**(B21 의 그림)가 절반 성립했고, order-sim 재기동이 id 를 재사용해 **`DuplicateOrder` 가드가 실충돌에서 동작**했다. **E2E 가 배포 스큐 결함을 잡았다** — 픽스처에 `by_reason` 이 없자 파생 하나가 던져 **화면 전체가 백지**가 됐다(구버전 order-sim 이 붙으면 실배포에서 같은 일). 검증 = clippy 0 · fleet 117+16 · order-sim 37 · vitest **182** · E2E **64/64** · 실환경 2형태. 〔직전 #124〕 **#124 = 시뮬레이션이 IA 의 네 번째 섹션이 됐고, 오더 시뮬레이터가 처음으로 화면에 보인다.** 착수 실사가 계획을 한 번 뒤집었다 — 브리프는 예약 목록·최근 발행·대조를 *"슬라이스 ① 실데이터"* 라고 적어 뒀지만, `order-sim` 은 **헤드리스 CLI** 였다(예약은 프로세스 메모리, 발행 기록은 stdout, 조회 표면 0). ①이 만든 것은 **발행 경로이지 조회 경로가 아니었다.** #122·#123 이 두 번 본 *"타입은 있는데 만드는 사람이 없다"* 의 **거울상**이고, 규칙에 한 줄이 붙었다: 새 화면 전에 그 축의 **발행자와 소비 경로를 함께 센다**. `GET /state` 는 관제가 fleet 을 직접 읽는 것과 같은 관용구로 냈고(Solution 프록시는 외부 시스템을 우리가 대리하는, 실 MES 에 없는 경로다), 인증도 같은 규칙이라 **`JWT_SECRET` 없이는 뜨지 않는다** — 로컬 바인딩은 대안이 아니었다(콘솔이 읽게 하는 CORS 헤더가 운영자가 방문한 아무 페이지나 127.0.0.1 에 닿게 한다). **이 세션의 반복되는 발견은 "경계 있는 창에 무엇을 묶으면 안 되는가"였고, 같은 함정에 두 번 걸렸다** — 대조 카운터는 착수 시 링에서 분리했는데 **재조정 대상 집합은 그대로 뒀고**, 자체 리뷰가 반쪽을 잡았다(밀려난 오더는 완료돼도 영영 못 센다). 실환경이 그것을 증명했다: 링(200)을 넘긴 뒤 **완료 10건인데 링에 보이는 완료 행은 0건** — 수정 전이라면 대조가 `수용 269 / 완료 0` 을 보여 줬을 것이고, 그건 **거짓말을 잡는 것이 존재 이유인 화면**에서의 거짓말이다(KB #49). 실환경은 결함을 하나 더 잡았다 — 재조정이 항상 가장 오래된 50건만 물어 **큐가 발산하면 뒤쪽이 영영 조회되지 않았다.** 하필 그 상태가 화면이 가장 최신이어야 할 때다(KB #50). 그리고 **E2E 가 자기 자신의 공허를 드러냈다**: 접기 테스트가 존재하지 않는 클래스를 스코프로 `toHaveCount(0)` 을 단언해 와서 **실패할 수 없는 테스트**였다(함정 #30 — 함정 #27 과 같은 뿌리). 시안은 요구보다 앞서 있어(4섹션·`role` 프롭 이미 구현) 브리프를 실측에 맞춰 **좁히는** 편이 정확했다. 검증 = order-sim 30 · clippy 0 · vitest 176 · **E2E 64/64** · 실환경 브라우저. 

### project_state.md 활성 Task 셀 — #125 · #124 원문

〔직전 #125〕 **TASK-066 슬라이스 ②-b1 완료 — 발행한 오더가 조용히 사라지지 않는다(ADR-034).** 거부 7종을 **Fleet 이 수용 시점에 판정**하고 사유를 상위에 보고(그전엔 `warn!` 한 줄이 전부였다) · 취소는 **폴링으로 들어오고**(`poll_cancellations`) 종류는 **로봇이 가져갔는지**로 판정 · 대조표 `*` 두 칸이 실데이터로 · 사유별 분포 신설. **실행이 ADR 을 한 번 고쳤다** — `CancelKind` 원안(상태 기반)은 `Received` 가 한 틱도 지속되지 않아 상수가 됐고, **Master 확인**(*"이송작업에서 운반물의 위치가 중요한 판단기준"*)대로 `mission_robot` 바인딩 기준으로 바꿨다 → `OrderCancelled` 가 **운반 로봇을 지목**한다. **E2E 가 배포 스큐 결함 적발**(`by_reason` 부재가 뷰를 통째로 백지로). 검증 = clippy 0 · fleet 117+16 · order-sim 37 · vitest **182** · E2E **64** · 실환경(거부 106건 원인 상관 · 취소 두 종류 실측). 상세 = session_2026-08-01_005.md. 〔직전 #124〕 **TASK-066 슬라이스 ②-a 완료 — 시뮬레이션이 IA 의 네 번째 섹션이 됐다.** IA 4섹션 셸(`simulation:read` = Developer/Administrator, 권한 없으면 섹션 부재) · **order-sim `GET /state`**(직접 HTTP + 공유 HS256, `JWT_SECRET` 없으면 기동 거부) · 오더 시뮬 뷰 골격(예약·최근 발행·대조, 거부/취소만 `*`). **경계 있는 창 교훈 2회** — 카운터를 링에서 세면 줄어드는 역사를 사실로 보고하고, **자체 리뷰가 반쪽을 잡았다**(재조정 대상 집합이 여전히 링에 묶여 밀려난 오더를 영영 못 셌다). **실환경이 굶주림 결함 적발**(가장 오래된 50건만 폴링 → 회전 커서). **E2E 가 잠복 공허 적발**(`.MuiDrawer-permanent` 미존재 → `toHaveCount(0)` 이 항상 참). 검증 = order-sim 30 · clippy 0 · vitest **176** · E2E **64** · 실환경 브라우저. 상세 = session_2026-08-01_004.md. 

## #130 마무리 하베스트 이관분 (R1 — 최근 3세션 = #130·#129·#128 유지)

> `project_state.md` 에서 #127 서사를 원문 그대로 옮긴다. 본문에는 포인터만 남는다.

### 활성 Task 셀 — #127 원문 (원본 line 22)

〔직전 #127〕 **플릿 정합이 라이프사이클에서 갈라졌다(ADR-039).** Master 발의 = *"SyncFleet 이 되어야 하는 거 아닌가. 아니면 둘 다 있어야 하거나."* 실사 결과 `InitFleet` 이 **카디널리티가 다른 두 일**(라이프사이클 1회 + 데이터 복제 N회)을 한 RPC 에 얹고 있었고, 그래서 기준정보 반영 경로가 **stop→start 하나**였다. **현장 답변이 초안을 한 번 고쳤다** — 고장 로봇은 **전원을 꺼 두므로 "연결 안 됨"이지 제거가 아니고**, 엘리베이터 층간 위임(*"소속은 1층, 일은 2층"*)까지 있어 *"목록에 없으면 삭제"* 가 둘을 은퇴로 오인한다. → **스냅샷은 소속을 말하고 가용성은 런타임이 정한다**(ADR-038 과 같은 규율). 결정 8건 = 축 분리 · scope 스냅샷 + 해시 no-op · 소속/가용성 분리 · 회수 · push 유지 · 역방향은 보고 · 승인 규칙이 시점을 정함 · drain. 신규 이월 **B28**(층간 위임 + 가용성 어휘). 코드 변경 0 — 구현은 **B12**.

### 한 줄 상태 — #127 원문 (원본 line 46)

〔직전 #127〕 **플릿 정합 축이 갈라지고(ADR-039), #126 이 남긴 실환경 미검증이 종결됐다.** **#127 = Master 발의가 축 하나를 갈랐다.** `InitFleet` 이 **카디널리티가 다른 두 일**을 한 RPC 에 얹고 있었다 — 라이프사이클(1회, `ShutdownFleet` 과 짝) + 데이터 복제(본질적으로 N회). 그래서 기준정보 반영 경로가 **stop→start 하나**였고, 현장은 *고장 로봇 교체·라인 증설을 실시간으로* 요구한다. ADR-039 가 `SyncFleet` 을 세우고 여섯을 박았다(scope 스냅샷 + **해시 no-op** 로 재동기화가 공짜 · **소속 ≠ 가용성** · 회수 · push 유지 · **역방향은 쓰기가 아니라 보고** · 시점은 그 scope 의 승인 규칙 · 적용 모드 `DRAIN`|`QUIESCE`). **현장 답변이 초안을 두 번 고쳤다** — ⓐ *"고장 로봇은 전원을 꺼 둔다"* → 관제엔 **연결 안 됨이지 제거가 아니다** ⓑ **Amendment**: *"2층→1층 작업이 2층 관제로 내려오는데 소유 로봇만 보면 일할 로봇이 없다"* → **제어 가능은 소속의 부분집합이 아니다.** 원안 표에 **없던 행**이었고, 없었으면 *"소속 = 일할 수 있는 집합"* 이 코드로 굳어 **층을 넘어온 로봇이 영원히 일하지 못했을 것**이다. **`Q2 는 옵션이야, 배타적인 게 아니야`** — 무정지와 *세우되 짧게* 를 양자택일로 물은 내 프레임이 틀렸다. **실환경 3프로세스가 ⓐ·ⓒ를 확인하고 ⓑ에서 결함을 냈다** — `applied=2`(선언이 런너 하드코딩을 이긴다) · 연속 적재 **`total_tasks=5`**(6이 아니다). **착수 즉시 계획이 한 번 바뀌었다**: 런너가 이미 `LOAD_HANDLING` 을 줘서 원안 ⓑ가 성립하지 않았고, **선언으로 좁히는** 형태로 뒤집자 더 강한 명제가 증명됐다. **F1** = 수용 판정이 `NAVIGATION` 고정이라 적재 오더를 **받아 놓고 배차하지 않았다**(거부도 실패도 아님 — #125 가 닫은 침묵의 변종). 원인은 같은 사실의 **두 곳 하드코딩**이라 값을 하나 더 박는 대신 **출처를 하나로** 했고(`StepKind::action_capability()`), 판정은 **한 로봇이 전부**(미션은 로봇에 결속된다). **F2** = 현장 전량 푸시라 **배정되지도 않은 로봇 한 대**가 남의 솔루션 start 를 막았다 — *"모양이 안 정해졌다"* 는 주석과 달리 **실데이터엔 규약이 있었다.** 검증 = clippy 0 · workspace **1995** · fleet **133** · 커밋 5건 푸시.

### 현재 작업 스트림 — #127 원문 (원본 line 69)

〔직전 #127〕 플릿 정합 축 신설 + 실환경 검증 종결. `SyncFleet` 계약이 서고(ADR-039 +Amendment), 조용히 죽던 오더가 사유와 함께 거부되며(F1), 남의 로봇이 남의 솔루션을 막지 않는다(F2 절반). 게이트 = clippy 0 · workspace **1995** · fleet **133**.



## #131 마무리 하베스트 이관분

> `project_state.md` 활성 Task 셀에서 최근 3세션(#131·#130·#129) 초과분을 원문 이관 (R1).

〔직전 #128〕 **B12 robots scope 구현 완료(ADR-039 이행 + Amendment 2).** `SyncFleet` RPC 신설 · `InitFleet`/`SyncFleet` 이 **적용 코드 한 벌** 공유 · **주인별 전체 스냅샷 + 해시 no-op + 회수** · 저장 트리거 3축 + **`POST /solutions/{id}/sync-fleet`**(F2 나머지 절반 종결). **구현이 ADR 에 ⑨⑩ 을 더했다** — 전체 교체에는 **주인**이 붙어야 하고(실환경에 `robot_assignments: []` 인 `Running(Live)` 가 이미 있었다), 회수는 **선언 회수**이지 등록 해제가 아니다(③ 네 번째 행). Master 승인 3건이 경계를 그었다(oneof=robots만 · QUIESCE=명시 거절 · 트리거=3축 자동+명시 재시도). 검증 = clippy 0 · workspace **2001** · fleet **143** · 실환경 재시작 0회. 상세 = session_2026-08-02_003.md. 


## #132 마무리 하베스트 이관분 (R1)

> `project_state.md` 활성 Task 셀이 최근 3세션(#130·#131·#132)만 본문 유지하도록, **#129 이하 완료 서사**를 여기로 옮긴다.
> #129 원문은 이 파일의 앞선 이관분(`#131 마무리 하베스트 이관분` 이후 구간)과 각 세션 로그에 있다:
> - **#129** — B29 슬라이스 1(취약점 처리 절차 + SBOM, ADR-040) + 슬라이스 2(전송 보안, ADR-041, B30 종결).
>   상세 = `session_2026-08-02_004.md`.

---

## #133 마무리 하베스트 이관분 (R1)

> `project_state.md` 활성 Task 셀·`my_state.md` 가 최근 3세션(#131·#132·#133)만 본문 유지하도록, **#130 이하 완료 서사**를 여기로 옮긴다.

### project_state 활성 Task 셀에서 이관 (#130)

〔#130〕 **②-b2 `StreamOrderStatus`/B25 + TLS 실환경 관통 검증 + B31 ⓐ + CI 예산 정책.** 검증이 결함 4건을 냈다(인증서가 git 에 들어갈 뻔 · 배너의 잘못된 스킴 · 문서에 없던 클라이언트 절차 · **기본 기동에서 보이지 않던 경고**). 오더 상태가 푸시로 바뀌었고(회전 커서 은퇴), 미션 id 가 포트→gRPC→order-sim→화면까지 처음으로 관통. 상세 = session_2026-08-02_005.md · state_archive `#132 마무리 하베스트 이관분`.

### my_state 활성 Milestone 셀에서 이관 (#130~#127 꼬리)

〔직전 #130〕 지시 순서 **0 → 1 → 2** 완주. **0 = TLS 실환경 관통 검증**(#129 이월 종결 — 관통은 전건 성립했고 **검증 행위가 결함 4건**을 냈다: 인증서가 git 에 들어갈 뻔 · 배너가 `ws://` 안내 · 클라 TLS 절차 미문서 · **경고가 기본 기동에서 안 보임**) · **1 = B31 ⓐ 인증서 만료 경고**(ADR-041 Amendment — 30일 WARN · 만료 ERROR · **기동은 막지 않음**) · **2 = ②-b2 `StreamOrderStatus` + B25 해소**(오더 상태가 푸시로 · 회전 커서 은퇴 · 미션 id 가 포트→화면 관통 · **`OrderStatus.external_id` 딸려 나옴**) · **+ CI 예산 정책**(기본 스킵 6조건, `CLAUDE.md` §CI 실행 정책) + **`tick_timer` 공허한 단언 수정**. **오탐 1건 자체 정정**(빈 맵 = vite 콜드스타트) · **HC-2026-08-02-001 → Deferred**(Master, 트리거 = 출시). 〔직전 #129〕 **B29 보안 축 슬라이스 1+2** — 취약점 처리 절차·SBOM(**ADR-040**, 비대칭 게이트) + 전송 보안(**ADR-041**, TLS 4표면 · 사이트 CA · **gRPC mTLS = B30 종결**). **CI 가 `serve` feature 를 안 보고 있던 것**을 함께 고쳤다. · **#128**: `SyncFleet` robots scope + CI 2주 red 복구 · **#127**: 플릿 정합 축이 라이프사이클에서 갈라졌다(**ADR-039** `SyncFleet` + Amendment = **소속 ≠ 제어 가능**, 층간 위임) · **#126 이월 실환경 검증 종결**(선언이 배정에 도달 `applied=2` · 연속 적재 `total_tasks=5`) · **결함 2건**(F1 수용 판정이 스텝 미참조 → 해소 · F2 커미셔닝 폭발 반경 → 절반 해소, 나머지는 `SyncFleet`). 〔직전〕 ②-b1 거부·취소(ADR-034) · ②-b2 항목 0 엑스트라 관통(ADR-036) · 능력 관통(ADR-038) + 가변 시퀀스(ADR-037). **설계 완료·구현 대기** = ADR-035 운반물 소재 판정(B26) · **ADR-039 `SyncFleet`(B12)**.

### my_state 오늘의 세션 Intent 표에서 이관 (#129 이하 원문)

원문은 각 세션 로그가 SSOT 다 — 표 원문 요약만 이관한다:

- **#129** (2026-08-02) — B29 제품 보안 축 슬라이스 1+2. 취약점 절차+SBOM(ADR-040, 첫 스캔 권고 10건 중 8건 해소·2건 판정, 비대칭 게이트) + 전송 보안(ADR-041, `core/probe-tls` 신설, B30 종결). HC-2026-08-02-001 발원. CI 가 `serve` 를 한 번도 빌드 안 함 발견. 게이트 = workspace 2014 · fleet(serve) 170 · order-sim(serve) 39 · 커밋 9건. 상세 = session_2026-08-02_004.md.
- **#128** (2026-08-02) — B12 `SyncFleet` robots scope + CI 복구 + 보안 규제 조사. 주인 키(ADR-039 Am.2 ⑨⑩) · 실환경 재시작 0회 · CI 7/18 이후 첫 그린 · `sanitize_filename` 플랫폼 결함 적발 · docs/research/security + B29 재정의·B30 신설. 게이트 = workspace 2001 · fleet 143 · 커밋 7건. 상세 = session_2026-08-02_003.md.
- **#127** (2026-08-02) — ADR-039 플릿 정합 축 신설 + #126 이월 실환경 검증 + F1·F2. `InitFleet` 두 일 분리 · Master 현장 지식 5라운드(제어 가능≠소유·층간 위임·SSDP 발견) · B28 신설 · KB #33~#35. 게이트 = workspace 1995 · fleet 133 · 커밋 5건. 상세 = session_2026-08-02_002.md.
- **#126** (2026-08-02, 후반) — 능력 관통(ADR-038) + 가변 시퀀스(ADR-037). 카탈로그(`x-` 확장) · 설비 능력 컬럼 · InitFleet 양쪽 이행(선언이 보고를 이김) · 드리프트 발각(대문자↔소문자). 상세 = session_2026-08-02_001.md.
- **#126** (2026-08-02, 전반) — ②-b2 항목 0 엑스트라 관통(ADR-036). `extra_json` 층 관통 · `HOST_EXTRA_KEY` ports 이동 · 실환경 관통(큐 발산 관측 함정). 상세 = session_2026-08-02_001.md.
- **#125** (2026-08-01) — ②-b1 거부·취소(ADR-034) + ADR-035 신설·승인 + 문답 체계 신설(field_knowledge_qa) + B24 종결. 게이트 = fleet 117+16 · vitest 182 · E2E 64 · 커밋 7건. 상세 = session_2026-08-01_00x.md.
- **#124** (2026-08-01) — ②-a 시뮬레이션 IA 4섹션 + order-sim `GET /state` + 오더 시뮬 뷰 골격. E2E 잠복 공허 적발 · 회전 커서 굶주림 결함 적발. 게이트 = order-sim 30 · vitest 176 · E2E 64. 상세 = session_2026-08-01_00x.md.

---

## #134 마무리 하베스트 이관분 (R1)

> `project_state.md`·`my_state.md` 가 최근 3세션(#132·#133·#134)만 본문 유지하도록, 초과 완료 서사를 여기로 옮긴다. 원문 SSOT = 각 세션 로그.

### project_state 활성 Task 셀에서 이관 (#131 조각)

〔직전 #131〕 **②-b2 제어 API 슬라이스 1+2** — IA-Q9 해소 · 지목형 취소 · 시작/정지/리셋(정지가 시계를 멈춘다) · 선재 결함 2건 동반 해소 · 신규 이월 B32.

### project_state §다음 시작점 완료 블록 이관 (#127~#130)

**✅ #127 결정 — ADR-039 플릿 정합(`SyncFleet`).** `InitFleet` 은 라이프사이클로 남고 정합은 `SyncFleet` 이 맡는다 · scope 4종 전체 스냅샷 + 해시 no-op · 스냅샷은 소속이지 가용성이 아니다 · 회수 · push 유지 · 역방향은 보고 · 적용 모드는 요청이 고른다(`DRAIN` 기본 | `QUIESCE`). 구현 = B12. 신규 이월 B28.

**✅ #126 이 남긴 미검증 1건 — 종결(#127).** ⓐ `InitFleet declared robots applied=2`(선언이 어댑터 보고를 이긴다) · ⓒ 전 미션 `total_tasks=5`(6이 아니다, ADR-037) · ⓑ 는 결함 F1 로 종결.

**#127 결함 2건** — F1(인테이크가 스텝을 안 봄 → `StepKind::action_capability()` 단일 출처로 해소, 양성 대조 실시) · F2(커미셔닝 폭발 반경 — 그 솔루션이 배정한 개체만 밀도록 해소, 재시도 경로는 `SyncFleet` 로 종결). 원문 상세 = session_2026-08-02_002.md.

**✅ #128 완료 — B12 robots scope 구현(ADR-039 이행 + Amendment 2).** `SyncFleet` 이 섰고 기준정보 저장이 재시작 없이 플릿에 닿는다. 주인 키 필수 + 주인별 로스터/해시(⑨) · 회수 = 선언 회수(⑩). F2 나머지 절반 종결. 검증 = workspace 2001 · fleet 143 · 실환경 재시작 0회.

**✅ #129 완료 — B29 슬라이스 1(취약점 처리 절차 + SBOM, ADR-040).** 감시가 0 에서 생겼다. 첫 실행 권고 10건 중 8건 해소 · 2건 판정. 게이트 비대칭(스케줄이 막고 PR 은 보고만).

**✅ #129 후반 완료 — B29 슬라이스 2(전송 보안, ADR-041).** TLS 4표면 + B30 종결(gRPC mTLS) + 사이트 CA 발급기 + 평문 feature 격리. CI 가 `serve` feature 를 안 보고 있던 것 동반 수정.

**✅ #130 완료 — TLS 실환경 관통 검증(ⓐ·ⓑ) + B31 ⓐ.** 검증이 결함 4건을 냈고 전건 해소(deploy/certs gitignore · 배너 스킴 · 클라 절차 문서 · 기본 로그 레벨). 관통 증거 = 스크립트 6/6 · SyncFleet 200 · 오더 발행 2 수용 2 · 브라우저 wss 렌더.

**✅ #130 세 번째 — ②-b2 중 `StreamOrderStatus` + B25 완료.** 오더 상태가 폴링에서 푸시로. 스냅샷 먼저 · Lagged = 스냅샷 재전송 · `GetOrderStatus` 유지 · `OrderStatus.external_id` 신설. 실환경 오더 28건 관통 + 재연결 재동기화.

### my_state 활성 Milestone 셀에서 이관 (#133 원문)

**#133**: 5건 처리(승인 순서 5→3→2→1→4) + CI 정산. 〔구현〕 C 슬라이스 = `work_instruction` 넷째 스텝 + 판정 한 줄(음성 대조, ADR-037 Amendment) · B37 셸 절반 = Pretendard 실로드 + 상태바(지연·버전·시각) + 검색 드롭다운 · 관제 소소 2건 해소, 3-3 은 계약 부재 확정(B11·IA-Q6 자리). 〔계획〕 B35 → ADR-042(Proposed)+TASK-157(Master 재정의: "근본 원인은 재생 전에 프레임 전체를 전송" → 동영상·게임 리플레이·MCAP 수렴, 현장 실증 "rosbag2 몇십 GB". 조사 = docs/research/realtime_replay_architecture.md) · A 슬라이스 → ADR-043(Proposed)+TASK-158. 〔CI〕 실패 = fmt → `caf0c53` 치료 · 쿼터 소진 → 9/1 까지 전 푸시 `[skip ci]`. 게이트 = clippy 0 · fleet(serve) 182 · order-sim 45 · vitest 189 · E2E 66/66 · 커밋 8건 푸시.

### my_state 오늘의 세션 Intent 표에서 이관 (#131·#130 행)

- **#131** (2026-08-02) — ②-b2 제어 API 슬라이스 1+2: IA-Q9 종결 + 지목형 취소 + 시작/정지/리셋(시계 델타 누적) · reset 재시드 · 선재 결함 2건 해소 · B32~B34 신설. workspace 2022 · order-sim 45 · E2E 66/66 · 커밋 7건. 상세 = session_2026-08-02_006.md.
- **#130** (2026-08-02) — TLS 실환경 관통 + B31 ⓐ + StreamOrderStatus/B25 + CI 예산 정책. 결함 4건 적발·해소. workspace 2020 · fleet(serve) 175. 상세 = session_2026-08-02_005.md.

### my_state §다음 시작점 완료 블록 이관

**〔완료됨 — #129〕 B29 슬라이스 1(취약점 절차·SBOM) · 슬라이스 2(TLS + B30)** · **〔완료됨 — #127〕 실환경 관통 검증(#126 미실시)** · **〔완료됨 — #128〕 B12 `SyncFleet` robots scope** · **〔완료됨 — #124 착수 시점 계획〕 TASK-066 슬라이스 ②** (범위 서술 원문은 git 이력 `my_state.md` 참조 — 슬라이스 ②-a·②-b1·②-b2 로 분할 완료됨).

### project_state §다음 시작점 #131 완료 블록 이관 (요약 — 원문 SSOT = session_2026-08-02_006.md)

**✅ #131 슬라이스 1 — 제어 API(IA-Q9 + 지목형 취소).** 착수 순서가 실사로 뒤집힘(`PackRef` 벽 4개) · IA-Q9 답 = Developer/Administrator · 401/403 분리 게이트 한 곳 · `OrderWithdrawer` 단일 경로 · 낙관 갱신 없음 · `CancelOrder accepted` 상수 참 발견(→ B32) · 선재 결함 2건(`robots.spec.ts` stale · 감사 IP 가드 죽음) 해소. **✅ #131 슬라이스 2 — 시작/정지/리셋.** 정지가 성립하도록 시계를 델타 누적으로 · 취소 인젝터 동일 시계 · reset = 재시드(외부 id 제외) · `RunControl` 분리 · 실행 칩과 연결 칩 분리. 게이트 = workspace 2022 · order-sim 45 · E2E 66/66.

---

## #135 마무리 하베스트 이관분 (project_state.md — R1, 최근 3세션 = #135·#134·#133 유지)

### 한 줄 상태 · 다음 시작점 · 완료 계획 블록 원문

**(이전) #132 — 포트가 도메인이 되었고, 굴려 보자 게이트가 못 보던 셋이 나왔다.** **#132 = B 슬라이스(포트 도메인).** Master 가 이름부터 바로잡았다 — **앵커는 코드가 만든 말이고 현장의 것은 포트**다. 그리고 포트는 **접점 노드를 반드시 갖는다**: 다단 적재 랙의 1층·2층은 x·y 가 같고 route node 는 z 를 갖지 않으므로 **둘 다 같은 노드를 가리킨다**. 그 한 문장이 설계 전부를 정했다 — 라우팅은 여전히 노드로 하고 포트는 *어느 노드인지*만 말하며, 그래서 **주행은 접점 노드로 행위는 포트로** 갈라지고 다단 랙은 **한 번 가서 두 번 받는다**(실환경 실측: `pick 1층 → pick 2층 → drop` 이 **5 태스크, 6이 아니다**). 지도가 포트를 제 좌표로 흩지 않고 **노드에 개수 배지**만 얹는 것도 같은 이유다 — 있지도 않은 자리에 그리지 않는다(Master 승인). **그런데 이 세션의 더 큰 이야기는 세 번의 정정이다.** 작업지시서를 어떻게 다룰지 물으며 *"새 거부 사유를 신설하자"* 를 권장안으로 드렸는데, Master 답은 **"Capability 관점에서 봐야지"** 였고 열어 보니 **`work_instruction_execution` 이 이미 카탈로그에 있었다**(ADR-038, 옆에 휴머노이드·4족·매니퓰레이터까지). 포트를 "앵커"라 부른 것도, *"60초가 어디 사는가"* 라고 물은 것(진짜 질문은 **설정이 어디 저장되는가**)도, 시뮬레이션 작업 도메인을 스스로 제안하지 못한 것도 같은 뿌리다 — **보기 전에 물었다**. Master 총평은 *"상식적인걸 처리 못하고 있어"* 였고, 기록을 대조해 보니 정정의 성격이 **#128 부터 "내가 알 수 없던 것" → "내가 확인할 수 있었던 것"** 으로 옮겨 있었다. 그래서 메모리에 **기준정보와 Capability 는 이미 만들어 둔 판정 기계** 를 등재했다 — 신설을 제안하기 전에 그 둘을 먼저 조회한다. **그리고 실서버를 세우자 게이트가 전량 그린인 채로 셋이 나왔다.** ① **포트 배선이 아예 안 돼 있었다** — 줄 번호를 겨냥한 `sed` 가 256 을 쳤는데 실제 호출은 257 이라 **조용히 아무것도 안 했고**, `cargo check` 는 통과했다: **아무도 안 부르는 공개 메서드는 오류가 아니고**, 단위 테스트는 전부 `WorldContext` 를 직접 만든다. 즉 컴파일·테스트·린트 셋 다 그 배선을 본 적이 없다. 고친 뒤 **기동 배너가 포트 수를 말하게** 했다 — `4 ports`, 0이었으면 1초에 끝났을 일이다. ② **홀로 붙은 `Snap` 이 클릭을 먹고 있었다** — Draw/Modify 없이 붙은 Snap 은 포인터 이벤트를 삼켜 OL 이 `singleclick` 을 **아예 발화하지 않는다**. 포트 도구는 완전히 죽어 있었고 아무 오류도 없었다. `link` 가 이미 제외돼 있던 진짜 이유였는데 주석은 *"필요 없다"* 로만 적혀 있었다 — **음성 대조로 확정했다**(되돌리면 핸들러가 한 번도 안 돈다). ③ **E2E 가 사람보다 빨랐다** — 레이어 카운트는 React 상태라 맵이 그리기 전에 올라가는데 OL 히트테스트는 **렌더된 프레임**을 읽으므로, 테스트가 사람 손으로는 낼 수 없는 속도로 빈 프레임을 찍고 있었다. **셋 다 단위 테스트가 구조적으로 잡을 수 없는 종류였고, 그래서 Master 가 "서버 띄워서 보자"고 한 것이 정확했다.** **마지막으로 Master 가 실화면에서 넷을 지적했다.** 되감기가 **못쓸 수준**이라 하여 재 보니 **351 MB · 8.08초**였고, 프레임 하나 100 KB 중 **오더 66 KB + 미션 21 KB, 로봇은 768 바이트**였다 — *"몇 대 없는데"* 라는 직감이 정확했다(B35). **시안과 너무 다르다**는 지적을 좇아 시안을 받아 보니 **관제가 `AppShell.dc.html` 안에 있었다**(B37) — IA 는 맞고 셸의 실물이 어긋나 있다. **예약 편집이 없다**는 것은 맞고, 그것이 A 슬라이스다. 그리고 CI 를 확인하다 **기본 브랜치에 워크플로 파일이 하나도 없어 ADR-040 의 차단 게이트가 한 번도 돈 적이 없다**는 것을 찾았다(B36) — #128·#129·#130·#131 에 이은 **다섯 번째 변주, 이번엔 게이트가 놓인 브랜치**다.

**✅ #132 완료 — B(포트 도메인) + 실서버 검증.** Master 지시 = ②-b2 잔여 3건 끝내고 실서버 확인. **실사·질의가 순서를 다시 짰다** — ① 예약 편집은 서버 자료구조가 이미 다 있고 막힌 것은 **저장 위치** ② 작업양식 id 참조는 #131 이 적은 것보다 벽이 하나 더(`mission_skeleton` 스텝엔 `target` 이 없고 `OrderStep` 엔 필수 = **파라미터 바인딩 계약**) ③ PackRef 는 `FetchWorkInstructionPack` 이 proto 에 있으나 unimplemented 이고 방향이 ADR-039 push 와 어긋난다. **⚠ Master 정정 4건 중 3건은 리포를 열었으면 나왔다** — `work_instruction_execution` 이 **능력 카탈로그에 이미 있었고**(ADR-038) 나는 새 `RejectionReason` 신설을 권했다 · **포트를 "앵커"라 불렀다**(코드가 만든 이름, Master 는 늘 포트라고 했다 — B24 와 같은 드리프트) · 질문 프레임이 틀렸다(*"60초가 어디 사는가"* → **"시뮬레이터 설정이 어디 저장되는가"**, 답 = 파일 1회 로드) · 시뮬레이션 작업 도메인을 제안하지 못했다. **Master 총평 = *"상식적인걸 처리 못하고 있어"*** — 공통 뿌리는 **보기 전에 물었다**. 〔Master 설계 답 3건〕 **시뮬레이션 작업 도메인 신설**(참조키 = 솔루션. 도메인이 없으면 시뮬레이터와 설정이 1:1 이다 — 미논의 영역, ADR 후보) · **포트는 접점 노드를 반드시 갖는다**(다단 적재 랙의 1층·2층은 x·y 가 같고 노드는 z 를 갖지 않는다 → 두 포트가 한 노드) · **작업지시서는 Capability 로 판정**(휴머노이드·매니퓰레이터 얹은 4족에게만 건넨다). 〔Master 승인 2건〕 순서 **B → A → C** · 포트 2D 표현 = **노드에 개수 배지 + 속성 패널 목록**(좌표를 거짓말하지 않는다). 〔B 구현〕 `Anchor` → **`Port`**(`node_id` **필수** · `level` 로 스택 순서 · `pose` 선택) · **`check_port_node_references`**(없으면 오더 발행 때 `DestinationUnavailable` 로, 원인에서 가장 먼 자리에서 드러난다) · `serde(alias = "anchors")` 로 옛 월드는 **읽되 소리내어 실패**(조용히 비는 것보다 낫다) · 오버레이 422 검증(`node_id` 중복은 **막지 않는다** — 그게 다단 랙이다) · Fleet **`PortMap`** 이 **주행은 접점 노드로, 행위는 포트로** 보낸다 → 다단 랙 = **한 번 주행 + 두 번 적재**(음성 대조 = 맵 없으면 두 번 몰고 간다) · 편집기는 **노드를 눌러** 포트를 쌓고 지도엔 배지만(`PosedCollectionKey` 에서 제외) · **`deleteNodeCommand` 가 포트도 회수**(고아 포트가 남으면 서버 422 로 **편집기가 다시는 저장하지 못한다**) · 어휘 ko·en·zh = 포트/Port/货口. 〔**⚠ 실서버가 결함 3건을 냈다 — 게이트 전량 그린 상태에서**〕 ① **포트 배선이 아예 안 돼 있었다** — 줄 번호 `sed` 가 **256** 을 쳤는데 실제 호출은 **257** 이라 조용히 무동작했고, `cargo check` 는 통과했다(**아무도 안 부르는 공개 메서드**는 오류가 아니고, 단위 테스트는 전부 `WorldContext` 를 직접 만든다). 실환경에서 포트 오더 2건이 `DestinationUnavailable` → 고치고 **기동 배너가 포트 수를 말하게** 했다(`4 ports` — 0이었으면 1초에 끝났다) ② **홀로 붙은 `Snap` 이 클릭을 먹고 있었다** — Draw/Modify 없이 붙으면 포인터 이벤트를 삼켜 OL `singleclick` 이 **아예 발화하지 않는다**(포트 도구가 완전히 죽어 있었다). `link` 가 이미 제외돼 있던 진짜 이유였고 주석은 *"필요 없다"* 로만 적혀 있었다. **음성 대조로 확정** ③ **E2E 가 사람보다 빨랐다** — `nodes-layer-count` 는 React 상태라 맵이 그리기 전에 1이 되는데 OL 히트테스트는 **렌더된 프레임**을 읽는다 → 대기를 늘리는 대신 **맵이 노드를 집을 수 있을 때까지** 기다리게 했다. 딸림 = E2E 시드가 `ports: []` 하드코딩이라 플릿은 포트로 라우팅하는데 콘솔은 그리지도 못했다. **검증** = 예약별 미션 task 수 **모드 A 2 · 회수 라인 5 · 북측 랙 다단 5(6 아님)** · 발행 196 수용 196 **거부 0** · `destination_unavailable` **0** · 브라우저에서 노드 배지 **②** 와 속성 패널 단 목록 육안 확인. 게이트 = clippy 0 · fmt 0 · **workspace 2032** · fleet(serve) **179** · order-sim 45 · vitest **189** · **E2E 66/66**. 상세 = session_2026-08-03_001.md.

**⚠ CI = B36 (Master 판단 대기 — 브랜치 정책).** 9월 리셋 전에 정하면 ADR-040 스케줄 게이트가 처음으로 돈다.

**✅ #130 네 번째 — CI 예산과 flaky 테스트(Master 결정 2건).**

**⚠ 이 프로젝트의 CI 는 공짜가 아니다 — 리포가 비공개다.** GitHub Free 는 사설 저장소에 **월 2,000분**을 주고(Pro/Team 3,000 · Enterprise 50,000), **결제수단이 없으면 소진 즉시 실행이 차단된다**. 소모는 **Linux 1× · Windows 2× · macOS 10×** 이고 **잡마다 분 단위 올림**이다. **8/1~8/2 이틀에 약 1,383분(한도의 69%)을 썼고 남은 것은 ~617분**. 구성이 요점이다 — **macOS 가 51%(700분)** 인데 **벽시계로는 가장 짧은 레그**다. 그리고 **첫 관문에서 죽는 실행도 ~31분을 쓴다**(체크아웃·툴체인·protoc 가 먼저 돌고, 그 대부분이 macOS ×10). **오늘 소모가 뛴 이유 = #128 이 fmt 관문을 고쳐 뒤가 실제로 돌기 시작했기 때문**(실행당 31분 → 50분). *CI 를 되살린 것에 가격표가 붙어 있었다.* 8월에 다시 돌기 시작한 것도 **월 쿼터 리셋**이지 설정 변경이 아니다(Master 관측). **→ Master 결정 2단계.** ⓐ **docs 전용 커밋은 CI 스킵**(`paths-ignore: '**/*.md' · '.cowork/**'`, **push 에만** — PR 은 전량 유지, 크로스 OS 결함은 병합 전에 잡아야 하고 #128 이 그 이유다. 지금은 `.md` 를 읽는 테스트가 없어 안전하고, 생기면 그 패턴을 빼야 한다). ⓑ **더 나아가 CI 는 기본 스킵, 필요할 때만 돈다** — Master: *"TASK 가 끝났거나, 연속된 기능의 마지막 푸시이거나, 또는 네 판단으로 이 푸시에 반드시 CI 가 필요하다고 볼 때만."* **정책 SSOT = `CLAUDE.md` §CI 실행 정책**(6개 조건 — Master 3 + AI 가 더한 3: 크로스 OS 성격 변경 · 의존성/툴체인/워크플로 · **세션 마감 푸시**). 기제 = head 커밋 `[skip ci]`. **함정 3건을 함께 박았다**: `[skip ci]` 는 **head 커밋만** 보므로 *코드 커밋 뒤에 문서 커밋을 얹으면 앞의 코드까지 스킵된다*(오늘 푸시 3건이 전부 그 모양이었다) · **그 푸시의 모든 워크플로**를 끈다(Security 포함 — ADR-040 이 알람을 야간 스케줄에 둔 덕에 성립) · **깜빡하면 CI 가 돈다**(그 방향이 맞다 — 50분은 회수 가능하지만 조용히 안 돈 검사는 #128·#129·#130 이 연속으로 물린 함정이다). 함께 넣은 것 = **`concurrency` + `cancel-in-progress`**(같은 브랜치에 새 푸시가 오면 낡은 실행을 취소 — 오늘 실제로 이미 낡은 커밋에 매트릭스가 끝까지 돌았다) · **`workflow_dispatch`**(푸시 없이 검증할 길).

**✅ flaky 테스트 해소 — 그런데 진짜 문제는 flake 가 아니었다.** `tick_timer_wait_compensates` 가 macOS 공유 러너에서 **벽시계 상한 200ms** 를 넘긴 것이 발단이지만, 들여다보니 **그 테스트는 그린일 때도 아무것도 증명하지 않았다**: 50ms 간격에 10ms 작업이면 *보상 없이 통째로 자도* `>= 45ms` 를 통과한다. **상한은 잡음이고 하한은 공허했다**(같은 세션에 내 `zoneLabels` 프로브에서 잡은 것과 같은 종류). → **`wait` 이 계산과 수면을 같이 하던 것을 갈랐다** — `TickTimer::remaining(elapsed) -> Option<Duration>` 순수 함수(ADR-026 sans-IO 규율) + 결정론 단언 2건(보상 · 오버런 경계) + 벽시계는 *반환하는가* 만 보는 느슨한 가드로 축소. **음성 대조 = 보상을 빼면 2건이 결정론적으로 실패한다**(옛 테스트였다면 통과했을 구현이다). workspace **2020**.

**〔아래는 슬라이스 2 착수 시점의 후보 목록 — 0번은 완료됨〕**

0. **B29 슬라이스 2 — TLS + B30(Fleet gRPC 인증).** 조사 순서상 다음이고 **ADR-029 의 미명시 전제**이기도 하다(평문 위의 Bearer 토큰). **⚠ 착수 전 결정 6건** = 종단 TLS vs 프록시 위임 · 현장망 인증서 공급·회전 · 서버 간 mTLS · 개발환경 평문 허용 범위(feature 로 불가능하게 할지) · MQTT/VDA5050 TLS · 리다이렉트·HSTS. **B23**(JWT 검증 3중복)도 토큰을 쓰기로 하면 같이 도래한다.

**〔#128 이 남긴 후보 셋 — 유효〕**

1. **②-b2 잔여** — `StreamOrderStatus`(+B25 `linked_mission_ids` 반쪽 계약) · 제어 API(생기는 순간 **IA-Q9** 도래) · `PackRef` 스텝(모드 C 나머지 절반) · **작업양식 id 참조**(B12 가 열었다 — 다만 `job_templates` 는 Solution DB 이고 Fleet 은 Solution 의존이 0이라 **어느 scope 로 나를지가 먼저**).
2. **B28 — 동적 로봇 편입.** 규모가 가장 크다(매퍼 구조 변경 동반: 지금은 한 태스크 = 한 order 라 로봇이 한 다리만 확약받는다). **⚠ 착수 전 Master 판단 필요** = 위임된 로봇이 들고 있던 **오더·미션 처리**(미계획).
3. **B12 잔여 scope** — `world`(플릿이 파일을 그만 읽을 때. **streaming + `APPLY_QUIESCE` 가 한 몸**) · `equipments`(플릿에 설비 개념 신설) · `policy`. 셋 다 **소비자가 트리거**라 지금 만들면 아무도 안 채우는 계약이 된다.

**〔완료됨 — 아래는 #127 이 수행한 계획〕 ~~TASK-066 슬라이스 ②-b2 — 발행 모드와 제어~~** ②-b1 완료(#125: 거부 7종·취소 2종, ADR-034) · **항목 0 완료(#126: 엑스트라 관통, ADR-036)**. 남은 것:

0. ~~**오더 엑스트라 데이터**~~ **완료(#126, ADR-036)** — `reserved 7` + **`string extra_json = 8`** 한 덩어리로 받아 `OrderSpec` 에 살고, **모든 태스크**의 `parameters["host_extra"]`(예약 단일 키 — 평탄 병합이면 상위의 `target_x` 가 주행 목표를 덮는다)로 로봇까지 간다. `Struct` 기각 이유가 결정의 핵심 = **모든 수가 `double`** 이라 lot id 급 정수가 손상된다(*불투명하게 나르겠다면서 값을 왜곡하는 표현*은 약속이 성립하지 않는다). **`Eq` 를 잃었다**(`Value` 는 `Eq` 아님 — #125 의 `Copy` 건과 달리 이번엔 사실). 실환경 관통 확인. **남은 한 홉 = VDA5050 순수 이송**(액션이 없어 파라미터를 걸 자리가 없다 — 아래 1번이 만든다, 핀 테스트로 고정).
1. ~~**발행 모드 B/C**~~ **절반 완료(#126, ADR-037)** — **가변 길이 시퀀스가 섰다**: `OrderSpec.steps`(비면 모드 A = `[Move(origin), Move(destination)]` 기본값, 분기 아님) · 한 스텝 = **이동(필요할 때) + 행위(있을 때)** · **같은 노드 연속이면 이동 생략**(연속 적재 = 두 번 받되 두 번 가지 않는다) · 어휘 = VDA5050 액션명 `navigate`/`pick`/`drop` · proto `steps` + gRPC + order-sim 예약 `steps` 관통. **남은 것 = 작업양식 id 참조**(기준정보 조회 — `job_templates` 는 Solution DB 이고 Fleet 은 Solution 의존이 0이라 **B12 라이프사이클 뒤에 있다**) · `PackRef` 스텝(모드 C 나머지 절반). 〔원문〕 `JobTemplate` 실행계 배선 신설. **어휘는 「작업양식」으로 확정**(B24 해소, #125). ⚠ **2구간 고정이 실패 패턴을 못 담는다** — 반도체 라인은 **다중 집하**(A 에서 하나, B 에서 하나)에 **연속 적재**(설비가 한 번에 둘을 준다)까지 오고, 그 구성을 **상위가 내려줄 수도** 있다(Master #125). 시퀀스는 **가변 길이 + 임의 순서**여야 한다.
2. **`StreamOrderStatus`** — 지금은 `GetOrderStatus` 폴링(회전 커서). 밀어 주면 커서가 필요 없어진다. **이월 B25 도 같은 자리** — `linked_mission_ids` 가 빈 벡터로 나가고 있다.
3. **제어 API**(시작/정지·예약 편집·**지목형 취소**) — 생기는 순간 **IA-Q9**(order-sim 이 역할을 안 본다)가 즉시 도래한다. 확률 취소(배경 소음)는 ②-b1 에 섰으므로, 남은 것은 *"그 순간 그 오더"* 를 재현 가능하게 누르는 쪽이다.

**〔완료됨 — ②-b1(#125)〕** ~~`OrderState{Rejected, Cancelled}` + ADR~~ → **ADR-034**(사유는 `Order` 필드 + 전용 이벤트. 계획서의 *"enum 이면 `Copy` 가 깨진다"* 전제는 부정확했고, 실제 기준은 평탄화 경로 수와 **누적 집계를 링에 묶지 않는 것**) · ~~거부 7종·취소 2종 + 대조 행 + 사유별 분포~~ → 전부 실데이터.

**〔완료됨 — 아래는 #124 착수 시점의 계획〕 ~~TASK-066 슬라이스 ② — 시뮬레이션 IA 4섹션 + 오더 시뮬레이션 뷰~~** **시안 확정 완료(#123, Master)** — `OrderSimulation.dc.html` 최종본이 브리프 요구를 전건 반영했고, 구현은 시안 원문 기준(브리프는 *왜*의 기록). 범위 = IA 4섹션(운영 / 솔루션 / **시뮬레이션** / 기준정보) · 발행 모드 B(`JobTemplate`)·C(지시서) · `OrderState{Rejected, Cancelled}` + 거부 7종·취소 2종 옵션 · 대조 모니터링(`StreamOrderStatus`) · **예약 목록·최근 발행 목록**(v1 에 없던 두 표면).

**착수 시 확인 2건**: ⓐ `RejectionReason` 을 enum 으로 두면 `OrderState` 의 `Copy` 가 깨진다 → 사유를 `Order` 필드나 이벤트로 나를지 결정 ⓑ `JobTemplate` 은 기준정보엔 있고 실행계가 소비하지 않는다 — 모드 B 가 그 배선을 신설한다.

**〔완료됨 — 아래는 #123 이 수행한 원래 계획〕 ~~host-sim 슬라이스 ① — 서버 관통~~** #122 후반 시뮬레이터 재논의에서 **계획이 확정**됐다(Master: *"추천대로 할 거고, 착수는 다음 세션에서"*). 논의 전문 = session_2026-08-01_002.md §시뮬레이터 재논의.

**⚠️ 정정(#122 후반)**: 이 문서가 직전까지 *"시뮬레이터 축이 열리면 오더 축이 자동으로 열린다"* 고 적었으나 **틀렸다**. 오더를 만드는 것은 로봇 시뮬이 아니라 **host-sim(TASK-066 · MS-008 · `HostInterfacePort`)** 이다(`OrderSource` 가 `Mes/Wms/HostSimulator` 인 이유). #121·#122 의 `*` 두 건은 원인이 **하나가 아니라 둘**이다 — 오더 축은 MS-008, 알람 발행자(B20)는 MS-006. ADR-017 이 *"서로 다른 두 관심사를 'sim' 한 단어로 뭉뚱그린 것"* 을 근본 원인으로 지목했는데 같은 함정에 빠졌던 것.

**〔확정된 계획〕**

**① 오더가 흐른다 (서버 관통) — 시안 없이 착수 가능, 다음 세션은 여기부터**
`HostInterfacePort`(발행 + 상태 보고, ADR-006 §1.7 이 표로만 적어 둔 것을 코드로) · **Order Manager → `Vec<Mission>`**(발행 모드 A 순수 이송만) · `FleetUpdate.orders` · **관제 화면 `*` 제거** · host-sim 최소(주기 발행) · `OrderReceived`/`OrderCompleted` 실발행. **ADR 1건 동반** — `OrderState` 상태머신 변경은 나중에 반드시 "왜"를 묻는 종류. 기존 화면이라 IA 불요.

**② 시뮬레이션 섹션 + 옵션 — 시안 도착 후**
**IA 4섹션**(운영 / 솔루션 / **시뮬레이션** / 기준정보, 하위 호스트·로봇, RBAC = Engineer/Developer 축) · 호스트 시뮬 뷰(발행 모드 A/B/C · 거부 7종 · 취소 2종 주입) · **대조 모니터링** · `OrderState` 확장(`Rejected`+사유 / `Cancelled`).

**③ 기한과 실패**
페이로드 기준정보에 **최대 노출 시간**(냉동식품·웨이퍼 — Master 예시) · `DeadlineExceeded` · 실패 보고에 **페이로드 위치 + 초과량**(폐기 판단 재료, 판단 자체는 host 몫) · `OrderFailed` → Alarm → 관제 → **사람 개입**. **B20 의 첫 실발행자가 여기서 나오고 #122 알람 스트립이 실데이터를 받는다.**

**④ 재연결 동기화** (Master 요구 ④)
`InitFleet` 식별 연속성 → 최소 영속(오더↔미션↔로봇 매핑) → **로봇 state 기반 복구**(죽은 건 Fleet 뿐, 로봇이 진실을 들고 있다 — VDA5050 모델) → host 재조정. **복수 라이브가 딸려 열린다.** ADR 후보: *"Fleet 은 어디까지 기억하고 무엇을 로봇에게 되묻는가"*.

**〔다른 후보〕** **B15**(고급 traffic + 재계획 — 도래 신호 기록됨, 포트 계약 확장 = ADR 후보, 착수 전 결정 4건. **오더 축이 서면 경합 부하가 생겨 전제가 충족된다**) · 로봇 시뮬(MS-006 — stub 이 아직 굴러가므로 급하지 않고 첫 실어댑터 B2 와 묶는 편이 낭비가 적다) · B11 잔여(WebRTC).

③ ~~**Master 사후 확인 잔여 1건**(#118 ③ 밀크런 링 구조)~~ **종결(#125, Master)** — *"창고 양문 링이 괜찮니 아니니 신경 안 써도 된다"*. 관제 테스트용 **레퍼런스 맵은 제품이 완성도를 갖춘 뒤 Master 가 직접 작성**한다. 데모 월드의 기하는 그때까지 임시물이므로 확인 대상이 아니다.

**푸시 상태 — #124 전량 푸시 완료**(`4d4c3a0..1012803`, 커밋 9건, 작업 트리 clean). 〔이전〕 **#119 전량 푸시 완료**(커밋 14건: `1092e44` #118 소급 마감 … `758d0b4` Redis 재접속 + 마감 docs). 〔이전〕 **#112 전량 푸시 완료**(#113 세션 시작 시 실측 정정: 작업 트리 clean, `origin/develop` HEAD = `96e21ed`). 이전 표기("A7 분 미푸시")는 마감 직후 기준이라 stale 이었다.

## #135 마무리 하베스트 이관분 (my_state.md)

### my_state 밀스톤 셀 #134 원문

| 활성 Milestone | **MS-008 — In Progress** (MS-007 병행) — **#134**: **TASK-157 되감기 재생기 전 슬라이스 완주 — ADR-042 Accepted · B35 종결**. 착수 직후 **계획서 진단 정정**(실측 220건 = live 적체 200 + 종결 20 캡 — 두 상수의 합, "종결 재방송" 아님) → ⓪ 다이어트 보류·**B38 분리**. **Master 피드백 3연속 → 전달 순서 교정**(구조 그림 먼저 — 메모리 `structure-before-details`). 〔구현〕 ① `recorder.rs`(MCAP 세그먼트 · 5분 회전 = summary 후 rename · 24h 보존 · 크래시 입양 · 논블로킹 · 배너) ② `replay.rs`(manifest 풋터-스캔 · **run 그룹** = sim 역행 경계 · 청크 시킹 · 라이브 꼬리 이음 · `truncated` 선언 · gzip/zstd 전송 협상) ③ 클라 재생기(manifest 한 장 진입 · 창 버퍼 + 프리페치 · **구 `/rewind` 계약 소멸 404 가드** · MAXLEN 세그먼트 기준 · `REWIND_WINDOW_MIN` 기동 거부). 〔수락 실측 — 실스택 브라우저〕 진입 **114 ms**(종전 8,080) · 전송 **278 KB**(종전 351 MB) · 스크럽 = 창 1회 · **~1.3 MB/h** · **Foxglove 육안 ✅**(Master). 기술문서 = `docs/research/realtime_replay_architecture.md`(#134 재작성 — 구조·구현·검증). 게이트 = fleet(serve) **193**/0 · clippy 0 · vitest **192** · eslint 0 err · **E2E 66/66** · 커밋 8건. **다음(#135) = TASK-158**(시뮬레이션 작업 도메인, ADR-043 · 슬라이스 ⓪ 계약 실사부터) **또는 Master 지시 · B36 판단 대기**. 〔직전 #133〕 5건 처리(C 슬라이스 · 관제 소소 · B35→ADR-042 계획 · B37 셸 절반 · A→ADR-043+TASK-158) + CI 정산(쿼터 소진 → 9/1 까지 전 푸시 `[skip ci]`). 〔직전 #132〕 B 슬라이스(포트 도메인) + 실서버 검증 — 포트는 접점 노드 필수 · Master 정정 4건 · 실서버가 결함 3건 적발. 〔#131 이하〕 → [state_archive.md](../../../06_evolution/state_archive.md) `#134 마무리 하베스트 이관분` (R1) |

### my_state 세션 Intent #132 행 원문

| **#132** | 2026-08-03 | **B 슬라이스 — 포트 도메인 + 실서버 검증** — 브리핑 → Master 지시(②-b2 잔여 3건 + 실서버 확인) → 착수 실사(세 항목의 벽) → **Master 정정 4건**(그중 3건은 리포를 열었으면 나왔다 — `work_instruction_execution` 이 카탈로그에 이미 있었다 · 포트를 "앵커"라 부름 · 질문 프레임) → **Master 설계 답 3건**(시뮬레이션 작업 도메인 · 포트는 접점 노드 필수 · 작업지시서는 Capability) → **승인**(B→A→C, 배지+속성 목록) → B 구현(world·solution·fleet·client) → **실서버 3프로세스가 결함 3건 적발**(배선 누락 · Snap 이 클릭 먹음 · E2E 가 렌더 전 클릭) → 브라우저 육안 확인 → **Master 실화면 지적 4건 접수**(되감기 351 MB · 시안 불일치 · 예약 편집 부재 · CI 브랜치) | probe-world 5 + solution 5 + fleet 5 + client 12 + locales 6 + e2e 3 + deploy 2 + .cowork(이월 B35·B36·B37) + `docs/security/` 이동 | **Done** — clippy 0 · **workspace 2032** · fleet(serve) **179** · vitest **189** · **E2E 66/66** · 실환경 관통 · 커밋 9건 |

### my_state 최근 결정 메모 #124·#123 원문

- **#124 (2026-08-01)**: **슬라이스 ②-a — 시뮬레이션이 IA 의 네 번째 섹션이 됐다(커밋 9건 푸시).** **교훈 5건**: ① **"만드는 사람은 있는데 읽을 길이 없다"** — #122·#123 이 두 번 본 패턴의 **거울상**. order-sim 은 헤드리스 CLI 라 예약·발행 기록·대조를 밖에서 읽을 방법이 없었고, 브리프가 *"슬라이스 ① 실데이터"* 라고 적은 것은 낙관이었다. 규칙 갱신 = 새 화면 전에 그 축의 **발행자와 소비 경로를 함께 센다** ② **표시 창은 표시만 한다**(KB #49) — 저널에 표시 링·대조 카운터·재조정 대상 셋이 살았는데 경계가 있어야 하는 건 첫 번째뿐이다. **한 세션에 두 번 걸렸다**: 카운터는 착수 시 분리했으면서 재조정 집합은 그대로 뒀고 **자체 리뷰가 반쪽을 잡았다**. 실환경 증명 = 링 초과 후 `완료 10건` 인데 링에 보이는 완료 행 **0건** ③ **"앞에서 N개"는 앞이 안 끝날 때 굶는다**(KB #50) — 그리고 **하필 그 상태가 화면이 가장 최신이어야 할 때**다(밀린 큐를 보려고 여는 화면인데 밀렸다는 이유로 갱신이 멈춘다) ④ **양성 대조 없는 부재 단언은 영원히 통과한다**(함정 #30) — 접기 E2E 가 존재하지 않는 클래스를 스코프로 잡고 `toHaveCount(0)` 을 단언해 왔다. 실패할 수 없는 테스트였고, 신규 테스트가 같은 스코프를 쓰다 실패하면서 드러났다. 함정 #27 과 같은 뿌리 — **로케이터가 무엇을 잡았는지 아무도 확인하지 않았다** ⑤ **비활성 버튼도 약속이다** — 제어 표면(시작/정지·예약 편집·주입)은 계약이 없어 자리조차 잡지 않았다. `*` 관용구는 **값**에 쓰는 것이지 **행동**에 쓰는 것이 아니다. **부수**: 시안이 요구보다 앞서 있었다(4섹션·role 프롭 이미 구현) — 브리프를 실측에 맞춰 좁히는 편이 새로 쓰는 것보다 정확했다.

- **#123 (2026-08-01)**: **오더 축 관통(슬라이스 ①) + 오더 시뮬레이션 시안 확정(커밋 9건).** **교훈 5건**: ① **"타입은 있는데 만드는 사람이 없다"에 만드는 사람을 붙였다** — #121·#122 가 두 번 본 그 패턴의 첫 해소. 새 화면을 붙이기 전에 **그 축의 발행자를 먼저 센다**는 규칙이 이번엔 착수 순서를 정했다 ② **상위가 하위의 답을 정하면 대역이 거짓이 된다**(KB #47, Master 질의) — 오더 시뮬의 "거부 8 %" 다이얼은 거부 7종이 전부 **Fleet 판정**이라 성립하지 않았고, **브리프가 v1 에서 의심 없이 물려받은** 것이었다. 판별 질문 = *이 스위치가 만드는 것은 내가 저지르는 일인가, 상대가 나에게 하는 일인가* ③ **경계 있는 스트림을 앞에서 자르면 "없다"가 아니라 "아직 아니다"를 본다**(KB #48) — `/rewind?limit=400` 이 오더 발행 **이전** 구간만 읽어 인테이크 실패로 판정할 뻔했다. limit 을 키우는 것은 해답이 아니다 ④ **AI 가 설정 축을 늘리는 쪽으로 기운다**(KB 함정 #28) — 한 세션에 제안이 **세 번** 접혔고(스코프 셀렉터 · 예약별 오버라이드 · 화면 설명 문구) 셋 다 같은 방향이었다. KB #46 이 이미 판별을 준다 ⑤ **시안에 "여기 없는 것"을 그리면 없는 것이 화면의 일부가 된다**(KB 함정 #29, Master 지적) — 구현이 걸러 주길 기대하면 안 된다. #121 이 보여 줬듯 **구현은 시안을 근거로 삼는다**. **부수 발견**: 관제의 배속(되감기 재생)과 시뮬의 배속(sim clock)이 **한 단어로 불리고 있었다** — ADR-017 이 경계한 함정의 세 번째 사례(→ 이월 B22).

---

## 이관분 (#136 정리, 2026-08-05)

> R1 하베스트 — `project_state.md` 본문은 최근 3세션(#136·#135·#134)만 유지하고 초과분을 원문 그대로 옮겼다.

### project_state.md — 한 줄 상태 (#113~#091, 원문 보존)

**(이전) #113** = **이월 A3 · A8 · A4-b 해소 + ADR-031 신설**(커밋 9건 푸시). 세션의 방향을 세 번 바꾼 것은 전부 Master 쪽이었다 — A3 의 해법(강제 삭제 API), 함정 제거 방식(바이너리 이름 분리), 그리고 ADR-027 의 저장 키 결함. 공통점은 **AI 가 문제를 다루려 한 자리에서 Master 는 문제를 없앴다**는 것이다. 〔A3〕 해법은 AI 원안(DB 격리)도 두 번째 안(고정 시드)도 아닌 **테스트 전용 강제 삭제 API**(Master 제안)였다. 누적은 게으름이 아니라 **구조**였기 때문이다 — 논리삭제·단일 라이브 보호·라벨 `RESTRICT`·승인 팩 불변, 네 규칙 다 운영에서 옳고 공개 API 로는 우회할 수 없다. 그래서 제품 규칙은 그대로 두고 **테스트에만 뒷문**을 냈다. 그 뒷문이 출하되지 않는다는 보장은 주석이 아니라 **cargo feature** 다 — 꺼지면 코드가 바이너리에 없고, 기본 빌드에서 404 를 단언하는 테스트가 그걸 지킨다. 폭발 반경은 **소유 경계**에서 끊었다(형제 행 불가침, 막히면 409 로 이름을 댄다). 판정은 문서가 아니라 숫자였다 — **전체 E2E 전후 16개 테이블 delta 0**. 그 숫자가 내 범위 산정을 세 번 고쳤다(3개인 줄 알았던 누수 spec 이 7개). **다음(#114) = A8 / A4 / A6 / A9 — Master 지시 대기.**

**(이전) #112** = **이월 A2 + A7 해소**. 〔A7 — ADR-030〕 조직을 **라벨로 확정**하고 현장 데이터 8종에 스레딩했다. #094 가 "소비처 없음"으로 미뤘던 판단은 그때 옳았고, 아홉 화면이 조직별 조회를 요구하면서 트리거가 도래했다. 스레딩 대상은 목록이 아니라 **원칙**으로 갈랐다 — *현장·고객의 것인가, 벤더 카탈로그인가* — 그래서 로봇·페이로드는 **개체에만** 붙는다. 지울 수 없는 라벨에는 갈 곳(비활성)을 주고, 삭제 거부는 **무엇이 몇 건 막고 있는지**를 화면에 적는다. `domain_model` 이 홀로 어긋난 채 남아 있던 스레딩 서술도 실제 형상에 맞췄다. 〔A2 — ADR-029〕 브라우저 WS 는 헤더를 못 실으니 토큰을 **서브프로토콜**에 태웠고(쿼리스트링은 액세스 로그에 영구 보존된다), Fleet 은 발급자가 아니라 Solution 의 HS256 토큰을 **검증만** 하며, 검증할 수 없으면 **아예 기동하지 않는다**. 인증은 핸드셰이크에서 끝나지 않는다 — 서버가 `exp` 에 **4401** 로 닫고 클라가 재발급·재연결해야, 15분 토큰 위에서 몇 시간 켜 두는 관제 화면이 스스로 복구된다. **콘솔 E2E 가 `/ws` 를 가로채므로 브라우저 테스트는 이 경로에 닿지 않는다** — 그래서 실 TCP + 실 WS 클라 테스트를 서버 쪽에 세우고, 그 위에 **실서버 5경로**와 **TTL 30초 만료 재연결**을 눈으로 굴렸다. **다음(#113) = A7 org 도메인 / A3 테스트 DB 격리 / A8 계약 갭 — Master 지시 대기.**

**(이전) #111** = **A1 종결** — 기준정보 **9뷰 전부** 2단 마스터-디테일 + 솔루션·편집기 세부 대조. 시안이 답을 갖고 있었다: 아홉 장 모두 좌 452 px 2단이라 **A/B 아키타입은 배치가 아니라 인스턴스 tier 유무**였다. 우측 본문에서 실제로 값을 하는 것들(RBAC 격자·버전 계열·스텝 체인·핀한 솔루션)은 **전부 기존 계약의 파생으로 채워졌다** — 서버 변경 0. 반대로 시안이 계약보다 앞선 자리는 **빈칸 대신 사유를 적었다**. 대조가 실결함 6건과 **시안 오류 2건**(Live 배경 업데이트 = ADR-020 위반 · org 참조 스레딩 = #094 결정 위반)을 드러냈다. org 는 Master 지시로 **도메인 재정의와 함께 뒤로**(신규 A7). 검증 = vitest 123 · **E2E 40/40**(+7 — 배치를 기하로 고정하는 `master-layout.spec.ts`). **다음(#112) = A2 `/ws` 인증 판단 대기.**

**(이전) #110** = **A1 시안↔실화면 동기화 착수**(공통 프레임 · 관제 · 기준정보 Pattern B 2뷰). 대조를 **문서가 아니라 실행**으로 했더니 #109 가 남긴 미구현 목록부터 틀렸고(미니맵 드래그는 이미 동작), 목록에 없던 **실결함 3건**이 드러났다 — Fleet WS 가 클라 Close 를 안 읽어 소켓이 안 닫히고, 초기 뷰가 현장을 못 담아 원점 로봇이 화면 밖이며, **맵 재생성 시 스타일·피처가 유실돼 존·경로·로봇이 통째로 안 그려지고 있었다**. 셋 다 지도는 멀쩡히 그려져 증상이 조용했다. 다음(#111) = **3택**(기준정보 7뷰 확산 / 솔루션·편집기 세부 대조 / A2 `/ws` 인증).

**(이전) #109** = **TASK-060 관제 상세 tracer**. Fleet WS 가 **위치만 나르던 계약을 상태·이벤트·미션까지** 싣도록 확장(로스터 판정은 서버 단일 권위) · **B3 해소**(serial 조인) · 관제 맵을 **편집기 캔버스 공용**으로 돌려 실배경·오버레이 위에 로봇을 얹음(구 2D 렌더러 폐지) · 운영현황 통합 패널 · **공통 빈 상태 표면**(Master 지시, 기준정보 11뷰 일괄). **클라 타입체크 게이트가 증분 캐시로 통과 중이던 것을 적발**해 사전 결함 2건 수정. 다음(#110) = **`/ws` 인증**(Master 확정 지시).

**(이전) #108** = **갭 청산 + 스트림 B 심화 전건(D1~D4)**. 프레임워크 **v1.3.0 발행**(F-11·F-12 — 이번 세션이 F-11 을 자기 자신에게 먼저 적용해 소비자 목록을 착수 전 선언하고 종단으로 확인) · 발행이 **202 + 작업 리소스**로(판정 가능한 것은 요청 안, 비싼 것만 작업) · **자산 위생**(janitor·회수·삭제 가드) · **Layout Integrity = 강한 연결성 실검사 + 실패 사유 기록** · **PNG 래스터 소스** 편입. 다음(#109) = **2택(솔루션 그룹 / 관제 상세)**.

**(이전) #107** = **TASK-059B 스트림 B 배경 파이프라인 tracer** — DXF 업로드→레이어 매핑→CRS→타일 발행→편집기 실배경까지 종단 관통. **ADR-028**(파싱·렌더·해시 전부 서버 / 파일시스템 자산 / `MapVersion` 실체화)로 **OQ-UI-001 Closed** + 문서 간 상충(tech_stack WASM vs ui_spec 서버) 종결. 클라 `DEFAULT_SITE_EXTENT` 800×600m 고정 해소(임포트 전 폴백으로만 잔존). **실행이 적발한 결함 2건**(해시 유일성 범위·clone 오버레이 미복사) 수정. **다음(#108) = 2택(솔루션 그룹 / 관제 상세) + 스트림 B 심화 중 지시.**

**(이전) #106** = **이월 백로그 A1~A4 전건 청산 + Docker 방침 교정 + 프레임 정합 설계 확정** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증 · A4 기록 문구 정리(추적 33건→0) · **ADR-027+TASK-156** 로봇↔CAD 프레임 정합(SE(2) 강체변환, MS-012) 신설. Docker/DB는 이제 AI 직접 실행(VSCode 확장·#104 교정). **잔여 이월 = §이월 백로그 표(상시 휴대) 참조** — 트리거 대기 B1~B6 · 저심각 C1~C3 · 신규 TASK-156. **#107 = 스트림 B / 솔루션 그룹 / 관제 상세 3택 — 셋 다 게이트 없음**.

**(이력) #091 = Fable 5 아키텍트 종합 리뷰 세션**(Master 지시, 코드 변경 0). 평가 축 = SDK 확장성·알고리즘/로봇 모델 제작·진행 적절성, **기준 = "계획 등재분은 OK"**(Master). 판정: 미완성분 대부분이 등재된 마일스톤의 미도래분 — 계획과 코드가 정합. **계획 밖 갭 2건만 잔존 → 등재**: ① TASK-152 ports API 표면 경화(#[non_exhaustive] 부재·에러 6갈래·알고리즘 포트 무오류 설계·subscribe 계약 — ADR-019 "ports=semver 안정" 이행 장치, 트리거=첫 실어댑터 전) ② TASK-153 Fleet 실시간 계약화(`FleetUpdate` openapi 밖+WS 무검증 캐스트+proto 미소비+`/fleet?robot=` 죽은 딥링크, 트리거=관제 상세 전). **문서 정정 4건**: domain_model v1.3(§1 구 트리 잔재→ADR-016 실측) · ADR-019/가이드 Profile B·D stale · tech_stack MQTT 미도입 표기 · MS-002 범위 주기. KB #13(YAGNI 예외=API 형태 속성). **트리거 알림**: TASK-138·139 착수 시점 도래 중(신규 결정 불요). 직전 #090 = TASK-058D Done(Pattern B 2종, Sage 9건 반영, 클라 67·E2E 8/8). **다음 = TASK-151 → 058E**(변동 없음). 과거 서사는 [state_archive.md](state_archive.md).

### project_state.md — 다음 시작점 ✅#133 완료 블록 (원문 보존)

**✅ #133 완료 — 5건 처리 + CI 정산.** ① C 슬라이스 구현(`work_instruction` 스텝 + 판정 한 줄, ADR-037 Amendment) ② 관제 소소 2건 해소 + 3-3 계약 부재 확정(B11 자리) ③ B35 = **ADR-042(Proposed)+TASK-157** 계획화(Master 재정의 — 재생기 전환·MCAP. 조사 기록 = `docs/research/realtime_replay_architecture.md`) ④ B37 셸 절반 구현(Pretendard 실로드 · 상태바 · 검색 드롭다운, E2E 66/66 — 잔여는 B11 자리) ⑤ A 슬라이스 = **ADR-043(Proposed)+TASK-158** 계획화(B33 ⓐ 동반 종결 경로) ⑥ CI 실패 = fmt 확정·치료(`caf0c53`) + **쿼터 소진 대응**(9/1 까지 전 푸시 `[skip ci]` · 로컬 게이트 대체). 상세 = session_2026-08-04_001.md.

### project_state.md — 활성 Task 요약, Done/Cancelled 행 11건 (원문 보존)

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-141** | **design_decisions §1~13 캐노니컬 반영 (ia_map/ui_spec/domain_model)** | Master + Lux | **Done (#087)** | 2026-07-14 | 완료 — ia_map v1.0 신설(3섹션 IA+RBAC+데이터소스+패턴 매핑) · ui_spec v2.0(§2 IA·§3.1 기준정보 패턴+배포 하이브리드·§3.1.5 비교 이동·§3.2 관제 개편·§3.5 규칙 신설·§4 편집기) · domain_model v1.2(Map/Overlay/RunBundle 핀 통일·Organization·JobTemplate·OrderPattern 소유 이관·StepKind·MissionGroup) · adr_registry 020/021/022 반영 표기. 데이터모델 상세 이월(OQ-DM-008/009) |
| **TASK-058A** | **공통 CRUD 프레임 + 기준정보 셸** | Lux | **Review — #087 구현 완료, Sage 리뷰 대기** | 2026-07-14 | 완료 범위 = ⓪ JIT 시안 2장 리뷰 클린 ① 서버 페이지네이션 계약(11종)+ETag/If-Match(412)+**스키마 우선 코드젠**(openapi.json→generated.ts) ② `useCrudResource` ③ `CrudFormDialog`+`ConfirmDeleteDialog`(+스토리) ④ CrudTable 서버 정렬/페이징 ⑤ 3섹션 셸+`/master/*` 확정(IA-Q4)+`solution` i18n+**장비 레퍼런스 뷰**. 검증 = 실DB 47 tests·클라 build/lint/vitest 50 그린. 이월 = 브라우저 E2E(058B에서)·계보 패널 구현·JSON 동적 폼(058C) |
| **TASK-058B** | **사용자 관리 뷰 + 실서버 E2E** | Lux | **Done (#088, Sage Review 반영)** | 2026-07-15 | UsersView + `users:manage`(IA-Q1 해소) + useCrudEditDialog 추출 + Playwright E2E 3종 신설 + 부트스트랩 admin/admin·예약 사용자명(Master 지시). 리뷰 10건 전건 반영. 서버 56·클라 52·E2E 3/3 그린 |
| **TASK-058C** | **장비 확장·SW 패키지 뷰** | Lux | **Done (#089, Sage Review 반영)** | 2026-07-15 | 시안 J3/J4 리뷰 클린 → 장비 동적 폼(schemaSpec+SchemaFields, 서버 스키마 유래) + SW 업로드(multipart+Ed25519 검증 표시) + patchFilter/그리드/디바운스 훅 추출 + E2E 3종 신설(픽스처 키 실서명 포함). Sage 10건 확정·8건 반영(스키마 레이스·타입 원문 유지·422 구분 등). 서버 58·클라 59·E2E 6/6 그린 |
| **TASK-058D** | **로봇·페이로드 뷰 (Pattern B)** | Lux | **Done (#090, Sage Review 반영)** | 2026-07-15 | Pattern B 마스터-디테일 2종 신설(순수 클라·서버 변경 0) — RobotsView/RobotInstancePanel · PayloadsView/PayloadInstancePanel · CrudTable 행선택 확장 · InstanceRuntimeLink. JIT=스펙+토큰. **Sage 9건 전건 반영**(능력 비문자열 보존·max_usage int32·stopPropagation·중복제거·추적off 경고 등). 클라 67·E2E 8/8 그린. 이월=seed_pose 서버필드(Forge)·override 동적폼·레이아웃 공통화 |
| TASK-058E | 솔루션 라이프사이클 | Lux | **Planned — 058E가 #091 후보** | 2026-07-15 | 솔루션 목록/상세(구성·로봇배정·정책·실행이력 탭)·Promotion Gate(Layout Integrity)·복사(clone). VersionLineagePanel=J2 시안 구현. ADR-020 핀 통일. 상세 = `task_registry.md` |
| **TASK-136** | **Solution 서버 users + auth (MS-003 갭 클로저)** | Forge | **Done (#077, Sage Review Pass)** | 2026-07-02 | users CRUD + JWT auth 구현 + 클라 실 로그인 교체. Sage /code-review high(9 findings) 반영. 실 DB 34 tests·클라 그린·스모크 통과. commit `0f751a6`/`76f16ae`/`98f6a01` pushed. WI packs=TASK-137 후속 |
| **TASK-051** | **Fleet Server E2E 테스트** | Sage | **Done (#073, Review Pass)** | 2026-06-30 | `servers/fleet/tests/e2e.rs` 10종(sync 5 + async 5) 양 런타임 검증 — 충전 사이클·미션·zone 경합·취소. **→ MS-005 MVP 9/9 종결.** |
| **TASK-104** | **ChargerPort + 충전 스케줄링 (Fleet 배정→충전→복귀)** | Forge | **Done (Part A/B/C/D, #072)** | 2026-06-30 | 종결 — Part D FleetCore 전용 에너지 정책(charger 레지스트리+ChargeAssignment 상태머신, sim charge, 커널 ChargingStarted/Completed). RSK-010·012 Closed. 실드라이버(FINETECH/In2Power)는 후속 |
| **TASK-128** | **Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)** | Master + Forge + Sage | **Done (#062, Review Pass)** | 2026-06-15 | 종결 — ADR-016 룰북 + robot 슬라이스 검증 + ADR-001/004/006/013 hard reset + 6 ports 이주 + plugins 3종 + fleet-interface rename + 보류 milestone 문서 정합화. 잔여 22 크레이트 이주는 E2 Strangler Fig per-MS |
| TASK-127A | 긴급 스프린트 — Deferred Decision Audit | Forge + Sage | Done (2026-04-25 #058) | 2026-04-25 | 산출물 보존 (`deferred_decisions_inventory.md`, 6 entries). TASK-128 룰북 결정 시 재참고 |
| TASK-127B | 긴급 스프린트 — Deferred Decision Resolution | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | B0/B1/B4 산출물 보존 (Rule 1+2, TASK-081D stale 정리, slot_common 메모리). B2/B3/B5 미실행. 룰북 확정 후 재흡수 |
| TASK-127C | 긴급 스프린트 — Device Crate Architecture Hard Reset | Forge + Sage | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 4단 동치 예외 정책 (probe-device 12 port) 자체가 룰북 결정 항목 |
| TASK-127D | 긴급 스프린트 마무리 — TASK-086 DeviceFactory | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의 |

### my_state.md — 오늘의 세션 Intent, #133 (원문 보존)

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#133** | 2026-08-04 | **5건 처리(승인 순서 5→3→2→1→4) + CI 정산** — 브리핑 → Master 순서 승인 → C 슬라이스 구현(`work_instruction` 스텝+판정 한 줄, 음성 대조, ADR-037 Amendment) → 관제 소소 2건(죽은 `ml:auto`→useFlexGap · 콤보 고정폭) + 3-3 계약 부재 확정 → **B35 3택 제시 → Master 재정의**(*"근본 원인은 재생 전에 프레임 전체를 전송"*) → 조사(동영상·게임 리플레이·이벤트소싱·MCAP 수렴 + Master 현장 실증 *"rosbag2 몇십 GB"*) → **ADR-042(Proposed)+TASK-157** → B37 셸 구현(**Pretendard 실로드** · 상태바 지연/버전/시각 · 검색 드롭다운 — E2E 앵커 교체 동반) → **A 슬라이스 형상 확인 답변 → Master "설계까지" → ADR-043(Proposed)+TASK-158**(B33 ⓐ 동반 종결 경로) → **CI 정산**(실패 = fmt, `caf0c53` 치료 · 쿼터 소진 → 9/1 까지 전 푸시 `[skip ci]`) → 조사 기록 `docs/research/realtime_replay_architecture.md` | proto+ports+fleet+order-sim(C 슬라이스) · client 17파일(B37·소소) · .cowork(ADR-042·043 신설 + TASK-157·158 + registry 2 + 이월 표) · docs/research 1 | **Done** — clippy 0(workspace `-D warnings`) · fleet(serve) **182** · order-sim 45 · vitest **189** · **E2E 66/66** · 브라우저 실검증 2회 · 커밋 8건 푸시(`d87a288..6a26a6e`) · CI 미발화 확인 |

---

## #137 마무리 하베스트 이관분 (R1 — 최근 3세션 = #137·#136·#135 유지)

### project_state 한 줄 상태 — #134 원문(되감기 재생기 전환 · ADR-042 · TASK-157)

**(이전) #134 — 8초가 114 ms 가 됐다: 되감기는 이제 다운로드가 아니라 재생기다 (Green).** **#134 = TASK-157 전 슬라이스 완주, ADR-042 Accepted, B35 종결.** 착수하자마자 계획서의 진단이 코드와 어긋났다 — 실측 220건은 "종결분 영구 재방송"이 아니라 **live 적체 200(`MAX_LIVE_ORDERS` 만석) + 종결 20(캡은 #123부터 있었다)**, 두 상수의 합과 자릿수까지 일치했다. 그래서 ⓪ 다이어트는 보류(**B38** 신설 — 유효 형태는 행 전체 퇴장 + 집계 카운터, 콘솔이 행을 개수 집계에만 씀은 실사로 확인). **이 세션의 교정은 전달 순서였다** — 곁가지 실사부터 꺼냈다가 Master 지적 3연속(*"구조적으로 해결하자는데 또 다이어트" · "패키지·패턴·시퀀스 다이어그램은 전혀 말 안 하고" · "진작 이렇게 먼저 말해주면 좋잖아"*), 컴포넌트+시퀀스+선례 대응표 브리핑 후에야 방향이 통했다(메모리 `structure-before-details`). 구현은 그림의 왼쪽부터: **① 녹화기** — 틱 배치가 전용 스레드를 거쳐 MCAP 세그먼트로(5분 회전 = summary 기록 후 `.part`→`.mcap` rename 이 "닫힘" 선언, 24h 보존, 크래시 잔재는 다음 기동이 입양, 배너가 녹화 상태를 말한다). **② 재생 API** — manifest 는 풋터만 읽어 녹화의 모양을 내고(**run 그룹**: sim 시계가 재시작마다 반복되므로 sim 역행 = run 경계, 창 해석은 최신 run 우선), window 는 청크 인덱스가 지목한 청크만 해제해 봉인 끝 너머를 Redis 꼬리로 잇는다(바이트 상한은 `truncated` 로 선언 — 침묵 절단 금지). 전송은 gzip/zstd 협상 — 저장의 zstd 와 같은 구조를 전송에도. **③ 클라 재생기** — 진입 = manifest 한 장(즉각), 프레임 = 헤드 주변 창 버퍼 + 프리페치, **구 `/rewind` 는 핸들러째 소거**되어 351 MB 요청이 계약에서 표현 불가(404 가드 테스트), Redis 는 열린 세그먼트 꼬리만 남았다(`REWIND_WINDOW_MIN` 은 설정돼 있으면 기동 거부). **수락 실측(실스택 브라우저)**: 진입 **114 ms**(종전 8,080) · 진입+스크럽 총 전송 **278 KB**(종전 351 MB) · 스크럽 = 창 1회 페치 · 녹화 **~1.3 MB/h**(8h+ 성립) · **Foxglove 육안은 Master 가 직접**(`Frame` 5.07 Hz · 72건 · 43.4–57.6 s — manifest 값과 전항 일치). mcap 실물이 가르쳐 준 것 둘: `Writer::drop` 이 `finish()` 를 부르므로 summary 없는 파일은 kill -9 급에서만 생기고, 그 파일은 풋터 읽기가 Err(None 아님)를 내므로 Err 를 죽은 파일로 읽으면 입양분이 재생에서 빠진다(선형 폴백으로 수용). 커밋 6건 — 코드 3(`3132788`·`72f16fc`·`03afdfa`) + 문서 3, 로컬 게이트가 CI 를 대체(쿼터 소진).


## #138 마무리 하베스트 이관분 (R1)

> project_state.md §한 줄 상태에서 최근 3세션 초과분을 원문 이관.

**#135 — 예약이 솔루션의 것이 되었고, 화면 편집이 재시작 없이 발행에 닿는다 (Green).** **#135 = TASK-158 ⓪~④ 한 세션 완주, ADR-043 Accepted, B33 ⓐ 종결.** 착수 브리핑이 구조 그림으로 먼저 갔고(#134 교정의 첫 적용), 300대 스트레스가 계약의 판정을 갈랐다 — 도메인 자체는 스케일 프리(예약 = 발행 스테이션 단위)지만 인테이크 상수 200 은 로봇 수보다 작은 가드였다(`FLEET_MAX_LIVE_ORDERS` 승격, ADR-034 가 이미 명명해 둔 이름). 편집이 런타임에 닿는 순간 재현성이 시간축을 얻어 **재현 = (seed, snapshot_hash)** 가 계약이 됐고, 발행 저널이 그 좌표를 스스로 든다. order-sim 은 처음으로 gRPC 서버가 되어(`probe.ordersim` — 로봇 시뮬 네임스페이스와 분리) 결속을 해시보다 먼저 판정하고, 스냅샷은 `rebase` 로 현재 시계에 얹혀 1시간 지난 런에 스왑해도 버스트가 없다. 화면은 `/state`(실행 사실)를 그리면서 편집 액션만 DB 행을 인덱스+이름으로 잇고 — 순서가 RNG 소모 순서라는 계약 위에서 — 결속된 시뮬레이터에서만 선다(라이브 부재는 서버 필터가 구조로). **실환경이 두 번 일했다**: mTLS 14단계(저장→반영 재시작 0회)가 슬라이스 ②를, 브라우저 9단계(행 추가 → `/state` 폴링 등장 → 편집 300s→120s 왕복)가 ③을 닫았고, 실기동만이 잡는 결함 1건(`PROBE_TLS_CLIENT_CA` 가 기존 `/state` 까지 클라 인증서를 요구 — fleet WS 관용구로 스트립)이 나왔다. 곁가지로 시안 사본 린터 진단이 2원(내장 CSS·webhint 500+)으로 재발해 도구 범위를 조정했다 — Master 종결: *"사본이면 고칠 대상이 아니네."*

## #139 마무리 하베스트 이관분 (R1 — 최근 3세션 = #139·#138·#137 유지)

> project_state.md §한 줄 상태 · my_state.md §오늘의 세션 Intent 에서 최근 3세션 초과분을 원문 이관.

### project_state 한 줄 상태 — #136 원문 (B36 종결 · ADR-044 · 전수 현황판 신설)

**(이전) #136 — 게이트가 놓인 자리를 옮기고, 원장을 세어 보니 네 줄이 거짓말을 하고 있었다 (Green).** **#136 = B36 종결(ADR-044 Accepted) + 전수 현황판 신설 + registry stale 5종 정정.** 〔B36〕 **Master 방침이 AI 원안을 기각했다** — 나는 출하 형상의 자리를 *채워서*(develop→main FF + 승격 규칙) 만들려 했으나, 1.0.0 전의 main 은 출하물이 아닌데 출하물인 척한다(`security.yml` SBOM 잡이 스스로 적었다: *"the artifact that matters is the one describing what we ship"*). **비워 두는 편이 예약을 더 정확하게 한다** — 기본 브랜치를 `develop` 으로 옮기고 main 은 **1.0.0 의 예약석**으로 남긴다(첫 입주자가 1.0.0 · 목적지는 이 리포 승격 / 코드만 담은 새 리포+공개 두 갈래 유보). 실행은 저장소 설정 전환뿐(**커밋 0 · Actions 분 0**)이고, 9/1 리셋과 동시에 ADR-040 야간 스캔이 **처음으로** 발화한다. 딸려 = `SECURITY.md` 가 기본 브랜치에서 읽혀 B29 창구가 UI 에 처음 선다. **실사 2건이 선택지를 갈랐다** — 브랜치 보호·rulesets 가 **403**(Free+Private 잠김, 메시지가 직접 *"or make this repository public"*)이라 *main 보호 + PR 강제* 는 **수단 자체가 없고**, **CI 가 아는 마지막 판정은 red**(08-03 fmt · `caf0c53` 치료 후 25커밋 전부 `[skip ci]` 라 미확인). 공개 전환은 **카드 한 장으로 제약 셋을 함께 푼다**(보호 무료 · **Actions 무제한 = `[skip ci]` 정책 소멸** · private vulnerability reporting = **B29 잔여 창구**) — 단 `.cowork/` 노출·Prior IP 경계 판단이 선행한다. 〔전수 파악 — Master 지시〕 INT 8 · MS 13 · TASK 184 · 이월 40 을 한 장에 세웠다([work_status_snapshot.md](work_status_snapshot.md)): **남은 작업 69건**(미착수 65 + 진행 4) · 완료율 **61%**(유효 178 중 109). **세는 일이 원장의 거짓말을 드러냈다** — `TASK-103S` 가 **두 행**(Planned 유령 + Done #065) · `TASK-081` umbrella 가 하위 A·B·C Done 후에도 Planned · `intent_registry` 의 Milestone 매핑이 **세 항목 밀림**(INT-005→**MS-007** · INT-006/007→**MS-008**) · 활성 Intent 요약이 *"Draft, 승인 대기"* 에 멈춤 · `milestone_registry` 「관련 Task」 **8건이 실제보다 좁음**. **전부 정정(13/13 정합)**. 파서도 두 번 틀렸고 두 번 다 실물이 교정했다(`잔여` 라는 낱말만 보고 Done 을 In Progress 로 오독 · 진척률 분모에 Cancelled 혼입으로 MS-010 이 100% 아닌 83%) — **완료+잔여=유효 검산 21건 전건 통과**로 닫았다. 남은 69건은 **네 전선**으로 갈린다: ① 열린 전선 MS-007·008 (14) ② 현장 요구 MS-004·005·011 (23) ③ 시뮬 완성 MS-006 (7) ④ 미래 확장 MS-009·012·013 (25). **④가 36% 인데 전량 `Could` Intent 이거나 특수 기구 형상용** — 1.0.0 을 ①+②로 잡으면 **37건**이다. 관측 하나: **MoSCoW 와 실제 진행이 어긋난다**(`Could` 인 INT-007 이 가장 활발하고 `Must` 인 MS-009 는 0%) — 결함이 아니라 **순서를 정하는 기계가 이월 백로그의 「도래 트리거」** 이기 때문이다. **MoSCoW 는 범위를, 트리거는 순서를 말한다.**

### my_state 오늘의 세션 Intent — #136 · #135 · #134 원문

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#136** | 2026-08-05 | **B36 종결 + 전수 현황 파악 + 원장 정합 정리**(코드 변경 0) — 브리핑 → **B36 지시** → 실사(스케줄 런 0건 · 브랜치 보호 **403** · CI 마지막 red) → 구조 그림 + 선택지 4 + 권고 → **Master 방침이 AI 원안 기각**(*"1.0.0 이 첫 main"* — 채우지 말고 **비워서** 예약) → 기본 브랜치 `develop` 전환 + **ADR-044** → **Master 지시 = 전수 현황판** → 원장 4종 파싱·집계(상태 문자열 50여 변형 정규화) → **stale 10건 적발·정정** → **TASK-053 재계획 질의 → 서브에이전트 코드 실사** → 세 계층 분해안 + **TASK-054 개명** → **Master 질의 = storages 수명 정책** → 정책 4종 판정 + **고아 40개 정리** + **B39 등재** | `.cowork` 전반(ADR-044 · adr_registry · intent_registry · milestone_registry · task_registry · MS-006 · project_state · state_archive · **work_status_snapshot 신설**) · 〔저장소 설정〕 기본 브랜치 · 〔디스크〕 storages/map 고아 회수 | **Done** — 코드 변경 0 · 커밋 6건 · 정정 10건(TASK-103S 중복 · TASK-081 umbrella · intent MS 매핑 3 · 활성 요약 · milestone 범위 8건 · 활성 Task 표 11행 · R1 하베스트 · my_state 2건) · 고아 정리 927→527 파일 |
| **#135** | 2026-08-05 | **TASK-158 전 슬라이스 완주** — 브리핑 → Master 지시(300대 가정 계약 재평가) → ⓪ 실사(Schedule 전수 · E2E 는 /state 가로챔 · `probe.simulation` 은 로봇 시뮬 선점 · `FLEET_MAX_LIVE_ORDERS` 는 ADR-034 명명 선재) → 구조 브리핑(컴포넌트+시퀀스+선례 대응) → **4건 승인** → ① 구현(authz_sweep 이 미등재 8건 적발 — 설계대로) → ② SyncSimulation(mTLS 14단계 실환경 — 결함 1건 적발·수정) → ③ 편집 표면(시안 DesignSync 페치 → 계약 있는 부분만 · 브라우저 9단계) → ④ 마감(ADR-043 **Accepted**). 중간 질의 2건 = 시안 사본 린터 진단 2원(내장 CSS 224 + webhint 500+) 차단 — **Master 종결**(*"사본이면 고칠 대상이 아니네"*) | proto(ordersim 신설)+order-sim(lib·serve)+fleet(가드 승격)+solution(0028·simulation_jobs·ordersim_client·solutions·auth·app·openapi)+client(useScenario·ReservationDialog·뷰·로케일 3)+e2e+deploy/README+.cowork+IDE 설정 | **Done** — solution 21스위트 · order-sim 43 · clippy 0(workspace `-D warnings`) · vitest **195** · **E2E 68/68** · 실환경 mTLS 14 + 브라우저 9(재시작 0회) · 커밋 9건 |
| **#134** | 2026-08-04~05 | **TASK-157 되감기 재생기 전 슬라이스** — 브리핑 → Master 선택(TASK-157) → ⓪ 실사에서 **계획서 진단 정정**(220 = live 적체 200 + 종결 캡 20 — 두 상수의 합) → 범위 질문이 **Master 피드백 3연속**을 부름(*"구조적으로 해결하자는데 또 다이어트" · "패키지·시퀀스 다이어그램은 전혀 말 안 하고" · "진작 이렇게 먼저"*) → **구조 브리핑**(컴포넌트+시퀀스 2종+선례 대응, Mermaid) → 승인 → ① 녹화기(R1 컴파일 확인 → recorder.rs → 실기동 회전·입양 실증) → ② 재생 API(mcap `Summary`/`stream_chunk`/sans-IO 풋터 리더 조립 · run 그룹 · 전송 압축) → ③ 클라 재생기(manifest 진입 · 창 버퍼 · 프리페치 · 구 `/rewind` 소거 · MAXLEN 축소 · `REWIND_WINDOW_MIN` 은퇴) → **수락 실측**(실스택 브라우저 Playwright — vite env·포트 함정 2건 처리) → ④ 마감(ADR-042 **Accepted** · B35 종결 · B38 신설 · 기술문서 재작성 — Master 지시로 조사 메모 → 구조·구현·검증 문서 전환) | Cargo(mcap·tower-http) · fleet 서버 7파일(recorder.rs·replay.rs 신설) · openapi+codegen · client 8파일 · e2e 2 · deploy/README · docs/research 1 · .cowork(ADR-042·registry 2·TASK-157·project_state·이월 표) | **Done** — fleet(serve) **193**/0 · clippy 0(workspace `-D warnings`) · vitest **192** · eslint 0 err · **E2E 66/66** · 진입 **114 ms** · 전송 **278 KB** · ~1.3 MB/h · Foxglove 육안 ✅ · 커밋 8건 |

---

## #140 마무리 하베스트 이관분 (R1)

> `project_state.md` §한 줄 상태에서 최근 3세션(#140·#139·#138)을 넘어선 분량을 원문 이관.

**(이전) #137 — 화면의 말을 현장의 말로 옮겼고, 어색해 보이던 이름 셋 중 둘은 근거를 우리가 잊은 것이었다 (Green).** **#137 = 어휘 관통 + 시뮬레이션 라벨 확정 + B11 정정 + B24 완결.** 착수는 사이드바 라벨 하나였는데(*"오더 시뮬레이션이 사용자 관점에서 맞나"*) **접힘 상태가 판단을 갈랐다** — 접히면 섹션 헤더가 사라지고 라벨은 툴팁으로만 남으므로 항목 라벨은 **혼자 서야** 한다. 그래서 셸 관용구대로 섹션명을 떼는 안(`오더·로봇·환경`)은 기각됐고(`robotSim`↔기준정보 `robots` 가 아이콘까지 `SmartToy` 로 같아 구별 불가), 종전의 「환경」은 **혼자 한정어가 없어 못 서던 쪽**이었다 → **가상 오더 · 가상 로봇 · 가상 환경**. 「관리」는 기각(CRUD 목록이 아니라 실행 관측 + 조작이고, 「관리」는 기준정보 어휘라 §1 안전 경계를 지운다). 〔어휘 관통〕 Master 확정으로 **페이로드→운반물 · 장비→설비 · 작업양식 · SW 패키지→소프트웨어**. 규칙을 `domain_glossary.md` 에 박았다 — *"현장에서 사람이 실제로 쓰는 말이 따로 있으면 그 말을 쓴다. 없으면 정착된 기술어를 그대로 두되 **영문 약어는 풀어 쓴다**."* 마지막 절은 **SW 패키지가 채웠다**: 나는 *package* 를 번역하려다(꾸러미·묶음) 답이 없다고 닫았는데 **어색한 것은 「SW」라는 약어**였다(ia_map 「라벨 재검토 파킹」이 #084 부터 이 답을 기다렸다). 〔실사가 방법을 정했다〕 일괄 치환 불가 — **오탐 2종이 실재**(「MQTT/WS 페이로드」=메시지 · 「하위 장비(로봇)」=계층). 보호 토큰으로 감싸 치환했고, **경계를 글로 적은 것과 도구가 그 경계를 지키는 것은 다른 일이었다** — `git ls-files '.../*.md'` 의 `*` 가 `/` 를 건너뛰어 **ADR 본문 10개까지** 바꿨고(ADR-035 만 28줄) 커밋 stat 을 읽다 잡아 되돌렸다. 〔사슬〕 한국어 명사가 **utoipa doc comment** 에 살아 `openapi.json` → 클라 타입까지 이어졌다(스키마 2종 + 생성 타입 재생성, **드리프트 가드 3+3 통과**가 끝까지 걸었다는 증거). 〔E2E 는 이번엔 영향받았다〕 `equipments`·`payloads`·`job-templates` spec 이 한글을 **리터럴로** assert — 오전 nav 변경 때 키가 막아 준 것과 정반대라 spec 5개를 함께 옮겼다. 〔정정 2건〕 **B11 행이 stale**(Live Rewind 는 #134 가 은퇴시켰는데 SSOT 만 뒤처짐 — #136 과 **방향이 반대**) · **B24 는 세 갈래**였다(화면 `작업양식` / ia_map `작업 템플릿` / 용어집 `작업 정의`). 〔되짚기〕 「패키지」를 지우자던 내 제안은 **전제가 틀렸다** — `sw_packages` 는 `(name, version)` 2-tier 라 「패키지명」·「패키지가 등록되었습니다」가 정확하고, `SwPackage*` 프리픽스도 규칙과 무관하게 **원래 맞는 이름**이었다. **어색해 보인 이름 셋 중 둘은 잘못 지어진 게 아니라 근거를 잊은 것**이었다(SideNav 반복 = 접힘이 요구 · 패키지 = 2-tier 가 요구). 〔검증〕 tsc 0 · vitest **195** · lint 0 error · cargo check · openapi 가드 3+3 · **E2E 68/68** · **접힌 레일 육안**(`Sensors`↔`SmartToy` 즉시 구별). 시안 최종본 **5/11 임포트**. 커밋 **12건**(`96c1104..b384cdf`) 전부 `[skip ci]` · **미푸시**. 상세 = session_2026-08-05_003.md.

---

## #142 마무리 하베스트 이관분 (R1 — 최근 3세션 = #142·#141·#140 유지)

> `project_state.md` §한 줄 상태에서 최근 3세션을 넘어선 #139 원문을 그대로 옮긴다.
> ⚠ **하베스트 대상은 완료 서사뿐이다** — `### 이월 백로그 표`는 대상이 아니다(#141 재발방지).

**(이전) #139 — 오늘은 만드는 날이 아니라 맞추는 날이었다 (Green).** **디자인 회신 반영 + 어휘 전 화면 확대 + ADR-045 실행 + B41 절반 해소 + 워크스루 계획.** 착수는 디자인 회신 반영이었는데 **로컬 사본 두 개가 정본보다 뒤처져 있었다** — `design-context.md` 에는 새 항목이 아예 없었다. 캔버스에서 받아 대조하니 변경은 셋이었고(접힘 툴팁에 섹션 이름 · 오더→주문 · 미션→임무 · 아이콘 1건은 기반영), 그중 어휘는 Master 가 **전 화면 일괄(ⓐ)** 로 넓혔다. 〔치환이 세 번 가르쳤다〕 ⓐ **받침이 뒤집히면 조사도 뒤집힌다** — 단순 sed 가 「주문가」를 냈고, 이/가·을/를·은/는·와/과·(으)로 다섯 짝을 양방향으로 넣은 변환기로 다시 했다 ⓑ **보호어가 하나 있었다** — 「작업오더」는 인용된 현장 용어이고 **가리키는 것이 `Order` 가 아니라 `Mission`** 이라 바꾸면 두 번 틀린다 ⓒ **`**` 글로브가 최상위 파일을 건너뛴다** — `App.tsx`·`vite-env.d.ts` 를 놓쳤다. **#137 의 정반대 실패**다(그때는 `*` 가 `/` 를 건너뛰어 ADR 10개를 잡았다). 마지막 남은 「미션」 1건은 **코드가 아니라 DB 행**이었다. 〔오늘의 축 — 요청한 적 없는 것〕 시안 `role` 이 3종인데 **없는 `engineer` 가 끼어 있었다**. `SOL-USR-007` 이 넷을 처음부터 고정했으므로 **고칠 곳은 시안**인데, 구현은 반박하지 않고 **우회했다** — `simulation:read` 라는 권한 하나를 만들어 동작을 맞추고 어긋남은 주석에 적어 뒀다. **그 주석이 Master 가 짚을 때까지 거기 있었다.** 이어서 Master 가 같은 부류를 더 꺼냈다 — 로그인 화면의 **죽은 SSO 버튼**과 **「© 2026 Probe Robotics」**(없는 회사명이고, 오늘 저작권자를 개인으로 확정한 것과 정면으로 부딪친다). 전수로 세니 **9건**이었고 전부 시안이 지어내고 구현이 받아 적은 것이다. **미조치로 뒀다** — 지우는 것도 요청 없이 하면 같은 실수의 반대 방향이다. **`engineer` 는 개념설계서라는 대조본이 있어 몇 분 만에 판정됐고, 문구 9건은 대조본이 없어 Master 가 눈으로 볼 때까지 서 있었다.** 〔라이선스〕 Master 지시로 1.0.0 예약을 앞당겨 **6건 중 4건 완료** — AGPL 전문(FSF 정본, in-tree 42 크레이트 전건 전파) · `COMMERCIAL-LICENSE.md` · `NOTICE`(귀속 4건) · 유래 표기. 미완 둘은 미룬 게 아니라 **공개 리포가 있어야 가능한 것**이다. 저작권자는 여권 표기 **`LIM SEUNG HYUN`** 으로 확정했다. 〔B41〕 **ADR-045 의 전제가 낡아 있었다** — Pretendard 를 *"선언만 있고 안 실으니 빼라"* 로 적었는데 **#133 이 로드하게 고쳤다**. 싣고 있으므로 OFL 을 동봉했다(**「선언은 효과가 아니다」의 뒷면 — 이번엔 기록이 낡았고 코드가 옳았다**). 그리고 *"새 의존성 넣을 때 확인한다"* 는 문장을 **깨지는 테스트로** 바꿨다(`dependency_licenses.rs`, 양성 대조 완료). 본체는 실측이 좁혔다 — 동적 로딩이 **0건**이라 플러그인이 전부 정적 링크 파생물이고, **오늘은 회색지대가 없다.** 〔다음〕 Master 워크스루 체크리스트 신설(**102 항목**, 빈 DB 에서 관제까지). 검증 = **E2E 68/68** · probe-tests 66 · tsc 0 · lint 0 · vitest 195 · clippy 0 · fmt 0 · 브라우저 5화면. 커밋 **17건** 푸시 완료(`cf9e1c6..41d134e`) · 미푸시 0.

### my_state.md §오늘의 세션 Intent — #139 행 (R1, #142 마감)

| **#139** | 2026-08-05 | **디자인 회신 반영 + 어휘 전 화면 확대 + ADR-045 실행 + B41 절반 + 워크스루 계획** — 브리핑 → Master 지시(design-context 반영) → 캔버스 정본 회수 → 어휘 ⓐ 전 화면 → 역할 4종 확정 → **Master 지적(요청 없이 들어온 것 9건)** → 라이선스 실행 → 워크스루 체크리스트 → 마감 | `design-context`·`icon-map`·`AppShell.dc.html` · 로케일 ko 4 · 캐노니컬 16 · Rust 14 · TS 20 · E2E · LICENSE/NOTICE/COMMERCIAL-LICENSE/README · `dependency_licenses.rs` 신설 · `master_walkthrough_checklist.md` 신설 | **Done.** **E2E 68/68**(어휘가 전 화면을 훑었는데 spec 0건 수정 — 로케일에서 읽는다) · probe-tests **66** · tsc 0 · lint 0 · vitest **195** · clippy 0 · fmt 0 · 브라우저 5화면 금지어 0건 · **양성 대조 1건**. ADR-045 **4/6 완료** · 저작권자 `LIM SEUNG HYUN`(여권) · B41 Pretendard 종결 + 트립와이어. **미조치 9건**(로그인 화면) 방침 대기. 커밋 **17건 푸시 완료** |

## #141 마무리 하베스트 이관분 (R1 — 최근 3세션 = #141·#140·#139 유지)

> `project_state.md` §한 줄 상태에서 최근 3세션을 넘어선 #138 원문을 그대로 옮긴다.
> ⚠ **하베스트 대상은 완료 서사뿐이다** — `### 이월 백로그 표`는 대상이 아니다(#141 재발방지,
> `0663d97` 이 그 표를 통째로 가져갔던 사고의 재발 금지 규칙).

**(이전) #138 — 하루에 세 번, 적어 둔 것과 실제가 달랐다 (Green).** **#138 = 아이콘 체계 단일화 + ADR-045(라이선스·공개 형상) + CI 정책 개정 + 디자인 채널 전환.** 착수는 #137 잔여 3건이었는데 **아이콘 변형을 통일하려고 세어 보니 내 첫 집계가 절반이었다** — 67종/29파일로 잡고 시작했으나 **서브패스 임포트 9파일을 통째로 놓쳤고**, `ApprovalWorkflowHeader` 는 **한 파일 안에서** `ContentCopy` 와 `ContentCopyOutlined` 를 같이 쓰고 있었다(대응표 §4 가 경고한 혼용이 이미 실재). 67곳을 개명하는 대신 **`icons.ts` 배럴 하나**가 변형을 정하게 했고(호출부 이름 유지 · **배럴 밖 직접 임포트 0건**), 그 구조가 그 뒤를 전부 싸게 만들었다 — **글리프 12건 교체가 한 커밋**이었고 되돌리기가 한 줄이라 **설비·작업양식에 대한 내 이견을 접는 선택도 저렴했다**(10건 따르고 2건 뒤집으면 이번에 없앤 드리프트를 다시 만든다). 「가상 로봇」은 Master 가 `NearMe` 로 지정 → 디자인이 **두 SVG path 를 직접 대조해 다른 도형임을 확인**하고 시안 케이스를 맵 `navArrow` path 로 교체하며 **`Navigation`(채움)** 으로 재확정했다 — 내가 *"계열은 같되 도형은 다르다"* 고 짚은 것이 근거가 됐다. 〔라이선스〕 **전제 교정이 결정을 갈랐다** — Master 요구 *"상업 사용은 허락받고"* 를 문자 그대로 구현하면 BUSL(=OSI 오픈소스 아님)인데, **AGPL 이 파는 것은 허락이 아니라 공개 의무 면제**다. 물어서 갈랐고 Master 는 오픈소스 쪽을 택했다(ADR-045: **AGPL-3.0-or-later + 상용 이중 · 두 리포**, 실행은 1.0.0). 실사 5건이 결정을 쉽게 했다 — 기여자 1인 · **강한 카피레프트 0건** · 첫 커밋이 입사보다 **3.7개월 앞섬**(Prior IP 증거) · **비공개라 Apache-2.0 수령자 0명**(가장 자유로운 시점) · **LICENSE 저작권자가 미기재**였다. 하드코딩으로 카피레프트를 강제하자는 안은 기각했다(**AGPL 은 수정이 아니라 배포·네트워크 제공에 걸린다**) — 실제 레버는 §13 과 **플러그인이 파생물이 되는 구조**라 **아키텍처가 곧 수익 모델**이다(B41). 〔오늘의 축〕 **선언은 효과가 아니다, 세 번**: ⓐ `NavItem.Icon` 주석이 #137 에서 지운 `BotAmrIcon` 을 가리키고 있었다 ⓑ CI 정책을 *"여유 있다"* 로 고쳐 쓴 **직후** 소진이 확인됐다 — 회수하려 태운 그 run 이 마지막 여유였고, 사용 지표의 **759 는 실측 분**이며 청구는 배수 적용분(**~2,031/2,000** · macOS 는 벽시계 13%인데 **청구의 절반**) ⓒ 디자인이 *"§7 을 교체했다"* 고 답했으나 **파일은 그대로였다** → 답변에 적힌 문구를 구현이 옮겨 적고 **§9 를 신설**했다(실제 임포트 전건 대조 후, 「디자인 확정 대기」 경고 부착). `design-context.md` 에 마감 규칙을 박았다 — **합의 → 산출물 반영 → 그 다음에 `[해결]`**. 검증 = tsc 0 · lint 0 error · vitest **195** · **브라우저 육안**. 커밋 **24건**(`e3ee383..e65fc47`) 푸시 완료 · 미푸시 0.

## #143 마무리 하베스트 이관분 (R1 — 최근 3세션 = #143·#142·#141 유지)

> ⚠ **이월 백로그 표는 하베스트 대상이 아니다** (#141 재발방지). 여기 오는 것은
> §현재 작업 스트림의 **완료 서사**뿐이다.

### project_state §현재 작업 스트림 — #140 행 원문 (R1, #143 마감)

  〔직전〕 **#140** 워크스루 체크리스트 개정 + developer 좌석 + 로그인 9건 + 종속성 논의.

### my_state.md §오늘의 세션 Intent — #140 행 (R1, #143 마감)

| **#140** | 2026-08-05~06 | **워크스루 체크리스트 개정 + developer 좌석 + 로그인 9건 + 디자인 3건 종결 + 종속성 논의** — 브리핑 → Master ❌ 7건 접수 → 지도 실사(뒤집힘) → 지시 1~4 → 서버 4종 기동 + 빈 DB → 종속성 6+1건 결정 → 마감 | 체크리스트 · `lib.rs`/`serve.rs`/`tests/auth.rs` · `LoginPage.tsx` + 로케일 3 + E2E 3 · `icon-map.md`/`design-context.md`(캔버스 포함) · ADR-045 · 상태문서 | **Done.** **E2E 68/68** · solution auth **9/9**(첫부팅 테스트 신설 + **양성 대조**) · tsc 0 · lint 0 · vitest **195** · clippy 0 · fmt 0 · **브라우저 실측**(금지어 0 · 죽은 링크 0 · `developer` 로그인 착지). **지도가 틀려 있었다** — 시뮬은 승격 **앞**. **`SwPackage`→`SwRelease`→`SwInstance`** 3층 확정. 커밋 **7건 푸시** |

---

## #144 마무리 하베스트 이관분 (R1 — 최근 3세션 = #144·#142·#141 유지)

> ⚠ **이월 백로그 표는 하베스트 대상이 아니다** (#141 재발방지). 여기 오는 것은
> §한 줄 상태 / §현재 작업 스트림의 **완료 서사**뿐이다.

### project_state §한 줄 상태 — #140 원문 (R1, #144 마감)

**(이전) #140 = 워크스루 체크리스트 개정 + developer 좌석 + 로그인 화면 9건 + 디자인 3건 종결 + 종속성 논의.**
착수는 Master 가 체크리스트에 달아 둔 ❌ 7건이었는데, 그중 하나(*"가상 주문·로봇·환경이 지도에 없다"*)를
따라가니 **지도 자체가 뒤집혔다** — 시뮬은 승격 **뒤**가 아니라 **앞**이다. 승격하지 않은 솔루션을 Start 하면
그것이 `Running(Simulation)` 이고, 시나리오 push 는 그 상태에만 나가며 라이브는 SQL 필터가 **구조로**
제외한다(B33). 문서의 목적이 *"종속성 순서대로 걷기"* 인데 순서가 틀리면 문서가 스스로를 배반하므로
§7 시뮬을 **§5 로 올리고** 절을 재번호했다. 〔굴려 보지 않았으면 Master 가 막혔다〕 사전 준비 명령을 실제로
태우자 둘이 걸렸다 — **order-sim 은 Fleet 없이 즉시 죽고**(재시도 없음), **Fleet·order-sim 둘 다
`insecure-plaintext` 가 필요**하다. 적어 둔 명령이 틀려 있었다. 〔오늘의 축 — 답이 이미 있었다〕 세 번 같은
자리에서 걸렸다: 디자인 3건은 **캔버스에 이미 전부 답이 와 있었고 로컬 사본만 뒤처져** 있었고, 승격 게이트의
Sim2Real 칸은 **이미 다섯 중 둘로 서 있었으며**(`replay_passed`·`benchmark_passed`), 기계 목록은
**`probe-agent` 가 MS-008 에서 이미 소유**하고 있었다. **신설을 제안하기 전에 카탈로그를 먼저 본다.**
〔게이트가 초록불로 거짓말하고 있었다〕 승격 5칸 중 **셋이 `true` 하드코딩**이라 화면엔 「통과」가 뜨는데
아무것도 안 본다. `false` 로 내리기로 했고, **3줄이 아니라 슬라이스**다 — E2E 시드가 사유 없이 승격하고
`promoted===true` 를 단언하므로 68건이 함께 무너진다. 〔출처가 상수로 박혀 있었다〕 인테이크가 봉투의
`producer` 를 안 읽고 `OrderSource::OrderSimulator` 를 쓴다 — **지금 원장의 모든 주문이 「시뮬레이터가
냈다」고 말하고**, 첫 실어댑터에서 우려의 정반대로 뒤집힌다. 어댑터가 선언하는 것으로 정했다(`MES`/`WMS`).
〔재프레임 하나〕 두 시뮬레이터가 별도 프로그램인 이유는 스케일이 아니라 **증명 가능성**이다(Master) —
*"너희가 주문 넣은 거 아니냐"* 에 답하려면 그 물건이 없었음을 **기록으로** 보여야 하고, 그래서 설치본은
자산 관리가 아니라 **면책 증거**다. 소프트웨어는 카탈로그가 2층이라 **`SwPackage` → `SwRelease` →
`SwInstance`** 3층이 되고 **조직은 인스턴스가 안다**(솔루션에서 상속) — ADR-030 은 그대로다.
검증 = **E2E 68/68** · solution auth 9/9(첫부팅 테스트 신설 + 양성 대조) · tsc 0 · lint 0 · vitest 195 ·
clippy 0 · fmt 0 · 브라우저 실측. 커밋 **7건** 푸시(`a797db3..866f269`) · 미푸시 0.

### project_state §현재 작업 스트림 — #143 블록 원문 (R1, #144 마감)

  〔직전〕 **#143 — TASK-064 슬라이스 ② 완주(아래 축 = 타사 계약 + 헬스 축).** agent 가 처음으로
  **코디네이터**가 됐다: `Control(Stop)` 이 관리 대상에게 `QuerySafety` 를 먼저 묻고
  **거부를 존중한다**(BR-AGT-01). 산출 = `proto/managed_sw.proto` **신설**(import 0 · 영문 ·
  벤더가 받는 유일한 파일) · agent `peers/{safety,client}.rs` + `supervise.rs` ·
  **order-sim 이 첫 관리 대상 SW**. 판정은 **소켓 없는 층**에 있고 **닫히는 쪽으로 실패**한다
  (무응답 = Hold — 죽은 것과 바쁜 것은 같은 침묵이다). 아래 축은 **loopback 평문 기본**
  (위 축 mTLS 와 다른 이유 = 청중이 타사).
  **실행이 결함 2건을 잡았다** — ⓐ 정지가 프로세스 표의 자리를 비워 *"내가 못 본다"* 로
  답했다(통합 시험이 잡음) ⓑ **자기가 안 띄운 것에 `Stop` 을 받으면 아무 일도 안 하고
  `accepted`** 를 답했다(**실기동에서만** 나왔다 — 시험 7건 그린 상태였다).
  **딸려 나온 것** = `fleet-serve` 가 **3일간 컴파일되지 않고 있었다**(#141 `5c4b99c` 의 import
  누락) + `ci.yml` 에 **`probe-agent-server` 가 아예 없었다** — 둘 다 고쳤다.
  **다음 = ③ 두 국면**(`Stage`/`Install` · TASK-149 서명 · TASK-065 개체 결속과 한 몸).
  ⚠ **mDNS 는 Windows 에서만 확인** · ⚠ **`.github/` 변경 미검증** — 둘 다 9/1 CI 리셋 후 최우선.
  상세 = [tasks/TASK-064.md](../04_implementation/tasks/TASK-064.md).
  ⛔ 워크스루 재개는 Master 가 먼저 말한다.

## #145 마무리 하베스트 이관분 (2026-08-09)

> R1 — `project_state.md` 의 `한 줄 상태` · `다음 시작점` · `AI 핸드오프 메모` 는 최근
> 3세션만 본문에 둔다. 아래는 그 초과분의 **원문**이다.
> ⚠ **이월 백로그 표는 하베스트 대상이 아니다**(#141 재발방지) — 이번 이관에서도
> 경계 검사로 확인했다.

### 한 줄 상태 — #141 원문

**(이전) Build Phase — 걷기 전에 거버넌스를 고쳤고, 인스턴스는 대장이 아니라 원격 손이었다 (Green).**
**#141 = 종속성 지도 재개정 + ADR-046 + 전체 재스케줄링.** Master 가 걷기를 **보류**시키고
*"지금 논의된 모양을 위한 클라이언트·서버 도메인 수정이 상당히 진척되어야 중간 체크가 가능하다"*
며 거버넌스부터 고치자고 지시했다. 〔지도〕 소프트웨어 3층을 세우고 agent 축·조직 필터·시뮬 준비
위치를 다시 그렸는데, **실사가 지도의 두 자리를 또 뒤집었다** — 레이아웃은 **이미 솔루션 안**이고
(`/solutions/:id/layout`), 현행 `sw_packages` 는 **이름만 패키지고 내용은 릴리즈**였다(3층 중
**가운데가 이미 서 있었다**). 〔오늘의 축 — Master 두 줄이 목적을 바꿨다〕 *"인스턴스만 어떤
호스트에 설치해 놓으면 **그 호스트를 원격에서 활용**할 수 있다"* · *"**인스턴스 설치 = 사람**"*.
이 두 줄로 3층의 목적이 **자산 파악에서 원격 운영으로** 옮겨갔다 — 대장은 능력의 부산물이지
목적이 아니고, **원격을 여는 첫 동작 하나** — `probe-agent` 심기 — 만은 사람이 현장에서 한다
(Master 확인: *"agent 인스턴스인 거 알지?"* — **그 뒤 원격 설치의 트리거는 미결**이고 TASK-065 가
정한다. 초안이 *"자동 배포는 이 결정에 없다"* 고 적은 것은 **AI 가 덧붙인 것**이라 뺐다).
〔정정〕 **#140 의 「조직은
솔루션에서 상속」을 폐기했다** — 설치가 솔루션보다 **앞**이면 상속할 대상이 없다(agent 발견
시점에 솔루션 부재 · 관제·주행 프로그램은 솔루션 소유가 아니다). **인스턴스가 조직을 직접 든다.**
〔재스케줄링〕 신설 **TASK-159~165** · **MS-008 → In Progress**(TASK-066 진행 중인데 `Planned`
로 남아 있었다) · 이월 **B13 흡수 · B21→TASK-164 승격**. 착수 순서 = **도메인 → agent →
소프트웨어 화면 → 솔루션 폼 → 시뮬 두 화면**. 〔⚠ 원장을 내가 떨어뜨렸다〕 **`project_state §이월 백로그` 표가 두 세션 동안
없었다** — `0663d97`(#139 마감)의 **R1 하베스트가 완료 서사를 걷다가 이 표까지 가져갔다.**
Master 지시로 깃 이력을 뒤져 **전문 복원**했고, R1 규칙에 *"이 표는 하베스트 대상이 아니다"* 를
박았다. **첫 진단은 틀렸다** — *"B40·B41 이 어느 원장에도 없다"* 고 적었으나 **항목은 처음부터
표에 있었다.** 〔Master 교정〕 *"선언은 있는데 실물과 어긋난 자리 — **일부러 선언해 둘 때도
있다.** 야그니 야그니 하면서 나중에 만들지 않거나 기억하지 못하면서 야그니를 자꾸 주장하니까
이렇게 된 거야."* **트리거를 기다리는 선언은 미완이 아니라 「지금은 아니다」라는 결정**이고,
이 표가 그 기억 장치다. 결함 프레임으로 묶어 보고하던 습관을 접는다.
코드 변경 0 · 게이트 미실행.

### 다음 시작점 — #141 우선 행동 원문

**#141 우선 행동 — 재스케줄링 결과**

0. **⛔ 워크스루는 보류다 (Master #141 지시).**

   > *"체크리스트는 나중에 수행하자. 내가 언젠가 다시 이쯤 되면 다시 체크리스트 진행하자고
   > 먼저 이야기하기 전까지는. 지금 논의된 모양을 위한 클라이언트 및 서버 도메인 수정 등이
   > 상당히 많이 진척되어야 중간 체크 진행 가능할 것 같아."*

   `master_walkthrough_checklist.md` 는 #141 개정본(체크박스 116)으로 **준비된 채 대기**한다.
   **재개 신호는 Master 가 먼저 말한다** — AI 가 먼저 꺼내지 않는다.
   〔AI 판단〕 자연스러운 재개 지점은 **아래 4단계 완료 후**다(소프트웨어 화면 + 솔루션 폼이
   서면 체크리스트의 §2.9·§4 가 비로소 걸을 것이 생긴다).

1. **ADR-046 실행 — 5단계 (#141 재스케줄링)**

   **[ADR-046](../03_design_artifacts/adrs/ADR-046_Software_Three_Tiers_And_Remote_Operating_Points.md)
   Proposed** — 소프트웨어 3층 · **인스턴스는 기록이 아니라 원격 손** · 조직은 인스턴스가
   직접 든다 · **`probe-agent` 인스턴스만 사람이 손으로 심는다** · `probe-agent` 도 패키지
   하나이고 브로드캐스트로 발견. 구조 그림 = `master_walkthrough_checklist.md` §종속성 지도.

   **✅ 확인 닫힘 (#141)** — *"인스턴스 설치 = 사람"* 의 대상은 **agent 인스턴스**다(Master).
   ~~**원격 설치의 트리거**는 TASK-065 가 정한다.~~ **⚠ #143 정정 — 그것도 닫혔다**:
   ADR-046 §Decision 3 이 *"원격 설치는 **사람이 클릭**한다"* 로 확정했고(`54f17a8`),
   이 문단은 그보다 **8커밋 앞선** 낡은 판을 복사해 두고 있었다.
   **TASK-065 에 남은 것 = 안전 검사 순서·롤백 + #143 이 연 「개체 결속」 3건**
   ([tasks/TASK-065.md](../04_implementation/tasks/TASK-065.md) 신설).

   | 단계 | TASK | 무엇 | 왜 이 순서 |
   |---|---|---|---|
   | ~~1~~ | ~~TASK-159~~ | ~~SW 3층 도메인~~ | ✅ **Done (#141)** — 마이그레이션 0029 + 뷰 · 조직 스레딩 8→9 · 전 스위트 그린 |
   | **2** | **TASK-064**(+065) | `servers/agent` — 브로드캐스트 발견 · 등록 · 헬스 · OTA 실행 | **원격 손.** 보내는 쪽(TASK-017)은 이미 Done, 받는 쪽만 공백 |
   | **3** | **TASK-160** | 기준정보 · 소프트웨어 **세 영역** 화면 + agent 발견 | **얼굴.** 여기서 처음으로 *"어느 조직에 어떤 모델/버전이 도는가"* 가 화면에 뜬다 |
   | **4** | **TASK-162** | 솔루션 구성 폼 — **조직 필터** + 작업지시서·작업양식 선언 | 조직 라벨이 처음으로 실효를 얻는다. 인스턴스가 후보 목록에 들어온다 |
   | **5** | **TASK-163 · 164** | 가상 로봇(배정 로봇 속성) · 가상 환경(세계 결함 주입) | 결속이 설치 시점으로 옮겨가면 **`Start` 는 「돌아라」만** 남고 시뮬 준비가 **Start 앞**에서 끝난다 |

   **~~언제든 끼울 수 있는 것 — TASK-161 주문 출처~~ → ✅ Done (#141).**
   `HostInterfacePort::system()` 을 **기본값 없이** 세워 어댑터가 선언하게 했고, 어휘를
   대문자로 정정했다(`proto/order.proto` 가 줄곧 맞았고 코드가 `{:?}` 를 내고 있었다).

   **논의가 선행하는 것 — TASK-165 승격 게이트.** Master 지시(#141): *"게이트 체크 내용을
   심도있게 논의한 적이 없으니 논의 후 결정."* 알려진 형상(5칸 중 셋이 `true` 하드코딩 ·
   E2E 시드 68건이 함께 무너지는 슬라이스)은 TASK 비고가 든다.

   ### TASK-064 재개점 — **④ 오더 축 결선** (#144 갱신)

   **①·②·③ 이 다 섰다.** 발견 두 갈래 → 후보 → 승인 → 원장(#142) · 아래 축 3 RPC +
   기동·정지 + 안전 거부권 + 헬스 축(#143) · **두 국면**(#144 — 당겨 받아 검증하고,
   깔고 띄우고 `Alive` 를 확인하고, 안 되면 스스로 되돌아간다). **원격 손이 실제로
   손이 됐다.**

   | ~~③-a~~ | ✅ **Done (#144)** — `ReleaseDeliveryService` · `stage`/`trust`/`store` · **TASK-149 `sign-package`** |
   |---|---|
   | ~~③-b~~ | ✅ **Done (#144)** — `manifest`(아티팩트 안) · `install`(상태 기계 + 롤백) · `peers/book` · 마이그레이션 **0030**(TASK-065 결속) |
   | **④** | **오더 축 결선** — Fleet 안전 판정(위치·전원·작업·모드) · **배차 보류** · **`Fleet→Solution` 신규 방향** · 관제 `[+ 주문 추가]`(이월 B11 의 비활성 버튼) |

   ⚠ **④ 의 선행 = TASK-166**(모드 축 분리). 안전 판정이 「자동인가」와 「작업 없는가」를
   **동시에** 요구하는데 지금 한 칸으로 접혀 있어 답이 안 나온다(`ManualControl` 이
   `Nominal` 이라 수동 키 로봇에 배차된다).

   ⚠ **#144 실기동이 남긴 후속 후보 1건** — **이름이 세 곳에서 같아야 한다**(원장 ·
   매니페스트 · 구현체의 `PACKAGE_NAME` 자기 확인). 어긋나면 아래 축이 **옳게 거절**하지만
   그 설치본은 정지도 같은 질의를 타서 *"멈출 수도 없는 상태"* 가 된다. 지금은 매니페스트 ↔
   원장만 대조하고, 구현체가 자기를 뭐라 부르는지는 **첫 업데이트에서야** 드러난다.

   ✅ **Master 지시 = 전체 흐름 관통이 먼저.** *"지금 질문은 흐름이 모두 관통한 다음에
   살 붙이기니까, 전체 흐름 먼저 구현 다 하고."* → 후보를 살찌우는 논의는 **이월 B44**.

   ⚠ **9/1 CI 리셋 후 첫 푸시에서 확인할 것 2건** — ⓐ **mDNS 크로스 OS**(Linux·macOS
   `agent_discovery`) ⓑ **`ci.yml` 변경**(#143 이 `probe-agent-server` 를 server-edges
   두 스텝에 추가했다 — 그 크레이트는 지금껏 CI 가 한 번도 안 봤다).


   ### TASK-064 착수 기록 (#141 정리 — ①·②-a 로 소진)

   **설계는 끝났다 — [ADR-047](../03_design_artifacts/adrs/ADR-047_Agent_Discovery_And_Build_Key_Trust.md)
   (Proposed).** 착수 시 다시 논의할 것 없이 **구현 순서만** 고르면 된다.

   | 확정 | 내용 |
   |---|---|
   | 발견 | **UDP 브로드캐스트 + mDNS 둘 다** — 사각이 서로 다르다. 세 번째는 **수동 등록**(영구 경로) |
   | 신뢰 | **빌드 서명 키**(`OTA_PUBLIC_KEY`, Ed25519). agent 가 **내장**해 설치 직전 스스로 재검증 |
   | 관문 | **발견은 신뢰가 아니다** — 응답은 후보일 뿐, 원장 진입은 **Administrator 승인** |
   | 통신 | 승인 뒤는 **ADR-041 그대로**(새 신뢰 체계 없음) |
   | 권한 | 설치·업데이트·회수 = **Administrator** · 패키지 등록 = **Developer 까지** (ADR-046 §3-1, **구현 완료**) |

   **바닥은 이미 서 있다** — `sw_instances` 테이블 + 뷰 + CRUD(TASK-159 Done). agent 가
   등록할 자리가 있고, `source` 칸이 `Manual`/`Discovered` 를 구별한다.
   **보내는 쪽도 Done**(TASK-017 OTA API, #068). **없는 것은 받는 쪽 하나뿐이다.**

   **⚠ 착수 시 정할 것 둘 (설계가 아니라 구현 선택)**
   1. **키 회전 완화책** — 공개키가 agent 바이너리에 박히면 회전이 agent 갱신을 동반한다.
      후보 = 키 2개 동시 신뢰 창(ADR-047 §치르는 것이 이 자리를 지목).
   2. **`TASK-149` 를 먼저 할 것인가** — 지금은 키를 **쓰는 쪽만** 있고 **만드는 쪽이 없다**.
      agent 가 서명 검증을 실제로 해 보이려면 서명된 릴리즈가 하나는 있어야 한다.
      **AI 의견**: TASK-064 의 tracer 는 발견·등록까지만 하고, 서명 검증 관통은 TASK-149 와
      한 슬라이스로 묶는 편이 낫다 — 안 그러면 **검증 경로가 테스트 픽스처에서만 참**이 된다.

   **첫 출력 = 구조 그림**(메모리 `structure-before-details`). ADR-047 §구조 그림이
   시퀀스를 이미 들고 있으므로, TASK-064 착수 시 그릴 것은 **크레이트·모듈 구성**이다.

2. **~~#140 종속성 논의의 산출 ①~④~~ → 위 표와 TASK 로 해소 (#141)**

   ① = TASK-161 · ② = TASK-159 + TASK-064/065 + TASK-160 · ③ = TASK-162 · ④ = TASK-165.
   **넷 다 「없는 것을 만들자」가 아니라 「선언·기록의 자리가 비어 있다」** 였고, 이제 그 자리에
   **번호가 붙었다.** 아래는 그 논의의 원문 근거로 남긴다.

   〔#140 원문 — 아래는 근거 기록이고 **행동 항목이 아니다.** 실행은 위 1번 표가 든다〕
   Master 가 종속성 지도를 짚으며 6건을 물었고 전건 결론이 났다. ADR 은 **②의 구조 그림을
   먼저 그린 뒤 한 장으로 묶는다**(Master 승인) — **그 그림은 #141 에 나왔고
   [ADR-046](../03_design_artifacts/adrs/ADR-046_Software_Three_Tiers_And_Remote_Operating_Points.md)
   이 그 묶음이다.**

   **① 주문 출처 → TASK-161. 가장 작고 가장 급하다.** 인테이크가 봉투의 `MessageEnvelope.producer`
   를 **안 읽고** `OrderSource::OrderSimulator` 를 상수로 박는다
   (`fleet_core.rs:750`, `servers/fleet/src` 전체에서 `producer` 읽는 곳 **0건**).
   축·필드·값이 이미 다 있다. **결정: 출처는 어댑터가 등록 시 선언한다**(매 메시지를
   믿으면 시뮬레이터가 자기를 MES 라 말할 수 있어 증거 가치가 사라진다) · **이름은
   `MES` / `WMS` 대문자**. ⚠ 오늘 원장의 **모든 주문이 「시뮬레이터가 냈다」**고 말한다 —
   호스트가 order-sim 하나뿐이라 우연히 맞지만 **첫 실어댑터(B2)에서 뒤집힌다.**

   **② MS-008 agent + 설치본 → TASK-159 + TASK-064/065 + TASK-160. 그림의 허리.**
   기계 목록은 손으로 만드는 기준정보가 아니라 **`probe-agent` 가 브로드캐스트로 스스로
   알리는 것**이고, 그 일은 **이미 계획돼 있다** — MS-008 / INT-006,
   `TASK-064 servers/agent`(장치 등록 · 헬스 · OTA 실행) · `TASK-065` 파이프라인 ·
   `TASK-150` 설치 매니페스트+신뢰 모델. **보내는 쪽(TASK-017 OTA API)은 Done(#068)이고
   받는 쪽만 공백이다.**
   **조직은 인스턴스가 알면 되므로 ADR-030 은 손대지 않는다**
   (「카탈로그엔 안 붙이고 개체에 붙인다」가 그대로 성립).

   **소프트웨어는 3층이다 (Master 확정 명명):**
   **`SwPackage`(이름·계열) → `SwRelease`(버전 · hash · 서명) → `SwInstance`(설치본)**.
   로봇은 카탈로그가 1층이라 개체까지 2뎁스인데, 소프트웨어는 **카탈로그 자체가
   2층**(이름·버전)이라 3뎁스가 된다. **조직은 `SwInstance` 가 안다.**
   ⚠ **#141 정정 — 「솔루션에서 상속」은 폐기됐다.** #140 은 *"설치는 솔루션의 호스트에
   일어나므로 조직이 상속된다(사람이 붙일 것 없음)"* 로 적었으나, **설치가 솔루션보다
   앞**이면 상속할 대상이 없다(agent 발견 시점에 솔루션 부재 · 관제·주행 프로그램은
   솔루션 소유가 아니다). **인스턴스가 조직을 직접 든다** — ADR-046 §Context ⑤.
   그래서 소프트웨어 화면이 하는 일에는 **조회 + 조직 붙이기**가 함께 있다.
   〔명명 경위〕 가운데 층을 `SwPack` 으로 잡았다가 **`SwRelease`** 로 확정 — 리포가
   `work_instruction_packs`(작업지시서 팩)에 이미 「팩」을 쓰고 있어(`PackRef.pack_id`)
   낱말이 겹쳤고, 「릴리스」는 **출시한 한 판**을 정확히 가리켜 충돌이 원천적으로 없다.
   **「인스턴스」는 `RobotInstance` 와 같은 뜻으로 한 갈래를 유지한다** — *조직이 붙는
   현장 개체*.

   **테이블은 2단계로 간다** — 지금은 `sw_packages`(= `(name, version)` 한 행, 현행 유지)
   **+ `sw_instances` 신설**. **계열 실체화**(1층을 실제 테이블로 — #141 Master 확정 용어, 「승격」과 구분)는 트리거 대기(이름 오타로 계열이 갈리거나,
   버전마다 안 바뀌는 속성(`target_device_type`·설명)이 중복으로 아플 때). ⚠ 승격 시
   **현행 `SwPackage` 타입이 `SwRelease` 로 개명**되고 새 `SwPackage` 가 생긴다 —
   서버·클라·시안까지 번지는 개명이라 3층이 값을 낸 뒤에 한다.

   **③ 솔루션 구성 폼 → TASK-162 (1번·2번, Master 결정 = A).**
   **조직 → 작업지시서 → 솔루션** 과 **조직 → 작업양식 → 솔루션**, 둘은 **별개 루트**.
   현재 `solutions` 는 둘 다 **참조 0건**이고 작업양식은 **소비처가 아무 데도 없다**
   (시뮬 예약도 안 쓴다 — `origin`·`destination`·`payload_type`·`steps` 를 직접 든다).
   `작업지시서 → 작업양식` 은 **`PackRef` 스텝일 때만**인 조건부 소프트 참조(FK 없음).
   **+ 조직으로 후보 좁히기** — 솔루션 폼이 `organization_id` 를 **받으면서도 그 조직으로
   배경 목록을 안 좁힌다**(`SolutionsView.tsx`). ADR-030 §95 가 *"어떤 쿼리도 조직으로
   행을 숨기지 않는다 — **필터는 사용자가 거는 것**"* 이라 적었고 Option A 채택 사유가
   *"참조는 **필터링 편의**"* 였으니, **이게 조직 라벨의 원래 용도인데 정작 가장 쓸모
   있는 자리에서 안 쓰이고 있다**(Master 지적). 스레딩 8종이 전부 후보 목록이 된다.

   **④ 승격 게이트 → TASK-165. ⚠ 내용 논의가 선행한다 (Master #141 — #140 의
   「제안대로」는 형상 인식이었고, 무엇을 검사할지는 아직 정하지 않았다).** 5칸 중 **셋이
   `true` 하드코딩**(`replay_passed`·`benchmark_passed`·`contract_test_passed`) —
   화면엔 「통과」 초록불이 뜨는데 아무것도 안 본다. 실검사는 `compatibility`(SW 핀 실재)
   와 `layout_integrity`(3겹) 둘뿐. **셋을 `false` 로 내려** 모든 승격이 강제 승인 사유를
   남기게 한다. ⚠ **3줄짜리가 아니다** — E2E 시드가 `force` 없이 승격하고
   `promoted===true` 를 단언하므로(`seed.setup.ts:288`) **E2E 68건이 시드에서 무너진다.**
   시드 + `e2e.rs` + `lifecycle.rs` 가 함께 사유를 달아야 하는 **슬라이스**다.
   Sim2Real 은 새 칸이 아니라 **`replay_passed` 를 시뮬 실행 이력에 결선**하는 것이고,
   우회로(`force_approved` + 사유 필수, BR-SOL-03)는 **이미 정상 작동한다.**

2. **✅ 완료 (#140)** — 미조치 9건(로그인 화면) · 디자인 반영 대기 3건 · developer
   부트스트랩 좌석. 상세 = session_2026-08-05_006.md.

3. **~~1.0.0 예약 — ADR-045 잔여 2건~~ → 대기 목록에서 뺐다 (Master, #140)**

   *"새 공개 리포는 아직 멀었으니 대기에서 뺄 것."* 미룬 게 아니라 **아직 시작할 수
   없는 것**이다 — 새 공개 리포와 CLA 는 **둘 다 공개 리포를 전제**하고(Free+Private
   브랜치 보호 403), 공개 시점은 1.0.0 이다. **트리거 항목으로 ADR-045 §1.0.0 실행
   항목에만 산다** — 여기서는 더 이상 행동 항목이 아니다. ⚠ 현행 리포 삭제 금지와
   직무발명 경계 문서화 선행(AI 의견)도 그 ADR 이 들고 있다.

4. **열린 전선** — B11 관제 심화(주문/임무 다이얼로그 — 오더 축이 섰다) · B15 고급
   traffic · B39 고아 회수 구조화 · TASK-058E 솔루션 라이프사이클 뷰.
   ~~B21 환경 결함 주입~~ → **TASK-164 로 승격 (#141)**.
   **착수 시 첫 출력 = 구조 그림**(메모리 `structure-before-details`).

   **전수 현황 = [work_status_snapshot.md](work_status_snapshot.md)** — **#141 재집계**:
   TASK 원장 **191**(신설 159~165) · 완료율 **59%** · 남은 **76**건 + 이월 대기 **35**건
   (아래 §이월 백로그 표 실측 — 완전 해소 6 · TASK 승격 1 · 대기 35 중 부분 해소 7).
   **1.0.0 을 ①+②로 잡으면 42건.** ⚠ 완료율이 61%→59% 로 내려간 것은 **후퇴가 아니라
   분모가 늘어난 것**이고, 늘어난 7건은 **새 요구가 아니라 「없던 자리」가 이름을 얻은 것**이다.

   ✅ **이월 백로그 표 복원 완료 (#141).** 두 세션 동안 이 문서에 없었다 — `0663d97`(#139 마감)의
   **R1 하베스트가 완료 서사를 걷어 내면서 이 표까지 함께 가져갔다.** `git show 0663d97^:…` 로
   **전문 복원**(아래 §이월 백로그 표). 재발 방지로 §작성/유지 규칙 R1 에 *"이 표는 하베스트
   대상이 아니다"* 를 박았다. ⚠ **#141 의 첫 진단은 틀렸다** — *"B40·B41 이 어느 원장에도 없다"*
   고 적었으나 **항목은 처음부터 표에 있었고 표가 통째로 사라진 것**이었다.

5. **CI 소진** — 리셋 전까지 없다. **리셋 후 첫 푸시는 마커 없이 태워** 밀린 검증을
   회수한다(CI 가 아는 마지막 판정 = 08-03 fmt red). 줄일 자리를 찾으면 **macOS 레그가
   첫 후보**(벽시계 13%, 청구 50%).


### AI 핸드오프 메모 — #133 · #130 · #129 · #128 · #127 원문

- **세션 #133 (2026-08-04, 5건 처리 + CI 정산)**: 상세는 §다음 시작점 ✅완료(#133) + session_2026-08-04_001.md. **핵심 교훈**: ① **선언은 효과가 아니다** — 죽은 `ml:'auto'`(Stack margin 이 덮음)와 로드된 적 없는 Pretendard(테마 선언만)는 같은 클래스다. 스타일·폰트·정렬은 선언을 읽지 말고 **computed/실측으로** 판정한다(#130 의 "출력되지 않는 경고는 없는 경고다"의 화면 판본). ② **증상 축 3택을 들고 가면 Master 가 프레임을 바꾼다** — B35 에서 ⓐⓑⓒ 전부 "얼마나 줄일까"였고, 답은 "왜 다 옮기는가"였다. 선택지를 만들기 전에 **문제의 층위가 맞는지** 먼저 묻는다. ③ **업계 수렴 구조는 검색이 빠르다** — 동영상·게임·이벤트소싱·MCAP 네 갈래가 한 시간 조사로 같은 모양을 냈고, Master 현장 경험(*"rosbag2 몇십 GB"*)이 매체 결정을 즉석에서 갈랐다. ④ **큰 항목은 계획으로 끝내는 것이 이 팀의 관용구가 됐다** — B35·A 슬라이스 둘 다 "설계·계획서까지"(ADR Proposed + TASK 문서)로 재조정됐다. 다음 세션 메뉴 = **TASK-157 / TASK-158**, 둘 다 계획서가 SSOT. ⑤ **CI 는 9/1 까지 없다** — 전 푸시 `[skip ci]`, 로컬 게이트 전량이 대체(이 세션이 그 형태로 완주했다). **다음(#134) = TASK-157 or TASK-158, Master 선택.**
- **세션 #130 (2026-08-02, TLS 관통 검증 + B31 ⓐ)**: 상세는 §다음 시작점 ✅완료(#130) + session_2026-08-02_005.md. **핵심 교훈**: ① **"굴려 보지 않았다"는 결함 목록이 비어 있다는 뜻이 아니다** — 관통은 전건 성립했는데도 검증 행위 자체가 넷을 냈고, 그중 둘(인증서 gitignore · 클라이언트 절차)은 **코드가 아니라 절차의 구멍**이라 어떤 테스트도 잡지 못한다. ② **절차를 쓰는 것과 그 절차의 산출물을 다루는 것은 다른 일이다** — #129 는 `ca.key` 가 위험하다고 문서에 적고도 그 파일이 떨어질 폴더를 막지 않았다. **문서가 만들어 내는 파일이 어디에 떨어지는지 센다.** ③ **출력되지 않는 경고는 없는 경고다** — 출하 사고를 막으려 심은 경고가 기본 로그 레벨 뒤에서 한 번도 안 보이고 있었다. #128(첫 관문이 막혀 뒤가 안 돎)·#129(게이트가 그 코드를 안 고름)에 이어 **같은 클래스 3연속**이고, 이번 축은 *만들어 놓고 출력 경로를 확인하지 않은 것*이다. ④ **안내 문자열도 계약이다** — 배너의 `ws://` 는 주석이 아니라 운영자가 복사하는 줄이었다. 같은 사실을 판정과 안내 두 곳에 두면 갈린다(KB #33). ⑤ **내 프로브가 공허할 수 있다** — `zoneLabels` 는 캔버스 텍스트를 DOM 으로 찾고 있어 **어떤 경우에도 0** 이었다. 하마터면 그 0으로 결함을 보고할 뻔했다. **판정 전에 "이 프로브가 참이 되는 경우가 실제로 있는가"를 묻는다.** ⑥ **대조는 한 번으로 끝나지 않는다** — 첫 TLS 런의 빈 맵을 평문과 비교해 "차이"로 읽었으나, 같은 TLS 형상에서 재현하자 사라졌다(vite 콜드스타트). **차이를 봤으면 조건을 하나만 바꿔 다시 본다.** ⑦ **`| head` 는 여전히 종료코드를 먹는다** — #129 가 적어 둔 함정에 이 세션에서 실제로 한 번 걸렸다(fmt 결과를 파이프의 exit 로 읽을 뻔). **다음(#131) = ②-b2 잔여**(Master 지시 순서 2번, 범위 선택 선행).
- **세션 #129 (2026-08-02, B29 슬라이스 1+2 — 취약점 절차·SBOM + 전송 보안)**: 상세는 §다음 시작점 ✅완료(#129) ×2 + session_2026-08-02_004.md. **슬라이스 2 교훈**: ⓐ **"판정을 어디서 하는가"가 곧 실패 지점이다** — 네 표면이 각자 *"인증서가 있으면 TLS"* 를 구현하면 다르게 판단한 한 곳이 평문으로 뜬다. 그래서 `probe-tls` 하나가 정한다(B23 의 반복을 막는 쪽). ⓑ **끄는 스위치는 반드시 켜진다** — 런타임 `TLS_DISABLED` 를 기각한 이유가 이 한 줄이고, #113 `test-support` 가 같은 장치다. **위험은 문서 경고가 아니라 구조로 불가능하게.** ⓒ **보안 기능은 그 자체보다 딸린 것이 조용히 깨진다** — `PeerAddr` 를 세우지 않았으면 TLS 를 켠 순간 **감사 로그의 클라이언트 IP 가 사라졌다.** 규제가 요구하는 것이 정확히 그 기록이다. 새 계층을 끼울 때는 *그 계층을 통과하던 부수 정보*를 먼저 센다. ⓓ **닿지 못하는 게이트는 못 본 코드에 그린을 보고한다** — `serve` feature 가 CI 에서 한 번도 안 돌고 있었다. #128 이 *첫 관문이 막혀 뒤가 안 돈 것*이라면 이번은 *게이트가 그 코드를 아예 안 고른 것*이다. **게이트를 믿기 전에 그 게이트가 무엇을 컴파일하는지 센다.** ⓔ **양성 대조 없이 통과한 mTLS 는 mTLS 가 아니다** — 인증서 없는 클라이언트가 실제로 거절되는지 확인하지 않으면 *인가가 있다고 믿으면서 없는 상태*로 운영한다. ⓕ **fmt 가 clippy 를 드러내는 것은 재발한다** — #128 과 **글자 그대로 같은 린트**가 또 켜졌다. 포맷 뒤에는 반드시 clippy 를 다시 돌린다. **슬라이스 1 교훈**: ① **"권고 0건"과 "안 보고 있었다"는 다르다** — 도구를 처음 켜자 10건이 나왔다. 없어서 안 보인 게 아니라 **보는 눈이 없었다**. 새 감시 축을 세울 때 첫 실행 결과는 성적표가 아니라 **기준선**이다. ② **자동 게이트는 "고쳐라"가 답이 아닌 경우에 즉시 거짓말을 한다** — 수정본이 없는 것(`rsa`)과 수정본이 하향뿐인 것(`react-router`)이 첫 실행에 이미 있었다. 그래서 게이트를 만들기 전에 **분류 단계**를 먼저 설계한다. ③ **면제는 스위치가 아니라 판정이고, 판정에는 무효화 조건이 붙는다** — *"우리는 MySQL 을 안 쓴다"* 는 영원한 사실이 아니다. 조건 없이 적은 면제는 조건이 바뀌는 날 **아무도 모르게 거짓이 된다**. ④ **막을 수 없는 이유로 막는 게이트는 게이트가 아니다** — #128 의 빨간 CI 와 같은 클래스다. 새 권고 공개는 그 PR 이 만든 일이 아니므로, **알리는 것과 막는 것을 분리**했다. ⑤ **도구를 넣으면 도구도 부품이다** — 부품표 생성기가 스스로 권고를 들고 왔다(shell injection). 절차를 자기 자신에게 먼저 적용한 것이 우연히 가장 좋은 첫 시험이었다. ⑥ **내가 준 선택지의 전제가 틀릴 수 있다** — *"GitHub 비공개 신고 = 지금 실제로 동작하는 유일한 경로"* 라고 적어 승인을 받았는데, **비공개 저장소에는 그 기능이 없었다**(404). 승인 전에 **켜지는지 먼저 확인**했어야 한다. 권한 문제와 기능 부재를 가르는 데는 1분이 들었고, 그 1분을 앞에 쓰지 않아 잘못된 선택지를 드렸다. ⑦ **`| tail` 을 붙이면 종료코드가 파이프의 것이 된다** — `cargo test ... | tail -40` 의 exit 0 은 테스트 통과를 뜻하지 않는다. 검증 결과를 보고하려면 **집계가 남는 형태로** 돌린다. **다음(#129) = Master 지시 대기**.
- **세션 #128 (2026-08-02, B12 robots scope 구현)**: 상세는 §다음 시작점 ✅완료(#128) + session_2026-08-02_003.md. **핵심 교훈**: ① **델타를 전체 교체로 바꾸면 "안 보낸 것"의 뜻이 뒤집힌다** — *안 바뀜* 에서 *없어짐* 으로. 그러면 그 문장에 **주어**가 필요해진다. 말하는 사람이 여럿일 수 있는 계약에서 "이게 전부다"는 반드시 *누구의* 전부여야 한다(KB #53). ② **반례가 이미 환경에 서 있었다** — `robot_assignments: []` 인 `Running(Live)` 는 #127 이 이미 봤고 기록까지 해 뒀다. 새 규칙을 붙일 때는 **지금 데이터에 그 규칙을 먹여 본다**(가설이 아니라 조회). ③ **ADR 이 답을 이미 적어 둔 자리를 먼저 본다** — 주인 키의 근거는 새 설계가 아니라 ③의 *"현장은 여러 솔루션이 나눠 갖는다"* 였다. ④ **미구현은 조용하면 안 되고 소리내면 괜찮다** — `APPLY_QUIESCE` 를 DRAIN 으로 조용히 처리했다면 *멈추지 않은 플릿을 두고 멈췄다고* 답했을 것이다. ⑤ **넓은 트리거가 정교한 영향 분석보다 안전할 때가 있다** — 해시 no-op 이 비용을 없애 주므로, 어느 플릿이 영향받는지 계산해서 **틀리는** 대신 전부 밀고 no-op 이 거르게 했다. ⑥ **되돌리기 기준은 저자성이 아니라 내용이다**(Master 정정) — `cargo fmt` 결과를 *"이번에 내가 안 건드린 파일"* 이라며 되돌렸는데, **그 포맷이 정본이었다.** 리포의 코드는 전부 우리 것이므로 판단은 *향상인가 / 깨졌는가* 로 하고, 무관 churn 걱정은 **커밋 분할**로 푼다. ⑦ **CI 가 2026-07-18(#095) 이후 계속 빨간불이었다** — 첫 관문 `cargo fmt --check` 가 막혀 **clippy·build·test 가 CI 에서 한 번도 안 돌았다.** 매 세션 로컬 게이트만 보고 그린으로 판정해 온 탓에 못 봤다. **푸시 후 `gh run list` 로 결론까지 확인한다.** #128 에서 전량 포맷 + 그때 드러난 clippy 1건 수정으로 해소. **다음(#129) = Master 지시 대기**.
- **세션 #127 (2026-08-02, ADR-039 + F1·F2)**: 상세는 위 ✅완료(#127). **핵심 교훈**: ① **한 RPC 가 카디널리티가 다른 두 일을 하고 있으면 적은 쪽이 못 하게 된다** — `InitFleet` 이 라이프사이클(1회)에 데이터 복제(N회)를 얹은 탓에 반영 경로가 재시작뿐이었다. 이름을 의심하기 전에 **그 안에 든 일의 개수와 주기**를 센다. ② **같은 사실을 두 곳에 박으면 언젠가 갈리고, 고칠 것은 값이 아니라 출처다**(KB #33) — 인테이크에 `LOAD_HANDLING` 을 하나 더 박으려던 첫 충동이 정확히 드리프트를 늘리는 길이었다. ③ **경계에서 "전량"을 보내면 남의 결함이 내 실패가 된다**(KB #34) — 그리고 *"모양이 안 정해졌다"* 는 주석은 **실데이터를 한 번 조회**해 확인한다. 소비자가 이미 규약을 만들어 놨을 수 있다(클라가 lifecycle 로 가르고 있었다). ④ **실환경은 계획을 바꾼다** — ⓑ는 런너가 이미 능력을 줘서 성립하지 않았고, **선언으로 좁히는** 형태로 바꾸자 더 강한 명제가 증명됐다. 검증 시나리오가 안 서면 **더 약한 것으로 물러서지 말고 방향을 뒤집어 본다**. ⑤ **양성 대조 없이 통과한 테스트는 통과한 것이 아니다** — 수정을 끄고 음성 2건이 실제로 실패함을 확인했다(#123·#124 에 이어 3회째 관용구). ⑥ **현장 지식은 표의 빠진 행으로 온다** — 내가 쓴 위임 표는 *나가는* 쪽만 담고 있었고, Master 의 2층→1층 시나리오가 **들어오는 행**을 더했다. 표를 쓸 때 *"이 축의 반대 방향도 적었는가"* 를 묻는다. ⑦ **배타 선택으로 낸 질문이 사실은 옵션일 수 있다** — `DRAIN`/`QUIESCE` 를 양자택일로 물었고 Master 가 *"옵션이야"* 로 정정했다. 현장 요구 둘이 **서로를 배제하는지** 먼저 확인한다. **다음(#128) = Master 지시 대기**.

---

## #146 마무리 하베스트 이관분 (2026-08-09)

> R1 — `project_state.md` §현재 작업 스트림은 **최근 3세션만 본문 유지**(#146 · #145 · #144).
> 초과분 **#143 · #142 · #141** 을 원문 그대로 옮긴다.
> ⚠ **이월 백로그 표는 하베스트 대상이 아니다**(#141 사고 — 그때 표가 통째로 딸려 왔다).

### project_state §현재 작업 스트림 — #143 · #142 · #141 블록 원문

  〔직전〕 **#143 슬라이스 ② 완주** — 아래 축 3 RPC(타사 계약) + 헬스 축. agent 가
  **코디네이터**가 됐고(`Control` 이 거부를 존중), Solution 인바운드 gRPC 47420 이 섰다.
  원문 → [state_archive.md](state_archive.md) `#144 마무리 하베스트 이관분`.
  〔직전〕 **#142 설계 정렬 + ADR-048 + 권한 사다리 정리** — agent 의 정의를 Master 와
  맞추며 범위가 넓어졌고(발견은 입구고 본체는 코디네이션), **ADR-048 Proposed** ·
  **TASK-166 신설** · **권한 결함 3건 수정** · **슬라이스 ① 관통(a+b)**.
  〔직전〕 **걷기를 멈추고 거버넌스를 고쳤다(#141)** — Master 지시로 워크스루를 **보류**하고
  종속성 지도를 재개정한 뒤 **ADR-046**(소프트웨어 3층 · 인스턴스 = 원격 손 · 설치는 사람)을
  Proposed 로 세웠다. 이어서 **남은 MS·TASK·이월을 전수 재스케줄링** — 신설 7건(TASK-159~165) ·
  MS-008 상태 정정 · 이월 3건 등재. **실행은 5단계**(도메인 → agent → 소프트웨어 화면 →
  솔루션 폼 → 시뮬 두 화면), TASK-161 은 언제든, TASK-165 는 논의 선행.
  **다음(#142) = 2단계 TASK-064 `servers/agent` 착수** — 설계는 **ADR-047 이 끝냈다**
  (발견 두 갈래 · 신뢰 = 빌드 서명 키 · 발견은 신뢰가 아니다). 아래 §TASK-064 재개점 참조.
  **⛔ 워크스루 재개는 Master 가 먼저 말한다.**

### AI 핸드오프 메모 — #138 원문 (R1, #146 마감)

- **세션 #138 (2026-08-05, 아이콘 단일화 + ADR-045 + CI 정책 + 디자인 채널)**: 상세는
  §다음 시작점 + session_2026-08-05_004.md. **핵심 교훈**: ① **선언은 효과가 아니다 —
  하루에 세 번 나왔다.** 지워진 글리프(`BotAmrIcon`)를 가리키던 주석 · CI 정책을
  *"여유 있다"* 로 고쳐 쓴 직후 확인된 소진 · 디자인이 *"§7 을 교체했다"* 고 답했으나
  그대로였던 파일. **합의·기록·주석은 산출물을 확인해야 참이 된다.** ② **집계 숫자는
  단위를 물어라** — 사용 지표의 759 는 **실측 분**이고 청구는 배수 적용분(~2,031/2,000).
  화면 하나만 보면 소진되는 날 *"38% 남았다"* 고 결론 낸다. macOS 는 **벽시계 13% 인데
  청구의 절반**. ③ **구조가 그 뒤의 판단을 싸게 만든다** — `icons.ts` 배럴 하나 덕에
  글리프 12건 교체가 한 커밋이었고, 되돌리기도 한 줄이라 **이견을 접는 선택이 저렴해졌다**
  (설비·작업양식). ④ **표를 따르되 두 개만 예외는 드리프트를 다시 만든다** — 1회 표명 후
  접었다. ⑤ **내 첫 집계가 절반이었다** — 아이콘 67종/29파일로 세고 착수했는데 **서브패스
  임포트 9파일을 통째로 놓쳤다.** 세는 방법을 하나만 쓰면 그 방법이 안 보는 것도 놓친다.
  ⑥ **전제 교정이 결정을 가른다** — Master 의 *"상업 사용은 허락받고"* 를 그대로 구현하면
  BUSL 인데, **AGPL 은 허락이 아니라 공개 의무 면제를 판다.** 물어서 갈랐다.
  ⑦ **경계는 글이 아니라 도구가 지킨다** — `Do not allow bypassing` 을 끄면 CLA 봇도
  브랜치 보호도 장식이다(유일 관리자가 Master 다). **다음(#139) = Master 지시 대기.**


### 한 줄 상태 — #145 원문 (R1, #146 마감)


**Build Phase — 시안이 그리다가 없던 축을 찾아냈고, 그것이 화면보다 도메인을 먼저 움직였다 (Green).**
**#145 = TASK-160 슬라이스 0(서버 도메인 정렬) — 계열 실체화 + OS 축(마이그레이션 0031).**
〔착수가 바뀐 경위〕 브리핑에서 *"시안을 요청할까요"* 라고 물었는데 **이미 있었다** —
리포의 `design-context.md` 가 **#141 판**이라 캔버스에서 난 결정 넷을 못 보고 있었다.
정본을 받아 보니 **OS 축**이 서 있었다(Master: *"어느 SW배포 사이트나 OS용 설치파일을
먼저 받게 되는데 (…) 절대적으로 필요"*). ADR-046 이 3층을 정의할 때도, #144 가 설치
경로를 관통시킬 때도 없던 축이라 **화면이 아니라 서버가 먼저 움직였다.**
〔Master 가 내 오류 둘을 잡았다〕 ⓐ **조직 「호스트 상속 + 자물쇠」는 성립하지 않는다** —
한 현장에 조직이 여럿 섞이고(A공장 · B로보틱스 · C로보틱스) HW 회사와 SW 회사가 다를 수
있다. 내가 *"서버를 고쳐야 한다"* 고 보고했으나 **시안이 틀렸고 서버가 맞았다** → 기본값
프리필로 대체. ⓑ **배포 대상 「집합화」는 없는 관문을 지키려던 것** — 실측하니 그 값을
판정에 쓰는 곳은 옛 OTA `/deploy` 한 곳이고 그것도 **부르는 쪽의 자기신고**와 대조한다.
**거르는 것은 OS 하나**고 배포 대상은 라벨이다(철회).
〔0031〕 `sw_packages`(계열 신설) → `sw_releases`(옛 표 개명) → `sw_release_artifacts`(OS별
빌드) → `sw_instances`(**아티팩트를 가리킨다**). **D1 = OS 마다 릴리즈 행이 아니다** —
같은 버전의 두 OS 빌드는 한 판이고, 두 행으로 두면 *"이 버전"* 이 문자열 비교로만 존재한다
(계열이 방금 겪던 결함을 한 층 아래에서 반복하지 않는다).
〔딸려 나온 것〕 **승인이 OS 를 사람에게 안 묻는다** — 후보가 발견 응답에 자기 OS 를 이미
실어 왔고, 원장이 `(릴리즈, 그 OS)` 로 빌드를 집는다. 후보의 `os` 칸이 처음 일한다.
검증 = solution **194** · agent **72+13** · clippy 0 · fmt 0 · tsc 0 · eslint 0 · vitest **197**.
⚠ **실행이 잡았다** — `SUM(bigint)` 은 numeric 이라 캐스트 없이는 **뷰는 서고 조회만 죽는다.**
⚠ **양성 대조** — backfill 이 실데이터로 한 번도 안 돌았음을 알아채고 옛 모양 4행을 심어
태웠다(계열 2 · 릴리즈 3 · 빌드 3 · 설치본 유지). 검증 후 삭제, **원장 delta 0**.
커밋 **4건 푸시**. 💬 **시안 수정 3건이 Master 대기**(`design-context.md` 기재 + 캔버스 write).

**(이전) Build Phase — 검증하는 쪽만 셋이었고, 만드는 쪽을 세우자 그 경로가 처음으로 실물이 됐다 (Green).**
**#144 = ADR-048 Accepted + TASK-064 ③-a·③-b(두 국면 관통) + TASK-149 서명 도구 + TASK-065 결속.**
〔③-b — Master 결정 둘이 설계를 바꿨다〕 **압축 = zip**(*"범용적인 zip"*) · **매니페스트가
릴리즈 압축물 *안*에** 산다(*"파일 이름은 반드시 같아야겠지?"* → `probe-manifest.json`,
루트에 하나). 후자가 메운 구멍은 실재했다 — `sw_packages` 에 설치 절차를 담을 칸이
**하나도 없어서** `InstallCommand.manifest` 를 채울 수 있는 사람이 아무도 없었다. 그리고
안에 두면 **서명이 절차까지 덮는다**(ADR-048 **Amendment 1**). 〔설치 국면〕 순서가 곧
안전이다 — 안전 질의 → **서명 재검증** → 해제 → bat → 기동 → `Alive` → **포인터 이동**.
마지막 한 줄 앞에서 실패하면 도는 것은 여전히 옛 판이고, 되돌릴 재료는 **원장의 옛 줄**이라
Solution 이 닿지 않아도 롤백이 선다. 〔실기동이 또 이겼다〕 order-sim 을 실수로
`insecure-plaintext` 없이 빌드해 넣었더니 **떠서 배너를 찍고 죽었고**, agent 가 10초 기다린 뒤
**스스로 되돌아가 줄을 뺐다** — 계획한 시험이 아니라 실수가 만든 진짜 실패다. 제대로 빌드한
판은 완주했고, **업데이트가 도는 프로세스에 안전을 묻고** 갈아 끼워 포인터에
`previous_version` 이 남았다. ⚠ 그 과정에서 **이름이 세 곳에서 같아야 한다**는 것이
드러났다(원장 · 매니페스트 · 구현체의 자기 확인) — 어긋나면 아래 축이 **옳게 거절**하지만
그 설치본은 정지도 같은 질의를 타서 *"멈출 수도 없는 상태"* 가 된다.
검증 = agent **72+13** · solution **193** · clippy 0(워크스페이스 + serve 엣지 4) · fmt 0 · tsc 0.
Master 승인으로 **ADR-048 을 Accepted 로** 올렸다 — ②(#143)가 아래 축 3 RPC 를 **실물로 세운 뒤**의
승격이라 §Decision 5 는 이미 도는 코드다. 〔오늘의 축 — 만드는 쪽이 없으면 그 검증은 자기 자신에
대한 그린이다〕 서명 검증은 **세 곳**(업로드·배포·설치 전)에 있었는데 **서명을 만드는 도구가 없어**
그 셋을 지나간 실물이 리포에 하나도 없었다. `solution-sign-package`(TASK-149)를 ③-a 와 **한 몸으로**
세우자마자 **계획에 없던 양성 대조**가 나왔다 — 음성 대조로 1바이트 붙인 아티팩트를 그대로 올렸더니
서버가 **BR-SOL-04 로 422** 를 냈다. 〔전송 국면〕 **바이트는 당겨 온다**(D1) — 밀면 페이싱이 보내는
쪽에만 있어 디스크가 모자란 호스트는 거절할 방법이 없고, HTTP URL 로 주면 그 URL 을 지킬 **두 번째
인증 체계**를 발명하게 된다(agent → Solution 은 ②-b 에서 이미 mTLS 로 섰다). `ReleaseDeliveryService`
가 **같은 47420 포트**에 두 번째 서비스로 서고, agent 는 받으면서 해시하고 **자기가 믿는 키로**
검증한 뒤에야 보관한다. **받는 자리와 보관하는 자리를 가른** 것이 요점 — 같은 자리에 쓰면 반쯤 받은
파일이 받아 둔 릴리즈처럼 보인다. **키는 목록**이다(회전 창 — 하나면 회전이 재설치 순서에 의존한다).
〔실기동이 관통했다〕 서명 → 업로드(201) → `agent-serve` → **실제 `Stage` RPC** → 디스크에
`artifact.bin`+`meta.json`. **양성 대조** = 다른 키를 믿는 두 번째 agent 는 거절하고 **잔재를 0으로**
남겼다. 검증 = agent **50+7** · solution **190** · clippy 0(워크스페이스 + serve 엣지 4) · fmt 0.

**(이전) Build Phase — agent 는 심부름꾼이 아니라 대리인이었고, 사다리는 두 곳에서 거꾸로 서 있었다 (Green).**
**#142 = TASK-064 설계 정렬 + ADR-048 신설 + 권한 사다리 전면 정리.** 착수는 TASK-064 구조 그림이었는데
Master 가 *"agent 를 어떻게 이해하고 있나"* 를 물으면서 **제 모델이 좁았음이 드러났다** — ADR-046/047 이 강조한
*"원격 설치의 손"* 으로 읽었으나 INT-006 은 **라이프사이클 코디네이터**라고 적혀 있었고, 빠뜨린 축은
**agent ↔ 관리 대상 SW**(안전 질의·헬스 전파)였다. 〔오늘의 축 — 안전을 아는 쪽과 만드는 쪽이 다르다〕
Master 가 안전 조건 다섯을 열거했는데 **넷은 관제가, 하나는 그 SW 자신이** 안다. 그리고 앞의 넷은
「알기」로 끝나지 않는다 — 로봇을 **안전한 곳으로 보내고 배차를 막아야** 하고 **관제만 그걸 할 수 있다.**
그래서 SW 업데이트가 **오더 축을 탄다**(운영현황 `[+ 주문 추가]` — B11 의 비활성 버튼이 그 자리).
이어서 **전송/설치가 갈렸다**(대역폭 5대씩 vs 안전 순차 — 다른 자원이라 다른 게이트) · **채널이 둘**
(관제 주문 / 솔루션 수동, 경계는 *관제가 지금 통제하는가*) · **아래 축 3 RPC 가 타사 계약**이 됐다.
〔카나리 재프레임〕 *"몇 대만, **개발자·관리자가 옆에 붙어서**"* — **단계가 아니라 행위**라
`rollout_channel`·BR-AGT-03 강제 기계·채널 그룹 관리가 **전부 불필요**해지고 **플래그 하나**만 남는다.
카나리 로봇도 **계속 일한다**(내가 *"관제 밖으로 뺀 로봇"* 이라 왜곡한 것을 Master 가 정정).
〔물리 키가 실결함 3건을 드러냈다〕 운영 모드는 **물리 3모드 키**라 소프트웨어가 못 바꾸고, *"작업을 가진
상태의 수동"* 이 실재한다. 매퍼를 열어 보니 **열쇠 위치가 원장에 도달하지 않는다** — `paused` 면 모드를
안 보고 `Idle`, `Service`(정비 키)는 `Fault`, 비상정지는 **「자동·정상」으로 나가고**, `ManualControl` 이
`Nominal` 이라 **수동 키 로봇에 Fleet 이 배차한다.** → **TASK-166 신설**(신규 설계가 아니라 결함 수정).
〔권한 — 같은 자리에서 두 번째다〕 Master: *"애초에 **단순하고 쉬운 권한관계**를 유지하고 싶어서 4단계
포함관계로 정했다"* · *"**dev/admin** 이면 admin 까지, **dev** 면 admin 도 불가능"*. **실결함 3건**을 찾았다 —
승격(#092)과 호스트 설치(#141)가 `role == "Administrator"` 로 **Developer 를 배제**하고, 패키지 등록은
**Administrator 까지 열려** 있었다. 클라는 `ROLE_PERMISSIONS` 가 **`administrator ⊃ developer`** 로 서 있었고
주석이 *"promote 를 추가하면 이 결정이 무너진다"* 며 **올바른 수정을 막고** 있었다. **단순한 모델이 코드
어디에도 없었던 것**이 뿌리라, 비교를 `role_at_least` 한 곳으로 모으고 클라도 `MINIMUM_ROLE` 표로 바꾼 뒤
**포함관계 불변식 테스트**를 세웠다(그 단언이 없어서 오독이 통과하고 있었다). `authz_sweep` 은 `Tier` 4종이
**실은 3 rung** 이었고, rung 으로 바꾸자마자 **순서 결함 하나를 잡았다** — `Multipart` 추출기가 핸들러보다
먼저 돌아 거부될 호출자가 **업로드를 다 올린 뒤** 판정됐다(게이트를 레이어로 올렸다).
검증 = solution **176/176** · vitest **197** · clippy 0 · fmt 0. 커밋 **4건 푸시**(`490a8b4..5fcf330`).

**(이전) #141 원문** → [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분` (R1 — 최근 3세션 = #145·#144·#142).

**(이전) #140 원문** → [state_archive.md](state_archive.md) `#144 마무리 하베스트 이관분` (R1 — 최근 3세션 = #144·#142·#141).

**(이전) #139 원문** → [state_archive.md](state_archive.md) `#142 마무리 하베스트 이관분` (R1 — 최근 3세션 = #142·#141·#140).

**(이전) #138 원문** → [state_archive.md](state_archive.md) `#141 마무리 하베스트 이관분` (R1 — 최근 3세션 = #141·#140·#139).

**(이전) #137 원문** → [state_archive.md](state_archive.md) `#140 마무리 하베스트 이관분` (R1 — 최근 3세션 = #140·#139·#138).

**(이전) #136 원문** → [state_archive.md](state_archive.md) `#139 마무리 하베스트 이관분` (R1 — 최근 3세션 = #139·#138·#137).


### 다음 시작점 — #147 이전 판(#146 우선 행동) 원문 (R1, #146 마감)

**#147 우선 행동 = 시안 대조(수정본 도착) → 슬라이스 2 · 그리고 TASK-167 착수 대기**

🆕 **TASK-167 신설 (#146, Master 승인)** — 호스트 정체 복구(복제 감지 · **재바인딩** ·
후보 지문). **이월 셋이 한 문제의 세 조각이었다** — B44(재료) · B51(복제) · 재바인딩(본체).
발단은 Master 현장 지식(*"SSD 자체를 카피해서 제조하는 경우도 다반사"* · *"제조업 현장은
말도 안 되는 방법들이 통용된다"*)이고, 결론은 **완벽한 식별자는 없으니 어긋났을 때
사람이 이을 수 있게** 한다는 것. proto·agent 변경 0(①②). **슬라이스 2 와 독립.**

⛔ **F-1 이 철회됐다 (#146 후반, Master)** — 승인 폼의 이름을 **프리필 + 수정 가능**으로
되돌렸다(구현 완료). 이유가 그 자체로 TASK-167 의 발단이다: **복제된 SSD 는 같은 OS
호스트명을 알리므로 이름은 「고칠 필요 없는 값」이 아니라 「사람이 갈라 줘야 하는 값」**이다.
막았던 근거(*"고치면 헬스 보고가 갈린다"*)는 열쇠를 `agent_id` 로 옮기며 이미 닫혔다.
⚠ **시안이 F-1 을 「막음」으로 그렸으므로 그 한 칸을 되돌려야 한다.**

✅ **슬라이스 1 은 #146 에 끝났다** — `entities/sw_operations.rs`(`observe` · `control`).
어느 agent 에게 말하는지는 **`agent_instance_id`** 가 정한다(조직 상속과 같은 줄).
상태는 요청이 아니라 **관측**으로 쓰고, 원장을 쓰는 문장은 `apply_frame` **하나**다.
실기동 관통 2프로세스 + 거절 사유 다듬기 1건. **남은 것 = 설치·업데이트·제거**(Stage +
Install 스트림)와 **강제 종료**(이월 B46) — 슬라이스 2 화면과 함께 간다.

⚠ **캔버스를 먼저 당겨온다** — `design-context.md` 리포 사본은 **#145 판 그대로**다.
#146 은 시안 관련 결정을 냈지만 **사본에 쓰지 않았다**(먼저 받아 얹지 않으면 #145 가
겪은 드리프트를 다시 만든다, CLAUDE.md §디자인 소통 채널).

**#146 이 추가한 시안 변경 3건** (아래 A-1~E 표에 얹는다)

| | 무엇 | 근거 |
|---|---|---|
| **F-1** | **승인 폼에서 「이름」 입력을 뺀다** — 분류·개체·조직만 받는다. 서버는 OS 호스트명 그대로(`DESKTOP-A1B2C3D`), 로봇·설비는 **결속된 개체가 이름을 준다** | Master #146 · 서버 완료 |
| **F-2** | **로봇 모델 · 설비 · SW 계열 폼에 「제조사」 콤보** — 조직 선택기와 같은 모양, 같은 명부. 로봇은 자유 문자열 칸이 **사라진다** | ADR-030 Amd 1 · 서버 완료(계열 폼은 슬라이스 2) |
| **F-3** | **인스턴스 상세의 조직은 읽기 전용** — 그 호스트 agent 에서 상속. `organization_inherited` 가 근거이고, **A-8(조직이 두 곳)이 이것으로 풀린다** | ADR-030 Amd 1 · 서버 완료 |

**그 다음 = 슬라이스 1(원격 조작 REST 표면)** — 아래 #146 우선 행동 원문의 마지막 문단 그대로.


## `#148 마무리 하베스트 이관분` (R1 — 최근 3세션 초과분 원문 이관)

> `project_state.md` §현재 작업 스트림에서 **#144 및 그 이전(③-a) 블록**을 원문 그대로 옮겼다.
> 이관 시점 = #148 마감. 최근 3세션(#148·#147·#146·#145)은 본문에 남는다.

  〔직전〕 **#144 — ADR-048 Accepted + TASK-064 ③ 관통(a+b) + TASK-149 + TASK-065 결속.**
  **③-b 설치 국면 Done** — agent `manifest.rs`·`install.rs`·`peers/book.rs` · 감독자 원장이
  **쓰기 가능**(설치가 `managed.json` 을 남긴다) · Solution **마이그레이션 0030**(결속 FK 2 +
  뷰). **Master 결정 2건** = 압축 **zip** · **매니페스트가 릴리즈 안에**(`probe-manifest.json`,
  루트 하나 · **서명이 절차까지 덮는다** — ADR-048 Amendment 1). **명령의 매니페스트는
  덮어쓰기가 아니다**(다르면 거절). **실기동 4프로세스 관통** = 서명 → 업로드 → Stage →
  Install → 뜨고 `Alive` → 업데이트에서 **도는 프로세스에 안전 질의** → `previous_version`.
  실수로 잘못 빌드한 판이 **진짜 롤백을 한 번 보여 줬다.**
  ⚠ **이름은 세 곳에서 같아야 한다**(원장·매니페스트·구현체 자기 확인) — 어긋나면 정지도
  안 된다. 〔후속 후보〕 설치 시점에 잡기. **다음 = ④ 오더 축 결선**(Fleet 안전 판정 ·
  배차 보류 · `Fleet→Solution`) — ⚠ **TASK-166(모드 축 분리)이 선행**이다.
  〔직전〕 **③-a 전송 국면 + TASK-149.**
  **Master 승인으로 ADR-048 을 Accepted 로 올렸다**(②가 아래 축을 실물로 세운 뒤의 승격).
  산출 = `ReleaseDeliveryService` 신설(Solution, **같은 47420 에 두 번째 서비스**) · agent
  `trust.rs`(회전 창) · `store.rs`(받는 자리 ≠ 보관 자리) · `stage.rs`(당겨 받기) ·
  **`solution-sign-package`**(TASK-149 — 검증기 셋에 만드는 쪽이 없어 **그 경로가 픽스처에서만
  참**이었다, KB #52) · example `stage_once`(실제 호출자는 Solution, 그 화면은 TASK-160).
  **바이트는 당겨 온다**(D1) · **판정은 받는 쪽이** · 실패는 **스트림의 마지막 프레임**.
  **실기동 관통** = 서명 → 업로드 201 → `Stage` RPC → 디스크. **양성 대조** = 남의 키로 서명된
  릴리즈는 거절되고 **잔재 0**. 계약 조각 2건을 ③-b 용으로 심었다(`SafetyBasis` ·
  `instance_config`). **다음 = ③-b 설치 국면**(`manifest`/`install`/롤백 + TASK-065 결속 FK).
  💬 **Master 확인 1건 = 압축 포맷**(zip 권장 vs tar.zst — **타사가 만들 물건의 포맷이라 계약**).
  ⚠ mDNS 크로스 OS · `.github/` 변경 미검증은 **9/1 CI 리셋 후 최우선** 그대로.
  상세 = [tasks/TASK-064.md](../04_implementation/tasks/TASK-064.md) §③-a 실행 기록.
  ⛔ 워크스루 재개는 Master 가 먼저 말한다.

---

## `#149 마무리 하베스트 이관분` — 작업 스트림 #146 · #145 원문 (R1)

  〔직전〕 **#146 — ADR-030 Amendment 1(조직=소유자 · 제조사도 조직) + 마이그레이션 0033
  + 결함 4건.** Master 발의로 **시안 대조 전에 조직 축을 재논의**했고, #145 가 「설치본이
  조직을 각자 든다」를 정당화한 문장(*"조직이 셋 섞이고(솔루션=A공장 · 로봇 개체=각
  제조사)"*)에서 **괄호 안이 갈렸다** — 왼쪽은 소유, 오른쪽은 제조사. **「섞인다」를 만든
  것은 제조사 축**이었다. **ADR-030 자체가 두 읽기를 들고 있었다**(§Context 자유 라벨 vs
  §축 3 소유) — #141 교훈 ①과 같은 부류. 〔결정 3〕 **조직 = 소유자**(집행은 그대로) ·
  **제조사도 조직**(`manufacturer_id` → 로봇 모델·설비·SW 계열, **참조는 UUID·문자열은
  이름**, `organizations.name` UNIQUE) · **설치본 조직은 그 호스트 agent 에서 상속**
  (#145 되돌림, `agent_instance_id` 자기참조 FK + CHECK 로 두 곳 기록 금지).
  **⊕ 승인은 분류를 정하고 이름은 OS 가 준다**(Master) — 서버엔 지을 이름이 없고
  로봇·설비는 결속된 개체가 준다. 〔**결함 4건**〕 ⓐ `apply_frame` 상태 갱신이 **0031
  이후 죽어 있었다**(`si.release_id`·`p.version` = 없는 컬럼, raw SQL 이라 컴파일 통과 +
  프레임 실패는 로그 한 줄) ⓑ 매칭 열쇠가 **이름**이었다(0032 가 옮긴 곳이 한 군데뿐)
  ⓒ+ⓓ **`npx tsc --noEmit` 은 이 프로젝트에서 아무 파일도 안 본다**(빌드는 `tsc -b`) —
  진짜로 돌리자 기존 오류 2건(`common:` 접두사 · 계열의 `version`)이 나왔다.
  검증 = solution **203** · agent **72+13** · vitest 197 · clippy/fmt/eslint 0 ·
  **`tsc -b` 처음으로 0** · backfill 은 **옛 모양 4행을 심어 태워 확인**(원장 delta 0).
  커밋 **6건**(푸시 전). **다음 = 시안 반영 확인**(#146 변경분 3건 추가) **→ 슬라이스 1.**
  상세 = [design_decisions_org_vs_manufacturer.md](../03_design_artifacts/design_decisions_org_vs_manufacturer.md)
  · ADR-030 §Amendment 1.
  〔직전〕 **#145 — TASK-160 슬라이스 0(서버 도메인 정렬) Done + 시안 왕복 8건.**
  **마이그레이션 0031** = 계열 실체화 + **OS 축**(`sw_packages`(계열 신설) → `sw_releases`
  (옛 표 개명) → `sw_release_artifacts` → `sw_instances` 는 **아티팩트를 가리킨다**).
  **0032** = **호스트 분류**(`host_kind`) + **`agent_id` 열쇠** + 분류·결속 상호 CHECK.
  **승인이 이름·분류·개체를 함께 받는다** — winget·apt 로 깔리는 서비스에는 물을 자리가
  없다(Master). 등록이 두 걸음이 됐고(계열 → 릴리즈) 업로드 폼은 **계열 선택 + OS 선택**.
  검증 = solution **195** · agent **72+13** · clippy/fmt/tsc/eslint 0 · vitest **197** ·
  `openapi.json`+클라 타입 재생성. 커밋 **9건 푸시** · 워킹트리 clean.
  ⚠ **실행이 둘을 잡았다** — `SUM(bigint)`=numeric(뷰는 서고 조회만 죽는다) ·
  **backfill 이 실데이터로 안 돌았다**(옛 모양 4행을 심어 태워 확인, 원장 delta 0).
  **이월 신설 B45**(호스트 1급화 — 트리거 도래) · **B46**(agent 가 프로세스 목록을 본다 →
  「멎었다」와 「안 돈다」를 가르고 강제 종료가 열린다).
  **다음 = 시안 반영 확인 → 슬라이스 1(원격 조작 REST 표면).**
  상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md) ·
  `03_design_artifacts/design-context.md` §지금 고칠 것.
  〔#144 이하〕 → [state_archive.md](state_archive.md) (`#148 마무리 하베스트 이관분` · `#146 …` · `#145 …`).

---

## #150 마무리 하베스트 이관분 (2026-08-10)
> R1 — `project_state.md` 는 **최근 3세션**(#150 · #149 · #148)만 본문에 둔다. 아래는 그 창을 벗어난 원문이다.
> ⚠ **이월 백로그 표는 하베스트 대상이 아니다**(#141 재발방지) — 그 표는 `project_state.md` 에 그대로 있다.

### 활성 Task 셀 — #147 꼬리

〔직전 #147〕 **TASK-160 슬라이스 2(화면 3탭) + TASK-167 ①②③ + 강제 종료 등급.** 〔슬라이스 2〕 ADR-046 3층이 그대로 탭 셋 — `SoftwareView` 셸이 **탭을 건너 살아남는 좁힘**을 들고, 드릴다운이 그것을 세운다. 서버 1건 신설 = **`POST /sw-instances/{id}/install`**(Stage→Install 두 스트림을 소화하고 **마지막에 재관측** · OS 관문은 agent 에 붙기 전에 난다). 〔TASK-167〕 **①복제 감지**(UDP 스윕 열쇠가 `agent_id` 하나여서 복제분이 **조용히 덮어써지고 있었다** → `(id,주소)` + `fold_clones`) · **②재바인딩**(정체를 잃은 호스트를 옛 행에 잇는다 — 딸린 설치본은 손대지 않아도 살아난다) · **③후보 지문**(`GetHostInfo` 신규 + `probe-system.platform()` + 마이그레이션 **0034** 지문 저장 + **MAC 겹침 대조 제안**). 〔**실행이 잡은 결함 3건**〕 클라 RBAC 표에 **developer 칸이 없어** Administrator 에게 **버튼은 보이고 요청은 403** 이었음 · 조직 상속 표기가 **`<p>` 안에 `<div>`** 를 넣어 DOM 중첩을 깼음(정적 게이트는 전부 초록) · 마이그레이션 개수 상수 가드. 〔**Master 결정 2**〕 **강제 종료 = developer 전용**(`solution:forceStop` — 안전 질의를 건너뛰는 유일한 조작) · **리눅스 컨테이너로 검증**(`deploy/Dockerfile.agent` — 한 호스트에서 못 만드는 복제 조합을 만든다). 검증 = solution **210** · agent 72+13 · probe-system 32 · vitest **198** · clippy/fmt/tsc/eslint 0. 커밋 **10건 푸시** · 워킹트리 clean |
| 상태 | **Green** — **TASK-166 Done (#150, ①~④).** 다음 = **TASK-064 ④ 오더 축**(선행이 완전히 풀렸다) 또는 **TASK-169 운반물 보유 잠금**. ⚠ **`serve` 피처 3종**(fleet·order-sim·agent)은 `--workspace` 밖이라 **손으로 챙긴다** — 9/1 CI 리셋 후 최우선에 추가. 〔직전 #149〕 **#149 표현 정리 완료(전 표면 0건).** 〔#148〕 TASK-166 슬라이스 ①② Done(2222 그린). **축을 나누자 접혀 있던 「없는 값」이 드러났다** — VDA5050 경로에서 비상정지가 생성 불가(결정거리 ①, 슬라이스 ③) · 로봇 층이 **같은 혼합을 그대로** 들고 모드를 SW 가 거부할 수 있는 전이로 취급(**TASK-168 신설**). **다음 = 슬라이스 ③ 표면**(`safetyState` 수용 + 로스터 서열 모드 최상위 + `RobotLive` 확장) **→ ④ 화면**(모드 색 — 💬 시안 대기) **→ TASK-064 ④**. ⚠ 모든 푸시에 `[skip ci]`(9/1 리셋 전) |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-08-10 (#150) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-08-10_001.md (#150) |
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

### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — 접힌 축을 펴자 「아무도 만들지 않던 값」이 실제로 만들어졌다.**
**#150 = TASK-166 슬라이스 ③(표면).** #148 이 축을 갈라 놓고 *"실AGV 비상정지가 도달할 수
없다"* 를 진단했고, ③ 이 그 통로를 뚫었다 — `safetyState` 를 받자 **에러 없이 비상정지만 걸린
로봇**이 처음으로 원장에 선다. 규격이 **해제 주체까지**(현장/원격) 주므로 화면이 *"무엇을
눌러야 하나"* 를 가를 재료도 함께 왔고, 그것은 **판정 축에 넣지 않았다**(판정의 답은 한 비트).
〔**저자를 물으면 축이 갈린다**〕 초안은 Circuit Breaker(연속 실패 제외)를 `Offline` 에 접으려
했는데, **저자 테스트**를 대자 바로 갈렸다 — 통신 없음은 **사실**이고 연속 실패 제외는
**관제 자신의 판정**이다. 접었으면 *"연락이 안 된다"* 와 *"우리가 뺐다"* 가 한 칸이 되고
운영자가 할 일이 정반대인데 화면은 같은 말을 했을 것이다. **상태 어휘를 5→9 로 넓히는
슬라이스에서 저자가 다른 값을 하나 더 섞는 것은 같은 병의 재발**이라 이월로 보냈다(B53).
〔**Master 현장 지식이 허용 한 줄의 구멍을 찾았다**〕 *"운반물이 로봇 위에 있으면 …… 치우기
전까지는 새 작업을 할당받을 수 없어."* 실측하니 그대로 뚫려 있었다 — 강제 취소가
`current_task` 를 지우면 **짐 실은 로봇이 할당 풀에 돌아온다**. §3 의 「허용 한 줄」이 완결됐다고
적은 것이 틀렸다: **「작업이 없다」와 「손이 비었다」는 다른 사실**이다. 그리고 해소는
**관제 화면에서 사람이 푸는 것**이 정상 경로다 — *작업자가 지나가는 로봇을 세우고 운반물을
가져가는* 일은 **어느 관측층도 못 본다**(TASK-169 신설, B26 승격).
〔**피처 밖은 검사 밖이었다**〕 `serve` 가 **#148 이후 컴파일되지 않았다** — 지워진
`RobotRunState::Avoiding` 을 `serve.rs` 가 쓰고 있었고, **기본 피처가 아니라 `--workspace` 가 그
파일을 한 번도 안 봤다.** #148 의 「2222 통과」는 참이지만 **gRPC·WS 표면 전체가 그 숫자 밖**이었다.
`ci.yml` 은 이 피처를 따로 돌리게 돼 있으나 **CI 가 8/5부터 죽어 있다.** 검증 명령은 **두 줄**이다.
검증 = 기본 **2241** + **serve 209** · clippy 양쪽 0 · fmt 0 · `tsc -b` 0 · vitest **198**.
〔직전 #149〕 **판별이 정리의 절반이었다.**
**결정과 실측은 하나도 바꾸지 않았다** — 98° 케이블 랩 · 빈 뱅크 의미 · 브레이크 장착 3분류 ·
`L1 && !R1` 게이팅 · BMS 6그룹 · DWA Critic 매핑이 전부 살아 있고 근거만 **규격 · 공개 자료 ·
현장 관례**로 바뀌었다. 〔**판별이 절반**〕 검출 43건 중 **27건이 우리 옛것**이었다(우리 옛
`/rewind` · B11 이전 직선 경로 · Nav2 가 스스로 NavFn·DWA 를 그렇게 분류한 것 · 우리 Storybook
격하) — **전역 치환했으면 전부 망가졌다.** 〔**스위프가 목록을 이겼다**〕 검증 스위프가 내
열거 목록의 구멍을 **두 번** 메웠다(`TASK-103` 누락 · 이력 1차 패스 소문자형 잔여).
**목록을 믿지 말고 스위프를 돌린다.** 〔**MS-004 가 핵심이었다**〕 제목줄이 마일스톤의 **존재
이유**를 잘못 적고 있었다 — Phase 구조를 보면 실제로 한 일은 **골격에 없던 정밀 제어를 채운
것**이다. 〔**도구**〕 `python` 이 없던 게 아니라 **PATH 의 `python` 이 MS Store 스텁**이었다
(#146 의 perl 구분자 사고를 구조로 차단).
〔직전 #148〕 **접혀 있던 축을 나누자 그 안에 「아무도 만들지 않는 값」이 있었다.**
**#148 = TASK-166 슬라이스 ①②(로봇 상태 축 분리) + `docs/safety/` 신설 + 상태 모델 대조.**
한 칸이 세 축을 담고 있었고(`RobotOperatingMode` 8값), 그 이름이 **한 축을 약속하고 세 축을
들었다**. 갈랐다 — **모드**(사람이 물리 키로, SW 는 읽기만) · **실행 상태**(전부 진행형) ·
**이상** · **+ `paused` 불** · **+ `prev_*`**(원장이 이력을 든다). 작업 할당은 **허용 한 줄**이
됐다(*자동 ∧ 이상 없음 ∧ 손 빔*) — 거부 목록을 버렸으니 새 값이 붙어도 안전한 쪽에 선다.
**어휘는 우리가 지어낸 것이 아니었다** — Master 지시로 찾아보니 ISO 3691-4 가 automatic /
manual / maintenance 를 정의하고, **IEC 60204-1 §9.2.3.5** 가 *"각 위치 잠금 · 위치당 하나의
모드 · 선택만으로 기동 금지"* 를 요구한다. Master 의 *"왜 다 키버튼으로 만들까"* 가 **규격
요구였다.**
〔**나누자 보인 것 2건**〕 ⓐ **실AGV 비상정지가 도달할 수 없다** — VDA5050 은 그것을
`safetyState` 로 말하는데 우리 타입에 그 필드가 없고, `RobotFaultState::EmergencyStop` 은
**시뮬 경로에서만** 생긴다. 접힌 축이 *"그 값을 아무도 못 만든다"* 를 가리고 있었다.
ⓑ **로봇 층이 같은 혼합을 그대로 든다** — `probe-robot::RobotInternalState` 8값이고
`can_transition_to(ManualControl)` 이 **false 를 낼 수 있다**(사람이 돌린 열쇠를 SW 가 거부할 수
있다는 뜻이라 틀렸다) → **TASK-168 신설**.
〔**얻은 판단 도구 3개**〕 **시제**(진행형이면 실행 축, 과거분사는 아니다 — Master) ·
**저자**(사람 / 관제 / 로봇 중 누가 정하나) · **`*` 테스트**(전이도에 「모든 상태에서 떨어지는
화살표」가 필요하면 그건 전이가 아니라 **다른 축**이다). 옛 전이도의 `* → ManualControl` 이
이미 그 증거였는데 그 표기를 결함의 흔적으로 읽는 눈이 없었다.
〔**Master 교정 6건**〕 「키」→운영 모드 · 「배차」→**작업 할당**(차량 형상 전제라 고정 로봇에
못 쓴다) · 판정은 정상만 · **시제**로 `paused` 분리(진행형 축에 과거분사는 안 든다) ·
⚠ **VDA5050 을 논거로 앞세운 것** — 층을 갈라 쓴다(안전·모드=ISO/IEC · 전선 하한선=VDA5050 ·
**도메인 축=우리**. 관제는 프로토콜보다 많이 안다) · ⚠ **우리 문서에 다른 시스템 참조를 남기지
않는다** — 세션 중 내가 설계 근거를 그쪽 인용으로 세웠고 **푸시 전에 전건 걷었다**. 근거를
규격·우리 실측·현장 지식으로 재구성했고 **결론은 하나도 바뀌지 않았다**. 스타일이 아니라
**IP 경계 문제**다. 〔후속〕 리포에 **선재하는 참조들**은 손대지 않았다 — 정책 적용 범위는
Master 판단(세션 로그 #148 §13).
〔**마감 결론 3건**〕 **`HealthGrade` = 부품 수명 KPI 로 재정의**(은퇴 → 신설 두 걸음 · 첫 입력은
BMS `soh` 로 이미 있다 · 틱 프레임 아니라 시계열 축) · **`Reserved` 첫 소비자는 충전 스케줄러**
(⏸ 다음 세션 · 실측: 충전 정책이 `!available` 이면 건너뛰어 **선제 예약을 안 한다** · ⚠ **기아
위험 미확인**) · **안전 상태는 우리 것이 이미 있고 계약에서만 끊겼다**(`AlarmGrade` 5단계 +
`SafetyZone` 래치/자동복귀) → **B20 은 「발행자 부재」가 아니라 「배선 부재」**다.
〔다음〕 **슬라이스 ③ 표면**(`safetyState` 수용 + 로스터 서열 + `RobotLive` 확장 +
`HealthGrade` 은퇴 판단) → ④ 화면(💬 모드 색 시안 대기) → **TASK-064 ④**.

### 한 줄 상태 — #147

〔직전 #147〕 **TASK-160 슬라이스 2(화면 3탭) + TASK-167 ①②③ + Master 결정 2건.**
ADR-046 의 3층이 그대로 탭 셋이 됐고, 셸이 **탭을 건너 살아남는 좁힘**을 든다 — 셋이
서로를 계속 되묻기 때문이다. 화면을 붙이자 **부를 자리가 없는 버튼**이 드러나
`POST /sw-instances/{id}/install` 이 섰고(Stage→Install → **재관측**), 정체 축에서는
**한 호스트에서 만들 수 없던 조합**이 Master 제안대로 리눅스 컨테이너로 만들어졌다.
〔TASK-167 셋〕 **①복제 감지** — UDP 스윕이 `agent_id` 하나로 키를 잡아 복제된 두 대 중
나중에 답한 쪽이 **조용히 덮어쓰고 있었다**(두 번째 기계는 화면에 없었다). **②재바인딩** —
정체를 잃은 호스트를 옛 행에 잇는다; 딸린 설치본은 `agent_instance_id` 가 **행을 가리키지
정체를 가리키지 않아** 손대지 않아도 살아난다. **③후보 지문** — `GetHostInfo` 신규 +
마이그레이션 0034 + **MAC 겹침 대조**. 사양은 같은 모델 열 대에서 전부 같아 혼자서는
아무것도 못 가른다.
〔**실행이 잡은 것 3건**〕 정적 게이트가 전부 초록인 채로 — 클라 RBAC 표에 **developer 칸이
없어** Administrator 에게 **버튼은 보이고 요청은 403** 이었고, 조직 상속 표기가 `<p>` 안에
`<div>` 를 넣어 DOM 중첩을 깼다. 도커는 **재시작마다 MAC 을 새로 뽑는다**(B43 사실).
〔Master 결정 2〕 **강제 종료 = developer 전용**(안전 질의를 건너뛰는 유일한 조작) ·
**리눅스 컨테이너로 검증**.
⚠ **슬립 1건** — TASK-167 커밋에 `[skip ci]` 를 빠뜨려 **red run 2건**이 쌓였다(잡은 3초
만에 죽었고 코드와 무관하다).
〔다음〕 **TASK-166 모드 축 분리**(TASK-064 ④ 의 선행) 또는 헬스 프레임 정적 셋 정리.

### 현재 작업 스트림 — #147

  〔직전〕 **#147 — TASK-160 슬라이스 2 + TASK-167 ①②③.** 〔슬라이스 2〕 소프트웨어가
  **탭 셋**이 됐다(계열 → 릴리즈 → 설치본). 셸이 좁힘을 들고 드릴다운이 세운다.
  `SwPackagesView.tsx` 는 **이름과 달리 릴리즈 화면**이어서 `SwReleasesPanel` 로 제자리에
  놓았다(0031 개명이 파일 이름까지 오지 않았다). 서버 1건 = **install 라우트**(화면이 계열과
  버전만 고르고 **OS 는 원장이 든다** — §D3 을 화면에 복제하지 않는다). 시안 5종 중 **넷은
  `*` 로 남는다**: 상태 어휘가 원장 4종이라 **강제 종료는 열릴 상태가 없고**(B46), 제거는
  원장 삭제일 뿐이다. 〔TASK-167〕 ①복제 감지 ②재바인딩 ③후보 지문 — 셋 다 실기동 관통.
  ③ 은 **승인·조회·재바인딩 세 자리에서 지문을 적고**(건강할 때 적어야 잃었을 때 쓴다)
  MAC 겹침으로 대조해 `score 100 · reasons[mac:1,cpu,cores,memory,disk]` 를 냈다.
  〔검증 방식이 바뀌었다〕 Master 제안으로 **리눅스 agent 컨테이너**를 지어(`deploy/Dockerfile.agent`)
  같은 `agent-id` 를 공유하는 2대를 다른 루프백 주소에 게시했다 — 한 호스트에서는
  만들 수 없는 조합이고, 그 실행이 **B43 결정거리 3건**을 미리 알려 줬다(mDNS 가 NAT 를
  못 넘는다 · 호스트명이 컨테이너 id 다 · **재시작마다 MAC 이 바뀐다**).
  ⚠ **`[skip ci]` 누락으로 red run 2건** — 앞선 세 푸시는 붙였고 네 번째에서 빠졌다.
  리셋(9/1) 전까지는 판단하지 말고 전부 붙인다.
  상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md) §슬라이스 2 ·
  `task_registry` TASK-167 행.

### 다음 시작점 — #147 · #146 우선 행동 원문

**#147 우선 행동 원문 (완료)**

**#147 우선 행동 = TASK-160 슬라이스 2 (소프트웨어 화면 3탭)**

✅ **시안 확인 완료 (#146 마감).** 캔버스 산출물에서 **실측**했다 — S-1 이름 칸이 입력 +
프리필로 돌아왔고(옛 흔적 0건), S-2 설명이 한 문장이 됐고, S-4 「한글 이름」은 상세·목록
부제목 **둘 다 걷혔다**(남은 1건은 제거 사유 주석). **시안 3탭이 안정됐다.**

**착수 순서 — 시안을 먼저 통째로 읽는다.** `SwPackageMasterDetail.dc.html`(112KB) ·
`SwPackageUploadDialog.dc.html` 을 캔버스에서 받아 읽고 시작한다. #145 가 사본만 읽고
계획을 세웠다가 틀렸고, #146 의 내 컨텍스트에는 시안이 **조각으로만** 들어와 있었다.

| | 만들 것 | 서버 |
|---|---|---|
| ① | **패키지 탭** — 계열 목록 + 상세(제조사 · 설명 · 릴리즈 수 · 최신 버전 · 지원 OS · 설치본 수) + **계열 등록 폼** | ✅ `sw_packages_list` · `POST /sw-packages` |
| ② | **릴리즈 탭** — `(계열, 버전)` 목록 + OS별 아티팩트 + 업로드 다이얼로그(계열 선택 + OS) | ✅ `sw_releases_list` |
| ③ | **인스턴스 탭** — 설치본 목록 + 상세 + **원격 조작 줄** + agent 발견/승인/수동 등록 | ✅ 슬라이스 1(`observe`·`control`) · `agent-discovery` |

**⚠ 함께 처리할 것 3건**
- **설비 화면의 「계약 준비 중」 문구** — `equipments.detail.instancesDeferred` 가 *"서버가
  확장되면"* 이라고 말하는데 #146 이 **「안 만든다」로 종결**시켰다. 로케일 3개국어 한 줄씩.
- **`*` 표기 재점검** — 슬라이스 1 이 `observe`·`control` 계약을 세웠으므로 시안의 그 자리
  `*` 가 걷힌다. **아직 없는 것** = 제거 · 릴리즈 노트 · 에이전트 버전 · **강제 종료**(B46).
- **인스턴스 조직 읽기 전용**(F-3) — 뷰가 `organization_inherited` 를 이미 싣는다.

**그 다음 후보 (슬라이스 2 와 독립)**
- **TASK-167** 호스트 정체 복구 — 복제 감지(`merge` 열쇠) · **재바인딩** · 후보 지문(B44).
  proto·agent 변경 0(①②). **Master 승인 완료**, 착수 시점만 남았다.
- **TASK-064 ④** 오더 축 결선 — ⚠ 선행 = **TASK-166**(모드 축 분리).

⚠ **9/1 CI 리셋 후 최우선 4건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031·0032·0033 을 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres 를 붙여
통합 78건이 실제로 돌게 — `PROBE_REQUIRE_DB=1` 을 함께 걸지 않으면 붙여 놓고도 스킵한다).
---

**#146 우선 행동 원문 (Master 확정 #145 마감 — A~E 표는 아직 유효하다)**

> *"디자인 반영하고 확인하는 절차부터 내일 시작하자."*

**시안이 먼저다.** #145 후반에 시안 수정 요청이 **여덟 건**으로 늘었고 그중 넷은 세션
중에 이미 반영·확인됐다(조직 자물쇠 · 배포 대상 미결 표시 · 설치된 SW 패널 · 설치 폼
잔존). **남은 것은 캔버스에서 받아 대조한다** — 사본만 읽고 계획을 세웠다가 한 번 틀린
것이 이 세션 초반이다.

| | 확인할 것 | 근거 |
|---|---|---|
| A-1 | 「분류」 칸(로봇·설비면 개체 병기) + 검색 · **빈 값은 `—` 하나**(부정문 금지) | 서버 계약 있음(0032) |
| A-2 | ⛔ 설치 폼의 기계 선택이 **빠졌는가** | Master 되돌림 |
| A-3~6 | 상태별 활성/비활성 · 칩 5종 · 강제 종료 · **상태 확인** | 최종 표 = `design-context` §기동·정지 |
| A-7 | 승인 폼의 **이름 + 분류**(+개체) | **서버 완료** — 0032 + 승인 API |
| A-8 | 상세 구성 정리(조직이 두 곳에 있던 문제) | 묶음·순서는 디자인 판단 |
| B-1 | 조직 통계 카드 **8 → 9** | #141 요청, **아직 미반영이었다** |
| C·D | 로봇·설비 상세의 읽기 전용 줄 + 링크 | §3·§4 결정 완료 |
| E | `icon-map` 글리프 8종 | 계열·릴리즈·인스턴스·발견·기동·정지·강제 종료·분류 |

**그 다음 = 슬라이스 1(원격 조작 REST 표면).** agent 쪽 RPC 는 #142~#144 에 **이미
있고**(발견·승인 · 기동/정지 · Stage/Install · 헬스) **화면이 부를 REST 만 없다.**
`observe_state` 를 다시 부르는 「상태 확인」 한 자리가 그 첫 칸이다.

⚠ **9/1 CI 리셋 후 첫 푸시에서 확인할 것 2건은 그대로다** — mDNS 크로스 OS ·
`.github/` 변경. 그리고 **0031·0032 는 CI 가 한 번도 안 봤다.**

---

## 이관분 (#151 마무리 하베스트, 2026-08-10)

> `project_state.md` §현재 작업 스트림의 **최근 3세션 초과분**(#148). R1 규칙 — 원문 그대로.

  〔직전〕 **#148 — TASK-166 슬라이스 ①② (로봇 상태 축 분리).** 한 칸이 세 축을 담고 있었고,
  그 이름이 **한 축을 약속하고 세 축을 들었다**. 갈랐다 — **`RobotModeState`**(사람이 물리 키로 ·
  SW 는 읽기만) · **`RobotRunState`**(전부 진행형 4값) · **`RobotFaultState`** · **`paused` 불** ·
  **`prev_*` 네 칸**(원장이 이력을 든다). 작업 할당은 **허용 한 줄**이 됐다 —
  `mode.is_automatic() && fault.is_clear() && current_task.is_none()`.
  **어휘는 규격에서 왔다** — ISO 3691-4(automatic/manual/maintenance · `maintenance` 는 고장이
  아니라는 것이 **규격 문장**) + **IEC 60204-1 §9.2.3.5**(각 위치 잠금 · 위치당 하나의 모드 ·
  선택만으로 기동 금지). Master 의 *"왜 다 키버튼으로 만들까"* 가 **규격 요구였다** →
  **`docs/safety/` 신설.**
  〔**결함 4건 수정 + 새로 2건 발견**〕 ⓐ `paused` 가 모드를 지우던 것 · ⓑ 정비 키를 고장으로
  보던 것 · ⓒ **수동 로봇에 작업이 할당되던 것** · ⓓ E-Stop 이 「자동·정상」으로 나가던 것.
  그리고 **축을 나누자 「아무도 만들지 않는 값」 2건**이 드러났다 — **실AGV 비상정지가 도달 불가**
  (`safetyState` 미수용) · **로봇 층이 같은 혼합을 그대로 든다**(TASK-168 신설).
  〔**얻은 판단 도구 3개**〕 **시제**(진행형이면 실행 축, 과거분사는 아니다) · **저자**(사람/관제/
  로봇) · **`*` 테스트**(전이도에 「모든 상태에서 떨어지는 화살표」가 필요하면 그건 다른 축이다).
  〔**Master 교정 6건**〕 「키」→운영 모드 · 「배차」→**작업 할당**(차량 형상 전제) · 판정은 정상만 ·
  시제로 `paused` 분리 · **VDA5050 을 논거로 앞세운 것**(층을 갈라 쓴다 — 안전·모드=ISO/IEC ·
  전선 하한선=VDA5050 · **도메인 축=우리**) · ⚠ **우리 문서에 다른 시스템 참조를 남기지 않는다**
  (제가 심은 것 전건 걷고 근거를 규격·우리 실측·현장 지식으로 재구성. **IP 경계 문제**).
  〔**마감 결론 3건**〕 **`HealthGrade` = 부품 수명 KPI 로 재정의**(은퇴 → 신설 두 걸음 · 첫 입력은
  BMS `soh` 로 이미 있다) · **`Reserved` 첫 소비자는 충전 스케줄러**(⏸ 다음 세션) ·
  **안전 상태는 우리 것이 이미 있고 계약에서만 끊겼다**(`AlarmGrade` 5단계 + `SafetyZone`) →
  **B20 은 「발행자 부재」가 아니라 「배선 부재」**다.
  검증 = **2222 통과 · 0 실패** · clippy/fmt 0 · openapi+클라 재생성 · `tsc -b` 0. 커밋 **6건**.
  상세 = [tasks/TASK-166.md](../04_implementation/tasks/TASK-166.md) ·
  [design_decisions_robot_state_axes.md](../03_design_artifacts/design_decisions_robot_state_axes.md).

---

## 이관분 (#154 마무리 하베스트, 2026-08-12)

> R1 하베스트 — `project_state.md` 현재 작업 스트림에서 최근 3세션(#154·#153·#152) 초과분(#151)
> 원문 이관. ⚠ **이월 백로그 표는 하베스트 대상이 아니다**(#141 재발방지).

### project_state 현재 작업 스트림 — #151 원문

- **#151 — TASK-167 잔여 · TASK-168 · TASK-064 ④-a.**
  〔**헬스 프레임**〕 정적 셋(`core_count`·`memory_total_bytes`·`disk_total_bytes`)이 **매 틱**
  나가는데 Solution 은 `degraded_reason` 하나만 읽고 있었다 → 위 축에서 빼고
  **`host_info_revision` 한 칸**으로. 리비전 **생산자를 하나로**(`hostinfo::revision`) —
  둘이면 프레임은 *"안 바뀌었다"* 하고 조회는 다른 값을 준다. ⚠ **아래 축은 총량 유지**
  (관리 대상은 이 숫자로 부하를 덜고 `GetHostInfo` 통로가 없다). **TASK-167 종결.**
  〔**TASK-168 로봇 층**〕 실사가 진단보다 컸다 — **8값 중 넷은 아무도 안 만들었고**, 그중
  `ManualControl` 은 **미완이 아니라 결함**이었다: teleop 이 ADR-018 hold-to-run 으로 이미
  도는데 런타임 상태를 안 건드려 **사람이 몰고 있어도 `can_dispatch()` 가 참**이었다.
  옛 전이표의 「어디서든」 예외 3줄이 그 증거(= 이상 둘 + 모드 하나). 세 축 분리 + **허용
  한 줄** + `NotDispatchable` 이 **축을 이름으로** 말한다 + **teleop 결선**(놓으면 **직전
  모드로** — 무턱대고 자동이면 정비 중인 기계가 조이스틱 한 번에 자동이 된다).
  ⚠ **배선이 결함이었다** — 도메인도 teleop 도 멀쩡했고 둘 사이에 선이 없었다.
  **재현 실측**(선을 끊으니 끝단 테스트 FAILED → 되돌리자 통과, diff 0).
  〔**TASK-064 ④-a 오더 축**〕 **오더 = 원하는 것**(Master) → `OrderIntent` 4변형이
  **포트에 한 벌**. **이동 주문이 실제로 접수된다** — MES 사전 이동(*"20초 뒤 물건 나오니
  미리 이동해 있어"*)이 옛 계약에선 `payload_type is required` 로 튕겼다. 계획·판정·이름이
  **종류별로** 갈렸고, 미션 `source` 가 `intent` 를 통째로 들어 **무슨 주문이었는지**까지 남는다.
  전선은 `kind` 기본값이 운반이라 **상위 시스템 0 변경**.
  ⚠ **같은 실수 3번** — 보류 맵(미션이 이미 한다) · 안전한 곳(오더 칸으로 물음) · 작업양식
  (조회로 풀려 함, **`InitFleet` 이 이미 기준정보를 넘긴다**). 메모리에 있는 교훈에 또 걸렸다.
  ⚠ **측정이 Master 판단을 흔들었다** — 「146곳」은 order-sim 자기 타입이었고 실제 소비처는
  **5파일 한 크레이트**. **파일별로 쪼개기 전엔 합계를 보고하지 않는다.**
  검증 = 기본 **2256** + serve **212·55·91** · clippy·fmt 0. 커밋 **6건**.
  상세 = [tasks/TASK-168.md](../04_implementation/tasks/TASK-168.md) ·
  [design_decisions_robot_layer_axes.md](../03_design_artifacts/design_decisions_robot_layer_axes.md) ·
  [design_decisions_sw_update_order.md](../03_design_artifacts/design_decisions_sw_update_order.md).

---

## 이관분 (#155 마무리 하베스트, 2026-08-14)

> R1 하베스트 — `project_state.md` **한 줄 상태**가 #150 시절에서 갱신이 멈춰 있어(#151~#155 드리프트)
> #150·#149·#148 서사를 원문 이관하고 본문을 #155 요약으로 재작성. 현재 작업 스트림에서 최근 3세션
> (#155·#154·#153) 초과분(#152 메타 세션)도 이관. ⚠ **이월 백로그 표는 하베스트 대상이 아니다**(#141 재발방지).

### project_state 한 줄 상태 — #150·#149·#148 원문

**Build Phase — 접힌 축을 펴자 「아무도 만들지 않던 값」이 실제로 만들어졌다.**
**#150 = TASK-166 슬라이스 ③(표면).** #148 이 축을 갈라 놓고 *"실AGV 비상정지가 도달할 수
없다"* 를 진단했고, ③ 이 그 통로를 뚫었다 — `safetyState` 를 받자 **에러 없이 비상정지만 걸린
로봇**이 처음으로 원장에 선다. 규격이 **해제 주체까지**(현장/원격) 주므로 화면이 *"무엇을
눌러야 하나"* 를 가를 재료도 함께 왔고, 그것은 **판정 축에 넣지 않았다**(판정의 답은 한 비트).
〔**저자를 물으면 축이 갈린다**〕 초안은 Circuit Breaker(연속 실패 제외)를 `Offline` 에 접으려
했는데, **저자 테스트**를 대자 바로 갈렸다 — 통신 없음은 **사실**이고 연속 실패 제외는
**관제 자신의 판정**이다. 접었으면 *"연락이 안 된다"* 와 *"우리가 뺐다"* 가 한 칸이 되고
운영자가 할 일이 정반대인데 화면은 같은 말을 했을 것이다. **상태 어휘를 5→9 로 넓히는
슬라이스에서 저자가 다른 값을 하나 더 섞는 것은 같은 병의 재발**이라 이월로 보냈다(B53).
〔**Master 현장 지식이 허용 한 줄의 구멍을 찾았다**〕 *"운반물이 로봇 위에 있으면 …… 치우기
전까지는 새 작업을 할당받을 수 없어."* 실측하니 그대로 뚫려 있었다 — 강제 취소가
`current_task` 를 지우면 **짐 실은 로봇이 할당 풀에 돌아온다**. §3 의 「허용 한 줄」이 완결됐다고
적은 것이 틀렸다: **「작업이 없다」와 「손이 비었다」는 다른 사실**이다. 그리고 해소는
**관제 화면에서 사람이 푸는 것**이 정상 경로다 — *작업자가 지나가는 로봇을 세우고 운반물을
가져가는* 일은 **어느 관측층도 못 본다**(TASK-169 신설, B26 승격).
〔**피처 밖은 검사 밖이었다**〕 `serve` 가 **#148 이후 컴파일되지 않았다** — 지워진
`RobotRunState::Avoiding` 을 `serve.rs` 가 쓰고 있었고, **기본 피처가 아니라 `--workspace` 가 그
파일을 한 번도 안 봤다.** #148 의 「2222 통과」는 참이지만 **gRPC·WS 표면 전체가 그 숫자 밖**이었다.
`ci.yml` 은 이 피처를 따로 돌리게 돼 있으나 **CI 가 8/5부터 죽어 있다.** 검증 명령은 **두 줄**이다.
검증 = 기본 **2241** + **serve 209** · clippy 양쪽 0 · fmt 0 · `tsc -b` 0 · vitest **198**.
〔직전 #149〕 **판별이 정리의 절반이었다.**
**결정과 실측은 하나도 바꾸지 않았다** — 98° 케이블 랩 · 빈 뱅크 의미 · 브레이크 장착 3분류 ·
`L1 && !R1` 게이팅 · BMS 6그룹 · DWA Critic 매핑이 전부 살아 있고 근거만 **규격 · 공개 자료 ·
현장 관례**로 바뀌었다. 〔**판별이 절반**〕 검출 43건 중 **27건이 우리 옛것**이었다(우리 옛
`/rewind` · B11 이전 직선 경로 · Nav2 가 스스로 NavFn·DWA 를 그렇게 분류한 것 · 우리 Storybook
격하) — **전역 치환했으면 전부 망가졌다.** 〔**스위프가 목록을 이겼다**〕 검증 스위프가 내
열거 목록의 구멍을 **두 번** 메웠다(`TASK-103` 누락 · 이력 1차 패스 소문자형 잔여).
**목록을 믿지 말고 스위프를 돌린다.** 〔**MS-004 가 핵심이었다**〕 제목줄이 마일스톤의 **존재
이유**를 잘못 적고 있었다 — Phase 구조를 보면 실제로 한 일은 **골격에 없던 정밀 제어를 채운
것**이다. 〔**도구**〕 `python` 이 없던 게 아니라 **PATH 의 `python` 이 MS Store 스텁**이었다
(#146 의 perl 구분자 사고를 구조로 차단).
〔직전 #148〕 **접혀 있던 축을 나누자 그 안에 「아무도 만들지 않는 값」이 있었다.**
**#148 = TASK-166 슬라이스 ①②(로봇 상태 축 분리) + `docs/safety/` 신설 + 상태 모델 대조.**
한 칸이 세 축을 담고 있었고(`RobotOperatingMode` 8값), 그 이름이 **한 축을 약속하고 세 축을
들었다**. 갈랐다 — **모드**(사람이 물리 키로, SW 는 읽기만) · **실행 상태**(전부 진행형) ·
**이상** · **+ `paused` 불** · **+ `prev_*`**(원장이 이력을 든다). 작업 할당은 **허용 한 줄**이
됐다(*자동 ∧ 이상 없음 ∧ 손 빔*) — 거부 목록을 버렸으니 새 값이 붙어도 안전한 쪽에 선다.
**어휘는 우리가 지어낸 것이 아니었다** — Master 지시로 찾아보니 ISO 3691-4 가 automatic /
manual / maintenance 를 정의하고, **IEC 60204-1 §9.2.3.5** 가 *"각 위치 잠금 · 위치당 하나의
모드 · 선택만으로 기동 금지"* 를 요구한다. Master 의 *"왜 다 키버튼으로 만들까"* 가 **규격
요구였다.**
〔**나누자 보인 것 2건**〕 ⓐ **실AGV 비상정지가 도달할 수 없다** — VDA5050 은 그것을
`safetyState` 로 말하는데 우리 타입에 그 필드가 없고, `RobotFaultState::EmergencyStop` 은
**시뮬 경로에서만** 생긴다. 접힌 축이 *"그 값을 아무도 못 만든다"* 를 가리고 있었다.
ⓑ **로봇 층이 같은 혼합을 그대로 든다** — `probe-robot::RobotInternalState` 8값이고
`can_transition_to(ManualControl)` 이 **false 를 낼 수 있다**(사람이 돌린 열쇠를 SW 가 거부할 수
있다는 뜻이라 틀렸다) → **TASK-168 신설**.
〔**얻은 판단 도구 3개**〕 **시제**(진행형이면 실행 축, 과거분사는 아니다 — Master) ·
**저자**(사람 / 관제 / 로봇 중 누가 정하나) · **`*` 테스트**(전이도에 「모든 상태에서 떨어지는
화살표」가 필요하면 그건 전이가 아니라 **다른 축**이다). 옛 전이도의 `* → ManualControl` 이
이미 그 증거였는데 그 표기를 결함의 흔적으로 읽는 눈이 없었다.
〔**Master 교정 6건**〕 「키」→운영 모드 · 「배차」→**작업 할당**(차량 형상 전제라 고정 로봇에
못 쓴다) · 판정은 정상만 · **시제**로 `paused` 분리(진행형 축에 과거분사는 안 든다) ·
⚠ **VDA5050 을 논거로 앞세운 것** — 층을 갈라 쓴다(안전·모드=ISO/IEC · 전선 하한선=VDA5050 ·
**도메인 축=우리**. 관제는 프로토콜보다 많이 안다) · ⚠ **우리 문서에 다른 시스템 참조를 남기지
않는다** — 세션 중 내가 설계 근거를 그쪽 인용으로 세웠고 **푸시 전에 전건 걷었다**. 근거를
규격·우리 실측·현장 지식으로 재구성했고 **결론은 하나도 바뀌지 않았다**. 스타일이 아니라
**IP 경계 문제**다. 〔후속〕 리포에 **선재하는 참조들**은 손대지 않았다 — 정책 적용 범위는
Master 판단(세션 로그 #148 §13).
〔**마감 결론 3건**〕 **`HealthGrade` = 부품 수명 KPI 로 재정의**(은퇴 → 신설 두 걸음 · 첫 입력은
BMS `soh` 로 이미 있다 · 틱 프레임 아니라 시계열 축) · **`Reserved` 첫 소비자는 충전 스케줄러**
(⏸ 다음 세션 · 실측: 충전 정책이 `!available` 이면 건너뛰어 **선제 예약을 안 한다** · ⚠ **기아
위험 미확인**) · **안전 상태는 우리 것이 이미 있고 계약에서만 끊겼다**(`AlarmGrade` 5단계 +
`SafetyZone` 래치/자동복귀) → **B20 은 「발행자 부재」가 아니라 「배선 부재」**다.
〔다음〕 **슬라이스 ③ 표면**(`safetyState` 수용 + 로스터 서열 + `RobotLive` 확장 +
`HealthGrade` 은퇴 판단) → ④ 화면(💬 모드 색 시안 대기) → **TASK-064 ④**.
〔직전 #147 이전〕 원문 = [state_archive.md](state_archive.md) `#150 마무리 하베스트 이관분`.

### project_state 현재 작업 스트림 — #152 원문

- **#152 (2026-08-11) — 메타/회고 세션(TASK 진행 0):** `.cowork` 데이터 분석 리포트 2종 생성 —
  **AI 결함 회고**(세션로그 #001~#151 → 184건 · 마스터개입 66% · **오보고 33/18%** · 최다원인
  C1+C2 40%)와 **코드 주석 증가**(762커밋 → 29,545줄 · 비율 ~20% 안정), 각 KO/EN →
  `06_evolution/ai_defect_retrospective_2026-08-11{,_en}.{md,html}` ·
  `code_comment_growth_2026-08-11{,_en}.{md,html}`. **원장·다음 시작점 불변.**

---

## 이관분 (#156 마무리 하베스트, 2026-08-14)

> project_state 현재 작업 스트림 · my_state 최근 결정/작업 메모의 R1 초과분(#153) 원문 이관. 최근 3세션 = #156·#155·#154. **이월 백로그 표는 하베스트 대상 아님**(#141 재발방지).

### project_state 현재 작업 스트림 — #153 원문

- **#153 (2026-08-12) — TASK-064 ④-b-① Done (작업양식 펼치기 엔드투엔드).**
  Solution `InitFleet` 인계 → Fleet `TemplateRegistry` + intake `{자리}` 치환(admit 전) → 미션.
  전 레이어(proto·포트·코어·serve·Solution·order-sim) + **`SubmitOrder` 전선 확장**(D6 — ④-a 는
  포트만 넓혔었다). 거부 2값(3곳 미러). 신규 테스트 **13**, 전 게이트 그린(fleet 153/193 ·
  solution 107 · order-sim 55 · clippy·fmt 0). ⚠ **다중프로세스 실기동·Solution skeleton `target`
  형식화 이월**. 다음 = **④-b-②** — 「안전한 곳」 **이름 확정**: `service_point`(정비 주차) ·
  `muster_point`(비상 대피). 상세 = [세션로그 #153](../members/lim8603/workspace/session_logs/session_2026-08-12_001.md).

### my_state 최근 결정/작업 메모 — #153 원문

- **#153 (2026-08-12)**: **TASK-064 ④-b-① 작업양식 펼치기 엔드투엔드 — 커밋 5건 푸시.** **교훈 1건**: **설계 서사가 약속한 배선은 실사로 확인한다** — 포트 주석의 *"양식은 InitFleet 이 넘겨준다"* 와 설계 §1-2 의 *"`Move.robot` 핀 경로를 탄다"* 가 **둘 다 미구현**이었다(grep 실사로만 드러남). 우리 옛 문서는 의도(TODO)를 완료처럼 적는다 → 메모리 `declared-is-not-effective` 확장. **부수**: JobTemplate 주문이 gRPC 로 들어오려면 ④-a 가 안 넓힌 `SubmitOrder` 전선(`OrderKind`+필드)을 넓혀야 했다(D6). ⚠ 이월 = 다중프로세스 실기동 · Solution `mission_skeleton` `target` 형식화(TASK-146).

## 이관분 (#157 마무리 하베스트, 2026-08-14)

> project_state 현재 작업 스트림 · my_state 최근 결정/작업 메모의 R1 초과분(#154) 원문 이관. 최근 3세션 = #157·#156·#155. **이월 백로그 표는 하베스트 대상 아님**(#141 재발방지).

### project_state 현재 작업 스트림 — #154 원문

- **#154 (2026-08-12) — TASK-064 ④-b-②a Done (배차 전 로봇 핀 + `Move.robot` 소비처).**
  주문이 로봇을 지목하면 **미션이 서는 즉시**(첫 배차 전) `mission_robot` 선-바인딩. **배정 코드
  무변경**(기존 `partition`→`allocate_pinned` 존중). 미해소 지목 `UnknownRobot`. `RobotInput += serial_number`.
  ⚠ 전선 `Move.robot` 미탑재(첫 생산자는 ②b). 상세 = [세션로그 #154](../members/lim8603/workspace/session_logs/session_2026-08-12_002.md).

### my_state 최근 결정/작업 메모 — #154 원문

- **#154 (2026-08-12)**: **TASK-064 ④-b-②a 배차 전 로봇 핀 기계 + `Move.robot` 소비처.** **교훈/부수 1건**: **실사가 설계를 굳혔다** — §6-3 이 잠정으로 「`mission_robot` 재사용 vs 별도 맵」을 열어 뒀는데, `begin_tick` 이 이미 핀된 작업을 `partition` 으로 떼어 `allocate_pinned` 에만 준다는 것을 코드로 확인하니 **재사용이 배정 코드 무변경**을 뜻했다(맵을 인테이크에서 채우기만 하면 됨). ⚠ **의도적 경계 명시** — 소비처는 세우고 테스트했으나 operator 전선은 `Move.robot` 미탑재(ADR-021), 첫 생산자는 ②b. 「선언 ≠ 효과」(메모리 `declared-is-not-effective`) 재발 방지로 이 경계를 세션로그·설계·원장 3곳에 박았다. 커밋 = feat 1 + docs(예정).

---

## 이관분 (#158 마무리 하베스트, 2026-08-21)
> R1 — `project_state.md` · `my_state.md` 는 최근 3세션(#158·#157·#156)만 본문에 둔다. 아래는 그 창을 벗어난 #155 원문이다.

### project_state 현재 작업 스트림 — #155 원문

- **#155 (2026-08-14) — TASK-064 ④-b-②b Done (service_point + SoftwareUpdate → 주차·hold).**
  `RouteNode += service_point: bool` + `RouteGraph::nearest_service_point`(그래프 거리). intake 전용
  경로가 SW 업데이트 주문을 **로봇마다 최근접 service_point 로 핀된 주차·hold 미션**(Order:Mission
  1:N)으로 편다. hold = 미션 후행 `software-update` task — **자기완결 안 함**이라 도착 후에도 로봇을
  점유(배차 풀 밖), 충전 `charge` task 와 동형이되 **별도 맵 없이** `mission_robot` 핀+`allocate_pinned`
  (Master 정정 ⓑ). **전선 노출**(proto `OrderKind += SOFTWARE_UPDATE`, robots 비면 INVALID_ARGUMENT).
  admit `UnknownRobot`/`NoServicePoint`. **배정 코드 무변경**(②a 기계 재사용). Master 결정 3건:
  hold·전선노출·RouteNode만. 이어서 **④-c-① Done — Fleet→Solution 업데이트 준비 신호(새 방향)**:
  `fleet_signal.proto` 신설 · Solution 전용 포트(47421) `FleetSignalService`(serial→`robot_instances`
  해소·`sw_update_signals` 기록·유령 `unknown_robot` 거절, 마이그레이션 0035) · 코어가 hold 배차 시
  신호 방출(`TickDecision.signals`, `signaled_holds` 로 1회) · 런타임 fire-and-forget 채널 · serve gRPC
  클라. Master 결정: ①/②/③ 분할·이번은 ① tracer만·**전용 신규 포트**. 검증 fleet 161/serve 203·
  solution 107·clippy·fmt 0. ⚠ **Solution 통합 테스트·실전송 미실행**(DB 게이트). 다음 = **④-c-②**
  (신호 받아 설치 관통). 상세 = [세션로그 #155](../members/lim8603/workspace/session_logs/session_2026-08-14_001.md).

### my_state 최근 결정/작업 메모 — #155 원문

- **#155 (2026-08-14)**: **TASK-064 ④-b-②b service_point + SoftwareUpdate → 주차·hold.** **교훈/부수 2건**: ① **Master 결정이 hold 기계를 갈랐다** — 「도착 후 거동」을 추론 않고 물으니(현장 지식 자리, 메모리 `master-amr-field-experience`) hold 를 골랐고, 그것이 미션을 **1 task 아닌 2 task**(nav→hold)로 만들었다. hold task 가 `charge` task 처럼 로봇을 점유하되 **별도 맵 없이**(Master ⓑ) `mission_robot`+`allocate_pinned` 재사용 — ②a 기계가 그대로 답이었다. ② **task 완료는 상태기계를 탄다** — hold 테스트 첫 판이 nav 를 `Dispatched`→`Completed` 로 바로 넘겨 실패(`TaskStarted` 누락). `Dispatched→InProgress→Completed` 라 **둘 다 먹여야** 다음 task 가 선다(충전 테스트는 synthetic 이라 이 경로가 아니었다). **의도적 경계**: ④-c(hold 완료·실제 설치·차량측 의미)를 세션로그·설계 §6-5·원장 3곳에 명시(「선언 ≠ 효과」 재발 방지). **이어서 ④-c-① Done(Fleet→Solution 신호, 새 방향)** — **교훈 2건**: ① **큰 슬라이스는 하위로 갈라 방향을 먼저 tracer 로 세운다**(②b→②a 규율의 재적용) — ④-c 를 신호/설치/완료 셋으로 나눠 Master 결정으로 이번은 신호만. ② **순수 코어 + 어댑터 경계로 async-trait 없이도 깔끔** — 코어는 `TickDecision.signals`(데이터)만 내고, 런타임이 fire-and-forget 채널로 흘리고, serve 가 gRPC 로 보낸다(port trait 대신 채널 — 신호는 게이트 아닌 보고). ⚠ **미실행 명시** — Solution 서비스·통합 테스트는 컴파일+DB 게이트지만 **Docker 데몬 미기동으로 이번 세션 실행 못 함**(코어 신호 방출만 단위 통과). 「선언 ≠ 효과」 재발 방지로 이 미실행을 세 곳에 박음. 커밋 = feat(②b) + chore(확장) + feat(④-c-①) + docs.

---

## 이관분 (#159 마무리 하베스트, 2026-08-21)

> R1 — `project_state.md` · `my_state.md` 는 최근 3세션(#159·#158·#157)만 본문에 둔다. 아래는 그 창을 벗어난 #156 원문이다.

### project_state 현재 작업 스트림 — #156 원문

- **#156 (2026-08-14) — TASK-064 ④-c-②-a + ④-c-③ Done (신호→설치 + 완료 loopback).**
  〔②-a〕 Solution 워커 `sw_update_installer` 가 Fleet 준비 신호를 집어 그 로봇 호스트 agent 에 Stage+Install
  (`FleetPrepared`)을 건다. 해소 4단 · 설치 기계 `sw_operations` 에서 추출·재사용(#146) · 마이그레이션 0036.
  〔③〕 설치 `installed` → `report_software_update_installed` → **기존 FleetService**(⚠ **실사 정정** — 전용 포트가
  아니라, Solution 이 이미 InitFleet 로 부르는 채널) `SoftwareUpdateInstalled` → Fleet `complete_software_update`
  가 미션 source(serial+release)로 dispatched hold task 를 찾아 완료 → `finish_tick` 미션 닫힘 → 핀 해제 →
  **로봇 복귀**. best-effort 발신. Master: ②-a 만 → 이어 ③ 한 슬라이스. 〔②-b〕 **전송 mTLS** — 스킴 결정을
  `probe_tls::grpc::endpoint_for` 한 곳에 모아 하드코딩 `http://` 4곳(agent 붙기·발견 2·신호) 교체. ⚠ 실사:
  loopback 은 기존 채널 재사용이라 **이미 경화됨**, 서버 쪽도 이미 mTLS 서빙 — 클라 스킴만 어긋나 있었다.
  **⇒ ④ 백엔드 축 관통 완성**(남은 건 ④-d 콘솔 다이얼로그, 시안 대기). **도커 기동 → 실 DB + Fleet 코어 단위 +
  probe-tls 스킴**: solution 107/109 · fleet 162/serve · probe-tls 9 그린. ⚠ 실제 mTLS·다중프로세스 실기동 미실시.
  다음 = ④-d 또는 TASK-169. 상세 = [세션로그 #156](../members/lim8603/workspace/session_logs/session_2026-08-14_002.md) · [설계 §8·§9·§10](../03_design_artifacts/design_decisions_sw_update_order.md).

### my_state 최근 결정/작업 메모 — #156 원문

- **#156 (2026-08-14)**: **TASK-064 ④-c-②-a 신호 → 설치 트리거.** **교훈 3건**: ① **신설 전에 있는 것부터 센다 — 4번째 재발**(메모리 `master-data-and-capability-are-the-machine`): 설계 §7-1 이 *"설치 코디네이터 없음"* 이라 적었는데, 실사하니 `sw_operations::install_one`(REST, 8/9)이 **설치 구동을 이미 세워** 뒀다. 없는 건 「신호로 자동 트리거」뿐이라, ②-a 는 새 기계가 아니라 그 기계를 `stage_and_install` 로 **추출·재사용**(사람·신호가 같은 문장, #146 두 벌 방지 — 다른 건 안전 근거 `HumanAtSite`/`FleetPrepared` 하나). ② **선언이 이미 실물이었다** — `SAFETY_BASIS_FLEET_PREPARED` 와 agent 의 「침묵=미도달」 판정(`install::admit`)이 #144 에 이미 서 있어(테스트까지), ②-a 는 그 위에 트리거만 얹었다. ③ **워커가 fire-and-forget 신호를 설치로 안 막는다** — 핸들러는 원장에 적기만, 워커가 pending 을 집는다(재시작 durable, 고아 `installing` 은 실패로 닫음 — `fail_orphaned_jobs` 형제). **Master 가 도커를 켜서 DB 게이트를 열었다** — ②b·④-c-① 이 「Docker 미기동」으로 못 돌린 리졸루션 SQL 4단 조인을 **실제 스키마에서 증명**(lib 107/통합 109). 메모리 `verify-by-running-before-reporting` 의 실천. **이어서 ④-c-③(완료 loopback) — 교훈 1건**: **실사가 「전용 포트」 계획을 정정했다** — Fleet 쪽은 Solution 이 이미 청중이라 전용 포트가 덜 일관됐다(메모리 `master-data-and-capability`) → loopback 은 기존 FleetService 에 RPC 하나, 완료는 `apply_robot_event(TaskCompleted)` 재사용(#146). **이어서 ④-c-②-b(전송 mTLS) — 교훈 1건**: **실사가 또 계획을 정정**(두 슬라이스 연속) — loopback 은 이미 경화, 서버도 이미 mTLS 서빙, 없던 건 클라 하드코딩 `http://` 4곳뿐 → 스킴 결정을 `endpoint_for` 한 곳에 모아 교체. **⇒ TASK-064 ④ 백엔드 축 관통 완성.** ⚠ 실 mTLS·다중프로세스 이월. 다음 = ④-d 또는 TASK-169.

---

## 이관분 (#160 마무리 하베스트, 2026-08-21)

> R1 — `project_state.md` · `my_state.md` 는 최근 3세션(#160·#159·#158)만 본문에 둔다. 아래는 그 창을 벗어난 #157 원문이다.

### project_state 현재 작업 스트림 — #157 원문

- **#157 (2026-08-14) — TASK-064 ④-d Done → ④ 전부 완성 (콘솔 SW 업데이트 주문 다이얼로그 + 브리지).**
  **브리지**(백엔드): Fleet `POST /orders` 를 `ws_router` 에(= B33 「관제 수동 발행」 첫 실물 · `OrderSource::Console`=B27
  · bearer 인증 · TLS/HTTPS·WSS 상속 ADR-041). `ServerCommand::SubmitOrder` 로 admit 동기 반환. `intake_orders` 본문을
  **`process_order` 로 추출** → host-drain 과 콘솔이 한 벌 admit(#146), `reject_order`/`report_outcome` 분리. **다이얼로그**
  (프론트, 시안 `AppShell.dc.html`): 종류 탭 4(SW 만) · 릴리즈 계열→버전 2단(`/sw-releases` 그룹) · 대상 로스터
  체크목록+시리얼 직접입력 · 거부는 제출 시 서버 판정(누락·없는 시리얼은 화면이 먼저, 정비지점없음은 서버). **검증**:
  fleet 165/207 · vitest 211 · vite build · clippy/fmt 0 · **실 브라우저 E2E 6/6**(Chromium). ⚠ 실 3서버 왕복·mTLS·
  per-robot 거부 이월. 다음 = TASK-169 또는 TASK-160 슬라이스2. 상세 = [세션로그 #157](../members/lim8603/workspace/session_logs/session_2026-08-14_003.md) · [설계 §11](../03_design_artifacts/design_decisions_sw_update_order.md).

### my_state 최근 결정/작업 메모 — #157 원문

- **#157 (2026-08-14)**: **TASK-064 ④-d 콘솔 SW 업데이트 주문 다이얼로그 + 제출 브리지 → ④ 전부 완성.** **교훈 2건**: ① **「전선까지 서 있다」가 반쪽이었다 — `declared-is-not-effective` 재적용**: 디자인·설계가 *"다이얼로그만 없다"* 로 봤으나 브라우저는 `submit_order`(gRPC 전용)에 못 닿는다(#122). 없던 건 다이얼로그 **+ 브라우저→Fleet REST 브리지 + `OrderSource::Console`**(B33·B27·B11 이 예고한 부채). 착수 실사가 이를 드러냈고, 결정을 **ADR-049**(콘솔 명령 브리지)로 못 박았다. ② **실 브라우저가 「어서션이 틀렸나 vs 다이얼로그가 안 열리나」를 갈랐다 — `verify-by-running`**: E2E 첫 판이 다이얼로그 제목을 `getByRole('heading')` 로 찾아 실패(제목이 `Typography` 라 heading role 아님) → `role='dialog'` 로 교정하니 6/6. 순수 로직 테스트(vitest 211)로는 못 갈랐을 자리 — 실 Chromium 이라 갈렸다. **부수**: `intake_orders` 본문을 `process_order` 로 추출해 host-drain 과 콘솔이 **한 벌 admit**(#146) · HTTPS/WSS 는 `ws_router`(ADR-041 한 TLS 결정)에 얹어 **자동 상속**, 한 env 가 ws·rewind·orders 스킴 함께. Master 결정 2건(브리지 Fleet HTTP 직결·한 슬라이스). 커밋 4(feat fleet·feat client·test e2e·docs). ⚠ 실 3서버 왕복·mTLS·per-robot 거부 이월(④-c 게이트).

---

## 이관분 (#161 마무리 하베스트, 2026-08-21)

> R1 — 최근 3세션(#161·#160·#159) 본문 유지, #158 완료 서사를 원문 이관.

### project_state 현재 작업 스트림 — #158 원문 (원문 보존)

- **#158 (2026-08-21) — TASK-064 공식 종결 + 상태/메모리 정리 (docs · housekeeping · 코드 0).**
  **TASK-064 종결** — Instance 문서(TASK-064.md)가 #154(④-b-②a)에서 멈춘
  드리프트를 정합화(헤더→Done · 슬라이스표 ④-a/b/c/d 전개 · §슬라이스 ④ 실행기록 · §종결 이월 라우팅). **이월 라우팅**:
  실 3서버 실기동+크로스 OS+`.github/` → **TASK-067** · OrderDialog 3탭·per-robot 거부 → **TASK-060 B11** ·
  이름 일치/설치시점 검사 → **TASK-150** · `muster_point` → 도래 시. 활성표 TASK-064 행은 **R2 churn 금지**(방금 완료·맥락 영향)로 유지.
  **부수(housekeeping)**: 이전 채팅 트랜스크립트 57세션 삭제(현재+`memory/` 보존) · 자동 메모리 정리(35→34: ms007·map-engine
  트림 · ci-was-red 삭제 — CLAUDE.md CI 정책이 덮음). ⚠ 미푸시 다수(9/1 CI 리셋 전). 상세 = 세션로그 #158(session_2026-08-21_001.md).

---

## #162 마무리 하베스트 이관분 (2026-08-22)

> R1 — #162 마무리 시 project_state·my_state 최근 3세션(#162·#161·#160) 초과분 원문 이관.

- **#159 (2026-08-21) — TASK-066 ③(a:deadline+b:알람) + ④(관측 tracer) 백엔드 관통 + 미푸시 21커밋 푸시.**
  **④ 관측 tracer** — 실사가 ④="스트림 재연결"이 아니라 **"플릿 재시작 생존"**임을 드러냈다(오더/미션/로스터 전부 인메모리 →
  재시작 시 소실 → order-sim `pending` 영영 고아). Master 결정 = **관측 tracer**(지속·재커미션 후속): 플릿이 프로세스당 `fleet-epoch`
  (UUID)를 `stream_order_status` **응답 헤더**로 흘리고, order-sim 이 재구독마다 epoch 변화 감지 시 pending 을 전부 `Orphaned` 로
  정리(`Tally.orphaned`, 진행 중과 별개) — 대조가 "이 오더들은 재시작으로 잃음"을 정직히 드러낸다. proto 무변경. fleet lib **223**·order-sim **58** 그린.
  ⚠ **이월**: ④ 지속(최소 영속+로봇 state 복구 = **ADR 후보**)·재커미션 · 복수 라이브=TASK-060. 아래는 ③.
  **③-b (B20 첫 실발행자, [ADR-050](../03_design_artifacts/adrs/ADR-050_Order_Alarms_Are_Events.md))** — 오더 실패·기한 초과가
  `AlarmRaised` 이벤트로 관제 알람 칩에 뜬다(기한 초과=Danger·실패=Warning, `TaskFailed→Alarm` 선례). **결정: 오더 알람=이산
  사실→이벤트 · 로봇 fault=상시 조건→`AlarmManager`**(수명이 달라 상시 store 는 로봇 fault 축 B20 의 것 — Master *"관제 자체에서만이니
  이벤트로 충분"*). fleet lib **222** 그린. 아래는 ③-a.
  registry 드리프트 정정(② 는 사실 Done, ①로 적혀 있었다) → Master 결정 **③-a 먼저 + D1=기준정보→InitFleet**.
  **페이로드 기준정보의 최대 노출 시간을 넘긴 운반 주문을 `DeadlineExceeded` 로 종결** — solution `payloads.max_exposure_secs`
  (마이그 0037) → `PayloadDeadline` InitFleet 인계(TemplateRegistry 선례) → fleet `submit_order` 접수 시각+노출로 스탬프 →
  `expire_overdue_orders()` 가 `begin_tick` 만료 sweep(`intake_cancellations` 미러 → 종결+미션 취소 인터럽트+상위 보고).
  전선 = `ORDER_DEADLINE_EXCEEDED`·`HostOrderState`·`OrderProgress`+`Tally.deadline_exceeded`. 판정 = ProbeEvent 조 `OrderFailed`
  ("deadline exceeded"), 정밀 상태는 fanout·상위 보고(PartiallyCompleted 비대칭). 검증 fleet lib **220**·order-sim **56**·clippy/fmt 0.
  ⚠ **이월**: DB 왕복+실 3프로세스 InitFleet 전달 → TASK-067(도커 게이트) · 대조 뷰 `deadline_exceeded` 반영 → 프론트 뷰 슬라이스 ·
  실패 페이로드 위치 → TASK-169 · `OrderFailed→Alarm` → ③-b(B20). 상세 = [세션로그 #159](../members/lim8603/workspace/session_logs/session_2026-08-21_002.md) · [설계 노트](../03_design_artifacts/design_decisions_order_deadline.md).

## #163 마무리 하베스트 이관분 (2026-08-22)

> R1 — #163 마무리 시 project_state·my_state 최근 3세션(#163·#162·#161) 초과분 원문 이관.

- **#160 (2026-08-21) — 후보 A(order-sim 대조 뷰 프론트) + 후보 B(TASK-170 재시작 복구 ADR + tracer).**
  **〔B — TASK-170 / ADR-051〕** 실사가 잃는 상태를 **세 부류**로 갈랐다: ① 기준정보=선언(InitFleet 멱등+SyncFleet 해시=**이미 공짜 복구**,
  ADR-039:155) · ② 로봇 실행=로봇 push-drain(⚠ StubAdapter) · ③ **Fleet 소유 작업**(오더 원장·미션 DAG·바인딩·큐)=진짜 갭.
  **Master 결정 3**: D1 큐 오더 **둘 다 관제 옵션**(재발행↔최소 영속) · D2 바인딩 **로봇 보고로 재-바인딩** · D3 이 세션=ADR+tracer.
  ADR-051 **Proposed** + 설계노트 + TASK-170.
  **S0 tracer(`bf90b00`)** = `FleetCore::reconcile_binding`(task→robot 재구성, **갭만 채우고 안 옮김**·idempotent).
  **S1+S2 배선(`2a9b05a`)** = `RobotStateUpdated.executing_task` carrier + `apply_state` 갭-only fold + **vda5050 매퍼 `orderId`→task 실매핑**(왕복 성립)
  + `RobotInput.reported_task`(두 틱 경로) + `begin_tick` 재구성 패스 → **tracer 가 이제 end-to-end 발화**. ⚠ **파급 16곳 아니라 1곳**(전부 `new()` 경유).
  **S3+S4 seam(`5c54ac4`)** = `RecoveryPolicy{UpstreamResubmit 기본,FleetPersist}` + `PersistPort` + `FleetPersistSnapshot`(오더+미션+바인딩) + `restore`/`save_now`(매 틱) + `InMemoryPersist` 스텁(Master #160=포트 seam).
  round-trip 테스트. 검증 fleet lib **185**·serve **228**·vda5050 44·clippy/fmt/workspace 0.
  ⚠ **전제 정정(Master #160, 구조 실측)**: 복원 단위는 오더 아니라 **미션**(로봇은 오더를 애초에 모르고 미션 진행도를 든다). 단 **(미션+태스크) ⊃ VDA5050**(능력·`depends_on` DAG·3계층·미션원본·오더래퍼가 전선에서 소실)이라
  로봇 보고는 **실행 코어만** 복구, **완전 충실도는 FleetPersist/상위**(이유=VDA5050 표현력 부족, 로봇 무지 아님). ADR-051 §D2 에 구조 실측 표.
  다음 = S3(미션 재구성=로봇 보고에 진행도 실어 실행 코어 복구) · S3b durable 어댑터(file/SQLite/Redis)+serve-bin restore · S5 실3프로세스(TASK-067).
  **〔A — order-sim 대조 뷰〕** #159 가 낸 백엔드 tracer(`Tally.deadline_exceeded`·`orphaned`, snake_case 직렬화·개별 발행 state)를 화면이 읽는다.
  `deadline_exceeded` = **상설 7번째 대조 칸**(pending-idiom 이 예약했던 자리) · `orphaned` = **조건부 줄**(unreachable 관용구 — 청정 실행 0,
  재시작 시 진행 중 전체만큼 점프). `inFlight()` 가 두 항을 안 빼 **과대 계상하던 버그도 수정**(백엔드 `Tally::in_flight` 와 일치).
  Result 아이콘 = 기한초과 `Schedule`(시계)·고아 `History` 로 톤 겹침 분리. **알람은 범위 밖**(ADR-050 §참조 — 관제 알람 칩 제네릭 렌더).
  검증 = **tsc -b · vitest 214 · eslint · vite build** 그린 · i18n ko/en/zh. ⚠ **E2E 미실행** — auth.setup 이 실 solution 백엔드 로그인 필요(도커
  게이트 = TASK-067). 목은 실 `/state` 계약과 맞추고 칸·줄 assertion 추가. 커밋 1건(`f11b745`, `[skip ci]`). 상세 = 세션로그 #160(session_2026-08-21_003.md).

## #164 마무리 하베스트 이관분 (2026-08-22)

> R1 — #164 마무리 시 project_state·my_state 최근 3세션(#164·#163·#162) 초과분 원문 이관.

- **#161 (2026-08-21) — VDA5050 논의 → `conduit` 네이티브 프로토콜 설계 노트 + phased 계획 (탐색·코드 0).**
  Master 주도 탐색. **삼각모순** 정식화(①로봇=실행truth ADR-038 · ②무영속·로봇복구 ADR-039/051 · ③유일채널 VDA5050⊂우리모델
  → truth 못 담는 채널 뒤에 truth-소유자). 해소 = **네이티브 gRPC L0 어댑터 `conduit`** 를 vda5050 형제로 추가(VDA5050=호환
  하한선 강등, conduit=완전충실도 상한선). 포트 `FleetInterfacePort` 완전 VDA5050-중립 실측(주석이 gRPC 명시). **구분 메커니즘**:
  판정=Capability(헥사고날 보존·factsheet 원천 ADR-002), 표시=라벨 · Capability 를 로봇능력/채널충실도 분리 · `RecoveryPolicy`=capability 파생.
  **Master 결정**: 스키마 **공개**(생태계·anti-lock-in) · MVP 전송=**gRPC**(우리 통제 스택·마찰0·되돌리기 쌈) · 프로덕션 전송(A 순수gRPC
  vs B MQTT+protobuf) **유보**(현장 토폴로지 사실 대기) · 이름 **`conduit`** 확정(spectra=유축기 충돌 등 경합). **Phase 0~1 승인**(심
  ①ADR ②capability상수+vda5050천장 ③`recovery_policy_for` 조각 · Phase1 MVP tracer=재시작복구 로봇보고만으로 실증). **코드 착수=별도 go 대기.**
  상세 = [설계노트](../03_design_artifacts/design_decisions_conduit_native_protocol.md) · [세션로그 #161](../members/lim8603/workspace/session_logs/session_2026-08-21_004.md).

## #165 마무리 하베스트 이관분 (2026-08-22)

> R1 — #165 마무리 시 project_state 현재 스트림 최근 3세션(#165·#164·#163) 초과분 원문 이관.

- **#162 (2026-08-22) — conduit Phase 0 심 착지 (코드+ADR, seam).** Master `go`. 설계노트 §8 Phase 0 3종:
  **① ADR-052**(L0=교체가능 어댑터축·판정=Capability·표시=라벨·`Grain` 능력/충실도 분할·RecoveryPolicy 파생·스키마 공개·전송 유보·MVP=gRPC).
  **② capability 축 실재화** — port 카탈로그 `Grain{Ability,Fidelity}`+상수 3종(`full_fidelity_state`·`dag_execution`·`multi_robot_coupling`)+vda5050 `VDA5050_CEILING`(못 실음을 어댑터가 선언).
  **③ `recovery_policy_for(&Capabilities)->RecoveryPolicy`**(full_fidelity→UpstreamResubmit·없으면 FleetPersist, 미호출 계약조각). 검증 port 33·vda5050 46·fleet lib 187·serve 230.
  **이어서 Phase 1 (TASK-171 신설, Master go)** — `probe-fleet-interface-conduit`(공개 `proto/conduit.proto`+tonic). `ConduitAdapter`(FleetInterfacePort 형제·자체 런타임 async↔sync 브리지) + `ConduitRobotServer`(loopback).
  실 gRPC 왕복 tracer 2(크레이트 `executing_task` · fleet `conduit_recovery`=conduit 보고→재시작 `reconcile_binding` 복구+`recovery_policy_for`=UpstreamResubmit). **= 삼각모순 실증 해소 → ADR-052 Accepted.**
  **이어서 Phase 2 매처 게이트 실효(Master 선택)** — `TaskDag::new` 비선형 DAG 에 `dag_execution` 자동 스탬프 → 기존 매처가 VDA5050 로봇 거절·conduit 수용(배선 0). `tests/dag_gate.rs`. fleet lib 189.
  **이어서 `recovery_policy_for` 배선** — Phase 0 계약조각을 `save_now` 에서 호출(로봇별 recovery). full_fidelity 채널 바인딩은 스냅샷서 제외(재보고 자가복구=ADR-039). VDA5050-tier 바인딩만 저장. fleet lib 190.
  **이어서 포트 dispatch 확장** — `TaskSpec.mission_id`+`with_mission`·`depends_on`·`mission_source`(verbatim) → conduit dispatch 가 셋 다 전선 탑재(VDA5050 매퍼 안 읽음=천장). `Command::Dispatch`=`Box<TaskSpec>`. §D2 ✗ 표 능력·DAG·3계층·미션원본 커버.
  **✅ 프로덕션 전송 = B(MQTT+protobuf) 확정 (ADR-052 §D6)** — Master 현장 사실(폐쇄망·이동로봇 5G/Wi-Fi·고정 이더넷·Class B 서브넷 분기): 연결 방향(로봇→브로커=IP 변동·로밍 투명)·VDA5050 선례·rumqttd 내장. gRPC(A)=MVP/고정로봇 유지.
  **✅ 실 DB 검증 (docker on)** — Docker Desktop 직접 기동 → solution 전 스위트 green(0.00초 스킵되던 통합 테스트 실행, 마이그 0001~0037 실 DB 적용)·fleet serve 233. **✅ 서버 실기동 스모크** — solution-serve = `DATABASE_URL`+`OTA_PUBLIC_KEY` 필요(config, 코드 아님) → TASK-067=오케스트레이션.
  상세 = [ADR-052](../03_design_artifacts/adrs/ADR-052_Conduit_Native_Robot_Protocol.md)(Accepted) · [TASK-171](../04_implementation/tasks/TASK-171.md) · [세션로그 #162](../members/lim8603/workspace/session_logs/session_2026-08-22_001.md).

## #167 마무리 하베스트 이관분 (R1 — 최근 3세션 = #166/#167·#165·#164 유지)

> project_state.md §현재 작업 스트림에서 이관. 원문 보존.

- **#163 (2026-08-22) — B2 = conduit MQTT+protobuf 전송 실배선 tracer.** Master "B2 이어서". 전송 B 확정(§D6)이 코드가 됐다 —
  **워크스페이스 최초 실 MQTT**(rumqttc 클라 dep + rumqttd 내장 브로커 dev-dep; 그동안 기술스택 예정일 뿐 배선 0·vda5050 도 no-MQTT 초안).
  **`MqttConduitAdapter`**(FleetInterfacePort·gRPC 형제·conduit 크레이트 내) + **`MqttConduitRobot`**(loopback). **연결 방향 역전** = §D6 결정타의
  코드화: gRPC 는 fleet→로봇(주소 알아야), MQTT 는 fleet·로봇 **둘 다 브로커로 나가 붙음**(로밍 로봇 IP 변동·서브넷 투명). 토픽 cmd/state, connect 가
  subscribe→`SubAck` 동기 구동(fail-fast·레이스 제거). 같은 `pb` 계약(prost)·`to_pb_dispatch` 추출(전송-중립, gRPC/MQTT 공유). **tracer 2건**(실 임베디드
  브로커): executing_task 왕복 · dispatch 완전 충실도(mission_id·depends_on·verbatim source) 둘 다 MQTT 로 실증.
  **이어서 MQTT 앱-레벨 ack** — tracer 가 미룬 갭(publish=Accepted)을 실 accept/reject 왕복으로: `DispatchAck.task_id` 상관·ack 토픽·어댑터가 publish 후 task_id
  상관해 ack 대기(10s)→`AdapterAck` Accepted/`Rejected{reason}`·로봇 `rejecting` 훅. MQTT dispatch 가 gRPC 와 **동등한 accept/reject fidelity**. tracer +1(거부 왕복).
  **이어서 MQTT mTLS**(전송보안, ADR-041) — **probe-tls 재사용**: rustls 0.23 을 probe-tls·rumqttc·rumqttd 공유 → `connect_mtls`/`serve_mtls`(`Arc<ClientConfig>`, conduit 는 probe-tls 미의존). 함정 2 회피:
  rumqttc `use-rustls-no-provider`(ring 일원화) · rumqttd `verify-client-cert`(꺼지면 mTLS 무집행). tracer 2(mTLS 왕복 + **무인증서 거부**=실집행).
  **이어서 오더 래퍼 전선**(§D2 마지막 ✗) — `TaskSpec.external_id`+`OrderManager.external_id_for_mission`(task→mission→오더 역방향)→`pending_task_spec` 태그→conduit dispatch 가 싣는다.
  **→ §D2 ✗ 전량 conduit 커버**(능력·DAG·3계층·미션원본·오더래퍼 · 남은 ✗=Task 재할당은 프로토콜 밖).
  **이어서 adapter I/O 전용 스레드**(프로덕션화) — 어댑터 멀티스레드 런타임 소유+caller block_on(tracer 패턴)→**단일 전용 I/O 스레드**(current_thread·이벤트 루프 상시). 포트 sync 메서드 채널만
  (connect=try_subscribe_many+ready·dispatch=try_publish, block_on 제거)→fleet tick 무블로킹·로봇당 스레드 절약·drop-guard 깨끗한 종료. gRPC=MVP 유지.
  검증 conduit **7**(gRPC 2+MQTT 3+mTLS 2)·port 33·fleet lib 190·fleet serve **233**(DB)·probe-tests 72(라이선스 tripwire green)·workspace `--no-run` green·clippy/fmt 0.
  **Master 질의**: "MQTT 서버 별도 운영?" → rumqttd 임베더블(Fleet 내장 가능·§D6 한계비용 0) · 배치(내장/별도/외부) 최종결정은 TASK-067 · 코드는 broker addr 만 바꾸면 됨.
  **→ Phase 2 코어 닫힘**(§D2 충실도 + I/O 스레드) — 남은 건 실기동(TASK-067). 상세 = [세션로그 #163](../members/lim8603/workspace/session_logs/session_2026-08-22_002.md) · [TASK-171 Phase 2(5)~(9)](../04_implementation/tasks/TASK-171.md).


## #170 마무리 하베스트 이관분 (2026-08-23)

> R1 — #170 마무리 시 project_state 현재 작업 스트림 최근 3세션(#170·#169·#168) 초과분(#167·#166·#165·#164) 원문 이관.

- **#167 (2026-08-23) — 로봇 fault 축 B20 착수: 알람 계약 배선 백엔드 관통(ADR-054).** B20 은 실사 결과 **「배선 부재」** — `AlarmGrade`·`SafetyZone`·`core/probe-alarm`(AlarmManager ~40테스트)·`AlarmRaised/Cleared`·콘솔 알람 레인 다 있으나 로봇 fault 발행자 0.
  **Master 결정(ADR-054)**: 전선 **둘 다**(`FleetUpdate.alarms` 전체집합 + `RobotLive.alarm_grade` 로봇별 최고등급) · 상세 **등급+복구성격**(`AlarmRecovery{Auto/Manual/None}`, SafetyZone 유도) · 첫 발행자 **conduit 로봇**.
  **백엔드 6크레이트 관통**: probe-alarm(`Alarm.recovery`+`reconcile_source`) → 계약(`ReportedAlarm`+`RobotStateUpdated.alarms`, probe-robot 무의존) → Fleet(`AlarmManager` 보유·`begin_tick` reconcile→**AlarmRaised/AlarmCleared 발행**=첫 AlarmCleared 발행자·`FleetUpdate.alarms`+로스터 등급) → conduit(proto+어댑터+loopback `report_alarms`) → vda5050(빈 집합, conduit 정본) → `RobotFaultState` 1비트 유지.
  **트레이서** `conduit_alarms`: 실 gRPC 로 래치 E-stop(Emergency·recovery=Manual) 보고→AlarmRaised·상시 1건·로스터 Emergency→클리어→AlarmCleared. 검증 probe-alarm 28·fleet 236·workspace default 그린·openapi 재생성·clippy/fmt 0. 커밋 2(feat+docs).
  **다음 = 프론트 상시 활성 알람 패널 + 로스터 등급 tint** — 새 UI 표면이라 **시안 필요**(Master 대기). 상세 = [ADR-054](../03_design_artifacts/adrs/ADR-054_Robot_Alarm_Contract_Shape.md) · [설계노트](../03_design_artifacts/design_decisions_robot_alarm_axis.md) · [세션로그 #167](../members/lim8603/workspace/session_logs/session_2026-08-23_001.md).
- **#166 (2026-08-23) — TASK-160 B46-B Done = 강제 종료 액션 관통.** B46-A(5번째 상태 「무응답」) 위에 강제 종료를 얹었다. Master 승인 = **새 `ControlVerb`**(별도 RPC 아님 — force-stop 의 다른 의미는 핸들러 분기·전용 엔드포인트·developer 게이트가 담고 전선은 verb 하나로 족).
  **〔pid kill〕** 무응답 = 핸들 상실 재시작 생존자라 기존 `stop`(핸들 기반)으로 못 죽인다 → `SystemMonitorPort::kill_matching(pid, exe_name)`(**이름 일치 확인 후 `Process::kill`** — B46-A 재사용 가드 그대로: 물려받은 pid 의 새 주인을 안 죽인다). `Supervisor::force_stop`(persisted_pid → spawn_blocking OS kill → `Slot::Stopped`+clear_pid, **멱등**·NotOurs 가드).
  **〔안전 우회〕** agent `control.rs` FORCE_STOP → `ask()`(QuerySafety) 우회(무응답이라 물을 상대가 답하지 않는다). 문은 **부르는 쪽**이 지킨다.
  **〔문 = Solution〕** `POST /sw-instances/{id}/force-stop` = `require_force_stop`(developer 전용, 사다리 맨 위) + **개체 결속(robot/equipment) 설치본은 409 거절**(관제-안전 질의 선행 = TASK-064 ④; B46-B 는 호스트 레벨만). 비결속은 connect 도달(양성 대조).
  **〔화면〕** 버튼 placeholder → 실 배선(무응답에서만 활성·결속분 툴팁 거절·**확인 다이얼로그**=되돌릴 수 없음). 로케일 ko/en/zh.
  검증 probe-system **35**(실 OS 자식 spawn→kill→gone)·agent **81**·solution 107+**sw_instances 15**(결속거절·admin 403)+authz_sweep 2·vitest **214**·clippy/fmt/tsc/eslint 0. Docker AI 직접 기동 실 DB.
  **〔실 hung 프로세스 브라우저 관통 실측 완료 — 이월 없음〕** `agent-serve`(managed=`hung-sw`→`ping -t`·peer_port=0) START→ping 기동·pid 영속 → **agent kill·재시작**(ping 생존·핸들 상실) → 원장 **무응답** 관측 → **브라우저 developer 로그인→「강제 종료」(무응답에서만 활성)→확인 다이얼로그→실행** → agent 로그 `force-stopped pid=10956 killed=true`·ping **실제 종료**·원장 `Unresponsive→Stopped`·pid 비워짐. verify-by-running 관통. 상세 = [세션로그 #166](../members/lim8603/workspace/session_logs/session_2026-08-23_001.md) · [TASK-160 §B46-B](../04_implementation/tasks/TASK-160.md).
- **#165 (2026-08-22) — TASK-170 S3b + S3 + S5 → S0~S5 전부 Done · ADR-051 Accepted.** 한 세션에 durable 어댑터 + 미션 재구성 + 실 프로세스 재시작 복구 실증.
  **〔S3 — 미션 재구성〕** Master 결정(#165) = **명시(계약 확장)**. S1/S2 는 바인딩만·Fleet 이 든 task 만 재구성했다. S3 는 로봇이 든 실행 진실을 싣는다 — `RobotStateUpdated`+conduit
  `RobotState` 에 `executing_mission`+`completed_tasks` 추가(`executing_mission` 은 전선엔 있었으나 `from_pb_state` 가 버렸다), `reconcile_mission_progress` 가 끝낸 태스크 `Completed`
  강제(후속 배차)·실행 태스크 `InProgress` 핀(재배차 안 함). **명시 목록이 fan-in 을 산다**(실행 태스크만으론 어느 병렬 leg 끝났는지 못 말함). 전방향·갭필. VDA5050 은 둘 다 못 실음(→ 손실 채널=FleetPersist). 검증 = fan-in 코어 유닛 + **conduit 실 gRPC 왕복**.
  **〔S5 — 실 프로세스 재시작 복구〕** order-sim(밀집 스케줄) → **실 gRPC** → Fleet admit → 인플라이트 → **Fleet kill(mid-flight) → 재시작(동일 store)** → 배너 **"restored 12 orders, 12 missions"**(Fleet #1 = restored 0).
  2프로세스·plaintext·**도커/Solution 불요**(order-sim DB 불요·Fleet Redis 옵션). `run-local-stack.ps1` += `FLEET_PERSIST_PATH`(출하 스택도 영속). ⚠ 전 mTLS+도커 3서버 드릴 실행·live 로봇 이어받기 루프는 선택 확장(TASK-067 환경/S3 tracer 커버).
  검증 fleet lib **191**·serve **236**·conduit **7**·conduit_recovery **2**·clippy/fmt 0. 커밋 3(S3b·S3·S5+docs).
  **〔S3b — durable 어댑터〕** Master 결정 = SQLite. ADR-051 잔여 3중 B2·TASK-067 에 안 막히는 슬라이스.
  **인메모리 스텁만 있던 `PersistPort` 뒤에 실 재시작을 견디는 store 배선.** Master AskUserQuestion = **SQLite**(파일 JSON·Redis 대비). `SqlitePersist`(`persist-sqlite`
  feature·`serve` 가 활성화·rusqlite `bundled`·`probe-maintenance-sqlite` 선례) = 스냅샷 전체를 **단일-행 테이블 JSON blob**(정규화 안 함: fleet 은 통째로 원자
  재적재하고 슬라이스 질의 안 함)·**WAL 모드**(반쯤 쓰인 스냅샷 안 읽힘=크래시 일관성). **fleet lib 순수성 유지** — rusqlite optional+feature-gate 라 기본 lib 은 DB 의존 0
  으로 빌드(어댑터는 서버 크레이트 안 feature-gate: `PersistPort` 가 `ports/` 아닌 fleet 서버 안이라 별도 크레이트는 역의존 = 회피). 직렬화 배선 = `OrderRecord`+`FleetPersistSnapshot`
  serde 파생(`Order`·`Mission`·모든 id 는 이미 serde)·`#[serde(default)]` 하위호환. serve 배선 = `FleetRuntime::set_persistence`/`restore` pass-through +
  `wire_persistence`(`FLEET_PERSIST_PATH` 있으면 `FleetPersist`+`SqlitePersist`, 없으면 기본 `UpstreamResubmit` stateless) 를 order intake 전에 호출. **실 바이너리 실행 검증**
  (verify-by-running): fleet-serve #1 store 생성 → #2 동일 파일 재개 → 배너 왕복 · 무경로 = stateless 배너. clippy `too_many_lines` → `wire_stub_robots` 추출(#164 `wire_conduit_robots` 선례).
  ⚠ **실 오더 왕복 복구**(process #1 오더 접수 → kill → #2 restored>0)는 gRPC+certs = **S5/TASK-067 게이트**. 검증 persist tracer 2·fleet lib **190**(DB 의존 0)·serve **235**(+2)·clippy/fmt 0.
  상세 = [ADR-051 §S3b](../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) · [TASK-170 S3b](../04_implementation/tasks/TASK-170.md) · [세션로그 #165](../members/lim8603/workspace/session_logs/session_2026-08-22_004.md).
- **#164 (2026-08-22) — TASK-067 슬라이스 A + B (Master 결정 A→B, 한 세션).** conduit Phase 2 코어(#163) 마감 후 유일 잔여.
  **〔슬라이스 B (ADR-053) — conduit MQTT 로봇 실배선〕** Master 결정: 브로커 배치 = **Fleet 내장(rumqttd)**. `rumqttd`+`probe-fleet-interface-conduit` 를 fleet `serve` 정규 dep 승격(그동안 dev-dep)
  → `start_conduit_broker`(임베디드 rumqttd 전용 스레드)+`wire_conduit_robots`(`CONDUIT_MQTT_ROBOTS` 각각 `MqttConduitAdapter`→`RobotSession` 등록, StubAdapter seam) + `FLEET_STUB_ROBOTS`(0=순수 conduit).
  **신규 `conduit-robot` bin** = 실 아웃오브프로세스 로봇(`MqttConduitRobot`). **실증**: 로봇→(임베디드 브로커)→fleet **작업 할당 왕복**(cmd/ack/state 3토픽·mission fidelity 전달) · **Fleet 재시작 → 동일 결과**
  (로봇 상시 기동·Fleet#1 할당→Fleet 만 재시작→로봇 재연결→Fleet#2 재-할당). 어댑터/로봇 보강 4: 초기 idle 보고(fleet 는 들어본 로봇만 스케줄=교착 해소)·상태 retain=true·**끈질긴 (재)연결**(ConnAck 재구독·재announce)·`at_pose`.
  최소 로봇은 재연결 시 idle 재announce(구동 로봇 mid-task 복구=**TASK-170** Fleet 영속). ⚠ **Master 어휘 정정**: "배차"❌→**작업 할당**(로봇 관리이지 車 할당 아님, 메모리 `avoid-baecha-use-task-assignment`). 검증 conduit 7·clippy/fmt 0.
  상세 = [ADR-053](../03_design_artifacts/adrs/ADR-053_Conduit_MQTT_Broker_Placement.md) · [TASK-067 §슬라이스 B](../04_implementation/tasks/TASK-067.md).
  **〔슬라이스 A — 기존 3서버 실기동 왕복 (Master 결정 A)〕**
  Fleet+Solution+order-sim 3개 **출하 바이너리**를 실 OS 프로세스로 mTLS+실DB 기동 → 주문이 **order-sim(클라 인증서)→mTLS gRPC→Fleet admit→미션→스텁 로봇→`OrderCompleted`**
  로 왕복(Fleet Redis 스트림 `probe:fleet:events` 로 생애주기 실증). `publish OSIM-*` 는 `body.success` 일 때만 = mTLS 핸드셰이크+admit 성립. **오케스트레이션 산출물** =
  `deploy/run-local-stack.ps1`(preflight→빌드→OTA키/JWT(gitignored)→3프로세스 순차→크립·`-Plaintext`/`-NoBuild`/`-Stop`) — 스크립트로 재실행해 launch→왕복→stop 전 주기 검증.
  **실기동 발견 2건**: **F1** Windows ephemeral 포트 충돌(재현 — probe 51061/51071/51081/51091 이 49152–65535 안, 아웃바운드가 source 포트로 훔쳐 `WSAEADDRINUSE`;
  완화=order-sim 41071~; 후속=서비스 포트 전역 이전 Master 결정) · **F2** Solution agent/fleet-signal 표면 `PROBE_TLS_CLIENT_CA` 미설정으로 mTLS 미강제(경화 후속).
  **TASK-067 문서 신설**(그동안 이월 라우팅만). 잔여 = 슬라이스 B(conduit MQTT 로봇 fleet-serve 배선 + 브로커 배치 ADR) · Solution-주도 SyncSimulation 경로 · 경화 F1/F2.
  상세 = [세션로그 #164](../members/lim8603/workspace/session_logs/session_2026-08-22_003.md) · [TASK-067](../04_implementation/tasks/TASK-067.md) · [deploy/README §Local 3-process stack](../../deploy/README.md).

## #171 마무리 하베스트 이관분 (R1 — `project_state.md` §현재 작업 스트림 최근 3세션 초과분)

> 본문 유지 = #171·#170·#169. 아래는 그 창 밖으로 밀려난 #168 서사 원문이다.

- **#168 (2026-08-23) — 실사용 발견 결함 4건 배치 수정 (Master 콘솔 직접 구동).** 라이브 스택을 Master 가 직접 눌러 발견 → 한 배치로.
  **#2** 비상 로봇이 초록 「준비」 = ADR-054 D5 미강제 → **로봇 보고 반영**(conduit `from_pb_state` 가 알람에서 fault 유도, 클라/fleet 조작 아님) → 마커/칩/팝업 빨강(라이브 「오류·비상·현장 해제 필요」). **#4** 활성=1인데 심각=0 → **fleet 누적 카운터**(`FleetUpdate.alarm_counts`, 가동 이후 running total) 신설·클라 소비(라이브 활성1·심각1). **#4b** 경과시간 0:00 고정 → `AlarmManager` 같은 등급 재보고 시 raised_at 보존(라이브 0:30→0:43). **#1** 로그인 라벨 겹침(회귀 아님·Chrome 자동완성) → theme `:-webkit-autofill` 테마화. **#3** 「보류 N초」 테두리 겹침 → 불투명 칩. Master 정정: #2=로봇 보고 반영(fleet 유도 아님) · #4=fleet 누적(활성 분해 아님). 검증 probe-alarm 28·conduit 8·fleet 236·vitest 219·e2e 20·clippy/fmt 0·라이브 3서버+브라우저. 커밋 `e72860b`·`e236a4a`. 상세 = [세션로그 #168](../members/lim8603/workspace/session_logs/session_2026-08-23_002.md).

- **#168 (2026-08-23) — VDA5050 종결 + B20 프론트 관통(알람 탭 「활성」 필터) + 실 브라우저 e2e.** Master 「VDA5050 완료·B20 진행」.
  **〔데이터층〕** #167 계약이 생성 타입에 전부 있었으나 프론트가 하나도 안 읽었다(`fleetSlice` alarms 미저장·KPI/타임라인은 일시적 이벤트 합성, 코드 주석이 이미 「이월 B20」). 배선: `AlarmLive` export · `FleetState.alarms` 전량교체 저장 · `selectActiveAlarms`·`alarmGradeRank`(Critical>Emergency) · `alarmGradeMark`(황=Caution/Warning·적=Danger/Emergency/Critical·None/누락=null, docs/hmi 색 SSOT·모드 축과 분리).
  **〔배치 = Master 결정, 시안 배치 변경〕** 디자인은 **별도 고정 카드**를 그렸으나(운영현황 머리 아래) 붙여 보니 **운영현황이 지저분**해졌고 Master 가 *"스트립이 이미 있는데 왜 따로"* 를 물었다 → **알람 탭 통계/필터를 넷으로**(활성·심각·경고·정보, 활성 앞) 늘리고 **「활성」이 상시 활성 집합**(`FleetUpdate.alarms`)을 든다. 스트립은 발생 알림 그대로(`stripMode` alarm/alarmMulti 기존). **표면 안 늘고 중복 방지.** 「활성」 목록 = 2줄 행(등급 칩 fill/border/ring·recovery Manual 알약/Auto 회색·등급順→오래된順·행클릭 로봇 선택·빈 상태·ack 없음). **로스터 등급 tint 는 넣었다 원복**(같은 이유). 별도 카드·접힌 레일 배지·로스터 tint 미구현.
  **〔시안 라우팅〕** #167 B20 요청이 캔버스에 안 올라갔음을 발견 → 재동기화+요청 push → 디자인이 패널 시안 그림 → **구현 회신(배치 변경) 되돌려 씀**(2차 push). §🎨 「✅ 구현 반영」. KPI 스트립 좁힘 질문 회신 = 안 좁힌다(발생 알림 역할 그대로).
  **〔존 열린 질문 답〕** 맵 팝업 존은 `Robot.zone` 이 아니라 pose→폴리곤 지오메트리 실값이라 유지 · 로스터엔 없음 → 걷을 것 없다.
  **검증**: tsc/eslint 0 · vitest **219** · vite build · **실 브라우저 e2e 20/20**(Postgres+solution-serve-test :8080 AI 직접 기동, 목킹 WS 로 활성 알람 구동 — 활성 필터·정렬·recovery·행선택·빈 상태). 신규 e2e 2 + 기존 통계-개수(3→4) 갱신. 상세 = [세션로그 #168](../members/lim8603/workspace/session_logs/session_2026-08-23_002.md) · [design-context §🎨](../03_design_artifacts/design-context.md).

- **#168 (2026-08-23) — TASK-067 슬라이스 C: 콘솔 합류 + 실 알람 end-to-end.** Master 「TASK-067 진행」. B20 실데이터 게이트를 실 스택으로 닫았다.
  **〔코드〕** conduit-robot 이 쓰는 `MqttConduitRobot` 에 알람 보고가 없었다(gRPC 루프백에만) → **`with_alarms`** 신설(상태 리포트에 상시 알람 실음) + `robot_state()` 추출 + `conduit-robot` `CONDUIT_ROBOT_ALARM` env + tracer `standing_alarm_round_trips_over_mqtt`. conduit **8**·clippy/fmt 0.
  **〔실 스택 실증(목킹 아님)〕** Postgres+solution-serve-test(:8080) 재활용 → `fleet-serve`(plaintext·임베디드 브로커:1883·stub 0·`CONDUIT_MQTT_ROBOTS`) + `conduit-robot`(래치 Emergency E-stop) + vite dev + **실 브라우저 로그인** → 실 conduit 로봇 알람이 `MQTT→AlarmManager→FleetUpdate.alarms→Fleet WS(JWT)→콘솔 알람 탭 「활성」`으로 관통(`비상·CONDUIT-01·현장 Reset 필요·Emergency stop latched`). 상세 = [TASK-067 §슬라이스 C](../04_implementation/tasks/TASK-067.md).

## #182 마무리 하베스트 이관분 (2026-09-03, R1 — `project_state.md` 최근 3세션 = #182·#180·#179 유지)

### 핵심 필드 「상태」 셀 — #180 시점 원문


### 핵심 필드 「마지막 갱신일」 셀 — #180 시점 원문

| 마지막 갱신일 | 2026-09-02 (#180 — 직접 통신 프로파일 모델 확정 ADR-061 + Security green + CI 백로그 #166~#179 크로스OS 청산. 상세 = [세션로그 #180](../members/lim8603/workspace/session_logs/session_2026-09-02_001.md).) 〔직전〕 2026-08-30 (#179 — ADR-060 스텝 target = 구조화 바인딩(Node/Port tracer) 결정 + Slice 1 포트 방향(In/Out/Both) Done + 레이아웃 편집기 배경 깜박임 수정. 상세 = [세션로그 #179](../members/lim8603/workspace/session_logs/session_2026-08-30_002.md).) 〔직전〕 2026-08-29 (#175 — **TASK-170 ㉮ 전 mTLS·도커 3서버 복구 드릴 실증**: Fleet 만 mid-flight kill→동일 store 재시작 "restored 136 orders, 140 missions"·상위 mTLS 재연결·복구 후 처리 지속. `run-local-stack.ps1 -RestartFleet` 재현 배선(SSOT `Get-FleetEnv`). 상세=[세션로그 #175](../members/lim8603/workspace/session_logs/session_2026-08-29_003.md).) 〔직전〕 2026-08-23 (#170 — **TASK-172 완주: S3 프루닝 정착 + S4 보존 설정(a 백엔드·b UI).** S4b = **시안 회신이 Master 개입 3건으로 전역 페이지→되감기 바 톱니→다이얼로그로 이동**(보존값은 fleet마다 다르니 관제 뷰 맥락에). `RetentionSettings.tsx`(다이얼로그)·RewindBar 톱니·`getRetention`/`putRetention`·RBAC `fleet:configRetention`(사다리로 구현)·로케일 25키. vitest **235**·**e2e 24/24**(실 스택 브라우저 왕복). S4a = S4a = fleet 소유·영속(`retention_config.json` 파일=SSOT)·런타임 실효(원자값 라이브 읽기) `GET/PUT /config/retention`(Administrator+ 게이트) — 두 축(mcap 24h·ops 30d)+읽기전용 경계. 실 바이너리 왕복 확증(operator 403·admin 영속). S4b UI=시안 대기. serve **249**·rewind 통합 **13**. **S3** = ops 인덱스 프루닝을 이벤트 결속→**실 벽시계·유휴 안전**으로: 채널 `tokio`→`std::sync::mpsc`(`recv_timeout`)·startup 프루닝·시간 기반 주기 프루닝·`RETENTION_DAYS_DEFAULT` SSOT. **Master 결정 = mcap(24h 재생)↔ops(30d 집계) 두 축 유지 + 관계 문서화**(S4 설정 표면에서 함께 노출). writer_tests 3·serve **244**·clippy/fmt 0·**실 바이너리 구동**(시드 stale 프루닝→0·라이브 patrol 4행 적재·두 축 배너). 상세=[세션로그 #170](../members/lim8603/workspace/session_logs/session_2026-08-23_004.md).) 〔#169〕 **알람 원천 분류 체계 ADR-055 + a(원천 필드)·b(미스매치 감지기) 구현.** 원천 3값(`Robot`/`Control`/`Platform` 예약)·미스매치 감지(state.rs:318 불변식 검사기화→`robot_state_mismatch` Control 상시 알람)·표현 단일 통합·origin 데이터 보존. 검증 probe-alarm 29·probe-event 30·fleet serve 237·workspace 0실패·vitest 219·clippy/fmt/eslint 0. 상세 = 작업 스트림 · [세션로그 #169](../members/lim8603/workspace/session_logs/session_2026-08-23_003.md).) 〔#168〕 (**VDA5050 논의 종결 + B20 프론트 관통(알람 탭 「활성」 필터).** #167 백엔드 계약(`AlarmLive`·`FleetUpdate.alarms`)이 생성 타입에 다 있었으나 프론트가 소비 안 했다. **Master 결정 = 시안의 별도 카드 대신 알람 탭 필터를 넷으로**(활성·심각·경고·정보) — 운영현황 정돈 + 스트립 발생알림과 중복 방지. 「활성」이 상시 활성 집합을 든다(2줄 행·등급 칩 fill/border/ring·recovery Manual 알약/Auto 회색·등급順→오래된順·행클릭 로봇 선택·빈 상태·ack 없음). 로스터 tint 는 넣었다 **원복**. **캔버스: #167 요청 push→디자인 패널 시안→구현 회신(배치 변경) 되돌려 씀.** 존 열린 질문 답=맵 팝업 존은 지오메트리 실값이라 유지. **실 브라우저 e2e 20/20**(Solution :8080 실기동+목킹 WS). tsc/eslint 0·vitest 219·build. 〔#166〕 TASK-160 B46-B Done · 이월 없음 = 강제 종료 액션 관통 + **실 hung 프로세스 브라우저 관통 실측 완료**. `CONTROL_FORCE_STOP` verb(안전 질의 우회) + `kill_matching` pid kill(이름 재사용 가드) + `POST /sw-instances/{id}/force-stop`(developer 전용·개체 결속분 409 거절) + 클라 버튼(무응답에서만·확인 다이얼로그). Master 승인 = 새 verb(별도 RPC 아님). 실 드릴: agent 재시작 생존 ping → 원장 무응답 → 브라우저 강제 종료 → ping 실제 kill·원장 Stopped) |

### 한 줄 상태 — #178 · #175 · #174 · #173 · #170 블록 원문

**Build Phase — TASK-060 작업 탭 Done (#178): 작업양식 자리(placeholder) 형식화 — Q2 오더 다이얼로그 4탭(운반·이동·작업·SW) 완성.**
작업양식의 자리는 스택 어디에도 형식화되어 있지 않았다(target 안 `{name}` 암묵·검증 밖·편집기 저작 불가·시드 0). Master 결정 = **D1 파생·문자열·D2 Solution 노출·범위 tracer**.
Solution 이 스켈레톤 target 에서 자리를 파생해 `JobTemplate.placeholders` 로 노출(빈 자리 `{}` 422), 오더 다이얼로그 작업 탭이 양식→자리 입력→`bindings` 제출(하류 `expand` 는 #176 브리지로 이미 완성).
검증 = Rust 단위 5 + 실 바이너리 왕복(POST `{station}`→`placeholders:["station"]`·GET·list·422·delete) · vitest 236 · **e2e 12 실 브라우저**(작업 탭 신규 3). 후속(둘째 층)=편집기 target 저작·자리 라벨/타입·스켈레톤 형식 정본화(TASK-146).
⚠ 사고: 프리티어 오적용(설정 없는데 기본값 큰따옴표로 churn)→`git show` 원복·논리편집 재적용, memory 신설.
이어서 같은 세션(#178)에서 **작업 탭 둘째 층 L1(편집기 target 저작)·Q4/Q5·Q3 처리량 카드**까지 진행: L1 = `MissionSkeletonEditor` 노드(target) 저작+빈 자리 차단+미리보기 `@target`+상세 자리 칩(Master (가) 문자열 유지). **Q4 Rewind·Q5 오버레이/경로 = 코드 완료 확정**(Explore) — "잔여"는 ui_spec §3.2.1 문서 드리프트였고 정정, 유일 실갭=도어/엘리베이터 상태색=서버 계약 후속. **Q3 처리량 카드 = Done**(fleet `GET /timeline/throughput` GROUP BY kind·스키마 무변경 → KpiStrip 「오늘 완료」·되감기 중 뺌). **Q1 복수 라이브 = 별도 설계 세션 이월**(InitFleet 생명주기·주소 계약 선행·3축 A/B/C, B12). 검증(누적) = jobTemplateMeta 6·fleet lib 250·vitest 244·e2e(order-dialog 12·job-templates 5·fleet-monitor 24). ⚠ 미푸시 누적·CI 차단 지속. 〔직전〕
**Build Phase — TASK-170 ㉮ 복구 드릴 실증 (#175): 전 mTLS·도커 3서버에서 Fleet 재시작 복구가 화면 아닌 실 스택으로 닿았다.**
TASK-067 종결(#174)로 도커 환경 게이트가 열려, `run-local-stack.ps1`(mTLS 기본) 3프로세스에서 order-sim 상위 push 로 인플라이트를 쌓고
**Fleet 만 mid-flight kill → 동일 `FLEET_PERSIST_PATH` 재시작**했다. 배너가 `restored 136 orders, 140 missions` 를 보였고(mTLS `mutual=true` 유지·상위
mTLS 재연결·복구 후 OrderCompleted 0→9 처리 지속), Redis event stream 만 재시작 시 새 epoch(관측/rewind = 런타임 재구축, ADR-051)로 돌고 복구 대상
원장·미션·바인딩은 SQLite persist 가 들었다. **재현은 `run-local-stack.ps1 -RestartFleet` 로 배선**(SSOT `Get-FleetEnv` 로 기동/재시작 env 공유 = drift 0).
**TASK-170 잔여 = live 로봇 이어받기 루프(B2 게이트)뿐.** ⚠ 미푸시 누적(이 세션 + #174 6 + #173 10)·CI 차단 중(리셋 후 마커 없이 push+`gh workflow run` 크로스OS).
〔직전〕 **Build Phase — TASK-067 종결 (#174): 브로커 ACL 결정된 보류 + 콘솔 배포 형상 결정·구현.**
남은 결정 잔여를 닫았다 — ① 브로커 인증/ACL = **결정된 보류**(RSK-015: rumqttd 0.20 토픽ACL 불가·inter-fleet 은
브로커 인스턴스로 구조 격리·intra-fleet 수용·필요 시 ADR-058 신원+내장 인가훅) · ② **ADR-059 신설**(콘솔 = 정적
`client/dist` 를 **Solution 서버가 tower-http `ServeDir`+SPA 폴백으로 직접 서빙**, 무게이트웨이·직결 정합, `/api`
동오리진) + **구현·verify-by-running 완료**(실 dist+실 서버: 정적·SPA 폴백·에셋·라우트 우선·/api 비잠식 5동작).
곁가지로 ADR-053 토폴로지 근거 교정(단일 멀티맵·멀티플릿 둘 다)·ADR-022 명료화(엘리베이터 핸드오프=Coordinator
별도 평면). **TASK-067 = 실작업 전부 Done.** 다음 = TASK-170 mid-task 복구.
⚠ 미푸시 누적(이 세션 6 + #173 의 10)·CI 차단 중(리셋 후 마커 없이 push+`gh workflow run` 크로스OS). 〔직전〕
**Build Phase — TASK-067 conduit 오케스트레이션 + F1 전역 포트 이전 종결 (#173, ADR-057).**
`run-local-stack.ps1 -Conduit/-Alarm` 이 슬라이스 B/C 실 스택을 재현 가능하게 굳혔고, 그 실기동이 F1 을 fleet
자체 포트까지 확대 실측(51061 이 WinNAT excluded 범위에 걸려 `WSAEACCES` 크래시)해 Master 가 F1 전역 이전을
결정(+"Linux 도 포함") → 전 리스너를 32768 밑으로: Fleet 21061·order-sim 21071/81/91·agent/solution 27xxx(ADR-057). 실 스택 4건 verify-by-running 관통·크레이트 테스트 0 fail. 〔직전〕
**Build Phase — TASK-172 완주: 운영현황 하루 이력의 보존 축이 화면까지 닿았다 (#170).**
#170 이 세 슬라이스로 닫았다 — **S3** 프루닝을 이벤트 결속에서 **실 벽시계·유휴 안전**으로 정착(+ mcap↔ops 두 축
관계 문서화), **S4a** 보존 설정 백엔드(**fleet 소유·영속·런타임 실효** `GET/PUT /config/retention`, Administrator+
사다리 게이트), **S4b** 보존 설정 UI. **S4b 는 시안 회신이 Master 개입 3건으로 전역 페이지에서 옮겨졌다** — 보존값은
관제(fleet)마다 다르므로 어느 관제를 고치는지가 화면에 서야 하고, 그 맥락은 라이브 솔루션 셀렉트가 있는 관제 뷰뿐이라
**되감기 바 오른쪽 끝 톱니 → 다이얼로그**가 됐다. 검증 = fleet serve 249 · vitest 235 · **e2e 24/24** · clippy/fmt/tsc/
eslint/build 0 · **실 바이너리(S4a)·실 스택 브라우저(S4b) verify-by-running 관통.**
⚠ 후속(선택): S2b 교차 run 벽시계 정밀도 · 알람 `Platform` 원천 · 통신두절/고아주문 Control 승격 · TASK-169 운반물 보유 잠금.

### 현재 작업 스트림 — #178 · #175 · #174 · #173(×4) · #171 · #170(×3) · #169(×2) 원문

- **#178 (2026-08-30) — TASK-060 작업 탭 Done: 작업양식 자리(placeholder) 형식화 (설계 [design_decisions_job_template_bindings.md](../03_design_artifacts/design_decisions_job_template_bindings.md)).** Master: "작업 탭 (Q2 완결)".
  실사(Explore): 자리는 `target` 안 `{name}` 암묵 토큰·Solution 검증 밖·편집기 저작 불가·시드 0 — #177 이 본 "엔드포인트 부재" 보다 깊은 벽. 하류(제출→`expand`)는 #176 브리지로 완성.
  **Master 결정(AskUserQuestion 2)**: D1=파생·문자열 · 범위=tracer(L2+L3, 편집기 L1 후속) · D2=Solution 노출.
  **L2**: `skeleton_placeholders`(substitute 미러·distinct)+`JobTemplate.placeholders`(`#[sqlx(default)]` 파생, list/get/create/update)+`validate_skeleton` 빈 자리 422 · openapi/클라 재생성. **L3**: `ConsoleOrderBody` job_template 팔·`/job-templates` 로드·양식→자리 입력→bindings 제출·빈 자리 선-검증·자리없음 안내·로케일 3종.
  **검증**: Rust 5 + **실 바이너리 왕복**(solution-serve-test+docker: POST `{station}`→`placeholders:["station"]`·GET·list·빈 `{}`→422·delete) · tsc/eslint/build 0 · vitest **236** · **e2e 12 실 브라우저**(작업 탭 신규 3).
  **AppShell 오판 정정**(Master 지적): 오더 다이얼로그는 AppShell 아니라 `features/fleet/` 모달(관제 소환)이 올바름 — grep 잡음 오독. **프리티어 사고**: 설정 없는데 기본 prettier 로 전 파일 churn(작은→큰따옴표)→`git show HEAD:path` 원복·논리편집 재적용, [[no-prettier-eslint-is-the-gate]] 신설. 후속(둘째 층)=편집기 target 저작·자리 라벨/타입·TASK-146. ⚠ 미푸시 누적·CI 차단.
- **#175 (2026-08-29) — TASK-170 ㉮ 전 mTLS·도커 3서버 복구 드릴 실증.** Master: "TASK-170 진행" → 잔여 두 갈래 중 **㉮ 도커 3서버 복구 드릴** 선택(AskUserQuestion).
  TASK-067 종결(#174)로 도커 환경 게이트 열림. `run-local-stack.ps1`(mTLS 기본) 3프로세스 기동(Fleet `mutual=true`·gRPC https) → order-sim 상위 push 인플라이트 축적(kill 직전 189) → **Fleet 만 mid-flight kill → 동일 `FLEET_PERSIST_PATH` 재시작** → 배너 **`restored 136 orders, 140 missions`**.
  복구 후 처리 지속(OrderCompleted 0→9·TaskCompleted 39·상위 mTLS 재연결 err 0). Redis event stream 은 재시작 시 새 epoch(관측/rewind = 런타임 재구축, ADR-051), 복구 대상 원장·미션·바인딩은 SQLite persist 가 든다.
  **재현 배선**: `run-local-stack.ps1 -RestartFleet`(SSOT `Get-FleetEnv` 로 기동/재시작 env 공유 = drift 0 · `-RestartFleet` 분기를 Solution 기동 앞에 두어 Solution/order-sim 무영향) — 검증에서 fleet pid 20432→25044 교체 + `restored 176 orders, 187 missions` + stack.pids 정확 갱신. 변경 = `deploy/run-local-stack.ps1`+문서.
  **이어서 B2 청소 묶음 실사·재분류** (Master: "B2 게이트 이어서" → "가부터 시작"): "B2" 라벨 세 겹 정정(conduit 실배선 #163 완료 · 백로그 "실드라이버 전 묶음" · 첫 실어댑터=TASK-142). **TASK-170 이어받기 게이트 = 실 vda5050 아니라 conduit-robot 구동 확장**(report_recovery 계약 이미 존재)으로 정정. B2 청소 = **Item 3 완료**(IoSignalValue `as_*` 비대칭 해소·커밋 `bb85ad0c`) · **Item 1 보류**(non_exhaustive: navigation tracer 실측 → 소비자 전부 workspace 내부·서드파티 유입경로 없음[Master: 비공개·자체제작] → ADR-019 §4 전제 재검토) · **Item 2 = 시뮬 센서 계층 착수 시 함께**(Master 지적 = 시뮬 센서 계층이 실 소비자, 확실 예정) · (나) 실충전=벤더 사양 별도. **원칙: 기준은 만들어보고 제시**(memory `standards-from-building-not-declaring`). ⚠ 미푸시 누적(㉮+Item 3 코드 포함)·CI 차단.
- **#174 (2026-08-29) — TASK-067 종결: 브로커 ACL 보류 + 콘솔 배포 형상(ADR-059) 결정·구현.** Master: "TASK-067 잔여 마무리".
  ① **브로커 인증/ACL = 결정된 보류** — rumqttd 0.20 실사: 접속 인증만·토픽 ACL 없음·mTLS CN 미전달. inter-fleet 은 브로커 인스턴스로 구조 격리, intra-fleet 로봇 대 로봇만 잔여 = **RSK-015 수용**(필요 시 ADR-058 신원+내장 인가훅, 외부 브로커 아님). VDA5050 도 인가를 브로커 위임(동일 벽).
  ② Master 재확인으로 **ADR-053 토폴로지 근거 교정**(단일 플릿 멀티맵 ① · 멀티 플릿 ② **둘 다** 1급 — 내 "프로덕션=단일 플릿" 오독 정정) + **ADR-022 명료화**(엘리베이터 1→2층 = UC-F3, 미션 플릿전역 소유, 멀티플릿 핸드오프=브로커 재-home+Fleet Coordinator **별도 평면**, conduit MQTT 아님).
  ③ **무게이트웨이 반성** → **ADR-059 신설·Accepted**: 콘솔 = 정적 `client/dist` 를 **Solution 서버가 tower-http `ServeDir`+SPA 폴백으로 직접 서빙**(`/api` 동오리진, 리버스프록시/게이트웨이 없음, 인증서=운영자 PC 사설 CA 신뢰). 게이트웨이 동인이 폐쇄망·표면 셋·균일 bearer 에선 약함 → 직결 미덕(단순·책임소재 명확). 나머지 배포 형상(패키징·자산 B10/B39·네이티브 B8·토폴로지)은 트리거별.
  **구현·verify-by-running**: solution `serve.rs mount_console`(`PROBE_CONSOLE_DIR` 게이트·`build_router` 무변경). 실 dist+실 서버 5동작 관통(`/`·`/dashboard` SPA 폴백=index·`/assets/*.js`·`/health` 라우트 우선·`/api/v1/auth/me`=401 비잠식). check/clippy 0. 커밋 6(문서 5 `[skip ci]` + 코드 1 마커 없음). ⚠ 미푸시·CI 차단. **TASK-067 Done → 다음 = TASK-170.**
- **#173 (2026-08-29) — TASK-067 conduit 오케스트레이션 + F1 전역 포트 이전(ADR-057).** Master: "TASK-067부터" → 슬라이스 선택 "오케스트레이션 스크립트".
  `run-local-stack.ps1` 에 `-Conduit`(order-sim 대신 임베디드 브로커+`conduit-robot`·stub 0·DEMO_PATROL·plaintext 함의)·`-Alarm`(래치 E-stop) 추가.
  **verify-by-running 이 F1 을 fleet 자체 포트까지 확대 실측** — fleet gRPC `51061` 이 WinNAT excluded 범위(50997–51096)에 걸려 `WSAEACCES(10013)` 크래시.
  **Master 결정 = F1 전역 이전 착수 → ADR-057**: Fleet `51061→21061`·order-sim `51071/81/91→21071/81/91`·agent/solution `47xxx→27xxx`(바이너리 기본값, 전 OS 32768 밑). 실사 grep 전수 치환(agent `#[cfg(test)]` 51091 은 대상 밖).
  **실 스택 4건 관통**: 세 모드 크래시 소멸 · conduit navigate 디스패치 MQTT 왕복(슬B) · E-stop 알람 Fleet `alarms[]`(슬C·origin Robot) · 기본 주문 왕복 OrderCompleted. 크레이트 테스트 0 fail. (포트 커밋 3건 완료.)
- **#173 (2026-08-29) — F2 경화: agent/signal 표면 mTLS 강제 (Master: "이어서 F2").** 실사 함정 = Solution 세 표면(HTTP API 8080·agent 27420·fleet-signal 27421)이 전역 `PROBE_TLS_CLIENT_CA` 공유 → 전역으로 켜면 bearer HTTP API 까지 mTLS 되어 콘솔 붕괴. **Master 결정 = 전용 env**: `probe_tls::ENV_AGENT_CLIENT_CA`+`server_transport_with_client_ca`(서버 cert/key 공용·client-CA 만 표면별). agent/signal 이 그 변형으로 클라 인증서 강제, HTTP API 는 bearer 유지. run-local-stack mTLS 자동 주입. **verify-by-running**: 배너 agent/signal `mutual=true`·HTTP `mutual=false` · openssl 27420 certless=`certificate required` 거절·cert 제시=핸드셰이크 성공·8080 certless 수용. clippy/fmt 0·probe-tls 테스트 통과. (mTLS 는 `-plaintext` 대비 별도 피쳐 불필요 — Master 질문 답.) ⚠ 미커밋.
- **#173 (2026-08-29) — mTLS conduit 로봇 (Master: "나머지 잔여 한개만 더. mTLS").** conduit 크레이트는 `connect_mtls`/`serve_mtls`+tracer 이미 보유 — gap = 실 경로 배선. fleet 브로커(`rumqttd::TlsConfig::Rustls`=클라 인증서 요구)·`wire_conduit_robots`(fleet 어댑터 connect_mtls)·`conduit-robot` bin(serve_mtls·probe-tls 정규 dep)·`run-local-stack -Conduit`=mTLS 기본(`-Plaintext`=cert-free). **verify-by-running 양쪽**: `-Conduit` 브로커 `[mTLS]`·robot mTLS·디스패치 관통 · `-Conduit -Plaintext` 평문·디스패치 관통. clippy/fmt 0·conduit 테스트 8/0(mtls tracer 포함). ⚠ 미커밋.
- **#173 (2026-08-29) — Solution-주도 SyncSimulation (Master: "SyncSimulation 진행" → "최종 e2e").** 배선은 전부 존재(3 트리거·`ORDER_SIM_GRPC_URL`·0028·수신부, TASK-158) — gap = 실 스택 검증뿐(E2E 가 order-sim 목킹). `run-local-stack.ps1` non-conduit Solution env 에 `ORDER_SIM_GRPC_URL`(21081)+클라 mTLS(`-Sync` 무대) + **E2E `simulation-sync.spec.ts`** 신설(목킹 제거·실 push→`/state`=sync 관통, `E2E_ORDER_SIM_LIVE=1` 게이트, tsc/eslint 0). **verify-by-running**: 실 스택에서 예약 생성 2초 만에 order-sim `config_source` file→sync·solution_id 일치·시드 예약 적재 = **실 스택 최초 push 실증**. ⚠ 미커밋(스펙+`-Sync`+README+docs)·CI 차단 중 push 유보.
- **#171 (2026-08-23) — 리스크 청산: RSK-011 · RSK-014 둘 다 Closed.** Master 지시.
  **문서 드리프트 4건 정정** — 활성 Task 표의 TASK-172 행·다음 시작점·핵심 필드 3셀(#157 시점 잔존) · `risk_register` 의 RSK-014 ② 미반영.
  **푸시** — 93커밋을 올렸다. head 마커가 `[skip ci]` 라 워크플로는 돌지 않았고(확인 완료), CI 는 여전히 차단 상태다
  (야간 Security 스케줄이 8/19~8/23 매일 4~6초 만에 죽고 잡의 `steps` 가 비어 있다 = 잡이 시작조차 못 함).
  **RSK-011** — 실사가 리스크 문구를 두 군데 정정했다: 생산자도 세 번 나누어 발행했고(`safety_thread.rs` 마지막 세 줄),
  소비자는 Fleet 어댑터가 아니라 `ControlThread` 였다(같은 틱 2단계 grade + 3단계 envelope). 은퇴 모양을 띄운 독립 프로그램이
  **200만 회 중 101만 회 혼합 관찰** — 단위 테스트가 양쪽을 따로 돌려서 안 보였을 뿐이다. Master 결정 = **arc-swap 스냅샷**:
  `RuntimeHealthSnapshot` 한 벌을 `SharedHealth` 가 통째 교체하고 읽기는 lock-free 로 남는다(뮤텍스로 묶으면 E-Stop 판정이 락에 의존해
  안전 hot path 가 후퇴한다). `SharedSafetyState`·`SharedHealthState` 은퇴(u8 등급 인코딩 동반 제거) · 패닉 경로도 한 번의 발행(등급 상향 래치).
  **RSK-014 ③** — clippy 게이트를 세웠다. 프로덕션 **93건**(리스크 문구의 「1,015」은 테스트 포함 수였다) → **25건 전환 + 68건 `#[expect(reason)]` 30블록**.
  전환 중 실물은 실드라이버 poisoned lock → `DeviceError`, Solution 발견 캐시의 영구 장애 방지, MPPI 의 `Normal::new` 진짜 실패 가지 제거(결정론 무영향).
  **검증**: 워크스페이스 clippy 0 · `serve` 피처 clippy 0 · `cargo test --workspace` **126스위트 0실패** · fleet serve **249** · probe-runtime **129** · fmt 0.
- **#170 (2026-08-23) — TASK-172 S4b: 보존 설정 UI (되감기 바 톱니 → 다이얼로그).** Master 「구현시작하자」. 시안 요청 후 회신 대조에서 **Master 개입 3건**을 발견 = 전역 설정 페이지가 아니라 **관제 되감기 바 오른쪽 끝 톱니 → 다이얼로그**로 이동(보존값은 관제[fleet]마다 다르므로 어느 관제를 고치는지가 화면에 서야 하고, 그 맥락은 라이브 솔루션 셀렉트가 있는 관제 뷰뿐이다). 디자인이 `SettingsView.dc.html` 회수·`RetentionSettings.dc.html` 신설.
  **구현**: `RetentionSettings.tsx`(MUI 다이얼로그: 스코프 줄·두 필드 스텝퍼·읽기전용 경계·적용됨/실패 칩)·`RewindBar` 톱니(`onOpenSettings`)·`FleetView` 배선·`fleetOpsHistory` `getRetention`/`putRetention`·`fleetTypes` 재노출·RBAC `fleet:configRetention`(**시안 리터럴 대신 `hasPermission` 사다리로 구현**해 developer 포함·서버 `role_at_least_administrator` 정합)·배럴 `FastRewind`·로케일 ko/en/zh 25키. **S4a 백엔드는 그대로 유효**(fleet 소유 결정이 Master 지적1과 일치).
  **검증**: tsc/eslint/build 0·**vitest 235**(+4 get/putRetention)·**fleet-monitor e2e 24/24**(신규 톱니→다이얼로그→GET 30/24→7 수정→저장→PUT{7,24}→적용됨→재잠금, **실 Solution 스택+브라우저 verify-by-running**). 커밋 = feat+docs. **TASK-172 완주.**
- **#170 (2026-08-23) — TASK-172 S4a: 운영현황 보존 설정 백엔드 (fleet 소유·영속·런타임 실효).** S3 마감 후 Master 「이어가줘」 → S4 착수. 실사: 설정 페이지=placeholder만·범용 config 저장소 없음·fleet 보존=기동 env 전용. **Master 결정(AskUserQuestion)**: ① S4=**fleet 소유·영속·런타임 실효**(콘솔↔fleet 직결, Solution DB/SyncFleet 미경유) · ② **시안 요청**(design-context 캔버스 §🎨 push 완료).
  **구현**: 신규 `retention_config.rs`(`retention_config.json` 파일=SSOT·env=폴백·두 `Arc<AtomicU64>` ms 라이브값) · recorder/index writer를 `u64`→`Arc<AtomicU64>` 라이브 읽기 전환(프루닝마다 read=재시작 없이 반영) · `GET /config/retention`(any token)·`PUT`(Administrator+ = `ws_auth::role_at_least_administrator` 사다리) → 두 축+읽기전용 경계(`calendar-day`·UTC offset) · wire DTO 2 · WsState/ReplaySources/ws_router 배선 · openapi+client 재생성. ⚠ 실 결함(실구동이 잡음): `load_or_init`이 recorder보다 먼저라 dir 미존재 seed 실패 → `create_dir_all` 추가.
  **검증**: retention_config 유닛 4·ws_auth 사다리 1·rewind 통합 4·**serve 249**·rewind **13**·clippy/fmt 0·기본 피처. **실 바이너리 왕복**(verify-by-running): seed {30,24}→GET 200(offset 540)→operator PUT **403**→admin {7,12} 200→GET·파일 영속→PUT 0 **400**. 커밋 = feat+docs. **다음 = S4b UI(시안 회신 후).**
- **#170 (2026-08-23) — TASK-172 S3: 운영현황 하루 이력 보존·프루닝 정착.** #169 다음 시작점(S3). 착수 실사 = writer 가 이미 30일 프루닝 중이나 **이벤트 흐름에 결속**(배치 도착 시만·cutoff=관측된 최신 이벤트 wall_ms)이라 유휴 시 정지 — 결함 아닌 「정착」 대상.
  **Master 결정(AskUserQuestion) 2건**: ① 보존 축 = **mcap(24h 재생)↔ops(30d 집계) 두 창 유지 + 관계 문서화**(ADR-056 D4 「한 축」=하나의 보존 관심사·S4 설정 표면에서 함께 노출이지 하나의 값 아님) · ② 유휴 프루닝 = **넣는다**(startup + 시간 기반).
  **구현**(`timeline_index.rs`·`bin/serve.rs`): 채널 `tokio::mpsc`→`std::sync::mpsc`(`recv_timeout` — 배치 없이 10분마다 프루닝 시계 확인) · startup 프루닝(기동 즉시) · 시간 기반 주기 프루닝(실 `SystemTime::now()`·시간당) · `spawn_with`(clock·wake·interval 주입)로 단위 검증 가능화 · `RETENTION_DAYS_DEFAULT` SSOT(bin fallback 참조·미사용 상수 실효) · writer 노트에 두 축 관계 명문화.
  **검증**: writer_tests 3(startup·유휴시계·배치경로 — 실 스레드+주입 시계+실 SQLite)·fleet serve **244**(241+3)·기본 피처 check·clippy(`from_mins`)/fmt 0. **실 바이너리 구동**(verify-by-running): 시드 stale 행 기동 후 프루닝→0 · 라이브 patrol 이벤트 4행(`MissionStarted`/`TaskStarted`/`ZoneEntryGranted`) 신규 채널로 인덱스 적재 · 배너 두 축 각각 노출. **다음 = S4 설정 페이지.** 상세 = [세션로그 #170](../members/lim8603/workspace/session_logs/session_2026-08-23_004.md) · [TASK-172 §S3](../04_implementation/tasks/TASK-172.md).
- **#169 (2026-08-23) — 이월 처리: 타임라인 축 기동 (접속 시 실 녹화 히스토리 시드).** Master 「이월부터」. #168 착수점.
  콘솔 접속 시 그 순간부터 이벤트만 쌓여 접속 전 알람이 카운트·마커에 안 잡히던 것 → `fleetSlice.timelineSeeded`(병합·dedup·내림차순·`TIMELINE_LIMIT`·무배지)+`timelineKey` · `FleetView` 시드 훅(`live&&simTimeMs≠null` 1회 `fetchRewindManifest`→`fetchRewindWindow(atMs=now,span=max_span)`→dispatch, 503/실패 조용히 스킵, `seededRef` 1회성). **합성 금지·실 데이터 그대로.** 심각/경고/정보 카운트·재생바 마커가 `state.fleet.timeline`에서 파생하므로 시드 한 곳이 레버. 검증 vitest **223(+4)**·**fleet-monitor e2e 21/21**(신규 시드 e2e: `/rewind` mock→접속 전 Critical 알람이 타임라인·심각 카운트에)·**실 스택 브라우저 구동**(verify-by-running)·tsc/eslint 0. 커밋 `ab8ee57`. **남은 논의(보존/초기화 정책)는 Master 별도 세션.**
- **#169 (2026-08-23) — 알람 원천 분류 체계 (ADR-055) + a·b 구현 (Master 주도 논의).** Master: 알람 원천을 엄격히 구분하되(로봇 발생 vs 관제 발생) 표현은 단일 창구로 통합. 예 = 로봇 정상인데 E-Stop 알람 → 관제 「미스매치」 알람.
  **〔실사〕** 원천 필드 없음(`source`=식별자)·미스매치 감지 없음(오히려 `from_pb_state`가 알람으로 상태 덮어써 은폐)·관제 자체 발생은 주문 알람뿐. **〔분류 확정〕** 4축 직교(원천[신설]·지속성·등급·복구). 원천 3값 = `Robot`/`Control`/`Platform`. **agent=관제 팔다리라 별도 origin 아님**(agent발 조건 저자=Control). sim 서버(robot/order-sim)=독립 동작 전제라 알람 밖 · agent SW 인스턴스 상태 축=별개 창구. **`Platform`(agent OS 자원)은 canonical 명명만·구현 보류**(Master).
  **〔a — 원천 필드〕** `AlarmOrigin{Robot,Control}` enum(+`as_str`)·`Alarm.origin`(#[serde(default)]=Robot)·`AlarmRaised{origin:String}`(stringly, grade 선례·serde default)·`AlarmLive.origin`·`FleetEvent.origin`. stamp: 로봇 알람=Robot(기본)·주문 알람=Control. openapi+client 재생성. 표현 통합 유지(원천별 분기 없음, 데이터만 보존).
  **〔b — 미스매치 감지기〕** `RobotInput.reported_fault` 추가 → `detect_state_mismatches`(begin_tick, fold 뒤): 불변식(alarms non-empty ⟺ fault≠None) 위반 시 `robot_state_mismatch`(Control·Standing·Danger·Manual·source=robot_id) raise, 일치 시 clear. `from_pb_state` 파생 fault(운영 지속)와 **공존**. **`reconcile_source`가 Control 알람 안 지움**(origin 가드 = a의 첫 실효). `emit_alarm_transition` 추출로 로봇/미스매치 공용.
  **검증**: probe-alarm 29·probe-event 30·fleet serve **237(+1)**·workspace 0실패·vitest 219·clippy/fmt/eslint 0. ⚠ 실 활성 미스매치 데이터 구동은 TASK-067 3서버 스택 게이트(단위 커버). 상세 = [ADR-055](../03_design_artifacts/adrs/ADR-055_Alarm_Origin_Taxonomy.md) · [세션로그 #169](../members/lim8603/workspace/session_logs/session_2026-08-23_003.md).

## #183 마무리 하베스트 이관분 (2026-09-04, R1 — `project_state.md` 최근 3세션 = #183·#182·#180 유지)

### 한 줄 상태 — #179 문단 원문

**Build Phase — ADR-060(구조화 바인딩) + Slice 1 포트 방향 Done (#179). 다음 = 레이아웃 편집기 디자인·사용성 개편 특별세션.**
작업양식 자리(placeholder)의 정체 = **"어느 설비의 몇 번 포트"**(Master 현장: 운반·작업 = 설비 상호작용). ADR-060 = 스텝 target 을 문자열 → **타입드 바인딩**(`Node | Port`, tracer). Slice 1 = 캐노니컬 `PortDirection`(In/Out/Both) 저작(entity·오버레이 검증·프론트·편집기 select·로케일 — probe-world 10·serve overlays 6·vitest 23·tsc/eslint 0). 포트 소유 = **Equipment 확정**(S2). 편집기 **배경 깜박임 버그 수정**(backgroundTiles `useMemo`). 서버 기동 실사(관제 끊김 = Fleet 미기동 진단 · 라이브 솔루션 복사 확인 · 포트 배지 = 노드당 포트 개수). ⚠ 미푸시·CI 차단. 〔직전〕

### 현재 작업 스트림 — #179 항목 원문

- **#179 (2026-08-30) — ADR-060(구조화 바인딩) + Slice 1 포트 방향 + 편집기 실사.** 브리핑→"TASK-060 시작"→자리 라벨/타입(D1 (A)→(B))→실사가 자리=포트로 재규정→현장지식(포트=설비 상호작용·셀=포트·방향·소유)→"이미 그렇다는 근거 아님" 교정→"동의 그 방향으로"→Slice 1→서버 기동→"버그부터"→"관제 왜 죽었나"→"복사 확인"→"마무리".
  **자리 재규정**: 작업양식 빈칸은 대개 포트(설비 상호작용). 포트는 이미 1급 엔티티·Fleet `PortMap` 이 이미 해석 → 도메인 신설 불필요([[job-template-placeholder-is-a-port]]). **[ADR-060]** 스텝 target = `TaskBinding{Node|Port}`(tracer). 완결 슬라이스 S1 방향·S2 소유·S3 target=바인딩·S4 오더 폼 피커+expand.
  **Slice 1 Done**: `probe_world::PortDirection`(In/Out/Both·기본 Both 비직렬화)+오버레이 검증+프론트 파싱+편집기 방향 select+로케일×3. probe-world 10·solution overlays 6·tsc/eslint 0·vitest 23. **소유=Equipment 확정**(충전기·STK·컨베이어 포괄, S2).
  **편집기 실사**: 배경 깜박임 수정(backgroundTiles `useMemo` — pointermove 재렌더가 타일 effect 를 매번 재실행하던 것) · 관제 끊김 = Fleet 미기동(netstat `SYN_SENT` 실측) · 라이브 복사 = `Created` 초안+오버레이 완전 복사 확인 · 포트 배지 = 노드당 포트 개수. 커밋 f7bbdf5·24550666·b518d4fc + design-context(시안 요청). memory 4 신설. ⚠ 미푸시·CI 차단. **다음 = 레이아웃 편집기 디자인·사용성 개편 특별세션.**

## #185 마무리 하베스트 이관분 (2026-09-05, R1 — `project_state.md` 최근 3세션 = #185·#184·#183 유지)

### 한 줄 상태 — #183 상세 2단락 원문

**Slice 2** = probe-world `Port.equip_id`(없으면 물리만) · 오버레이 검증(설비 → 포트 순, 매달린 소유 422) · 편집기 포트 패널 「소유 설비」 select(배치 + 포트 개수 · 미지정 안내) · 노드 포트 배지 붉은 링 · 로케일 3 · e2e 실 브라우저 11(설비 먼저 → 포트 → 소유 → 저장 → 서버 `equip_id` 확인). 실측 교훈 = OL `singleclick` 250ms 더블클릭 창(테스트 속도 문제, 제품 결함 아님).
출발 = 편집기 「통신」 탭 세로탭 과밀 → 화면 공간과 소유 계층 분리 → 비교표(솔루션 vs 기준정보) → **현장 사실: 규약이 갈리는 단위 = 고객사**(사내 기준 / 우리 표준 그대로 / 협의 후 변경) → **조직 소유**. 표준 템플릿 = 시스템 제공 불변 행(복제만) · 인스턴스 층 없음(튜닝 = 설비 배치 타임아웃 오버라이드) · **매체 = 규약 속성** · 오버레이 = `direct_comm{protocol_id}` 참조 · 불변성 = **매니페스트 규약 핀**(SW 핀 관용구·버전 행). 어휘 「통신」→「규약」 · 「규격」→「표준 템플릿」 · E23 제외. 검수 3건: 시뮬레이션 메뉴 「가상」 제거(ko/en/zh+시안) · 설비 타입 추가는 코드에 이미 있음(브라우저 확인, 시안만 요청) · 솔루션 상세 헤더 「레이아웃 편집」(Draft 한정, 글자 링크 제거, 브라우저 확인). 디자인 요청 2블록(검수 3건 · 규약 기준정보). 〔직전〕

### 현재 작업 스트림 — #182 · #180 항목 원문

- **#182 (2026-09-03) — 설비 세 층 확정(ADR-062) + TASK-173 S1 타입 층 완주.** 브리핑→Master 논의 재개(질문 4→회신)→입구 비교 (A)~(D)→"AppShell 레퍼런스+인스턴스 / 편집기 인스턴스만?"→**"편집기에서도 하지 말자 · 원칙으로"**→"이대로 확정·수정계획"→"바로 착수"→S1.
  **결정**: ① 타입(레퍼런스·글로벌) → ② 개체(글로벌) → ③ 배치(솔루션). **기준정보(타입·개체)는 AppShell 만, 편집기는 배치만.** 오버레이 `equipment_id` 참조만 · 코드 상수 7 → 범용 시드 · 배정 단계 없음(배치=배정) · 편집기 개체 속성 읽기 전용(형상관리 경계 = 오버레이+월드팩) · Fleet 무변경(IR 조인) · 로봇 대상 아님(B56 이월). #146 "모델 층 없음"은 트리거(같은 사양 반복) 발동으로 대체.
  **S1 Done**: 0039(타입 테이블·시드 7·`type_id`·제조사 이동·뷰 2) · `/equipment-kinds`·`/equipment-types` CRUD · AppShell 2단 + 개체 패널 · 로케일 · 테스트. 검증 lib 113·통합 그린·clippy/fmt 0·tsc/eslint 0·vitest 245·e2e 실 스택 29. 시안 요청 = design-context §🎨 설비 세 층(회신 대기 — S2 편집기 패널은 회신 전이면 tracer). 결함 교정: e2e 이름 셀 배지가 접근성 이름을 깨뜨림(배지 별도 칼럼) · 토스트 겹침.
  **Security green**: h2 0.4.19·js-yaml·nanoid 실수정 + rustls-webpki 4건 판정(rumqtt 전이 고정·`vulnerability_management.md` §4.1) · security.yml 야간 스케줄 제거(수동 게이트).
  **CI 백로그 청산**: 리셋 확인(56s 실행 vs 3s 즉사)→미푸시 52 푸시→ci.yml 풀런 반복(자동취소 감시)으로 **#166~#179 크로스OS 그린**(fmt 2·clippy pedantic 3·agent `safe_entry_path` `C:\` 전OS 거부[보안·크로스OS]·ubuntu 디스크 확보 = 4건). run 33644856208 completed/success. **미푸시 0.**

### my_state 활성 Milestone 셀 — #182~#173 원문 (#185 시점)

| 활성 Milestone | **MS-005/007/008 병행 — #182(2026-09-03): ADR-062 설비 세 층 확정 + TASK-173 S1·S2·S3 한 세션 완주(0039·0040·0041 · AppShell 2단 · 편집기 개체 고르기 · 설치 위치/타입 교체). 다음 = ADR-060 Slice 2 포트 소유 → ADR-061 통신.** 〔#181〕 설비 신원 3층 확정(코드 0). 설비 한 대가 **두 신원**(기준정보 `equipments` 개체 ↔ 오버레이가 `crypto.randomUUID()` 로 발급, 참조 0)임을 실사로 확인하고 층을 **① 타입(레퍼런스·지금 `equipment_types.rs` 코드 상수) → ② 개체(`equipments` 테이블) → ③ 배치(오버레이·솔루션 소유)** 로 확정. **Master 결정 = 레퍼런스 만든다**(순서·범위 미결). 근거 = `ia_map` §6 이 설비를 **Pattern B** 로 이미 분류했고 §9.2 가 *"충전기=설비 종류(제원), 물리 위치=배경 오버레이 포트"* 로 갈라 놓았는데 **로봇·운반물·SW 는 갔고 설비만 안 갔다**. 배치는 **승격 게이트 대상**이라 솔루션에 남는다(로봇 `seed_pose` 선례를 베끼면 안 됨). 솔루션 생성에 설비 배정 축이 없는 것은 누락이 아니다 — 로봇=이동체라 배정, 설비=붙박이라 **배치가 곧 배정**. **ADR-060 Slice 2 = Blocked**(D1 설비 한정·D2 선택+검증 승인 완료, 가리킬 신원 미정 — 착수 직전 Master 가 멈춰 틀린 참조가 굳는 것을 막았다). 부수 = **리스크 문서 드리프트 4건 정정**(RSK-011·RSK-014 는 #171 에 이미 Closed 였는데 브리핑이 stale 셀을 읽었다 · 열린 RSK-013·RSK-015 는 표에서 누락돼 있었다). `/design-sync` 는 여전히 막힘(오류 문구는 **대화형 터미널 `/design-login` 1회**를 주장 — 시도 가치 있음). 〔직전〕 **#180(2026-09-02): 세 축 완결.** ① **직접 통신 프로파일 모델 확정([ADR-061])** — 설비↔로봇 직접 통신(PIO)을 **솔루션 소유 단계-시퀀스 프로파일 + 계층 매체**로. 레거시 현장 소스 교차분석이 *비트맵 아니라 단계 시퀀스*(방향별 8비트 신호맵+거동 5클래스+단계별 기대입력·출력·타임아웃)임을 확정 — 파형 불필요·타임아웃 단계 스칼라(설비 응답 T1=최빈 실패)·`PIO_TIMEOUT`(ADR-055 Control)+재시도. 매체=전역+설비 오버라이드·통신 ID=포트·custom=골격 파라미터화. **구현 0**(ADR-060 S2 소속 전제). ② **Security green** — h2·js-yaml·nanoid 실수정 + rustls-webpki 4건 판정(rumqtt 전이 고정)·야간 스케줄 제거(수동 게이트). ③ **CI 백로그 청산** — 리셋 확인→미푸시 52 푸시→ci.yml 풀런으로 **#166~#179 크로스OS 그린**(fmt·clippy·agent `C:\` 경로버그·ubuntu 디스크 4건 수정). **미푸시 0.** **다음 = 레이아웃 편집기 개편 특별세션(통신 탭 재설계 포함, 디자인 회신 대기).** 〔직전〕 **#179(2026-08-30): [ADR-060] 스텝 target = 구조화 바인딩(`TaskBinding = Node \| Port`, tracer) 결정 + **Slice 1 포트 방향(In/Out/Both) Done** + 레이아웃 편집기 배경 깜박임 수정. 자리(placeholder)의 정체 = 포트(설비 상호작용)로 재규정, 포트 소유 = Equipment 확정(S2). 다음 세션 = **레이아웃 편집기 디자인·사용성 개편 특별세션**. 〔직전〕 #178(2026-08-30): TASK-060 작업 탭 Done — 작업양식 자리(placeholder) 형식화.** Solution 이 스켈레톤 target 에서 자리 파생·노출(`JobTemplate.placeholders`·빈 자리 422), 오더 다이얼로그 작업 탭이 양식→자리→`bindings` 제출(D1 파생·문자열·범위 tracer). Q2 4탭(운반·이동·작업·SW) 완성. 검증 Rust 5+실 바이너리·vitest 236·e2e 12. ⚠ 프리티어 사고→원복·memory 신설. 〔직전 #177(2026-08-29)〕 디자인 폴더 분리 + TASK-060 Q2 운반·이동 탭. ① 시안 34+support.js+창구 3종 → `design/`, 레거시 브리프 11 → `design_briefs_retired.md` 은퇴(참조 `#brief-*` 앵커), 디자인 재연결 확인. ② `OrderDialog` 운반(출발→도착+운반물 `/payloads`)·이동(지점=라이브 오버레이 존/설비 드롭다운·지목 라디오) 탭 완결, **작업 탭 연기**(각 양식 자리 스키마 조회 엔드포인트 없음 — Fleet `template.rs` write-only, Master #177). 검증 tsc/eslint 0·vitest 235·build·**e2e 9/9**(실 Solution :8080+chromium). 〔#175〕 TASK-170 ㉮ 복구 드릴 실증 + B2 청소 재분류: ㉮ = 전 mTLS·도커 3서버에서 Fleet mid-flight kill→동일 store 재시작 "restored 136 orders, 140 missions"·상위 mTLS 재연결·처리 지속 · `run-local-stack.ps1 -RestartFleet` 재현(SSOT `Get-FleetEnv`). **B2 게이트 정정** = TASK-170 이어받기 게이트는 실 vda5050 아니라 **conduit-robot 구동 확장**(`report_recovery` 계약 이미 존재). **B2 청소** = Item 3 완료(`IoSignalValue` `as_*` 대칭·`bb85ad0c`) · Item 1 보류(non_exhaustive: 소비자 전부 workspace 내부·서드파티 유입경로 없음[비공개] → ADR-019 §4 전제 재검토) · Item 2 = 시뮬 센서 계층 착수 시 함께(그 계층이 확실 소비자) · (나) 실충전=벤더 사양. **원칙: 기준은 만들어보고 제시**(memory `standards-from-building-not-declaring`). **다음 = 시뮬 센서 계층 설계 or TASK-142.** 〔직전 #174〕 **TASK-067 종결** — 브로커 인증/ACL = 결정된 보류(RSK-015) · ADR-059 신설(콘솔=Solution 정적 서빙)+구현. 〔직전 #173〕 TASK-067 대거 정리 + 보안 한 층. ① **F1 전 OS 포트 이전(ADR-057)**: 실기동이 F1 을 fleet 하드코딩 포트까지 실측(51061 WinNAT excluded→`WSAEACCES` 크래시)→ Master "Linux 포함" → 전 리스너 32768 밑(Fleet 21061·order-sim 21071/81/91·agent/solution 27xxx). ② **conduit 오케스트레이션**(`run-local-stack -Conduit/-Alarm`). ③ **SyncSimulation E2E**(`-Sync` 배선 + `simulation-sync.spec.ts`): 실 스택 최초 Solution→order-sim push 실증(config_source file→sync). ④ **mTLS conduit**(브로커·어댑터·로봇 mTLS, `-Conduit` 기본). ⑤ **F2 경화**: 표면별 client-CA(`PROBE_TLS_AGENT_CLIENT_CA`)로 agent/signal 만 mTLS 강제, HTTP API 는 bearer 유지(openssl 실증). ⑥ **ADR-058 Proposed**: 인증서 발급·수명주기 = 사설 CA(step-ca) 위임(오프라인 루트+중계·단명·ZTP) — Master 조사 후 Accepted. **10커밋 전부 미푸시**(CI 차단, 리셋 후 마커 없이). |

## #186 마무리 하베스트 이관분 (2026-09-05, R1 — `project_state.md` 최근 3세션 = #186·#185·#184 유지)

### 한 줄 상태 — #183 직전 줄 원문

〔직전 #183〕 **Build Phase — #183: 「규약」(직접 통신 프로파일) = 고객사 조직 소유 기준정보로 승격(ADR-063) + Master 시안 검수 3건 반영 + ADR-060 Slice 2 포트 소유 Done. 다음 = ADR-063 구현(규약 기준정보 · 편집기 설비 카드 「규약」 절 · 매니페스트 핀) 또는 Slice 3.**

### 현재 작업 스트림 — #183 항목 원문

- **#183 (2026-09-04) — ADR-063 규약 = 조직 소유 기준정보 + Master 시안 검수 3건.** 브리핑→확인 2건 회신(E23 제외·범용 종류 추후)→"디자인 손보기"→지시 4건→1·3 승인 실행→4 어휘(규약 ✓·표준 템플릿)→4-1 레퍼런스/인스턴스 의견→"솔루션 계층 아니었나" 비교표→현장 사실(고객사 단위)→"승인".
  **산출**: ADR-063 Accepted · ADR-061 상태 주석(부분 대체) · adr_registry · design_decisions_direct_comm_profile §#183 정련(대응표) · design-context 요청 2블록 · 코드 = nav 라벨 3언어 + `SolutionDetailView` 헤더 「레이아웃 편집」(브라우저 실측).
  **ADR-060 Slice 2 Done**("진행하자"): `Port.equip_id` · 검증 · 편집기 select · 붉은 링 · e2e 11(원인 추적 4회: 인터랙션→툴팁→더블클릭 창 확정). design_decisions_port_ownership 상태 Done · design-context ✅ 구현 반영.

## #187 마무리 하베스트 이관분 (2026-09-05, R1 — `project_state.md` 최근 3세션 = #187·#186·#185 유지)

### 한 줄 상태 — #184 원문

〔직전 #184〕 **Build Phase — #184: 클라이언트 전수 코드리뷰 + 설비 삭제 시 포트 소유권 해제 결함 수정(deleteEquipmentCommand) + SolutionsView useWatch 전환(ESLint 경고 0 Clean) + simulation 다국어 테스트 보완. 커밋 5a654063. 다음 = ① 디자인 회신 반입 → ② ADR-063 규약 기준정보 구현.**

### 현재 작업 스트림 — #184 원문

- **#184 (2026-09-04) — 클라이언트 전수 코드리뷰 및 결함/경고 4건 수정.** Master 지시(클라이언트 분석 및 코드리뷰) → 전수 점검(tsc 0·vitest 248 통과·any 0) → 식별 4건(설비 삭제 시 포트 `equip_id` 고아 저장 422 결함 · portOwner select out-of-range 가드 · `SolutionsView` `useWatch` 컴파일러 경고 · `locales.test.ts` `simulation` 네임스페이스 누락) → Master 승인 ("수정 후 커밋까지만 해주고 세션 마무리해줘" · "오늘 리뷰 기록은 세션로그에 남겨주고") → 구현·검증(tsc 0·eslint 0 clean·vitest 251/251) → 커밋 `5a654063`.

## #188 마무리 하베스트 이관분 (2026-09-05, R1 — `project_state.md` 최근 3세션 = #188·#187·#186 유지)

### 한 줄 상태 — #185 원문

〔직전 #185〕 **Build Phase — #185: 디자인 회신 17파일 반입(기준정보 통일 규격 10장 · 규약 완성 · AppShell `wired` 버그 · 재요청 4건 전부 해소) + Master 결정(출발 템플릿 라벨 「이재」·「적재」, E84 제거) + git 인덱스 복구·푸시. 다음 = ADR-063 구현 서버부터(통일 규격 목록 계약 포함).**

### 현재 작업 스트림 — #185 원문

- **#185 (2026-09-05) — 디자인 회신 반입 + Master 라벨 결정 + 세션 마감.** 브리핑(git 인덱스 0바이트 손상 발견·복구 · 미푸시 2)→Master URL 1개→`outbox/urls.md`→17파일(`design/` 16 + `design-context-append.md` 3블록 지정 위치 삽입)→재요청 4건 대조(전부 해소)→창구 📥 수신 기록→커밋 fdacaf5e·푸시·CI dispatch→Master 결정(「이재」·「적재」 채택 · #184 는 Gemini 신모델 실험 세션이었고 git 처리 미숙)→"마무리".
  **수신 요지**: 통일 규격 = 좌 452 · 헤더 53px 한 줄 · 필터 행(검색+OrgCombo 30px) · 페이저 · 「설비 인스턴스」·「소프트웨어 인스턴스」 어휘 · 임포트 버튼은 좌 헤더 잔류. 규약 = 계약 11단계 이재·적재 표 · 단계 격자 0~10 · 2단 본문(신호·비트 자리 320px + 단계 설정) · 표준 6행 · E84 신호 전부 제거. **계약 필요(구현 몫)** = 목록 페이지네이션·이름 검색·제조사 필터·규약 API·`direct_comm`·`protocol_pins`. 매체→규약 소유 UI 전환은 디자인 다음 판.

## #189 마무리 하베스트 이관분 (2026-09-06, R1 — `project_state.md` 최근 3세션 = #189·#188·#187 유지)

### 한 줄 상태 — #186 원문

〔직전 #186〕 **Build Phase — #186: ADR-063 규약 기준정보 ①~⑤ 완주 — 서버(`protocols` 조직 소유 · 버전 스냅샷 · 표준 템플릿 6 · 오버레이 `direct_comm` 참조 · 승격 핀+게이트) + 화면(AppShell 「규약」 · 격자 저작 · 편집기 「규약」 절 · 매니페스트 「규약 핀」 행). e2e 실 브라우저 5/5. 다음 = Master 검수(AI 판단 7건) → TASK-060 잔여 또는 Port 통신 ID(RF).**

### 현재 작업 스트림 — #186 원문

- **#186 (2026-09-05) — ADR-063 규약 구현 ①~⑤ 완주 (한 세션).** 브리핑→"ADR-063구현 착수"→실사→① 서버(044c08ab·CI)→② 실사=이미 있음→③ probe-world `direct_comm`+오버레이 검증/조인+0043(503bb311)→④ 승격 핀+게이트(③+④ 푸시 → ① CI cancelled·33931174095 success)→⑤ 화면 전부(fdf8c5d6·e2e 실 브라우저 5/5·회귀 15/15·CI 33932430653)→문서.
  **AI 판단 7건(Master 검수 대상, TASK-174 §판단)**: 조직 소유=필터 축 · 단계=신호 이름 배열 · 도어/충전기=설계 노트 초안 · 오버레이 참조 조직 규칙(표준 ∨ 솔루션 조직) · 롤백=핀 유지 · 초안 매니페스트=참조 미리보기 · Port 통신 ID 미착수. **기존 결함/함정 발견**: `sw_instances` 테스트 원시 `?organization_id=` + 누적 행 · `tests/test_support_gate.rs` expect_used 3(feature clippy 조합) · 같은 브랜치 연속 푸시가 앞 CI 를 취소한다(concurrency).

## #190 마무리 하베스트 이관분 (2026-09-06, R1 — `project_state.md` 최근 3세션 = #190·#189·#188 유지)

### 한 줄 상태 — #187 원문

〔#187 후반〕 **Build Phase — #187(후반): 디자인 마스터 1차 수정 8파일 반입 · 배경 버전 핀 tracer Done(ADR-020 §4 이행 · 0045) · ADR-064 배경 에디터(Proposed) + TASK-175/176 신설. 다음 = ADR-064 확인 → TASK-176(기준정보 보강) → 시안 뒤 TASK-175.**
〔#187 전반〕 **Build Phase — #187: TASK-174 후속 5/6 완료 — 계약 3건(`referenced_by{live,draft}` 0044 · `GET /protocols/{id}/pins` · `Port.comm_id`) + 화면 정합 ⓓ(상세 카드 인라인 저작 · 추가 다이얼로그 격자 제거) · ⓔ(초안 핀 점선 「예정」 칩). 남은 ⓕ(설비 카드 오버라이드 축소)는 Master 시안 손질본 뒤. 다음 = Master 시안 손질 → ⓕ → 검수 → 9/21 CI.**

### 현재 작업 스트림 — #187 원문

- **#187 후반 — 디자인 1차 수정 회신 + 배경 버전 핀.** Master URL 8건 반입(시안 7 + master-changes → design-context 새 항목 · CLAUDE.md 🧭 서식 한 줄 · design-protocol 재발급 요청) → 계약 ①~⑦ 실사표 → Master 질문(배경 버전 상세) → 실사 = 배경 버전(map_versions)·월드팩 두 축 미연결 · 편집기가 최신 버전 읽음(ADR-020 §4 미구현) → 권고(핀 신설 → 월드팩 정렬 후속) → Master 「권고대로」 + ⑦ 범위 결정 → 0045 + 핀 배선(서버 `check_map_version` · 삭제 가드 · `tests/map_pin.rs`) + 클라(`useMapVersions` · `useMapBackground(mapId, versionId)` · 생성/재핀 다이얼로그 · 관제 `mapVersionId`) → e2e 37/37 → dd95165e → ADR-064 · TASK-175 · TASK-176 · 디자인 답 확정 + 배경 에디터 시안 요청.
- **#187 (2026-09-05) — TASK-174 후속 계약 3건 (ⓐⓑⓒ).** 브리핑→Master "TASK-174 후속 6건 시작하자"→실사(회신 블록 · protocols.rs · Port · 포트 패널 시안)→서버(0044 뷰 · `ReferencedBy`/`ProtocolReference` · `/pins` · `Port.comm_id` · `validate_ports`)→클라(`useProtocolReferences`/`headPinnedBy` · 「참조 솔루션」 표 · 버전 안내 · 포트 패널 「통신 ID」 RF 전용)→게이트 각각 exit code→e2e 실 브라우저(protocols 5/5 · layout-editor 12/12, 첫 회 실패 = 매체 조회가 서버 문서(`overlay.doc`)를 봐서 편집 중 참조를 못 봄 → 편집 문서(`doc`)로)→커밋 c07d38bd `[skip ci]`→문서→Master 「ⓓⓔ 지금, ⓕ 대기」→ⓓ(`ProtocolsView`: 다이얼로그 격자 제거·`created` 폴백으로 카드 자동 열림·인라인 격자 저작·저장 막대 = 버전 안내+되돌리기/저장·낙관적 잠금 `updated_at`+`If-Match`) · ⓔ(`SolutionDetailView` 초안 핀 = 점선 칩 「예정」 + 「승격 시 head 버전으로 핀합니다」)→e2e protocols 2/2·solutions 2/2(첫 회 실패 = 만든 행이 이미 선택돼 재클릭이 토글 해제)→커밋 8fbd04d7 `[skip ci]`. **AI 판단**: 버전 안내의 n 은 행 카운트 `live` 가 아니라 `/pins` 의 「초안 아님 ∧ version = head」(서버 bump 술어와 동일) · RF 포트 통신 ID 누락 = 경고이지 422 아님 · `referenced_by_count` 합계 유지.

## #191 마무리 하베스트 이관분 (2026-09-07, R1 — `project_state.md` 최근 3세션 = #191·#190·#189 유지)

### 한 줄 상태 — #188 원문

〔#188〕 **Build Phase — #188: 디자인 2차 시안 개선 요청을 A(기준정보 정합) · B(공통 버전 모델 UX) · C(솔루션 1페이지 + 편집기 개편)로 나눠 발신 · ADR-064 Accepted · ADR-065(머리+스냅샷+핀 · 작업지시서 승인 폐지) · ADR-066(셀 배열) Accepted · TASK-175 S0 + TASK-176 서버 계약 Done(0046·0047) · A 회신 반입(시안 10 · 구현 답 6 · RBAC 표 되돌림 요청). 다음 = TASK-176 화면 구현 · B·C 회신 대기.**

### 현재 작업 스트림 — #188 원문

- **#188 (2026-09-05) — 디자인 2차 요청 3분할 + ADR-064/065/066 + TASK-175 S0 · TASK-176 서버 계약 + A 회신.** 브리핑→Master 2차 시안 개선 요청(11장 60여 항목, 원문 imported_context)→실사(버전 모델 4종 상이 · `instance_tracking` 이미 있음 · 능력 카탈로그 선례 · 생성 다이얼로그 코드에 전부 있음)→3분할 계획 + 결정 3건 권고→「이견없음」→요청 A·B·C 를 design-context 상단에 + ADR-065(한 버전 모델 · 작업지시서 승인 폐지) · ADR-066(셀 배열 = 로봇 적재 자리 + 설비 타입 포트 배열 · 배치 시 자동 생성)→ADR-064 설명·질의 2건(롤백 = 재발행 · 사본 증가 → 해시 기준 폴더 공유)→「승인」→**서버 계약**: 0046(설명 · 유일 인덱스 제거) · `CrsParams.rotation_deg` · 래스터 회전 아핀 · `/versions/vector` · `/blank` · `/source` · `/restore` · 0047(로봇 모델 8컬럼 · 설비 `ports` · `users.contact`) · probe-world `CellArray` · 배치 3종 · 사용자 잠금/비밀번호/이력 · openapi/gen:api 재생성 · 인가 스윕 7 라우트 · 게이트 전부 그린→커밋 76116324→**디자인 A 회신 반입**(시안 10 · icon-map §12 · 답 A=「참조 솔루션」 · B=계열 칩 다이얼로그 하나 · C=우측 드로어 · D=격자 썸네일)→구현 답 6(셀 키 `A1-L2` · **RBAC 표 갈림 → 코드 정본으로 되돌림 요청** · 운반물 ⑧ 새 계약 · 고정 로봇 `reach_mm`)→커밋 eee6fa80→마감.

## #192 마무리 하베스트 이관분 (2026-09-07, R1 — `project_state.md` 최근 3세션 = #192·#191·#190 유지)

### 한 줄 상태 — #189 원문

〔직전 #189〕 **Build Phase — #189(2026-09-06): 디자인 A 재발급 · B(공통 버전 모델) · C(솔루션 1페이지 + 편집기 개편) · 후속 2판(포트 별칭 · 주문 프레임 · 제목) 반입 + ADR-067(월드팩 = 승격 산출물) + 역할 부여 규칙 구현 + TASK-176 화면 사용자 · 조직 · 운반물 슬라이스 Done(0048 · 0049 · 공용 조각 `SuggestField` · `BatchCreateDialog`) + TASK-177 · TASK-178 신설. 다음 = design-context 정리(승인 대기) → 로봇 슬라이스.**

### 현재 작업 스트림 — #189 원문

- **#189 (2026-09-06) — 디자인 3판 + 후속 2판 반입 · ADR-067 · 역할 부여 규칙 · TASK-176 사용자/조직/운반물 화면 · TASK-177/178 신설.** 브리핑→A 재발급 반입(역할표 되돌림 확인 · 답 4)→Master 「자기 등급 이하만 부여 · 개발자는 개발자만」→서버 `require_role_within_reach` + 클라 잠금(auth 10 · sweep 2)→사용자 슬라이스(연락처 · 비밀번호 · 잠금 · 이력 · `MasterDetailShell.actions` · e2e 9)→B 반입(시안 4 · 은퇴 2 · TASK-177)→C 반입(시안 6 + 마스터 지시 4 · TASK-178 · 이월 「편집기 개편」 종결)→편집기 진입/월드팩 질의→**ADR-067 월드팩 = 승격 산출물**(Master 동의 · 0045 예고 후속 · 검수 「월드팩 셀렉트 잔류」 종결) + 디자인 요청 3(월드팩 칸 · 주문 프레임 · 솔루션 제목)→조직 슬라이스(0048 rename · e2e 5 · 함정: 실행 중 exe 위 빌드 os error 5 를 tail 이 가림)→포트 별칭 회신(＋/－ 유지 = ADR-066 결정 4 · 검수 「배치 포트 추가/삭제 허용」)→운반물 슬라이스(0049 ⑧ · `field-values` · `SuggestField` · `BatchCreateDialog` · e2e 4)→마감 회신(주문 프레임 · 제목 넷 · 포트 사유 줄 · 답: 브레드크럼 첫 칸 유지 · 지운 포트 되살리기 필요)→마감. **Master 검수 대상(누적)** = 서버 판단 4(#186~#187) + #188 4 + #189 2(배치 포트 추가/삭제 허용 · 잠금/비밀번호/삭제엔 대상 등급 검사 없음). 상세 = [세션로그 #189](../members/lim8603/workspace/session_logs/session_2026-09-06_001.md).

### 활성 Task — #189 원문

〔#189〕 ✅ 디자인 A 재발급 · B · C · 후속 2판 반입(시안 20여 장 · 은퇴 2) · ADR-067(월드팩 = 승격 산출물) · 역할 부여 규칙(자기 등급 이하) 구현 · TASK-176 화면 = 사용자 · 조직(0048 rename) · 운반물(⑧ 0049 · `SuggestField` · `BatchCreateDialog`) 슬라이스 Done · TASK-177(버전 모델 UX) · TASK-178(솔루션 1페이지 + 편집기 개편) 신설 · 디자인 요청 3건 중 2건 회신(주문 프레임 · 제목) 반입. ▶ 다음 = design-context 정리(승인 대기) → TASK-176 로봇 슬라이스 → 설비 → … → TASK-177 → TASK-178.

## #193 마무리 하베스트 이관분 (2026-09-08, R1 — `project_state.md` 최근 3세션 = #193·#192·#191 유지)

### 활성 Task — #190 원문

〔#190〕 ✅ design-context 정리 · 검수 10건 판정 · 「보관」 · ADR-066 Amendment 1(enable) · ADR-064/065 Amendment 1(버전 설명 제거) · 재상정 6 승인 · 디자인 동기화 요청 · TASK-176 로봇 슬라이스 Done(0050 전역 설정 · 셀 배열 · 로봇 화면 · `SettingsView`).

### 한 줄 상태 — #190 원문

〔직전 #190〕 **Build Phase — #190(2026-09-06): design-context 정리(3,814 → 980줄 · 아카이브 신설) + Master 검수 10건 판정(승인 7 · 정정 2 · 보완 1) + 「보관」 어휘 확정 + ADR-066 Amendment 1(셀은 끄고 안 지움) + ADR-064/065 Amendment 1(버전 설명 제거) + 재상정 6건 승인 + 디자인 동기화 요청 발신 + **TASK-176 로봇 슬라이스 Done**(0050 전역 설정 · `CellArrayField` · `SettingsView` · `robot_instance_rows`). 다음 = 설비 슬라이스.**

### 현재 작업 스트림 — #190 원문

- **#190 (2026-09-06) — design-context 정리 + Master 검수 10건 판정 + 결정 4(보관 · enable · 버전 설명 제거 · 접두어 전역 설정) + TASK-176 로봇 슬라이스.** 브리핑→Master 「1 정리부터 · 검수 10건 표 · 끝나면 TASK-176」→**design-context 3,814 → 980줄**(닫힌 23절 원문 → `design-context-archive.md` · §📋 열린 것 7 · §📦 요약 + 반입 커밋)→검수 10건 표(Explore 수집 · 15 → 4 압축 불일치 발견)→**Master 판정**: 1·3·4·6·7·10 승인 · **5 설명 = 배경 속성**(버전 설명 범위 확인 중) · **8 접두어 = 사용자 입력 + 전역 설정 기본값**(TASK-176 ⑨) · **9 포트/셀 = enable, 개별 셀 삭제 없음**(ADR-066 Amendment 1 · 「되살리기」 철회 · 새 시안 요청) · 4 → B57 로그인 스로틀 이월 · 2 「은퇴」 낱말 = 「보관」 권고 대기 · 문서 불일치 원장(15건 처분) = 세션로그 #190 §2 · 코드↔시안 괴리 실측(34장: 정합 12 · 부분 14 · 미착수 8)→「보관」 확정(로케일 · e2e · 용어집)→§🔄 동기화 요청→A 「버전 설명 제거」(ADR-064/065 Amendment 1) · B 「6건 승인」(원장 잔여 0)→**로봇 슬라이스**(probe-world `Cell.enabled` · 0050 `solution_settings` + `robot_instance_rows` · `settings.rs` · 배치 접두어 기본값 · `CellArrayField` · `RobotsView`/`RobotInstancePanel` · `SettingsView` · e2e robots/settings + 회귀 17 · 함정 = DataGrid 열 가상화가 좁은 패널의 액션 열을 DOM 에서 지움 · MUI Switch 역할 = `switch` · serve-test 는 `insecure-plaintext` 동반 빌드)→마감. 커밋 8 전부 `[skip ci]`. 상세 = [세션로그 #190](../members/lim8603/workspace/session_logs/session_2026-09-06_002.md).

### 상태 셀 — #190 이하 원문

〔직전 #190〕 Green — 커밋 7(문서 6 + 로봇 슬라이스 bc0ec4d5 · 전부 `[skip ci]`) · 로컬 게이트 전부 그린(fmt/clippy 0 · probe-world 65 · solution 전 스위트(`--no-fail-fast` 1회) · tsc/eslint 0 · vitest 259 · e2e robots 1 · settings 1 · master 회귀 17) · 미푸시 → 세션 끝 푸시 · 9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6 + #190 2.** 〔직전 #189〕 Green — 커밋 17(전부 `[skip ci]` · 9월 규칙) · 로컬 게이트 전부 그린(fmt/clippy 0 · solution lib 121 · auth 10 · authz_sweep 2 · crud 9 · master_batch 6 · tsc/eslint 0 · vitest 254 · e2e users 9 · organizations 5 · payloads 4 · master-layout/robots 14) · 미푸시 → 세션 끝 푸시 · CI 마지막 판정 = 33932430653 success(#186 ⑤) · 9/21 풀런 1회 예정(미검증 코드 커밋 = #187 4 + #188 1 + #189 6).** 〔직전 #188〕 Green — 디자인 2차 요청 A·B·C + ADR-064/065/066 + TASK-175 S0 · TASK-176 서버 계약.

### 마지막 갱신일 — #190 이하

〔직전〕 2026-09-06 (#190 마감 — design-context 정리 · 검수 10건 판정 · 결정 4 · TASK-176 로봇 슬라이스. 상세 = [세션로그 #190](../members/lim8603/workspace/session_logs/session_2026-09-06_002.md).) 〔직전〕 2026-09-06 (#189 마감 — 디자인 A·B·C + 후속 2판 반입 · ADR-067 · 역할 부여 규칙 · TASK-176 사용자/조직/운반물 화면 · TASK-177/178 신설. 상세 = [세션로그 #189](../members/lim8603/workspace/session_logs/session_2026-09-06_001.md).) 〔직전〕 2026-09-05 (#188 — 디자인 2차 요청 3분할 · ADR-064/065/066 · TASK-175 S0 + TASK-176 서버 계약 · A 회신 반입. 상세 = [세션로그 #188](../members/lim8603/workspace/session_logs/session_2026-09-05_003.md).)


## #194 마무리 하베스트 이관분 (2026-09-08, R1 — `project_state.md` 최근 3세션 = #194·#193·#192 유지)

### 활성 Task — #191 원문

**〔#191〕 ✅ 디자인 회신 반입(16파일 · 되물음 2 답 · 회신 대기 없음) · ✅ TASK-176 설비 슬라이스 Done(0051 · 포트 배열 · 제조사 필수 · 일괄 추가 + 시안 정합 동승) · ✅ TASK-176 배경 슬라이스 Done(0052 버전 설명 제거 + `restored_from` + 발행자 뷰 · 「+ 추가」 임포트 흡수 · 빈 배경 · 버전 표 발행자/출처/참조 · 되돌리기 확인만 · 참조 솔루션 핀 버전).** ▶ 다음 = TASK-176 작업지시서·작업양식 다이얼로그 → 안내 드로어 → 주문 프레임 → TASK-177 → TASK-178.

### 상태 셀 — #191 이하 원문

〔직전 #191〕 Green — #191(2026-09-06~07, 마감): 커밋 7(디자인 반입 1 · 설비 슬라이스 1 · 배경 슬라이스 1 · 문서 4) · 전부 `[skip ci]` · 마감 푸시 1회 · 로컬 게이트 전부 그린(fmt/clippy 0 · solution 전 스위트 `--no-fail-fast` 2회[sw_instances 옛 테스트 1 정정] · tsc/eslint 0 · vitest 259 · e2e equipments/robots/settings/payloads 7 · app-shell 8 · backgrounds 3 · master-layout/solutions 12 · 전체 82+ 통과 · sw-packages 2 = 로컬 전제 미충족[developer 계정 · 픽스처 OTA 키] 기존) · 9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6 + #190 2 + #191 2 = 15.**

### 마지막 갱신일 — #191 이하

〔직전〕 2026-09-07 (#191 마감 — 디자인 회신 16파일 반입 · TASK-176 설비 · 배경 슬라이스 Done(0051 · 0052) · 시안 정합 동승. 상세 = [세션로그 #191](../members/lim8603/workspace/session_logs/session_2026-09-06_003.md).)

### 한 줄 상태 — #191 원문

〔#191 한 줄 상태〕 **Build Phase — #191(2026-09-06~07): 디자인 회신 16파일 반입 + 되물음 2 답 + **TASK-176 설비 슬라이스 Done**(0051 · 포트 배열 · 제조사 필수 · 일괄 추가 + 시안 정합 동승) + **TASK-176 배경 슬라이스 Done**(0052 = 버전 설명 제거 · `restored_from` · `map_version_rows` 발행자 · 「+ 추가」 임포트 흡수 · 빈 배경 v1 · 버전 표 발행자/출처/참조 n · 되돌리기 확인만 · 참조 솔루션 핀 버전 ↑). 다음 = 작업지시서·작업양식 다이얼로그.**

### 현재 작업 스트림 — #191 원문

- **#191 (2026-09-06~07) — 디자인 회신 반입 + TASK-176 설비 슬라이스 + 배경 슬라이스.** 〔배경〕 「배경슬라이스 시작」→실사(`maps.description` 이미 있음 · 위저드 `description: null` 뿐)→**0052**(DROP `map_versions.description` · `restored_from` · `map_version_rows` 뷰 `created_by_name`) · 발행 3종/복원 본문에서 설명 삭제 · 복원 = 무본문 · `RETURNING id` → 뷰 재조회 · openapi/gen:api · 테스트 정정(`common::admin_username()` — 픽스처 admin 은 `t-map_versions-admin`)→클라 `BackgroundAddDialog`(원본 파일 | 빈 배경 · 배경 설명 · 크기 분석값 잠김 · 빈 v1 폴링) · 위저드 `initialStaged`(업로드 단계 생략) · `mapVersionJobs.ts`(폴링 공용 · `originOf`) · `BackgroundsView`(버전 표 · 되돌리기 확인만 · 참조 솔루션 핀 버전 ↑ · 「새 버전 발행」 · 월드팩 계보 제거 · 편집 = 명칭/배경 설명/조직) · `useMasterDetailSelection.select` · 로케일 3종 · e2e backgrounds 3 재작성 + master-layout→게이트(fmt[정정 1] · clippy 0 · map_versions 15 · 전 스위트 · tsc/eslint 0 · vitest 259 · e2e backgrounds 3 · master-layout/solutions 12 · 스크린샷 2). 〔설비〕 브리핑→Master 「디자인 회신부터 받자」→curl 16/16 → 블록 3 + 📥 3 · §📋 1·8·9 구현 몫 · 되물음 답(접두어 = 서버 전역 한 벌 · 브레드크럼 첫 칸 유지) · 커밋 d2fcbd87→「TASK-176 설비 슬라이스 이어가자」→실사(치수 컬럼 없음 · 전원/인터페이스는 원래 없음)→**0051** `equipment_types.{width,depth,height}_mm` + 뷰 · 검증 · openapi/gen:api→클라(`EquipmentsView` 제조사 필수 · 치수 3칸 · 포트 배열 · 상세 요약 + 격자 · `EquipmentInstancePanel` 일괄 추가 `noun=asset` + 포트 칩 · `equipmentPorts.ts`)→동승(`CellArrayField` 스테퍼 + 점선 · `BatchCreateDialog` `/settings` 링크 `Trans` · 운반물 패널 프리필 · `SettingsView` 정합 · `NAV_SECTIONS` 「시스템」 절 + SideNav 특수 행 제거 + 브레드크럼)→로케일 3종(앵커 삽입 · `json.dumps` 재직렬화는 무관 줄 churn 이라 되돌림)→게이트(fmt/clippy 0 · solution 전 스위트[sw_instances 「조직 필터」 테스트가 `filter[organization_id]` 아닌 bare 파라미터를 써 DB 행 20 넘자 드러남 → 정정] · tsc/eslint 0 · vitest 259 · e2e 7 + app-shell 8[「로봇」 링크 중복 · 5번째 절 반영 정정] · 스크린샷 실측 2). 마이그레이션 번호 = 배경 슬라이스 0051 → **0052** 로 문서 7곳 정정. 상세 = [세션로그 #191](../members/lim8603/workspace/session_logs/session_2026-09-06_003.md).

### 다음 시작점 — #191 마감 원문

〔#191 마감 원문〕 **▶ 다음 세션(#192) = TASK-176 작업지시서 · 작업양식 추가 다이얼로그** (시안 `WorkInstructionMasterDetail` · `JobTemplateMasterDetail` A 판 · B 판 버전 탭은 TASK-177) → 페이지 안내 드로어(공통 · `SettingsView` 「?」 포함) → 주문 프레임 · 사용자 잠긴 칩 「잠김」 글자 → TASK-177 → TASK-178. ✅ 설비 · 배경 슬라이스 Done(#191 · 0051 · 0052 · 디자인 회신 대기 없음). 〔배경 슬라이스 계획 원문 · #191 완료〕 배경 슬라이스(**0052** = `maps.description` + `map_versions.description` 제거 + `restored_from` · `required_description` 제거 · 발행/복원 본문 · 「+ 추가」 = 임포트 흡수 + 빈 배경 + 「배경 설명」) → 작업지시서 · 작업양식 추가 다이얼로그 → 페이지 안내 드로어 → 주문 프레임 · 사용자 잠긴 칩 「잠김」 글자(작음) → TASK-177 → TASK-178. ✅ **#191 디자인 회신 반입 완료**(16파일 · 월드팩 칸 · 셀/포트 enable · §🔄 넷 · 되물음 2 답 = 접두어 전역 한 벌 · 브레드크럼 첫 칸 유지) — **디자인 회신 대기 없음.** 설비 슬라이스에 시안 정합 동승(셀 배열 조각 점선 · 안내 문구 · 스테퍼 꼴 · 접두어 도움말 `/settings` 링크 · `SettingsView` 정합[내비 「시스템 / 설정」 절 · 범위 한 줄 · 미리보기 · 읽기 전용 배너]). 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6 + #190 2). 로컬 = docker `probe-postgres` up · `solution-serve-test` 종료(재기동 = `test-support,insecure-plaintext` 빌드 + env: `DATABASE_URL` · `JWT_SECRET` ≥32B · `OTA_PUBLIC_KEY` · `OTA_STORAGE_ROOT` · `MAP_STORAGE_ROOT`).**

### 다음 시작점 — #190 마감 원문

〔#190 마감 원문〕 ▶ #190 = ✅ ① `design/design-context.md` 정리 Done(Master 「1 정리부터」 · 3,814 → 980줄 · 닫힌 23절 원문 → `design-context-archive.md` 앵커 `arc-08`~`arc-30` · 본문 = §📋 열린 것(7) + 원문 7절 + §📦 닫힌 요약[요지 · 답 · 구현 자리 · 반입 커밋]) → ✅ ② Master 검수 10건 **판정 완료(#190 · 세션로그 #190 §2 원장)** — 승인 7(1·3·4·6·7·9는 견해 추가·10) · 정정 2(**5 배경 설명 = 배경 속성** · **9 셀/포트 enable = ADR-066 Amendment 1**) · 보완 1(8 배치 접두어 = 사용자 입력 + 전역 설정 기본값 → TASK-176 ⑨) · 이월 B57(로그인 서버 스로틀). ✅ 「**보관**」 확정(#190 · 로케일 ko/zh · e2e · 용어집 반영) · ✅ B57 승인 · 디자인 **동기화 요청**(§🔄 · 보관 어휘 · 접두어 프리필 · 전역 설정 페이지) 발신. ✅ **Master 결정 완료(#190)** = A 「버전 설명 제거」(ADR-064/065 Amendment 1 · 0050 = 배경 슬라이스 · TASK-175/177 반영) · B 재상정 6건 승인 — **검수 원장 잔여 0** → ✅ ③ TASK-176 **로봇 슬라이스 Done**(bc0ec4d5 · 0050 전역 설정 + `robot_instance_rows` · probe-world `Cell.enabled` · `CellArrayField` · `SettingsView` · e2e robots/settings + master 회귀 17) → **④ 설비(포트 배열 = 같은 셀 배열 조각 · 제조사 OrgCombo · 전원/인터페이스 제거 · 배치 다이얼로그 · 인스턴스 「포트」 요약) → 배경(0052 = `maps.description` + 버전 설명 제거 + `restored_from` · 「+ 추가」 임포트 흡수 · 빈 배경) → 작업지시서·작업양식 다이얼로그 → 안내 드로어 → 주문 프레임(작음)** → TASK-177 → TASK-178 → 설비 → 배경 → 다이얼로그 → 안내 드로어 → 주문 페이지 프레임(작은 후속) → TASK-177 → TASK-178. 디자인 다음 판 대기 = **월드팩 칸 제거(ADR-067) · 지운 포트 되살리기 한 줄 — 2건**(「사용자 잠긴 칩 「잠김」 글자」는 시안 수신 완료 · 구현 후속 = TASK-176 사용자, #190 정정). 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6).**

### my_state 다음 시작점 — #189 · #188 · #186 원문

〔이전〕 **#189 → 다음 = ① `design/design-context.md` 정리(Master #189 마감 제안 · 승인 대기): 닫힌 항목(✅ 시안 반영 + 📥 수신 + 구현 반영 완료)은 원문을 `design/design-context-archive.md` 로 이관하고 본문엔 항목당 요지 · 답 · 구현 자리 3줄 + 반입 커밋 해시만 남긴다(§📋 열린 것 · 새 요청은 그대로 · 문서 구조 변경이라 Master 「가자」 뒤 착수) ② TASK-176 로봇 슬라이스(셀 배열 컴포넌트 + 별칭 칸 · 종류 칩 · `reach_mm` · `BatchCreateDialog` 재사용) → 설비 → 배경 → 다이얼로그 → 안내 드로어 → 주문 페이지 프레임(작은 후속) ③ TASK-177 → ④ TASK-178. 디자인 다음 판 대기 = 월드팩 칸 제거(ADR-067) · 지운 포트 되살리기 한 줄 · 사용자 잠긴 칩 「잠김」 글자. 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6).**
〔이전〕 **#188 → 다음 = TASK-176 화면 구현 착수(A 회신 시안 · 서버 계약 Done · 순서 권고 = TASK-176 §디자인 A 회신: 로봇 → 설비 → 운반물(⑧ 서버 포함) → 사용자 → 배경 → 조직 → 작업지시서·작업양식 → 페이지 안내 드로어·참조 솔루션 표). B·C 회신 오면 반입(RBAC 표 되돌림 확인) → TASK-175 S1 · 버전 UX TASK · 편집기 배치 탭 TASK 신설. ⏰ 9/21 CI 풀런.**
〔이전〕 **#186 → 다음 = ① Master 가 편집기 오버레이 탭 시안을 직접 손본다(#179 특별세션 합류) → ② TASK-174 후속 6건(계약 3: `referenced_by{live,draft}` · `GET /protocols/{id}/pins` · `Port.comm_id` → 화면 3: 상세 카드 저작 · 점선 칩 · 오버라이드 축소) → ③ 검수 7건 → ⏰ 9/21 CI 풀런.** 상세 = project_state §다음 시작점.


## #195 마무리 하베스트 이관분 (2026-09-12, R1 — `project_state.md` 최근 3세션 = #195·#194·#193 유지)

### 활성 Task 완료 서사 — #192 원문

**〔#192〕 ✅ TASK-177 S0 서버 정합 Done**(0053 = 넷 한 버전 모델 · restore 3종 · 작업지시서 승인 철거 + 계열 이관 · 작업양식 스냅샷 · 핀 열 · 뷰 6 · tests/versions 3 · 클라 최소 정합) · **✅ TASK-176 Done(#187 신설 → #192 완주)** — 후속 둘(주문 프레임 `Frame` · 「잠김」 칩 + 사유 줄) + 솔루션 브레드크럼 한 칸(`nav.page`) · ✅ 페이지 안내 드로어 Done(`PageGuide` 「?」 + 우측 드로어 380 · 열한 페이지 · 로케일 절 · 소프트웨어 공지 3 + 못 본 공지 점 · 본문 캡션 9종 걷음 · e2e 3) · **✅ TASK-176 작업지시서 · 작업양식 추가 다이얼로그 Done**(원본 = 파일 임포트 \| 빈 것 · 임포트 = 서버가 주는 JSON 왕복[계약 0 · zip 팩 = `*`] · 이름/설명 프리필 · 규칙 위반은 파일 고를 때 · 공통 조각 `SourceChoice` · `FilePickField` 승격 + `BackgroundAddDialog` 이전 · 목록 해시 조각 제거 · 자리 칩 「오더가 채우는 자리 · 노드」 · vitest 6 · e2e 5 재작성). ▶ 다음 = TASK-177 S1 공통 조각(`VersionTab` · `EditToggleBar` · 상세 카드 탭 둘) → S2 넷 화면 → TASK-178.

### 상태 셀 — #192 원문

**Green — #192(2026-09-07, 마감): 커밋 10(코드 5 · 문서 5 · 전부 `[skip ci]`) · 마감 푸시 1회 · 로컬 게이트 그린(tsc/eslint 0 · vitest 265 · e2e 전체 스위트 89 + page-guide 3 · organizations 정정 뒤 통과 · sw-packages 2 = 로컬 전제 미충족 기존) · 스크린샷 실측 5 · 서버 변경 없음(Rust 게이트 해당 없음) · 9/21 풀런 전 미검증 코드 커밋 = 15 + #192 5 = 20 · **S0 는 서버(마이그레이션 0053 · Rust) 변경 — 크로스 OS 위험 없음(경로 · 개행 · 시간 · 프로세스 무관) · 로컬 = fmt/clippy 0 · solution 전 스위트 그린(governance 1 재작성)**.**

### 마지막 갱신일 — #192 원문

〔직전〕 2026-09-07 (#192 마감 — TASK-176 완주(다이얼로그 · 안내 드로어 · 주문 프레임 · 「잠김」 칩 · 브레드크럼) + TASK-177 S0 서버 정합(0053). 상세 = [세션로그 #192](../members/lim8603/workspace/session_logs/session_2026-09-07_001.md).)

### 한 줄 상태 — #192 원문

〔#192 한 줄 상태〕 **Build Phase — #192(2026-09-07): TASK-176 **작업지시서 · 작업양식 추가 다이얼로그 Done**(원본 = 파일 임포트 | 빈 것 · JSON 왕복 · 공통 조각 `SourceChoice` · `FilePickField`) + **페이지 안내 「?」 드로어 Done**(`PageGuide` 열한 페이지 · 캡션 걷음 · 공지 점) + 주문 프레임 · 「잠김」 칩 · 브레드크럼 한 칸 → **TASK-176 Done** + **TASK-177 S0 서버 정합 Done**(0053 · 넷 한 버전 모델 · 승인 철거). 다음 = TASK-177 S1.**

### 다음 시작점 — #192 마감 원문

〔#192 마감 원문〕 **▶ 다음 세션(#193) = TASK-177 S1 화면 공통 조각** — `VersionTab`(버전 · 발행 시각 · 발행자 · 출처[저장 / v{n} 에서 복원 / 임포트] · 참조 n · 「현재」 칩 · 되돌리기 확인만 = `BackgroundsView` 버전 표를 공통화) · `EditToggleBar`(읽기 → 「편집」 · 저장 막대 「핀한 솔루션 n → 저장하면 v{n+1}」 · 취소 / 저장) · 상세 카드 탭 둘(구성 · 버전) → S2 넷 화면(규약 · 작업지시서 · 작업양식 · 배경 정합 + e2e) → TASK-178. ✅ **TASK-177 S0 Done(#192 · 0053)** · ✅ **TASK-176 Done(#192)**. 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = 20 · #192 는 서버 0053 포함 — 풀런 때 `tests/versions` · crud · governance 가 3 OS 에서 처음 돈다). 로컬 = docker `probe-postgres` up · `solution-serve-test` 종료(재기동 = 스크래치 `start-server.sh` 꼴: `test-support,insecure-plaintext` 빌드 + env). ✅ **#192 페이지 안내 드로어 Done**(`PageGuide` · 열한 페이지 · 캡션 걷음 · 공지 점 · e2e 3) · ✅ **작업지시서 · 작업양식 추가 다이얼로그 Done**(커밋 2 · `[skip ci]` · 미푸시). 9/21 풀런 전 미검증 코드 커밋 = 17.

## #196 마무리 하베스트 이관분 (2026-09-12, R1 — `project_state.md` 최근 3세션 = #196·#195·#194 유지)

### 다음 시작점 — #193 이하 원문 (「〔#193 원문〕」 부터 이월 백로그 표 직전까지 · ⏰ 9/21 CI 트리거 줄은 본문 유지)

〔#193 원문〕 **▶ 다음 세션(#194) = TASK-178 솔루션 1페이지 + 레이아웃 편집기 개편** — S0 서버(연동 참조표 `GET /solutions/{id}/reference-sheet` · 배치 시 포트 자동 생성 + `cell.label` 복사) → S1 솔루션 1페이지(디자인 C) → S2 편집기(TASK-174 ⓕ · #179 이월 흡수). 상세 = [tasks/TASK-178.md](../04_implementation/tasks/TASK-178.md). ✅ **TASK-177 Done(#193)** — 넷 공통 버전 UX 완주 · 시안 괴리 5 = 일괄 시안 정리 회차(Master #193 「나중에 한번에」). 로컬 = docker `probe-postgres` up · `solution-serve-test` 종료(재기동 = 스크래치 `start-server.sh` 꼴). 푸시 완료(#193 마감 · 커밋 8 전부 `[skip ci]` · 9/21 풀런 전 미검증 코드 커밋 = 25).
〔#193 S1 마감 원문〕 **▶ 다음 = TASK-177 S2 넷 화면 정합** — 규약(이름 · 조직 · 매체 · 접점을 카드 안 인라인으로 · 지금은 목록 행 연필 다이얼로그) → 작업지시서(`MasterDetailShell` 로 이관 + 탭 둘 + 편집 토글 · 「편집」 다이얼로그 은퇴 · 승인 어휘 0) → 작업양식(카드 안 골격 편집 + 토글[저장마다 v{n+1} 안내] · 버전 탭 · `MissionSkeletonEditor` 다이얼로그 은퇴) → 배경(`BackgroundMapVersions` → `VersionTab` · 「편집기 열기」 · 참조 솔루션 표 넷 공통) → 안내 드로어 「아직 없는 것」 절 → 「편집과 버전」 · 「되돌리기」 · v1 꼬리말 · e2e 넷 → TASK-178. ✅ **TASK-177 S1 Done(#193)** — 공통 조각 + 규약 첫 소비자 실측(세션로그 #193). 인계 메모 = [tasks/TASK-177.md](../04_implementation/tasks/TASK-177.md) §S1 에서 S2 로 넘기는 것. 로컬 = docker `probe-postgres` up · `solution-serve-test` :8080 기동 중(스크래치 `start-server.sh`). 푸시는 세션 끝 1회 `[skip ci]`.
〔#189 마감 원문〕 ▶ 다음 세션(#190) = ① `design/design-context.md` 정리(Master #189 마감 제안 · 승인 대기): 닫힌 항목(✅ 시안 반영 + 📥 수신 + 구현 반영 완료)은 원문을 `design/design-context-archive.md` 로 이관하고 본문엔 항목당 요지 · 답 · 구현 자리 3줄 + 반입 커밋 해시만 남긴다(§📋 열린 것 · 새 요청은 그대로 · 문서 구조 변경이라 Master 「가자」 뒤 착수) ② TASK-176 로봇 슬라이스 → 설비 → 배경 → 다이얼로그 → 안내 드로어 → 주문 페이지 프레임(작은 후속) ③ TASK-177 → ④ TASK-178.
〔#189 중간〕 **▶ 다음(#189 후반 확정 · Master 「다음 순서 다시」) = ① TASK-176 남은 화면 — 조직(컬럼 rename) → 운반물(⑧ 서버 계약 포함) → 로봇(셀 배열 컴포넌트 + 별칭 칸 · 종류 칩 · 제안 입력 · 배치 다이얼로그) → 설비(포트 배열 · 배치) → 배경(추가 = 임포트 흡수 + 빈 배경) → 작업지시서·작업양식 다이얼로그 → 페이지 안내 드로어(공통) ② TASK-177 공통 버전 모델(S0 서버 정합 → S1 공통 조각[참조 솔루션 표 = 규약 규격] → S2 넷 화면) ③ TASK-178 솔루션 1페이지 + 편집기 개편(S0 서버 → S1 → S2). 디자인 A · B · C 세 판 전부 반입·커밋됨 — 디자인 회신 대기는 없다. 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런).**
**▶ 다음 세션(#189) = TASK-176 화면 구현 착수(A 회신 시안 기준 · 서버 계약 Done). 순서 권고 = 로봇(셀 배열 컴포넌트 `CellArrayField` · 종류 계열 칩 + 세부 · 제안+새 값 입력 · 배치 다이얼로그) → 설비(포트 배열 · 배치) → 운반물(⑧ 서버 `length/width/height_mm · handling · label_rule` + `/payloads/field-values` 포함) → 사용자(연락처 · 잠금 · 비밀번호 변경 · 이력 절) → 배경(추가 = 임포트 흡수 + 빈 배경 · 배경 설명) → 조직(컬럼 rename `contact→location` · `notes→description`) → 작업지시서·작업양식 추가 다이얼로그 → 페이지 안내 드로어 + 참조 솔루션 공통 표. 슬라이스마다 e2e · 푸시는 세션 끝 1회 `[skip ci]`. B·C 회신이 오면 반입(RBAC 표 되돌림 확인)하고 TASK-175 S1 · 버전 UX TASK · 편집기 배치 탭 TASK 신설.**
**〔#188〕 ✅ Master 2차 시안 개선 요청(11장) → 실사 → 3분할 요청 A(기준정보 정합) · B(공통 버전 모델 UX) · C(솔루션 1페이지 + 레이아웃 편집기 개편)을 `design-context.md` 에 씀 · ADR-065(한 버전 모델 · 작업지시서 승인 워크플로 폐지) · ADR-066(셀 배열 = 로봇 적재 자리 + 설비 타입 포트 배열) Accepted(Master 「이견없음」). ▶ 다음 = Master 가 디자인에 「동기화」 → 회신 A 반입 → TASK-176 화면(서버 계약 ②③⑥ + 셀 배열은 회신 전 착수 가능) · B 회신 뒤 버전 모델 TASK 신설 · C 회신 뒤 TASK-174 ⓕ + 편집기 배치 탭 TASK. ✅ ADR-064 Master 승인 → **TASK-175 S0 + TASK-176 서버 계약 Done(#188 후반, 커밋 1 · 0046·0047 · MIGRATION_COUNT 47 · 전 스위트 그린 · openapi/gen:api 재생성 · tsc/eslint/vitest 0 · `[skip ci]`)**. ▶ 다음 = 디자인 회신 A → TASK-176 화면(로봇 모델 폼 = 셀 배열 컴포넌트 · 배치 다이얼로그 3종 · 사용자 이력 절 · 배경 추가 = 임포트 흡수 + 빈 배경) · B → TASK-175 S1(편집기 화면) + 버전 UX TASK · C → 배치 탭(포트 자동 생성). **〔#188 말〕 ✅ 디자인 A 회신 반입**(시안 10 + icon-map §12 · 구현 답 6건 · 갈린 곳 = RBAC 표 되돌림 요청 · TASK-176 ⑧ 운반물 타입 계약 + `reach_mm` 신설). ▶ **다음 = TASK-176 화면 구현 착수**(순서 권고 = TASK-176 §디자인 A 회신). B · C 회신은 다음 판.**
**〔#187 후반-2〕 디자인 2차 회신 반입(배경 에디터 시안 `BackgroundEditor.dc.html` 도착 · design-protocol 재발급 수령) + 디자인 청함 3건 즉시 Done(로그인 감사 · 배정 인스턴스 서버 검증 · 머리 배경 핀 줄 제거). TASK-175 는 이제 시안이 있어 착수 가능(ADR-064 확인만 남음).**
**〔#187 후반〕 ▶ 다음 세션 = ① ADR-064(배경 에디터) Master 확인 → Accepted ② TASK-176 기준정보 보강 착수(시안 이미 있음: ② 로봇 모델 치수/적재 → ③ 배치 생성 → ⑥ 배경 버전 설명 → ⑤ 사용자 이력 엔드포인트(로그인 감사는 Done) → ④ 배정 피커(서버 검증 Done)) ③ TASK-175 배경 에디터는 시안 회신 뒤(S0 서버 계약은 시안 없이 가능) ④ 디자인에 청할 것 = `design-protocol.md` 재발급 · 2차 요청 대기. 검수 = #186 판단 7 + #187 판단 5 + 배경 핀 판단(월드팩 셀렉트 잔류 · 조직 필수는 화면만).**
**〔#187〕 ✅ 2 의 계약 3건(ⓐⓑⓒ) Done(c07d38bd) + 화면 정합 ⓓⓔ Done(8fbd04d7, Master 「ⓓⓔ 지금, ⓕ 대기」). ▶ 남은 것 = ⓕ 설비 카드 오버라이드 축소(1 의 Master 시안 손질본 반입 뒤) · 3(검수 7건 + #187 판단 5건) · 4(9/21 CI).**
**▶ 다음 세션 우선순위 (Master #186 마감 지시)**
1. **Master 가 시안을 직접 손본다** — "레이아웃 편집기 오버레이 탭이 너무 난잡하다, UI 라고 하기에도 뭣하다." 이번 회신 시안(설비 카드 「규약」 절 · 매체 전환)도 그 손질 대상. #179 이월 「레이아웃 편집기 개편 특별세션」과 합류. AI 는 Master 가 손본 시안을 **받는 쪽**(URL 반입 → 대조 → 구현 계획).
2. 그 뒤 **TASK-174 후속 6건**: 계약 3건은 시안과 무관하니 먼저 가능 — ⓐ `referenced_by{live, draft}`(저장 시 버전 안내) ⓑ `GET /protocols/{id}/pins`(「참조 솔루션」 표) ⓒ `Port.comm_id`(RF 통신 ID, probe-world `Port` + 포트 패널). 화면 정합 3건은 Master 시안 확정 뒤 — ⓓ 추가 다이얼로그에서 격자 걷고 **상세 카드 인라인 저작** ⓔ 초안 「규약 핀」 = 점선 칩 + 「예정」 ⓕ 오버라이드 = 걸린 것 + 설비 응답 단계 + 「＋ 단계 오버라이드」.
3. **Master 검수 — AI 판단 7건**(TASK-174 §① 「판단 3건」 + 세션로그 #186 §2 추가 4건) + 브라우저 확인(`/master/protocols` · 편집기 설비 카드 · 솔루션 상세 「규약 핀」 행). 1 과 병행 가능.
4. ⏰ **9/21 CI 풀런 1회**(위 트리거) — 그전 모든 푸시 `[skip ci]`.
5. 후보: TASK-060 관제 뷰 잔여(#176 Master 지시) · 도어·충전기 표준 현장 확정 · macOS 레그 절감(리셋 후 `.github/` 검증) · 표준 행 표 액션 숨김(공용 CrudTable).
〔#186 중간 원문〕 ▶ 다음 = Master 검수부터. TASK-174 ①~⑤ 가 #186 한 세션에 완주됐다(커밋 4 · CI 33931174095 success · ⑤ 33932430653 success). 검수 항목 = **AI 판단 7건**(TASK-174 §① 「판단 3건」 + 세션로그 §2 추가 4건) + 브라우저 확인(`/master/protocols` 표준 템플릿 6 · 격자 · 복제 / 편집기 설비 카드 「규약」 절 / 솔루션 상세 「규약 핀」 행). 이후 후보 = ① TASK-060 관제 뷰 잔여(#176 Master 지시) · ② Port 통신 ID(RF) — `Port.comm_id` 계약 신설 + 포트 패널 · ③ 도어·충전기 표준 현장 확정(시드 교체 마이그레이션) · ④ 표준 행 표 액션 숨김(공용 `CrudTable` 행별 게이트).
〔#186 ① 직후 원문〕 ▶ 다음 = TASK-174 슬라이스 ② 부터(① 은 #186 Done — 커밋 044c08ab · CI 33930228137 결론 확인 먼저). ② 통일 규격 목록 계약 실사(현행 `page`·`page_size`·`filter[name]`·`filter[manufacturer_id]` 가 이미 있는 목록이 다수 — 시안 어휘 `size`·`q` 로 바꿀지 vs 클라 어댑터로 흡수할지 결정) → ③ 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}`(probe-world 모양 · overlays 검증 존재+조직 일치 · GET 조인으로 규약 이름/단계 수/매체 표시) → ④ 승격 시 `protocol_pins` 채움(오버레이 참조 집합 × head version) + 게이트 compatibility 「규약 핀 전건 존재」 → ⑤ 화면(AppShell 「규약」 `FactCheckOutlined` · `ProtocolMasterDetail` · 편집기 설비 카드 「규약」 절 · 매니페스트 「규약 핀」 행 · 조직 참조 다이얼로그 `protocols`). 판단 3건 Master 확인 = TASK-174 §① 「판단 3건」.
〔#185 지정 원문 · ① 은 #186 완료〕 다음 세션(#186) = ADR-063 구현 서버부터. 순서 = ① `protocols` 테이블(조직 소유 `organization_id` · `version` · `is_system` · 방향 · 매체 · 단계 시퀀스 JSON) + 시드 6행(프로브 표준 이재 RF/IR · 적재 RF/IR · 도어 · 충전기 = `design_decisions_direct_comm_profile.md` §프로브 표준 표 · 도어/충전기는 초안) + CRUD(시스템 행 = 복제만·수정 삭제 409) + openapi 재생성(stdout 리다이렉트 [[openapi-bin-stdout-and-fleet-endpoint-add]]) → ② 통일 규격 목록 계약 = 기준정보 목록 전부 `page`·`size`·`total` + 이름 검색 `q` + 설비 타입 `manufacturer_id` 필터(있는 것 실사 먼저 — 일부는 이미 계약 있음) → ③ 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}` 검증(규약 존재·조직 일치) → ④ 매니페스트 `protocol_pins[{protocol_id, version}]` + 승격 게이트 → ⑤ 화면(AppShell 「규약」 메뉴 `FactCheckOutlined` · `ProtocolMasterDetail` 시안 · 기준정보 10장 통일 · 편집기 설비 카드 「규약」 절 · 매니페스트 「규약 핀」 행). Master 결정 반영 = 표준 템플릿 라벨 「이재」·「적재」(E84 없음). 시안 = `design/ProtocolMasterDetail.dc.html` 외 15파일(#185 수신, 최신). 작은 이월 = 범용 종류 확장(스토커·도크) · 도어/충전기 표준 현장 확정 · 로봇 seed_pose 전역 · sw_instances 테스트 조직 파라미터 · 매체→규약 소유 UI(디자인 다음 판). 〔✅ #185〕 디자인 17파일 반입 · 재요청 4건 해소 · CI dispatch 33889072513.
〔이전 첫 줄〕 ~~▶ 다음 세션 = ADR-060 Slice 2 포트 소유 착수~~ — #183 Done.
`Port.equip_id` 는 **같은 오버레이의 설비 배치 id**를 가리킨다(ADR-062 결정 3 · [design_decisions_port_ownership.md](../03_design_artifacts/design_decisions_port_ownership.md) D1 설비 한정·D2 선택+검증 규칙 승인 완료). 편집기 포트 패널의 「소유 설비」 드롭다운/맵 집기는 #179 시안(9/2 회신)에 있다. 그다음 ADR-061 통신(배치에 산다 · 통신 탭 시안 9/3 회신 수신 완료).
〔✅ S3 Done #182〕 0041 `placed` 필터 · 개체 표 「설치 위치」(솔루션·라이프사이클 / 「미배치」 칩) · 「전체|미배치」 · 편집 「타입 교체」(같은 종류 실제 모델). e2e 20.
〔✅ S2 Done #182〕 Fleet 은 파일 IR 만 읽어 **무변경 자동 성립**(조인 지점 없음) → 조인 자리 = **오버레이 GET(서버)**. probe-world
`equipment_id` · 검증(UUID·오버레이 내 유일·없으면 종류 필수) · PUT 존재 422 + 파생 키 벗김 · GET 조인 채움 · **0040** `placements`
뷰 컬럼(피커 3상태 = S3 설치 위치와 같은 데이터) + GIN · 놓인 개체 삭제 409 · 편집기 **개체 고르기 패널**(시안 §6·§7: 맵 클릭 =
위치 → 행 클릭 = 배치, 미배치/타 솔루션 배지/이 도면 비활성/기준정보 링크, 참조 카드 읽기 전용) · 시드 3개체 결속. 검증 = 서버
그린·clippy/fmt 0·tsc/eslint 0·vitest·**e2e 50**. S3 남은 것 = 클라 칼럼·필터·타입 교체(서버 `placements` 는 S2 에 이미 있음).
디자인 💬 확인 2건 종결(#183 Master): **SEMI E23 제외 확정** · 범용 종류 7 → 스토커·도크 추가는 **추후 논의**.
〔#183〕 **ADR-063 구현 후보** — 규약 기준정보(`protocols` 조직 소유·버전·`is_system` 시드 4) · 편집기 설비 카드 「규약」 절(`Equipment.direct_comm`) · 매니페스트 규약 핀 + 게이트 · Port 통신 ID(RF). 선행 = ADR-060 S2. 시안 회신 대기 = design-context §🎨 규약 기준정보 · §🎨 검수 3건(아이콘 2건 질문).
〔✅ S1 Done #182〕 0039 `equipment_types`(범용 시스템 시드 7·제조사 이동)·`equipments.type_id`·뷰 2 · `/equipment-kinds`(구 정적 목록)·
`/equipment-types` CRUD(시스템 행·사용 중 타입 409) · AppShell 설비 2단(타입 → 개체 패널) · 로케일 3종 · 테스트(서버 신규 3·e2e 재작성) ·
검증 = solution lib 113·통합 그린·clippy/fmt 0·tsc/eslint 0·vitest 245·**e2e 실 서버+브라우저 29**. 상세 = [TASK-173 §진행 기록](../04_implementation/tasks/TASK-173.md).
**S2 착수 실사 항목**: IR 조립 지점(오버레이 → `semantic.equipments`, Fleet 무변경 조인) · probe-world `Equipment.equipment_id` 이행기 모양 ·
편집기 개체 고르기 패널(시안 회신 전이면 최소 셀렉트로 tracer) · e2e 시드가 두 신원을 쓰는 자리(`seed.setup.ts` L166·L190).
결정([ADR-062](../03_design_artifacts/adrs/ADR-062_Equipment_Is_Type_Instance_Placement.md)): 설비 = **① 타입 → ② 개체 →
③ 배치. 원칙 = 기준정보(타입·개체)는 AppShell 만, 편집기는 배치만**(등록된 개체를 골라 놓는다 — Master 정련 "여러 조건
고민 말고 원칙으로"). 오버레이는 `equipment_id` 참조만 들고 이름·타입·속성은 읽어서 표시. 코드 상수 7종 → 시스템 범용
타입 시드(모르는 설비 = AppShell 에서 범용 아래 등록, 확정 = `type_id` 교체). 솔루션 설비 배정 단계 없음(배치=배정). **편집기는 개체 속성을 고치지 못한다**(형상관리 경계 = 오버레이+
월드팩, 개체는 로봇 인스턴스처럼 경계 밖). Fleet 계약 무변경(IR 조립 시 ②·① 조인 — 조인 지점 실사 = S2 착수 시). 로봇은
대상 아님. #146 "모델 층 없음" 은 트리거(같은 사양 반복) 발동으로 대체.
**계획 = [TASK-173](../04_implementation/tasks/TASK-173.md)**: S1 `equipment_types` 테이블·시드 7·`equipments.type_id`·
`manufacturer_id` 이동·`/equipment-types` DB CRUD·AppShell 2단 → S2 probe-world `equipment_id`·overlays 검증·편집기 개체
고르기 패널(신설 없음)·IR 조인·참조 보호·시드 정합 → S3 설치 위치·미배치. 각 슬라이스 완결 단위·실 스택 verify-by-running.
**시안 요청**(`design/design-context.md` §🎨 설비 세 층) 회신 대기 — S1 서버·S2 모델은 시안 없이 진행 가능, 화면(2단·
편집기 패널)은 회신 후. ADR-060 Slice 2 = 선행 해소(`Port.equip_id` = 배치 id, S2 뒤) → ADR-061.
〔이월〕 **레이아웃 편집기 개편 특별세션 (Master #179)** — 그 안에 통신 탭 재설계(ADR-061)도 포함(디자인 회신 대기). **→ #188 디자인 2차 요청 C 로 합류**(배치 탭 · 잠금 · 오버레이 축소 · 오버라이드 표 · 포트 아이콘) — C 회신 뒤 구현 TASK 신설. **→ #189 C 회신 반입 → TASK-178 S2 로 종결(이월 표에서 퇴장).**
Master: "내 마음에 들게 디자인부터 사용성까지 바꾸고 오겠다." 이 개편이 **ADR-060 의 S2~S4**(포트 소유·방향 저작 UX·오더 폼 피커) + **ADR-061 통신 탭**(단계-시퀀스 저작·매체·통신 ID)의 형태를 바꿀 수 있으므로, **개편 방향 확정 후 S2(포트 소유 = Equipment) 착수.** 통신 탭 재설계 요청은 `design/design-context.md` 에 올렸다(디자인 회신 대기).
시안 요청(포트 패널 방향·소유)은 `design/design-context.md` 에 있다(디자인이 로컬 직접 읽음 — 커밋·동기화 불필요, [[design-reads-local-no-commit-needed]]). 로컬 서버 재기동 절차 = [세션로그 #179](../members/lim8603/workspace/session_logs/session_2026-08-30_002.md) §6(solution-serve `--features insecure-plaintext` + env · vite · admin/admin). 편집 가능한 복사본 = `9d975de0…`(`Created`).
〔직전 착수점 원문〕 **▶ 다음 세션 = TASK-060 잔여 (관제 뷰 — Master #176 지시).**
〔✅ 완료 #177〕 ① **시안 폴더 분리**(커밋 `150e3c93`) — UI 시안 34 + support.js + 창구 3종을 저장소 루트 **`design/`** 로 이전,
레거시 브리프 11(`design_brief_*`)을 **`design_briefs_retired.md` 한 파일로 은퇴**(ADR-028/033/034·knowledge_base·코드 2곳을 `#brief-*` 앵커로
재지정), 캐노니컬·`design_decisions_*`·ADR 은 잔류. **디자인 재연결·동기화 확인 완료**(Master), design-context 옛 「캔버스 사본」 머리말 제거(`720be2a7`).
② **TASK-060 Q2 오더 다이얼로그 운반·이동 탭**(커밋 `0268eb49`) — 지점=라이브 솔루션 오버레이(존/설비 혼합 `종류 · ID 이름`·전용 지점 카탈로그
계약 미정이라 `* 계약 준비 중`) · 운반물=`/payloads` 실 API · 이동 지목 라디오(「지목 없음」 기본) · 출발=도착 인라인 가드 · `orderApi` 일반화. **작업(job) 탭은
연기** — 각 양식의 자리(binding 키) 조회 엔드포인트가 없다(Fleet `template.rs` write-only, Master #177). 검증 tsc/eslint 0·vitest **235**·build·**e2e 9/9**(실 Solution :8080 + 실 chromium).
1. **TASK-060 잔여 슬라이스 선택 (실사 후 Master).** 〔작업(job) 탭〕 자리 스키마 엔드포인트(Fleet `GET /job-templates/{id}/slots` 등) 선신설 시 시안대로 동적 자리 카드 ·
〔Q1 복수 라이브〕 소켓·live 단일·주소 계약(큼) · 〔Q3 실시간 KPI〕 시간축 지표=백엔드 집계 선행(중간) · 〔Q4 Rewind 잔여·Q5 맵 오버레이〕 작음.
〔#176 부수 성과〕 **디자인 소통 파이프라인 복구** — DesignSync 인증이 전 환경 미해결 버그(GitHub #75024)로 막혀, 파일/URL 방식으로 재편(`design-protocol.md`·CLAUDE.md 배선). 인바운드=디자인이 로컬 직접 읽기, 아웃바운드=디자인이 claudeusercontent.com URL 발급→`curl` 수신. 시안 34개 최신화 완료.

〔완료〕 **TASK-170 = Done (#176 ㉯ 이어받기 실증).** 재접속 시 idle 로 재announce 하던 최소 로봇을 **인플라이트 프론티어 재-발화**로
바꿔, Fleet 재시작 후 로봇이 `executing_task`+`executing_mission`+`completed_tasks` 를 재-발화하고 Fleet 이 **재배차 없이 이어받기**한다
(실 mTLS 3서버 verify-by-running · 30초 재배차 0). ADR-051 §D2 완전 실증.
**▶ 착수 = TASK-060 (관제 뷰 잔여 — Master #176 지시).** 오더/미션 다이얼로그 B11 · 복수 라이브 · 실시간 KPI · Live Rewind 잔여 등 중 슬라이스 선택 예정(실사 후).
**다른 후보** = ② **TASK-142** = vda5050 실어댑터(TASK-170 에서 분리된 후속 — 전송·인증·serve 배선, 미션 진행도는 프로토콜 불가라 바인딩 레벨) · ③ **B20 프론트 상시 알람 패널**(⚠ 시안 대기).
⚠ **TASK-169 운반물 보유 잠금 = Blocked(재논의 대기, Master #176)** — ADR-035 자체가 의심스러워 재검토가 선행. 별도 논의 세션 대기(착수 금지).
✅ **미푸시 누적 = 해소(#180)** — 리셋 확인 후 백로그 52커밋을 푸시하고 `ci.yml` 풀런으로 **#166~#179 크로스OS 그린**(run 33644856208). **미푸시 0.**

〔#171 착수점 = ✅ **리스크 청산 완료 — RSK-011 · RSK-014 둘 다 Closed (2026-08-23).**〕
**RSK-011** = 세 값을 `RuntimeHealthSnapshot` 한 벌로 묶어 `SharedHealth`(`ArcSwap`)가 통째 교체 — 혼합 관찰이
구조적으로 불가능해졌다(`core/probe-runtime/src/thread.rs` · `safety_thread.rs`). **RSK-014 ③** = `[workspace.lints.clippy]`
에 `unwrap_used`·`expect_used` **deny**, 테스트는 `clippy.toml` 로 제외 → **3/3 Closed**. 상세 =
[risk_register.md](../02_project_definition/risk_register.md) · [coding_convention §C.5b](../04_implementation/coding_convention.md).

〔직전 #170 착수점 = ✅ **TASK-172 완주**〕 S3 프루닝 정착(실 벽시계·유휴 안전) + S4a 보존 백엔드(fleet
소유·영속·런타임 실효 `GET/PUT /config/retention`) + S4b 보존 설정 UI(되감기 바 톱니 → 다이얼로그).
⚠ 후속(선택) = S2b 교차 run 벽시계 정밀도. 상세 =
[TASK-172](../04_implementation/tasks/TASK-172.md) · [ADR-056](../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md).

**▶ #169 착수점 = ✅ 타임라인 축 기동 Done (`ab8ee57`) — 후속 = TASK-172(위).**
접속 시 fleet 실 녹화 이벤트로 `state.fleet.timeline` 시드 완료 — `timelineSeeded` 리듀서(dedup·내림차순·cap·무배지)
+ FleetView 시드 훅(`live&&simTimeMs≠null` 1회 `fetchRewindWindow(atMs=now, span=max_span)`, 503 스킵). 심각/경고/정보
카운트·재생바 마커가 접속 전 알람도 반영. **합성 금지·실 데이터 그대로.** 검증 vitest 223·fleet-monitor e2e 21/21(신규
시드 e2e)·실 스택 브라우저(verify-by-running). 상세 = [세션로그 #169](../members/lim8603/workspace/session_logs/session_2026-08-23_003.md).
**남은 논의(Master 별도 세션):** 운영현황 목록 무한 누적 방지 — 보존 정책·**초기화 시점**(백필 창 길이와 한 축).
원칙 = 모니터링은 진짜 타임라인 축·실 데이터 그대로(가공 금지, 메모리 monitoring-timeline-axis-raw-data).
#168에서 fleet 누적 카운터가 이 원칙 위반(숫자≠목록)→revert(`e4db881`). 재생바 마커는 REWIND_DIR 켜면
실 데이터로 정상(설정 누락, 코드 아님 — #168 실측 17마커).

**#168 = B20 프론트 완료(알람 탭 「활성」 필터) · 실사 결함 4건 · 실 브라우저 e2e 20/20.** 다음 후보 = Master 지시 대기.
#167 B20 백엔드(ADR-054) 위에 프론트를 세웠다. 디자인이 별도 카드를 그렸으나 **Master 결정으로 알람 탭
필터**(활성·심각·경고·정보)로 갔다 — 「활성」이 상시 활성 집합을 든다. 캔버스 회신(2차 push) 완료. 검증
tsc/eslint 0·vitest 219·실 브라우저 e2e 20/20(Solution :8080 실기동+목킹 WS). ⚠ **실 활성 알람 데이터
구동(conduit_alarms tracer / 실 3서버 스택)은 TASK-067 게이트** — e2e 는 목킹 WS 로 관통. 상세 = 세션로그 #168.
다음 후보: **로봇 fault 축 후속**(로스터 등급 tint 를 원한다면 별도 판단)·**TASK-169 운반물 보유 잠금**·
**TASK-067 실 3서버 스택**(활성 알람 실데이터 포함)·**TASK-160 나머지**.

〔직전 #163〕 **B2 5슬라이스 관통(Phase 2 코어 닫힘), 남은 건 실기동 TASK-067**

#163 이 **B2 = conduit MQTT+protobuf 전송 실배선**(TASK-171 Phase 2(5)~(9))을 5슬라이스로 관통했다 — 워크스페이스 최초 실 MQTT(rumqttc/rumqttd),
`MqttConduitAdapter`+`MqttConduitRobot`, 연결 방향 역전(robot→broker), **앱-레벨 ack**(gRPC 동등 accept/reject), **mTLS**(probe-tls 재사용·무인증서 거부 실증),
**오더 래퍼 전선**(external_id → §D2 ✗ 전량 커버), **adapter I/O 전용 스레드**(프로덕션화·런타임 소유 제거), tracer 7. conduit 7·fleet lib 190·serve 233·workspace green.
**→ Phase 2 코어(§D2 충실도 + I/O 스레드) 닫힘.** 다음 후보: **실3프로세스 TASK-067**(전체 시스템 오케스트레이션·certs·config·MQTT 브로커 배치 내장 vs 별도 결정 · 도커 가능) ·
**TASK-170 잔여**(S3 미션 재구성 · S3b durable · S5) · 후보 C(로봇 fault 축 B20) · D(TASK-169 운반물 보유 잠금) 중 Master 지시.
(#162 = Phase 0 심 + Phase 1 gRPC tracer + Phase 2 매처 게이트·dispatch 완전충실도 · 전송 B 확정 · pre-existing red 3건 해소 · 실 DB 검증.)

✅ **pre-existing red 3건 잡음 (#162, 진단 정정)**: `cargo test --workspace` red 의 실제 원인은 **#159 가 마이그 0037 을 추가하며 가드를 안 올린 것**(파일 0037 은
정상 존재 — 최초 「파일 부재」 진단은 오독이었다): ① `MIGRATION_COUNT` 36→**37** · ② solution `openapi.json` 재생성(payloads `max_exposure_secs` 2곳) +
client `generated.ts` 재생성(tsc -b green). ③ **plugin 인벤토리 tripwire** = 내 conduit 크레이트(Phase 1) 미등록 — `EXPECTED` 에 추가(Phase 1 이 `--no-run` 만
돌려 못 잡았던 것). **workspace 전건 green(0 fail).**

✅ **Master 이월 (#160) — VDA5050 논의 종결 (#168, Master 지시).** 표현력 비대칭(ADR-051 §D2 —
(미션+태스크)⊃VDA5050 · 매퍼 task-per-order 손실)은 conduit 네이티브 프로토콜 설계(#161~163, 삼각모순
해소 · gRPC L0 형제 어댑터 · 충실도=Capability)로 흡수됨. 별도 안건 없음.

| | 무엇 | 준비 상태 |
|---|---|---|
| ~~**A**~~ | ~~**order-sim 대조 뷰** — `deadline_exceeded`·`orphaned` 반영~~ | ✅ **Done (#160)** — 상설 칸+조건부 줄+`inFlight` 버그수정 · tsc/vitest 214/eslint/build 그린 · ⚠ E2E 실측만 TASK-067 게이트 |
| ~~**B**~~ | **TASK-170** — Fleet 재시작 복구 | ✅ **S0~S5 Done · ADR-051 Accepted (#165)** — S3b durable(SQLite+WAL) + S3 미션 재구성(명시 진행도·fan-in·conduit 실 gRPC 왕복) + **S5 실 프로세스 재시작이 인플라이트 오더 12건 복구**("restored 12 orders, 12 missions"). 잔여(선택) = 전 mTLS+도커 3서버 드릴 실행·live 이어받기 루프 |
| **C** | **로봇 fault 축 B20** — `AlarmGrade`/`SafetyZone` 계약 모양 + `AlarmManager`+상시 활성 알람 패널 | ⚠ 모양 결정 필요(§8③) · ③-b 오더 알람이 그 위에 얹힌다 |
| **D** | **TASK-169 운반물 보유 잠금** | 설계 ADR-035. 판정·게이트·푸는 자리 함께 |

⚠ **TASK-066 ③·④ DB 왕복 + 실 3프로세스 InitFleet 전달 미실시**(도커 미기동) → **TASK-067** 게이트.
백엔드 기계는 단위 223/58 그린으로 관통 검증됨(도커 뜨면 AI 가 직접 DB 왕복 실행 가능).

**⚠ TASK-064 실 3서버 다중프로세스 실기동 미실시** — *"주문 하나로 로봇이 나갔다 실제로 돌아온다"* 는
Fleet+Solution+로봇 호스트 agent 3프로세스 왕복 + 인증서(실 mTLS)가 필요하다(④-c 신호·설치·loopback + ④-d 콘솔
제출까지 전 구간 실증). **관통 판정은 그때.** ④-d 는 실 브라우저 E2E(Fleet WS·`/orders`·releases mock)로 다이얼로그
구동까지 봤고, DB 게이트는 도커로 열린다(#156 실증). 〔후속〕 **per-robot 거부 상세**(서버가 단일 사유만 줌) ·
나머지 3탭(운반·이동·작업양식) 주문 폼(같은 `process_order` 로 계약만 서 있다) · `muster_point`.

**시작 전에 알아 둘 것**

- ⚠ **검증은 두 줄이다** — `cargo test --workspace` 는 `serve` 피처를 안 본다.
  ```
  cargo test --workspace
  cargo test -p probe-fleet-server --features serve      # + order-sim · agent
  ```
- ⚠ **통합 테스트는 DB 를 붙여야 실제로 돈다** — 안 붙이면 **0.00초에 통과**로 스킵된다.
  `TEST_DATABASE_URL=postgres://probe:probe@localhost:5432/probe_solution_test PROBE_REQUIRE_DB=1`
- ⚠ **총계를 보고하기 전에 파일별로 쪼갠다** (#151 교훈) — 「146곳」이 order-sim 자기
  타입이었고, 그 숫자가 Master 판단을 흔들었다.
- ⚠ **`[skip ci]` 는 모든 푸시에** (9/1 리셋 전).
- **시안 열린 항목 0건** — 다음에 새로 물을 것이 생기면 `design-context.md` §📋 에 올린다.

⚠ **9/1 CI 리셋 후 최우선 6건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031~0034 를 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres + `PROBE_REQUIRE_DB=1`) ·
`security.yml` 에 `paths-ignore`(#139) · **`serve` 피처 3종**.
---

**#151 우선 행동 원문 (완료)**

**#151 우선 행동 = Master 지시 대기 — 후보 셋 (TASK-166 은 닫혔다)**

TASK-166 이 ①~④ 전부 Done 이므로 **TASK-064 ④ 의 선행이 완전히 풀렸다.**

| | 무엇 | 준비 상태 |
|---|---|---|
| **A** | **TASK-064 ④ 오더 축 결선** — agent 의 마지막 슬라이스 | ✅ **선행 해소.** ①②③ 는 #142~#144 에 Done. 바로 착수 가능 |
| **B** | **TASK-169 운반물 보유 잠금** (#150 신설 · B26 승격) | 설계는 **ADR-035 에 이미 있다**(Accepted). ⚠ 판정·게이트·**푸는 자리**를 함께 해야 성립 — 판정기만 만들면 로봇이 영구히 잠긴다 |
| **C** | **TASK-168 로봇 층 축 분리** | `probe-robot::RobotInternalState` 가 같은 8값 혼합을 그대로 든다. Fleet 축과 폭발 반경이 다르다 |

**열려 있는 작은 것 2건**

- 💬 **디자인 질의 1건** — 로스터를 **모드 우선으로 정렬**할지(지금 ID 순). 회신처는
  `design-context.md` §🎨. 표식이 서로를 안 덮으므로 급하지 않다.
- **헬스 프레임 정적 셋 정리** — Master #144 ④ 의 나머지 절반(`host_info_revision` 한 칸).
  TASK-167 잔여.

**시작 전에 알아 둘 것**

- ⚠ **검증은 두 줄이다.** `cargo test --workspace` 는 **`serve` 피처를 안 본다** —
  fleet·order-sim·agent 세 서버의 gRPC·WS 표면이 그 숫자 밖이다. #148 이 그래서 2주 만에
  깨진 채로 지나갔다(KB #50):
  ```
  cargo test --workspace
  cargo test -p probe-fleet-server --features serve      # + order-sim · agent
  cargo clippy -p probe-fleet-server --features serve --all-targets -- -D warnings
  ```
- ⚠ **관제 화면을 띄우려면 라이브 솔루션이 있어야 한다** — 없으면 WS 가 안 붙고
  「끊김 · 수신된 로봇이 없습니다」가 뜬다(의도된 게이트, `FleetView`). E2E `--project=seed` 가
  한 번에 세우고, 그때 solution 은 **`solution-serve-test`** 여야 한다(auth setup 이 강제 삭제
  경로를 확인한다). 기동 4줄:
  ```
  docker compose -f deploy/docker-compose.yml up -d
  DATABASE_URL=postgres://probe:probe@localhost:5432/probe_solution JWT_SECRET=<32자+>     OTA_PUBLIC_KEY=<64hex> ./target/debug/solution-serve-test.exe
  JWT_SECRET=<같은 값> WORLD_IR_PATH=deploy/examples/demo-world.ir.json     DEMO_PATROL="N-C3,N-WH-N,N-SHIP,N-WH-S" REDIS_URL=redis://localhost:6379 ./target/debug/fleet-serve.exe
  cd client && npm run dev     # 그리고 npx playwright test --project=seed
  ```
- ⚠ **모드 태그는 지금 도는 시스템에서 뜰 수 없다** — vda5050 어댑터를 **어느 서버도 안 문다**
  (`core/probe-tests` 만 쓴다). 실효 도래 = **첫 실어댑터(이월 B2)**.
- **색 규범은 `docs/hmi/indicator_colour_requirements.md`** 가 든다. 새 축에 색을 고를 때
  그 색이 이미 다른 축에서 무엇을 뜻하는지 먼저 센다(KB #57).
- ⚠ **`[skip ci]` 는 모든 푸시에 붙인다.** 9/1 리셋 전까지 판단할 것이 없다.
- **개발 DB 에 E2E 고정 시드가 들어가 있다**(`demo-` 접두사, 멱등) · 도커 컨테이너는 띄워 둔 채다.

⚠ **9/1 CI 리셋 후 최우선 6건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031~0034 를 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres + `PROBE_REQUIRE_DB=1`) ·
`security.yml` 에 `paths-ignore`(#139) · **`serve` 피처 3종**(#150 에서 2주 파손이 드러났다).
---

**#150 우선 행동 원문 (완료)**

**#150 우선 행동 = TASK-166 슬라이스 ③ (표면) — 원복귀**

> #149 는 표현 정리 세션이라 TASK 를 진행하지 않았다. 이 블록은 #149 용으로 세워졌고 **그대로 유효하다.**

①② 는 #148 에 Done 이다(2222 그린 · 커밋 5건). ③ 이 **네 가지를 한 자리에서** 한다:

| | 무엇 | 왜 여기서 |
|---|---|---|
| **ⓐ** | ⚠ **`safetyState` 수용** — `activeEmergencyStop`(MANUAL/REMOTE/NONE) → `RobotFaultState::EmergencyStop` | **결함이다.** 지금 실AGV 비상정지가 원장에 도달 못 한다(그 값은 시뮬 경로만 만든다). 규격이 **해제 주체까지** 주므로(현장 해제 vs 원격) 화면이 *"무엇을 눌러야 하나"* 를 가를 재료도 공짜로 온다. ⚠ **`fieldViolation` 은 이상이 아니다** — 사람이 앞에 있어 선 것이니 받되 판정에 쓰지 않는다 |
| **ⓑ** | 로스터 서열 재정의 — **모드 최상위**(통신없음 > 모드 > 이상 > 실행) | Master D2 |
| **ⓒ** | `RobotLive` 에 실행 상태·보류·이상 칸 추가(`serde(default)`) + openapi 재생성 | **되감기 옛 세그먼트 호환이 이 슬라이스의 제약**이다 |
| **ⓓ** | `HealthGrade` 은퇴 여부 판단 | 이제 파생값이고(`Critical`⟺fault) **연결 축이 얹혀 있다**. 서열을 다시 쓸 때 같이 보는 것이 싸다 |

**그 다음** — **④ 화면**(모드 색 규칙 · 로케일 3개국어 · CSV) ⚠ **시안 회신 대기**
(`design-context.md` §🎨 로 질의 완료) → **TASK-064 ④ 오더 축**(이 Task 가 그 선행이었다).

**함께 열려 있는 것**

- **TASK-168 신설** — 로봇 층(`probe-robot::RobotInternalState`)이 **같은 8값 혼합**을 그대로
  들고, `can_transition_to(ManualControl)` 이 **false 를 낼 수 있다**(사람이 돌린 열쇠를 SW 가
  거부할 수 있다는 뜻이라 틀렸다) · `can_dispatch()` 가 **두 번째 판정자**다. Fleet 축과 폭발
  반경이 달라 별도 Task.
- **헬스 프레임 정적 셋 정리** — Master #144 ④ 의 나머지 절반(`host_info_revision` 한 칸).
  TASK-167 잔여이고 ③ 과 독립이다.
- 상태 모델 대조의 **남은 결정거리 3건** =
  [design_decisions_robot_state_axes.md](../03_design_artifacts/design_decisions_robot_state_axes.md) §5
  (③ `HealthGrade` 은퇴 · ④ 예약 축은 B28 과 함께 · ⑤ 이상 상세는 알람 축 B20).

**시작 전에 알아 둘 것**

- **개발 DB 에 데모 데이터가 있다** — 조직 `A공장`, 계열 `probe-agent`·`fleet-control`,
  설치본 4행(`FACTORY-SRV-01` ·  `LOST-SRV-09` · `FP-HOST-01`). 화면 작업에 그대로 쓰면 된다.
- **리눅스 agent 컨테이너가 있다** — `docker build -f deploy/Dockerfile.agent -t probe-agent:dev .`
  후 `-p 127.0.0.N:47411:47411/udp` 로 여러 대를 만들 수 있다. **복제 검증은 `/data` 를 공유**,
  **물리 기계 재현은 `--mac-address` 고정**(도커는 재시작마다 MAC 을 새로 뽑는다).
- **로컬 기동 3줄** — `docker compose -f deploy/docker-compose.yml up -d` ·
  `cargo build -p probe-solution-server --features insecure-plaintext --bin solution-serve` ·
  `DATABASE_URL=… JWT_SECRET=…(32자+) OTA_PUBLIC_KEY=…(64hex) ./target/debug/solution-serve.exe`.
  ⚠ **`cargo test` 가 이 바이너리를 feature 없이 다시 짓는다** — 테스트 후에는 다시 빌드해야 뜬다.
- ⚠ **`[skip ci]` 는 모든 푸시에 붙인다.** 9/1 리셋 전까지 판단할 것이 없다 — #147 에서
  한 번 빠뜨려 red run 2건이 원장에 쌓였다.

⚠ **9/1 CI 리셋 후 최우선 5건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031~0034 를 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres + `PROBE_REQUIRE_DB=1`) ·
`security.yml` 에 `paths-ignore`(#139).
---

**#141 우선 행동 원문** → [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.

### 한 줄 상태 — #193 원문

〔#193 한 줄 상태〕 **Build Phase — #193(2026-09-07~08): **TASK-177 Done** — S1 공통 조각(`VersionTab` · `EditToggleBar` · `ReferenceTable` · `versionRows` · 훅 둘 · 셸 슬롯 5) + S2 넷 화면 정합(규약 인라인 속성 · 작업지시서 셸 이관 · 작업양식 카드 편집 + 다이얼로그 은퇴 · 배경 이관 + 「편집기 열기」 잠김 · 안내 드로어 · v1 꼬리말) · e2e 21 + 전체 스위트. 다음 = TASK-178.**

### 현재 작업 스트림 — #193 · #192 원문

- **#193 (2026-09-07~08) — TASK-177 S1 화면 공통 조각 + 규약 첫 소비자 → Master 「제안대로 · S2 계속」 → S2 넷 화면 정합 → TASK-177 Done.** 〔S2〕 셸에 `headerEditor` · 속성 `editor` 슬롯 · `ReferenceTable` · `useReferenceList` 추가 → 규약(인라인 속성 · 행 연필 제거) → 작업지시서(패널이 셸을 세움 · 핀 안내 · restore · 삭제 카드) → 작업양식(카드 골격 편집 · 다이얼로그 은퇴 · 늘 v{n+1} · restore e2e v1→v3) → 배경(공통 조각 이관 · 「편집기 열기」 잠김) → 안내 드로어 4페이지 · v1 꼬리말 → e2e 넷 재작성 + 전체 스위트 → 커밋 4. 시안 괴리 5 건 = 일괄 시안 정리 회차(TASK-177.md §남은 것). 〔S1〕 브리핑(git 클린 · 미푸시 0)→Master 「S1 화면 공통 조각부터」→실사(넷 버전 행 = 같은 다섯 칸 · `/versions` 배열 응답 · 시안 넷 = 탭 둘 · 「편집 중」 칩 · 저장 막대 · 되돌리기 확인만)→**공통 조각**(`versionRows.ts` 정규화 + vitest 5 · `VersionTab` · `EditToggleBar` · `useVersionList` · `MasterDetailShell` `tabs`/`editing`/`footer` · common 로케일 3종)→**규약 배선**(카드 읽기 · 헤더 「편집」 = 격자 해제 · 저장 막대 = 핀 안내 · 「버전」 탭 · 되돌리기 → `POST …/restore` · 인라인 Alert 은퇴 · 이름/조직은 아직 행 연필 다이얼로그 = S2)→e2e protocols 재작성→**브라우저 실측**(임시 스펙 + SQL 로 라이브 솔루션이 v1 핀 → 「핀한 솔루션 1곳 → 저장하면 v2」 → v2 → 되돌리기 「v2 제자리 · 출처 v1 에서 복원」 · 스크린샷 5)→표 폭 정정(칸 줄바꿈 금지 · 짧은 일시 · 행 버튼 「되돌리기」)→게이트(tsc/eslint 0 · vitest 270 · e2e protocols 5 · 전체 스위트)→기록. 상세 = [세션로그 #193](../members/lim8603/workspace/session_logs/session_2026-09-07_002.md).
- **#192 (2026-09-07) — TASK-176 완주(작업지시서 · 작업양식 다이얼로그 → 페이지 안내 드로어 → 주문 프레임 · 「잠김」 칩 · 브레드크럼) + TASK-177 S0 서버 정합(0053) + 시안 동기화 의견.** 브리핑→「TASK-176 계속」→실사(서버에 팩 파일 계약 없음)→**추가 다이얼로그 둘 = JSON 왕복 임포트 | 빈 것**(공통 조각 `SourceChoice` · `FilePickField` 승격 · `BackgroundAddDialog` 이전 · 해시 조각 제거 · 자리 칩 「노드」 · vitest 6 · e2e 5)→Master 「시안 동기화 언제까지」→**의견 = 손에 있는 판이 마지막 전면 동기화 · TASK-178 뒤 코드 = SSOT · 디자인은 3조건(새 화면 형태 · 마스터 요청 · 전역 변경)**→**페이지 안내 「?」 드로어**(`PageGuide` 열한 페이지 · `CrudTable.titleAdornment` · 캡션 10곳 걷음 · 소프트웨어 공지 3 + 못 본 점 localStorage · 함정 3 = 로케일 배열 TS2589 · 토스트 z-index · 앱 바 스페이서 · organizations 스펙 #191 뒤처짐 정정)→**주문 프레임**(`Frame` · 로딩/빈 상태도 안) · **「잠김」 칩**(role=radio · 점선 · 사유 줄) · **브레드크럼 `nav.page`**(솔루션 한 칸)→**TASK-176 Done**→「계속」→**TASK-177 S0**: 0053(protocol_versions 발행자/출처 · `work_instruction_versions` 계열 이관 + 승인 DROP · `job_template_versions` 백필 · 핀 열 2 · 뷰 6) · restore 3종 · `/versions` · `/pins` · 작업양식 PUT 항상 +1(⑧) · 핀 기록자 `*` · tests/versions 3 · crud/governance 재작성 · 클라 최소 정합(v{n} · 승인 UI 철거 · 로케일 · 드로어 「버전」 절) · 함정(실행 중 exe 위 빌드 · grep 이 cargo 오류 가림 · 픽스처 스탬프 미러)→마감. 커밋 10 전부 `[skip ci]` · 푸시 1회. 상세 = [세션로그 #192](../members/lim8603/workspace/session_logs/session_2026-09-07_001.md).

### 활성 Task 완료 행 — 원문 (TASK-176 · 177 · 174 · 172 · 067 · 159)

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-176** | **기준정보 보강 (디자인 1차 수정 ②③④⑤⑥ + ⑧⑨)** | Forge + Lux | **Done (#192)** | 2026-09-07 (#192) | **화면 = 사용자 · 조직 · 운반물 (#189) · 로봇 (#190) · 설비 · 배경 (#191) · 작업지시서 · 작업양식 다이얼로그 (#192) Done · ⑨ 전역 설정 Done (#190) + `SettingsView` 시안 정합 (#191)** — 다이얼로그 = 원본(파일 임포트 \| 빈 것) · 임포트 = 서버 JSON 왕복(계약 0 · zip 팩 `*`) · 공통 조각 `SourceChoice` · `FilePickField`. **안내 드로어 · 주문 프레임 · 「잠김」 칩 · 브레드크럼 Done (#192) → TASK 완주. 인계 = TASK-177(버전 탭 · 참조 솔루션 표 · 드로어 「아직 없는 것」 절) · TASK-178(배치 시 포트 자동 생성).** 〔#191 원문〕 배경 = 0052(버전 설명 제거 · `restored_from` · 발행자 뷰) · 「+ 추가」 = 파일 | 빈 배경(임포트 흡수 · 배경 설명 · 크기 분석값 잠김) · 버전 표 발행자/출처/참조 n · 되돌리기 확인만 · 참조 솔루션 핀 버전 ↑ · 「새 버전 발행」. 다음 = 작업지시서·작업양식 추가 다이얼로그 → 안내 드로어 → 주문 프레임. 〔설비 · 배경 계획 원문〕 배경(0052 = `maps.description` + 버전 설명 제거 + `restored_from` · 「+ 추가」 임포트 흡수 · 빈 배경) → 작업지시서·작업양식 다이얼로그 → 안내 드로어 → 주문 프레임(작음). 상세 = [tasks/TASK-176.md](../04_implementation/tasks/TASK-176.md) |
| **TASK-177** | **공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)** | Forge + Lux | **Done (#193)** | 2026-09-08 (#193) | **S2 넷 화면 정합 Done (#193) → TASK 완주** — 규약 인라인 속성(`headerEditor` · 속성 `editor`) · 작업지시서 셸 이관 · 작업양식 카드 편집(다이얼로그 은퇴 · 늘 v{n+1}) · 배경 공통 조각 이관 + 「편집기 열기」 잠김(TASK-175) · `ReferenceTable` · `useReferenceList` · 안내 드로어 4페이지 · v1 꼬리말 · e2e 21. 인계 = 시안 괴리 5(일괄 정리 회차) · 배경 편집 다이얼로그 잔존 · 핀 기록자 `*`(오더 축). 〔S1 #193〕 `VersionTab`(표 + 되돌리기 확인 · 결과 = 핀/제자리) · `EditToggleBar`(취소 · 저장 · 핀 안내 3형) · `versionRows`(`toVersionRow` · `sortNewestFirst` · `pinNoteFor`) · `useVersionList` · `MasterDetailShell` `tabs`/`editing`/`footer` · common 로케일 · **규약 = 첫 소비자**(카드 읽기 → 「편집」 → 저장 막대 → 버전 탭 → 되돌리기 실측 · e2e 5). 판단 3 = 행 버튼 「되돌리기」(폭) · 핀 없을 때도 제자리 안내 · 되돌리기 결과 = 서버 규칙. **다음 = S2 넷 화면**(규약 인라인 속성 · 작업지시서 셸 이관 + 토글 · 작업양식 카드 편집 + 다이얼로그 은퇴 · 배경 `VersionTab` 이관 + 「편집기 열기」 · 안내 드로어 절 · v1 꼬리말 · e2e). 〔#192〕 **S0 서버 정합 Done** — 0053(스냅샷 3표 · 핀 열 2 · 뷰 6 · 계열 이관 · 승인 DROP) · restore 3종 · `/versions` · `/pins` · tests/versions 3 · 클라 최소 정합(`v{n}` · 승인 UI 철거). 핀 기록자 `*`(오더 축). 상세 = [tasks/TASK-177.md](../04_implementation/tasks/TASK-177.md) |
| **TASK-174** | **규약(직접 통신 프로파일) 기준정보 구현 (ADR-063)** | Forge + Lux | **Done (#186) — ①~⑤ 완주** | 2026-09-05 (#186) | ✅ **①~⑤ 전부 (#186).** ③ = probe-world `Equipment.direct_comm{protocol_id, timeout_overrides}` + 오버레이 검증(존재·**표준 ∨ 솔루션 조직**·인덱스<단계 수) + GET 조인(`protocol_name/medium/version/stage_count/is_system`) + 0043 참조 카운트(핀 ∪ 오버레이) · ④ = `Solution.protocol_pins`(초안=오버레이 참조×head · 은퇴=유지+스냅샷 검사) + compatibility 게이트 · ⑤ = AppShell 「규약」·`ProtocolsView`(격자 저작·복제·삭제 가드)·편집기 `EquipmentProtocolSection`(카탈로그=표준+솔루션 조직·오버라이드)·매니페스트 「규약 핀」 행·조직 참조 9 · e2e 5/5 · 회귀 15/15 · CI 33931174095 success. **미착수** = Port 통신 ID(RF, `Port.comm_id` 계약) · 표 행 액션이 표준 행에도 보임(공용 CrudTable). 상세 = [tasks/TASK-174.md](../04_implementation/tasks/TASK-174.md). 〔① 원문〕 ✅ **① 서버** — 0042 `protocols`(조직 소유·`is_system`·매체·템플릿·방향·접점 레벨·`version`·본문 JSONB[신호맵 2방향 + 단계 = 신호 이름 배열]) + `protocol_versions`(핀이 읽는 스냅샷) + `solutions.protocol_pins`(④가 채움) + 시드 6(이재/적재 RF·IR 11단계 · 도어·충전기 초안) + `GET/POST /protocols` · `GET/PUT/DELETE /{id}` · `POST /{id}/clone` · `GET /{id}/versions[/{v}]` + 규칙(시스템 409 · 핀 삭제 409 · 초안 아닌 솔루션이 head 핀 → PUT = 새 버전) + 조직 참조 13. 검증 solution 전 스위트 그린 · protocols 3 · clippy/fmt/tsc/eslint 0 · 커밋 044c08ab · CI 33930228137. **다음 = ② 목록 계약**(현행 `page`·`page_size`·`filter[name]` vs 시안 `size`·`q` — 실사 후 결정) → ③ 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}` 검증(존재·조직 일치) → ④ 승격 시 핀 채움 + 게이트 → ⑤ 화면(+ 조직 참조 다이얼로그 `protocols` 항목). 상세 = [tasks/TASK-174.md](../04_implementation/tasks/TASK-174.md) |
| ~~**TASK-172**~~ | ~~운영현황 하루 이력 (서버측 보존·집계, 달력일)~~ | Forge + Lux | **S0~S3 + S4a·S4b Done → 완주 (#170)** | 2026-08-23 (#170) | ✅ **완주.** 〔S4b #170〕 보존 설정 UI = **되감기 바 톱니 → 다이얼로그**(시안 회신이 Master 개입 3건으로 전역 페이지에서 이동 — 보존값은 관제[fleet]마다 다르므로 대상이 화면에 서야 한다). `RetentionSettings.tsx`·RewindBar 톱니·`getRetention`/`putRetention`·RBAC `fleet:configRetention`(사다리 구현). vitest 235·e2e 24/24 실 스택 왕복. 〔S4a #170〕 fleet 소유·영속(`retention_config.json`=SSOT)·런타임 실효 `GET/PUT /config/retention`(Administrator+ 사다리 게이트)·읽기전용 경계. serve 249·rewind 통합 13·실 바이너리 왕복(operator 403·admin 영속). 〔S3 #170〕 프루닝을 이벤트 결속→**실 벽시계·유휴 안전**(채널 `std::sync::mpsc`·startup+시간 기반·`RETENTION_DAYS_DEFAULT` SSOT). **Master 결정 = mcap(24h 재생)↔ops(30d 집계) 두 축 유지 + 관계 문서화.** ⚠ 후속(선택) = S2b 교차 run 벽시계 정밀도. 〔S0~S2 #169〕 **S2 클라 배선 Done — 카운트=목록 서버 원천.** S2a=심각/경고/정보를 `/timeline/summary`(오늘·자정 리셋·503/되감기 폴백). S2b=패널 피드가 `timeline`+`/timeline/list` older dedup 병합(접속 자동 첫 페이지·「더 보기」 id 커서·소진 시 사라짐→카운트=목록 일치·라이브 전용). vitest 231·**e2e 23/23**(서버 7>라이브 1·더 보기 페이징·실 스택). **다음=S3** 30일 프루닝 정착(writer 가 이미 함)→S4 설정 페이지. ⚠ S2b 교차 run 벽시계 후속. 〔S0([ADR-056](../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md))·S1 서버 집계 Done.〕 S1a=인덱스 SQLite 모듈(`timeline_index.rs`·`ops_events` wall_ms 인덱스·summary/list/prune)+writer 스레드(recorder 패턴)+serve 세 번째 sink(`update.events`→IndexRow)+bin 배선(녹화 결속·보존 30일 env). S1b=`GET /timeline/summary`·`/timeline/list`(달력일 `chrono::Local` 자정·bearer·503·spawn_blocking·페이지드 id 커서)+openapi/client 재생성+**실 소켓 통합 테스트 3**. 검증 fleet serve 241+통합·clippy/fmt 0. **다음 = S2 클라 배선**(카운트=집계 소비·목록=페이지·라이브 오늘창 증분)→S3 프루닝→S4 설정 페이지. 원칙=카운트=목록 한 원천(#168). 상세 = [tasks/TASK-172.md](../04_implementation/tasks/TASK-172.md) |
| **TASK-067** | **실3프로세스 실기동 / 오케스트레이션 + conduit MQTT 로봇** | Forge | **슬라이스 A+B Done (#164)** | 2026-08-22 (#164) | ✅ **A = 3서버 mTLS 왕복**(order-sim→mTLS gRPC→Fleet→스텁 로봇→OrderCompleted, `run-local-stack.ps1`) · **B = conduit MQTT 로봇 실배선**(ADR-053, 브로커 Fleet 내장): `MqttConduitAdapter`→fleet-serve(임베디드 rumqttd)·신규 `conduit-robot` 실 프로세스 **작업 할당 왕복**·**Fleet 재시작→동일 결과**(로봇 끈질긴 재연결). ⚠ Master 어휘 "배차"❌→작업 할당. 잔여 = TASK-170 mid-task 영속 · Solution SyncSimulation · 경화 F1/F2. 검증 conduit 7·clippy/fmt 0. 상세 = [tasks/TASK-067.md](../04_implementation/tasks/TASK-067.md) · [ADR-053](../03_design_artifacts/adrs/ADR-053_Conduit_MQTT_Broker_Placement.md) |
| ~~TASK-159~~ | ~~소프트웨어 3층 도메인 (`sw_instances` + 조직 소유)~~ | Forge | **Done (#141)** | 2026-08-06 (#141) | ✅ **ADR-046 실행 1단계 완료** — 마이그레이션 0029 + 뷰 · CRUD · 조직 스레딩 8→9(3곳 동시) · authz 3행. 전 스위트 그린 + **양성 대조 2건**. 커밋 3건. **다음 = 2단계 TASK-064**(`servers/agent` — 브로드캐스트 발견) |

### 상태 셀 — #193 원문

〔직전 #193〕 **Green — #193(2026-09-07~08, 마감): TASK-177 S1 + S2 완주 · 로컬 게이트 = tsc/eslint 0 · vitest 270 · e2e 전체 스위트 91 통과 · 1 skip · 실패 2 = sw-packages(로컬 전제 미충족 · 기존) · 스크린샷 실측(S1 5 · S2 3) · 서버 변경 없음(Rust 게이트 해당 없음) · 코드 커밋 5 전부 `[skip ci]` · 9/21 풀런 전 미검증 코드 커밋 = 25.**

### 마지막 갱신일 — #193 원문

〔직전〕 2026-09-08 (#193 — TASK-177 S1 + S2 완주 → **TASK-177 Done**. 상세 = [세션로그 #193](../members/lim8603/workspace/session_logs/session_2026-09-07_002.md).)

---

## `project_state.md` 이관분 — #197 마무리 하베스트 (2026-09-12)

> R1 — 완료 서사는 최근 3세션만 본문에 둔다. #197 이 들어오며 #193 · #194 서사가 여기로 내려왔다.

### 활성 Task 셀 — #193 서사

〔#193〕 ✅ TASK-177 Done — S1 공통 조각 + S2 넷 화면 정합(`VersionTab` · `EditToggleBar` · `ReferenceTable` · `versionRows` · `useVersionList/useReferenceList` · `MasterDetailShell` 탭 둘 / 「편집 중」 칩 / `footer` / `headerEditor` / 속성 `editor` · 넷 = 규약 인라인 속성 · 작업지시서 셸 · 작업양식 카드 편집(다이얼로그 은퇴) · 배경 이관 + 「편집기 열기」 잠김 · 안내 드로어 · v1 꼬리말 · e2e 21) ▶ 다음 = **TASK-178**(S0 서버: 연동 참조표 · 배치 시 포트 자동 생성 → S1 솔루션 1페이지 → S2 편집기). 시안 괴리 5 = 일괄 시안 정리 회차(Master #193

### 핵심 필드 "상태" 셀 — #194 서사

**Green — #194(2026-09-08, 마감): TASK-178 S0 ② 월드팩 = 승격 산출물(ADR-067 · a997c2e9) + ③ 연동 참조표(73d12228) 완주 · ① 은 Master 시안 수정 뒤 · ADR-066 Amendment 2 + ADR-068 + TASK-179 신설 + B58 · 로컬 게이트 = fmt/clippy(default·test-support) 0 · solution 스위트 default 전체 + feature 절반 그린 · tsc/eslint 0 · vitest 270 · e2e 90 통과 · 1 skip · 실패 2 = sw-packages(로컬 전제 미충족 · 기존) · 커밋 5 전부 `[skip ci]` · 9/21 풀런 전 미검증 코드 커밋 = 27(#193 까지 25 + #194 2) · 새 의존 1(`rust_xlsxwriter` + zip · zlib-rs · typed-path).**

### 한 줄 상태 — #194

〔#194 한 줄 상태〕 **Build Phase — #194(2026-09-08): TASK-178 S0 착수 — 실사 · Plan 위에서 Master 가 결정 셋을 냈다(접점 노드 선택 · 오버레이 객체 전부 `enabled` · **포트는 설비 개체 소유**) + 현장 요구(「`enabled` 는 관제에서 유일하게 실시간으로 바뀐다 · 수리 중 링크 끊기」) → **ADR-066 Amendment 2 · ADR-068(운영 오버라이드 층 · 여섯 · 재승격 유지 · 매니저 · 발행된 오더는 못 막음 · 로봇 = 비가용 = KPI 분모 제외) · TASK-179 Planned · B58**. 구현 = **② 월드팩 = 승격 산출물 ✅ · ③ 연동 참조표 ✅** · ① 은 시안 회신 뒤(Master 직접 수정). 커밋 5 · 게이트 전부 그린.**

### 현재 작업 스트림 — #194

- **#194 (2026-09-08) — TASK-178 S0: 실사(에이전트 2 + 시안 직접) → Plan(TASK-178.md §S0 설계) → Master 검토가 ① 을 다시 세웠다(접점 노드 선택 · 오버레이 다섯 `enabled` · 포트 = 개체 소유 · 실시간 `enabled` 오버라이드 · 로봇 = 비가용) → ADR-066 Amendment 2 · ADR-068 · TASK-179 · B58 · design-context 요청 #194 → ② ADR-067 구현(0054 · 묘비 필드 422 · `world_ir::assemble` · 게이트 (a) dry-run · tx 저장 · test-support 이사 · 스위트 14 + e2e 6 + 클라 최소 정합) → ③ 참조표(`reference_sheet.rs` · 3형식 · `rust_xlsxwriter`) → 마감.** 〔함정 4〕 로케일 JSON 재직렬화 churn · perl `use utf8` 이중 인코딩 · `Cargo.toml` CRLF 앵커 · GET 남은 경로의 POST 제거 = 405.

### 다음 시작점 — #194

〔#194 마감 원문〕 **▶ 다음 세션(#195) = TASK-178 S0 ① 또는 S1** — ① 「포트 = 설비 개체 소유 + 오버레이 다섯 `enabled`」(ADR-066 Amendment 2)는 **Master 가 시안을 직접 손보는 중**(design-context §🎨 #194 · `EquipMasterDetail` 포트 절 · `LayoutEditor` 참조 + 접점 · 관제 「사용」). 회신이 오면 ① → S1 솔루션 1페이지(디자인 C · 월드팩 칸 제거 반영은 ② 가 최소로 당겨 옴) → S2 편집기. 회신 전이면 **S1 부터** 가도 된다(① 과 독립). 실시간 `enabled` = TASK-179(Planned · ADR-068). 상세 = [tasks/TASK-178.md](../04_implementation/tasks/TASK-178.md) §S0 설계 · §#194 재범위.
〔#194 진행〕 ✅ **S0 ② 월드팩 = 승격 산출물(a997c2e9)** · ✅ **S0 ③ 연동 참조표(73d12228)** — 로컬 게이트 전부 그린(fmt · clippy 두 조합 · solution 스위트 default+feature · tsc/eslint 0 · vitest 270 · e2e 90 통과 · sw-packages 2 = 기존). 로컬 = docker `probe-postgres` up · `solution-serve-test` :8080 기동 중(스크래치 `start-server.sh`). 푸시는 세션 끝 1회 `[skip ci]`(9/21 규칙).

---

## `project_state.md` · `my_state.md` 이관분 — #199 마무리 하베스트 (2026-09-13)

> R1 — 완료 서사는 최근 3세션(#199 · #198 · #197)만 본문에 둔다. #199 가 들어오며 #196 · #195(활성 Task 셀은 #194 까지)가 내려왔다. 오래 남아 있던 AI 핸드오프 메모 #146 · #145 · #141 원문과, `my_state.md` 의 세션 Intent 표 · 다음 시작점 · 결정 메모 · 참조 세션 로그 표에 쌓여 있던 옛 원문도 함께 옮겼다. ⚠ #198 마감은 핵심 필드 「상태」 · 한 줄 상태 · 작업 스트림에 제 줄을 남기지 않았다 — #199 가 채웠다.

### project_state — 활성 Task 셀 (#196 · #195 · #194)

**〔#196〕 TASK-180 In Progress — S8(모델/타입 교체 · 0057 `is_system` + `type_swapped_from` · 배정 행 이동 · 설비 PUT 서버 규칙 · `TypeSwapDialog`) · S9(사용자 · 운반물 · 설비 타입 카드 인라인 편집 · 편집 다이얼로그 은퇴 · 범용 타입 잠김) · S10(0058 모델 `serial_prefix` · 프리필 본문 > 모델 > 설정) · S11(라벨 규칙 종류 콤보) ✅ #196 → S13 만 남음. 솔루션 섹션 이름 정정(메뉴 관리 · 비교 · 승격 · 배포 / 제목 「솔루션 ○○」). Master 결정 대기 = HC-2026-09-12-001 범용 시드.** **〔#195〕 TASK-180 In Progress — 3차 마스터 시안 요청(12장 44항목)의 구현 몫: S1~S6(회신 무관) ✅ #195(cd85f4a9 — 낱말 · `FilePickField` · 내보내기 JSON · 참조표 초안 허용 D9 · 헤더 상시 표시 + 비활성 사유 D8 · 제목 규칙 D7) · S7~S13 = A · C 회신 뒤** · **ADR-069 신설**(범용 → 실물 타입 교체 = 시뮬레이션 퍼스트 인계 축 · 로봇/운반물 확장) · **디자인 회신 전부 반입(#194 + 3차 A · B · C · 📥 구현 답 넷 · 회신 대기 없음)** → **TASK-178 S0 ① ✅ #195**(probe-world 다섯 `enabled` · 0055 개체 포트 · 오버레이 정합 + 접점 선택 · 포트 절 UI · e2e) → **TASK-180 S12 ✅ · S7 ✅ #195**(편집기 규약 · 포트 절 / 로봇 모델 폼 · 0056) → S8~S11 · S13 · TASK-175 S1 착수 가능. **〔#194〕 TASK-178 S0 In Progress — ② 월드팩 = 승격 산출물 ✅(ADR-067 · a997c2e9) · ③ 연동 참조표 ✅(73d12228) · ① 포트 = 개체 소유 + 오버레이 다섯 `enabled` = 시안 회신 대기(ADR-066 Amendment 2 · design-context #194 · Master 직접 수정)** · **ADR-068 신설**(실시간 `enabled` 오버라이드 층 · 여섯 · 현장 규칙 셋) → **TASK-179 Planned** · B58. 〔#193 원문 = [state_archive.md](state_archive.md) `#197 마무리 하베스트 이관분`〕

### project_state — 핵심 필드 「상태」 셀 (#196 · #195)

〔직전〕 **Green — #196(2026-09-12, 마감): 솔루션 섹션 이름 정정(메뉴 관리 · 비교 · 승격 · 배포 / 제목 「솔루션 ○○」) · TASK-180 S8(0057 · 교체 API 둘 · 설비 PUT 서버 규칙 · `TypeSwapDialog` · 배정 행 이동) · S9(카드 인라인 편집 셋 · 다이얼로그 은퇴) · S10(0058 모델 접두어) · S11(라벨 규칙 종류) Done → S13 만 남음 · HC-2026-09-12-001(범용 시드) Open · 로컬 게이트 = fmt/clippy(워크스페이스 · all-features) 0 · solution 전 스위트 default + test-support 그린(ETag 스위트는 교체 규칙에 맞춰 정정) · tsc/eslint 0 · vitest 271 · e2e 전체 91 통과 · 1 skip · 실패 2 = sw-packages(기존) · 실측 13장 · 커밋 8 전부 `[skip ci]` · 마감 푸시 1회 · **9/21 풀런 전 미검증 코드 커밋 = 31**(#195 까지 27 + #196 코드 4) · 크로스 OS 위험 없음(마이그레이션 0057 · 0058 뿐).** 〔직전〕 **Green — #195(2026-09-12, 마감): 3차 시안 요청 실사 · 분류(디자인 A · B · C / 구현 TASK-180 / 결정 11 권고대로 승인) · 회신 3판 반입 + 📥 구현 답 넷(회신 대기 없음) · TASK-180 S1~S6 · S12 · S7 Done · TASK-178 S0 ① Done(포트 = 개체 소유 · 다섯 `enabled` · 접점 선택) · ADR-069 · `frontend_ux_conventions.md` 등재 · 로컬 게이트 = fmt/clippy 0 · solution 전 스위트 그린 · probe-world · fleet 그린 · tsc/eslint 0 · vitest 271 · e2e 91 통과 · 2 실패 = sw-packages(기존) · 1 skip · 실측 스크린샷 16 · 커밋 12 전부 `[skip ci]` · 마감 푸시 1회 · 9/21 풀런 전 미검증 코드 커밋 = 27.**  〔직전 #193 원문 = [state_archive.md](state_archive.md) `#196 마무리 하베스트 이관분` · #192 = `#195 마무리 하베스트 이관분`〕

### project_state — 마지막 갱신일 (#196)

〔직전〕 2026-09-12 (#196 마감 — 솔루션 섹션 이름 정정 + TASK-180 S8 · S9 · S10 · S11 Done + R1 하베스트. 상세 = [세션로그 #196](../members/lim8603/workspace/session_logs/session_2026-09-12_002.md).) 〔#195 이하 원문 = [state_archive.md](state_archive.md)〕

### project_state — 한 줄 상태 (#196 · #195)

**Build Phase — #196(2026-09-12, 마감): 솔루션 섹션 이름 정정(메뉴 「관리 · 비교 · 승격 · 배포」 · 제목 「솔루션 ○○」 · 자리표시자 같은 키) → **TASK-180 S8**(ADR-069 구현 — 0057 범용 표식 + `type_swapped_from` · `PUT /robot-instances/{id}/model` · `PUT /payload-instances/{id}/type` · 배정 행이 개체를 따라 이동 · 설비 PUT 도 같은 규칙 · 공용 `TypeSwapDialog`) → Master 「시안 결함은 나중에 한 번에」 → **S9**(사용자 · 운반물 · 설비 타입 카드 인라인 편집 · 편집 다이얼로그 은퇴 · `RoleChips` · 셸 `editLocked` · 저장 막대 `note` · 범용 타입 잠김 · 포트 배열 읽기) → **S10**(0058 모델 `serial_prefix` · 일괄 추가 기본값 = 본문 > 모델 > 설정) · **S11**(라벨 규칙 = 종류 콤보 다섯 + 직접 입력) → S13 만 남음. 실사 발견 = 로봇 모델 · 운반물에 범용 시드 없음(표식만 세움 · HC-2026-09-12-001). 커밋 8 · 게이트 전부 그린 · 마감 푸시 1회.**
〔#195 한 줄 상태〕 **Build Phase — #195(2026-09-12, 마감): Master 3차 시안 요청(12장 44항목) → 실사 → 디자인 A · B · C + 구현 TASK-180 + 결정 11(권고대로) → 회신 3판 반입 + 📥 구현 답 넷(회신 대기 없음) → **TASK-180 S1~S6(참조표 초안 · 헤더 D8 · 제목 D7 · 낱말) · S12(편집기 규약 · 포트 절) · S7(로봇 모델 폼 · 0056 종류 7 · 구동방식 · 다중 적재 · 카탈로그) Done** · **TASK-178 S0 ① Done**(0055 개체 포트 · 오버레이 정합 + 접점 선택 · 다섯 `enabled` · 게이트/참조표 보강본) · ADR-069 · `frontend_ux_conventions.md`(한 줄 규칙 35). 커밋 12 · 게이트 전부 그린 · 마감 푸시 1회.**

### project_state — 현재 작업 스트림 (#196 · #195)

- **#196 (2026-09-12) — 브리핑(git 클린 · 미푸시 0 · 9/21 풀런 대기) → Master 「앱셸 이름 정정」(솔루션 > 관리 · 비교 · 승격 · 배포) → 「S8 이어가자」 → 실사(설비 「타입 교체」 = PUT + 클라 필터 · 로봇/운반물 범용 표식 없음 · 자리 점유 원장 없음) → S8 구현(0057 · 교체 API 둘 · `move_assignment_rows` · 설비 `type_swap()` · `TypeSwapDialog` · 테스트 `type_swap.rs` · e2e) → Master 「시안 결함은 쭉 진행한 뒤 한 번에」 → 「S9 시작하자」 → 인라인 편집 셋(같은 `form` 초안 · ETag 낙관 잠금 · `RoleChips` · `editLocked` · `note`) → 「S11 까지 마무리」 → S10 · S11 → 최종 게이트(ETag 스위트 정정 · payloads 정확 일치 · robots↔settings 접두어 경합 = 모델 접두어로 해소) → R1 하베스트(다음 시작점 251줄 + 완료 Task 행 6) → 마감.** 〔함정〕 `solution-serve-test` 는 `test-support,insecure-plaintext` 둘 다 · 실행 중 exe 위 빌드 금지(kill → build → start) · 로케일 Edit 앵커가 다른 블록을 잡음(`robots.form` ↔ `robots.detail`) · `react-hooks/set-state-in-effect`.
- **#195 (2026-09-12) — 3차 마스터 시안 요청 회차: 브리핑 → Master 요청 원문 12장 → 실사(클라 코드 · 시안 36장 · Fleet 포트 해석) → 분류표(디자인 3파트 · 구현 · 결정 11 권고) → 「권고대로 · 구현 보고 다시 항목」 → design-context §🎨 3차 A · B · C + 열린 것 11~13 · ADR-069 · TASK-180 → S1~S6 구현(로케일 3종 스크립트 · `downloadFile.ts` · 참조표 서버/클라 · `HeaderAction` · 게이트 후보 줄 · 브레드크럼) → 게이트 전부 그린 + e2e 전체 + 스크린샷 8 → 커밋 cd85f4a9.** 〔함정〕 f-string `}` 로 스크립트 무적용 → 파일 스크립트 · `notificationEnqueued(message, severity)` · `no-control-regex` · clippy `too_many_lines`.

### project_state — AI 핸드오프 메모 (#146 · #145 · #141)

- **세션 #146 (2026-08-09, ADR-030 Amendment 1 + 슬라이스 1 + 시안 왕복 4회)**: 상세는
  §다음 시작점 + session_2026-08-09_001.md. **핵심 교훈**: ① **한 문장이 두 축을 겹쳐
  들면 그 위에 선 결정이 통째로 틀린다** — #145 의 *"조직이 셋 섞이고(솔루션=A공장 ·
  로봇 개체=각 제조사)"* 에서 왼쪽은 소유, 오른쪽은 제조사였다. **섞인 것은 제조사 축**
  이었고 소유로만 읽으면 안 섞인다. ADR-030 자체가 §Context(자유 라벨)와 §축 3(소유)로
  **두 읽기를 들고 있었다** — #141 교훈 ①과 같은 부류. ② **조용한 결함은 검증 명령이
  안 보는 자리에 산다** — `apply_frame` 이 0031 이후 죽어 있었고(raw SQL 이라 컴파일 통과 +
  실패는 로그 한 줄), `npx tsc --noEmit` 은 **파일을 하나도 안 봐서**(빌드는 `tsc -b`)
  기존 오류 2건이 숨었고, **CI 에 DB 가 없어 통합 102건 중 78건이 스킵인데 초록**이다
  (스킵이 `passed` 로 세어진다 → B48). ③ **현장 지식이 설계를 두 번 바꿨다** — *"설비는
  인터페이스 표준화가 어렵다"* → **모델 층 폐기**(domain_model 불변식) · *"SSD 카피로
  제조한다"* → **F-1 철회**(이름 프리필) + **TASK-167**(`agent_id` 도 복제된다 · `merge()`
  가 50대를 한 줄로 접는다). ④ **완벽한 식별자는 없다** — 파일·machine-id·하드웨어·서버발급
  전부 어딘가에서 깨진다. 그래서 답은 「완벽한 id」가 아니라 **「어긋났을 때 사람이 이을
  수 있게」**(재바인딩). 세 이월(B44·B51·재바인딩)이 **한 문제의 세 조각**이었다.
  ⑤ **`*` 는 「곧 온다」는 뜻이다** — 안 올 칸에 붙이면 화면이 없는 약속을 한다(한글 이름).
  ⑥ **예외를 상시 안내에 넣지 마라**(Master 2회 지적) — 그 예외가 기본처럼 읽힌다.
  ⑦ **시안은 시안이다**(Master) — 구현이 서면 안 쓰이므로 **모델이 틀린 것만** 고치고
  문구는 구현 때 로케일에서 정한다. ⑧ **내 도구 사고 3건** — perl `s|…|…|` 가 마크다운 표를
  고치다 **문서 1행을 덮은 채 커밋·푸시**됐다(두 커밋 뒤 발견). 여러 줄 치환은 Edit 이 기본.
  **다음(#147) = 시안 확인 완료 → 슬라이스 2(화면 3탭).**

- **세션 #145 (2026-08-08~09, TASK-160 슬라이스 0 + 시안 왕복)**: 상세는 §다음 시작점 +
  session_2026-08-08_004.md. **핵심 교훈**: ① **사본만 읽고 계획을 세웠다** — 리포의
  `design-context.md` 가 #141 판이라 캔버스에서 난 결정 넷(OS 축 포함)을 못 봤고,
  브리핑에서 *"시안을 요청할까요"* 라고 **이미 있는 것을** 물었다. 정본이 딴 데 있으면
  **읽기 전에 당겨온다.** ② **내 발견 셋 중 둘이 내 것이었다** — 「조직 상속·자물쇠」는
  시안이 틀린 것을 내가 *"서버를 고쳐야 한다"* 로 보고했고, 「배포 대상 집합화」는
  **없는 관문을 지키려고 모델을 늘린 것**이었다(실측하니 그 값을 판정에 쓰는 곳은 옛 OTA
  한 곳이고 그것도 자기신고 대조였다). **칸을 늘리기 전에 그 칸이 무슨 일을 하는지 센다**
  — 메모리 `master-data-and-capability-are-the-machine` 에 같은 부류가 이미 있는데 또 걸렸다.
  ③ **집계 함수의 반환형도 계약이다** — `SUM(bigint)` 은 numeric 이라, 캐스트를 빼자
  **뷰는 멀쩡히 서고 목록 조회만 디코딩에서 죽었다.** ④ **backfill 은 데이터가 없으면
  한 번도 안 돈다** — 테스트 DB 가 0행이라 그린이었고, 옛 모양 4행을 심어 태워 보고서야
  계열 2·릴리즈 3·빌드 3 으로 갈리는 것을 봤다(검증 후 삭제, 원장 delta 0).
  ⑤ **기능 하나를 열면 그 옆이 조용히 깨진다** — 승인이 이름을 고칠 수 있게 하자
  `already_registered` 가 이름으로 대조하고 있어 **같은 기계를 두 번 승인시킬 뻔했다.**
  열쇠를 `agent_id` 로 옮겼고, 이름 기능이 없었어도 그게 옳았다. ⑥ **현장 제약이 설계를
  바꾼다** — *"winget·apt 로 깔리는 백그라운드 서비스에 입력 창은 못 띄운다"* 한 줄이
  결속의 입력 자리를 설치에서 **승인**으로 옮겼다. ⑦ **규칙을 늘리지 말라는 교정**
  (Master) — 시안 개입 방식 보정 제안 3건 중 3건 기각. *"너무 완벽하게 Accepted 한 걸
  폭포수처럼 뒤로 못 가는 건 아니니까."* **다음(#146) = 시안 반영 확인 → 슬라이스 1.**

- **세션 #141 (2026-08-06, 거버넌스 개정 + ADR-046·047 + TASK-159·161 + 시안 프롬프트)**:
  상세는 §다음 시작점 + session_2026-08-06_001.md. **핵심 교훈**: ① **한 문장을 두 가지로
  읽을 수 있을 때 둘 다 결정으로 적으면 하나는 근거 없는 결정이 된다** — *"인스턴스 설치 =
  사람"* 을 ⓐ+ⓑ 로 적고 각주에 *"ⓑ 가 아니면 고친다"* 는 안전판을 뒀는데, **본문에는 이미
  확정으로 쓰여 있었고** 읽는 쪽은 본문을 읽는다. **애매하면 본문에서 열어 둔다.**
  ② **Master 반복 지적 — 「선언 ≠ 실물」을 결함 프레임으로 묶지 마라**(*"일부러 선언해 둘
  때도 있다니까?"*). 성격이 셋으로 갈린다: **드리프트**(고칠 것) / **회귀**(내가 낸 것) /
  **의도된 선언**(손대면 안 되는 것). 트리거 대기는 미완이 아니라 **「지금은 아니다」라는
  결정**이고, YAGNI 로 자르면 **나중에 못 만들거나 잊는다** — 메모리
  `intentional-declarations-are-not-drift`. ③ **그 사고를 내가 냈다** — `0663d97`(#139 마감)
  R1 하베스트가 완료 서사를 걷다가 **이월 백로그 표를 통째로 가져갔고** 두 세션이 그걸 몰랐다.
  첫 진단(*"B40·B41 이 어느 원장에도 없다"*)도 **틀렸다** — 항목은 처음부터 표에 있었다.
  깃 이력에서 전문 복원 + R1 에 보호 문구. ④ **집계 규칙이 실물과 어긋날 때 규칙대로 다시
  세면 두 번째 오류가 된다** — 「해소」 문자열 13행 중 **7행이 부분 해소**라, 순진한 재집계는
  **대기 7건을 조용히 지웠을 것**이다. #136 의 「6 해소」가 맞았고 어긋난 건 문장이었다.
  ⑤ **구조 그림이 대화에만 있으면 사라진다**(Master 지적) — 흐름은 워크스루, 결정은 ADR,
  구현 스키마는 `data_model.md` 로 자리를 갈랐다. ⑥ **내가 만든 낱말이 기존 어휘와 겹쳤다** —
  「1층 승격」의 「승격」은 이미 셋(솔루션·KB·이월→TASK)이라 **「계열 실체화」**로 바꿨다
  (#140 의 `SwPack`↔「팩」 충돌과 같은 부류). ⑦ **게이트가 네 번 제 일을 했다** —
  마이그레이션 수 · `openapi.json` · **`crud.rs` 의 스레딩 계약**(주석이 예고한 실패 모드를
  실제로 잡았다) · **포트 크레이트 자체 테스트**(기본값 없는 trait 메서드가 컴파일을 막았다).
  ⑧ **authz 스윕이 인가가 아니라 역직렬화를 재고 있었다** — 프로브 본문이 `{}` 라 `Json`
  추출기가 **게이트 앞에서** 422 를 냈다. **다음(#142) = TASK-064**(재개점은 §다음 시작점).

### my_state — 활성 Milestone 칸 (#196)

〔직전 **MS-005/007/008 병행 — #196(2026-09-12, 마감): 솔루션 섹션 이름 정정(메뉴 관리 · 비교 · 승격 · 배포 / 제목 「솔루션 ○○」) · TASK-180 S8(모델/타입 교체 · 0057 · 배정 행 이동) · S9(사용자 · 운반물 · 설비 타입 카드 인라인 편집) · S10(모델 접두어 0058) · S11(라벨 규칙 종류 콤보) Done → **S13 만 남음** · HC-2026-09-12-001(범용 시드) Open · R1 하베스트(다음 시작점 #193 이하 251줄 + 완료 Task 행 6). ▶ 다음 = TASK-180 S13 → TASK-179 → TASK-178 S1 · S2 → TASK-175 S1. 상세 = [세션로그 #196](session_logs/session_2026-09-12_002.md).** 〔#195 이하 = [state_archive.md](../../../06_evolution/state_archive.md)〕

### my_state — 마지막 갱신일 (#196)

〔직전〕 2026-09-12 (#196 마감 — 솔루션 이름 정정 + TASK-180 S8~S11) 〔#195 이하 = state_archive.md〕

### my_state — 현재 담당 작업 행 (TASK-178 교체 전)

| **TASK-178** | **솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C · ADR-067 월드팩 · ADR-066 Amendment 2)** | MS-007 · MS-005 | **In Progress (#195) — S0 Done**(② ③ #194 · ① #195 포트 = 개체 소유 · 다섯 `enabled` · 접점 선택) | 없음 — S1 · S2 는 TASK-180 S8~S13 뒤 |

### my_state — 현재 담당 작업 행 (TASK-180 교체 전)

| **TASK-180** | **3차 마스터 시안 요청의 구현 몫 (기준정보 · 솔루션 · 편집기 정합 · ADR-069)** | MS-007 · MS-005 | **In Progress (#196) — S1~S12 Done(S8 교체 API 둘 · 0057 / S9 인라인 편집 셋 / S10 모델 접두어 0058 / S11 라벨 규칙 종류) · S13 만 남음** | 없음 — ▶ S13 시뮬/라이브 = 배정 축 · 범용 시드 = HC-2026-09-12-001(Master) |

### my_state — 현재 담당 작업 행 (TASK-175 교체 전)

| **TASK-175** | **배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)** | MS-007 | **In Progress (#188) — S0 서버 계약 Done(0046 · 회전 CRS · probe-vec · 빈 배경 · 소스 · 복원 발행) · S1 화면 = B 회신 뒤** | 디자인 B 회신 |

### my_state — 오늘의 세션 Intent 표 (#196 ~ #137 원문 행)

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#196** | 2026-09-12 | **브리핑 → 「앱셸 솔루션 이름 정정」 → 반영(메뉴 관리 · 비교 · 승격 · 배포 / 제목 「솔루션 ○○」) → 「S8 이어가자」 → 실사(범용 표식 · 시드 없음 발견) → S8(0057 · 교체 API 둘 · 배정 행 이동 · 설비 PUT 서버 규칙 · `TypeSwapDialog`) → 「시안 결함은 나중에 한 번에」 → 「S9 시작하자」 → 사용자 · 운반물 · 설비 타입 카드 인라인 편집(다이얼로그 은퇴 · `RoleChips` · 셸 `editLocked` · 저장 막대 `note`) → 「S11 까지 마무리」 → S10(0058 모델 접두어 · 프리필 모델 > 전역) · S11(라벨 규칙 종류 콤보) → 최종 게이트(ETag 스위트 정정 · payloads 정확 일치) → R1 하베스트 → 마감** | AppShell 로케일 · 0057 · 0058 · `robot_instances` · `payload_instances` · `equipments` · `robot_models` · `payloads` · `TypeSwapDialog` · `EditToggleBar` · `MasterDetailShell` · Users/Payloads/Equipments/RobotsView · e2e 7 스펙 · ADR-069 §구현 메모 · TASK-180 · project_state · state_archive | ✅ 커밋 8 `[skip ci]` · 게이트 전부 그린 · e2e 91 통과 · 1 skip · 실패 2 = sw-packages(기존) · 실측 13장 · Master 결정 대기 = HC-2026-09-12-001 · 푸시 1회 |
| **#195** | 2026-09-12 | **브리핑 → 3차 시안 요청(12장 44항목) 실사 · 분류 → 「권고대로 승인」(접두어 `RBT-` 정정) → design-context A · B · C + ADR-069 + TASK-180 → S1~S6 구현 → UX 규칙 35 등재 → 회신 A · B · C 반입 + 📥 답 넷 → 「계속」 TASK-178 S0 ①(0055 · 정합 · 접점) → TASK-180 S12(규약 · 포트 절) → S7(로봇 모델 폼 · 0056) → 마이그레이션 정리 질문(출시 직전 기준선 접기 · Master 기억) → 마감** | design-context · ADR-069 · TASK-180 · TASK-178 · 0055 · 0056 · `frontend_ux_conventions.md` | ✅ 커밋 12 `[skip ci]` · 게이트 전부 그린 · e2e 91 · 회신 대기 없음 · 푸시 1회 |
| **#194** | 2026-09-08 | **브리핑 → 「착수하자」 → 실사 2 에이전트 + 시안 직접 → Plan(§S0 설계 · 판단 5) → Master 검토 5턴(편집기 구현 여부 · 시안 먼저 · 자동 생성 설명 · 결정 3 · 실시간 `enabled` · 로봇) → ADR-066 Amendment 2 · ADR-068 · TASK-179 · B58 · design-context 요청 → ② ADR-067 구현 → ③ 참조표 → 마무리** | 서버 `world_ir.rs` · `reference_sheet.rs` · `solutions.rs` · `world_packs.rs` · `test_support.rs` · 0054 · 스위트 15 · 클라 5 · 로케일 3 · e2e 7 · ADR 2 · TASK 2 · 시안 요청 1 | ✅ **② ③ Done · ① 시안 대기.** 커밋 5 · 게이트 전부 그린(e2e 90 · sw-packages 2 기존). **번복은 코드 0 일 때 일어났다** — 실사 · Plan 이 먼저였기 때문. ⚠ 로케일 재직렬화 churn 되돌림 · 이중 인코딩을 e2e 가 잡음 |
| **#193** | 2026-09-07~08 | **브리핑 → 「TASK-177 S1 화면 공통 조각부터」 → 실사 → 공통 조각(`versionRows` + vitest 5 · `VersionTab` · `EditToggleBar` · `useVersionList` · 셸 tabs/editing/footer · 로케일 3종) → 규약 배선 → e2e → 브라우저 실측(핀된 머리 → v2 → 되돌리기 제자리 · 스크린샷 5) → S1 보고 → Master 「제안대로 · S2 계속」 → S2(셸 `headerEditor`/속성 `editor` · `ReferenceTable` · `useReferenceList` → 규약 인라인 → 작업지시서 셸 → 작업양식 카드 편집 → 배경 이관 → 드로어 · 꼬리말 → e2e 넷 · 전체 스위트) → 기록** | TASK-177 | **TASK-177 Done** — tsc/eslint 0 · vitest 270 · e2e 21 + 전체 스위트 91 통과 · 1 skip · 실패 2 = sw-packages(로컬 전제 미충족 · 기존) · 커밋 5 코드 + 문서 · 전부 `[skip ci]`. 다음 = TASK-178 |
| **#192** | 2026-09-07 | **브리핑 → 「TASK-176 계속」 → 작업지시서 · 작업양식 추가 다이얼로그(원본 = 파일 임포트 \| 빈 것 · JSON 왕복 · 프리필 · 공통 조각 승격 · 해시 조각 제거 · 자리 칩 종류) → 시안 동기화 의견(독립 조건 3) → 페이지 안내 「?」 드로어(열한 페이지 · 캡션 걷음 · 공지 점) → 주문 프레임 · 「잠김」 칩 · 브레드크럼 한 칸 → 「계속」 → TASK-177 S0 서버 정합(0053 · restore · 승인 철거 · 스냅샷 · 핀 열 · 클라 최소 정합)** | TASK-176 · TASK-177 | **TASK-176 Done · TASK-177 S0 Done** — 커밋 9 `[skip ci]` · tsc/eslint 0 · vitest 265 · e2e 전체 89 + page-guide 3 + users/order-sim/app-shell/solutions 회귀 · 스크린샷 7. 다음 = TASK-177 S0 |
| **#191** | 2026-09-06~07 | **브리핑 → 「디자인 회신부터 받자」 → 16파일 반입 + 되물음 2 답 → 「TASK-176 설비 슬라이스 이어가자」 → 0051 치수 · 포트 배열 · 제조사 필수 · 일괄 추가 + 시안 정합 동승(스테퍼 · `/settings` 링크 · `SettingsView` · 내비 「시스템」) → 「배경슬라이스 시작」 → 0052 버전 설명 제거 · `restored_from` · 발행자 뷰 · 「+ 추가」 임포트 흡수 · 빈 배경 · 버전 표 · 되돌리기 확인만 → 마감** | design/ 16 · equipment_types · map_versions · Equipments/Backgrounds 화면 · SettingsView · nav · 로케일 3종 · e2e 5 스펙 | 커밋 7 `[skip ci]` · 마감 푸시 · 게이트 전부 그린(solution 30/30 · vitest 259 · e2e equipments/robots/settings/payloads 7 · app-shell 8 · backgrounds 3 · master-layout/solutions 8) · 디자인 회신 대기 0 |
| **#190** | 2026-09-06 | **브리핑 → design-context 정리(Master 「1 정리부터」) → 검수 10건 표 → Master 판정 10 → 반영(ADR-066 Amendment 1 · B57 · TASK-176 ⑨) → 「보관」 · 동기화 요청 · A 「버전 설명 제거」(ADR-064/065 Amendment 1) · B 6건 승인 → TASK-176 로봇 슬라이스 → 마감** | design-context(+archive) · ADR-064/065/066 · TASK-174/175/176/177/178 · probe-world · solution 0050 · settings · robot 화면 · SettingsView | 커밋 8(전부 `[skip ci]` · 미푸시 → 마감 푸시) · 게이트 전부 그린 · e2e robots 1 · settings 1 · 회귀 17 · 검수 원장 잔여 0 |
| **#189** | 2026-09-06 | **브리핑 → 디자인 A 재발급 반입 → 역할 부여 규칙(Master 결정) 구현 → TASK-176 사용자 슬라이스 → B · C 반입(TASK-177/178 신설) → ADR-067(월드팩 = 승격 산출물) + 디자인 요청 3 → 조직 · 운반물 슬라이스 → 회신 2판 반입 → 마감** | 디자인 창구 · TASK-176 · ADR-067 | 커밋 17(전부 `[skip ci]`) · 게이트 전부 그린 · e2e users 9 / organizations 5 / payloads 4 |
| **#188** | 2026-09-05 | **브리핑 → Master 2차 시안 개선 요청(11장) → 실사 → 3분할(A·B·C) + 결정 3건 「이견없음」 → 요청 발신 + ADR-065/066 → ADR-064 승인(롤백 = 재발행 · 폴더 해시 공유) → TASK-175 S0 + TASK-176 서버 계약 구현(0046·0047 · 게이트 전부 그린) → 디자인 A 회신 반입 + 구현 답 6 → 마감** | design-context · ADR-064/065/066 · TASK-175/176 · probe-world CellArray · solution cad/map_versions/기준정보 엔티티 · openapi/generated.ts | 커밋 8 `[skip ci]` · 다음 = TASK-176 화면 |
| **#187** | 2026-09-05 | **TASK-174 후속 6건 착수 → 5/6 Done + 디자인 마스터 1차·2차 회신 반입 + 배경 버전 핀 tracer + ADR-064·TASK-175/176 + 마감** (브리핑→"TASK-174 후속 6건 시작하자"→계약 ⓐⓑⓒ(0044 `referenced_by{live,draft}` · `/pins` · `Port.comm_id`)→다이얼로그 「ⓓⓔ 지금, ⓕ 대기」→ⓓ 상세 카드 저작·ⓔ 점선 「예정」→"디자인 회신 봐줘"→8파일 반입+계약 ①~⑦ 실사→"배경 버전 상세히"→두 축 미연결 실사·권고→"권고대로"+⑦ 범위→0045 핀→ADR-064·TASK-175/176→디자인 2차 회신 반입→청함 3건 즉시 구현→마감) | TASK-174 · ADR-020 §4 · ADR-064 · TASK-175/176 · design/ | 커밋 9 전부 푸시(`[skip ci]`) · e2e 최대 37/37 · 검수 판단 15건 대기 |
| **#186** | 2026-09-05 | **ADR-063 구현 착수 → ①~⑤ 한 세션 완주 + ADR-003 개정 + CI 예산 규칙 + 디자인 왕복 + 마감** (브리핑→"ADR-063구현 착수"→① 서버→② 이미 있음→③ direct_comm→④ 핀+게이트→⑤ 화면·e2e→디자인 요청 올림→timescale 발견→ADR-003 Amendment 1→CI 1,683 실측·9/21 결정→디자인 회신 반입→"마감") | TASK-174 신설·Done · 0042/0043 · probe-world · solution overlays/solutions · client 규약 화면 · compose · CLAUDE.md · design-context | ✅ **커밋 9 전부 푸시(미푸시 0)** · CI 33931174095·33932430653 success · e2e 5/5+회귀 15/15 · 판단 7건 Master 검수 대기 · 다음 = Master 시안 손질 → 후속 6건 |
| **#185** | 2026-09-05 | **디자인 회신 반입(17파일) + Master 라벨 결정 + 마감** (브리핑→git 인덱스 0바이트 발견·복구→Master URL→`urls.md`→17파일 제자리→회신 3블록 삽입→재요청 4건 대조→📥 수신 기록→커밋 fdacaf5e·푸시·CI dispatch→Master "의견 동의"·"마무리") | design/*.dc.html 15 · icon-map · design-context · design_decisions_direct_comm_profile / session_2026-09-04_003.md | ✅ **반입 완료 · 재요청 전부 해소 · 「이재」·「적재」 확정.** 계약 필요 4항목 접수(페이지네이션·검색·제조사 필터·규약 API). 다음 = ADR-063 서버 구현 |
| **#184** | 2026-09-04 | **클라이언트 전수 코드리뷰 + 정적분석 + 결함/경고 4건 수정 및 커밋 (세션 마무리)** (브리핑→Master "클라이언트 부분만 분석/리뷰"→tsc/eslint/vitest 전수분석→결함 4건 식별→수정·단위테스트 작성→검증(tsc 0/eslint 0/vitest 251통과)→커밋 5a654063→세션로그 작성→마감) | client/editorCommands.ts·LayoutEditorView.tsx·SolutionsView.tsx·locales.test.ts / session_2026-09-04_002.md | ✅ **클라이언트 4건 수정 및 전수 그린.** ①설비 삭제 시 포트 `equip_id` dangling 해제(ADR-060 S2 422 방지) ②MUI Select 범위 외 id 가드 ③React 19 compiler `useWatch` 경고 해소 ④시뮬레이션 로케일 누락 테스트 보강. tsc 0·eslint 0 clean·vitest 251 pass. 커밋 `5a654063`. |
| **#182** | 2026-09-03 | **설비 취급 논의 재개 → ADR-062(세 층 · 기준정보=AppShell · 편집기=배치) → TASK-173 S1·S2·S3 완주 · 디자인 회신 3파일 반영** | ADR-062 · TASK-173 · 0039~0041 · design-context | ✅ 완주 · e2e 50 · CI S2 실패→수정 푸시(결론 다음 세션) |
| **#178** | 2026-08-30 | **TASK-060 작업 탭 (Q2 완결) — 작업양식 자리 형식화** (브리핑→"작업 탭 (Q2 완결)"→실사로 벽 재규정→AppShell 오판 정정→설계 D1/범위 결정→구현→검증→"프리티어?" 질의) — 자리(`{name}`)가 스택 어디에도 형식화 안 됨 실사 → D1 파생·문자열·범위 tracer·D2 Solution 노출 → L2(Solution `skeleton_placeholders`·`JobTemplate.placeholders`·빈 자리 422) + L3(오더 다이얼로그 작업 탭 폼) | Solution `job_templates.rs`·openapi / client `OrderDialog`·`orderApi`(+test)·locales×3·e2e / design_decisions_job_template_bindings(신설)·task_registry·project_state·my_state·memory 1(신설) | ✅ **작업 탭 Done → Q2 4탭 완성.** Rust 5+**실 바이너리 왕복**(POST `{station}`→`placeholders`·422)·tsc/eslint/build 0·vitest **236**·**e2e 12 실 브라우저**(작업 탭 신규 3). ⚠ 프리티어 오적용 churn→`git show` 원복(memory) · 미푸시 누적 |
| **#177** | 2026-08-29 | **디자인 폴더 분리 + TASK-060 Q2 운반·이동 탭** (Master 브리핑→"시안 폴더 분리부터"→전수조사/브리프 은퇴 결정→"Q2 진행"→작업 탭 연기 결정→"마무리") — ① 시안 34+support.js+창구 3종 → `design/`(cowork 코퍼스와 분리)·레거시 브리프 11 → `design_briefs_retired.md` 은퇴(참조 앵커 재지정)·디자인 재연결 확인·design-context 옛 머리말 제거 · ② OrderDialog 운반·이동 탭(지점=라이브 오버레이 존/설비·운반물=`/payloads`·이동 지목 라디오)·작업 탭 연기(자리 스키마 엔드포인트 없음)·orderApi 일반화 | `design/`(37 이동+`design_briefs_retired.md` 신설)·ADR-028/033/034·knowledge_base·icons.ts·docs/hmi·CLAUDE.md / client(`OrderDialog`·`orderApi`·`FleetView`·locales×3·e2e) / project_state·my_state·memory 1(신설) | ✅ **분리 + Q2 운반·이동 Done.** 판단 축 = "Claude Design 창구 ↔ 우리 설계 코퍼스". Q2 검증 tsc/eslint 0·vitest **235**·build·**e2e 9/9**(실 Solution :8080 수동 기동+실 chromium, 오버레이/운반물/orders 목). 커밋 5(head=Q2 코드 **마커 없음**). ⚠ 미푸시 누적 |
| **#176** | 2026-08-29 | **TASK-170 Done(㉯ conduit-robot live 이어받기) + Q2 백엔드 브리지 + 디자인 파이프라인 파일/URL 재편** — ㉯ = MQTT 로봇 재접속 시 idle 재announce→**인플라이트 프론티어 재-발화**로 교체(Fleet 재시작 후 재배차 없이 이어받기) · Q2 `ConsoleOrderKind` Transport/Move/JobTemplate 팔 추가 · DesignSync 인증 전 환경 차단(GitHub #75024)→**파일/URL 왕복**(design-protocol·CLAUDE.md 재편) · TASK-169 Blocked(ADR-035 재논의) | conduit `lib.rs`·`conduit-robot`·`run-local-stack.ps1` / fleet `serve.rs`(브리지) / `design-protocol.md`(신설)·CLAUDE.md·design-context·시안 34 | ✅ **TASK-170 Done.** verify-by-running 실 mTLS 3서버 restored 161 orders/187 missions·30초 재배차 0·conduit 10/0. vda5050 실어댑터는 TASK-142 로 분리. 상세=session_2026-08-29_004 |
| **#175** | 2026-08-29 | **TASK-170 ㉮ 복구 드릴 + B2 청소 재분류** (Master "프로젝트 확인후 task 170"→"B2 게이트 이어서?"→"가부터 시작, 나는 계획 후 판단"→"제안대로"→"마무리") — ㉮ 전 mTLS·도커 3서버 Fleet mid-flight kill→재시작 "restored 136"·`-RestartFleet` 재현 배선 · **B2 게이트 정정**(이어받기=conduit-robot 구동 확장, 실 vda5050 아님) · **B2 청소 재분류**(Item 3 완료·Item 1 보류[유입경로 없음]·Item 2 시뮬센서계층 동반·(나) 벤더 사양) | `deploy/run-local-stack.ps1`·`ports/probe-device/src/iomap/{types,mod}.rs` / project_state·TASK-170·ADR-051·my_state·memory 1(신설) | ✅ **㉮ 실증 + B2 재분류.** ㉮ verify-by-running(fleet pid 20432→25044·`restored 176` 재현·상위 mTLS 재연결). Item 3 iomap 26 pass·clippy 0. navigation tracer 6곳 실측 후 원복(HEAD 깨끗). 커밋 4(feat 2+docs 2 `[skip ci]`). memory `standards-from-building-not-declaring`. ⚠ 미푸시 4(㉮+Item 3 실코드) — CI 리셋 후 마커 없이 push+`gh workflow run` |
| **#173** | 2026-08-29 | **TASK-067 대거 정리 + 보안 한 층** (Master 브리핑→"TASK-067"→오케스트레이션 슬라이스→"SyncSimulation"→"최종 e2e"→"mTLS"→"F2"→ADR 후보→"마무리") — ① F1 실측(fleet 51061 WinNAT excluded `WSAEACCES`)→ Master "Linux 포함" → **ADR-057 전 OS 32768 밑 이전** ② conduit 오케스트레이션(`-Conduit/-Alarm`) ③ **SyncSimulation E2E**(`-Sync`+`simulation-sync.spec.ts`, 실 스택 최초 push 실증) ④ **mTLS conduit**(브로커·어댑터·로봇) ⑤ **F2**(표면별 client-CA `PROBE_TLS_AGENT_CLIENT_CA`, openssl 실증) ⑥ **ADR-058 Proposed**(사설 CA step-ca 위임) | fleet `bin/serve`·order-sim(`bin/serve`·`managed`)·solution(`agent_reporting`·`fleet_signal`·`serve`·`entities`)·agent(`lib`·`bin/serve`·examples)·conduit(`bin/conduit-robot`·`Cargo`)·probe-tls(`material`·`lib`)·client(`orderSimApi`·`vite-env`·`.env`·e2e sync)·`run-local-stack.ps1`·`deploy/README` / ADR-057(신설)·ADR-058(Proposed)·TASK-067·registry·state·memory 2 | ✅ **F1/conduit/SyncSim/mTLS/F2 5건 관통 + ADR 2건.** 실 스택 다수 verify-by-running(포트 크래시 소멸·conduit mTLS 디스패치·SyncSim config_source sync·F2 certificate-required 거절). clippy/fmt/tsc/eslint 0. **10커밋 전부 미푸시**(CI 차단, 리셋 후 마커 없이). |
| **#170** | 2026-08-23 | **TASK-172 S3 + S4 (보존·프루닝 정착 + 보존 설정 a 백엔드·b UI)** (Master "이어가자"→"응 이어가줘"→"구현시작하자"→"마무리") — S3 프루닝 실 벽시계·유휴 안전 정착 + mcap↔ops 두 축 문서화(AskUserQuestion 2건) → S4 착수 실사(설정 페이지 placeholder만·fleet 보존 env 전용) → Master 결정(fleet 소유·시안 요청) → S4a 백엔드(`retention_config`·GET/PUT·Administrator 게이트) 실 바이너리 왕복 → 시안 회신 대조에서 Master 개입 3건(전역 페이지→되감기 바 톱니 다이얼로그) 발견 → S4b UI(`RetentionSettings.tsx`·RBAC 사다리·로케일) 실 스택 브라우저 왕복 → 마무리(R1 하베스트) | fleet(`timeline_index`·`recorder`·`retention_config`(신설)·`serve`·`wire`·`ws_auth`·`openapi`·`bin/serve`)·client(`RetentionSettings`(신설)·`RewindBar`·`FleetView`·`fleetOpsHistory`·`rbac`·`icons`·locales×3·e2e) / ADR-056·TASK-172·design-context·icon-map·state | ✅ **TASK-172 완주.** fleet serve 249·vitest 235·e2e 24/24·clippy/fmt/tsc/eslint/build 0. 실 바이너리(S4a)·실 스택 브라우저(S4b) 관통. 커밋 6(feat 3+docs 3). ⚠ 미푸시 다수(9/1 후) |
| **#167** | 2026-08-23 | **로봇 fault 축 B20** (Master "B20 시작하자" → "시안 먼저" → "시안 요청까지만·마무리") — 실사(Explore: B20=「배선 부재」, 타입 다 있고 호출자 0) → 설계노트+다이어그램 → **Master 결정(AskUserQuestion)**: 전선 둘 다(1-C)·상세 등급+복구성격(2-B)·발행자 conduit(3-A) → **ADR-054 Accepted** → 백엔드 6크레이트 관통 → 트레이서 `conduit_alarms` → 시안 요청(design-context.md) → 마무리 | probe-alarm(`alarm`·`manager`·`lib`)·계약 `state.rs`/`lib.rs`·fleet(`fleet_core`·`snapshot`·`wire`·`serve`·`runtime`·`server`·`Cargo`·`openapi.json`)·conduit(proto·`lib.rs`)·vda5050 `mapper.rs`·client `generatedFleet.ts` / ADR-054·설계노트·registry·design-context·state | ✅ **B20 백엔드 관통 (ADR-054).** `AlarmManager` 첫 실배선·**첫 AlarmCleared 발행자**. 검증 probe-alarm 28·fleet 236·workspace default 그린·openapi 재생성·clippy/fmt 0. 커밋 4(feat+docs×3, `[skip ci]`). **다음 = 프론트 상시 알람 패널 시안**(Master 수정 후 회신). ⚠ 실 코드 CI 미검증(9/1 후) |
| **#166** | 2026-08-23 | **TASK-160 B46-B(강제 종료 액션) + 이월 해소(실 hung 프로세스 브라우저 관통)** (Master "추천대로 A"→"승인(1)"→"이월 마저해서 없애자") — 실사(Explore 3층 맵) → 계획 → Master 승인(① 새 verb) → 백엔드(proto·probe-system `kill_matching`·agent `force_stop`·Solution `force-stop` 엔드포인트·개체 결속 거절·클라 버튼+다이얼로그) → 검증 → **실 드릴**(agent-serve+ping·재시작 생존→무응답→Playwright 브라우저 강제 종료→ping 실 kill→Stopped) → 마무리 | proto·probe-system(3파일)·agent(`supervise`·`control`)·solution(`auth`·`sw_operations`·tests 2)·client(`SwInstancesPanel`·`swPackageMeta`·`rbac`·locales×3) / TASK-160·state | ✅ **B46-B Done · 이월 없음.** 실 hung 프로세스 브라우저 관통 실측 완료. 검증 probe-system 35·agent 81·solution 107+15+authz 2·vitest 214·clippy/fmt/tsc/eslint 0. 커밋 3(`[skip ci]`) |
| **#165** | 2026-08-22 | **TASK-170 잔여(S3→S5) + TASK-160(B46)** (Master "TASK-170 잔여" → "S3→S5" → "TASK-160" → "마무리") — S3b substrate 결정(AskUserQuestion=SQLite) → S3b durable 어댑터 → S3 미션 재구성 substrate 결정(=명시 계약) → S3 관통(conduit 실 gRPC) → S5 실 프로세스 재시작 드릴(무도커 2프로세스) → ADR-051 Accepted → TASK-160 실사(세 슬라이스 이미 Done, 드리프트 정정) → B46 선택(A/B 분할) → B46-A(5번째 상태 「무응답」) 관통 → 마감 | TASK-170: `persist.rs`(SqlitePersist)·`fleet_core`·`runtime`·`serve`·conduit `lib.rs`/proto·port `state.rs`·vda5050 `mapper.rs`·`Cargo.toml`·`run-local-stack.ps1` / B46: `probe-system`(port·backend·stub)·agent(`supervise`·`control`·proto)·solution(0038·`agent_reporting`·`sw_instances`·lib)·client(`swPackageMeta`·locales) / ADR-051·TASK-170·TASK-160·registry·state·memory | ✅ **TASK-170 S0~S5 Done·ADR-051 Accepted · TASK-160 B46-A Done.** S5 배너 "restored 12 orders, 12 missions". 검증 fleet 191/serve 236·conduit 7·conduit_recovery 2·probe-system 33·agent 79·solution 107(실 DB)·vitest 214·clippy/fmt 0. 커밋 7(전부 `[skip ci]`). 메모리 1갱신(ms007). ⚠ 실 코드 CI 미검증(9/1 후)·B46-B 잔여 |
| **#164** | 2026-08-22 | **TASK-067 슬라이스 A+B** (Master 결정 A→B) — A: Fleet+Solution+order-sim 3 실 프로세스 mTLS+실DB 주문 왕복(`run-local-stack.ps1`) · B(ADR-053): conduit `MqttConduitAdapter`→fleet-serve(임베디드 rumqttd) + 신규 `conduit-robot` 실 프로세스 **작업 할당 왕복** + Fleet 재시작 동일 결과 | deploy/`run-local-stack.ps1`(신설)·fleet `Cargo.toml`/`bin/serve.rs`·conduit `Cargo.toml`/`lib.rs`/`bin/conduit-robot.rs`(신설)·ADR-053·TASK-067·state · 메모리 2 | ✅ **A+B Done.** 발견 F1(Windows ephemeral 포트 충돌)·F2(agent/signal mTLS 미강제). ⚠ Master 어휘 "배차"❌→작업 할당. conduit 7·clippy/fmt 0. 상세=session_2026-08-22_003 |
| **#163** | 2026-08-22 | **B2 = conduit MQTT+protobuf 전송 실배선 tracer + 앱-레벨 ack** (Master "B2 이어서"→"다음 진행") — 전송 B 확정(§D6)이 코드가 됐다. 착수 실사(워크스페이스 MQTT 전무·vda5050 no-MQTT 초안·conduit=gRPC) → 브리핑+슬라이스 질의(AskUserQuestion) → rumqttc/rumqttd 도입 → `to_pb_dispatch` 추출 → `MqttConduitAdapter`(연결방향 역전·subscribe→SubAck 동기) + `MqttConduitRobot` → tracer 2 → **이어서 앱-레벨 ack**(Master 질의 "MQTT 서버 별도 운영?"=rumqttd 내장 가능 답변 + "다음 진행"): DispatchAck.task_id 상관·ack 토픽·accept/reject 왕복·로봇 rejecting 훅 → **이어서 mTLS**(Master "mTLS"): probe-tls 재사용·`connect_mtls`/`serve_mtls`·rumqttc use-rustls-no-provider(ring)·rumqttd verify-client-cert·PKI 발급 tracer 2(왕복+무인증서 거부) → **이어서 오더 래퍼 전선**(Master "이어서 진행"): external_id TaskSpec+OrderManager.external_id_for_mission→pending_task_spec→conduit dispatch·tracer 2 단언 → **이어서 adapter I/O 전용 스레드**(Master "아이오 스레드 작은거까지 하고 마무리"): 런타임 소유 제거·단일 전용 I/O 스레드·connect try_subscribe_many+ready·dispatch try_publish·drop-guard 종료 → 검증 → 마무리 | conduit `src/lib.rs`·`proto/conduit.proto`·port `types.rs`·fleet `order_manager.rs`/`fleet_core.rs`/`task.rs`·워크스페이스/conduit `Cargo.toml` · 설계노트§8·TASK-171·state | ✅ **B2 5슬라이스 관통 (tracer+ack+mTLS+오더래퍼+I/O 스레드).** conduit **7**(gRPC 2+MQTT plaintext 3+mTLS 2)·fleet lib 190·serve 233·probe-tests 72(라이선스 tripwire green)·workspace green·clippy/fmt 0. **워크스페이스 최초 실 MQTT** · gRPC 동등 accept/reject · 전송보안 무인증서 거부 실증 · **§D2 ✗ 전량 conduit 커버** · **Phase 2 코어 닫힘**. ⚠ 잔여=실3프로세스(TASK-067) · 미푸시(`[skip ci]`, 40커밋) |
| **#162** | 2026-08-22 | **conduit Phase 0 심 착지** (Master `go`) — 설계노트 §8 Phase 0 3종: ① ADR-052(L0=교체가능 어댑터축·판정=Capability·`Grain` 분할·RecoveryPolicy 파생·스키마 공개·전송 유보·MVP=gRPC) · ② port 카탈로그 `Grain{Ability,Fidelity}`+상수 3(`full_fidelity_state`=Fidelity·`dag_execution`·`multi_robot_coupling`=Ability)+vda5050 `VDA5050_CEILING` · ③ `recovery_policy_for(&Capabilities)->RecoveryPolicy`(미호출 계약조각) | `types.rs`·vda5050 `lib.rs`·`persist.rs` / ADR-052(신설)·adr_registry·설계노트·state | ✅ **Phase 0 seam + Phase 1 tracer 착지.** Phase 0=축만 박음(계약조각). Phase 1(TASK-171 신설, Master go)=`probe-fleet-interface-conduit`(공개 `.proto`+tonic)·`ConduitAdapter`(FleetInterfacePort 형제)+`ConduitRobotServer`(loopback)·실 gRPC 왕복 tracer 2(크레이트 `executing_task`+fleet `conduit_recovery`)→삼각모순 실증 해소→**ADR-052 Accepted**. **이어서 Phase 2 매처 게이트 실효(Master 선택)**: `TaskDag::new` 비선형 DAG→`dag_execution` 자동 스탬프→기존 매처 VDA5050 로봇 거절(구조가 요구 선언·배선 0). 검증 fleet lib **189**·dag_gate 1·conduit 1·serve 230·clippy/fmt 0. ⚠ Phase 2 잔여(전송·dispatch 확장·recovery_policy_for 배선·MQTT·실3프로세스)=별도 `go` · ⚠ **pre-existing red 발견**: solution 마이그 0037 부재(내 무접촉) · 미푸시(`[skip ci]`) |
| **#161** | 2026-08-21 | **VDA5050 논의 → `conduit` 네이티브 프로토콜 설계 (탐색·코드 0)** — 삼각모순 정식화(로봇=truth·무영속복구·VDA5050⊂모델) → 네이티브 gRPC L0 어댑터 `conduit`(VDA5050=호환하한선 강등, conduit=완전충실도 상한선) → 판정=Capability·표시=라벨·충실도 분리 → Master 결정(스키마 공개·MVP=gRPC·프로덕션 전송 유보·이름 conduit) → Phase 0~1 승인 → 설계노트+계획 문서화 → 마무리 | `design_decisions_conduit_native_protocol.md`(신설) · project_state·my_state·state_archive(R1 #158 이관) · 세션로그 #161 | ✅ **논의 정리 완료·코드 0.** conduit 이름 확정 · Phase 0~1(심+MVP tracer) 승인, 코드 착수=별도 go 대기. ⚠ 프로덕션 전송 A/B=현장 토폴로지 사실 대기 |
| **#160** | 2026-08-21 | **A(order-sim 대조 뷰) + B(TASK-170 Fleet 재시작 복구)** — 브리핑 → A(백엔드 필드 이미 있음 → 프론트 반영, `inFlight` 버그 발견·수정) → B 착수 실사(Explore: 전 인메모리·epoch 신호·InitFleet 멱등) → **ADR-051**(Master 결정 D1 큐오더 둘다옵션·D2 로봇보고 rebind·D3 ADR+tracer) → S0 tracer → S1·S2 배선(vda5050 orderId 실매핑) → S3·S4(포트 seam+스텁) → **Master 2단 정정(미션-중심·표현력 비대칭)** → 구조체 실측 → 전파 문서 정정 → 마감 | A: `orderSimTypes.ts`·`OrderSimulationView.tsx`·locales×3·test·e2e / B: `persist.rs`(신설)·`fleet_core.rs`·`snapshot.rs`·`server.rs`·`runtime.rs`·`order_manager.rs`·`lib.rs`·vda5050 `mapper.rs`·`state.rs` / ADR-051·설계노트(신설)·TASK-170(신설)·registry·state | ✅ **A Done · B S0~S4 관통.** A: tsc/vitest 214/eslint/build. B: fleet lib 185·serve 228·vda5050 44·clippy/fmt/workspace 0. **premise 2회 오류 → Master 정정((미션+태스크)⊃VDA5050, 구조체 실측)**. 커밋 10(전부 `[skip ci]`). 메모리 1신설. ⚠ VDA5050 논의 이월·TASK-170 S3/S3b/S5·A E2E(TASK-067) |
| **#159** | 2026-08-21 | **TASK-066 오더 축 ③+④ → 종결** — 미푸시 21커밋 푸시 → registry 드리프트 실사(② 는 이미 Done) → **③-a**(deadline tracer, D1=기준정보→InitFleet) → **③-b**(오더 알람, ADR-050) → **④**(재시작 생존 관측 tracer, fleet epoch+고아 정리) → **TASK-066 종결**(이월 라우팅·TASK-170 신설) → 세션 마감 | proto×2·port·fleet(payload_deadlines 신규·order·order_manager·fleet_core·serve·runtime)·order-sim(lib·serve)·solution(0037·payloads·fleet_client) / ADR-050 · design note / registry·state·my_state·archive | ✅ **TASK-066 ①②③④ 관통 → Done.** fleet lib 223·order-sim 58·clippy/fmt 0·workspace check. 착수 실사가 세 번 범위 정정(②이미됨·③=deadline·④=재시작생존). 커밋 6(feat×3+docs×3). ⚠ DB 왕복·실 3프로세스 이월(도커 미기동, TASK-067) |
| **#158** | 2026-08-21 | **TASK-064 공식 종결 + 상태/메모리 정리(코드 0)** — VSCode Auto 모드/트랜스크립트 저장 질의 응대 → TASK-064 마무리(Instance 문서 #154 드리프트 정합화 + 이월 라우팅) → 채팅 트랜스크립트 57세션 삭제 → 자동 메모리 정리(35→34) → 세션 마감(R1 하베스트) | TASK-064.md·task_registry(TASK-067)·project_state·my_state·state_archive · memory 3건 | ✅ **TASK-064 Done 정합화 완료.** registry(SSOT)는 이미 Done, 드리프트는 Instance 뿐. 이월 → TASK-067/TASK-060 B11/TASK-150. 코드 0·커밋 docs. ⚠ 미푸시 다수(9/1 리셋 전) |
| **#157** | 2026-08-14 | **TASK-064 ④-d(콘솔 SW 업데이트 주문 다이얼로그 + 제출 브리지)** — 시안 수신(`DesignSync` 캔버스↔로컬 대조) → **착수 실사가 「다이얼로그만 없다」 정정**(브라우저는 `submit_order` gRPC 에 못 닿음 · B33·B27·B11) → 브리핑 → **Master 결정 2건**(브리지 Fleet HTTP 직결 · 한 슬라이스) + HTTPS/WSS 질의 실사 → 백엔드(`OrderSource::Console`·`process_order` 추출·`ServerCommand::SubmitOrder`·`POST /orders`) → 프론트(`OrderDialog`·`orderApi`·활성화·로케일 3종) → **실 브라우저 E2E**(solution-serve-test 기동·WS/releases/orders mock) → 테스트 버그 자가수정(`heading`→`dialog`) → 기록 | 백엔드 fleet(order·fleet_core·runtime·serve)+테스트3 / 프론트 `OrderDialog.tsx`·`orderApi.ts`(+test)·`OperationsPanel`·`FleetView`·locales / E2E `order-dialog.spec.ts` · 설계 §11 | ✅ **④-d Done → ④ 전부 완성.** 브리지가 `ws_router` 에 얹혀 TLS 상속, `process_order` 로 host-drain 과 한 벌 admit(#146). **실 브라우저 Chromium E2E 6/6.** fleet 165/207·vitest 211·vite build·clippy/fmt 0. ⚠ 실 3서버 왕복·per-robot 거부 이월. 커밋 3. 다음 = TASK-169/TASK-160 슬라이스2 |
| **#156** | 2026-08-14 | **TASK-064 ④-c-②-a(신호→설치) + ④-c-③(완료 loopback)** — 브리핑 → Master 방향(A) → ②-a 착수 실사(**설치 기계 `sw_operations` 에 이미 있다** · `FleetPrepared` 완성) → 범위(②-a 만) → 0036·`stage_and_install` 추출·`sw_update_installer` 워커 → 실제 DB 검증 → "이어가자" → ③ 착수 실사(**전용 포트 계획을 정정** — Solution 이 이미 Fleet 청중) → 기존 FleetService 에 RPC·Fleet 코어 `complete_software_update`·Solution 발신 → Fleet 코어 단위+실 DB 검증 → 기록 | ②-a: solution 0036·`sw_update_installer`·`sw_operations`·serve·lib·test / ③: proto·fleet(core·runtime·serve)·solution(fleet_client·installer) · 설계 §8·§9 | ✅ **②-a + ③ + ②-b Done — ④ 백엔드 축 관통.** 설치·완료 기계 재사용(#146) · ②-b 스킴을 `endpoint_for` 한 곳에 모아 하드코딩 `http://` 4곳 교체. **실사가 두 번 계획 정정**(③ 전용 포트→기존 채널 · ②-b "세 채널 평문"→loopback 이미 경화, 4곳만). **실 DB + Fleet 코어 단위 + probe-tls 스킴(도커)**: solution 107/109·fleet 162/serve·probe-tls 9·clippy·fmt 0·워크스페이스. ⚠ 실 mTLS·다중프로세스 미실시. 다음 = ④-d(시안) |
| **#155** | 2026-08-14 | **TASK-064 ④-b-②b(주차·hold) + ④-c-①(Fleet→Solution 신호)** — 브리핑 → 확장 교체(zxh404→drblury) → ②b 착수 실사 → **Master 결정 3건**(hold·전선노출·RouteNode만) → ②b 8레이어 구현 → ④-c 착수 설계(§7, 하위 슬라이싱) → **Master 결정 2건**(① tracer만·전용 포트) → ④-c-① 6레이어(proto·Solution 신규 포트·핸들러·코어 신호·런타임 채널·serve 클라) → 검증 → 기록 | ②b: proto·probe-world·포트·fleet·plugin·order-sim / ④-c-①: `fleet_signal.proto`·Solution(`fleet_signal`·serve·마이그레이션 0035)·fleet(fleet_core·runtime·bin/serve) · 설계 §6-5·§7 | ✅ **②b + ④-c-① Done.** ②b hold=후행 task(Master ⓑ). ④-c-① 새 방향(전용 포트·코어 방출·serve gRPC·Solution 기록/거절). fleet 161/serve 203·solution 107·clippy·fmt 0. ⚠ **④-c-① Solution 통합·실전송 미실행**(Docker 미기동, DB 게이트) — 코어 방출만 단위 통과. 다음 = ④-c-② |
| **#154** | 2026-08-12 | **TASK-064 ④-b-②a 배차 전 로봇 핀 기계 + `Move.robot` 소비처** — 브리핑 → 착수 실사(코드로 §6 검증: 핀은 `confirm_dispatch` 에서만·`begin_tick` partition 이 핀 작업을 떼어 준다) → Master 범위 결정(②a 선착수) → `RobotInput+serial`·`resolve_robot`·intake 선-바인딩·admit `UnknownRobot`·5곳 미러 → 테스트 3 → 검증 두 줄 → 기록 → 마무리 | fleet(fleet_core·order.rs·serve·runtime·server)·포트·proto·order-sim · 설계 §6-4 | ✅ **④-b-②a Done.** 배정 코드 무변경(기존 partition 존중). fleet 156/196·order-sim 55·신규 3·clippy·fmt 0. 커밋 2건(feat+docs, 미푸시). ⚠ **전선 미탑재**(ADR-021, 첫 생산자는 ②b) — 의도적 경계 명시. 다음 = ②b |
| **#153** | 2026-08-12 | **TASK-064 ④-b-① 작업양식 펼치기(엔드투엔드) + 이름·사전 확정** — 브리핑 → VSCode 확장 → ④-b 실사(**InitFleet 미인계 발견**) → Master 승인(끝까지 관통) → 전 레이어 배선 + `SubmitOrder` 전선(D6) → 검증 → 이름 확정(`service_point`/`muster_point`) + 도메인 사전 → ④-b-② 착수 실사(**배차 전 핀 미구현**) → 마무리 | proto·포트·fleet(`template.rs` 신설)·serve·Solution·order-sim · 도메인 사전 · 설계 §5·§6 · `.vscode/extensions.json` | ✅ **④-b-① Done.** 신규 테스트 13, 전 게이트 그린(fleet 153/193·solution 107·order-sim 55·clippy·fmt 0). 커밋 **5건 푸시**. ⚠ 다중프로세스 실기동·Solution skeleton target 형식화 이월. **⚠ 착수 실사: 「배차 전 로봇 핀」 미구현** → ④-b-②는 새 기계 슬라이스 |
| **#152** | 2026-08-11 | **메타/회고 세션 — `.cowork` 데이터 분석 리포트 2종(KO/EN)** — 브리핑 → 결함 회고(세션로그 #001~#151 → 8 서브에이전트 병렬 추출 → 파이썬 집계) → **오보고 축 추가**(Master 제안) → 주석 증가(762커밋 `git cat-file`) → 영문판 → 마무리 | `.cowork/06_evolution/ai_defect_retrospective_2026-08-11{,_en}.{md,html}` · `code_comment_growth_2026-08-11{,_en}.{md,html}` (8파일) | ✅ **TASK 진행 0.** 결함 **184건**(마스터개입 66% · 오보고 33/18% · 최다원인 C1+C2 40%) · 주석 1,620→**29,545**(비율 ~20% 안정). ⚠ **내 오보고 1건 자수·정정**(표본 85→66). 다음 시작점 불변 = ④-b |
| **#150** | 2026-08-10 | **TASK-166 ③④ 완주 + 정정 3건** — 브리핑 → 승인 → 계획(그림 4장) → **Master 질의 2건이 설계를 고쳤다**(차단기는 VDA5050 이 아니고 저자가 다르다 → 이월 · 운반물 R1~R4 → TASK-169) → ③ 표면 → 시안 회신 발견(사본이 뒤처져 있었다) → **④ 가 ③ 의 접힘을 되돌렸다** → 색 규범 조사 → 브라우저 실측 | `safetyState` 수용 · 로스터 두 축 · `docs/hmi/` 신설 · KB #56~58 | ✅ **Done.** 실AGV 비상정지가 처음으로 원장에 도달한다. ⚠ `serve` 피처가 **#148 이후 2주 파손**이었다(기본 피처 밖 = 검사 밖) |
| **#145** | 2026-08-08~09 | **TASK-160 슬라이스 0 + 시안 왕복 8건** — 브리핑 → Master 지시(시안부터) → 캔버스 정본 대조(**사본이 2세션 뒤처져 있었다**) → 계획 재수립 → Master 교정 2건(조직 상속 · 배포 대상 집합화, **둘 다 내 오류**) → 슬라이스 0 구현 → 시안 왕복(대상 기계 → 분류 · 기동/정지 상태축 · 강제 종료 · 승인 폼) → 마감 | 마이그레이션 **0031·0032** · `entities/sw_releases`(신설)·`sw_packages`(재작성)·`sw_instances`·`agent_discovery`·`release_delivery`·`test_support` · 클라 `SwPackagesView`·`SwPackageUploadDialog`·로케일 3종·E2E · `TASK-160.md`(신설) · `design-context.md`(재동기화 + 요청 8건) | ✅ **시안이 그리다가 없던 축을 찾아냈고 그것이 화면보다 도메인을 먼저 움직였다.** 검증 = solution **195** · agent **72+13** · clippy/fmt/tsc/eslint 0 · vitest **197**. 커밋 **9건 푸시**. ⚠ `SUM(bigint)`=numeric · backfill 실데이터 미검증을 **실행이 잡았다**. 이월 **B45·B46** 신설 |
| **#144** | 2026-08-08 | **ADR-048 Accepted + TASK-064 슬라이스 ③ 관통(a+b) + TASK-149 + TASK-065 결속** — 브리핑 → Master 승인(승격 + 착수) → ③ 착수 설계(구조 그림·결정 6건) → ③-a 전송 국면 + 서명 도구 → Master 질의 2건(발견 응답 · 어디에 무슨 용도) → Master 결정(zip · 매니페스트를 릴리즈 안에) → ③-b 설치 국면 + 결속 → 실기동 → B44 정련 → 마감 | `proto/agent.proto`(+`ReleaseDeliveryService`·`SafetyBasis`·`instance_config`) · Solution `release_delivery`·`bin/sign_package`·마이그레이션 **0030** · agent `trust`/`store`/`stage`/`manifest`/`install`/`peers/book` · 시험 2스위트 · ADR-048(Accepted + **Amendment 1**) · KB #51~#55 | ✅ **원격 손이 실제로 손이 됐다.** 서명 → 업로드 → Stage → Install → 뜨고 `Alive` → 업데이트가 **도는 프로세스에 안전 질의**. **실수가 진짜 롤백을 보여 줬다**(잘못 빌드한 order-sim). 검증 = agent **72+13** · solution **193** · clippy 0(워크스페이스 + serve 엣지 4) · fmt 0 · tsc 0. 커밋 **11건 푸시**. ⚠ 이름 3곳 일치가 후속 후보 |
| **#143** | 2026-08-08 | **TASK-064 슬라이스 ② 완주(a+b) — 아래 축 계약 + 헬스 축** | `managed_sw.proto` 신설 · agent `peers`·`supervise`·`health`·`reporting` · order-sim `managed` · Solution 인바운드 gRPC 47420 | ✅ **거부권이 실물이 됐다** — `Control(Stop)` 이 `QuerySafety` 를 먼저 묻고 거부를 존중한다. 실행이 결함 2건(정지가 자리를 비움 · **자기가 안 띄운 것에 `accepted`**)과 **`fleet-serve` 3일 파손**을 잡았다. TASK-065 신설 + 개체 결속 3건 확정(Master 위임). 실기동 4프로세스로 원장까지 관통 |
| **#142** | 2026-08-08 | **agent 정의 정렬 + ADR-048 + 권한 사다리 정리 + TASK-064 슬라이스 ① 완주** — 브리핑 → 승인 → 구조 그림 → **Master 질의(agent 를 어떻게 이해하나)** → 답변 5건으로 설계 이동 → 물리 키 정정 → **권한 정리 지시** → ADR-048 → Mermaid 뷰어 지적 → ①-a → ①-b → 마감 | `proto/agent.proto`(재작성) · `servers/agent`(신설) · `entities/agent_discovery.rs`(신설) · `auth.rs`+`rbac.ts`(사다리) · `adrs/ADR-048_*.md`(신설) · ADR-046/047 정정 · `ui_spec` §7.1 · `tasks/TASK-064.md`(신설) · `communication_convention` · `.vscode/extensions.json` | **Done.** solution **184** · agent **12** · vitest **197** · probe-tests **66**(라이선스 2/2) · clippy 0 · fmt 0 · **실기동**(udp/47411·tcp/47412·udp/5353 바인드) · mDNS 왕복 **5회 연속**. **내 모델이 좁았다**(원격 손 ⊂ 코디네이터) · **권한 사다리가 코드에 없어 두 곳이 뒤집혀 있었다** · ADR-047 한 줄이 실측으로 뒤집힘. 커밋 **11건 푸시**. ⚠ mDNS 크로스 OS 미확인 |
| **#141** | 2026-08-06 | **종속성 지도 재개정(거버넌스) + ADR-046 + 전체 재스케줄링** — 브리핑 → Master 지시(걷기 전에 거버넌스) → 지도 초안 + 실사 4건 → Master 결정 가·나·다 + 보강 2건 → 체크리스트 개정 → **워크스루 보류 지시** → ADR-046 → 원장 전수 재스케줄링 | `master_walkthrough_checklist.md` · `adrs/ADR-046_*.md`(신설) · `adr_registry` · `task_registry`(159~165 신설 + 064/065 갱신) · `milestone_registry`(MS-005·006·007·008) · `work_status_snapshot`(§1·§5·§6.1) · `project_state` · `my_state` | **진행 중.** 코드 변경 0(설계·문서 세션). 지도 실사가 **두 자리를 뒤집었다**(레이아웃은 이미 솔루션 안 · `sw_packages` 는 실은 릴리즈). Master 두 줄이 목적을 바꿨다 — **원격 운영**이 목적이고 **설치는 사람**. #140 「조직 상속」 폐기. **이월 원장 실종 발견**(B40·B41 이 어디에도 없었다) |
| ~~#138~~ | ~~2026-08-05~~ | ~~**#137 잔여 종결 + 아이콘 체계 단일화 + 라이선스 결정 + 채널 전환**~~ — 브리핑 → Master 지시 0번(잔여) → 아이콘 변형 통일 위임 → 라이선스 논의 → 디자인 회신 반영 → 마무리 | 시안 11/11 · `icons.ts` 배럴 · 대응표 19항 · ADR-045 · CI 정책 · `design-context.md` | **Done.** 배럴 밖 직접 임포트 **0건** · 글리프 12건 교체가 한 커밋 · 「가상 로봇」=`Navigation`(채움, 맵 마커와 동일 도형) · **ADR-045 Accepted**(AGPL+상용 이중 · 두 리포, 실행 1.0.0) · **CI 소진 실측**(759=실측분, 청구 ~2,031) · tsc 0 · lint 0 · vitest **195** · 육안 확인 · 커밋 24건 · 미푸시 0. ⚠ E2E 68 미실행(아이콘 변형만) |
| **#137** | 2026-08-05 | **한국어 어휘 관통 + 시뮬레이션 라벨 확정** — 사이드바 라벨 하나에서 시작해 화면 문자열 축 전체로 | 화면 문자열 · 캐노니컬 · 소스 주석 · E2E spec | **Done.** 페이로드→운반물 · 장비→설비 · SW 패키지→소프트웨어 · SideNav = 가상 오더/로봇/환경(**접힘 시 라벨이 혼자 서야 한다**가 근거). 식별자·라우트·권한 키·i18n 키 **0건** 변경. B11 stale 정정 · B24 완결 · ia_map 파킹(#084~) 해소. tsc 0 · vitest 195 · **E2E 68/68** · 커밋 14건 |

### my_state — 다음 시작점 (#195 이하 원문)

〔이전〕 **#195 진행 중 → 다음 = 디자인 회신 반입(3차 A · B · C + §🎨 #194 한 판) → TASK-180 S7~S13 · TASK-178 S0 ① · TASK-175 S1.** S1~S6 Done(cd85f4a9). 회신 전이면 TASK-178 S1. 상세 = project_state §다음 시작점.
〔이전〕 **#194 마감 → 다음 세션(#195) = TASK-178 S0 ①(시안 회신 뒤 · 포트 = 개체 소유 · 오버레이 다섯 `enabled`) 또는 S1 솔루션 1페이지(① 과 독립).** ② ③ Done. 실시간 `enabled` = TASK-179(Planned). 로컬 = docker `probe-postgres` up · `solution-serve-test` 종료. 상세 = project_state §다음 시작점.
〔이전〕 **#193 마감 → 다음 세션(#194) = TASK-178 솔루션 1페이지 + 레이아웃 편집기 개편(S0 서버 → S1 → S2).** TASK-177 Done(#193 · S1 + S2). 시안 괴리 5 = 일괄 시안 정리 회차(TASK-177.md §남은 것 · 인계).
〔이전〕 **#193 S1 → 다음 = TASK-177 S2 넷 화면 정합(규약 인라인 속성 · 작업지시서 셸 이관 + 토글 · 작업양식 카드 편집 · 배경 `VersionTab` 이관 · 안내 드로어 절 · v1 꼬리말 · e2e) → TASK-178.** S1 Done(#193 · 규약 첫 소비자). 인계 = TASK-177.md §S1 에서 S2 로 넘기는 것.
〔이전〕 **#192 → 다음 = TASK-177 S1 화면 공통 조각(`VersionTab` · `EditToggleBar` · 카드 탭 둘) → S2 넷 화면 → TASK-178.** S0 Done(0053). 시안 동기화는 TASK-178 까지 손에 있는 판으로 끝내고 그 뒤 코드 = SSOT(디자인은 새 화면 형태 · 마스터 요청 · 전역 변경 3조건만 — #192 의견). 상세 = project_state §다음 시작점.
〔이전 #189 · #188 · #186 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#194 마무리 하베스트 이관분` (R1 — 최근 3세션 = #194·#193·#192)〕
〔이전〕 **#185 → 다음 = ADR-063 구현 서버부터**(`protocols` 조직 소유·버전·시드 6·CRUD·openapi → 통일 규격 목록 계약[페이지네이션·검색·제조사 필터] → `direct_comm` → `protocol_pins` → 화면). 라벨 = 「이재」·「적재」. 시안 최신 = #185 수신분.
〔이전〕 #184 → 다음 = ① 디자인 회신 반입(재요청 4건 · 통일 규격 10장 · 적재 프리셋) → ② ADR-063 구현 서버부터(`protocols` 시드 6 · `direct_comm` · `protocol_pins`) → ③ 기준정보 화면 통일 → ④ ADR-060 후속 조각.** 〔#183〕 클라이언트 전수 코드리뷰 + 4건 수정(5a654063) 완료. 다음 순서는 디자인 회신 반입 후 ADR-063 서버 구현 유지. 〔#171 원문〕 **#171 = Master 지시 대기.** TASK-172 완주(#170 — S3 프루닝 정착 + S4 보존 설정 a 백엔드·b UI). 후속 후보: ⓐ **S2b 교차 run 벽시계 정밀도**(fleet 재시작 시 sim 리셋으로 오늘 목록 시간 표시가 어긋남) · ⓑ 알람 `Platform` 원천(agent OS 자원 임계 판정 → host-health 샘플에 얹기, ADR-055 보류분) · ⓒ 통신두절/고아주문 Control 승격 · ⓓ **TASK-169 운반물 보유 잠금**(설계 ADR-035) · ⓔ 경화 F1(포트 전역 이전)·F2(agent/signal mTLS)·브로커 인증/ACL · ⓕ 미푸시 대량(9/1 CI 리셋 후 feat 커밋 CI). 이하 이전 후보 유지 ↓

**(#161 이전 후보) Master 지시 대기 + VDA5050 논의(Master 이월) 먼저 꺼내기.** 후보: ⓐ **TASK-170 S3**(미션 재구성=로봇 보고에 진행도 실어 실행 코어 복구) · S3b(durable 어댑터 file/SQLite/Redis + serve-bin restore) · S5(실3프로세스 TASK-067) · ⓑ 로봇 fault 축 B20(알람 계약 모양+`AlarmManager`) · ⓒ TASK-169 운반물 보유 잠금 · ⓓ 도커 DB 왕복 게이트(TASK-067). (#160 이 A 대조 뷰 Done + B TASK-170 S0~S4 관통.) ⚠ **VDA5050 논의**: 표현력 비대칭 실측(ADR-051 §D2)이 배경 가능성 — 브리핑에서 AI 가 먼저 꺼낼 것.

- **A = TASK-169** 운반물 보유 잠금(설계 ADR-035, 판정·게이트·푸는 자리 함께) · **B = TASK-160 슬라이스 2** SW 3영역 화면 3탭(슬라이스 1 REST 는 8/9 완, 시안 반영 확인 → 화면).

⚠ 이월: `muster_point`(비상 대피) · `Zone.service_point`(RouteNode 만 함) · **실제 mTLS·다중프로세스 실기동**
(주문 하나로 로봇이 나갔다 실제로 돌아오는 3서버 왕복 + 인증서 — ②-a 설치 붙기·③ 코어 완료·②-b 스킴 결정까지 실증) ·
로봇 첫 설치 자동화(현재 계열 미보유=거절, 사람 판정 TASK-065) · loopback 발신 실패 자동 재시도.

**✅ DB 통합 테스트 실행 경로 확인(#156)** — 도커 Desktop 기동 → `docker compose -f deploy/docker-compose.yml
up -d postgres` → `probe_solution_test` DB 생성 → `TEST_DATABASE_URL=... PROBE_REQUIRE_DB=1 cargo test`.
②b·④-c-① 이 「Docker 미기동」으로 못 돌린 DB 게이트가 이 경로로 열린다.

⚠ **검증은 두 줄** + 통합은 DB 를 붙여야 돈다 · ⚠ **총계 전에 파일별로 쪼갠다**(#151).
⚠ **설계 서사가 약속한 배선은 실사로 확인**(#153 — 메모리 `declared-is-not-effective`; ②b 도 hold·④-c
경계를 세 곳에 명시했다).

### my_state — 최근 결정/작업 메모 (원문 불릿)

- **#194 (2026-09-08)**: **Master 결정 5** — ① 접점 노드는 필수 아님(게이트가 거름) ② 오버레이 객체 전부 `enabled`(낱말 조사: `enabled`=설정 / `active`=관측 / `state`=상태기계 · 컬렉션 = 정확히 다섯) ③ 「명확하게 설비 소유」(ADR-066 결정 4 대체 — 이전 결정은 타입 중심 논의에서 개체 층을 안 본 것) ④ 오버라이드 층 「동의」 + 재승격 유지 · 매니저 · 발행된 오더 못 막음 ⑤ 로봇도 대상 — 정비 = 가용 안(분모 10) / `enabled=false` = 비가용(분모 9). **교훈 3**: ⓐ 번복 비용은 코드 0 일 때 문서 몇 줄 — 실사 · Plan 을 먼저 놓는 이유 ⓑ ADR 급 결정은 Sage 좌석(다른 모델 서브에이전트) 반론 절차 제안(F-07 선례) ⓒ 로케일 JSON 은 재직렬화 말고 텍스트 치환 · perl 리터럴은 `use utf8`.
- **#187 (2026-09-05)**: **Master 결정 3** — 「ⓓⓔ 지금, ⓕ 대기」(화면 정합 기준) · 「권고대로」(배경 버전 핀 신설 → 월드팩 정렬은 후속 ADR · ②③⑤⑥ 한 TASK) · **배경 에디터 범위 = 벡터 편집 + 원점·스케일·회전 보정(보간) + 타일 재생성**(ADR-064). AI 판단(검수 대기) = 버전 안내 n 은 `/pins` 의 「초안 아님 ∧ head」 · RF 통신 ID 누락 = 경고 · `referenced_by_count` 합계 유지 · `comm_id` 는 설비 삭제 시 보존 · 인라인 저장 = `updated_at` 대조 + If-Match · 월드팩 셀렉트 잔류 · 조직 필수 = 화면만 · 없는 사용자명 로그인 실패 미기록.
- **#186 (2026-09-05)**: **ADR-003 Amendment 1** — TimescaleDB 는 관제 인스턴스 1:1 전용, 솔루션 RDB 와 분리(Master: "관제는 수평 확장 서비스") · 서비스는 소비자 도래 시. **CI 예산** — 9월 1,683/2,000 소진(내 슬라이스별 푸시 3회) → 9/21 풀런 1회, 그전 `[skip ci]`. **디자인** — 요청은 작업 중에 꺼낼 것(이번엔 끝나고 물어서 나옴) · 회신: 저작 = 상세 카드 · 초안 핀 = 점선 칩 · 오버라이드 = 예외만. **다음 세션 = Master 시안 손질 먼저**(편집기 오버레이 탭).
- **#185 (2026-09-05)**: **디자인 회신 17파일 반입 + 라벨 결정.** ① 반입 절차 재확인 = Master URL 1개(`outbox/urls.md`)→표 파싱→`curl` 제자리·`outbox` 미생성·회신 블록은 "첨부 위치" 앵커로 삽입. ② 디자인이 시안 버그를 스스로 찾았다(AppShell `wired` 누락). ③ **Master 결정: 표준 템플릿 라벨 「이재」·「적재」** — 계약이 E84 신호를 걷어냈으니 이름도 따라간다. ④ **#184 는 Gemini 신모델 실험 세션**이었고 git 처리가 서툴러 `.git/index` 0바이트 잔재 — 다른 모델 세션 뒤 첫 브리핑은 git 실태(인덱스·미푸시)부터 실측.
- **#182 (2026-09-03)**: **ADR-062 — 설비는 타입/개체/배치 세 층. 기준정보(타입·개체)는 AppShell 만, 편집기는 배치만**(Master "여러 조건 고민 말고 원칙으로"). #146 "모델 층 없음" 대체(트리거 발동). 솔루션 설비 배정 단계 없음(배치=배정) · 편집기 개체 속성 읽기 전용(형상관리 경계 = 오버레이+월드팩) · 로봇은 대상 아님(B56). TASK-173 S1·S2·S3 같은 세션 완주.
- **#164-B (2026-08-22)**: **TASK-067 슬라이스 B = conduit MQTT 로봇 실배선 (Master 결정: 브로커 Fleet 내장, ADR-053).** `rumqttd`+conduit 를 fleet `serve` 정규 dep 승격 → `start_conduit_broker`(임베디드 rumqttd 스레드)+`wire_conduit_robots`(StubAdapter seam)+`FLEET_STUB_ROBOTS`. 신규 `conduit-robot` bin(실 아웃오브프로세스 로봇). **실증**: 작업 할당 왕복(cmd/ack/state 3토픽·mission fidelity) + **Fleet 재시작→동일 결과**(로봇 끈질긴 재연결·ConnAck 재구독·retained 재announce). **교훈 3건**: ① **교착="들어본 로봇만 스케줄"** — fleet `available`=로봇 보고 스냅샷(`robot_states()`→`is_available()`), conduit 로봇이 무보고면 영영 안 받음 → 초기 idle 보고+retained 로 해소. ② **retained 가 순서를 흡수** — 로봇·fleet 어댑터 중 누가 먼저 붙든 나중 구독자가 last-known 받음(비-retain 이면 초기 상태 유실). ③ **Master 어휘 "배차"❌→"작업 할당"**(우리는 로봇 관리이지 車 할당, 여러 번 지적 → 메모리 `avoid-baecha-use-task-assignment` 신설). mid-task 영속 복구=TASK-170. 검증 conduit 7·clippy/fmt 0.
- **#164 (2026-08-22)**: **TASK-067 슬라이스 A = 기존 3서버 실기동 왕복 (Master 결정 A).** conduit Phase 2 코어(#163) 후 유일 잔여. Fleet+Solution+order-sim 3개 출하 바이너리 mTLS+실DB 실기동 → 주문 order-sim(클라 인증서)→mTLS gRPC→Fleet admit→미션→스텁 로봇→**OrderCompleted** 왕복(Fleet Redis 스트림 실증). 오케스트레이션 = `deploy/run-local-stack.ps1`(스크립트로 launch→왕복→`-Stop` 재검증). **교훈/발견 3건**: ① **config 가 코드보다 먼저 막는다**(#162 예고 확인) — 코드 0, 전부 env/인증서/포트. ② **F1 = Windows ephemeral 포트 충돌 실재 재현**(메모리 `windows-ephemeral-port-collision` 신설) — probe 51061/51071/51081/51091 이 49152–65535 안, 아웃바운드 연결이 source 포트로 훔쳐 리스너 bind `WSAEADDRINUSE`; 완화=order-sim 41071~, 후속=전역 이전 Master 결정. ③ **F2 = Solution agent/fleet-signal 표면 mTLS 미강제**(`PROBE_TLS_CLIENT_CA` 미설정 경고) — 경화 후속. TASK-067 문서 신설. 잔여 = 슬라이스 B(conduit MQTT 로봇 fleet-serve 배선 + 브로커 배치 ADR) · Solution-주도 SyncSimulation · 경화 F1/F2.
- **#163 (2026-08-22)**: **B2 = conduit MQTT+protobuf 전송 실배선 (한 세션 5슬라이스).** transport tracer(방향 역전 robot→broker)→앱-레벨 ack(task_id 상관)→mTLS(probe-tls 재사용)→오더 래퍼 전선(external_id → §D2 ✗ 전량)→adapter I/O 전용 스레드(프로덕션화). **교훈 4건**: ① **외부 라이브러리 함정은 캐시 소스로 실측** — rumqttc `use-rustls`=aws-lc 강제(→`use-rustls-no-provider`)·rumqttd `verify-client-cert` 꺼지면 mTLS 무집행·config 구조체 Default 유무를 등록 소스 대조로 확인(추론 X). → 메모리 `mqtt-conduit-rumqtt-gotchas` 신설. ② **`verify-by-running` 이 무집행을 잡았다** — mTLS 무인증서 거부 테스트가 처음 실패 → rumqttd feature 누락 발견(테스트 없었으면 "mTLS 켰다"고 오보고). ③ **§D2 갭은 이미 절반 채워져 있었다** — plan_missions 가 미션 source 에 내부 order_id 는 넣지만 external_id(상위 정체)는 OrderManager 에만 → 역방향 조회로 태그. ④ **tracer 패턴 → 프로덕션 배선은 마지막에** — 어댑터 자체 런타임 block_on 을 전용 I/O 스레드로(fleet tick 무블로킹). 검증 conduit 7·fleet lib 190·serve 233·probe-tests 72·workspace green. 커밋 10(feat 5+docs 5·전부 `[skip ci]`). ⚠ 잔여=실3프로세스 TASK-067.
- **#158 (2026-08-21)**: **TASK-064 공식 종결 + 상태/메모리 정리(코드 0).** Instance 문서가 #154(④-b-②a)에서 멈춘 드리프트를 정합화(헤더 Done·슬라이스표 ④-a/b/c/d·§슬라이스 ④ 실행기록·§종결 이월 라우팅). **이월 라우팅**: 실 3서버 실기동+크로스 OS+`.github/` → TASK-067 · OrderDialog 3탭·per-robot 거부 → TASK-060 B11 · 이름 일치/설치시점 검사 → TASK-150 · `muster_point` → 도래 시. **원칙**: registry(SSOT)·project_state 는 이미 Done 이라 드리프트는 Instance 뿐 · **R2 churn 금지**로 활성표 행 유지 · 상세는 중복 안 하고 포인터(설계 §5~§11·세션로그). **부수(housekeeping)**: 이전 채팅 트랜스크립트 57세션 삭제(현재+`memory/` 보존, 218M→1.1M) · 자동 메모리 정리(35→34: ms007·map-engine 트림 · ci-was-red 삭제 — CLAUDE.md CI 정책이 덮음). 커밋 = docs(TASK-064 close) + 마감 docs.
- **#159 (2026-08-21)**: **TASK-066 ③(deadline+알람) + ④(관측 tracer) 관통 → TASK-066 종결.** **교훈/규율 4건**: ① **한 줄 슬라이스 이름이 실체와 어긋난다 — 착수 실사가 세 번 갈랐다**(메모리 `declared-is-not-effective` 확장): registry 는 TASK-066 ②를 ①로 적어 뒀고("발행 모드 B 확산"은 이미 배선됨) · ③의 진짜 다음은 deadline · **④ "재연결 동기화"의 실체는 "플릿 재시작 생존"**이었다(스트림 재연결은 이미 됨). **코드 실측이 매번 범위를 정정** → tracer 로 좁혀 Master 승인 후 착수. ② **선례 미러가 새 방향을 없앤다**: ③-a 는 InitFleet 기준정보 배선(TemplateRegistry)·`Failed` 전이·`intake_cancellations` sweep 를 그대로 복제 — 15파일이지만 새 구조 0. ③ **판정은 이산/상시로 갈린다**(ADR-050): 오더 실패=이산 사실→이벤트(`AlarmRaised`) · 로봇 fault=상시 조건→`AlarmManager`. B20 은 「발행자 부재」가 아니라 「배선 부재」였다(기계·이벤트·표시 레인 다 있고 발행자만 0). ④ **관측이 먼저다**: ④ tracer 는 고치지 않고 **드러낸다** — fleet epoch 헤더로 재시작을 식별해 order-sim 이 고아를 대조에 표시(지속·복구는 TASK-170·ADR 후보로 이월). **종결**: 계획 4슬라이스 관통, 이월을 소유 Task 로 라우팅(TASK-170 신설 · TASK-067 · TASK-060 · TASK-169 · 로봇축 B20). ADR-050 신설. 검증 fleet lib 223·order-sim 58·clippy/fmt 0. ⚠ **도커 미기동으로 DB 왕복·실 3프로세스 미실행**(TASK-067 게이트). 미푸시 21커밋 푸시. 커밋 = feat(③-a)+docs + feat(③-b)+docs + feat(④)+docs.
- **#143 (2026-08-08)**: **TASK-064 슬라이스 ② 완주(a+b) — 커밋 9건.** **교훈 4건**: ① **없음에는 두 종류가 있다** — `peer_port=0`(선언된 부재)은 진행해도 되지만 첫 설치의 미도달에 같은 규칙을 쓰면 안전 정보 0으로 설치가 나간다(KB #48) ② **결정이 닫혔는데 「열려 있다」고 적어 둔 자리가 안 닫히면 다음 세션이 이미 있는 답을 다시 묻는다** — ADR-046 트리거가 8커밋 동안 두 곳에서 열린 채였다(KB #49) ③ **feature 뒤의 코드는 `--workspace` 가 안 본다** — `fleet-serve` 가 하드 컴파일 에러로 3일 죽어 있었고 CI 의 server-edges 목록에 agent 크레이트가 아예 없었다(KB #50) ④ **시험 7건 그린인데 실기동에서만 나온 결함** — 자기가 안 띄운 프로세스에 정지를 받으면 아무 일도 안 하고 `accepted` 를 답했다. 시험이 만든 세계에는 그 조합이 없었다. **Master 질의가 TASK-065 를 열었다** — 첫 설치가 하나하나인 이유는 번호 입력이 아니라 **안전**이다(관제도 아래 축도 그 시점엔 없다).
- **#141 (2026-08-06)**: **거버넌스 개정 + ADR-046·047 + TASK-159·161 완주 + 기준정보 시안 프롬프트 — 커밋 12건.** **교훈 5건**: ① **애매한 문장은 본문에서 열어 둔다** — *"인스턴스 설치 = 사람"* 을 두 해석 모두 결정으로 적고 각주에 안전판을 뒀는데, 계약은 본문에 있고 읽는 쪽은 본문을 읽는다. 절반이 근거 없는 결정이었다. ② **「선언 ≠ 실물」은 결함 프레임이 아니다**(Master 반복 지적) — 드리프트 / 회귀 / **의도된 선언**으로 갈린다. 셋째는 손대면 안 되고, YAGNI 로 자르면 나중에 못 만들거나 잊는다. ③ **그 사고를 내가 냈다** — #139 마감 R1 하베스트가 이월 백로그 표를 통째로 가져갔고, 첫 진단마저 틀렸다(항목은 처음부터 있었다). 깃 복원 + R1 보호 문구. ④ **낡은 규칙으로 재집계하면 두 번째 오류** — 「해소」 13행 중 7행이 부분이라 순진한 재집계는 대기 7건을 지웠을 것. ⑤ **구조 그림은 대화에 두면 사라진다** — 흐름/결정/스키마로 자리를 갈랐다. **부수**: 「1층 승격」이 기존 「승격」 셋과 겹쳐 **「계열 실체화」**로 개명 · authz 스윕이 **인가 대신 역직렬화를 재고 있었다**(`{}` 본문이 게이트 앞에서 422).
- **#135 (2026-08-05)**: **TASK-158 완주 — ADR-043 Accepted, 커밋 9건.** **교훈 4건**: ① **스케일 가정은 계약의 판정 기준이 된다** — "300대" 한 마디가 도메인(스케일 프리)과 그 아래층(인테이크 상수·프레임 계약)을 갈랐고, 하드코딩 200 이 로봇 수보다 작은 가드라는 것은 상수의 주석이 스스로 경고한 실패 모드였다. ② **편집이 런타임에 닿으면 재현성이 시간축을 얻는다** — "같은 시드·같은 예약"의 예약이 시점 함수가 되므로, 적용 시점 규칙(다음 발행 판정부터)과 발행 저널의 유효 해시 기록이 계약에 들어가야 BR-004 가 산다. ③ **레이트를 기동 변수에 캡처하면 sync 가 닿지 않는다** — 루프 배율·주입 다이얼이 시작값을 붙들고 있었고, 런타임 값으로 옮겨야 "다음 폴부터"가 성립한다. ④ **새 env 하나가 기존 표면의 계약을 바꿀 수 있다** — `PROBE_TLS_CLIENT_CA` 를 order-sim 에 주자 기존 `/state` HTTP 까지 클라 인증서를 요구했다(콘솔은 제시 불가). 게이트 전량 그린에서 실기동만 잡는 클래스 — fleet WS 가 같은 이유로 client_ca 를 벗겨내는 선례가 이미 리포에 있었다. **부수**: authz_sweep 인벤토리가 미등재 신규 라우트 8건을 잡아 세웠다(#101 가드의 설계대로 첫 발화).
- **#134 (2026-08-04~05)**: **TASK-157 되감기 재생기 완주 — ADR-042 Accepted, 커밋 8건.** **교훈 4건**: ① **전달 순서가 내용만큼 중요하다** — 곁가지(다이어트) 실사부터 꺼냈다가 Master 지적 3연속. 설계 작업의 첫 출력은 **구조 그림**(컴포넌트·시퀀스·선례 대응)이고, 실사 발견·범위 질문은 그 그림 위에서 말한다(메모리 `structure-before-details`). ② **진단은 상수와 대조하라** — 실측 220건 = `MAX_LIVE_ORDERS`(200) + `TERMINAL_ORDER_RETENTION`(20). 구성 숫자가 상수 합과 일치하면 그 상수들이 진단이다 — 계획서 3문서(조사·ADR·TASK)가 같은 오판독을 복제하고 있었고, 코드를 연 실사가 정정했다. ③ **라이브러리의 Drop 을 확인하라** — `mcap::Writer::drop` 이 `finish()` 를 불러 "drop = 크래시" 시뮬레이션이 성립하지 않았고, 진짜 크래시 형상(풋터 없음)은 읽기가 **Err** 를 내므로 Err 를 죽은 파일로 읽으면 입양분이 재생에서 빠진다(선형 폴백). ④ **소비자가 이주하기 전에 계약을 자르지 않는다** — 구 `/rewind` 대체·MAXLEN 축소를 ②에서 하라는 계획을 ③(클라 이주와 동시)으로 미뤘다 — 인터림 UX 후퇴 없이 같은 결과. **부수**: 실측 함정 2건(vite 는 5173 점유 시 조용히 5174 로 · E2E 저장 세션은 900 s TTL).
- **#129 (2026-08-02)**: **B29 보안 축 — 슬라이스 1(ADR-040) + 슬라이스 2(ADR-041), 커밋 9건 푸시.** **교훈 6건**: ① **"권고 0건"과 "안 보고 있었다"는 다르다** — 도구를 처음 켜자 10건이 나왔다. 새 감시 축의 첫 실행은 성적표가 아니라 **기준선**이다. ② **자동 게이트는 "고쳐라"가 답이 아닌 경우 즉시 거짓말한다** — 수정본이 없는 것(`rsa`, 컴파일도 안 된다)과 하향뿐인 것(`react-router`, RSC 미사용)이 첫 실행에 이미 있었다. 게이트를 만들기 전에 **분류 단계**를 설계한다. ③ **면제는 스위치가 아니라 판정이고, 판정에는 무효화 조건이 붙는다** — *"우리는 MySQL 을 안 쓴다"* 는 영원한 사실이 아니다. ④ **내가 준 선택지의 전제가 틀릴 수 있다** — *"GitHub 비공개 신고 = 지금 동작하는 유일한 경로"* 로 승인을 받았는데 **비공개 리포엔 없는 기능**이었다(404). 확인에 1분이 든다면 그 1분은 **질문 앞**에 쓴다. ⑤ **닿지 못하는 게이트는 못 본 코드에 그린을 보고한다** — `serve` feature 가 CI 에서 한 번도 안 돌고 있었다(미사용 import 1 + clippy 4가 그 뒤에). #128 이 *첫 관문이 막힌 것*이라면 이번은 *게이트가 그 코드를 안 고른 것*. ⑥ **새 계층은 부수 정보를 조용히 떨어뜨린다** — `PeerAddr` 를 세우지 않았으면 TLS 를 켠 순간 감사 로그의 클라이언트 IP 가 사라졌고, 규제가 요구하는 것이 하필 그 기록이다. 부수: **`| tail` 을 붙이면 종료코드가 파이프의 것이 된다**(테스트 통과를 잘못 읽을 뻔).
- **#125 (2026-08-01)**: **거부·취소 계약 관통(ADR-034) + 운반물 소재 판정 설계(ADR-035) — 커밋 7건 푸시.** **교훈 5건**: ① **침묵이 계약이었다** — 인테이크가 실패를 warn 한 줄로 삼켜 발행한 오더가 조용히 사라졌다. 계약이 없다는 것은 곧 그 침묵이 계약이라는 뜻 ② **상태 이름이 그럴듯하다고 지속 시간이 있는 것은 아니다** — CancelKind 를 Received/Processing 으로 가르려 했으나 인테이크가 계획·링크를 한 호출에 끝내 Received 는 한 틱도 없다. 테스트가 즉시 반증 ③ **누적 집계를 경계 있는 창에 묶지 않는다**(KB #49 재적용) — 사유별 분포를 이벤트 링에서 세면 #124 함정 재발. 이 하나가 세 옵션의 판정을 갈랐다 ④ **현장 지식은 유도되지 않는다** — Master 정정 6회 전건 적중(PIO 종료 조건 · 설비 단위 변이 · 이기종 · ID 축 · 정격 대비 비율 · 슬로싱). 특히 첫 번째가 설계 방향을 반전시켰다(*추측을 잘하자* → *관측을 받아 오자*) ⑤ **엮인 선택을 옵션으로 만들면 결합을 사람에게 떠넘긴다**(KB #31 승격) — 새 사실마다 옵션을 만들려 한 반응이 6회 전부 틀렸고, 답은 매번 **선언 → 유도**였다. **Master 작업 방식 제안 채택**: 자유 진술 대신 **정리된 현장 질문 → 답변**(field_knowledge_qa.md), 질문은 **계약의 모양(일찍) / 동작의 상세(착수 시)** 로 가른다.

### my_state — 참조 세션 로그 표 (원문 행)

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| **#194** | 2026-09-08 | **TASK-178 S0 착수 — 실사 · Plan · Master 결정 5 → ADR-066 Amendment 2 · ADR-068 · TASK-179 · B58 · 시안 요청 #194 · ② 월드팩 = 승격 산출물 · ③ 연동 참조표** — 0054 · `world_ir::assemble` · 게이트 (a) dry-run · test-support 이사 · `reference_sheet.rs` 3형식 · `rust_xlsxwriter` · 스위트 15 + e2e 7 · 클라 최소 정합 | session_2026-09-08_001.md |
| **#188** | 2026-09-05 | **디자인 2차 요청 A·B·C + ADR-064 승인 + ADR-065/066 + TASK-175 S0 · TASK-176 서버 계약 + A 회신 반입** — 회전 CRS · probe-vec/빈 배경/소스/복원 · CellArray · 배치 3종 · 사용자 잠금/비밀번호/이력 · 커밋 76116324 · eee6fa80 |
| **#187** | 2026-09-05 | **TASK-174 후속 5/6 + 디자인 마스터 1차·2차 회신 반입 + 배경 버전 핀(0045) + ADR-064·TASK-175/176 + 로그인 감사·배정 검증** — `referenced_by{live,draft}` · `/pins` · `Port.comm_id` · 상세 카드 인라인 저작 · 점선 「예정」 칩 · `solutions.map_version_id` · `BackgroundEditor.dc.html` 도착 · 커밋 9 `[skip ci]` |
| **#186** | 2026-09-05 | **ADR-063 규약 ①~⑤ 완주(TASK-174) + ADR-003 Amendment 1 + CI 예산 9/21 규칙 + 디자인 왕복** — `protocols`·버전·시드 6 · `direct_comm` · 승격 핀·게이트 · AppShell 「규약」·격자 저작·편집기 「규약」 절·「규약 핀」 행 · e2e 5/5 · timescale→`postgres:16` 볼륨 이행 · 회신 A~D + 계약 요청 3 · 다음 = Master 시안 손질 |
| **#185** | 2026-09-05 | **디자인 회신 17파일 반입 + 「이재」·「적재」 라벨 확정 + git 인덱스 복구** — 통일 규격 10장 · 규약 완성 · AppShell `wired` 버그 · 재요청 4건 해소 · 커밋 fdacaf5e · CI dispatch 33889072513 |
| **#184** | 2026-09-04 | **클라이언트 전수 코드리뷰 + 4건 수정(Gemini 신모델 실험)** — 설비 삭제 시 포트 `equip_id` 고아 해제 · Select 가드 · `useWatch` · simulation 로케일 테스트 · 커밋 5a654063 |
| **#182** | 2026-09-03 | **ADR-062 설비 세 층 + TASK-173 S1·S2·S3 완주** — 입구 비교→"편집기에서도 하지 말자"→원칙 확정 · 0039 타입 층/시드 7 · 0040 placements · 0041 placed · 편집기 개체 고르기 · CI grep 필터 결함 |
| **#159** | 2026-08-21 | **TASK-066 오더 축 ③(deadline+알람)+④(재시작 생존 관측 tracer) → 종결** — ③-a `DeadlineExceeded`(기준정보→InitFleet)·③-b `AlarmRaised` 알람(ADR-050)·④ `fleet-epoch` 헤더+order-sim 고아 정리. 계획 4슬라이스 관통→종결, 이월 라우팅(TASK-170 신설). fleet 223·order-sim 58 그린 → [session_2026-08-21_002.md](session_logs/session_2026-08-21_002.md) |
| **#158** | 2026-08-21 | **TASK-064 공식 종결(문서 정합화·이월 라우팅) + 상태/메모리 정리** — Instance 문서 #154 드리프트 정합화(헤더 Done·슬라이스표 ④-a/b/c/d·§실행기록·§종결) · 이월 → TASK-067/TASK-060 B11/TASK-150 · 채팅 트랜스크립트 57세션 삭제 · 자동 메모리 35→34 · 코드 0 → [session_2026-08-21_001.md](session_logs/session_2026-08-21_001.md) |
| **#157** | 2026-08-14 | **TASK-064 ④-d 콘솔 SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지 → ④ 전부 완성** — `OrderSource::Console`(B33 첫 실물)·`ws_router` TLS 상속·admit 동기·`process_order` 한 벌(#146)·실 브라우저 E2E 6/6 → [session_2026-08-14_003.md](session_logs/session_2026-08-14_003.md) |
| **#156** | 2026-08-14 | **TASK-064 ④-c-②-a(신호→설치) + ④-c-③(완료 loopback)** — ②-a: 워커가 준비 신호를 집어 agent 에 Stage+Install(`FleetPrepared`), `sw_operations` 재사용·해소 4단·0036. ③: 설치 `installed`→기존 FleetService `SoftwareUpdateInstalled`→Fleet `complete_software_update`(hold 닫힘→로봇 복귀), best-effort. ②-b: 전송 mTLS(스킴을 `endpoint_for` 한 곳에, 하드코딩 4곳 교체) → **④ 백엔드 축 관통**. **실사가 두 번 계획 정정**(③ 전용 포트→기존 채널 · ②-b loopback 이미 경화). **도커 → 실 DB + Fleet 코어 + probe-tls 스킴** → [session_2026-08-14_002.md](session_logs/session_2026-08-14_002.md) |
| **#155** | 2026-08-14 | **TASK-064 ④-b-②b(주차·hold) + ④-c-①(Fleet→Solution 신호)** — ②b: `RouteNode += service_point`·intake 전용 경로가 SW 업데이트를 로봇마다 최근접 service_point 핀 주차·hold 미션(1:N)으로 편다(hold=후행 task, Master ⓑ)·전선 노출. ④-c-①: `fleet_signal.proto`·Solution 전용 포트 `FleetSignalService`(serial 해소·기록·유령 거절)·코어가 hold 배차 시 신호 방출·serve gRPC 클라. ⚠ Solution 통합·실전송 미실행(DB 게이트) → [session_2026-08-14_001.md](session_logs/session_2026-08-14_001.md) |
| **#154** | 2026-08-12 | **TASK-064 ④-b-②a 배차 전 로봇 핀 기계 + `Move.robot` 소비처** — intake 에서 지목 로봇을 미션 생성 즉시 `mission_robot` 선-바인딩(첫 배차 전) · `RobotInput += serial_number` · `UnknownRobot` 거부(5곳 미러) · **배정 코드 무변경**(기존 partition 이 존중) · ⚠ 전선 미탑재(첫 생산자는 ②b) → [session_2026-08-12_002.md](session_logs/session_2026-08-12_002.md) |
| **#153** | 2026-08-12 | **TASK-064 ④-b-① 작업양식 펼치기(엔드투엔드)** — Solution InitFleet 인계 → Fleet TemplateRegistry + intake `{자리}` 치환 → 미션 · `SubmitOrder` 전선 확장(D6) · 이름 확정(`service_point`/`muster_point`) + 도메인 사전 · ⚠ **배차 전 핀 미구현 발견** → [session_2026-08-12_001.md](session_logs/session_2026-08-12_001.md) |
| **#152** | 2026-08-11 | **메타/회고 세션(TASK 진행 0)** — AI 결함 회고(184건, 오보고 축 포함) + 코드 주석 증가(762커밋, 29,545줄) 리포트 KO/EN → `.cowork/06_evolution/` → [session_2026-08-11_001.md](session_logs/session_2026-08-11_001.md) |
| **#151** | 2026-08-10 | **TASK-167 잔여 · TASK-168 · TASK-064 ④-a** — 헬스 프레임 정적 셋 → 리비전 한 칸 · **로봇 층 세 축 분리 + teleop 결선**(`ManualControl` 이 미완이 아니라 **결함**이었다: 사람이 몰아도 `can_dispatch()` 가 참) · **오더가 원하는 것을 담는다**(이동 주문 접수 · `OrderIntent` 포트에 한 벌). ⚠ **같은 실수 3번 — 있는 것부터 안 셌다** · ⚠ **측정이 Master 판단을 흔들었다** → [session_2026-08-10_002.md](session_logs/session_2026-08-10_002.md) |
| #143 | 2026-08-08 | **TASK-064 슬라이스 ② 완주(a+b)** — 아래 축 계약(`managed_sw.proto`) · supervise · 헬스 축(Solution 인바운드 47420) · TASK-065 신설 + 개체 결속 확정 · `fleet-serve` 3일 파손 수리 → [session_2026-08-08_002.md](session_logs/session_2026-08-08_002.md) || ⚠ | — | **이 표는 #124~#142 가 비어 있다** — 세션마다 갱신되지 않았다(세션별 상세는 §오늘의 세션 Intent 와 각 세션 로그가 든다). 표를 살릴지 접을지 다음 정리에서 판단 |
| #123 | 2026-08-01 | **TASK-066 슬라이스 ① — 오더가 흐른다(서버 관통, ADR-033)** — ports/probe-host-interface(폴링 계약) · order_manager(모드 A = 2구간 이송) · **미션-로봇 결속**(양성 대조 검증) · 실패 태스크→미션 실패(잠복 결함) · FleetUpdate.orders · **관제 별표 제거** · servers/order-sim(별도 프로세스, 단위=예약) · gRPC OrderService. **오더 시뮬 시안 4라운드 → 확정**(실패 주입 소속 근본 정정 포함). clippy 0 · fleet 87+14 · order-sim 12 · vitest **166** · **E2E 57** · 실환경 관통 · 커밋 9건 |
| #122 | 2026-08-01 | **관제 헤더 KPI/알람 스트립(B19 + B11 KPI)** — KPI 4칸 + 알람 점유·순환 · 운영현황 접기 · "실시간" 제거 · 휴지통→⋯ 메뉴(되는 것만) · 이월 B20(알람 발행자 부재). vitest **163** · **E2E 56/56** |
| #121 | 2026-08-01 | **Master "고쳐야 할 것" 목록 접수·처리(관제 실사형)** — 마커 시안 원문 복원(원판+navArrow) · 미니맵 조망 복귀 + 클릭 이동 + ol.css 기본 테두리 제거 · 오더 stats 2칸 선행(+A8 별표, 축은 시뮬레이터 뒤) · 헤더 중복 제거 · B18·B19 등재 · 주석 정책 메모리. vitest 133 · **E2E 52/52** · 커밋 2건 |
| #120 | 2026-07-31 | **논의·정비** — AppShell 210건 종결(시안 사본 잔재 2곳 추가 삭제 + 소스 결백) · 루트 가짜 node_modules 청소 · **도커 필수 정책**(compose 유일 경로 + redis 7.4.10/influxdb 2.7.12 고정, deploy/README §Dev-infra policy) · **재현 체계**(dev_environment_guide.md · extensions.json · rust-toolchain 1.96.0 · engines · doctor.ps1 14/14). 커밋 3건 |
| #119 | 2026-07-29 | **B11 슬라이스 2(Live Rewind) 구현 + 실사 연동** — Frame 적재·/rewind(CORS)·창 길이 env·벽시계·이벤트 보강(미션 이름+담당 로봇)·Redis ConnectionManager · RewindBar+과거 모드+표시 원천 전환+마커 토글+2줄 타임라인+로컬시간 · 셸 100vh·OL 제약 해소 · compose noeviction · #118 소급 마감. fleet 84 · vitest 133 · **E2E 52/52** · 실Redis 재시작 관통 · 커밋 14건 |
| #118 | 2026-07-28 | **B11 슬라이스 1(맵 표현 심화) 구현 완료** — 예제 DXF 발행(`demo-1층-레이아웃` v1 @4709d97c) · 밀크런 링 16노드·16링크 승격 live+start · `demo-world.ir.json` 단일 SSOT+핀 테스트 2건 · WS `route`/`zones`/`chargers` + 스텁 웨이포인트 주행 + `DEMO_PATROL` · 클라 레이어 4종+네비형 마커+범례 7종 · 잠복 결함 1건(존 핸들 위치 인덱스) 수정. fleet 80 · vitest **124** · **E2E 51/51** · 브라우저 실확인 · 커밋 4건 |
| #117 | 2026-07-28 | **저심각 C1~C3 전량 청산 + B11 슬라이스 1 준비** — 큰 작업 3건 트리거 이동(B15·B16·B17+B2 병합) · 해소 12건(트립 스윕·send_timeout·틱 배치·action_id 유일화·다이얼로그 잔상·RBAC Manager+Modify 프로브·CrudTable 제네릭(캐스트 12→0)·EditStep 분리·chip 공용화·CrudResource 유니온·`Sim*`→`Stub*`·fleet e2e 헬퍼) + 서버 CRUD 스캐폴드 no-action 종결 · 시안 갱신 대조 클린(경로=노드 체인) · **예제 DXF**(자동차 조립/부품 60×40 m + 생성기 + 파서 고정 테스트). 워크스페이스 1878/0 · vitest 119 · **E2E 50/50** · 커밋 11건 |
| #116 | 2026-07-27 | **Storybook 은퇴(ADR-032)** — 스토리 5파일/13개(단언 0)·커버리지 56 중 5·`vitest 131`=118+13·CI 가 그 13개 때문에 Chromium 설치. 절단 = `.storybook/`+스토리 5+패키지 10종(**113 제거**)+vite/eslint/gitignore/CI 스텝. **ignore 를 걷으니 `storybook-static/` 9.8 MB 잔재 노출**(eslint 13 에러) · 죽은 코드 `probeTheme` 제거 · #114 설계 근거 소멸 명시. 문서 두 갈래(tech_stack 행 교체·MS-007 박스·**EV-004 Superseded + EV-007 신설**). tsc 0 · eslint 0 err · **vitest 118** · **E2E 48/48**. 커밋 `6f502da` |
| #114 | 2026-07-26 | **A6 · A11 · A4-a 해소** — 미니맵 접기 토글 + 접힌 상태 기억(OL 이 접힘 이벤트를 안 줘 버튼 클릭 직접 청취) · 바이너리 `<서버>-<동사>` 통일(구 이름 산출물 제거 + 컨벤션 등재) · **`localized` 5홉 관통으로 A4 전건 종결**(원점은 실재하는 자리 → 측위 전 좌표를 위치로 승격하지 않는다, 팝업 접근 회귀 동반 차단, `interface_contract` §6.3.1 예시 실계약으로 정정). 워크스페이스 전 스위트 그린 · vitest 131 · **E2E 47** · 실서버 브라우저 실측 |
| #113 | 2026-07-26 | **A3 · A8 · A4-b 해소 + ADR-031** — 테스트 전용 강제 삭제 API(`test-support` feature, `serve`/`serve-test` 바이너리 분리) + E2E `cleanup` 픽스처(잔재 delta 0) + 잔재 255행·자산 96디렉터리 청소 + 계약 부재 필드 `*` 표기(ui_spec 규칙화) + 초기 위치 지정 지도 제스처·영속화 + **ADR-031 측위 프로파일**(ADR-027 §5 저장 키 정정). 서버 139/146 · vitest 114 · **E2E 45** · 커밋 9건 푸시 |
| #112 | 2026-07-26 | **이월 A2 + A7 해소** — 〔A7 ADR-030〕 조직 = 순수 라벨 · 스레딩 8종/제외 3종(로봇·페이로드는 개체에만) · nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive · 삭제 사전 참조 검사 후 사유+비활성 대안 · 조직 상세 = 통계 카드 8종 · 계층은 후속. 시안 3장 수정. E2E 41/41 · 실서버 7경로. 〔A2 ADR-029〕 — 서브프로토콜 Bearer + 공유 HS256 검증 + `token_type=access` 만 통과 + 업그레이드 전 401 + `JWT_SECRET` 없으면 기동 거부 + `exp` 도달 시 close 4401(클라 단일 비행 재발급 재연결). E2E 가 `/ws` 를 가로채므로 실 TCP + 실 WS 클라 테스트 신설. fleet 91 · vitest 129 · E2E 40/40 · 실서버 5경로 + 브라우저 만료 재연결 실측 |
| #111 | 2026-07-26 | **A1 종결 — 기준정보 9/9 2단 + 솔루션·편집기 세부 대조** — 시안 7장 전수 임포트·계약 대조 → 파생으로 우측 본문 구현(RBAC 격자·버전 계열·스텝 체인·핀한 솔루션, 서버 변경 0) · 오버레이 매니페스트 행 신설 · 실결함 6건 + 시안 오류 2건 적발 · **`master-layout.spec.ts` 신설**(배치를 기하로 고정). vitest 123 · **E2E 40/40** · 3커밋 |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태** — Fleet WS 계약 확장(`RobotLive`·`FleetEvent` 5레인·`MissionLive`, 로스터 판정 서버 단일 권위 + Offline 신설) · B3 해소(serial 조인 + 딥링크) · 관제 맵 = 편집기 `LayoutCanvas` 공용(구 `CanvasRenderer`/`MapRenderer` 폐지, ui_spec §5.4 개정) · 운영현황 통합 패널 · `EmptyState`/`BrandMark` + `CrudTable` 일괄 · **타입체크 증분 캐시 문제 적발**. fleet 69 · vitest 97 · **E2E 27/27** |
| #109 | 2026-07-25 | **TASK-060 관제 상세 tracer + 공통 빈 상태 + 실화면 재작업** — 서버 계약 확장(RobotLive·FleetEvent·MissionLive) · B3 해소 · 맵 편집기 공용화 · 운영현황 패널 · EmptyState 일괄 · **Master 실화면 점검 결함 7건 수정**(캔버스 가둠·칩 추종·마커·유령 로봇·리사이즈·401·WS 스코프) · E2E 다국어 가드 · DB 정리. fleet 69 · vitest 117 · **E2E 29/29** · 7커밋 |
| #108 | 2026-07-25 | **갭 청산 + 프레임워크 v1.3.0(F-11·F-12) + 스트림 B 심화 D1~D4 전건** — stale 표기 정리 · F-11/F-12 승격+태그 발행+Probe 흡수 · 비동기 발행(202+`map_version_jobs` 0024) · 자산 위생(janitor·회수·삭제 가드) · Layout Integrity 강한 연결성 실검사(+`layout_integrity_detail` 0025) · PNG 래스터 소스. 실DB 0 failed · **E2E 24/24** · 5커밋 푸시 |
| #107 | 2026-07-25 | **TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028** — 서버 전량 DXF 파싱·희소 타일 피라미드(0023 `map_versions`) · 임포트 위저드 4단계 · extent 서버 유래 전환 · 편집기 실배경 타일 · OQ-UI-001 Closed. E2E 가 결함 2건 적발(해시 유일성 범위·clone 오버레이 미복사). 실DB 전 스위트 0 failed · E2E 23/23. 커밋 `aadd347`~`438eaab` |
| #106 | 2026-07-23 | **이월 백로그 A1~A4 청산 + Docker 방침 교정 + 프레임 정합 ADR** — A1 fusion 랭킹 하이브리드(동결 소스 격파 해소·신규 3테스트) · A2 plugins 인벤토리 fail-closed 트립와이어 · A3 Layout Integrity 오버레이 재검증(신규 2테스트·seed 형식 버그 적발) · A4 기록 문구 정리(33건→0) · **ADR-027+TASK-156** 프레임 정합(로봇↔CAD SE(2), MS-012). Docker/DB AI 직접 실행 교정. reflector 64·probe-tests 57·**solution DB 전체 그린**. 커밋 `d86d045`~`17abba1` |
| #105 | 2026-07-21 | **소규모 이월 2건 + 4앵글 리뷰** — RBAC 읽기전용 E2E 신설 · ports pub struct non_exhaustive 무료 9 적용(생성자 동반 ~15 = 실드라이버 전 묶음 이월) · 리뷰 HIGH 0·반영 7(traffic fail-closed floor·reflector 에러 불변·determinism 6-run·스모크 타임아웃·트립와이어·시드 창·should_panic)·기각 1. 실DB 1810/0·E2E 22/22. fusion 랭킹 = Master 대기 |
| #104 | 2026-07-21 | **지속 이월 일괄 청산 스위프** — TASK-139 결정론 CI 게이트(+실비결정 수정)+ADR-026 sans-IO · TASK-152 ①~④ ports 경화(⑤ 분리 이월) · 클라 공통화 래퍼 3종·10곳 전환 · connect_info 실소켓 스모크 · deploy 소급 기록. 실DB 1807/0·E2E 21/21. RSK-014 ② 해소·OQ-DM-002 종결. 잔여 이월=트리거 미도래분만 |
| #099 | 2026-07-18 | **TASK-059A 편집기 tracer + ADR-024 명명 + layouts→maps** — 3층 명명 확정·전면 리네임(D1 해소) · 서버 `overlays`(0020, 단일문서·draft가드·422) · 클라 OL 편집기(m CRS·Draw/Modify/Snap·Command Pattern Undo/Redo·5패널·lazy) · ZoneTaxonomy 캐노니컬 개정 · 브라우저 구동이 실결함 3건 발견. 서버 72·클라 67·E2E 19/19. 5커밋 |
| #098 | 2026-07-18 | **맵 엔진 결정 → ADR-023 OpenLayers 단일 엔진** — 비교형 스파이크(정합·성능·통합 다축 실측): OL 비지리 m CRS·편집 내장 우세, 성능은 래스터타일+컬링으로 동등(AOI 40~47fps). MapLibre 반전(2026-03-31 ADR부재, 품질저하 구간) 정정. maplibre-gl 제거·스파이크 폐기·RSK-014 ① 해소. 2커밋 |
| #096 | 2026-07-18 | **기준정보 잔여 2종 Done → 9/9 완결** — 배경 얇은 카탈로그(순수 클라, world_pack 계보) + 작업양식 풀스택(migration 0018·`job_templates.rs`·`MissionSkeletonEditor` tracer). 통합 Sage created_by 소실 수정. 클라 vitest 67·서버 실DB 전체·E2E 15/15. 다음=미정 3택 |
| #095 | 2026-07-18 | **TASK-137 작업지시서 클라 Done** — 마스터-디테일+승인 워크플로우+리치 스텝 5종+i18n+E2E 라이프사이클. 통합 Sage: 서버 delete FK 순서 버그(#094 스코프 B) 수정+생성/clone 최신순 스냅. 클라 vitest 67·E2E 13/13·서버 실DB 전체 그린. 다음=미정 4택 |
| #091 | 2026-07-16 | **Fable 5 아키텍트 리뷰** — 계획 필터 판정 "계획-코드 정합" · TASK-152/153 등재(트리거 게이트) · 문서 정정 4건(domain_model v1.3 등) · KB #13 · TASK-138/139 트리거 알림. 다음 = TASK-151 → 058E |
| #090 | 2026-07-15 | **TASK-058D Done** — 로봇·페이로드 Pattern B 마스터-디테일 신설(순수 클라·서버 변경 0)·CrudTable 행선택 확장·InstanceRuntimeLink(§10.5)·E2E 2종 신설. JIT=스펙+토큰(캔버스 DesignSync 밖). Sage 9건 전건 반영. 클라 67·E2E 8/8. 다음 = TASK-058E |

---

## `project_state.md` · `my_state.md` 이관분 — #200 마무리 하베스트 (2026-09-14)

> R1 — 완료 서사는 최근 3세션(#200 · #199 · #198)만 본문에 둔다. #200 이 들어오며 #197 이 내려왔다.

### project_state — 활성 Task 셀 (#197)

**〔#197〕 디자인 회신 2판 반입 + 규약 소유자 이전 결정 — TASK-181 In Progress(S1~S5 Done · S6 = S13 화면 뒤) · TASK-180 S8 Done(범용 시드 0060) · S13 서버 Done(0059 시뮬레이터 FK 둘 · 409/422 두 겹 거절) · **TASK-182 신설 In Progress(S1 Done)** — 규약의 소유자를 설비 개체의 포트로 + 양방향 규약(0061 · `branches`). ADR-070 신설 · ADR-063 Amendment 1 · ADR-066 Amendment 3. 디자인 회신 대기 = 요청 16 하나(시안 넷).** 〔#196 · #195 · #194 원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`〕

### project_state — 핵심 필드 「상태」 셀 (#197)

〔직전〕 **Green — #197(2026-09-12, 마감): 시뮬레이터 트리거 실사(7갈래) → ADR-070 → TASK-181 S1~S5 · TASK-180 S13 서버 · S8 시드 → 디자인 회신 2판 반입(파일 21) → Master 지적 「파생되는 UI 도 고쳐야 한다」 → **규약의 소유자 = 설비 개체의 포트**(ADR-063 A1) + **포트 「사용」만 배치가 덮는다**(ADR-066 A3) + **양방향 규약**(TASK-182 S1 · 0061) · 로컬 게이트 = fmt/clippy 0 · solution **297** · tsc/eslint 0 · vitest **271** · 커밋 9 전부 `[skip ci]` · **9/21 풀런 전 미검증 코드 커밋 = 37** · 크로스 OS 위험 없음(마이그레이션 0059 · 0060 · 0061 뿐).** 〔#196 · #195 원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`〕

### project_state — 마지막 갱신일 (#197)

〔직전〕 2026-09-12 (#197 마감 — ADR-070 · ADR-063 A1 · ADR-066 A3 · TASK-181 S1~S5 · TASK-182 S1 · 디자인 회신 2판 반입 + R1 하베스트. 상세 = [세션로그 #197](../members/lim8603/workspace/session_logs/session_2026-09-12_003.md).) 〔#196 이하 원문 = [state_archive.md](state_archive.md)〕

### project_state — 한 줄 상태 (#197)

**Build Phase — #197(2026-09-12, 마감): 시뮬레이터 시작 트리거가 7갈래로 흩어진 것을 실사 → **ADR-070**(트리거 = 솔루션 시작 하나) → TASK-181 S1~S5(부팅 ≠ 시작 · 결속이 발행 게이트 · `dev-schedule` 격리 · stub 0 · 실행 바 = 제어) · TASK-180 S13 서버(0059) · S8 범용 시드(0060) → 디자인 회신 2판(파일 21 · 마스터 지시 넷) → Master 지적으로 **규약의 소유자를 설비 개체의 포트로**(ADR-063 A1 — `comm_id` 는 개체가 드는데 RF 판정은 규약이 해서 설비 화면이 제 칸 조건을 몰랐던 모순) · **포트 「사용」만 배치가 덮는다**(ADR-066 A3) · **양방향 규약 신설**(TASK-182 S1 · `both` · `bidirectional` · `branches` · 표준 시드 RF · IR). 커밋 9 · 게이트 전부 그린.**

### project_state — 현재 작업 스트림 (#197)

- **#197 (2026-09-12) — 브리핑 → Master 「B33 내용」 · 범용 시드 결정 → **시뮬레이터 트리거 실사**(T1~T7 · 어느 것도 솔루션 실행 모드를 온전히 보지 않았다) → 개념설계 SOL-SLN-003 대조(Live 절차에 시뮬레이터 기동 요청이 **없다** = 차단이 경로의 부재로 성립) → ADR-070 · TASK-181 · 요청 14 → 「권고대로」 → 서버 구현(0059 · 0060 · order-sim · fleet · 실행 바) → 디자인 회신 1판 반입(FK 이름 정정 · `type_swap` 병렬 오염 수정) → 2판 반입(마스터 지시 넷) → Master 「파생되는 UI 도 고쳐야 한다 — 편집기만 고쳤지 설비 페이지는 손 안 댔다」 → 실사가 **모순 하나**를 드러냄 → 판정 둘(규약 = 개체 포트 단독 · 양방향 = `branches`) → ADR-063 A1 · ADR-066 A3 · TASK-182 S1(0061) · 요청 16 → 마감.** 〔함정〕 실행 중 `solution-serve-test.exe` 가 빌드를 막는다(kill → build) · `MIGRATION_COUNT` 단언이 마이그레이션마다 따라온다 · `develop` 에 업스트림 미설정이라 `@{u}` 가 실패한다.

### my_state — 활성 Milestone 셀 (#197)

〔직전 **MS-005/007/008 병행 — #197(2026-09-12, 마감): 시뮬레이터 트리거 실사(7갈래 · 어느 것도 솔루션 실행 모드를 온전히 보지 않았다) → **ADR-070**(트리거 = 솔루션 시작 하나) · **TASK-181 S1~S5** · **TASK-180 S13 서버**(0059) · **S8 범용 시드**(0060) → 디자인 회신 2판 반입(파일 21 · FK 이름 정정 · 마스터 지시 넷) → Master 지적 「파생되는 UI 도 고쳐야 한다」 → **ADR-063 Amendment 1**(규약의 소유자 = 설비 개체의 포트) · **ADR-066 Amendment 3**(포트 「사용」만 배치가 덮는다) · **TASK-182 S1**(양방향 규약 · 0061 · `branches`). 디자인 회신 대기 = 요청 16 하나. ▶ 다음 = 요청 16 동기화 → TASK-182 S2~S4 → TASK-180 S13 화면. 상세 = [세션로그 #197](session_logs/session_2026-09-12_003.md).**

### my_state — 마지막 갱신일 (#197)

〔직전〕 2026-09-12 (#197 — ADR-070 · TASK-181 S1~S5 · TASK-182 S1)

## `project_state.md` · `my_state.md` 이관분 — #201 마무리 하베스트 (2026-09-16)

> R1 — 완료 서사는 최근 3세션(#201 · #200 · #199)만 본문에 둔다. #201 이 들어오며 #198 이 내려왔다(`my_state` 는 #197 도 — #200 마감이 그 표들을 갱신하지 않아 한 판 밀려 있었다).

### project_state — 활성 Task 셀 (#198)

**〔#198〕 포트 축 완결 + `enabled` 두 층 관통 — TASK-182 S2~S5 Done**(규약의 소유자 = 설비 개체의 포트 · 0061 · 0062) · **TASK-183 신설 → S1~S4 Done**(포트 구성은 개체가 · 방향 · 오프셋 · 0063 · ADR-066 A4) · **TASK-180 S13 Done**(실행 모드 화면 넷 · ADR-070 A1) · **ADR-071 신설**(승격 게이트를 상세 탭으로 · B59 종결 · B60 신설) · **TASK-181 Done**(S6 = 정지가 시뮬레이터를 멎게 한다) · **TASK-179 Done**(S0 0064 · S1 Fleet 실효값 · S2 관제 화면 · ADR-068 A1 · A2) · 낱말 **「존」 → 「영역」**(Master 지시). 디자인 회신 대기 **0**. ▶ 다음 = **TASK-178 S1 · S2** → TASK-175 S1.**

### project_state — 핵심 필드 「상태」 셀 (#198)

〔직전〕 **Green — #198(2026-09-13, 마감): 포트 축 완결(TASK-182 S2~S5 · TASK-183 · 0061~0063) · ADR-071(승격 게이트 = 상세 탭) · ADR-070 A1 · TASK-180 S13 · TASK-181 Done(정지 경로 결함 수정) · TASK-179 Done(0064 · ADR-068 A1 · A2) · 낱말 「영역」 · 커밋 25 전부 `[skip ci]`(미푸시 → #199 마감 푸시). ⚠ 「tsc 0」 기록은 틀렸다(#199 실측).** 〔#199 보충 — #198 마감이 이 칸을 갱신하지 않았다〕

### project_state — 마지막 갱신일 (#198)

〔직전〕 2026-09-13 (#198 마감 — 포트 축 완결(TASK-182 S5 · TASK-183) · **ADR-071** · ADR-070 A1 · TASK-180 S13 · TASK-181 Done · **TASK-179 전 슬라이스 Done**(ADR-068 A1 · A2) · 낱말 「존」 → 「영역」 + R1 하베스트. 상세 = [세션로그 #198](../members/lim8603/workspace/session_logs/session_2026-09-13_001.md).)

### project_state — 한 줄 상태 (#198)

**Build Phase — #198(2026-09-13, 마감): 포트 축 완결(TASK-182 · TASK-183) · 승격을 제 솔루션 안으로(ADR-071) · `enabled` 두 층 관제 관통(TASK-179 Done) · 낱말 「영역」.** 〔#199 보충〕

### project_state — 현재 작업 스트림 (#198)

- **#198 (2026-09-13) — TASK-182 S2~S5 · TASK-183 · ADR-071 · TASK-180 S13 · TASK-181 S6 · TASK-179 S0~S2 · 낱말 「영역」.** 상세 = [세션로그 #198](../members/lim8603/workspace/session_logs/session_2026-09-13_001.md). 〔#199 보충 — #198 마감이 이 줄을 남기지 않았다〕

### project_state — 다음 시작점 완료 블록 (#198)

✅ **TASK-179 이 닫혔다 (#198 · S0 · S1 · S2)** — 편집기에서 끈 것이 관제에서 **효과가 있고**,
현장이 라이브 솔루션에서 즉시 끄고 켤 수 있다. 실사가 두 번 「선언은 효과가 아니다」를 확인했다:
① 관제는 설계값 `enabled` 를 **전혀 읽지 않았다**(S1 — 편집기에서 끈 링크로 계속 경로를 냈다)
② 캔버스에는 꺼짐 **표현 자체가 없었다**(S2 — 편집기도 속성 패널 칩뿐이었다).

- **S0** 오버라이드 층(0064 · 라이브만 · 매니저 이상 · 지우면 설계값 = 되돌리기 동사 없음) ·
  **ADR-068 Amendment 1** = 승계 축은 계열이 아니라 **현장**이다(수리는 현장의 사실이다).
- **S1** 실효값이 Fleet 에 선다 — `retain_enabled` 로 켜진 부분 그래프 · `InitFleet` 동봉이 곧
  **재시작 복원** · 꺼진 로봇은 새 작업을 받지 않고 핀된 작업은 **기다린다** ·
  **ADR-068 Amendment 2**(라이브 층은 `FleetCore` 가 든다 · 로봇의 이름은 **시리얼** · 오버라이드는
  접수가 아니라 **배차**를 막는다 · 와이어의 `enabled` 는 상태가 아닌 별개 축).
- **S2** 꺼짐이 화면에 선다 — 회색 · 점선 · 라벨 글자 **한 어휘**(편집기와 관제가 한 캔버스라 한
  자리에서 둘을 얻는다 · 캔버스는 오버라이드를 모르고 **판정 함수만** 받는다) · 객체 팝업 다섯이 한
  카드(스위치는 **즉시** 쓰고 사유는 그 뒤) · 로봇 「비가용」 칩이 상태와 **나란히**(작업 중에 꺼도
  나르던 것은 나른다) · 「지금 꺼진 것」 맵 배지 → 팝오버 · 가동률 부제가 분모를 설명.

〔후속 후보〕 꺼짐 **예약 종료 시각**(자동 복구) · 진행 중 오더 즉시 재계획(**B58**).

⚠ **실행만이 잡을 수 있었던 결함 하나** — `const` 선언 순서(`popupAnchor` 가 `objectCard` 를 그
선언 앞에서 썼다)가 관제 화면을 통째로 죽였고, 그때 **tsc 0 · eslint 0 · vitest 289 가 전부
그린**이었다. 화면을 만들면 브라우저에서 열어 볼 것.

✅ **TASK-181 이 닫혔다 (#198)** — S6 실기동 관통으로 「솔루션 시작이 유일한 트리거다」를 실측했고(부팅 대기 · 시작 → 실발행 30건 · 정지 → 멎음 · 라이브 불변), 그 과정에서 **정지가 시뮬레이터를 멎게 하지 않던 결함**을 잡아 고쳤다. 하네스의 출하 형상 = `run-local-stack.ps1 -Plaintext -SolutionDriven`.

✅ **승격이 제자리로 갔다 (#198 · ADR-071)** — 좌측 메뉴의 「솔루션 승격」을 걷고(옛 주소는 목록으로 넘어간다) 게이트를 **솔루션 상세의 탭**으로 옮겼다. 탭은 `GET /promotion-gates` 로 **지난 판정**을 읽어 세우되 **언제 것인지** 말한다 — 다이얼로그였을 때는 버튼을 누르기 전까지 올라갈 수 있는 상태인지 알 수 없었다. 머리의 「승격」 버튼은 없앴다(입구 하나).

### project_state — 다음 시작점 (#198) ✅ **포트 축이 닫혔

✅ **포트 축이 닫혔다 (#198)** — 규약 · 방향 · 오프셋 · 「사용」이 전부 제자리에 섰다(기준정보가 「무엇인가」를, 편집기가 「어디에 놓고 무엇에 잇고 여기서 쓰는가」를). 남은 빈자리 하나 = **양방향 규약의 갈래별 타임아웃 인덱스 해석**은 실행 엔진과 함께 온다(지금은 상한만 = 공통 + 갈래 최대). 상세 = [tasks/TASK-182.md](../04_implementation/tasks/TASK-182.md) §S5 · [tasks/TASK-183.md](../04_implementation/tasks/TASK-183.md).

### project_state — 다음 시작점 (#198) ⚠ **디자인 회신 대

⚠ **디자인 회신 대기는 없다**(#198 반입 완료 · 열린 것 표 16 행 ✅ · 15 행에 7차). 다만 Master 평가 = 「시안 품질이 엉망」이므로 화면 작업은 **계약과 기존 관용구를 우선**하고 시안은 참고로 쓴다.

### my_state — 활성 Milestone 셀 (#198)

〔직전 **MS-005/007/008 병행 — #198(2026-09-13, 마감): 포트 축을 닫고 `enabled` 두 층을 관제까지 관통시켰다.** TASK-182 S2~S5(규약의 소유자 = 설비 개체의 포트 · 0061 · 0062) · TASK-183 S1~S4 신설·완주(포트 구성은 개체가 · 방향 · 오프셋 · 0063 · **ADR-066 Amendment 4**) · TASK-180 S13(실행 모드 화면 넷 · **ADR-070 Amendment 1** = 라이브는 승격 게이트만) · **ADR-071 신설**(승격 페이지 제거 · 게이트를 상세 탭으로 · B59 Master 결정) · TASK-181 S6 → **Done**(정지가 시뮬레이터를 멎게 한다) · **TASK-179 S0 · S1 · S2 → Done**(오버라이드 층 0064 · Fleet 실효값 · 관제 화면 · **ADR-068 Amendment 1 · 2**) · 낱말 **「존」 → 「영역」**(Master 지시). 실사가 두 번 「선언은 효과가 아니다」를 확인했다 — 관제는 설계값 `enabled` 를 **전혀 읽지 않았고**, 캔버스에는 꺼짐 **표현 자체가 없었다**. ▶ 다음 = TASK-178 S1 · S2 → TASK-175 S1. 상세 = [세션로그 #198](session_logs/session_2026-09-13_001.md).**

### my_state — 마지막 갱신일 (#198)

〔직전〕 2026-09-13 (#198 마감 — 포트 축 완결 + ADR-071 + TASK-181 Done + **TASK-179 전 슬라이스 Done** + 낱말 「영역」. 상세 = [세션로그 #198](session_logs/session_2026-09-13_001.md))

### my_state — 오늘의 세션 Intent 행 (#198 · #197)

| **#198** | 2026-09-13 | **TASK-182 S2~S5 → 디자인 회신 반입(#16 + 🧭 7차) → TASK-183 신설 · 완주 → TASK-180 S13 → ADR-070 A1 · ADR-071(승격 = 상세 탭) → TASK-181 S6 → TASK-179 S0 · S1 · S2 → 낱말 「영역」 → 마감** | 0061~0064 · 설비 · 편집기 · 솔루션 상세 · 관제 · Fleet | ✅ TASK-182 · 183 · 180 · 181 · 179 Done · 커밋 25 `[skip ci]` · 미푸시(→ #199 푸시) · ⚠ 「tsc 0」 기록은 틀렸다(#199) |
| **#197** | 2026-09-12 | **시뮬레이터 트리거 실사(7갈래) → ADR-070 → TASK-181 S1~S5 · TASK-180 S13 서버(0059) · S8 범용 시드(0060) → 디자인 회신 2판 반입 → ADR-063 A1(규약 = 설비 개체 포트) · ADR-066 A3 · TASK-182 S1(양방향 규약 0061) → 마감** | order-sim · fleet · solution · design/ | ✅ 커밋 9 `[skip ci]` · 게이트 전부 그린 · 디자인 요청 16 |

### my_state — 다음 시작점 (#198 · #197)

〔이전〕 **#198 마감 → 다음 = ① TASK-178 S1 · S2**(솔루션 1페이지 = 목록 452 + 임베드 상세 · 탭 5 / 편집기 오버레이 탭 정리 6차 지시) **② TASK-175 S1.** ⚠ **로컬** — `solution-serve-test`(:8080) 는 마감 시 **껐다**. vite dev(:5173) · docker `probe-postgres` · `probe-redis` 는 떠 있다. e2e 를 돌리려면 `solution-serve-test` 를 다시 띄우고, **마이그레이션을 더했으면 먼저 재빌드**(0064 때 *"migration 64 … missing in the resolved migrations"* 로 기동이 거부됐다). ⚠ **fleet 테스트는 `--features serve,insecure-plaintext`** — 기능 없이는 gRPC 핸들러 스위트가 조용히 빠지고, 평문을 빼면 `fleet-serve.exe` 가 TLS 전용으로 덮인다. 상세 = project_state §다음 시작점.
〔이전〕 **#197 마감 → 다음 = ① 디자인 요청 16 동기화(Master) ② TASK-182 S2~S4(시안 없이 가는 서버 몫 — 소유자 이동 · 「사용」 두 층 · 게이트 포트 단위) ③ TASK-180 S13 화면 셋.** ⚠ S2 함정 = `enabled` 를 파생에서 빼기만 하면 화면이 되돌려 보내는 순간 파생이 오버라이드로 굳는다(이름을 가른다). 로컬 = docker `probe-postgres` · `probe-redis` up · `solution-serve-test` 종료(빌드가 막혀 kill 했다). 상세 = project_state §다음 시작점.

### my_state — 최근 결정/작업 메모 (#198 · #197)

- **#198 (2026-09-13)**: **Master 결정** — B59 = 승격만 걷고(ADR-071) 비교 · 배포 · 관제 규칙은 기본 기능이 선 뒤 일괄 재검토(B60) · 「라이브는 승격 게이트에서만」(ADR-070 A1) · 낱말 「존」 → 「영역」 · 화면 방침 = 시안은 참고, 계약과 기존 관용구 우선 · 통일성 판단은 AI 위임. 상세 = [세션로그 #198](session_logs/session_2026-09-13_001.md) §2.
- **#197 (2026-09-12)**: **Master 결정** — 범용 시드 = 로봇 모델 종류 7 마다 하나 · 운반물 추적/비추적 둘(HC-2026-09-12-001 Resolved) · 시뮬레이터 트리거 = 솔루션 시작 하나(ADR-070) · 규약은 설비 개체 포트 단독 · 「사용」만 배치가 덮는다(ADR-063 A1 · ADR-066 A3). 상세 = [세션로그 #197](session_logs/session_2026-09-12_003.md).

### my_state — 참조 세션 로그 행 (#198 · #197)

| **#198** | 2026-09-13 | **포트 축 완결 · ADR-071 · TASK-181/179/180 Done · 「영역」** → [session_2026-09-13_001.md](session_logs/session_2026-09-13_001.md) |
| **#197** | 2026-09-12 | **ADR-070 · TASK-181 S1~S5 · ADR-063 A1 · TASK-182 S1 · 디자인 회신 2판** → [session_2026-09-12_003.md](session_logs/session_2026-09-12_003.md) |

---

## #202 마무리 하베스트 이관분 (2026-09-16 · R1 — 최근 3세션 = #202·#201·#200 유지 · #199 원문 이관 · append-only)

### project_state — 활성 Task 셀 (#199)

**〔#199〕 TASK-178 Done — S1 솔루션 한 페이지(0065 `solution_rows` · `SolutionRow` · 선택 = URL · 「업데이트 가능」) · S2 편집기 오버레이 정리(「배치 · 오버레이」 두 칸 · 놓는 순서 = 고르기 → 도면 · 이동 잠금 · 「사용」 넷 · 위치 입력 · 포트 카드 순서)** · 멈춘 TASK-178 문서를 #196~#198 이 먼저 지은 것과 대조해 재범위 · `tsc -b` 오류 셋(#198 에서 0 으로 기록) 수정 · 관제 `OverrideSwitch` 이름 없는 스위치 수정. ▶ 다음 = **TASK-175 S1**.

### project_state — 상태 셀 (#199)

〔직전〕 **Green — #199(2026-09-13, 마감): TASK-178 재범위 → S1-a 서버(0065) → S1 한 페이지 → S2 편집기 → **TASK-178 Done** · 실측이 잡은 것 = `tsc -b` 가 #198 부터 빨간불(오류 셋 · 이제 실제 0) · MUI 7 `Switch` 입력 슬롯 병합(이름 · role 소실 · 관제 동반) · 늦은 `singleclick` · 로컬 게이트 = fmt/clippy 0 · solution default **299** · test-support **308** · tsc/eslint 0 · vitest **293** · e2e **99 통과** · 1 skip · 실패 2 = sw-packages(기존) · 커밋 7(코드 5 · 문서 2) 전부 `[skip ci]` · 마감 푸시 1회(#198 25건 포함) · **9/21 풀런 전 미검증 코드 커밋 = 66**(마지막 초록 `fdf8c5d6` 이후 · 의존성 변경 1 = `rust_xlsxwriter` #194) · 이번 세션의 크로스 OS 위험 없음(뷰 하나 · 클라 화면).**

### project_state — 마지막 갱신일 (#199)

〔직전〕 2026-09-13 (#199 마감 — TASK-178 재범위 → S1 · S2 → **TASK-178 Done** · `tsc -b` 오류 셋 · 관제 스위치 이름 + R1 하베스트(`my_state` 옛 표 포함). 상세 = [세션로그 #199](../members/lim8603/workspace/session_logs/session_2026-09-13_002.md).)

### project_state — 한 줄 상태 (#199)

**Build Phase — #199(2026-09-13, 마감): #195 에 멈춘 TASK-178 문서를 #196~#198 이 먼저 지은 것과 대조해 재범위 → S1 솔루션 한 페이지(0065 목록 행 뷰 · 선택 = URL · 「업데이트 가능」) · S2 편집기 오버레이 정리(배치 칸 첫 · 고르기 → 도면 · 이동 잠금 · 「사용」 넷 · 위치 입력) → **TASK-178 Done**. 실측이 `tsc -b` 빨간불(#198 기록 0)과 MUI 7 `Switch` 이름 소실(관제 동반)을 잡았다. 커밋 7 · 게이트 전부 그린 · 마감 푸시 1회.**

### project_state — 세션 흐름 bullet (#199)

- **#199 (2026-09-13) — 브리핑(미푸시 25 · CI 9/5 뒤 없음) → Master 「정리 안 된 문서부터」 → TASK-178 재범위 · TASK-179 머리 → 「계획대로」 → S1-a 서버(0065) → `tsc -b` 빨간불 발견(stash 로 HEAD 실측 · 인덱스 blob 으로 fix 분리) → S1 화면(실측으로 이름 줄 · 테두리 교정) → S2 편집기(블록 파일 + 앵커 스크립트) → e2e 가 스위치 이름 소실 · 늦은 `singleclick` 을 잡음 → 전 게이트 → 마감.** 〔함정〕 MUI 7 `Switch` 는 `slotProps.input` 에 role + aria-label 둘 다 · 같은 도면 재발행 = 409(e2e 는 원점 X 로 v2) · `rm -rf` 가 든 명령은 권한 거부 · 실패한 e2e 는 `e2e-layout-unit-*` 개체를 남긴다.

### project_state — 다음 시작점 (#199)

✅ **TASK-178 이 닫혔다 (#199)** — 솔루션 목록과 상세가 한 페이지가 됐고(선택 = URL · 행이 배경 @ 버전 · 「업데이트 가능」을 서버 파생 칸으로 말한다 · 0065), 편집기는 「배치 · 오버레이」 두 칸 · 이동 잠금 · 다섯 객체 「사용」 · 위치 입력을 얻었다. 문서가 #195 에 멈춰 있어 #196~#198 이 먼저 지은 절반을 **재범위로 걸러 냈다**(TASK-178.md §S1 · S2 재범위). 후속 후보 넷은 그 절의 「이번에 짓지 않는 것」.
⚠ **`tsc -b` 가 #198 부터 빨간불이었다** — #198 기록은 「0」이었다. 오류 셋을 고쳤고(`f673f1a1`), 이제 실제 0 이다. 게이트 숫자는 세션 시작에 HEAD 에서 한 번 다시 잰다.
⚠ **MUI 7 `Switch` 이름 함정** — `inputProps` 는 이름을, `slotProps.input` 단독은 role 을 잃는다 → 둘을 함께 적는다(knowledge_base #199). 관제 `OverrideSwitch` 도 이름 없는 스위치였다(`b3baf59d`).

### my_state — 활성 Milestone 셀 (#199)

〔직전〕 **MS-005/007/008 병행 — #199(2026-09-13, 마감): TASK-178 을 닫았다.** 문서가 #195 에 멈춰 있어 #196~#198 이 먼저 지은 절반을 재범위로 걸러 낸 뒤 S1(솔루션 한 페이지 · 0065 목록 행 뷰 · 선택 = URL) · S2(편집기 「배치 · 오버레이」 · 이동 잠금 · 「사용」 넷 · 위치 입력)를 지었다. 실측이 `tsc -b` 빨간불(#198 기록 0)과 MUI 7 `Switch` 이름 소실을 잡았다. ▶ 다음 = TASK-175 S1. 상세 = [세션로그 #199](session_logs/session_2026-09-13_002.md).

### my_state — 마지막 갱신일 (#199)

〔직전〕 2026-09-13 (#199 마감 — TASK-178 재범위 → S1 · S2 → Done + `tsc -b` 오류 셋 + 관제 스위치 이름 + R1 하베스트. 상세 = [세션로그 #199](session_logs/session_2026-09-13_002.md))

### my_state — 오늘의 세션 Intent 행 (#199)

| **#199** | 2026-09-13 | **브리핑(미푸시 25 · CI 9/5 뒤 없음) → 「정리 안 된 문서부터 · 계획대로」 → TASK-178 재범위(#196~#198 이 먼저 지은 것 대조) · TASK-179 머리 → S1-a 서버(0065 `solution_rows` · `SolutionRow`) → `tsc -b` 빨간불 발견 · fix 분리 → S1 솔루션 한 페이지 → S2 편집기 오버레이 정리 → e2e 가 스위치 이름 · 늦은 `singleclick` 을 잡음 → 전 게이트 → 마감** | TASK-178 · 0065 · SolutionsView/DetailView · LayoutEditorView/Canvas · OverrideSwitch · e2e 3 스펙 · 로케일 3종 · knowledge_base | ✅ **TASK-178 Done** · 커밋 7(코드 5 · 문서 2) `[skip ci]` · solution 299 + 308 · tsc/eslint 0 · vitest 293 · e2e 99 통과 · 1 skip · 실패 2 = sw-packages(기존) · 실측 스크린샷 4 · 마감 푸시 1회(#198 포함 32건) |

### my_state — 다음 시작점 (#199)

〔이전〕 **#199 마감 → 다음 = ① TASK-175 S1**(배경 에디터 화면 · S0 서버 계약 #188 Done · 3차 B 회신 #195 수신). ⚠ **로컬** — `solution-serve-test`(:8080) 는 마감 때 **껐다**. vite dev(:5173) · docker `probe-postgres` · `probe-redis` 는 떠 있다. e2e 를 돌리려면 `solution-serve-test` 를 `test-support,insecure-plaintext` 로 빌드해 다시 띄운다(0065 까지 든 바이너리). ⚠ **세션 시작에 `tsc -b` 를 한 번 잰다** — 기록된 숫자는 틀릴 수 있다(#198 → #199). ⏰ **9/21 CI 풀런 1회**(미검증 코드 커밋 66). 상세 = project_state §다음 시작점.

### my_state — 최근 결정/작업 메모 (#199)

- **#199 (2026-09-13)**: **Master 결정 둘** — 「정리 안 된 문서부터」(TASK-178 이 #195 에 멈춘 것 = 재범위가 먼저) · 「계획대로」(S1-a 서버 파생 칸 · S1 · S2 · 짓지 않을 넷). **AI 판단(Master #198 위임 범위)** — 행 액션 낱말 「복사」로 통일(시안 「복제」) · 삭제 아이콘 유지 · 목록 행은 `SolutionRow` 별도 타입(`Solution` 과 `RETURNING *` 일곱 곳 무변경) · 뷰는 열 명시. **교훈 3** — ⓐ 기록된 게이트 숫자는 HEAD 에서 다시 잰다(#198 「tsc 0」이 틀림) ⓑ 라이브러리가 넣는 기본 속성과 사용자 속성이 합쳐지는 방식은 소스로 확인한다(MUI 7 `Switch` — `inputProps` 는 덮이고 `slotProps.input` 은 대체한다) ⓒ 순서를 뒤집으면 이벤트 타이밍도 뒤집힌다(놓는 순간 도구가 바뀌어 늦은 `singleclick` 이 새 도구로 읽힌다).

### my_state — 참조 세션 로그 행 (#199)

| **#199** | 2026-09-13 | **TASK-178 재범위 → S1 · S2 → Done** — 0065 `solution_rows` · 솔루션 한 페이지 · 편집기 배치 칸 · 이동 잠금 · 「사용」 넷 · 위치 입력 · `tsc -b` 오류 셋 · MUI 7 `Switch` 이름 → [session_2026-09-13_002.md](session_logs/session_2026-09-13_002.md) |

## #203 마무리 하베스트 이관분 (2026-09-17 · R1 — 최근 3세션 = #203·#202·#201 유지 · #200 원문 이관 · append-only)

### project_state — 활성 Task 셀 (#200)

**〔#200〕 TASK-184 Done(ADR-072 링크는 방향 하나 · 0066 옛 양방향 → 쌍 `{id}~r`) · TASK-185 Done(ADR-066 결정 4 개체 포트 수 = 타입 · 0067 · `ports_mismatch` 은퇴) · 디자인 4차 요청(M1~M16 · 회신 대기) · ADR-066 통합본(개정 다섯 → 결정 10 + 한 줄 이력) · UX 규칙 22 개정 · 36 · 37. ▶ 다음 = **TASK-175 S1**.**

### project_state — 상태 셀 (#200)

〔직전〕 **Green — #200(2026-09-14, 마감): 디자인 4차 요청 작성 중 Master 판정 넷(링크 단방향 · 포트 수는 타입 · 끄기 ≠ 삭제 · 개발 용어 금지) → ADR-072 · ADR-066 통합본(결정 4) · UX 규칙 36 · 37 → **TASK-184 · TASK-185 Done**(0066 · 0067 · 개발 DB 실측) · 로컬 게이트 = fmt/clippy 0 · solution default **302** · test-support **311** · tsc/eslint 0 · vitest **293** · e2e **99 통과** · 1 skip · 실패 2 = sw-packages(기존) · 코드 커밋 5 + 문서 1 전부 `[skip ci]` · 마감 푸시 1회 · **9/21 풀런 전 미검증 코드 커밋 = 71** · 크로스 OS 위험 없음(0066 · 0067 = JSONB · serde 변환뿐).**

### project_state — 마지막 갱신일 (#200)

〔직전〕 2026-09-14 (#200 마감 — 디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · TASK-185 Done + R1 하베스트. 상세 = [세션로그 #200](../members/lim8603/workspace/session_logs/session_2026-09-14_001.md).)

### project_state — 다음 시작점 블록 (#200)

✅ **링크는 방향 하나다 (#200 · ADR-072 · TASK-184)** — `RouteLink.direction` 은퇴 · 옛 입력은 `route_links` 목록 한 자리에서 펼침(`{id}~r`) · 저장 422 · 0066(개발 DB 양방향 32 → 64 링크) · 편집기 새 링크는 한 방향 · 화살표는 60% 지점(반대 링크 쌍의 표현 = 디자인 질문 B).
✅ **개체 포트 수는 타입이 정한다 (#200 · ADR-066 결정 4 · TASK-185)** — 개체는 값만 · 다른 키 422 · 타입 저장이 개체 전부를 맞춘다 · 접점 걸린 칸 줄이기 409(개체 · 키 · 솔루션) · 타입 교체도 같은 규칙 · 0067(불일치 1 → 0 · `ports_mismatch` 은퇴) · 개체 화면 「＋ 포트」 · 「삭제」 · 띠 제거.
⚠ **ADR-066 은 통합본이다 (#200)** — 옛 인용 「Amendment N 결정 M」은 ADR 맨 아래 개정 이력 표로 새 자리를 찾는다(코드 주석은 그대로).
⚠ **Grep `glob` 필터 거짓 「없음」 (#200)** — `path` 로 좁히고 알려진 줄 하나로 검색을 검증한다.

### my_state — 활성 Milestone (#200)

〔직전〕 **MS-005/007/008 병행 — #200(2026-09-14, 마감): 디자인 4차 요청을 쓰던 중 Master 판정 넷이 나와 계약 둘을 끝까지 지었다.** TASK-184(ADR-072 링크 단방향 · 0066) · TASK-185(ADR-066 결정 4 개체 포트 수 = 타입 · 0067) Done · ADR-066 통합본 · UX 규칙 36 · 37. ▶ 다음 = TASK-175 S1. 상세 = [세션로그 #200](session_logs/session_2026-09-14_001.md).

### my_state — 마지막 갱신일 (#200)

〔직전〕 2026-09-14 (#200 마감 — 디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · 185 Done + R1 하베스트. 상세 = [세션로그 #200](session_logs/session_2026-09-14_001.md))

### my_state — 오늘의 세션 Intent 행 (#200)

| **#200** | 2026-09-14 | **디자인 4차 요청 → Master 판정 넷 → ADR-072 · ADR-066 통합본 → TASK-184 · 185 → 마감** | 0066 · 0067 · world · solution · 편집기 · 설비 | ✅ TASK-184 · 185 Done · 커밋 6 `[skip ci]` · e2e 99 · 〔#201 보충 — #200 마감이 이 행을 남기지 않았다〕 |

## #204 마무리 하베스트 이관분 (2026-09-17 · R1 — 최근 3세션 = #204·#203·#202 유지 · #201 원문 이관 · append-only)

### project_state 활성 Task #201

**〔#201〕 디자인 회신 반입(4차 M1~M16 ✅ · 🧭 기준정보 UX · CRUD) · **ADR-073 신설**(시뮬레이션과 실물은 접속 주소만 다르다 · ADR-070 A2) · **TASK-186 S1 · S2 Done**(배정 = 개체 id 하나 · 커미셔닝 시리얼 조인 결함 수정 · 0068 · 배정 탭 한 모양 · S3 → MS-006) · **TASK-187 In Progress**(S1 셀 배열 모드 · S2 포트 표시 한 조각 · S3 설비 세 칸 · S4 편집기 포트 값 + 타임아웃 한 줄 · S6 링크 쌍 · S8 규약 문장 Done · S5 · S7 · S9 남음) · TASK-188 Planned · 디자인 요청 19(ADR-071 동기화). ▶ 다음 = **TASK-187 S5 · S7 · S9**.**

### project_state 마지막 갱신일 #201

〔직전〕 2026-09-16 (#201 마감 — 디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8 + R1 하베스트. 상세 = [세션로그 #201](../members/lim8603/workspace/session_logs/session_2026-09-15_001.md).)

### project_state 현재 작업 스트림 #200

- **#200 (2026-09-14) — 브리핑 → Master 디자인 요청 16건 → 시안 · 구현 양쪽에 같은 문구 실사 → 원칙 · 계약 표 · 점검표로 요청서 → Master 교정(콤보 v 왼쪽 · 끄기 ≠ 삭제 · 「타임아웃」) + 판정(링크 단방향 · 포트 수 = 타입) → ADR-072 · ADR-066 통합본 → 「백엔드 계약 변경 지금」 → TASK-184(S1 core → S2 solution 0066 → S3 client → e2e 가 옛 계약 단언 1건을 잡음) → TASK-185(`follow_type` · 422/409 · 0067 · 오버레이 테스트 전용 타입) → 마감.** 〔함정〕 Grep `glob` 필터 거짓 「없음」 세 번(path 로 좁히고 알려진 줄로 검증) · clippy `items_after_statements`(테스트 안 보조 함수) · `cargo test` 는 첫 실패에서 멈춘다 → `--no-fail-fast`.

### my_state 활성 Milestone #201

〔직전〕 **MS-005/007/008 병행 — #201(2026-09-15~16, 마감): 디자인 회신을 반입하고 Master 판정으로 계약과 화면을 지었다.** ADR-073(로봇 배정 = 개체 하나 · 시뮬레이션과 실물은 접속 주소만 다르다) · TASK-186 S1 · S2 Done(커미셔닝 시리얼 조인 결함 · 0068 · 배정 탭) · TASK-187 S1~S4 · S6 · S8(셀 배열 모드 · 포트 표시 한 조각 · 설비 세 칸 · 편집기 포트 값 · 타임아웃 한 줄 · 링크 쌍). ▶ 다음 = TASK-187 S5 · S7 · S9. 상세 = [세션로그 #201](session_logs/session_2026-09-15_001.md).

### my_state 마지막 갱신일 #201

〔직전〕 2026-09-16 (#201 마감 — 디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8 + R1 하베스트. 상세 = [세션로그 #201](session_logs/session_2026-09-15_001.md))

### my_state 세션 Intent #201

| **#201** | 2026-09-15~16 | **디자인 회신 반입 → 로봇 배정 = 개체(ADR-073) → TASK-186 S1 · S2 → TASK-187 S1 · S2 · S3(설비 세 칸) · S8 · S6 · S4 → 마감** | 0068 · solution · world · SolutionDetailView · 설비 · 편집기 · 규약 · e2e | ✅ TASK-186 S1 · S2 · TASK-187 여섯 슬라이스 · 코드 커밋 11 `[skip ci]` · vitest 304 · 결함 셋(시리얼 조인 · 막힌 타입 포트 입구 · 놓자마자 고친 값 소실) · 마감 푸시 1회 |

## #205 마무리 하베스트 이관분 (2026-09-18 · R1 — 최근 3세션 = #205·#204·#203 유지 · #202 이하 원문 이관 · append-only)

### project_state 활성 Task #202

**〔#202〕 TASK-187 Done**(S5 편집 카드 한 틀 = `editorCards` · 공용 `CardRow` · id 편집 `rename` + 참조 batch · 위치 mm · 링크 시작 · 도착 콤보 + 「맵에서 집기」 · 경고 한 줄 / S7 여러 개 고르기 = `EditorSelection.ids` · Ctrl 클릭 · 「n개 선택」 · 공통 값 · 정렬 여섯 `nodeAlignment` / S9 게이트 tsc · eslint 0 · vitest 310 · e2e 신설 1 · 스크린샷 7) · TASK-188 Planned · 디자인 요청 19 회신 대기(icon-map §16 distribute 글리프 정정 얹음). ▶ 다음 = **B63(노드 제약 `bidirectional` · 고아 오버라이드 — Master 「반영 뒤 같이」) → TASK-188 → TASK-175 S1**.**

### project_state 상태 #201

〔직전〕 **Green — #201(2026-09-15~16, 마감): 디자인 회신 반입 → Master 판정(로봇 배정 = 개체 하나 · 로봇마다 포트는 실측 전까지 · 설비만 세 칸 · M2 = 편집기 저장 때 함께) → ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8 · 실측이 잡은 결함 셋(커미셔닝 시리얼 조인 = 검증된 배정이 Fleet 에 0대 · 설비 타입 카드의 포트 배열 입구가 막혀 있었다 · 놓자마자 고친 개체 포트 값이 저장에서 사라졌다) · 로컬 게이트 = fmt/clippy 0 · solution **303** · test-support **312** · tsc/eslint 0 · vitest **304** · e2e 전체 99 통과(S1 · S2 뒤 · 실패 2 = sw-packages 기존) + 이후 슬라이스마다 대상 스펙 전부 통과 · 코드 커밋 11 + 문서 전부 `[skip ci]` · 마감 푸시 1회 · **9/21 풀런 전 미검증 코드 커밋 = 82** · 크로스 OS 위험 없음(0068 = JSONB · 나머지 클라).**

### project_state 마지막 갱신일 #202

〔직전〕 2026-09-16 (#202 — TASK-187 S5 · S7 · S9 Done. 상세 = [세션로그 #202](../members/lim8603/workspace/session_logs/session_2026-09-16_001.md).)

### project_state 현재 작업 스트림 #201

- **#201 (2026-09-15~16) — 브리핑 → 디자인 회신 반입(11파일 · 📥 셋 · 7차 📥 누락 보충) → Master 「로봇 배정 = 개체 · 모르게」 → 실사가 커미셔닝 시리얼 조인 결함을 잡음 → ADR-073 · TASK-186~188 → 「TASK-187 까지만」 → TASK-186 S1 · S2(0068 · 배정 탭) → TASK-187 S1(`CellMode`) · S2(`PortLayout`) · S3(Master 「설비만 세 칸」 · 타입 포트 입구 결함) · S8 · S6(`linkDrawing`) · S4(Master 「편집기 저장 때 함께」 · e2e 가 소실 구멍을 잡음) → 마감.** 〔함정〕 프롭 이름 `valueOf` 는 `Object.prototype` 과 겹쳐 JSX 프롭 전체가 거절된다 · 컴포넌트 파일에서 순수 함수를 내보내면 `react-refresh/only-export-components` · 렌더 중 `ref.current = …` = `react-hooks/refs` · 새로 만든 테스트 개체는 정리 목록에 넣는다(FK 422).

### project_state 다음 시작점 ✅ 블록 #202 · #201

✅ **편집 카드 한 틀 · 여러 개 고르기 (#202 · TASK-187 S5 · S7 · S9 → Done)** — 다섯 카드가 `editorCards.tsx` 한 틀(머리 = 종류 · id 입력 · `trash` · 라벨 84 / 값 오른쪽 `CardRow` 공용 · 콤보 v 왼쪽 · 경고는 문제일 때만 한 줄) · id 편집 = `rename` 명령 + 참조 batch(노드 → 링크 시작 · 도착 · 포트 접점) · 중복 id 는 그 칸 오류 · 위치 mm · 링크 끝 콤보 + 「맵에서 집기」 · Ctrl 클릭 = `EditorSelection.ids` · 「n개 선택」 · 공통 값만 · 정렬 여섯(y 는 위가 크다). ⚠ icon-map §16 의 distribute 글리프 이름이 MUI 에 없어 `ViewColumn` · `ViewStream` 으로 대신 — 요청 19 에 정정 얹음. ⚠ e2e 함정 둘(id 변경 직후 프레임의 히트테스트 · 패널 클릭 스크롤로 캔버스 47px 밀림) = knowledge_base.

✅ **로봇 배정 = 개체 하나 (#201 · ADR-073 · TASK-186)** — 커미셔닝은 `instances` 를 시리얼로, 검증 · 0050 · 교체는 개체 id 로 다뤄 **검증된 배정이 Fleet 에 0대**였다(e2e 시드는 데모 솔루션이 있으면 건너뛰어 가려졌다 · CI 에 e2e 없음). id 조인 · `count` 은퇴(생성 · 수정 경로도 검증) · 0068(개발 DB 데모 `SIM-01/02` → id) · 배정 탭 = 콤보 하나에 모델로 묶인 로봇 + 칩. S3 접속 주소 = MS-006(소비처와 함께 · B64).

✅ **포트 표시는 한 조각 (#201 · TASK-187 S1 · S2)** — `CellArray.mode`(격자 / 하나씩 `P1`…) · `PortLayout` 을 타입 추가 · 설비 속성 · 편집기가 쓴다(기하 = 타입 셀 배열 · 꼬리만 자리마다).

✅ **설비만 세 칸 (#201 · S3 · Master)** — `MasterDetailLayout.aside` · `EquipmentUnitCard` · 개체 편집 다이얼로그 은퇴. ⚠ 타입 카드의 포트 배열이 읽기 전용이었다 — ADR-066 결정 4 의 유일한 입구가 막혀 있었다(고침). 손질 남음 = B62.

✅ **편집기 포트 값 · 타임아웃 한 줄 · 링크 쌍 (#201 · S4 · S6 · S8)** — 편집기에서 오프셋 · 통신 ID 를 고치고 편집기 저장이 개체에 먼저 쓴다(Master · `unitPortChanges`) · 타임아웃 = 단계 행 인라인(「오버라이드」 낱말 은퇴) · 반대 링크 쌍 = 오른쪽 5px 두 차선. ⚠ 저장 경로를 e2e 로 지나며 **놓자마자 고친 값이 사라지는 구멍**을 잡았다.

### my_state 활성 Milestone #202

〔직전〕 **MS-005/007/008 병행 — #202(2026-09-16, 마감): 이월 B61 을 이어서 TASK-187 을 닫았다.** 편집기 다섯 카드 한 틀(`editorCards` · 공용 `CardRow`) · id 편집 `rename` + 참조 batch · 위치 mm · 링크 끝 콤보 + 집기 · Ctrl 클릭 여러 개 고르기 + 정렬 여섯 · 게이트 그린 · 스크린샷 7. ▶ 다음 = B63 → TASK-188 → TASK-175 S1. 상세 = [세션로그 #202](session_logs/session_2026-09-16_001.md).

### my_state 마지막 갱신일 #202

〔직전〕 2026-09-16 (#202 마감 — TASK-187 S5 · S7 · S9 Done + R1 하베스트. 상세 = [세션로그 #202](session_logs/session_2026-09-16_001.md))

### my_state 세션 Intent #202

| **#202** | 2026-09-16 | **브리핑 → 「이전 세션에서 못 다한 작업 이어서」 = TASK-187 S5 · S7 · S9(B61) → 명령 층(`rename` · 여럿 삭제 · 정렬) → 캔버스 Ctrl 고르기 → `editorCards` 다섯 카드 한 틀 → 로케일 3벌 → e2e 갱신 + 신설(히트테스트 함정 둘 실측) → 스크린샷 7 → TASK-187 Done → 마감** | editorCards · editorSelection · nodeAlignment · CardRow · fieldStyles · editorCommands · LayoutCanvas · LayoutEditorView · portFields · icons · EquipmentUnitCard · 로케일 3종 · e2e 2 스펙 · knowledge_base 4 | ✅ **TASK-187 Done** · 커밋 2(코드 1 · 문서 1) `[skip ci]` · tsc/eslint 0 · vitest 310 · e2e 18 통과(layout-editor · equipments · protocols) · 스크린샷 7 · 마감 푸시 1회 |

### my_state 다음 시작점 #201 · #200

〔이전〕 **#201 마감 → 다음 = ① TASK-187 S5 · S7 · S9**(편집 카드 한 틀 · 여러 개 고르기 + 정렬). ② 🎨 요청 19 회신 ③ ⏰ 9/21 CI 풀런(미검증 코드 커밋 82). ⚠ **로컬** — `solution-serve-test` · vite 는 마감 때 껐다 · docker `probe-postgres` · `probe-redis` Up · 개발 DB 마이그레이션 **68**. e2e 는 `solution-serve-test` 를 `test-support,insecure-plaintext` 로 빌드해 띄운다(OTA 키는 `solution-sign-package keygen` 으로 새로). 상세 = project_state §다음 시작점.
〔이전〕 **#200 마감 → 다음 = TASK-175 S1** · 디자인 4차 회신 대기 · 9/21 풀런. 〔#201 보충 — #200 마감이 이 줄을 남기지 않았다〕

## #206 마무리 하베스트 이관분 (2026-09-18 · R1 — 최근 3세션 = #206·#205·#204 유지 · #203 이하 원문 이관 · append-only)

### project_state 활성 Task #203

**〔#203〕 TASK-188 In Progress**(S1 삭제 계약 Done `21ac8646` · S2 = 🧭 5차 a~h Done(`9226756e` · `d5f81ca5` · `d16d9ba2` — 행 끝 휴지통 · 「지금 꺼진 것」 알약 버튼 · 게이트 대상 요약 · 운반물 「위치」 값 · `rollback`) + 🧭 6차 a · b · d · e · h · i · j · k Done(`93706e48` — 「액션」 열 머리 · 지울 수 없는 행 = 꺼진 휴지통 + 사유(5차 「자리 비움」 되돌림) · 로봇 개체 편집 노드 콤보 · 셀 격자 요약 걷음 + ✕ · 치수 W · D · H · 「빈 …」 기본값 · SW 분류 열 제거 · 서명 · 상태 아이콘) · 남은 것 = S3 규칙 대조(포트 격자 폭 · RBAC 행렬 · `OrgCombo`) · 6차 g(배경 버전 탭 `edit` = TASK-175 뒤) · 지원 OS 집계) · **B63 종결**(`bidirectional` 은퇴 · 고아 오버라이드 = 승격이 지운다 · ADR-068 A3 · `d801da32`) · **디자인 회신 둘 반입**(🧭 5차 `4ca08587` · 🧭 6차 재발급판 `654cdcdd` · 계약 답 7 · `distribute-*` 인라인 SVG `4034fd0a`) · ⚠ **미수신** = 앞 판 「#203 회신」 표(`LayoutEditor` B63 · 계약 답 둘) + 요청 19 의 1~9 답 · 시안 5종 → 재발급 청함. ▶ 다음 = **TASK-188 S3 → TASK-175 S1 · B62**.

### project_state 상태 #203

〔직전〕 **Green — #203(2026-09-16~17, 마감): B63 종결(ADR-068 A3 · `bidirectional` 은퇴) → 디자인 🧭 5차 · 6차 반입 → TASK-188 S1 + S2(5차 a~h · 6차 8건) · 로컬 게이트 = solution 스위트 전체 · clippy/fmt 0 · tsc/eslint 0 · vitest **310** · e2e 7 스펙(robots · equipments · protocols · payloads · job-templates · work-instructions · fleet-monitor) 통과 · ⚠ `sw-packages.spec` 은 로컬 admin 이 Administrator 라 준비 단계 API(Developer 전용)에서 403 — 스펙 결함 · 코드 무관(B65) · 마이그레이션 0069 · 0070 · 코드 커밋 7 + 문서 커밋 `[skip ci]` · **9/21 풀런 전 미검증 코드 커밋 = 90** · 크로스 OS 위험 없음(Postgres 뷰 + 클라).**

### project_state 마지막 갱신일 #203

〔직전〕 2026-09-17 (#203 마감 — B63 종결 · 디자인 5차 · 6차 반입 · TASK-188 S1 · S2 + R1 하베스트. 상세 = [세션로그 #203](../members/lim8603/workspace/session_logs/session_2026-09-16_002.md).)

### project_state 다음 시작점 #203 조각

〔#203〕 ▶ ① B63 → 종결 · ② 요청 19 회신 → 5차 · 6차 수신(앞 판 미수신 → 재발급 청함).

### project_state 다음 시작점 ✅ 블록 #203

✅ **B63 종결 · 기준정보 CRUD 두 판 (#203 · ADR-068 A3 · TASK-188 S1 · S2)** — 노드 제약 `bidirectional` 은 소비처 0 · 데이터 0 이라 은퇴, 고아 운영 오버라이드는 **승격이 지운다**(새 라이브 오버레이에 본체가 없는 행 · 로봇 예외 · 감사 `overrides_dropped`). 삭제 계약 = 로봇 모델(개체 · 솔루션 배정 409) · 운반물 타입(개체 409) · 배경(참조 수 + 버전 폴더 회수) — 카운트 뷰 `maps_rows` · `robot_model_rows` · `payload_rows`(0069 · 0070). 화면 = 원장 삭제는 행 끝 휴지통 하나(막히면 꺼진 아이콘 + 사유 툴팁 · 6차가 5차의 「자리 비움」을 되돌렸다) · 마지막 열 「액션」 · 「지금 꺼진 것」 알약 버튼(되감기 줄) · 게이트 대상 요약(오버레이 넷 · SW 이름) · 운반물 「위치」 값 · 로봇 개체 편집 노드 콤보(오버레이 API · 추가는 직접 입력) · 치수 W · D · H · SW 상태 아이콘 다섯. ⚠ 디자인 「#203 회신」 표가 우리에게 오지 않았다(재발급 청함). ⚠ `sw-packages.spec` 은 admin 으로 Developer 전용 API 를 부른다 — 스펙 결함(B65). ⚠ 개발 DB 에 테스트 잔재(솔루션 10 · `t-*` 사용자 16) — 스위트가 치우지 않는다(B66).

### my_state 결정 메모 #202

- **#202 (2026-09-16)**: **AI 판단(화면 방침 #198 위임 범위)** — 노드 타입 콤보 없음(규칙 30 · 시안 「계약 준비 중 *」) · 「사용」 은 다섯 카드 맨 아래(M16 순서) · id 편집 = `rename` 명령 + 참조 batch(삭제 + 추가 아님) · 여러 개 고르기 = 영역 · 노드 · 링크 · 위치 mm · distribute 글리프는 MUI 에 없어 `ViewColumn` · `ViewStream` 대체 + 디자인 정정 청함 · 요청 밖 제거 없음(레일 `delete` · 「열기」 · 「비용」 유지). **교훈 2** — ⓐ 피처 재생성 직후 한 프레임의 OL 히트테스트는 옛 색인으로 새 목록을 읽는다(e2e 400ms · 제품 결함 아님) ⓑ 오른쪽 패널 클릭의 scroll-into-view 가 캔버스를 47px 민다(좌표는 누를 때마다 다시). **MUI select 접근 이름은 `SelectDisplayProps`**.

### my_state 결정 메모 #201

- **#201 (2026-09-15~16)**: **Master 결정** — 디자인 회신부터 · 로봇 배정 = 개체 배정 하나(「모르게」 · 수량 = 개체 수 · 시뮬 ↔ 실물 = 접속 주소뿐 · 로봇마다 포트는 실측 전까지) · 나머지 권고대로(구성 탭 머리 = 요약 띠 · 패키지 보관 없음 · 주소 = 파생 + 덮어쓰기) · 「TASK-187 까지만」 · 설비만 세 칸 · M2 = 편집기 저장 때 함께 · 노드 제약 · 고아 오버라이드 = 반영 뒤 같이. **AI 판단** — TASK-186 S3 보류(소비처 없음). **교훈** — 🧭 항목 계약을 지었으면 📥 를 남긴다 · 저장 경로는 e2e 로 지나간다(놓자마자 고친 값 소실) · 프롭 이름이 `Object.prototype` 과 겹치지 않게.

### my_state 결정 메모 #200

- **#200 (2026-09-14)**: **Master 판정 넷** — 링크 단방향(ADR-072) · 포트 수 = 타입(ADR-066 결정 4 · 전파 동의) · 끄기 ≠ 삭제 · 개발 용어 금지. 상세 = [세션로그 #200](session_logs/session_2026-09-14_001.md). 〔#201 보충〕

### my_state 이월 #202

- **#202 — B63(노드 제약 `bidirectional` · 고아 오버라이드 — 차례) · B62(설비 세 칸 손질 + 콤보 v 왼쪽) · 요청 19 회신(+ 항목 10) · TASK-188 · TASK-175 S1 · 9/21 풀런(83)**

### my_state 이월 #201

- **#201 — ~~TASK-187 S5 · S7 · S9~~(B61 → ✅ #202 종결)** · S3 손질(B62) · 노드 제약 `bidirectional` · 고아 오버라이드(B63 · Master 「반영 뒤 같이」) · TASK-186 S3 → MS-006(B64) · 디자인 요청 19 · TASK-188 · ⏰ 9/21 CI 풀런(82). SSOT = project_state §이월 백로그 표.

### my_state 이월 #199

- **#199 — TASK-178 후속 후보 넷**(「정책」 칸 = B60 · 노드 타입 칩 = 계약 없음 · 여러 포트 한 번에 잇기 = 선택 모델 · 링크 통행 칩 = 계약 셋) · ⏰ **9/21 CI 풀런**(미검증 코드 커밋 66 · 의존성 변경 1) · ⚠ 아래 #188 · #187 · #186 항목은 대부분 해소됐다(TASK-176 · 177 · 178 Done · ⓕ 은퇴 · 디자인 회신 대기 0) — 살아 있는 이월의 SSOT 는 project_state §이월 백로그 표다.

---

## #207 하베스트 이관분 (2026-09-20 · R1 — `my_state.md` 최근 3세션 = #207·#206·#205 유지 · #204 · #203 원문 이관 · append-only)

> `my_state.md` 만의 하베스트다. #206 마감이 project_state 만 걷어 갔고 **my_state 는 #205 에 멈춰 있었으므로**(마감 커밋 메시지는 sync 라고 적었다) 이 문서의 R1 은 한 회차 밀려 있었다. #207 이 #206 을 채우면서 밀린 분을 함께 옮긴다.

### 활성 Milestone — #204

〔직전〕 **MS-005/007/008 병행 — #204(2026-09-17, 마감): TASK-188 을 S3 · S4 · S5 로 닫고 디자인 회신(앞 판 여덟 + 계약 셋 답 반영 둘 + 🧭 운반물 원장)을 반입했다.** 행 액션 한 벌 `RowIconButton` 28 · 머리 회색 외곽선(테마) · RBAC 권한 × 역할 행렬 16행 · 작업지시서 행 휴지통 · 「교체」 = `swap` · 「치수(mm)」 · 「중량(kg)」 두 열 · 「액션」 가운데 · 규칙 38 · 39 · B67 · 📥 답 4(재활성화 = 탭 하나) · 시안 둘 삭제 · 게이트 그린. ▶ 다음 = TASK-175 S1 · B62 · B65 · B66 · B67 · ⏰ 9/21 풀런(미검증 92) · 핸들링 고정 어휘 = Master 결정. 상세 = [세션로그 #204](session_logs/session_2026-09-17_001.md).

### 활성 Milestone — #203

〔직전〕 **MS-005/007/008 병행 — #203(2026-09-16~17, 마감): B63 을 닫고 디자인 5차 · 6차를 반입해 TASK-188 을 두 판 지었다.** ADR-068 A3(고아 오버라이드 = 승격이 지운다) · `bidirectional` 은퇴 · 삭제 계약 셋 + 카운트 뷰(0069 · 0070) · 행 끝 휴지통 + 「액션」 열 · 「지금 꺼진 것」 알약 · 게이트 요약 · 운반물 「위치」 · 노드 콤보 · W · D · H · SW 아이콘 · 게이트 그린(sw-packages 스펙 결함 = B65). ▶ 다음 = TASK-188 S3 → TASK-175 S1 · B62. 상세 = [세션로그 #203](session_logs/session_2026-09-16_002.md).

### 마지막 갱신일 — #204

〔직전〕 2026-09-17 (#204 마감 — TASK-188 S3 · S4 · S5 Done · 디자인 회신 반입 · 규칙 38 · 39 · B67 + R1 하베스트. 상세 = [세션로그 #204](session_logs/session_2026-09-17_001.md))

### 마지막 갱신일 — #203

〔직전〕 2026-09-17 (#203 마감 — B63 종결 · 디자인 5차 · 6차 반입 · TASK-188 S1 · S2 + R1 하베스트. 상세 = [세션로그 #203](session_logs/session_2026-09-16_002.md))

## #207 마무리 하베스트 이관분 (2026-09-20 · R1 — `my_state.md` 최근 3세션 = #207·#206·#205 유지 · append-only)

### 오늘의 세션 Intent — #204

| **#204** | 2026-09-17 | **브리핑 → 미푸시 10 푸시 → TASK-188 S3(두 표 대조) · S4 → 디자인 회신 반입(앞 판 여덟 · 계약 셋 답 반영 · 🧭 운반물 원장 · 시안 둘 삭제) → TASK-188 S5 → Done → 마감** | RowIconButton · CrudTable · MasterDetailShell · theme · UsersView · WorkInstructions · Robot/PayloadInstancePanel · PayloadsView · 로케일 3종 · design/ · e2e 2 스펙 | ✅ TASK-188 Done · 커밋 6(코드 2 · 디자인 1 · 문서 3) `[skip ci]` · tsc/eslint 0 · vitest 310 · e2e 9 스펙 · 스크린샷 7 · 📥 답 4 · B67 · 마감 푸시 1회 |

### 오늘의 세션 Intent — #203

| **#203** | 2026-09-16~17 | **브리핑 → B63(실사 · Master 「본체가 사라질 때 오버라이드도」 → ADR-068 A3 · 은퇴) → 디자인 🧭 5차 반입 → TASK-188 S1 삭제 계약 → S2 5차 a~h → 🧭 6차 재발급판 반입 + 계약 답 7 → S2 6차 8건 → 마감** | solution overrides · maps · robot_models · payloads · CrudTable · RewindBar · PromotionGatePanel · RobotInstancePanel · CellArrayField · Sw 패널 셋 · design/ · e2e | ✅ B63 종결 · TASK-188 S1 + S2 두 판 · 코드 커밋 7 `[skip ci]` · vitest 310 · e2e 7 스펙 · ⚠ 「#203 회신」 표 미수신 · B65 · B66 신설 |


## #208 하베스트 이관분 (2026-09-20)

### my_state.md 활성 Milestone — #205 서사

〔직전〕 **MS-005/007/008 병행 — #205(2026-09-17~18, 마감): 디자인 반입 경로를 MCP 직접 읽기로 바꾸고 TASK-175(배경 편집기)를 S1 · S2 · S3 로 닫았다.** `features/background` 신설(보정 셋 = 서버 `apply` 와 같은 식 · id 문서 + 선택 · 선분 · 레이어 도구 · 스냅 · 버전 행 「편집」 · 저장 = v{n+1} 발행) · PNG 는 잠김(B68 신설 — 서버에 래스터 보정 발행 경로 없음) · 마감 직전 B65(`sw-packages` e2e = Developer 자리 + 세 탭) · B62(설비 세 칸 손질 넷) 종결 · 전체 e2e 106 통과. 디자인 회신 대기 = 요청 22(규약 §2). 상세 = [세션로그 #205](session_logs/session_2026-09-17_002.md).

## #209 다이어트 이관분 (2026-09-21 · Master 「현 상황만 깔끔하게」 — 완료 서사 · 종결 행 · 세션별 포인터를 원문 그대로 · append-only)

### 핵심 필드 — 활성 Milestone

| 활성 Milestone | **MS-005 Fleet · MS-007 Solution Client · MS-008 오더·SW 축 — 3개 병행.** 〔MS-008〕 **TASK-172 운영현황 하루 이력 — 완주 (#170, ADR-056)**: 서버 SQLite 이벤트 인덱스에서 오늘(달력일) 창을 집계·페이지하고, 보존 축(mcap 24h 재생 / ops 30d 집계)이 되감기 바 톱니 다이얼로그로 화면까지 닿았다. **TASK-064 agent 축 Done (#157)** · **TASK-066 오더 축 Done (#159)** · **TASK-067 실3프로세스 Done (#174)**(슬라이스 A·B·C·F1·F2 — 브로커 토픽 ACL 은 결정된 보류 RSK-015). 〔MS-007〕 **Solution Client In Progress** — TASK-160 SW 세 영역 화면(#166 B46-B 까지), TASK-060 관제 뷰, TASK-059 레이아웃 편집기. 〔MS-005〕 **TASK-170 재시작 복구 S0~S5 Done**(ADR-051) · **TASK-171 conduit Phase 1·2 코어 닫힘**(#163) · **B20 로봇 fault 축**(#167~#169, ADR-054·055). |

### 핵심 필드 — 활성 Task

| 활성 Task | **〔#207〕 디자인 🧭 지시 반입(시안 열하나 · 계약 요청 없음) + B55 · B48 종결 + HEAD 적색 2건 정정** — 목록 한 규격 · 격자 선택 한 조각은 구현 몫만 **B70** 으로 세웠다(공용 표가 DataGrid 라 공통 규격 대부분이 이미 성립 · 남는 넷 = 규약 목록 격자화 · 배지 걷기 · SW 열 폭 · 다중 선택 격자). 〔직전 #206 마감〕 B 시리즈 넷 종결 — B69 · B67 · B68 · B66 + ADR-074 고정 어휘 + 디자인 두 판 반입(요청 22 · 23) · 개발 DB purge 248건(잔재 0)**(운반물 칸 이름 둘 · SW 계열 `os_list` 집계 + 배너 읽기 칸 · 래스터 「보정만」 편집기 + `republish` · 테스트 DB 가드 + purge `t-`) · **디자인 반입**(요청 22 회신 = 규약 §2 · `BackgroundEditor` 손질 다섯 · 40 KB 시안은 채팅으로 옴) · **요청 23 발행**(운반물 칸 이름 시안 · 푸시 완료 · Master 「동기화」 차례). **+ ADR-074 고정 어휘 Done**(`0cb57610` · 0072) · **purge 후속**(`sw-instances` 강제 삭제 · `f8cc402f` — Master 가 `--apply` 재실행). ▶ 다음 = **Master: purge 재실행 · 디자인 동기화(요청 23 + 「직접 입력…」 걷기) · ⏰ 9/21 풀런** · 그 뒤 = 백로그 표에서 고른다(B60 묶음 · 임포트 위저드 회전 칸). **〔#205〕 B65 · B62 종결**(`sw-packages` e2e = 부트스트랩 Developer 자리 + 세 탭 화면을 따른다 · 설비 세 칸 손질 = 속성 격자 카드 폭 기준(두 칸 보장) · 머리 칩 줄바꿈 · 행 안 조직 콤보 · 「개체 추가 · 타입」 제목) · **TASK-175 Done — S1 · S2 · S3**(배경 편집기 = 페이지 교체형 · 보정 셋 · **벡터 편집**(선택 · 선분 + 스냅 · 레이어) · 버전 행 「편집」 · 「저장」 = v{n+1} 발행 · 닫기 확인 · PNG 잠김 = **B68 신설**) · **디자인 반입 경로 = Claude Design MCP 로 `outbox/` 직접 읽기**(Master 승인 · `design/design_import.py` · 시안 30파일 주입 세 줄 제거 · 요청 22). ▶ 다음 = **B69(운반물 칸 이름 — Master #205 결정) · B66 · B67 · B68 · ⏰ 9/21 풀런 · Master 결정(고정 어휘 여부)**. **〔#204〕 TASK-188 Done**(S5 = 🧭 운반물 원장 — 「치수(mm)」 · 「중량(kg)」 두 열 · `mm` 꼬리 걷음 · 「액션」 가운데 · 속성 라벨 대문자 변환 은퇴 / S3 = RBAC 권한 × 역할 행렬 한 표 · 행 액션 한 벌 `RowIconButton` 28 · 「교체」 = `swap` 아이콘(`CrudTable.rowActions`) · 머리 글자 버튼 = 회색 외곽선(테마 `outlined + inherit`) · 「새 버전 발행」 채운 primary · 작업지시서 행 휴지통 · `OrgCombo` = 이미 한 키 · 설비 타입 다이얼로그 폭 = 구현엔 결함 없음 실측 / S4 로컬 게이트 그린) · 규칙 38 · 39 · **B67 신설**(SW 지원 OS 서버 집계). ▶ 다음 = **TASK-175 S1 · B62 · B65 · B66 · B67 · ⏰ 9/21 풀런(미검증 91)**. 〔#203 원문 = [state_archive.md](state_archive.md) `#206 마무리 하베스트 이관분`〕 〔#202 원문 = [state_archive.md](state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#201 원문 = [state_archive.md](state_archive.md) `#204 마무리 하베스트 이관분`〕 〔#200 원문 = [state_archive.md](state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 원문 = [state_archive.md](state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#198 원문 = [state_archive.md](state_archive.md) `#201 마무리 하베스트 이관분`〕 〔#197 원문 = [state_archive.md](state_archive.md) `#200 마무리 하베스트 이관분` · #196 · #195 · #194 = `#199 마무리 하베스트 이관분`〕 |

### 핵심 필드 — 상태

| 상태 | **Green — #207(2026-09-20): 디자인 반입 `9a8ac030`(시안 열하나 바이트 일치 · 얹을 글 한 절) → B55(`FleetView` 응답 순서 보호) → 위저드 회전 칸 종결(시안에 그 장치가 없다) → B48(`ci.yml` Linux 전용 `solution-db` 잡) → **로컬 재현이 HEAD 적색 2건을 잡아 `MIGRATION_COUNT` 70 → 72 정정**. 게이트 = fmt · clippy 넷 · build · workspace 테스트 · serve 셋 · **실 postgres 통합 308건** 전부 0 · 클라 tsc 0 · eslint 0 · vitest 330.** 〔직전〕 **Green — #206(2026-09-18, 마감): B69 `6da23e88` → B67 `e0de4140`(0071) → 디자인 반입 `8ddaf2e9` + CLAUDE.md 반입 절차(curl/strip 은퇴) → B66 `9a424540`(가드 · purge) → 요청 23 `6761b8d4`(푸시 1회 `[skip ci]`) → B68 서버 `eb9c10b3` + 클라 `fe1bcbca`. 로컬 게이트 = 통합 스위트(ota · list_contract · sw_instances · authz_sweep · map_versions · auth) 실 테스트 DB 그린 · fmt/clippy 0 · tsc/eslint(전체) 0 · vitest 330 · e2e payloads 4 · sw-packages 2 · backgrounds 6 · background-editor 3 · 스크린샷 4 · **9/21 풀런 전 미검증 코드 커밋 ≈ 103** · 크로스 OS 위험 = 없음(Postgres 뷰 0071 + Rust 경로 조작은 기존 `FsPath::join` 관용구).** 〔직전〕 **Green — #205(2026-09-17~18, 마감): Claude Design MCP 읽기 실측 → 반입 경로 개정(CLAUDE.md · 메모리 · 요청 22 · 시안 30파일 원본화 = 캔버스 크기 30/30 일치 · 96 KB 한 파일 바이트 일치) → **TASK-175 S1 · S2 · S3 → Done**(`features/background` 신설 · 보정 계산 = 서버 `apply` 와 같은 식 · OL 벡터 미리보기 · 스냅샷 이력 · 저장 · 닫기 확인 · 복귀 선택 · **id 문서 + 선택 · 선분 · 레이어 도구 · 스냅 · 버전 행 「편집」**) · 로컬 게이트 = tsc/eslint 0 · vitest **330** · e2e **28**(backgrounds · background-editor 3 · layout-editor · 버전 탭 셋) → **B65 · B62 종결**(스펙 = Developer 자리 + 세 탭 · 설비 세 칸 손질 넷) · **e2e 전체 106 통과 · skip 1**(실 order-sim 무대 · `sw-packages` 성공 경로 포함 = 픽스처 OTA 키로 기동) · 스크린샷 14 · 서버 변경 없음 · 코드 커밋 6(feat 3 · refactor 1 · test 2) + 문서 커밋 전부 `[skip ci]` · 마감 푸시 1회 · **9/21 풀런 전 미검증 코드 커밋 = 98** · 크로스 OS 위험 없음(클라).** 〔직전〕 **Green — #204(2026-09-17, 마감): 미푸시 10 푸시(`[skip ci]`) → TASK-188 S3 · S4 Done(두 표 대조 · RBAC 행렬 · 행 아이콘 한 벌 · 회색 외곽선 머리 · 작업지시서 행 삭제) → **디자인 회신 반입**(앞 판 재발급 여덟 + 계약 셋 답 반영 둘 + 🧭 운반물 원장 · 시안 7 + 규약 · `PromoteView` · `PromotionGateDialog` 삭제 · 📥 답 4) → **TASK-188 S5**(🧭 운반물 원장) → TASK-188 Done · 로컬 게이트 = tsc/eslint 0 · vitest 310 · e2e 9 스펙 통과 · 스크린샷 7 · 서버 변경 없음 · 코드 커밋 2 `[skip ci]` · 문서 커밋 `[skip ci]` · 마감 푸시 1회 · **9/21 풀런 전 미검증 코드 커밋 = 92** · 디자인 회신 대기 없음.** 〔#203 원문 = [state_archive.md](state_archive.md) `#206 마무리 하베스트 이관분`〕 〔#201 원문 = [state_archive.md](state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#200 원문 = [state_archive.md](state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 원문 = [state_archive.md](state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#198 원문 = [state_archive.md](state_archive.md) `#201 마무리 하베스트 이관분`〕 〔#197 원문 = [state_archive.md](state_archive.md) `#200 마무리 하베스트 이관분` · #196 · #195 = `#199 마무리 하베스트 이관분`〕 |

### 핵심 필드 — 마지막 갱신일

| 마지막 갱신일 | 2026-09-20 (#207 — 디자인 🧭 지시 반입 · B55 · B48 종결 · B70 신설 · HEAD 적색 2건 정정. 상세 = [세션로그 #207](../members/lim8603/workspace/session_logs/session_2026-09-20_001.md)) 〔직전〕 2026-09-18 (#206 마감 — B69 · B67 · B68 · B66 종결 · 디자인 반입 · 요청 23. 상세 = [세션로그 #206](../members/lim8603/workspace/session_logs/session_2026-09-18_001.md).) 〔직전〕 2026-09-18 (#205 마감 — 디자인 MCP 반입 경로 · TASK-175 Done(S1 · S2 · S3) · B68 신설 · B65 · B62 종결 + R1 하베스트. 상세 = [세션로그 #205](../members/lim8603/workspace/session_logs/session_2026-09-17_002.md).) 〔직전〕 2026-09-17 (#204 마감 — TASK-188 S3 · S4 · S5 Done · 디자인 회신 반입(앞 판 여덟 수령) · 규칙 38 · 39 · B67 + R1 하베스트. 상세 = [세션로그 #204](../members/lim8603/workspace/session_logs/session_2026-09-17_001.md).) 〔#203 원문 = [state_archive.md](state_archive.md) `#206 마무리 하베스트 이관분`〕 〔#202 원문 = [state_archive.md](state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#201 = [state_archive.md](state_archive.md) `#204 마무리 하베스트 이관분`〕 〔#200 원문 = [state_archive.md](state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 원문 = [state_archive.md](state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#197 이하 원문 = [state_archive.md](state_archive.md)〕 |

### 핵심 필드 — 참조 세션 로그

| 참조 세션 로그 | session_2026-09-20_001.md (#207) · session_2026-09-18_001.md (#206) · session_2026-09-17_002.md (#205) · session_2026-09-17_001.md (#204) · session_2026-09-16_002.md (#203) · session_2026-09-16_001.md (#202) · session_2026-09-15_001.md (#201) · session_2026-09-14_001.md (#200)

### 한 줄 상태 (#200~#202 + 포인터)

#### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — #202(2026-09-16): 이전 세션의 이월(B61)을 이어서 **TASK-187 을 닫았다** — 편집기 다섯 카드가 한 틀(머리 = 종류 · id 입력 · `trash` · 라벨 84 / 값 오른쪽 · 콤보 v 왼쪽 · 경고는 문제일 때만 한 줄)이 됐고, id 편집이 참조를 함께 고치며, Ctrl 클릭으로 같은 종류를 여럿 골라 공통 값과 정렬 여섯을 쓴다. 게이트 그린 · 브라우저 실측 7장.**

**Build Phase — #201(2026-09-15~16, 마감): 디자인 4차 회신과 🧭 기준정보 요청을 반입하고 구현 답을 썼다. Master 판정 — 로봇 배정은 실행 모드와 무관한 **개체 배정 하나**(시뮬레이션과 실물은 접속 주소만 다르다 · ADR-073) · 설비 페이지만 세 칸 · 편집기에서 고친 개체 값은 편집기 저장 때 함께. TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8 을 지었고, 실측이 결함 셋을 잡았다(커미셔닝 시리얼 조인 · 막힌 타입 포트 입구 · 놓자마자 고친 값 소실). 코드 커밋 11 · 게이트 그린 · 마감 푸시 1회.**
**Build Phase — #200(2026-09-14, 마감): 디자인 4차 요청(마스터 16건 → 원칙 · 계약 표 · 점검표)을 쓰던 중 Master 판정 넷 → **ADR-072**(링크 = 방향 하나 · 양방향 = 쌍 — 묻지 않고 AI 가 정했던 칸) · **ADR-066 통합본**(개정 다섯 → 결정 10 + 한 줄 이력 · 결정 4 = 개체 포트 수는 타입이 정하고 전파) · UX 규칙 36 · 37 → **TASK-184 · TASK-185 Done**(0066 · 0067). 옛 계약을 단언하던 테스트 둘을 새 계약으로 고쳤다. 커밋 6 · 게이트 전부 그린 · 마감 푸시 1회.**
〔#199 한 줄 상태 원문 = [state_archive.md](state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#198 한 줄 상태 원문 = [state_archive.md](state_archive.md) `#201 마무리 하베스트 이관분`〕 〔#197 한 줄 상태 원문 = [state_archive.md](state_archive.md) `#200 마무리 하베스트 이관분`〕 〔#196 · #195 한 줄 상태 원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`〕 〔#193 한 줄 상태 원문 = [state_archive.md](state_archive.md) `#196 마무리 하베스트 이관분` · #192 = [state_archive.md](state_archive.md) `#195 마무리 하베스트 이관분` · #191 = `#194 마무리 하베스트 이관분` · #190 = `#193 마무리 하베스트 이관분` · #189 = `#192 마무리 하베스트 이관분` · #188 = `#191 마무리 하베스트 이관분` · #187 = `#190 마무리 하베스트 이관분` · #186 = `#189 마무리 하베스트 이관분` · #185 = `#188 마무리 하베스트 이관분` · #184 = `#187 마무리 하베스트 이관분` · #183 = `#186 마무리 하베스트 이관분` · 상세 2단락 = `#185 마무리 하베스트 이관분`〕

### 현재 작업 스트림 (#206~#149 · 세션별 줄 전부)

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **#206 (2026-09-18) — 브리핑 → Master 「B 시리즈 진행하자」 → B69(라벨) → B67(0071 `os_list` · 배너) → 디자인 반입(규약 §2 · `BackgroundEditor` 손질 다섯 · 40 KB 는 채팅 · 60 KB 는 디스크) → B66(테스트 DB 가드 · purge `t-`) → 요청 23 → B68(서버 `republish` + 틀 · 클라 「보정만」 · 타일 바탕) → Master 「고정 어휘는 어제 정했다」 → 기록 대조 · 물음 → ADR-074(두 칸 코드 · 0072 · 콤보만) → purge 세 번(설치본 누락 · 같은 엔티티 순서 → 두 바퀴) 248건 · 잔재 0 → 요청 23 회신 반입 → 마감.** 〔함정〕 clippy 는 커밋 전에(B66 커밋의 `map_unwrap_or`) · `cargo test --features test-support` 는 실행 중 serve-test.exe 를 재링크하려다 os error 5(features 없이 돌리거나 서버를 내린다) · 통합 스위트에 `--lib` 필터를 같이 주면 0 passed · e2e `/versions` 기본 정렬 오름차순 · 「구현에 없다」는 코드로 확인(「맞출 각도」 칸은 있었다) · 디자인은 로컬을 읽는다(요청 푸시 불필요).
- **#205 (2026-09-17~18) — 브리핑 + Master 「클로드 디자인 mcp 확인」 → `mcp__claude_design__*` 읽기 실측 → Master 「권고 처리하고 작업시작」 → 시안 30파일 주입 세 줄 제거(캔버스 크기 대조) · `design_import.py` · CLAUDE.md §디자인 소통 채널 · 요청 22 → TASK-175 S1(실사 에이전트 → `crs.ts` + 단위 테스트 → 이력 · 소스 훅 → OL 캔버스 → 편집기 화면 → 라우트 · 진입 · 복귀 → e2e 신설 → 스크린샷 6) → Master 「이어서하자」 → **S2**(id 문서 `backgroundDoc` → 캔버스 도구(OL `Draw` · `Modify` · `Snap`) → 패널 셋 → 버전 행 「편집」 → e2e 둘째 스펙 → 스크린샷 4).** 〔함정〕 큰 MCP 결과만 디스크에 떨어진다(작은 파일은 받아 적게 되므로 URL curl + `strip`) · 서버 포맷 리터럴은 대문자 `PNG`(소문자 비교로 래스터가 열렸다 — 스펙이 잡기 전에 실사로) · 편집기에서 돌아온 선택은 목록 **페이지** 밖이면 사라진다(이름 필터 동반) · effect 안 `setState` 는 린트 거절 → 초기 상태로 · 픽셀 클릭으로 배율을 재면 오차가 곱해진다(끝점 스냅) · 「한 번만 하기」를 기억하는 ref 는 개발 모드 재마운트를 넘어 살아남는다(자원을 만들 때 함께 지운다) · OL `Draw` 는 첫 클릭에 같은 점 둘로 `geometryFunction` 을 부르고 `drawstart` 는 **그 뒤**에 온다 · 새 OL 모듈을 들인 뒤 첫 e2e 는 vite 의존성 재최적화로 한 번 빈 화면을 본다(다시 돌리면 통과) · 서버 문서의 레이어 순서는 이름순이다(도면 순서 아님). → Master 「B65, B62 처리하고 세션마감」 → B65(403 이 가리고 있던 둘째 결함 = 세 탭 개편을 스펙이 못 따라옴) · B62(스크린샷으로 격자 식을 한 번 더 고침 — 한 칸으로 쌓이면 개체 목록이 밀린다) → 전체 e2e 106 → 마감 · R1 하베스트.
- **#204 (2026-09-17) — 브리핑 → 미푸시 10 푸시 → TASK-188 S3(두 표 대조 → `RowIconButton` 한 벌 · 테마 회색 외곽선 · RBAC 행렬 16행 · 작업지시서 행 휴지통 · `swap` 아이콘) · S4 게이트 → 디자인 회신 반입(앞 판 여덟 + 계약 셋 답 반영 둘 + 🧭 운반물 원장 · 📥 답 4 · 시안 둘 삭제) → TASK-188 S5(「치수(mm)」 · 「중량(kg)」 · 「액션」 가운데 · 라벨 대문자 은퇴) → TASK-188 Done → 마감.** 〔함정〕 `useCrudEditDialog.openDelete` 는 상세 GET 이 중첩(`PackDetail`)이면 행이 아닌 것을 지운다(e2e 가 잡음) · 프롭 이름이 컨텍스트 상수와 충돌 · typed i18n 은 계산한 키 거절 · 스크립트 `str.format` 에 JSX `{}` 금지 · 스크린샷이 「치수(MM)」 대문자 변환을 잡음.
- **#202 (2026-09-16) — 브리핑 → Master 「이전 세션에서 못 다한 작업 이어서」 = TASK-187 S5 · S7 · S9 → 명령 층(`rename` · `deleteItemsCommand` · `nodeAlignment`) → 캔버스 여러 개 고르기 → `editorCards`(다섯 카드 한 틀) → 로케일 3벌 → e2e 갱신 + 신설(히트테스트 함정 둘 실측) → 스크린샷 7 → TASK-187 Done.**
- **#201 (원문 = [state_archive.md](state_archive.md) `#205 마무리 하베스트 이관분`, R1 — 최근 3세션 = #205·#204·#203)** — 디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8.
- **#200 (원문 = [state_archive.md](state_archive.md) `#204 마무리 하베스트 이관분`, R1 — 최근 3세션 = #204·#202·#201)** — 디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · 185 Done.
- **#199 (원문 = [state_archive.md](state_archive.md) `#202 마무리 하베스트 이관분`, R1 — 최근 3세션 = #202·#201·#200)**
- **#198 (원문 = [state_archive.md](state_archive.md) `#201 마무리 하베스트 이관분`, R1 — 최근 3세션 = #201·#200·#199)** — 포트 축 완결 · ADR-071 · TASK-179 · 181 Done · 낱말 「영역」.
- **#197 (원문 = [state_archive.md](state_archive.md) `#200 마무리 하베스트 이관분`, R1 — 최근 3세션 = #200·#199·#198)** — 시뮬레이터 트리거 실사 → ADR-070 · 규약 소유자 이전(ADR-063 A1) · 양방향 규약(TASK-182 S1).
- **#196 (원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`, R1 — 최근 3세션 = #199·#198·#197)** — 솔루션 섹션 이름 정정 + TASK-180 S8~S11.
- **#195 (원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`, R1)** — 3차 시안 요청 회차 · TASK-180 S1~S7 · S12 · TASK-178 S0 ①.
- **#193 (원문 = [state_archive.md](state_archive.md) `#196 마무리 하베스트 이관분`, R1 — 최근 3세션 = #196·#195·#194)** — TASK-177 S1 공통 조각 + S2 넷 화면 정합 → TASK-177 Done.
- **#192 (원문 = [state_archive.md](state_archive.md) `#196 마무리 하베스트 이관분`, R1)** — TASK-176 완주(다이얼로그 · 안내 드로어 · 주문 프레임 · 「잠김」 칩 · 브레드크럼) + TASK-177 S0 서버 정합(0053).
- **#191 (원문 = [state_archive.md](state_archive.md) `#194 마무리 하베스트 이관분`, R1 — 최근 3세션 = #194·#193·#192)** — 디자인 회신 16파일 반입 + TASK-176 설비 슬라이스(0051 · 포트 배열) + 배경 슬라이스(0052).
- **#190 (원문 = [state_archive.md](state_archive.md) `#193 마무리 하베스트 이관분`, R1 — 최근 3세션 = #193·#192·#191)** — design-context 정리 · 검수 10건 판정 · 결정 4(보관 · enable · 버전 설명 제거 · 접두어 전역) · TASK-176 로봇 슬라이스.
- **#189 (원문 = [state_archive.md](state_archive.md) `#192 마무리 하베스트 이관분`, R1 — 최근 3세션 = #192·#191·#190)** — 디자인 3판 + 후속 2판 반입 · ADR-067 · 역할 부여 규칙 · TASK-176 사용자/조직/운반물 화면 · TASK-177/178 신설.
- **#188 (원문 = [state_archive.md](state_archive.md) `#191 마무리 하베스트 이관분`, R1 — 최근 3세션 = #191·#190·#189)** — 디자인 2차 요청 3분할(A·B·C) + ADR-064/065/066 + TASK-175 S0 · TASK-176 서버 계약(0046·0047) + A 회신 반입.
- **#187 (원문 = [state_archive.md](state_archive.md) `#190 마무리 하베스트 이관분`, R1 — 최근 3세션 = #190·#189·#188)** — TASK-174 후속 ⓐ~ⓔ · 디자인 1차 수정 반입 · 배경 버전 핀 0045 · ADR-064 · TASK-175/176 신설.
- **#186 (원문 = [state_archive.md](state_archive.md) `#189 마무리 하베스트 이관분`, R1 — 최근 3세션 = #189·#188·#187)**
- **#185 (원문 = [state_archive.md](state_archive.md) `#188 마무리 하베스트 이관분`, R1 — 최근 3세션 = #188·#187·#186)** — 디자인 회신 17파일 반입 + 「이재」·「적재」 라벨 결정 + git 인덱스 복구·푸시.
- **#184 (원문 = [state_archive.md](state_archive.md) `#187 마무리 하베스트 이관분`, R1 — 최근 3세션 = #187·#186·#185)** — 클라이언트 전수 코드리뷰 + 결함/경고 4건 수정(5a654063, Gemini 실험 세션).
- **#183 (원문 = [state_archive.md](state_archive.md) `#186 마무리 하베스트 이관분`, R1 — 최근 3세션 = #186·#185·#184)** — ADR-063 Accepted(규약 = 고객사 조직 기준정보) + Master 시안 검수 3건 + ADR-060 Slice 2 포트 소유 Done · e2e 11.
- **#182 (원문 = [state_archive.md](state_archive.md) `#185 마무리 하베스트 이관분`, R1 — 최근 3세션 = #185·#184·#183)** — ADR-062 설비 세 층 확정 + TASK-173 S1·S2·S3 완주 · e2e 50.
- **#180 (원문 = [state_archive.md](state_archive.md) `#185 마무리 하베스트 이관분`, R1)** — ADR-061 직접 통신 프로파일 모델 + Security green + CI 백로그 #166~#179 크로스OS 그린.
- **#179 (원문 = [state_archive.md](state_archive.md) `#183 마무리 하베스트 이관분`, R1 — 최근 3세션 = #183·#182·#180)**
- **#178 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#175 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#174 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#173 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#171 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#170 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#169 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#168 (원문 = [state_archive.md](state_archive.md) `#171 마무리 하베스트 이관분`, R1 — 최근 3세션 = #171·#170·#169)** — B20 프론트 관통(알람 탭 「활성」 필터) + VDA5050 논의 종결 + TASK-067 슬라이스 C(콘솔 합류·실 알람 end-to-end) + 실사용 발견 결함 4건 배치 수정.
- **#167 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1 — 최근 3세션 = #170·#169·#168)** — 로봇 fault 축 B20 착수: 알람 계약 배선 백엔드 6크레이트 관통(ADR-054 · `FleetUpdate.alarms`+`RobotLive.alarm_grade` · 첫 AlarmCleared 발행자 · conduit 첫 발행자 · tracer `conduit_alarms`).
- **#166 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1)** — TASK-160 B46-B 강제 종료 액션 관통(`CONTROL_FORCE_STOP` verb · `kill_matching` pid kill · `POST /force-stop` developer · 개체 결속 409 · 확인 다이얼로그 · 실 hung 프로세스 브라우저 관통).
- **#165 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1)** — TASK-170 S3b+S3+S5 → S0~S5 Done · ADR-051(SQLite durable · 미션 재구성 명시 진행도·fan-in · 실 프로세스 재시작 "restored 12 orders, 12 missions").
- **#164 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1)** — TASK-067 슬라이스 A+B(3서버 mTLS 왕복 `run-local-stack.ps1` · conduit MQTT 로봇 실배선 ADR-053 · F1 Windows ephemeral 포트 충돌 · F2 mTLS 미강제).
- **#163 (원문 = [state_archive.md](state_archive.md) `#167 마무리 하베스트 이관분`, R1 — 최근 3세션 = #166/#167·#165·#164)** — B2 = conduit MQTT+protobuf 전송 실배선(워크스페이스 최초 실 MQTT·`MqttConduitAdapter`/`MqttConduitRobot`·연결방향 역전) + 앱-레벨 ack + mTLS + 오더 래퍼 전선 + adapter I/O 전용 스레드 → Phase 2 코어 닫힘.
- **#162 (원문 = [state_archive.md](state_archive.md) `#165 마무리 하베스트 이관분`, R1)** — conduit Phase 0 심(ADR-052·capability 축·`recovery_policy_for` 조각) + Phase 1 gRPC tracer(삼각모순 해소→ADR-052 Accepted) + Phase 2 매처 게이트·dispatch 완전충실도 · 전송 B 확정(§D6) · 실 DB 검증(docker on).
- **#161 (원문 = [state_archive.md](state_archive.md) `#164 마무리 하베스트 이관분`, R1)** — VDA5050 논의 → `conduit` 네이티브 프로토콜 설계(삼각모순 해소·gRPC L0 형제 어댑터·충실도=Capability·스키마 공개·MVP=gRPC·프로덕션 전송 유보). Phase 0~1 승인.
- **#160 (원문 = [state_archive.md](state_archive.md) `#163 마무리 하베스트 이관분`, R1 — 최근 3세션 = #163·#162·#161)** — 후보 A(order-sim 대조 뷰: `deadline_exceeded` 칸+`orphaned` 줄+`inFlight` 버그수정) + 후보 B(TASK-170 재시작 복구 ADR-051 + S0~S4: `reconcile_binding`→보고계약→`RecoveryPolicy`/`PersistPort` seam·복원 단위=미션·(미션+태스크)⊃VDA5050).
- **#159 (원문 = [state_archive.md](state_archive.md) `#162 마무리 하베스트 이관분`, R1 — 최근 3세션 = #162·#161·#160)** — TASK-066 ③(a:deadline+b:알람 ADR-050) + ④(재시작 생존 관측 tracer) 백엔드 관통 + 미푸시 21커밋 푸시 → TASK-066 종결·TASK-170 신설.
- **#158 (원문 = [state_archive.md](state_archive.md) `#161 마무리 하베스트 이관분`, R1 — 최근 3세션 = #161·#160·#159)** — TASK-064 공식 종결 + 상태/메모리 정리(docs·housekeeping·코드 0).
- **#157 (원문 = [state_archive.md](state_archive.md) `#160 마무리 하베스트 이관분`, R1 — 최근 3세션 = #160·#159·#158)** — TASK-064 ④-d Done → ④ 전부 완성(콘솔 SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지 · 실 브라우저 E2E 6/6).
- **#156 (원문 = [state_archive.md](state_archive.md) `#159 마무리 하베스트 이관분`, R1 — 최근 3세션 = #159·#158·#157)** — TASK-064 ④-c-②-a(신호→설치) + ④-c-③(완료 loopback) + ②-b(전송 mTLS) → ④ 백엔드 축 관통. 실사가 두 번 계획 정정(③ 전용 포트→기존 채널 · ②-b loopback 이미 경화).
- **#155 (원문 = [state_archive.md](state_archive.md) `#158 마무리 하베스트 이관분`, R1 — 최근 3세션 = #158·#157·#156)** — TASK-064 ④-b-②b 주차·hold(service_point 최근접 핀·Order:Mission 1:N) + ④-c-① Fleet→Solution 준비 신호(전용 포트 47421·tracer).
- **#154 (원문 = [state_archive.md](state_archive.md) `#157 마무리 하베스트 이관분`, R1 — 최근 3세션 = #157·#156·#155)** — TASK-064 ④-b-②a 배차 전 로봇 핀 + `Move.robot` 소비처(미션 서는 즉시 선-바인딩·배정 코드 무변경·`UnknownRobot`).
- **#153 (원문 = [state_archive.md](state_archive.md) `#156 마무리 하베스트 이관분`, R1)** — TASK-064 ④-b-① 작업양식 펼치기 엔드투엔드(InitFleet 인계 → TemplateRegistry + `{자리}` 치환 → 미션 · `SubmitOrder` 전선 확장 D6 · 신규 13, 전 게이트 그린).
- **#151 (원문 = [state_archive.md](state_archive.md) `#154 마무리 하베스트 이관분`, R1 — 최근 3세션 = #154·#153·#152)** — TASK-167 잔여 · TASK-168 로봇 층 세 축 분리 + teleop 결선 · TASK-064 ④-a(`OrderIntent` 4변형 포트 계약, 이동 주문 접수).
  〔직전〕 **#150 — TASK-166 Done (①②③④).** 〔③ 표면〕
  ⓐ **`safetyState` 수용**(`ActiveEmergencyStop` + `SafetyState` 신설 · `fault_from_vda5050` 이
  이제 안전 상태도 본다 · **E-Stop 이 FATAL 을 이긴다** · `EmergencyStopRelease` 는 **관측 칸**) ·
  ⓑ **`RobotStatus` 5→9값**(선언 순서 = 서열: 통신없음 > 모드 > 이상 > 활동) ·
  ⓒ **`RobotLive` +4칸 전부 `Option`**(되감기 옛 세그먼트) + openapi·클라 재생성 ·
  ⓓ **`HealthGrade` 판정 은퇴** + `reported` 신설 + `can_accept_work()` 삭제.
  화면 최소 = 로케일 ko/en/zh 4라벨 · `STATUS_TONE` **두 벌 → 한 벌** · `LayoutCanvas` 는
  **손으로 적어 둔 5값 미러**를 생성 타입 참조로 바꿔 드리프트 자리를 없앴다.
  ⚠ **`serve` 피처가 #148 이후 컴파일 안 됨** — 고쳤고, **검증 명령이 두 줄**임을 TASK 문서에 박았다.
  ⚠ **TASK-169 신설**(B26 승격) — 운반물 보유 잠금.
  〔④ 화면〕 좌측 띠 + **ID 옆 모드 태그**(수동 보라 · 정비 청회색 · **자동은 무표식** ·
  알 수 없음은 점선) · 팝업 태그 + **비상정지 해제 주체** · 둘째 줄 = 실행 상태+보류 ·
  CSV 3칸 · 로케일 ko/en/zh · `health` 칸 제거.
  ⚠ **시안이 ③ 의 결함을 드러내 로스터를 되돌렸다** — 시안은 **칩(활동)+태그(모드)를 함께**
  세운다. 접으면 *「수동인데 작업 든 로봇」* 의 활동이 사라지고 §4-C 불변식도 깨진다 →
  **`RobotStatus` 5값 복귀**(모드는 `RobotLive.mode` 로 이미 따로 간다 · **D2 는 자리가 진다**).
  ⚠ **색은 취향이 아니었다** — 잠정 황색이 IEC 어휘로 **「이상」**이라 계약에서 고친 오독의
  재발이었다 → **`docs/hmi/` 신설**(Master 지시). ⚠ **되감기 가드** = `runState` 의 존재로 옛
  프레임을 가른다. **브라우저 실측 완료**(스텁 임시 패치 → 확인 → 되돌림, diff 0).
  ⚠ **실측 발견** — vda5050 어댑터를 **어느 서버도 안 문다** → 도는 시스템의 모드는 늘
  `Automatic`(태그의 실효 도래 = **B2**) · **관제 WS 는 라이브 솔루션이 있어야 붙는다**.
  검증 = 기본 **2239** + serve **207** · vitest **206** · 브라우저.
  상세 = [tasks/TASK-166.md](../04_implementation/tasks/TASK-166.md) §15~§17 ·
  [tasks/TASK-169.md](../04_implementation/tasks/TASK-169.md) ·
  [docs/hmi/](../../docs/hmi/indicator_colour_requirements.md).
  **다음 = TASK-166 슬라이스 ③ 원복귀.**
  〔직전〕 **#148 이전** 원문 = [state_archive.md](state_archive.md) `#151 마무리 하베스트 이관분`.
- **직전 완료 스트림:** MS-005(TASK-044~051+104, Fleet Server) · MS-003(TASK-014~019, Solution Server) · MS-010(TASK-081~089+107~110, Device/Attachment) · MS-004 Infra(TASK-123A~H clippy drift 종결).
- **상세 이력은** [state_archive.md](state_archive.md) + 각 세션 로그 / `04_implementation/task_registry.md` / `milestones/MS-*.md` **로 이관.**

---


### 활성 Task 요약 — 완료 행 + 각주

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-165** | **승격 게이트 정직화 (검사 목록 · 현장 규칙 · 시뮬 결선)** | Forge + Lux | **In Progress (#209) — S0 · S1 · S2 Done** | 2026-09-21 (#209) | **S2 Done (#209)** — `gate_geometry.rs` 넷 + `turning_radius_mm`(0077) + 링크 카드 「폭」(배경 벽 자동 · 카드 덮어쓰기 · 미상은 미실행). **다음 = S3 선언 · 운영 토폴로지**(솔루션이 다루는 운반물 선언 → `payload_handling_covered` + 적재 풋프린트를 S2 봉투에 · `service_point` 편집기 왕복 손실 수리 + `wait_nodes_enough`). **S1 Done (#209)** — `gate_checks.rs` 아홉 항목(로봇 0대/과다 · 충전기 비율 `gate.charger_ratio` 0.3 · 중복/속도 0/교차 링크 · 포트 도달 · 규약 없는 RF · 작업양식 target) + `route_connected` SCC 진단 · 승격 스위트 전부 배정 · 데모 시드 재승격 12/15(시뮬 셋 미실행). **다음 = S2 기하**(적재 풋프린트 계산 · `link_fits_two_robots` · `parallel_links_spaced` · 회전 반경 칸 0077 · 링크 폭 배경 자동 + 카드 덮어쓰기). **S0 Done (#209)** — 0075 · `gate_catalog` · 목록 기록 · 항목 예외 API + 화면 · 시뮬 셋 `skipped` · e2e 예외 흐름. 논의 결과 = [ADR-075](../03_design_artifacts/adrs/ADR-075_Promotion_Gate_Is_A_Check_List.md)(카탈로그 열여덟 · 재료 실사) · 슬라이스 = [tasks/TASK-165.md](../04_implementation/tasks/TASK-165.md) |
| **TASK-175** | **배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)** | Forge + Lux | **Done (#205) — S0 ~ S3** | 2026-09-18 (#205) | **S3 Done (#205)** — 끝에서 끝 e2e(끝점 끌기 → 저장 v2 → 솔루션 핀은 v1 그대로 → 재핀 → 레이아웃 편집기 타일 v2). 남긴 것 = B68 · 위저드 회전 칸. 다음 정리에서 이 행은 퇴장. **S2 Done (#205)** — 벡터 편집(선택 · 선분 + 스냅 · 레이어) · id 문서 · 버전 행 「편집」. **다음 = S3 의 남은 몫**(솔루션 재핀 → 레이아웃 편집기 타일이 v2 — 편집기 몫은 `background-editor.spec` 둘이 덮는다). **S1 Done (#205)** — 페이지 교체형 편집기 · 보정 셋(첫 점 고정 · 끝점 스냅) · 「저장」 = v{n+1} · 닫기 확인 · PNG 잠김(B68). **다음 = S2 벡터 편집**(선분 · 레이어 · 스냅 토글 — 이력은 같은 스냅샷 틀). 〔#188〕 **S0 서버 계약 Done** — 회전 CRS · probe-vec 발행 · 빈 배경 · 소스 조회 · 복원 발행 · 폴더 공유. S1 화면은 B 회신 뒤. 상세 = [tasks/TASK-175.md](../04_implementation/tasks/TASK-175.md) |
| **TASK-180** | **3차 마스터 시안 요청의 구현 몫 (기준정보 · 솔루션 · 편집기 정합)** | Forge + Lux | **Done (#198) — S1~S13** | 2026-09-13 (#198) | **S10 · S11 Done (#196)** — 0058 로봇 모델 `serial_prefix` + 일괄 추가 기본값(본문 > 모델 > 설정) · 라벨 규칙 종류 콤보(QR · 바코드 · RFID 태그 · NFC 태그 · 없음 + 직접 입력). **S9 Done (#196)** — 사용자 · 운반물 · 설비 타입 카드 인라인 편집(편집 다이얼로그 은퇴 · 목록 행 편집 아이콘 제거 · 범용 타입 「편집」 잠김 + 사유 · 포트 배열 읽기 · 안내 드로어 「편집」 절 · e2e 셋). **S8 Done (#196)** — 0057(`is_system` 로봇 모델 · 운반물 + `type_swapped_from` 세 개체 표 + 뷰 둘) · `PUT /robot-instances/{id}/model`(같은 종류 · 실물→범용 409 · 배정 행 이동 · resync) · `PUT /payload-instances/{id}/type`(추적 타입만) · 설비 PUT 서버 규칙 · `TypeSwapDialog` 공용 + 행 액션 둘 · 테스트 `type_swap.rs` · e2e robots/payloads. 보류 = 범용 시드(HC-2026-09-12-001) · 적재 자리 검사(TASK-169 뒤). 〔#195〕 S1~S6 · S12 · S7 Done — 낱말 · `FilePickField` · 내보내기 · 참조표 D9 · 헤더 D8 · 제목 D7 / 편집기 규약 · 포트 절 / 로봇 모델 폼(0056). **S13 Done (#198)** — 실행 모드 화면 **넷**(추가 다이얼로그 · **구성 탭 실행 모드 행** · 배정 탭 읽기 · 머리 칩). 회신은 셋을 적었지만 그대로 지으면 **만든 뒤 모드를 바꿀 자리가 없어** 구성 탭 행을 더했다 · 시뮬레이터는 **생성에서 막지 않는다**(서버가 막는 것은 시작 422) · **ADR-070 Amendment 1**(Master 「라이브는 승격 게이트에서만」) = 모드를 고르는 길을 걷고 **읽기**로 — `promote` 가 프로파일을 함께 세우고, 초안을 라이브로 두면 시작도 승격도 못 하며, 목록 필터에 가짜 라이브가 섞인다. 〔결함 셋〕 `updateBody` 가 조직 · 시뮬레이터를 승계하지 않아 **저장마다 지워지던 자리** · **서버 오류 문구가 화면에 닿지 않았다**(`{error}` 미독 → 전부 「422 …」 · 전 화면 영향) · 「라이브」가 두 축의 낱말이라 칩이 둘 섰다 |
| **TASK-181** | **시뮬레이터 시작 트리거 일원화 (ADR-070)** | Forge | **Done (#198) — S1~S6** | 2026-09-13 (#198) | **신설 #197** — 시뮬레이터를 켜는 경로를 **솔루션 시작 하나**로. 뒤집기 둘 = order-sim `running: true→false` · `FLEET_STUB_ROBOTS 2→0`. 결속을 발행 게이트로 · `ORDER_SIM_SCHEDULE` = `dev` 피처 격리 · 실행 바는 「제어」로 뜻 좁힘(개념설계 §9.4 pause/resume). ⚠ **트리거 일원화이지 라이브 발행 차단이 아니다**(B33 나머지 반쪽 = 대체 경로 B11 · B27 먼저). ⚠ **S4 가 데모 편의를 깬다** — `FLEET_STUB_ROBOTS=2` 에 기대는 테스트 · 스크립트를 먼저 센다. **TASK-180 S13 과 한 벌.** **S6 Done (#198)** — 실기동 관통 네 갈래 실측(부팅 대기 · 시작 → **실발행 30건** 전부 Fleet accepted · 정지 → 멎음 · 라이브 불변). 하네스에 **`-SolutionDriven`**(스케줄 파일 없는 출하 형상)을 더했다 — 기본 하네스는 파일을 주므로 order-sim 이 부팅 즉시 돌아 트리거를 볼 수 없었다. **관통이 결함을 잡았다**: `stop` 이 시뮬레이터에게 아무 말도 하지 않아 정지한 솔루션의 시나리오가 계속 발행됐다 — `apply_sync` 주석이 「후자는 솔루션 정지가 말한다」고 약속했는데 배선이 없었다. `release_simulation` 신설(빈 스냅샷 = 그만 · 새 계약 없이 성립 · 남의 결속이면 `FailedPrecondition` 을 **오류로 보지 않는다**). 상세 = [tasks/TASK-181.md](../04_implementation/tasks/TASK-181.md) |
| **TASK-183** | **포트 구성은 설비 개체가, 편집기는 배치와 배선만 (ADR-066 Amendment 4)** | Forge + Lux | **Done (#198) — S1~S4** | 2026-09-13 (#198) | **신설 #198** — 디자인 **7차 마스터 지시**(계약 넷). 포트가 **무엇인가**는 전부 개체가 들고 편집기에는 **설비 위치 · 포트별 접점 노드 · 배치 「사용」** 셋만 남는다. S1~S3 Done = `EquipmentPort.direction` · `.offset`(mm 정수) · `probe_world::PortOffset` · `Port.offset` · `Cell.direction/offset` + `seed_ports` 복사 · **`PortDirection::as_wire()`**(Debug 를 계약으로 쓰지 않는다 · serde 일치 단위 테스트) · 0063(배치 방향 → 개체 행 · 값이 갈리면 최근 오버레이 승 + `NOTICE` · 참조 포트에서 방향 걷기) · `DERIVED_PORT_KEYS` 에 방향 · 오프셋 합류 · IR `PORT_KEYS` 에 오프셋 · 편집기 방향 콤보를 **물리 전용 포트로 좁힘**(참조 포트에 두면 조용히 버려진다) + 참조 포트 읽기 행 둘. **오프셋은 이행 대상 0**(2차 · 3차 시안에만 있었고 구현엔 없었다). **S4 Done** — 타입 칸이 방향 · 오프셋을 선언하고(`cellKind="port"`) 개체 등록이 복사한다 · **포트 계약 어휘의 정본을 기준정보 층으로 내렸다**(편집기가 재수출 — 판정이 두 벌이면 개체가 저장한 값을 편집기가 못 읽는다) · 낱말을 공용 `port` 절로 모았다. 실측 = TASK-182 §S5. 상세 = [tasks/TASK-183.md](../04_implementation/tasks/TASK-183.md) |
| **TASK-182** | **규약의 소유자를 설비 개체의 포트로 + 양방향 규약 (ADR-063 A1 · ADR-066 A3)** | Forge | **Done (#198) — S1~S5** | 2026-09-13 (#198) | **S2~S4 Done (#198)** — 0062(단계 수 SQL 함수 · 배치 값 → 그 개체의 포트 전부 이행 · `protocol_rows` 2단 재정의) · `EquipmentPort.direct_comm` + 개체 저장이 규약 존재 · **조직** · 단계 범위를 본다(오버레이 검사는 은퇴) · 포트 「사용」 두 층 = `enabled`(배치 오버라이드) ?? `equipment_enabled`(개체 파생) → 공용 `port_enabled` 하나가 IR · 참조표 · 게이트에 답한다 · 승격 게이트 「통신 ID 없는 RF 포트」 · IR 은 규약 **참조만** 싣는다(파생을 실으면 규약 이름 변경이 팩 해시를 흔든다) · 승격 핀은 **보강본**에서 센다(저장본엔 규약이 없어 그대로 세면 핀이 조용히 빈다) · 클라 계약 정합(설비 카드 규약 절 은퇴 · 로컬 스냅샷이 개체 값을 오버라이드로 굳히던 결함 수정). **S5 Done** — 포트 절을 **읽기 표 + 고른 포트 상세** 두 층으로 갈랐다(여섯 축이 한 행에 안 들어간다) · `PortProtocolField` = 편집기에서 은퇴시킨 규약 절을 기준정보로 옮긴 것 · 통신 ID 는 **RF 규약일 때만** 선다 · 편집기 **「사용」 토글이 살아났다**(같은 값으로 되돌리면 오버라이드를 걷는다) · 규약 화면에 **양방향 갈래 격자**. 〔조용한 결함〕 `cloneBody` 가 `branches` 를 안 복사해 양방향 규약을 템플릿으로 삼으면 **갈래가 사라졌다**. 〔안내 오류〕 「전원과 매체」 절이 「규약은 이 화면이 담지 않는다」고 말하고 있었다. ⚠ 양방향 오버라이드 인덱스의 **갈래별 해석은 미정**(실행 엔진과 함께 온다 · 지금은 상한만 = 공통 + 갈래 최대). 〔#197 신설〕 — 디자인 4차 · 5차 마스터 지시가 계약 둘로 올라왔고 Master 가 판정했다: 규약은 **개체 포트 단독**(배치는 읽기 — 규약은 설비 사양이지 놓는 자리의 결정이 아니다) · 「사용」은 **배치가 덮는다**(ADR-068 사다리에 층 하나). 범위를 정한 것은 Master 지적 「파생되는 UI 도 고쳐야 한다」. 실사가 **모순 하나**를 드러냈다 — `comm_id` 는 개체가 드는데 RF 판정은 규약이 해서 설비 화면이 제 통신 ID 칸 조건을 몰랐다. **S1 Done** = `both` · `bidirectional` · `branches` 검증(빈 `when` · 중복 조건 거절 · 집합으로 본다) · 표준 시드 양방향 RF · IR(0061) · 통합 테스트가 갈래 단계 이름을 단방향 쌍둥이와 대조. S2~S4 = 소유자 이동 · 「사용」 두 층 · 게이트(시안 불필요) · S5 = 화면(시안 대기 = 요청 16). 상세 = [tasks/TASK-182.md](../04_implementation/tasks/TASK-182.md) |
| **TASK-178** | **솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C · ADR-067 · ADR-066 Amendment 2)** | Forge + Lux | **Done (#199) — S0 · S1 · S2** | 2026-09-13 (#199) | **#199 Done** — S1-a 서버 파생 칸 셋(0065 뷰 · 배경 이름 · 핀 번호 · 최신 번호) · S1-b~d 한 페이지(좌 452 · 우 임베드 · 선택 = URL) · S2-a~g 「배치 · 오버레이」 세그먼트 · 이동 잠금 · 「사용」 넷 · 위치 입력 · 포트 카드 순서. 이미 선 것 = 탭 다섯 · 참조표 · 포트 「사용」 · 꺼짐 도형 / 은퇴 = 규약 콤보 · 오버라이드 전 단계 표. 상세 = [tasks/TASK-178.md](../04_implementation/tasks/TASK-178.md) §S1 · S2 재범위. 〔#195〕 **S0 ① Done** — 0055 `equipments.ports`(타입 배열 seed · 개체가 정본 · `ports_mismatch`) · 오버레이 `equipment_port_id` 정합(`reconcile_unit_ports` · 옛 `{배치}-{키}` 승격 · 고아 걷음) · 접점 노드 선택 · 다섯 `enabled` + 켜진 그래프 검사 · 게이트/참조표 = 보강본 · 포트 절 다이얼로그 · 편집기 접점 콤보 |
| **TASK-179** | **관제 실시간 `enabled` 오버라이드 (ADR-068)** | Forge + Lux | **Done (#198)** | 2026-09-13 (#198) | **S0 Done (#198)** — `solution_overrides`(0064 · 여섯 어휘 CHECK) + `GET/PUT/DELETE /solutions/{id}/overrides…` · 매니저 이상 · 라이브만(초안은 편집기를 가리키며 거절) · 감사 둘 · openapi + `generated.ts`. **되돌리기 동사 없음** — 행이 없으면 설계값이라 `DELETE` 가 그 일을 한다. **ADR-068 Amendment 1** = 승계 축을 **계열이 아니라 현장**으로(라이브 교체 시 새 라이브로 **이동** · 승격 기록에 `overrides_carried`) — 솔루션에 계열 열이 없고, 수리는 현장의 사실이지 계열의 사실이 아니다. 테스트 통합 4 + 단위 2 + authz 스위프 2행. **S1 Done (#198)** — 실사가 먼저 드러낸 것: **관제가 설계값 `enabled` 를 전혀 읽지 않고 있었다**(`.enabled` 매치 0건 · 편집기에서 끈 링크로 계속 경로를 냈다). IR 은 싣고 있었고(결정 6) 소비가 이 슬라이스 몫이었다. 셋으로 나눠 진행 — ⓐ **실효값이 월드에 선다**(`RouteGraph::retain_enabled` · `overrides.rs` 가 「오버라이드 ?? 설계값」 한 자리 · `WorldContext` = 설계 원본 + 라이브 층 → 파생 graph/zones/ports · 결정 4 다섯 문장이 테스트 9) ⓑ **도착**(proto `ObjectOverride`/`OverrideSet` · `InitFleet` 동봉이 **곧 재시작 복원** · `SyncFleet` 제 스코프 · 쓰기 직후 통지 · 해시 없음 = 비교가 값싼 검사 · `deferred` 없음) ⓒ **로봇 축**(배차 둘 다 제외 · 핀된 작업은 **기다린다** · `RobotLive.enabled` = 상태가 아닌 별개 축 · 가동률 분모). **ADR-068 Amendment 2** = 라이브 층은 월드가 아니라 `FleetCore` 가 든다(로봇은 토폴로지에 자리가 없고, 월드를 다시 실었다고 수리가 끝나지 않는다) · 로봇의 이름은 **시리얼**(`roster_from_configs` 가 선언의 uuid 를 버린다) · 오버라이드는 **접수가 아니라 배차**를 막는다(B58 과 한 경계). 게이트 = fleet 272 · vitest 279 · fleet-monitor e2e 24 · fmt/clippy/tsc/eslint 0. **S2 Done (#198)** — 꺼짐이 화면에 선다. 실사가 먼저 잡은 것: **관제 캔버스에는 `enabled` 표현이 아예 없었다**(`LayoutCanvas` 에 `.enabled` 매치 0건 · 편집기도 속성 패널 칩으로만 말했다). 즉 S1 커밋 메시지가 「화면은 이미 꺼진 것으로 그렸다」고 한 것은 **편집기 패널**을 말한 것이고, 맵 위의 표시는 이 슬라이스가 처음 세웠다. ⓐ **꺼짐 도형 한 어휘**(회색 · 점선 · 라벨 글자 — 편집기와 관제가 한 캔버스라 한 자리에서 둘을 얻는다 · 캔버스는 **오버라이드를 모르고 판정 함수만** 받아 순수 렌더러로 남는다 · 꺼짐이 실시간 상태보다 앞선다 = 규칙 빠진 영역은 점유될 수 없다 · 꺼진 링크는 **화살표를 그리지 않는다**) ⓑ **객체 팝업**(다섯이 한 카드 · 스위치는 즉시 듣고 사유는 그 뒤에 · 「설계값으로 되돌리기」 = 삭제) ⓒ **로봇 팝업 「사용」**(「비가용」 칩이 상태와 **나란히** — 작업 중에 꺼도 나르던 것은 나른다 · 마커는 회색 + 점선 · **시리얼 없는 로봇은 끌 이름이 없다**는 사유를 글자로) ⓓ **「지금 꺼진 것」 배지 → 팝오버**(맵 좌하단 · 0이면 「설계값 그대로」로 조용히 · 행에서 고르면 그 객체 팝업이 열린다) ⓔ **가동률 부제**가 분모를 설명(「2/8대 작업중 · 사용 안 함 2」). `fleet:override` = manager(서버 `require_override_write` 와 마주 본다) · **읽기는 가르지 않는다**. 게이트 = tsc/eslint 0 · vitest 289 · fleet-monitor e2e. |
| **TASK-064** | **`servers/agent` (발견 · 등록 · 헬스 · 원격 설치 · 코디네이션)** | Forge | **Done (#157) — ①②③ · ④-a·b·c·d 전부** | 2026-08-14 (#157) | ✅ **④-d 콘솔 주문 다이얼로그 + 브리지 (#157)** — 콘솔이 SW 업데이트 주문을 낸다. Fleet `POST /orders`(B33 첫 실물·`OrderSource::Console` B27·`ws_router` TLS 상속·admit 동기) + 다이얼로그(시안). `process_order` 추출로 host-drain 과 한 벌 admit(#146). 실 브라우저 E2E 6/6. ⚠ 실 3서버 왕복·per-robot 거부 이월. [설계 §11](../03_design_artifacts/design_decisions_sw_update_order.md). 〔#144 이하 ③-b/③-a/② 서사는 세션로그·`task_registry`〕 ✅ **③-b 설치 국면 (#144)** — `manifest`(**아티팩트 안의 `probe-manifest.json`** — Master 결정, 서명이 절차까지 덮는다) · `install`(안전→재검증→해제→bat→기동→`Alive`→**포인터 이동**) · **스스로 롤백**(원장 옛 줄이 재료라 Solution 없이 성립) · `peers/book`(설치가 손잡이를 갈아 끼운다) · 마이그레이션 **0030**(TASK-065 결속 FK 2). **실기동 관통 + 진짜 롤백 1회.** ⚠ **이름 3곳 일치**가 후속 후보. **다음 = ④ 오더 축**(선행 = TASK-166). 〔③-a〕 전송 국면 — `ReleaseDeliveryService`(Solution, 같은 47420) · agent `trust`/`store`/`stage` · **TASK-149 `sign-package` 를 한 몸으로**. **바이트는 당겨 온다**(D1) · 받는 자리 ≠ 보관 자리 · **키는 목록**(회전 창) · 실패는 스트림 **마지막 프레임**. 실기동 = 서명→업로드 201→`Stage` RPC→디스크, **양성 대조**(남의 키 = 거절 + 잔재 0). **다음 = ③-b 설치 국면**(`manifest`/`install`/롤백 + TASK-065 결속 FK) · 💬 **압축 포맷 Master 확인 대기**(zip 권장). 〔②〕 관통(a+b) — `managed_sw.proto` 신설(**import 0** · 영문 · 벤더가 받는 유일한 파일) · agent `peers/`+`supervise.rs` · `Control` 이 **거부를 존중** · order-sim 이 **첫 관리 대상 SW**. 판정은 소켓 없는 층 · **무응답 = Hold** · `peer_port=0` 은 선언이라 진행 · 아래 축은 **loopback 평문 기본**. 실기동 3프로세스 확인. 〔②-b〕 **헬스 축** — `AgentReportingService` · **Solution 인바운드 gRPC 47420**(이 리포 첫 인바운드) · **한 틱이 두 방향**(위 보고 + 아래 `PushHostHealth`) · 샘플러는 전용 스레드(`SysinfoBackend` 가 `Send` 아님). **4프로세스 실기동에서 원장이 `Unreachable` → `Running`**. **다음 = ③ 두 국면**. ⚠ **mDNS 크로스 OS 미확인** + ⚠ **`.github/` 변경 미검증** — 9/1 CI 리셋 후 최우선. 상세 = [tasks/TASK-064.md](../04_implementation/tasks/TASK-064.md) |
| **TASK-160** | **소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)** | Forge + Lux | **슬라이스 0·1·2 Done · B46-A Done (#165) · B46-B Done (#166)** | 2026-08-23 (#166) | ✅ **#166 B46-B 강제 종료 액션** — `CONTROL_FORCE_STOP` verb(안전 질의 우회) + `SystemMonitorPort::kill_matching`(pid kill·이름 재사용 가드) + `Supervisor::force_stop`(persisted_pid→OS kill→Stopped, 멱등·NotOurs) + `POST /sw-instances/{id}/force-stop`(`require_force_stop`=developer·**개체 결속분 409 거절**=관제 질의 선행 TASK-064 ④) + 클라 버튼(무응답에서만·확인 다이얼로그·로케일 3종). Master 승인 = 새 verb(별도 RPC 아님). 검증 probe-system 35(실 OS kill)·agent 81·solution 107+sw_instances 15+authz_sweep 2·vitest 214·clippy/fmt/tsc/eslint 0. **실 hung 프로세스 브라우저 관통 실측 완료(#166) — 이월 없음**(agent 재시작 생존 ping→원장 무응답→브라우저 강제 종료→ping 실제 kill·Stopped). 상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md §B46-B). 〔#165 B46-A〕 5번째 상태 「무응답」 관통(`process_matches`·pid 영속·마이그 0038). | 〔#165 착수 전 문서 드리프트 정정: 세 계획 슬라이스는 #145~#147 에 완료였는데 헤더가 「슬라이스 0」에 머물러 있었다.〕 〔직전 문서 드리프트 정정: 세 계획 슬라이스는 #145~#147 에 완료였는데 헤더가 「슬라이스 0」에 머물러 있었다 — 코드에 `SoftwareView`+3패널+observe/control/install 다 있고 #147 브라우저 실측.〕 상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md). 〔#146 조직 축 재정렬〕 — ADR-030 **Amendment 1**(조직=**소유자** · **제조사도 조직**(`manufacturer_id` 3곳) · 설치본 조직은 **그 호스트 agent 에서 상속**) + 마이그레이션 **0033**(`name` UNIQUE · 문자열→FK 이관 · `agent_instance_id` 자기참조 FK). **승인 폼은 이름을 안 받는다**(Master #146 — 서버엔 지을 이름이 없고 로봇·설비는 개체가 준다). 〔**결함 4건**〕 `apply_frame` 상태 갱신이 **0031 이후 죽어 있었고**(없는 컬럼 · raw SQL 이라 컴파일 통과 · 실패는 로그 한 줄) 매칭 열쇠가 **이름**이었으며, **`npx tsc --noEmit` 이 아무 파일도 안 봐서**(빌드는 `tsc -b`) 기존 오류 2건이 숨어 있었다. 검증 = solution **203** · agent 72+13 · vitest 197 · **`tsc -b` 처음 0** · backfill 실측(옛 모양 4행 심어 태움, 원장 delta 0). 커밋 **6건**. **시안 변경 3건 추가**(F-1~F-3 — §다음 시작점). **다음 = 시안 반영 확인 → 슬라이스 1.** 〔#145 슬라이스 0〕 **서버 도메인 정렬** — 마이그레이션 **0031**(계열 실체화 + **OS 축**). `sw_packages`(계열 신설) → `sw_releases`(옛 표 개명) → `sw_release_artifacts`(OS별 빌드) → `sw_instances`(**아티팩트를 가리킨다**). **D1** = OS 마다 릴리즈 행이 아니다(같은 버전의 두 빌드는 한 판). **D3** = 배포 대상은 **라벨**이고 관문이 아니다 — 거르는 것은 OS 하나(Master #145). 조직은 **손대지 않았다**(설치본이 각자 든다 — 시안의 자물쇠가 틀렸다). 승인이 **후보가 알린 OS 로 빌드를 집는다.** 검증 = solution 194 · agent 72+13 · clippy/fmt/tsc/eslint 0 · vitest 197. **다음 = 슬라이스 1 원격 조작 REST 표면**(agent RPC 는 #142~#144 에 이미 있고 화면이 부를 REST 만 없다) → 슬라이스 2 화면 3탭(+이월 **B44**). 💬 **시안 수정 3건 Master 대기.** 상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md) |
| ~~TASK-166~~ | ~~로봇 상태 축 분리 (모드=물리 키 / 활동 / 이상)~~ | Forge + Lux | **Done (#148·#150)** | 2026-08-10 (#150) | ✅ **①~④ 전부.** ④ 에서 **③ 의 로스터 확장을 되돌렸다**(시안이 칩+태그 **두 축**을 함께 세운다 — 접으면 「수동인데 작업 든 로봇」의 활동이 사라진다). 색은 **규격이 예약한 의미를 비켜 간 축**을 쓴다 → `docs/hmi/` 신설. ⚠ **모드의 실효 도래는 첫 실어댑터(B2)** — vda5050 어댑터를 어느 서버도 안 문다. 상세 = [tasks/TASK-166.md](../04_implementation/tasks/TASK-166.md) §17 |
| ~~TASK-161~~ | ~~주문 출처를 어댑터가 선언 (`MES`/`WMS`)~~ | Forge | **Done (#141)** | 2026-08-06 (#141) | ✅ `HostInterfacePort::system()`(기본값 없음) + `HostSystem` + 어휘 대문자(`as_wire`). **원장이 더 이상 거짓을 말하지 않는다.** 워크스페이스 108 스위트 그린 |
| **TASK-060** | **관제 뷰 (실시간 맵 · KPI 스트립 · 되감기)** | Lux | **In Progress** | 2026-08-04 (#134) | 슬라이스 1~2 + 되감기 재생기(ADR-042) Done. 잔여 = **B11**(오더/미션 추가 다이얼로그 — 오더 축이 섰다 · 복수 라이브+검색 = IA-Q6 · 실시간 KPI · WebRTC = TASK-106) + **B37 맵 내부 시안 요소** |
| ~~**TASK-066**~~ | ~~servers/order-sim (오더 시뮬레이션)~~ | Forge | **Done (#159) — 종결·이월 라우팅** | 2026-08-21 (#159) | ✅ **①②③(a+b)④(관측 tracer) 전부 관통 → 종결 (#159).** 계획 4슬라이스 전부 자기 몫 관통(반쯤 버려진 것 없음). 이월 라우팅: ④ 지속·로봇복구·재커미션 → **TASK-170 신설**(ADR 후보) · DB 왕복+실 3프로세스 → TASK-067 · 대조 뷰 반영 → 프론트(도래 시) · 실패 페이로드 위치 → TASK-169 · 상시 알람 패널 → 로봇 fault 축 B20 · 복수 라이브 → TASK-060. fleet lib 223·order-sim 58 그린. R2 churn-금지(방금 완료·맥락 영향)로 유지, 다음 정리에서 퇴장. 상세 = [설계 노트](../03_design_artifacts/design_decisions_order_deadline.md) · [ADR-050](../03_design_artifacts/adrs/ADR-050_Order_Alarms_Are_Events.md) |
| **TASK-059** | **레이아웃 편집기 (CAD 임포트 · Zone/Route 편집)** | Lux | **In Progress** | 2026-07-25 (#107) | 059A · 059B-A · 059B-B tracer Done(#099·#100·#107). 잔여 슬라이스는 트리거 대기 |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | Forge | **In Progress** | 2026-07-21 (#104) | ①~④ Done. **⑤ 분리 이월** — 첫 실어댑터 착수 전 |
| ~~TASK-058E~~ | ~~솔루션 라이프사이클 뷰~~ | Lux + Forge | **Done (#092)** — ⚠ **#141 정정** | 2026-08-06 (#141) | **이 표에만 `Planned` 로 남아 있었다.** 원장(`task_registry.md`)은 `Done (#092, Sage Review 반영)` 이다 — #136 ⑨가 고친 것과 **같은 클래스**(활성 표에 완료 행이 남는 드리프트)의 잔존 1건. 다음 정리에서 이 행은 퇴장 |

> 완료 Task 행(TASK-159 · 067 · 172 · 174 · 176 · 177)은 원문 그대로 [state_archive.md](state_archive.md) `#196 마무리 하베스트 이관분` 으로 이관(#196 R1). 현재 상태 SSOT = [task_registry.md](../04_implementation/task_registry.md).

- **이 표는 "바로 재개할 것"만 든다** — Done/Cancelled 행 11건은 #136 정리에서 [state_archive.md](state_archive.md) `#136 정리 이관분` 으로 옮겼다(완료분 SSOT = `task_registry.md`). 전수 현황은 [work_status_snapshot.md](work_status_snapshot.md).
- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---


### 다음 시작점 (#208 · #207 블록 + 포인터 줄)

## 다음 시작점

> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**▶ 다음 (#209 · S0 · S1 · S2 Done) = ① TASK-165 S3 선언 · 운영 토폴로지** — 솔루션이 다루는 운반물 선언(TASK-162 선언 축과 같은 꼴 · `payload_ids`) → `payload_handling_covered`(팔레트 `fork_stacked` 인데 포크 슬롯/포크 로봇 없음 · 슬롯 종류 어휘 결정) + **적재 풋프린트를 S2 봉투에 더한다**(운반물 치수 + 슬롯 → 폭 · 깊이 갱신) · `service_point` 편집기 왕복 손실 수리(`parseNode`) + `wait_nodes_enough`(경고 · 대기 노드 수 vs 로봇 수). ② 열린 결정 = 배터리 어림셈 공식(S4 착수 때). ③ 시드는 슬라이스마다 재승격 실측(라이브 시드 강제 삭제 → 재시드 · `filter[name]` 은 LIKE 라 `lifecycle` 로 거른다 · 시드 모델은 치수 600 × 900 · 차동을 든다). ④ 디자인 회신 대기 없음(B74 등재).

〔#208 원문〕 **▶ 다음 (#208 마감 · TASK-162 + B47) = ① TASK-165 승격 게이트 — 다만 논의가 먼저다.** 값은 남은 것 중 가장 크다(5칸 중 **셋이 `true` 하드코딩** — 화면엔 초록불이 뜨는데 아무것도 안 본다). 그러나 Master #141 이 *"게이트 체크 내용을 심도있게 논의한 적이 없으니 논의 후 결정"* 이라 남겼고, 고치면 **e2e 시드 68건이 함께 무너진다**(`seed.setup.ts:288` 이 `force` 없이 승격하고 `promoted===true` 를 단언). **여는 방식은 논의부터.**
  - ② **TASK-163 · 164**(가상 로봇 속성 · 가상 환경 결함 주입) — 아직 `PlaceholderView` 이고 착수 시 **저장 위치 결정**이 필요하다(기준정보 vs 솔루션 오버레이).
  - ③ **디자인 회신 대기 1건** — 맵 툴바 「검색」 버튼이 무엇을 여는가(창구에 물어 둠 · Master 가 「동기화」 해 주어야 온다).
  - ④ **CI 는 10/1 리셋까지 태우지 않는다** — 9월 잔여 ≈ 21 환산분. #208 의 커밋 아홉은 전부 `[skip ci]` 이고 **로컬 게이트로만 검증됐다**(서버 310 · vitest 338 · e2e 107 · clippy/fmt/tsc/eslint 0). 리셋 뒤 첫 푸시는 마커 없이.
  - ⑤ 〔닫힘〕 **B47** — 이 블록이 어제 「결정 대기」로 세워 둔 항목이고, 같은 세션에서 결정받아 닫았다(0074). 표에도 해소 표기.

**▶ 다음 (#207 · 풀런 완료) = ① 9/20 풀런 `35489656291` 의 뒷일** — 여섯 잡 중 **다섯이 success**(ubuntu · macos · **windows** · client · wasm), 실패는 **새 `solution-db` 잡 하나**였고 원인은 발견 테스트가 스캔 결과의 첫 후보를 집은 것이다(같은 바이너리에서 나란히 도는 mDNS 광고 테스트의 후보가 먼저 선다 · `fc4bd9fb` 로 호스트 이름 선택으로 고침 · 로컬 6 통과 · 5.09초로 실 DB 확인) — 즉 **미검증 커밋 110건에 크로스 OS 결함은 없었다.** ⚠ **실측 청구 288 환산분**으로, 내가 Master 에게 말한 예상 100~130 을 두 배 넘게 벗어났다(macOS 12분 × 10 = 120 · **Windows 64분 × 2 = 128** · ubuntu 28 · solution-db 8 · client 2 · wasm 2). 예상의 근거였던 8월 실측은 러너가 따뜻하고 코드가 15일 적었을 때의 값이고, Windows 는 캐시 업로드에만 11분을 썼다. 9/5 잔여 317 기준 **남은 것 ≈ 29 환산분**이다. ⚠ **`gh run rerun --job` 은 그 실행이 가리키는 커밋으로 도는 재실행이라 `fc4bd9fb` 를 검증하지 못한다** — 검증하려면 새 커밋을 태워야 하는데 풀런은 잔여로 불가능하므로 갈래는 둘이다: **Master 가 ⓐ 를 골랐다** → `1619e2b2` 로 `workflow_dispatch` 에 `only` 입력을 달았고(`all` · `rust-linux` · `solution-db` · `client` · `wasm` · dispatch 밖에서는 빈 값이라 push · PR 은 그대로) **장치는 의도대로 동작했다** — 실행 `35492679275` 에서 `solution-db` 만 깨어나고 나머지 셋은 skipped 였다(skipped 는 분을 쓰지 않는다). **그런데 그 잡이 또 실패했고 이번엔 성격이 다르다**: `rust-lld` 가 `release_delivery` 테스트 바이너리를 링크하다 **SIGBUS(signal 7)** 로 죽어 **테스트는 컴파일조차 끝내지 못했다** — 즉 `fc4bd9fb` 의 CI 확인은 아직 못 받았다. 짚인 것 = `solution-db-cargo-` 캐시가 **없었고**(첫 실패 실행이 저장하지 못했다) 폴백으로 **매트릭스 레그의 `Linux-cargo-`(4.85 GiB)** 를 복원한 위에서 링크했다. 디스크는 **복원 전** 32G 여유였고 그 뒤는 로그에 없다. → `035b985e` 로 셋을 고쳤다: ① 이 잡의 **디버그 정보 off**(`CARGO_PROFILE_TEST_DEBUG=0` — 판정만 내놓는 잡이라 심볼은 링커에 얹히는 무게일 뿐이다 · 로컬 `--tests` 전체 exit 0 으로 확인) ② 캐시 폴백에서 `Linux-cargo-` 분리(프로필이 달라져 못 쓰는 15 GB 위에 재빌드하게 된다) ③ 빌드 직후 `df -h /` · `du -sh target` 을 `always()` 로 남긴다. **남은 잔여 ≈ 21 환산분 · 한 번 더 태울지는 Master 결정 대기**(덮어 두어도 잃는 것은 「CI 가 확인한 적 없다」 하나뿐이다 — 실패는 우리 코드가 아니라 러너의 링커에서 났다). ⚠ `only` 의 **`rust-linux` 갈래는 아직 한 번도 돌지 않았다** — 매트릭스를 `fromJSON` 으로 좁히는 표현식이라 리셋 뒤 한 번 확인한다. · ② ~~**B70**~~ **Done (#207 S1 · S2)** — 규약 목록 값 · 정렬 · 툴팁 + 격자 한 행렬 · 다중 선택 · 배치 편집. 남은 것 = 디자인 회신 하나(`LayoutEditor` 카드 머리 변경이 의도인지) · ③ 그 뒤 백로그(B60 비교 · 배포 · 관제 묶음). 🎨 디자인 회신 대기 **없음** · Master 손 **없음**. 〔#207 종결〕 B55(응답 순서 보호) · B48(CI 에 실 DB) · 위저드 회전 칸(시안에 없음) · HEAD 적색 2건(`MIGRATION_COUNT` 70 → 72 — #206 부터 `[skip ci]` 뒤에 깨져 있었다). 〔#206 마감〕 **① ⏰ 9/21 CI 풀런이 첫 일**(미검증 코드 커밋 ≈ 108 · 크로스 OS 위험 없음 — Postgres 뷰 0071 · CHECK 0072 · 클라 · 실행 전 Master 에게 잔여분 · 예상 소모 ≈ 100~130 환산분을 먼저 말한다 · 실행 = `gh workflow run ci.yml --ref develop` · 결론까지 `gh run list`) · 디자인 회신 대기 **없음** · Master 손 **없음**(purge 248 · ADR-074 · 동기화 전부 끝) · ② ⏰ **9/21 CI 풀런**(미검증 코드 커밋 ≈ 103 · 크로스 OS 위험 없음 · 실행 전 잔여분 · 예상 소모를 Master 에게) · ③ 그 뒤 백로그 표에서 고른다(B60 비교 · 배포 · 관제 묶음 · 임포트 위저드 회전 칸 · 래스터 미리보기를 타일 재샘플로 올리는 것은 현장 요구가 올 때). 〔#205〕 **▶ 다음 = ⓪ B69 운반물 칸 이름 반영**(「적재 방식」 · 「인식 방식」 — Master #205 결정 · 작은 일이라 먼저) · **① 백로그에서 고른다**(B66 개발 DB 잔재 — 화면 목록에 `zz-shot-*` · `t-*` 가 섞여 보인다 · B67 SW 지원 OS 집계 · B68 래스터 보정 발행 경로) · ② ⏰ **9/21 CI 풀런**(미검증 코드 커밋 **98** · 크로스 OS 위험 없음 — 전부 클라 · 실행 전 Master 에게 잔여분과 예상 소모를 먼저 말한다) · ③ Master 결정 = 핸들링 고정 어휘 · 〔#205 마감〕 B65 · B62 → **종결** · 〔#205 S3〕 재핀 → 레이아웃 편집기 타일 v2 e2e → **TASK-175 Done** · 〔#205 S2〕 벡터 편집 + 6차 g 버전 행 「편집」 → **Done** · 🎨 회신 대기 = **요청 22**(규약 §2 개정 · 시안 아님) · B68(래스터 보정 발행 경로). 〔#205〕 ▶ ① TASK-175 S1 → **Done** · ② 🎨 회신 대기 **없음**(#204 에 앞 판 여덟 · 정정 둘 전부 수령 · 시안 둘 삭제) — 남은 별 안건 = **핸들링 고정 어휘로 갈 것인가**(Master 결정 + CHECK 마이그레이션 · Human 확인 필요 사항) · ③ ⏰ 9/21 CI 풀런(미검증 코드 커밋 **92** · 크로스 OS 위험 없음 — Postgres 뷰 0069 · 0070 + 클라) · 그 뒤 = B62 · B65(sw-packages e2e 역할) · B66 · B67(SW 지원 OS 서버 집계). 〔#204〕 ▶ ① TASK-188 S3 → **Done**(S4 로컬 게이트 그린 · 규칙 38 · 39) · ② 디자인 회신 반입(앞 판 여덟 전부 수령 · 재발급 대기 **해소**) · 🧭 운반물 원장 → TASK-188 S5 Done · **디자인 회신 대기 없음**(별 안건 = 핸들링 고정 어휘 · Master 결정). 〔#203 원문 = [state_archive.md](state_archive.md) `#206 마무리 하베스트 이관분`〕

〔#203 ✅ B63 블록 원문 = [state_archive.md](state_archive.md) `#206 마무리 하베스트 이관분`〕



〔#202 · #201 다음 시작점 ✅ 블록 원문 = [state_archive.md](state_archive.md) `#205 마무리 하베스트 이관분` (R1 — 최근 3세션 = #205·#204·#203)〕
〔#200 다음 시작점 원문 = [state_archive.md](state_archive.md) `#203 마무리 하베스트 이관분` (R1 — 최근 3세션 = #203·#202·#201)〕


💬 **비교 · 배포 · 관제 규칙은 묶어서 나중에 = B60** (Master #198) — 기본 기능이 어느 정도 완료되면 한 번에 재검토한다.

⚠ **화면 작업 방침(#198 Master)** — 시안은 참고로만 쓰고 **계약과 기존 관용구를 우선**한다. 통일성 · 깔끔함 판단은 AI 몫으로 위임됐다(「반드시 시안대로 안 해도 되니 더 나아지게」).
**⏰ 트리거(Master #186): 9월 CI 풀런은 9/21 1회** — `gh workflow run ci.yml --ref develop`. 그전 푸시는 전부 `[skip ci]`(잔여 317 환산분 · 로컬 게이트가 CI 대신). 9/21 브리핑에서 미검증 커밋 목록·크로스 OS 위험 변경을 먼저 적고 태운다.
〔#199 다음 시작점 원문 = [state_archive.md](state_archive.md) `#202 마무리 하베스트 이관분` (R1 — 최근 3세션 = #202·#201·#200)〕
〔#198 다음 시작점 원문 = [state_archive.md](state_archive.md) `#201 마무리 하베스트 이관분` (R1 — 최근 3세션 = #201·#200·#199 · B60 · 화면 방침 줄은 상시라 남겼다)〕
〔#193 이하 다음 시작점 원문 = [state_archive.md](state_archive.md) `#196 마무리 하베스트 이관분` (R1 — 최근 3세션 = #196·#195·#194 유지 · 이월 백로그 표는 이관 대상 아님)〕

---


### 이월 백로그 표 — 머리말 (#141 복원 경위 · 현황 · 재발 방지 원문)

> **이월의 단일 SSOT.** 매 세션 브리핑에 포함하고, 항목 추가/해소 시(및 `마무리` 시) 이 표를 갱신한다. Master 가 보고 그때그때 착수를 지시한다. 상세 배경은 출처 세션 로그.
>
> ⚠ **#141 복원 — 이 표는 두 세션 동안 없었다.** `0663d97`(#139 마감)의 **R1 하베스트가 완료 서사를 아카이브로 옮기면서 이 표까지 함께 떨어뜨렸다**(하베스트 대상은 §다음 시작점의 **완료 블록**이지 이 표가 아니다). #140·#141 브리핑이 그것을 못 봤고, #141 에서 *"B40·B41 이 어느 원장에도 없다"* 는 **틀린 진단**까지 냈다 — 항목은 처음부터 여기 있었고 **표가 통째로 사라진 것**이었다. `git show 0663d97^:…` 에서 전문 복원.
>
> **표기 규칙 (#141 명문화 — 그동안 관행으로만 있었다)**
>
> | 표기 | 뜻 |
> |---|---|
> | 항목명 `~~취소선~~` + `**해소(#NNN)**` | **완전 해소** — 잔여 없음 (ID 취소선은 #109 무렵 옛 표기, 같은 뜻) |
> | `⚡ … 절반/부분/ⓐ 해소` | **부분 해소 — 여전히 대기다.** 잔여가 무엇인지 셀에 적는다 |
> | `🔼 TASK 승격` | TASK 원장으로 이동. 여기서는 근거 기록으로만 남는다 |
> | 표기 없음 | 트리거 대기 |
>
> **#143 추가** — **B43**(agent 도커화, Master 아이디어 · 별도 논의 대기) 등재. 유효 **43**(B1~B43).
>
> **현황(#141 실측)** — 유효 **42**(B1~B42) + 원안 2 = **44행** · 완전 해소 **6**(B3·B24·B25·B30·B35·B36) · TASK 승격 **1**(B21) · **대기 35**(부분 해소 7 포함: B13·B11·B12·B31·B29·B37·B41). ⚠ **「해소」 문자열만 세면 13행이 나오는데 그중 7행은 잔여를 들고 있다** — 부분을 완전로 세면 대기가 사라진 것처럼 보인다.
>
> **재발 방지 (#141)**: §작성/유지 규칙 R1 에 *"하베스트 대상은 완료 서사뿐이며 **이 표는 하베스트 대상이 아니다**"* 를 명시했다. 〔교훈〕 **트리거를 기다리는 선언은 일부러 남겨 둔 것이다** — 미완이 아니라 *"지금은 아니다"* 라는 결정이고, YAGNI 로 지우거나 다이어트로 흘리면 **나중에 만들지 않거나 기억하지 못한다**(Master #141). 이 표가 정확히 그 기억 장치다.

### 이월 백로그 표 — 종결 행 원문 (A · B · C 전부)


〔**지금 지시만 하면 착수 가능 (트리거 없음)**〕
| ~~A1~~ | ~~시안 ↔ 실화면 동기화~~ **해소(#111)** — 기준정보 **9/9 전건 2단** + 솔루션·편집기 세부 대조 완료. 편집기는 시안과 정합(오히려 구현이 앞섬: 시안이 "후속 제공"으로 둔 노드·링크·앵커·장비 레이어가 이미 동작). 잔여 미구현은 전부 **계약 부재**라 아래 개별 행(A7·A8)과 트리거 대기(B5·B13)로 분해 등재 | #109 → #111 |
| ~~A7~~ | ~~조직 도메인 재정의 (org 참조 스레딩)~~ **해소(#112, ADR-030)** — 조직 = **순수 라벨**(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않는다). 스레딩 **8종**(현장·고객 데이터) / **제외 3종**(벤더 카탈로그) · 전부 nullable + `RESTRICT` · 사용자만 **폼에서** 필수 · 상태 `Active`/`Inactive` · 삭제는 **사전 참조 검사 후 사유 + 대안**. 시안 3장 수정 완료(담당자 컷·데이터셋 컬럼 컷·통계 8종·삭제 거부 다이얼로그). **계층(상위 조직)은 후속** — 재귀 필터가 조직 필터의 전 목록 쿼리를 바꾼다 | #111 → #112 |
| ~~A8~~ | ~~기준정보 계약 갭 묶음~~ **해소(#113)** — Master 아이디어대로 **서버 확장 없이 `*` 표기**로 처리(릴리즈 1.0.0 전까지). `DetailAttribute.pending` 을 켜면 셸이 라벨에 `*`(장식, `aria-hidden`) + 값 자리에 **"계약 준비 중"** + 격자당 범례 한 줄을 낸다 — 별표만으로는 낭독기가 어느 항목인지 모르므로 **뜻은 글이 진다**. **대상 목록이 실사로 줄었다**: 조직 상태는 #112 에서 이미 구현, 사용자 계정 잠금도 구현, **조직 담당자는 ADR-030 이 의도적으로 기각**한 것이라 표시하면 안 된다(없는 계획을 만든다). 최종 8칸 = 사용자 3(표시명·이메일·최근 로그인) · 배경 1(층) · SW 4(설명·호환성·MES/WMS 엔드포인트·인증). **속성이 아닌 것**(미리보기 캔버스·버전 비교·비밀번호 리셋)은 기존 사유 문구 관용구 유지. 규칙 = `ui_spec` §3.1.1, 가드 = `e2e/users.spec.ts` | #111 → #113 |
| ~~A8-원안~~ | ~~서버 확장 판단~~ **보류 유지** | 2단 전환은 끝났고 **계약에 없어 못 채운 칸**들의 목록이다. 조직: 상태·담당자 / 사용자: 표시명·이메일·최근 로그인·비밀번호 리셋·계정 잠금 / 배경: 층·미리보기 캔버스·버전 비교 / SW 패키지: 설명·호환성·MES/WMS 엔드포인트·인증. 각 화면은 현재 **빈칸 대신 사유를 표시**하거나 항목을 뺀 상태. **Master 아이디어(#113)**: 릴리즈 1.0.0 전까지는 서버 확장을 미루고, 시안↔구현이 불일치하는 자리에 **애스터리스크(`*`) 표식**을 달아 "시안에 있으나 아직 없음"을 화면에서 일관되게 알린다 — 착수 시 이 방향으로 설계 | #111 → #113 |
| ~~A2~~ | ~~Fleet WS `/ws` 인증~~ **해소(#112, ADR-029)** — 서브프로토콜 Bearer + 공유 HS256 검증 + `exp` 도달 시 close 4401(클라 재발급 재연결) + `JWT_SECRET` 없으면 기동 거부. 후속 3건은 ADR-029 §Consequences(비대칭 키 · 역할별 스코프 = 인가 · 로그아웃 즉시 폐기) | #109 → #112 |
| ~~A3~~ | ~~테스트 DB 격리 or 라이브 회수 경로~~ **해소(#113)** — 해법은 격리도 고정 시드도 아닌 **테스트 전용 강제 삭제 API**(Master 제안). 누적은 게으름이 아니라 **구조**였다: 논리삭제(사용자) · 단일 라이브 보호(승격 솔루션) · 라벨 `RESTRICT`(조직·배경) · 승인 팩 불변 — 네 규칙 다 운영에서 옳고 공개 API 로 우회 불가. `test-support` **cargo feature**(런타임 플래그 아님 — 꺼지면 바이너리에 코드가 없다)로만 컴파일되는 `DELETE /test-support/{entity}/{id}` + E2E `cleanup` 픽스처. 폭발 반경 = **소유한 것만**(형제 행 불가침, 막히면 409 로 이름 제시). feature 없이 띄우면 셋업이 **스위트를 세운다**. `PROBE_REQUIRE_DB=1` 로 skip-그린도 동봉 해소. **판정 = 전체 E2E 전후 16개 테이블 delta 0**. ⚠ **범위 한정**: 닫힌 것은 E2E 뿐이고 **Rust 통합 스위트는 여전히 쌓인다** → 신규 **A10** | #109 → #113 |
| ~~A10~~ | ~~Rust 통합 스위트 뒷정리~~ **해소(#115)** — Master 승인(권장안 ①+③). **격리 + 회수 두 축을 같이** 걸었다. 〔①격리〕 `TEST_DATABASE_URL` 은 이미 독립 변수였고 가리키는 곳만 개발 DB 였다 → **`probe_solution_test` 전용 DB**(`connect_and_migrate` 가 마이그레이션을 스스로 적용해 코드 변경 0). 개발 DB 는 이제 Rust 스위트가 **건드리지 않는다**(실측 확인). 〔③회수〕 정리를 종료가 아니라 **픽스처 시작 시**에 한다 — Rust 엔 async Drop 이 없어 `#[tokio::test]` 가 패닉하면 후행 정리 호출에 도달하지 못하고, 그러면 **실패한 실행에서만 정확히 누수**한다(잔재가 가장 헷갈리는 순간). 진입 시 회수는 멱등이고 패닉을 견딘다. 〔구조〕 이름을 테스트가 못 고르게 했다 — `common::name(tag)` / `stable_name(tag)` 가 **`t-<suite>-…`** 를 찍고(`SUITE = env!("CARGO_CRATE_NAME")` 이라 바이너리마다 자동으로 갈린다), 픽스처는 **딱 그 네임스페이스만** 회수한다. 바이너리는 한 DB 를 공유하며 동시 실행되므로 더 넓게 지우면 **형제 스위트의 살아 있는 픽스처를 지운다**. 새 테스트가 실수로 누수를 되살릴 수 없다 — 이름을 얻는 편한 길이 이미 소유된 것뿐이다. 〔범위〕 cascade 는 `test_support.rs` 의 형제 구현(그쪽은 out-of-process E2E 용이라 HTTP, 이쪽은 `fx.pool` 을 직접 들고 있어 SQL — 그래서 `test-support` feature 없이도 산다). **audit_log 가 최대 누수(+29/run)였고 그 행들은 고정 시드 사용자 소유**라, 시드(`test-admin`·`test-gov-*`·`test-sweep-*`)도 `stable_name` 으로 네임스페이스에 넣어야 회수됐다. 〔실행이 잡은 것 2건〕 ⓐ 전 테이블이 `name` 을 가진 줄 알았으나 **인스턴스는 `serial_number`** — 첫 회수가 42703 으로 터졌다(옳은 방식으로 드러남) ⓑ **깨끗한 DB 가 잠복 순서 의존을 드러냈다** — `admin_user_id` 가 시드를 보장하지 않고 조회만 했는데, 지금까지 **이전 실행이 남긴 `test-admin` 행**이 그 구멍을 메우고 있었다(누적이 결함을 가리고 있었다). 〔판정〕 **default 3회 연속 · feature 2회 연속, 19개 테이블 delta 0**. 정상상태는 **평평한 것이지 빈 것이 아니다**(한 실행분을 계속 보유). 개발 DB 잔재 36건은 강제 삭제 API 로 청소해 세션 시작 스냅샷과 동일 복원 | #113 → #115 |
| ~~A10-원안~~ | ~~범위 정정 배경~~ | A3 가 닫은 것은 **E2E 뿐**이다. `servers/solution/tests/*` 는 라우터로 직접 행을 만들고 대부분 지우지 않는다 — #113 에서 스위트 3회 실행에 **사용자 +30**(`op-*`·`rsv-*`·`test-ipwire-*`·`gov-*`), 배경·작업지시서도 함께. E2E 와 같은 클래스이고 같은 강제 삭제 경로를 쓸 수 있다(테스트가 `fx.pool` 을 직접 들고 있어 더 쉽다). 현재 임시 대응 = `purge-test-data-api.mjs` 가 해당 접두사를 받아 냄. **"delta 0" 은 E2E 한정이라는 점을 기록해 둔다** | #113 |
| ~~A11~~ | ~~서버 바이너리 이름 정규화~~ **해소(#114)** — 전 서버를 **`<서버>-<동사>`** 로 통일: solution `serve`→`solution-serve` · `serve-test`→`solution-serve-test` · `migrate`→`solution-migrate` · `openapi`→`solution-openapi`, robot 은 패키지 이름 기본값 대신 **`robot-serve`** 를 명시(`[[bin]]` 신설), fleet 은 이미 정합이라 무변경. 실사용 9곳 + 산문 언급 전량 갱신, **당시 기록(세션 로그·archive·Done Task 셀)은 손대지 않았다**. `target/debug/` 에 남아 있던 구 이름 산출물(`serve.exe`·`migrate.exe`·`openapi.exe`·`serve-test.exe`·`probe-robot-server.exe`)도 제거 — 남겨 두면 그게 정확히 A11 이 없애려던 혼동이다. 규칙은 `coding_convention.md` §Rust 표에 등재해 드리프트를 막았다 | #113 → #114 |
| ~~A11-원안~~ | ~~이름 정규화 배경~~ | 워크스페이스에 명명 방식이 **셋**이다: solution = 맨 동사(`serve` · `migrate` · `openapi`) / fleet = 접두사+동사(`fleet-serve` · `fleet-openapi`) / robot = 패키지 이름(`probe-robot-server`, `[[bin]]` 미선언 기본값). **지금 충돌하지는 않는다**(fleet 이 접두사로 이미 피했다). 문제는 두 가지 — ① `serve.exe`·`migrate.exe`·`openapi.exe` 는 **주인이 안 적힌 일반명사**라 프로세스 리스트·`target/debug/` 에서 무엇인지 알 수 없다 ② 누가 다른 크레이트에 같은 이름 bin 을 선언하면 **`target/debug/` 같은 경로에 떨어진다** — #113 의 `serve`↔`serve-test` 덮어쓰기와 **정확히 같은 클래스**이고, 지금은 안전장치 없이 관례에만 기대고 있다. 방향 = fleet 방식(접두사+동사)으로 통일. **비용**: `--bin serve|migrate|openapi` 참조 13파일 중 **실사용 9곳**(`Cargo.toml` · `deploy/{README.md,purge-test-data-api.mjs}` · `client/{playwright.config.ts,e2e/auth.setup.ts}` · `servers/solution/src/{openapi.rs,bin/*.rs}` doc comment · `coding_convention.md`). 나머지 4곳은 세션 로그·아카이브라 **당시 기록이므로 손대지 않는다** | #113 |
| ~~A9~~ | ~~E2E 화면 결정론~~ **해소(#115)** — Master 지시로 A(고정 시드) + B(쓰기 spec 이름 고정)를 **둘 다**. 〔A〕 `e2e/seed.setup.ts` 를 setup 프로젝트로 신설(auth → seed → chromium) — 아홉 뷰가 각각 대표 상태를 갖는 **타임스탬프 없는 고정 데이터셋**을 멱등 생성(이름으로 조회하고 없을 때만 만든다. 갱신까지 하면 사람이 만져 둔 상태를 매번 되돌린다). 접두사는 **`demo-`** — `e2e-` 를 쓰면 `cleanup` 픽스처와 purge 스크립트가 시드를 지우므로 **정리가 곧 시드 파괴**다. 이름 상수는 `seed-data.ts` 로 분리(Playwright 는 테스트 파일끼리 import 를 거부한다). **실사가 실결함 1건**: `master-layout.spec.ts` 가 여섯 뷰에서 그리드 **첫 행**을 잡고 있었다 — 통과하던 이유는 이 머신 개발 DB 에 마침 행이 있었기 때문이고, 뷰가 비면 조용히 skip 되어 회귀를 놓치며 다른 머신에서는 아예 다른 행을 잰다. 시드 행을 이름으로 겨냥하게 바꿨다(로봇은 Pattern B 라 목록이 **모델**이라는 것도 실행이 알려 줬다). 〔B〕 `Date.now()` **전건 제거**(12 spec · 29곳 → 0). 고정 이름이 이전 실행 잔재에 409 로 막히는 문제는 **`Cleanup.reclaim()`** 신설로 해소 — teardown 은 테스트 실패엔 돌지만 **프로세스가 죽으면 못 돈다**, 그게 타임스탬프의 존재 이유였다. 이름은 **spec 마다 유일**하게 줬다(A10 의 네임스페이스와 같은 교훈 — `solutions` 와 `backgrounds` 가 둘 다 `e2e-bg` 를 쓸 뻔했다). 픽스처를 안 쓰던 4개 spec 은 `./fixtures` 의 `test` 로 이전했고, `layout-editor` 는 자체 강제 삭제 기구가 있어 같은 경로의 `reclaimByName` 을 붙였다. **결과 = 화면이 실행마다 문자 단위로 같다** → 스크린샷 비교의 전제가 처음으로 성립(후속). 〔검증〕 E2E **48**(47 + seed) 그린 · 시드 2회차에도 10행 그대로(멱등, 정리가 먹지 않음) · tsc · eslint 0 error · vitest 131. 〔관측〕 실행 간 개발 DB delta 는 **`audit_log` +17 하나만** 남는다 — `admin` 이 한 행위의 감사 기록이라 사용자 삭제로 회수되지 않는다(#113 의 "16개 테이블 delta 0" 이 19개 중 16개였던 이유). A9 범위 밖이라 손대지 않았고, 필요해지면 별도 항목 | #113 → #115 |
| ~~A9-원안~~ | ~~배경~~ | spec 12개가 `Date.now()` 로 매 실행 새 세계를 만든다(순수 읽기는 `app-shell`·`master-layout` 둘뿐). 잔재는 A3 가 닫았지만 **볼 때마다 데이터가 다른 것**은 그대로다 — #110·#111·#112 가 전부 브라우저 육안으로 결함을 잡았으므로 시안 대조 비용에 직접 붙는다. 해법 = 고정 시드(멱등) + 읽기 spec 을 그 위로. **급하지 않다**(잔재가 없으니 손해는 대조 편의뿐) | #113 |
| ~~A4-a~~ | ~~측위 미수렴(`localized`) 계약 관통~~ **해소(#114) — A4 전건 종결** | 좌표를 `Option` 으로 바꾸지 않고 **VDA5050 이 스스로 쓰는 모양**(`agvPosition.localized`)을 그대로 나른다 — 플래그는 좌표 옆에 붙어 다니고, 클라 런타임 프레임 가드가 `x/y/theta` 를 필수 숫자로 요구하는 것도 그대로 산다. 관통 = 어댑터(`mapper.rs`, **`agv_position` 부재도 `localized:false` 로 접는다**) → ports `RobotStateUpdated.localized`(serde default `true` — 필드 이전에 쓰인 페이로드는 전부 "이 pose 는 의미가 있다"는 뜻이었다) → `RobotSnapshot`(`initial` = **false**, 한 번도 보고 안 한 로봇은 원점에 서 있는 게 아니다) → `RobotLive` → openapi 재생성 → 클라 `livePose = localized ? pose : null`. **딸려 온 회귀를 함께 막았다**: 팝업이 마커에 앵커돼 있어 측위 전 로봇은 **초기 위치 지정에 닿지 못하게 됐다**(시드가 가장 필요한 로봇이 그 로봇이다) → 앵커를 현장 중앙으로 두고 팝업이 **"위치 미상"**을 직접 말한다. 부수 정정 = `interface_contract` §6.3.1 예시가 구현에 없는 `map_id`·`driving`·`battery_soc` 를 적고 있었다 → 실 `RobotLive` 로 교체 + SSOT 표기 | #109 → #114 |
| ~~A4-b~~ | ~~초기 위치 지정 UI 위치·정체성~~ **해소(#113)** — Master 지적("관제 맵 아래 긴 폼은 자리가 아니다"). 실사에서 더 큰 문제가 드러났다: **초기 위치 지정이 두 벌**이었고 양쪽 다 반쪽이었다(기준정보 `seed_pose` = 저장되지만 **소비처 없음** / 관제 폼 = 화면엔 반영되나 **새로고침에 소멸**, 게다가 로봇 ID 를 손으로 타이핑). 좌표 입력 폼을 없애고 **로봇 팝업 → 지도 2클릭**(위치·방향)으로 옮긴 뒤 `robot_instances.seed_pose` 로 영속·하이드레이트. 0021 마이그레이션이 "소비처 = 관제 맵"이라 적어 둔 자리가 이제 실제로 채워졌다 | #113 |
| ~~A5~~ | ~~초기 뷰가 현장 범위를 다 담게~~ **해소(#110)** — `fitResolution`(담기는 계단 중 최대 확대) + `paddedExtent` + `showFullExtent`. 원인은 줌 상수뿐 아니라 OL `View({extent})` 가 해상도 상한을 짧은 변에 맞춰 자른 것 | | #109 → #110 |
| ~~A6~~ | ~~미니맵이 좌하단 대상과 겹친다~~ **해소(#114)** | Master 방침대로 지도 도구의 표준 관용구(접기/펼치기 토글 + 접힌 상태 기억)를 그대로 적용. OL `OverviewMap` 이 토글을 내장하지만 **접힘을 이벤트로 알리지 않아**(`handleToggle_` 은 사설 필드만 뒤집는다) 버튼 클릭을 직접 듣는다 — OL 자신의 리스너가 생성자에서 먼저 등록되므로 우리 핸들러가 볼 때는 이미 새 상태다. 지속은 `probe.minimapCollapsed`(localStorage). **`uiSlice` 에 두지 않은 이유**: `LayoutCanvas` 는 스토어를 모르는 leaf 캔버스이고 Storybook 에 Provider 가 없다 — 읽는 곳이 하나뿐인 값에 그 결합을 만들지 않는다(소비처가 늘면 그때 승격). 화살표 `«`/`»` 는 **접근성 이름이 될 수 없어**(낭독기가 "왼쪽 이중 꺾쇠"를 읽는다) `aria-hidden` 장식으로 두고 이름은 글로 준다(`미니맵 접기`/`펼치기` + `aria-expanded`) | #110 → #114 |

〔**트리거 대기 (도래 시 해당 세션이 흡수)** 안의 본문 조각〕
〔이하 #131 당시 재료 — ⚠ 모델 추정 부분은 위 #142 로 대체됨〕 ~~**Master 모델 = 사다리가 아니라 두 축**~~ — Administrator = **고객 자동화 관리자**(IT팀 아님, 운영 권한) · Developer = **우리 현장 엔지니어 + 개발자**(엔지니어링 역량), 그래서 **Admin 이 못 하는 것이 있어야 한다**(특수 UI · 개발자 전용 · 테스트 기능). **IA-Q8(Engineer 역할 신설)은 이 방향에서 불필요**해진다(Developer 가 그 자리를 덮는다). **⚡ Master 정책(#131) = 「자기 자신보다 높은 권한으로의 변경은 불가」** — 권한 상승을 스스로 부여하지 못하게 한다. 이것이 아래 함정의 답이고, **"높다"의 순서는 #142 가 정의했다**(전순서 4단계). 〔구조적 함정 1건〕 `require_user_admin` = Developer/Administrator 라 **Administrator 는 자기 자신을 Developer 로 바꿀 수 있다** — 이 정책이 없으면 역할 사다리로는 Admin 배제를 강제할 수 없다. 남은 선택지: **ⓐ 오조작 방지면 지금 구조 + 역할 검사만 좁힘**(자기 승격은 감사에 남는 의도적 행위) · ⓑ 책임 경계면 **Developer 부여는 Developer 만** · ⓒ 진짜 개발자 도구는 **역할이 아니라 빌드로**(`test-support` 선례). 〔Dev 전용 후보〕 시뮬레이션 3종(**단 B33 이 상태 축으로 이미 막으므로 역할 축의 부담이 줄어든다**) · 환경 결함 주입(B21) · 측위 프로파일·프레임 정합(ADR-031·027) · 트래픽/재계획 파라미터(B15) · 진단·테스트 표면. **공유 유지 후보** = 기준정보 쓰기 · 솔루션 운영 · 관제(자동화 관리자가 못 하면 현장이 안 돌아간다) | **개발 막바지 — 전 기능이 동작할 때 한 번에**(Master 지시). 그 전까지 개별 판단으로 흩뿌리지 않는다 | #131 |

〔**트리거 대기 (도래 시 해당 세션이 흡수)** — 열린 행 원문 (#209 다이어트 전 · 현장 인용 · 실측 · 갈림길)〕
| B1 | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | TASK-142(첫 실어댑터) 전 | #104 |
| B2 | **실드라이버 전 묶음** — ⚡ **#175 부분 정리·재분류**: ① ~~TASK-140 clippy unwrap 게이트(RSK-014 ③)~~ **#171 완료** · ② ~~IoSignalValue enum 비대칭~~ **#175 완료**(`as_u16/u32/i32/f32` 대칭 접근자 = `try_as_*` 5종엔 있으나 `as_*` 가 Bool 뿐이던 비대칭 해소, non_exhaustive 무관 순수이득) · ③ **ports 생성자 동반 non_exhaustive ~15곳 = 보류**(#175 navigation tracer 실측: 전략 포트 In/Out/context 15 struct, 소비자 전부 workspace 내부·**서드파티 유입경로 없음**[비공개·자체제작]이라 forward-compat 이득 미실현 → ADR-019 §4 "ports semver-stable" 전제 재검토 대상, 실 배포 경계 생길 때[B41]) · ④ **센서 출력 struct 생성자 = 시뮬 센서 계층 착수 시 함께**(#175 재평가: 현재 생성처는 테스트픽스처·스텁뿐, **sim 센서 합성 계층**[라이다/카메라→perception/localization 실입력]이 실 소비자이고 Simulation-First 라 확실 예정·실 하드웨어보다 먼저 — Item 1 과 달리 유입경로 있음) · ⑤ **TASK-104 실드라이버 후속**(FINETECH/In2Power 실충전 · Releasing 워치독[`fleet_core.rs:2254` TODO] · opportunity charging) = 벤더 프로토콜 사양 필요·별도 축 | 첫 실드라이버/실어댑터 착수 전 — **A2 인벤토리 트립와이어(#106)**(`core/probe-tests/src/plugin_inventory.rs`) | #104·#105 → #117 → **#175** |
| B4 | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| **B5** | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 — **#111 이 트리거 근처까지 왔다**: 작업양식 상세에 **순차 스텝 체인**(`mission_skeleton` 파생)을 붙였고, 시안이 그린 **분기·동기 DAG + 파라미터 슬롯 + 미션 프리뷰 + 버전 계열**은 모델이 순차 배열인 동안 그릴 것이 없어 미착수. 모델을 넓히는 순간 이 묶음이 걸린다 | #096 → #111 |
| **B13** | **설비 설치 유닛 · SW 배포 인스턴스 2-tier** | ui_spec §3.1.1 이 각각 *서버 확장 시점* / *MS-008 Agent 연계* 로 명시 이월. #111 이 두 상세 패널에 **왜 없는지를 표시**해 두었으므로, 계약이 생기면 그 자리를 목록으로 바꾸면 된다. **⚡ SW 절반 해소(#141, ADR-046)** — SW 배포 인스턴스는 **`SwInstance`(3층 중 3층)** 로 계약을 얻었다(TASK-159). **잔여 = 설비 설치 유닛** — 같은 축의 하드웨어 판이고, `SwInstance` 형상이 그 선례가 된다 | #089 → #111 → #141 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |
| B8 | **PDF 배경 임포트** — 도면을 PDF 로 받은 현장용(리포트 PDF export 와 무관). PNG 경로는 #108 완료 | Rust 네이티브 렌더러 부재 → **네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정**이 선행 | #107 → #108 |
| B9 | **벽 통과 링크 검출**(Layout Integrity 잔여) — ADR-020 §6 이 함께 적은 항목. 배경 기하 × 오버레이 교차 판정이라 그래프 도달성과 별개 작업 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | #100 → #108 |
| B10 | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — janitor·삭제 회수는 #108 완료. **#115 관측 추가**: `storage_path` 가 DB 에 **루트를 포함한 전체 경로**로 저장된다(`./storages/map\maps\…`). `config.rs` 주석은 "루트를 바꿔도 로컬 변경"이라 적었지만 **실제로는 DB 전량 UPDATE 가 따라온다** — #115 의 `storages/` 재편에서 7행을 재작성했다. 이관 시 청구되는 비용이므로, 그때 **루트 상대 경로 저장으로 전환**할지 함께 판단. **#134 관측 추가 — 되감기 녹화 디스크(ADR-042)**: `storages/rewind/` 에 MCAP 세그먼트가 시간 기준 보존(기본 24h)으로 회전 — 실측 **~1.3 MB/h**(데모 부하), 적체 만석 가정 ~18 MB/h. 파일시스템 자산의 두 번째 소비자가 생겼다 — 이관 판단 시 함께 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | #107 → #108 → #115 → #134 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** · ~~`SyncFleet` 계약~~ **해소(#127, ADR-039)** · **robots scope 구현 완료(#128)** — `SyncFleet` RPC + 주인별 전체 스냅샷 + 해시 no-op + 회수 + 저장 시 자동 반영 + `POST /solutions/{id}/sync-fleet` 재시도. **F2 나머지 절반 종결.** **잔여 = 나머지 3 scope**, 각각 소비자가 트리거다: `world`(플릿이 `WORLD_IR_PATH` 파일을 그만 읽을 때 — **streaming 필요, RPC 가 갈릴 수 있다**) · `equipments`(플릿에 설비 개념이 생길 때) · `policy`(`policy_json` 을 읽는 코드가 생길 때). **`APPLY_QUIESCE` 는 `world` 와 한 몸**(지금은 명시 거절). 작업양식 id 참조와 복수 라이브(B11)는 이제 열려 있다 | scope 별 소비자 도래 시 | #109 → #128 |
| **B14** | **측위 프로파일 구현 (ADR-031)** — #115 논의로 "지시만 하면 착수"에서 이동. **결정은 끝났고(ADR-031 Accepted, ADR-027 §5 정정 동반) 남은 것은 착수 시점뿐이다.** 〔전체 분해 8덩어리〕 ① 프로파일 엔티티 + 기준정보 10번째 화면 ② 로봇 **개체**의 프로파일 참조(nullable) ③ SE(2) 추정 도메인(TASK-156 ①, 순수 sans-IO) ④ 정합 아티팩트 저장 `(프로파일, CAD 배경)` ⑤ 제어점 8점 수집 UX ⑥ 측위 맵 아티팩트 저장·배포(**MS-008 Agent/OTA 가 통째로 Planned**) ⑦ 배포→재정합 stale 자동 결선 ⑧ 파이프라인 적용(LocalizationPort 출력 후 변환). 〔#115 실사로 확인된 것〕 **core 도메인은 이미 있다** — `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 전부 `core/probe-world/src/entity.rs`(제어점 후보 = `RouteNode` 또는 `Anchor`, 후자는 주석부터 *"fixed reference point for robots"*). 정합 아티팩트의 실체 = **제어점별 (CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균)** 대응 표이고 ADR-027 §2 와 일치한다. **없는 것은 센서 카탈로그** — `equipments` 는 현장 설비(충전기·컨베이어)지 로봇 탑재 센서가 아니다(자유 텍스트 vs 신규 카탈로그가 첫 설계 갈림길, ADR-031 §2 근거로는 전자면 족하다). 〔미루는 이유〕 지금 만들면 **아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개**가 생기고, 실제 프로파일 두세 개를 보기 전에는 스키마가 다시 정해질 공산이 크다. "빈 struct 선점"은 더 나쁘다 — ADR-031 이 이미 산문으로 모양을 기록했고, 소비처 없는 타입은 검증을 늘리지 않으면서 관성만 만든다 | **둘 중 먼저 오는 쪽** — ⓐ **시뮬레이터 측위 오차·누적 드리프트 모델 도입**(Master 지적, #115): sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. 오차 모델을 넣으면 정합이 항등이 아니게 되어 8점 대응→SE(2) 추정→적용 전 구간이 **실로봇 없이** 검증 가능해진다(#114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화) ⓑ 첫 실로봇/실어댑터 착수(B2 묶음 동반). ⑥ 배포 축만은 별도로 **MS-008 개시**에 걸린다 | #113 → #115 |
| **B15** | **TASK-134 고급 traffic + TASK-135 재계획** — priority grant · 예약 lookahead(N-hop) · head-on 데드락 회피 · 이동 중 재계획. #117 실사로 C 줄에서 이동: **청산이 아니라 기능 개발이다**(포트 계약 확장 = ADR 후보 포함) | Basic traffic 한계(head-on 데드락·우선순위 부재)가 운영/시뮬에서 실제로 도래하거나 MS-005 post-MVP 착수 지시 시 | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(#097 D2) — 입력 DTO 하나에 6가지 규칙 공존(`Upsert*` 9종 / `Create*`·`Update*` / 동사형 / `*Request` / `*Input` / bare 예외). 서버 utoipa 스키마 개명 + `gen:api` 재생성 + 클라 임포트 일괄이라 **클라 단독 불가** | 릴리즈 1.0.0 전 계약 정리 시(A8-원안 서버 확장 판단과 같은 자리) | #097 → #117 |
| **B18** | **관제 설정(기어) 다이얼로그** — 표시 옵션(눈) 아래 기어 버튼 + 관제 설정창. #121 Master 발의, **자리만 예약**으로 결정. 지금 넣을 진짜 항목이 마커 형태 하나뿐이고 그것은 취향이 아니라 설계 결정이라(시안 원문으로 확정) 지금 만들면 **항목 1개짜리 빈 다이얼로그**가 된다. 신규 아키타입이므로 착수 시 **시안 선행**(§13 JIT, Claude Design — Master 작업) | **레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때.** 후보 = 라벨 표시 on/off · 시간 표기(로컬/sim) · 되감기 기본 배속·창 길이 · 좌표 표시 · 마커 크기 | #121 |
| **B21** | **거부 5종은 세계·로봇 조작으로 만든다** — #123 Master 질의로 확정(KB #47). **#125 갱신 — 판정자 쪽은 섰다**(ADR-034): Fleet 이 수용 시점에 7종을 판정하고 사유를 상위에 보고한다. 남은 것은 **원인을 만드는 쪽**(설비 사용 불가 토글 등) 뿐이고, 그것이 붙는 순간 *"한 포트가 막히면 그리로 가는 예약들이 **동시에** 거부된다"* 는 상관성이 확률 없이 저절로 생긴다. 실환경 실측(#125): 없는 노드를 가리킨 예약 하나가 발행분 전량을 `DestinationUnavailable` 로 되돌려받았다(확률 다이얼 없이, 원인 하나로). 오더 시뮬의 "거부 8 %" 다이얼은 상위가 하위의 답을 스크립팅하는 것이라 기각했고, `목적지 사용 불가` · `경로 없음` · `능력 맞는 로봇 없음` · `위치 미상` · `플릿 미준비` 는 **확률이 아니라 원인**으로 만들어야 한다(포트를 막으면 그 포트로 가는 예약들이 **동시에** 거부된다 — 확률로 뿌리면 상관성이 잡음이 된다). 자리 = **시뮬레이션 › 환경 / 로봇** 뷰(관제 아님 — 운영 화면에 결함 주입을 두면 실사이트에서 눌린다). 사유 어휘 enum 7종은 계약으로 유지. **🔼 TASK 승격(#141)** — 화면이 **TASK-164 가상 환경**(세계 결함 주입)으로 등재됐고, 로봇 쪽은 **TASK-163 가상 로봇**이 든다. 이월이 아니라 계획된 작업이 됐으므로 **여기서는 근거 기록으로만 남는다** | ~~IA 4섹션 이후~~ **→ TASK-163·164** | #123 → #141 |
| **B22** | **관제 되감기 배속 라벨** — 화면에 `1× 2× 4×` 만 있어 시뮬 배속(sim clock)과 같은 것으로 읽힌다. `aria-label` 은 이미 "재생 배속" 이므로 **화면 라벨만** 붙이면 되는 작은 작업 | 관제 화면 손질 라운드(#121 세부 3건과 같은 자리) | #123 |
| **B20** | **알람 발행자 부재 — `AlarmRaised` / `AlarmCleared` / `EmergencyTriggered`** — #122 실사. 세 이벤트 다 `ProbeEvent` 에 정의돼 있고 `wire.rs` 가 Alarm 레인으로 평탄화까지 하지만 **런타임 발행자가 없다**(#121 오더 축과 같은 상태). 실제로 발행되는 Alarm 레인 이벤트는 `TaskFailed`(severity `Critical`) 하나뿐. 귀결 = **"현재 활성 알람"이 성립하지 않는다** — raise→clear 지속 상태도 해제 경로도 없어, 화면이 말할 수 있는 것은 "최근 발생"까지다. KPI/알람 스트립(#122)이 이 한계를 `*` 관용구로 표시하고 간다 | 시뮬레이터 심화(고장·비상정지 시나리오) 또는 첫 실어댑터 — **B2·B14 와 같은 자리** | #122 |
| **B23** | **JWT 검증 3중복 → 공용 크레이트 추출** — Solution 이 발급하고(`auth.rs`), Fleet 이 검증하고(`ws_auth.rs`), #124 에서 order-sim 이 **세 번째로** 검증한다(`http.rs`). 셋 다 같은 HS256 대칭키 계약(`token_type=access` · `exp`)이고 철자가 어긋나면 조용히 갈라진다. 추출 대상은 **검증기 코어**뿐 — fleet 의 서브프로토콜 파싱은 그쪽 고유 | **네 번째 소비자**가 생기거나 **비대칭 키 전환**(ADR-029 §Consequences)이 올 때 — 셋일 때 추출하면 이득보다 이주 비용이 크다는 판단으로 #124 는 복제를 택했고, 그 사실을 여기 적어 둔다 | #124 |
| **B24-원안** | **「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트** — 구현 nav 는 `작업 템플릿`(`nav.jobTemplates`), 시안 `AppShell.dc.html` 과 오더 시뮬 브리프는 `작업양식`. #094 가 *"리치=작업지시서 / 구조 스텝=작업양식"* 으로 정리한 이후 한쪽만 옮겨졌다. 발행 모드 B 가 `JobTemplate` 배선을 신설하면서 이 단어가 **화면 두 곳에 동시에** 서므로, 그 전에 하나로 고른다. **#125 미도래** — ②-b1 은 계약(거부·취소)만 다뤄 발행 모드 B 를 건드리지 않았다 | 슬라이스 **②-b2** 발행 모드 B 착수 시 | #124 |
| **B27** | **현장 발원 오더와 사람 게이트 인계 (Master #125 현장 지식)** — 오더가 항상 상위 시스템에서 오지 않는다: **현장 태블릿으로 호출하고 가라고 하는** 운용이 있고, 로봇 **자체 UI·물리 버튼**으로 *"짐 실었으니 이제 가"* 를 누르기도 한다. 두 축이 열린다 — ⓐ **`OrderSource` 재설계**(현재 `Mes`/`Wms`/`OrderSimulator` 뿐 — 상위 종류도 모자라고(**MCS·WCS** 도 있다, Master) 관제 UI·로봇 UI·현장 태블릿이 전부 없다). **브랜드를 enum 에 나열하지 않는다** — 동작을 가르는 축은 **계층**(상위 시스템 / 관제·사람 / 현장 단말·로봇 UI / 시뮬레이터)이고 어느 시스템인지는 **레이블**로 나른다(`host_id` 가 이미 그 자리) + 호출형 오더 형태(*이리 와 → 사람이 실음 → 출발 지시 → 목적지*) ⓑ **인계 게이트가 사람인 미션** — 구간 사이에 사람의 출발 지시를 기다리는 상태가 필요하다(지금 태스크는 도착하면 바로 다음으로 간다). 소재 판정 쪽 반영은 ADR-035 **L2h** 로 이미 등재(익명 버튼 vs 로그인 태블릿의 주체 기록 차이 포함) | 발행 모드 축(②-b2) 착수 시 또는 현장 단말 요구가 실제로 올 때 | #125 |
| **B28** | **동적 로봇 편입 경로 하나 + 입구 셋 — 제어 가능 집합 · 층간 위임 · 발견 (ADR-039 §범위 밖, #127 Master 현장 지식)** — **Master 정리(#127 종반)**: *"사용자가 수동으로 로봇을 추가하든, 타 관제가 위임하든 **동적으로 로봇이 추가되는 경로를 타게 된다**."* → 만들 것은 위임 프로토콜이 아니라 **동적 편입 경로 하나**이고, ⓓ발견 · 수동 추가 · 위임 인계는 전부 그 경로의 **입구**다. ⚠ **지금 그 경로가 없다**: 로봇은 `register_robot` 으로만 들어오고 그 호출은 **런너 기동 시 1회**(`bin/serve.rs:303`, 2대 고정)다 — 런타임에 로봇이 느는 길이 제품에 없다. **절반은 이미 서 있다** — ADR-038 ⑦ *"커미셔닝과 접속은 순서가 없다"*(선언이 먼저 와도, 접속이 먼저 와도 적용, 조인 키 = serial)가 동적 편입의 전제 그 자체다. 남은 것은 **세션이 런타임에 생기는 쪽**. **⚠ 열린 질문(Master #127, 미계획)**: *"소유하고 있는 오더와 미션 처리에 관해서는 아직 세부적으로 계획한 적이 없다."* — 위임된 로봇이 **들고 있던 오더·미션**은 원 관제가 계속 소유하는가, 함께 넘어가는가, 아니면 **인계는 작업이 없는 상태에서만** 가능한가. AI 가 제시한 *"목록 이동은 작업 경계에서만"*(VDA5050 `orderId`/`orderUpdateId` 시퀀스가 AGV 당 하나라는 제약에서 유도)은 **후보이지 결정이 아니다** — Master 판단 대기. 〔이하 상세〕 **Master 모델**: 배정은 *소유*가 아니라 **제어 가능 목록에서 먼저 찾는다**. 2층→1층 작업이 2층 관제로 내려올 때 소유만 보면 **일할 로봇이 없다**; 없으면 내 소유 중 제어 가능한 것을 쓰고, 그 로봇이 1층에 닿으면 **1층 관제의 제어 가능 목록에 오른다**. 목록은 **별도 스레드가 자동 갱신**하고 **다른 모듈은 이 목록만 본다** — 판정 기준 = 여기 있음 · **Auto 상태** · 배터리가 작업 가능 수준. 그 위에서 배정이 현재 작업 유무 · capability 로 고른다. ADR-039 는 *"제어 가능은 소속의 부분집합이 아니다"* 까지만 박았다(③ 네 번째 행). 남은 것 넷: ⓐ **집합의 유지·판정 구현**(자동 갱신 스레드 · 단일 저자) ⓑ **통제권 배타성 — 인계에는 "아무도 안 쥔 구간"이 없고 "로봇이 쥐는 구간"이 있다(Master #127 현장)**. 층간 이동은 **네트워크가 끊기거나 망이 바뀌는 구간**을 지난다(엘리베이터·에스컬레이터. 5G/중계가 잘 된 현장이면 무관). 그래서 명령권 보유자는 {관제들}이 아니라 **{관제들 ∪ 로봇 자신}** 이고, 인계는 원자적 이동이 아니라 **3상**이다: ① 1층이 2층에게 *"나 SIM-01 보낼 거야"*(예고 — 2층은 *"오겠네?"* 로 예약만) ② **로봇이 스스로 쥔다**(끊긴 구간, 자기 판단으로 이동) ③ **로봇이 2층 영역 정위치에 도착해 "나 왔어"라고 보고한 시점**부터 2층이 권한을 가져간다(**네트워크 연결이 강제 조건**). 즉 **인계를 완료시키는 것은 받는 쪽이 아니라 로봇**이다 — #126 재연결 동기화가 적은 *"죽은 건 Fleet 뿐, 로봇이 진실을 들고 있다"* 의 층간 판본. 그리고 끊기기 전에 **로봇에게 두 가지를 실어 보낸다**: *다음 제어 관제가 누구인지* + **끊긴 구간에서 수행할 작업 정보**(Master). 배타성은 여전히 성립한다 — 어느 순간에도 쥔 주체가 정확히 하나다. **표준 대비**: VDA5050 은 `released`(base/horizon)로 *"확약된 구간은 통신이 끊겨도 수행한다"* 를 이미 주지만, **master control 간 인계 개념은 없다**(1 AGV = 1 master 전제). 우리 몫이다. ⚠ **현재 매퍼 갭**: 한 태스크 = 한 order · 노드 2개(`ORIGIN`→목적지) · `released: true` **상수** — 즉 로봇이 한 번에 **한 다리만** 확약받는다. 인계 구간을 미리 주려면 **여러 다리를 한 order 로** 실어야 한다(`mapper.rs`) ⓒ **가용성 어휘** — *연결 안 됨* / *위임 중* / *정비 중*. 고장 로봇은 **전원을 꺼 두는 것이 관례**라 관제 입장에선 *연결 안 됨*이고, *위임 중*과는 배정을 안 받는다는 결과만 같고 뜻이 정반대다(전자는 사람이 고치러 가야 하고 후자는 정상 운영) ⓓ **개체 발견** — 인스턴스 목록을 손으로 만들지 않는다. 솔루션이 브로드캐스트로 묻고(SSDP 식) **각 PC 에 설치된 `probe-agent`** 가 응답, 목록에 없는 응답자가 **미소속 신규 로봇**으로 뜬다. **`agent.proto` 에 `RegisterAgent` 가 이미 있다** — 계약 조각이 선재하는 축(패턴 #9). 배포 전략과 한 몸이다(*"agent 만 설치된 상황에서 우리 소프트웨어를 배포·구축해 나간다"* = MS-008). **UI 함의**: 「로봇 추가」에 소유/제어 모드를 다는 것보다 **목록을 둘로 나누는 편**(소유 = 편집 가능 · 제어 가능 = 읽기 전용 자동)이 맞다 — 사람이 제어 가능 목록에 손으로 넣으면 **갱신 스레드와 사람이 같은 목록의 두 저자**가 되고, 그건 ADR-039 ⑥ 이 양방향 쓰기를 기각한 이유와 같은 함정이다. 사람이 정말 정하는 것은 *"우리 로봇을 어느 관제에 빌려줄 수 있는가"* 라는 **허용 관계**다 | 복수 라이브(B11)·다층 현장 요구가 오거나, `SyncFleet` 구현(B12)이 제어 가능 축을 요구할 때. **ⓓ 는 MS-008 Agent 축과 같은 자리** | #127 |
| **B31** | **⚡ ⓐ 해소(#130, ADR-041 Amendment)** — `probe_tls::expiry` 가 기동 시 **서버 인증서 · 클라이언트 CA · 우리가 mTLS 로 내미는 클라 인증서** 세 곳의 남은 일수를 남긴다. **30일 이내 = WARN · 만료 = ERROR · 기동은 막지 않는다**(Master 결정 2건 — 거절은 이미 클라 핸드셰이크에 있고, NTP 없는 현장에서 시계가 틀리면 멀쩡한 인증서로도 서버가 안 뜬다). **딸려 나온 것 = 그 경고가 보이지 않고 있었다** — fleet·order-sim 이 `fmt::init()` 이라 `RUST_LOG` 없으면 기본 ERROR 였고, 그래서 #129 의 *"listening WITHOUT TLS … must not be shipped"* 도 **기본 기동에서 한 번도 안 보였다**. 셋 다 info 로 통일. 검증 = 양성/음성 실기동 대조(5일 → WARN · 397일 → WARN 0). **잔여 = ⓑ**(만료 임박을 관제/헬스 표면에 노출) **· ⓒ**(회전 절차 문서화 + **무중단 재적재** — 지금은 기동 시 1회 적재라 재시작이 필요하고, 이는 `SyncFleet`(ADR-039)이 *"재시작 없이 반영"* 을 요구한 것과 같은 성격이다). 〔원문〕 **인증서 만료 감시·회전 운영 (#129 신설 — ADR-041 이 스스로 가장 약한 고리라 적었다)** — 잎사귀 397일 · CA 3650일로 발급하지만 **만료를 아무도 보고 있지 않다.** 현장망에 인터넷이 없어 ACME 류 자동 갱신이 성립하지 않으므로 회전은 사람 몫이고, 그러면 **알림이 유일한 방어선**인데 그것이 없다. 만료된 인증서는 조용히 실패하지 않는다 — **관제 화면이 통째로 안 뜬다.** 필요한 것 셋: ⓐ 기동 시 남은 일수 로그·경고(가장 싸다) ⓑ 만료 임박을 관제/헬스 표면에 노출 ⓒ 회전 절차 문서화(누가 언제 `--reissue` 를 도는가 · 무중단으로 갈아 끼우려면 서버가 **인증서를 다시 읽어야** 한다 — 지금은 기동 시 1회 적재라 재시작이 필요하다). ⓒ의 무중단 재적재는 `SyncFleet`(ADR-039)이 *"재시작 없이 반영"* 을 요구했던 것과 같은 성격의 요구다 | 첫 고객 사이트 또는 인증서 수명이 실제로 문제가 될 때(가장 이른 신호 = 개발 인증서 397일 만료). **ⓐ는 지금도 거의 공짜** | #129 |
| **B29** | **제품 보안 / 사이버보안 규제 대응 — 기능이 아니라 시장 진입 조건 (Master #128)** · **조사 문서 = [docs/security/](../../docs/security/)** (유럽·미주·아시아 전수, #128) · **절차·판정 SSOT = [vulnerability_management.md](../04_implementation/vulnerability_management.md)** (#129). **✅ 슬라이스 1 완료(#129, ADR-040) — ①(취약점 처리 절차 + SBOM) 종결.** 감시가 0 에서 생겼다: 스케줄 스캔(매일 03:00 UTC, 막는다) + PR 보고(안 막는다) + 출하 단위 부품표 6종 · `SECURITY.md` · 판정 체계 2벌(`.cargo/audit.toml` · `deploy/audit-npm.mjs`). 첫 실행 권고 10건 중 **8건 해소 · 2건 판정**(`rsa` = 락파일에 있고 빌드엔 없다 · `react-router` = RSC 모드 미사용). **⚠ 잔여 1건 = 제품 보안 연락처** — GitHub 비공개 신고는 **비공개 저장소에 없는 기능**이라(API 404) 지금 창구는 비공개 리포 `[SECURITY]` 이슈이고, 출시 전 연락처 지정이 **Master 결정**(HC-2026-08-02-001). **⚡ #136 관측 — 공개 전환이 이 잔여를 통째로 푼다**: private vulnerability reporting 은 공개 저장소 기능이라(`SECURITY.md` 가 직접 그렇게 적어 뒀다) Master 의 *"1.0.0 후 새 리포에 코드만 + 공개 검토"*(ADR-044)가 실현되면 창구 문제가 해소된다. **같은 카드 한 장이 세 제약을 함께 푼다** — ⓐ 브랜치 보호·rulesets 무료 개방(지금 403) ⓑ **Actions 무제한**(= CI 쿼터·`[skip ci]` 정책이 통째로 불필요해진다, CLAUDE.md §CI 실행 정책) ⓒ 이 창구. ⚠ 단 **공개 범위 판단이 선행**한다 — 기본 브랜치가 develop 이라 저장소 첫 화면에 `.cowork/`(협업 기록·세션 로그·ADR)가 그대로 보이고, Prior IP 경계 판단도 같은 자리다(*"코드만"* 안이 이 문제를 함께 푼다). **✅ 슬라이스 2 완료(#129, ADR-041) — ②(TLS) + B30(gRPC 인증) 종결.** 네 표면이 직접 TLS 를 종단하고, 설치 시 만드는 **사이트 CA**(`probe-cert-issue`)가 인증서를 내며, Solution·order-sim → Fleet gRPC 는 **mTLS** 다. 평문 수신은 **`insecure-plaintext` cargo feature 뒤에만** 존재한다(런타임 스위치 기각 — 현장에서 "일단 꺼 보라"로 돌아온다). 조사 §5.1 **C1 해소** · §5.2 **① 해소**. **딸려 나온 것 = CI 가 `serve` feature 를 한 번도 빌드하지 않고 있었다**(미사용 import 1 + clippy 오류 4가 그 뒤에 있었다) → CI 에 서버 엣지 스텝 신설. **남은 순서 = ③ 62443-4-2 제품 인증**(4-1 선행, 준비 기간 길다) · 잔여 갭 = **인증서 만료 감시·자동 갱신 부재**(ADR-041 의 가장 약한 고리) · **C6 기계류 변조 증거 로그**(Fleet 개입 감사 미확인) · C3 보안 업데이트 경로(MS-008 Agent). 〔원문 순서〕 실제 부담 순서 = ① **취약점 처리 절차 + SBOM**(CRA **2026-09-11** 신고 의무가 가장 먼저 도래 · 코드 변경 거의 없음 · **IEC 62443-4-1 결함/패치 관리와 같은 산출물**이라 한 번에 둘을 만족) → ② **TLS**(아래) → ③ **62443-4-2 제품 인증**. **시장 기준선 확인** = AMR 플릿 관리 경쟁 제품이 이미 `62443-4-2 SL-C 3` 정합 표방 → *언젠가의 규제 대비*가 아니라 **지금 RFP 비교 항목**. **미주는 법이 아니라 조달로 들어온다**(NIST IR 8259 · CISA Secure by Design · OMB M-22-18 SBOM 증빙). **아시아** = 일본 JC-STAR(자발적·소비자 IoT 기준선, 직접 대상 아님) · **중국 MLPS 2.0**(운영자 의무이나 **우리 제품이 그 통제를 지원해야** 고객이 통과 — 세분 접근통제·감사로그·전송암호화가 기능 요구로 들어온다) · 한국 미확인. 소비자 라벨링(영국 PSTI·싱가포르 CLS·미국 Cyber Trust Mark)은 **범위 밖**. 〔이하 TLS 축 원문〕 — *"유럽에서 통신보안 관련 검증이 이루어지고 있고, Secure 가 안 된 소프트웨어는 유럽에 팔 수 없게 되어가고 있다. HTTPS 지원은 필수."* 〔규제 실사 — #128 검색, **법률 자문 아님·사내 확인 필요**〕 걸리는 것이 **둘**이고 **TLS 는 그중 가장 작은 조각**이다. ⓐ **CRA (EU) 2024/2847** — 발효 2024-12-10, **취약점 신고 의무(Art. 14) 2026-09-11**(≈6주 뒤), 본 의무 **2027-12-11**. 대상 = EU 시장의 *디지털 요소를 가진 제품*(산업 제어 소프트웨어 명시적 포함). Annex III **Class I/II 는 방화벽·VPN·부트매니저 등**이라 Probe 는 **기본 범주(자체 평가)** 로 보이나 **확인 필요** — 범주가 갈리면 제3자 인증기관이 붙는다. 요구는 TLS 가 아니라 **security by design + 취약점 처리 절차 + 기술문서 + CE 마킹**이고, 지속 의무는 **취약점 처리**다. ⓑ **기계류 규정 (EU) 2023/1230** — **2027-01-20 이후 시장 출시 기계류 전량**, 기계류에 **사이버보안 요구가 처음으로 구속력을 갖는다**. 두 조항이 우리를 직접 가리킨다: *"안전에 영향을 주는 HW/SW 는 우발적·의도적 변조에 견뎌야 하고, **정당한 개입과 부당한 개입 모두를 남기는 변조 증거 로그**를 보유"* · *"AMR 은 감독자에게 실시간 정보를 주고 **정지·재배치·시작으로 개입**할 수 있어야 한다"*. **후자는 관제 화면이 이미 하고 있는 일**이고, **전자는 갭 후보** — `audit_log` 는 Solution 쪽 CRUD 감사이고, **Fleet 의 운영자 개입(취소·E-stop·되감기)이 그 수준으로 남는지는 미확인**. ⚠ 제품 범주·적용 여부·사내 준비 체계와의 정합은 **Master 확인 대상**(AI 검색 결과이지 법률 판단이 아니다). 〔현재 상태 — #128 실사〕 **인바운드 4표면이 전부 평문**이다: Solution HTTP(`serve.rs` axum) · Fleet gRPC(tonic) · Fleet WS(axum) · order-sim HTTP. `rustls` 는 **`tech_stack` 에 적혀 있으나 실사용은 sqlx 아웃바운드 DB 한 곳뿐**이다(선언과 실물이 갈라진 자리). 〔결정거리 = ADR 후보〕 ⓐ **종단 TLS vs 리버스 프록시 위임** — 후자는 배포 형상에 의존하고, 현장 설치형 제품에서 *"프록시를 깔아 두었다"* 를 전제할 수 있는지가 갈림길 ⓑ **인증서 공급·회전** — 현장망은 공인 CA 도 인터넷도 없을 수 있다(사설 CA? 자체 서명 + 핀? 설치 시 발급?). 회전 없는 TLS 는 감사에서 반쪽 ⓒ **서버 간 mTLS 여부** — Solution→Fleet gRPC 는 지금 인증이 **아예 없다**(WS 만 ADR-029 로 JWT). 신뢰 경계를 어디에 그을지 ⓓ **개발·시뮬 환경의 평문 허용 범위**(끄는 스위치가 생기면 그게 곧 출하 사고 경로 — #113 `test-support` 처럼 **feature 로 불가능하게** 만들 것인지) ⓔ MQTT/VDA5050 TLS(도입 시) ⓕ 평문 리다이렉트·HSTS. 〔연결〕 **ADR-029 가 이 축에 직접 걸린다** — WS 액세스 토큰을 서브프로토콜에 실어 보내는데, 평문 위에서는 그 토큰이 그대로 전선에 흐른다. 즉 TLS 는 규제 이전에 **ADR-029 의 전제**다. ADR-029 §Consequences 의 *비대칭 키 전환*(별도 신뢰 도메인 배포 시)과 같은 문 뒤에 있고, **B23**(JWT 검증 3중복 → 공용 크레이트)도 그때 함께 도래한다 | **HTTP 축이 정리되는 대로**(Master #128) — 또는 배포 형상 확정(B10 과 같은 자리) · 첫 고객 사이트 · 인증 준비 착수 중 먼저 오는 쪽 | #128 |
| **B26** | 🔼 **TASK-169 승격 (#150)** — **운반물 소재 판정 구현 (ADR-035 Accepted, #125 Master 승인)** — 계약에 이 축이 통째로 없다: 로봇 적재 보고(VDA5050 `loads` 미매핑) · 감지 능력 선언(로봇·설비 양쪽) · 판정 자리(`RobotSnapshot`·`RobotLive`) 전부 부재. 설계는 #125 에 서고 **승인까지 끝났다**(증거 사다리 L1→L2→L3 · 3값 + 근거 등급 · (로봇×설비) 단위 pin · 정책 축 하나 = 사실로 인정할 최저 등급 **기본 L2** + **설비** 단위 덮어쓰기 · 미달은 확인 큐 + 감사 · `CancelKind::Unknown` 동반 · 불일치율은 분해 7 후속) — **남은 것은 착수 시점뿐**. ⚠ 그 전까지 **`CancelKind::InFlight` 는 "배차됨"의 뜻**이지 "운반 중"이 아니다(집하 전 취소도 `InFlight` 로 나간다) | **둘 중 먼저** — 슬라이스 ③(기한과 실패)이 짐의 소재를 요구할 때 · 첫 실어댑터(B2)가 `loads` 를 들고 올 때 | #125 |
| **B25-원안** | **`StatusUpdate` 왕복이 반쪽이다 — 상위가 `linked_mission_ids` 를 안 본다** — #125 실사. `OrderStatus.linked_mission_ids` 는 proto 에 있고 Fleet 이 **빈 벡터로 채운다**(`serve.rs` `get_order_status`). 오더 시뮬은 그것을 읽지 않고, 관제는 `OrderLive.mission_ids` 로 따로 받는다. 즉 상위 시스템은 자기 오더가 **몇 개의 작업으로 갈라졌는지** 물어볼 길이 없다 — 부분 완료(`PartiallyCompleted`)를 받았을 때 *"어느 구간이 남았나"* 를 되물을 수단이 정확히 이것이다 | `PartiallyCompleted` 가 실제로 발생하는 축이 서거나(협력 이송 UC-D2 · 다구간 오더), 상위가 미션 단위 조회를 요구할 때 | #125 |
| **B33** | **한 솔루션에서 시뮬레이션과 라이브는 양립하지 않는다 (Master #131 지시)** — *"라이브 = 현장 실제. 애초에 발생할 위험을 차단시켜야 된다."* **라이브 솔루션에서는 시뮬레이션을 쓸 수 없다(오더·로봇 둘 다)** 이고, 대신 **오더 수동 발행은 관제 화면**이 맡는다. 이것이 역할 게이트보다 강한 답이다 — 역할은 *누가* 를 막고 이것은 *언제* 를 막으므로, 누가 눌러도 사고가 나지 않는다(#113 *위험은 문서 경고가 아니라 구조로 불가능하게*). **⚡ 어휘는 이미 계약에 있다** — 솔루션 실행 축이 `Running(Simulation)` | `Running(Live)` 로 **이미 배타**다(`entities/solutions.rs`). **없는 것은 개념이 아니라 그걸 읽는 쪽**이다: ⓐ order-sim 은 자기가 어느 솔루션에 붙었는지도 모른다(`FLEET_GRPC_URL` 하나로 붙어 쏜다) ⓑ Fleet 은 `order_source = ORDER_SIM` 을 그냥 수용한다(`InitFleet` 에 실행 모드 필드가 **없다** — `solution_id` 는 있다) ⓒ 클라는 라이브 여부와 무관하게 시뮬레이션 섹션을 띄운다. **세 층 중 어디서 막을지가 착수 전 결정**이고, 권장은 **출하 형상(라이브 사이트에 시뮬 바이너리를 안 넣는다) + Fleet 거부(승격으로 라이브가 되는 경우) + 화면 부재** 조합. **딸려 열리는 것 2건** = 관제 수동 발행(**B11 잔여의 비활성 「오더 추가」·「미션 추가」 버튼이 그 자리**) · **B27**(`OrderSource` 에 *관제·사람* 계층이 없다 — `Mes`/`Wms`/`OrderSimulator` 뿐) — **대체 경로가 먼저 서지 않으면 이 차단은 기능 후퇴**다(라이브 현장에서 손으로 오더를 넣을 길이 사라진다). **B21**(거부를 원인으로 만드는 환경 시뮬)의 자리도 이 규칙 안으로 들어온다. 착수 시 **ADR 후보**(나중에 반드시 "왜"를 묻는 종류). **⚡ ⓐ 종결(#135, ADR-043 Accepted)** — `SyncSimulation` 이 실물로 섰다: order-sim 이 `solution_id` 를 보유하고 배너·`/state` 로 말하며, push 는 `Running(Simulation)` SQL 필터가 구조로 라이브를 제외한다(**차단의 첫 절반 성립**). 나머지(화면 부재·Fleet 거부·수동 발행 대체 = B27)는 이 행 유지 | 관제 수동 발행(B11 잔여)이 서거나 첫 실사이트 준비가 올 때 — **차단보다 대체 경로가 먼저** | #131 → #133 | **⚡ #197 재실사 — 트리거 축은 ADR-070 · TASK-181 로 분리 승격.** 시작 트리거 7갈래를 세었고(T1~T7) **로봇 시뮬이 Fleet 프로세스 안에 있다**는 것이 이 행에 없던 사실로 드러났다(표는 오더 축 ⓐⓑⓒ 중심). 개념설계 SOL-SLN-003 이 답을 갖고 있었다 — **Live 절차에 시뮬레이터 기동 요청이 없으므로 차단이 경로의 부재로 성립**. ⓑ Fleet 거부 · ⓒ 화면 부재의 **트리거 절반**을 TASK-181 이 가져간다. **이 행에 남는 것 = 라이브 발행 차단**이고 트리거는 그대로 「대체 경로가 먼저」(B11 · B27)다.
| **B34** | **권한 모델 전면 재정립 — 전체 권한 표 (Master #131 지시: 지금 고민하지 않는다)** — *"소프트웨어 개발 막바지에 모든 기능이 동작할 때 전체 권한 표로 만들고 재정립하는 게 맞을 것 같다."* **⚡ #142 — 모델이 확정됐고 AI 추정이 폐기됐다.** Master: *"애초에 설계할 때 **단순하고 쉬운 권한관계를 유지하고 싶어서 4단계 포함관계**로 정한 거야."* · *"내가 **dev/admin** 이라고 하면 **admin 까지 가능**하다는 뜻이고, 내가 **dev** 라고 하면 **admin 도 불가능한 개발자만** 가능한 일이야."* → **전순서 4단계**: Developer ⊃ Administrator ⊃ Manager ⊃ Operator. **아래에 적혀 있던 「사다리가 아니라 두 축 · 부분순서 + 축별 상한」 추정은 틀렸다** — *"Admin 이 못 하는 것"* 은 두 번째 축이 아니라 **사다리 맨 위에만 있는 능력**(패키지 등록)이다. **#142 에서 구현·문서를 전량 정렬**했다(서버 `role_at_least` 단일 비교 · 클라 `MINIMUM_ROLE` 표 + 포함관계 불변식 테스트 · `authz_sweep` rung 화 · ui_spec §7.1 · ADR-046 §3-1). 발견된 실결함 3건 = 승격(#092)·호스트 설치(#141)가 `role == "Administrator"` 로 **Developer 를 배제**, 패키지 등록이 **Administrator 까지 열려** 있었음. **남은 B34 범위 = 전 기능이 동작할 때의 전체 권한 표**이고, 모델 자체는 더 논의할 것이 없다.
| **B32** | **`CancelOrder` 는 모르는 오더도 받는다 — 어느 층도 판정하지 않는다 (#131 실측)** — `accepted: true` 가 **상수**다(ADR-034 *Queued, not judged* — RPC 시점에 판정하면 한 틱 낡은 세계를 읽는다). 그래서 **알 수 없는 `external_id` 도 202** 이고, 그 오더에는 상태 보고가 **영원히 오지 않는다**. 우리 콘솔에서는 도달 불가다(화면이 실발행만 보여 주고 끝난 줄엔 버튼이 없다) — **실 MES 가 붙으면 다르다**: id 를 오타 낸 상위는 수용 응답을 받고 취소된 줄 안다. 고치려면 판정 시점을 옮겨야 해서 **ADR-034 의 결정을 다시 여는 일**이고, 그 전에 *"수용 = 큐에 넣음"* 이 계약 문서에 그렇게 읽히는지부터 본다. 지금은 `http.rs::cancel_handler` 주석과 검증 대조가 이 사실을 고정한다 | 실 MES/WMS 연동 또는 상위가 취소 결과를 되묻는 요구가 올 때 | #131 |
| **B38** | **라이브 WS 프레임 경량화 — TASK-157 ⓪ 의 후신 (#134 진단 정정으로 분리)** — 프레임 무게는 종결 재방송이 아니라 **대기열 재직렬화**다(실측 220건 = live 적체 200 + 종결 20 캡, 큐 가드가 ~100 KB 상한). 유효한 다이어트 = **오더·미션 행 전체가 프레임을 떠나고 집계 카운터로 대체** — #134 실사로 안전함은 확인됨(콘솔은 행을 개수 집계에만 쓰고 상세 필드 소비처 0곳, 오더 레인 서사는 이벤트가 나름. 덤 = 누적 완료 수가 처음으로 가능해진다). 되감기와는 이제 무관(저장·전송 모두 압축이 처리) — 순수 라이브 WS 대역 안건. 델타 계약(ADR-042 범위 밖)과 같은 자리에서 함께 판단해도 된다 | 라이브 WS 전송이 실제 병목이 되거나(다로봇 현장), 프레임 계약을 여는 다른 작업이 올 때 | #134 |
| **B39** | **발행 자산에는 고아 회수가 없다 — janitor 가 staging 에만 있다 (#136 실측)** — `storages/map/staging/` 은 `sweep_staging`(TTL **24h** · 기동 시 1회 + **매시** janitor, ADR-028 §7)이 지키지만 **발행된 `storages/map/maps/` 에는 그 대응물이 없다**. 회수 경로가 오직 **DB 행 삭제 연동**이라(`delete_version` → `remove_dir_all(storage_path)`), 행이 사라지는 경로를 타지 않은 자산은 **영구히 남는다**. `storages/ota/` 도 같은 구조다(`force_delete_sw_package` → `remove_file`. 실측은 **DB 6행 = 디스크 6파일로 정합**이나 원리는 동일). **실측(#136)**: `map_versions` **DB 2행** vs 디스크 버전 디렉터리 **42개** → **고아 40개**(파일 400개 · 0.33 MB)와 **빈 `{map_id}` 디렉터리 40개**. 뒤엣것은 **별개 원인**이다 — `delete_version` 이 `{map_id}/{hash}` 만 지우고 **부모 `{map_id}` 는 남긴다**. **#136 에서 일회성 정리 완료**(디렉터리 82→2 · 파일 927→527 · 3.8M→2.3M, DB 참조 2건 보존 확인) — 그러나 **구조는 그대로**라 개발·테스트를 돌리면 다시 쌓인다. ⚠ **#113 의 *"E2E 전후 16개 테이블 delta 0"* 는 DB 기준이었고 파일시스템은 그 게이트 밖이었다** — #128~#136 이 반복한 *"검사는 선언돼 있는데 그 자리에 도달하지 않는다"* 의 **여섯 번째 변주, 이번엔 디스크**. 〔유효 형태 후보〕 ⓐ **DB 기준 sweep**(참조 없는 디렉터리 회수 — staging janitor 와 **같은 자리**에 붙이면 된다) · ⓑ **부모 디렉터리 동반 회수**(한 줄) · ⓒ **E2E 게이트에 디스크 delta 0 추가**(#113 의 DB 판정과 짝을 이룬다) | 개발 중 재축적이 눈에 띄거나 **배포 형상 확정 시(B10 과 같은 자리)** | #136 |
| **B40** | **콘솔이 조용히 틀린 것 2건 — 실행이 드러냈다(#137 E2E 콘솔, 기존 결함)** — ⓐ **관제 알람 스트립 React 중복 키**(`AlarmRaised-4150-2222…`): 같은 알람이 두 번 그려지거나 **하나가 조용히 빠질 수 있다**. 키가 `종류-시각-로봇` 조합이라 같은 틱에 같은 로봇이 두 번 나면 충돌 — 알람 축이 실데이터를 갖는 순간(B20) 실제로 물린다 ⓑ **`<h2>` 안에 `<h6>` 중첩** — DOM 중첩 위반이라 낭독기 헤딩 구조가 깨진다. **둘 다 E2E 68/68 을 통과시키면서 살아 있었다** — 콘솔 경고는 어떤 게이트도 안 본다(#130 *"출력되지 않는 경고는 없는 경고다"* 의 반대 판본: **출력되는데 아무도 안 보는 경고**) | 관제 화면 손질 라운드(#121 세부 3건 · B22 와 같은 자리) 또는 알람 축이 실데이터를 가질 때(B20) | #137 |
| **B41** | **플러그인 경계가 라이선스 효력을 정한다 (ADR-045 후속)** — AGPL 이중 라이선스에서 **실제 레버는 §13 과 "플러그인이 파생물이 되는가"** 다. Probe 가 Plugin·Port 아키텍처이므로 **아키텍처 결정이 곧 수익 모델**이다: Rust 정적 링크 플러그인은 명백한 파생물이고, 별도 프로세스로 gRPC/MQTT 만 주고받으면 훨씬 다투기 쉽다. SI 가 쓰는 현장별 어댑터가 어느 쪽에 서느냐가 상용 라이선스 수요를 만든다. **하드코딩으로 카피레프트를 강제하는 안은 기각**(AGPL 은 수정이 아니라 배포·네트워크 제공에 걸리고, 발동해도 소스는 *그들의 사용자*에게 간다). 딸림 = **Pretendard 거취**(#133 이 *"선언만 있고 로드된 적 없다"* 로 판정 — 안 실으면 의존성에서 빼는 게 맞고, 싣으면 OFL 전문 동봉 의무) · **직무발명 경계 문서화가 공개보다 먼저**(AI 의견, 판단은 Master) **⚡ 절반 해소(#139)** — 딸림 2건 중 **Pretendard 종결**(실측: #133 이 실제로 로드하게 고쳐 뒀다 → **싣고 있으므로** OFL 전문 동봉 + NOTICE 기재. ADR-045 의 "안 실으면 빼라"는 낡은 전제였다) · **카피레프트 검사가 장치가 됐다**(`dependency_licenses.rs` 트립와이어, 양성 대조 완료). 〔본체 실측〕 **out-of-process 경로가 아직 없다** — `libloading`·`dlopen`·`abi_stable`·`extern "C"` **0건**, 플러그인 13종 전부 path dependency **정적 링크** in-tree. **오늘은 전부 명백한 파생물이라 회색지대가 없다.** 남은 결정 = *제3자 어댑터에 out-of-process 를 열어 줄 것인가*(열면 상용 수요가 준다) — **근거가 아직 얇고 트리거(B2 첫 실어댑터)가 안 왔다.** 잔여 = 직무발명 경계 문서화(Master) | **도래 트리거 = B2 첫 실어댑터 착수 시** (ADR-045 실행 4/6 은 #139 에 완료) | #138 → #139 |
| **B42** | **icon-map §9 — 네 화면의 MUI 이름이 아직 구현이 고른 것이다** — §5 가 "대응 없음"으로 적었던 8종은 실제로 `PromotionGateDialog` · `InstructionStepEditor` · `OrderSimulation` · `AppShell`(관제 운영 현황)에 있다. #138 이 §9 를 신설해 실제 임포트를 전건 대조해 적었으나 **이름은 구현이 골랐다** — 그 구간만 표가 SSOT 가 아니다. 디자인이 확정하면 §9 머리의 「디자인 확정 대기」 경고를 지운다. 창구 = `design-context.md`(정본 = 캔버스, **고칠 땐 먼저 받아 얹어 쓴다**) | **디자인 회신 대기** | #138 |
| **B43** | **agent 를 도커 이미지로 — 시뮬레이터마다 하나씩 (Master #143 아이디어)** — *"주문 시뮬 - agent 도커, 로봇 시뮬 - agent 도커 이렇게 테스트해도 되겠다"*. 실호스트 여럿 없이 **다호스트 발견·등록·원격 설치**를 시험할 수 있다 — 지금 형상은 한 기계에서 loopback 으로만 돌아 「호스트가 여럿」이라는 전제가 한 번도 안 밟혔다(mDNS 크로스 OS 미확인도 같은 뿌리). ADR-046 의 *"인스턴스 설치 = 사람"* 이 컨테이너에서 무엇이 되는지도 여기서 갈린다. **Master 지시로 별도 논의 예정**(*"이건 나중에 따로 이야기해보자"*). 〔**#147 — 검증용으로 한 번 지어 보았고, 그 실행이 결정거리 둘을 미리 알려 줬다**〕 Master 제안(*"리눅스 도커에 agent 를 가볍게 올려서 테스트"*)으로 `deploy/Dockerfile.agent` 를 짓고 **같은 `agent-id` 를 공유하는 컨테이너 2대**를 서로 다른 루프백 주소에 게시해 TASK-167 ① 복제 감지를 실기동으로 확인했다(한 호스트에서는 만들 수 없는 조합이다). **딸려 나온 사실 2건이 곧 B43 의 설계 결정이다** — ⓐ **mDNS 가 NAT 를 못 넘는다**: 컨테이너는 광고를 띄우는데 서버가 받은 `via` 는 **`udp` 하나뿐**이었다. 컨테이너로 출하하면 **발견 두 갈래 중 하나가 사라진다**(host 네트워크 · macvlan · 또는 발견 대신 주소 등록 중 택일이 필요). ⓑ **컨테이너 호스트명은 컨테이너 id 다**(`7f664cba4029`) — 승인 폼의 이름 프리필이 **의미 없는 16진수**가 되므로, 이름을 어디서 받을지가 결정거리로 선다(#146 이 세운 *"이름은 사람이 갈라 준다"* 가 여기서 더 세진다). ⚠ **그 Dockerfile 은 출하 형상이 아니다** — 검증 도구로 명시해 두었다 | 별도 논의 후 | #143 → #147 |
| ⚡ **B44** | 🔼 **TASK-167 ③ 으로 편입 (#146)** — 정체 복구의 **재료**가 더 큰 쓸모로 붙었다: 후보가 hwinfo·osInfo 를 실어 오면 서버가 *"CPU·RAM·디스크·호스트명이 「R-110 컨트롤러」와 일치합니다 — 그 행일까요?"* 를 제안할 수 있고, 사람의 일이 **판단에서 확인으로** 준다. 원안 그대로 유효하다: **후보를 살찌운다 — *"이 호스트가 어디에 무슨 용도로 있는가"* (Master #144 아이디어)** — *"agent 가 os 자원에 접근 가능하다면 cpu·ram·disk 같은 hw 자원정보, 설정된 ip 목록, HOST 설명을 스캔 응답에 넣어주면 「아 이거 무슨 용도로 여기 넣었구나」 알 수 있었을 것 같다"* (**구체적 제안이 아니라 발상** — Master 명시). **Master 지시 = 전체 흐름 관통 후에 살 붙인다.** 〔이미 있는 것〕 hwinfo 는 **수집하고 있다**(`HostIndicators` — cpu·mem·disk·코어·uptime) 다만 **승인 뒤 헬스 스트림**으로 오지 **승인을 판단하는 화면**에는 없다. 정작 필요한 순간이 앞쪽이라는 것이 이 발상의 핵심이고, 후보에 `via`(발견 갈래)를 둔 것과 **같은 근거**다(KB #47 — 진단은 승인 앞에 있다). 〔갈림길 — 다시 열 때 재지 말 것〕 **발견 응답은 인증 전 브로드캐스트라 아무나 듣는다.** hwinfo·IP 목록을 거기 실으면 **정찰 정보를 방송**하는 것이라, 유력한 자리는 페이로드가 아니라 **승인 직전 이미 호출하는 인증된 `GetStatus`**(`observe_state` 가 그 순간 후보의 제어 표면에 붙는다). 〔용도 vs 정체〕 **용도는 유도된다** — 그 호스트의 `sw_instances` 행들이 곧 용도다(빈 호스트만 예외). 자유 텍스트 「용도」 칸은 같은 사실을 두 곳에 두는 일(KB #31·#33). **유도가 안 되는 것은 정체**(어느 랙·어느 로봇)이고 그것은 ① 심는 사람이 적고 → ② 승인자가 확정 → ③ **결속(TASK-065)이 질문을 없앤다** 순서다. ⚠ 라벨을 `sw_instances` 에 두면 **한 호스트에 SW 둘일 때 라벨이 두 벌** — 그 중복이 아파지는 순간이 ADR-046 의 **호스트 1급화 두 번째 트리거**. 〔**#144 후반 — Master 가 모양을 좁혔다**〕 *"인증 후, agent 에게 hwinfo 를 별도로 가져올 수 있는 api 랑 hwState 를 가져올 수 있는 api 를 나누면, hwinfo 는 한번만 가져와도 되고(고정된 정보), hwState 는 실시간으로 변하는 정보니까"* + *"osInfo 이것도 필요할까?"* → **① 분리는 신규가 아니라 정리다** — 지금 `HealthReport` 가 **정적 셋**(`core_count`·`memory_total_bytes`·`disk_total_bytes`)을 매 틱 나른다. proto 주석이 *"프레임 크기가 곧 상시 대역"* 이라 적어 둔 바로 그 자리에서. **② 「한 번만」의 함정 = 정적 ≠ 불변**(RAM 증설·디스크 교체·OS 업그레이드) → 헬스 프레임에 **`host_info_revision`(짧은 해시) 한 칸**을 두고 바뀌면 다시 당긴다(`SyncFleet`·`SyncSimulation` 의 **해시 no-op** 과 같은 장치). **③ osInfo 는 표시용이 아니라 판정용으로 필요하다** — 특히 **arch**: aarch64 호스트에 x86_64 바이너리를 깔면 **설치는 성공하고 기동만 실패한다**(#144 실기동에서 실제로 본 모양). 매니페스트가 `requires:{os,arch,min_os_version}` 을 선언하고 agent 가 **풀기 전에** 대조하면 그 실패가 로봇의 시간을 쓰기 전으로 당겨진다 → **읽는 쪽이 있는 필드**(KB #32 기준 통과). **④ 모양** = `GetHostInfo` 신규(agent 가 서버, Solution 이 당긴다: os·arch·버전·CPU·총 메모리·디스크·**NIC/IP 목록**) + `ReportHealth` 는 동적만 + `host_info_revision`. **아래 축(`managed_sw.proto`)은 손대지 않는다** — 타사 계약은 셋으로 유지. **⑤ 승인 화면에 새 왕복이 안 생긴다** — `observe_state` 가 승인 직전 이미 그 agent 에 붙는다. ⚠ 실사: `probe-system` 은 **정적 플랫폼 정보를 노출하지 않는다**(코어 수·uptime·cpu·memory·disks·io 뿐) — `sysinfo` 가 이미 가진 값이라 포트에 한 겹 더하는 작은 일. 〔AI 의견〕 읽는 쪽이 **TASK-160**(기준정보·소프트웨어 화면)이므로 **TASK-160 과 한 몸**으로 가는 것이 맞다 | **TASK-160 착수 시** (④ 뒤) | #144 |
| **B46** | **agent 가 프로세스 목록을 본다 — 「멎었다」와 「안 돈다」를 가르고, 강제 종료가 열린다 (Master #145 발의)** — *"agent는 os의 process list를 검색가능하니까, 실행 중인데 응답하지 않는 것인지, 아예 프로세스가 실행되지 않은 것인지 구분 가능해. (…) 이러면 강제 종료도 가능해."* 〔이것이 푸는 것〕 지금 `Unreachable` **한 값이 두 사실을 겹쳐 든다** — agent 에 못 닿음 / agent 는 멀쩡한데 그 프로그램이 무응답. 앞은 아무것도 못 하고(Master 결정 = 전부 비활성) **뒤는 되살릴 수 있는데**, 같은 값이라 화면이 그 문을 못 연다 — #144 가 남긴 *"멈출 수도 없는 상태"* 와 같은 막다른 길. **추측 대신 관측으로 가른다.** 〔상태 5값이 된다〕 프로세스 없음=`Stopped` · 있고 응답=`Running` · **있는데 무응답=신규 값** · agent 안 닿음=`Unreachable`(화면 「연결 끊김」) · 안 물어봄=`Unknown`. 〔실측 — 절반은 이미 서 있다〕 agent `Supervisor` 가 **자기가 띄운 프로세스의 손잡이를 든다**(`Slot::Running(Child)`) → **강제 종료는 지금도 기술적으로 가능**하고 없는 것은 계약(버튼·RPC)뿐이다. 그 코드 주석이 이미 같은 논지를 적어 뒀다(*"못 본 것이 아니라 자기가 내린 것이고, 둘의 차이는 운영자가 다음에 무엇을 눌러야 하는지를 바꾼다"*). **빠진 것 = `Child` 는 agent 재시작에 사라진다** → 그때 도는 것을 알려면 프로세스 목록이 필요하고 `SystemMonitorPort` 는 `snapshot()` 하나뿐이라 **포트를 한 겹 넓혀야 한다**(B44 hwinfo 와 **같은 자리 — 함께 가는 것이 맞다**). 〔⚠ 안전〕 강제 종료는 `Control(Stop)` 의 **거부권을 우회한다**(#143 — 무응답이라 물을 수가 없다). 그래서 **무응답일 때만** 열고, 안전은 **관제에게 묻는다**(#142 — 조건 넷은 그 SW 가 아니라 관제가 안다). **결속(`robot_instance_id`)이 갈림길을 준다** — 기계에 붙은 설치본이면 관제 질의 선행, 어떤 기계도 아닌 호스트면 바로. 그 경로는 **TASK-064 ④(오더 축)** 다. 〔**#147 Master 결정 — 등급이 먼저 정해졌다**〕 강제 종료는 **developer 전용**이다(`solution:forceStop`). 정상 정지는 아래 축에 안전을 묻고 **거부를 존중**하는데 이 조작은 **그 질의를 건너뛰므로**, 급할 때 손이 가는 자리에 둘 버튼이 아니다. 화면은 이미 그 게이트를 들고 있고(아래 등급에겐 **그리지 않는다** — 흐린 버튼은 *"권한만 있으면 눌러도 되는 것"* 이라고 가르친다), 계약이 붙을 때 서버 `require_*` 가 같은 등급을 쓰면 된다. **이 항목이 도래해도 권한은 다시 논의하지 않는다** | **B44 와 함께** — 또는 TASK-064 ④ 착수 시(안전 질의 경로가 그때 선다) | #145 |
| **B45** | **호스트를 1급으로 — 결속이 설치본마다 따로 서 있다 (Master #145 규모 질문에서 도래)** — 0029 가 트리거를 미리 적어 뒀다: *"호스트는 아직 별도 테이블이 아니다. **1급으로 올리는 것은 여러 인스턴스가 한 호스트를 공유하는 사례가 실제로 보일 때**다."* **그 사례가 왔다** — 로봇 200대 현장이면 호스트마다 `probe-agent` + `robot-drive` 둘이라 인스턴스가 **400+** 이고, 한 호스트에 여럿은 예외가 아니라 기본이다. 〔무엇이 아픈가〕 **결속(`robot_instance_id`·`equipment_id`)이 설치본마다 각자 서 있다**(0030) — 같은 호스트의 두 설치본이 **서로 다른 로봇을 가리켜도 막는 것이 없다.** 조직은 설치본마다 다른 것이 **옳지만**(Master #145 — 누구 것이냐는 설치본마다 다르다), 기계는 *"어느 물리 장비 위냐"* 라 **호스트의 성질**이어서 같은 호스트면 반드시 같다. 지금은 그 차이를 스키마가 표현하지 못한다. 〔B44 도 같은 자리를 짚었다〕 *"라벨을 `sw_instances` 에 두면 한 호스트에 SW 둘일 때 라벨이 두 벌"* — **호스트 1급화의 두 번째 트리거**로 이미 적혀 있었다. 〔지금 안 하는 이유〕 **없는 문제를 미리 푸는 쪽**이다 — 결속이 실제로 어긋난 것을 본 적이 없고, #145 의 화면 처방(목록의 「대상 기계」 칸 + 설치 폼이 호스트의 기존 값을 기본으로 채움)이 **어긋날 기회 자체를 줄인다.** 다만 트리거가 도래했다는 사실은 원장에 남겨야 나중에 잊지 않는다(#141 Master — *"야그니 야그니 하면서 나중에 만들지 않거나 기억하지 못한다"*). 〔착수 시 함께 갈 것〕 호스트 행이 들 것 = 이름·주소·OS·**결속된 기계**·agent 인스턴스 포인터 · B44 의 `host_info_revision`/hwinfo | **결속이 실제로 어긋난 사례**가 보이거나 · B44 hwinfo 를 어디에 둘지 정할 때 · 호스트 단위 조작(전체 정지 등)이 요구될 때 | #145 |
| **B49** | **설비는 종류로 판정할 수 없다 — 종류는 열고 판정은 능력이 든다 (Master #146 현장 지식)** — *"무궁무진하게 많지, 포장, 패키징, 폴리싱, 프레스 등 등등… **공장의 거의 모든 자동화 기계는 설비**라 볼 수 있지."* · *"대신 설비로 **입출력이 몇 개**씩 있을 수 있고, 설비 **내부에 버퍼를 몇 개**쯤 둘 수 있느냐? 의 차이일 수 있는 **그런 지점을 우리는 표준화 공략** 시켜야지."* 〔축이 갈린다〕 **종류**(포장·폴리싱·프레스·STK·MCH…)는 **표준화 불가** → 라벨로 **열어야** 한다(지금 `EquipmentType` **7종 닫힌 어휘**라 다음 공장에서 또 모자란다). **로봇이 어떻게 주고받는가**(입출력 수 · 내부 버퍼 수)는 **표준화 가능** → 여기가 공략 지점이다. 〔실측 격차 3〕 ① 어휘 7종 닫힘 ② **설비가 선언 가능한 능력이 `payload-presence-detection` 하나뿐**(카탈로그 12종 중 `equipment:true` 가 그것뿐 — 입출력·버퍼를 적을 낱말이 **없다**) ③ **`Capacity` 층이 설계에만 있다**(`task_command_domain_model` §E2 — *"`parameters` 를 통해 **슬롯 수**·최대 무게·치수… / 매칭 2단 / 현행 `can_perform` 은 전자만 — AB-2"*). 「슬롯 수」가 곧 버퍼 수다. 〔여는 비용이 작다〕 `equipment_type` 을 **판정에** 쓰는 곳은 `fleet/src/bin/serve.rs:312·337` 의 `CHARGER` **문자열 비교 두 줄뿐**이고 그것도 원래 능력으로 물어야 맞다. 나머지는 필터·표시·동적 폼 스키마이며 `equipment_types` 는 **정적 목록 + null 스키마 raw-JSON 폴백**이 이미 있다(TASK-058C). 〔메모리〕 `master-data-and-capability-are-the-machine` — 신설 전에 능력 카탈로그를 먼저 본다 | 설비 연동 첫 실물(`plugins/adapters/facilities/`) 착수 시 — 또는 **B50 과 한 몸**(작업이 설비를 지목하려면 그 설비가 무엇을 할 수 있는지 알아야 한다) | #146 |
| **B50** | **작업이 설비를 이름으로만 안다 — `TaskBinding` 이 설계에만 있다 (Master #146 예시가 드러냄)** — *"STK-01에서 가져다 MCH-02번 설비에 가져다놔"* 가 실제 요구인데, `task_command_domain_model` §E1 이 설계한 **`TaskBinding { node?, zone?, equipment_id?, payload?, slot? }`** 가 구현되지 않았다. 실측 — `fleet/src/task.rs:74` 의 `target` 은 **`Option<String>`** 이고 Fleet task 도메인은 `equipment` 를 **참조하지 않는다**(0건). 〔이것이 막고 있는 것〕 Master 가 말한 설비의 두 정보(**가동 중인가 · 진입을 허가하는가**)를 물을 상대가 작업 쪽에 없다 — 문자열이라 기준정보와 안 이어진다. 〔범위〕 `Task.target` 타입 변경은 Fleet 코어·VDA5050 매퍼·작업양식·오더 시뮬까지 번지는 **계약 변경**이다. §E1 은 `StepKind` 와 한 몸으로 적혀 있어 **둘을 함께** 보는 것이 맞다. 〔선행 관계〕 B26(운반물 소재 판정)·B27(현장 발원 오더)과 같은 자리 | MS-006(작업 명령) 착수 시 — 또는 설비 연동 어댑터(`plugins/adapters/facilities/`) 첫 실물 착수 시 | #146 |
| **B53** | **관제가 스스로 뺀 로봇을 화면이 모른다 — Circuit Breaker 제외 (#150 실측)** — ADR-015 §4 의 **소프트웨어** 회로 차단(전기 차단기도 VDA5050 도 아니다): `TaskFailed` 연속 **3회**면 `tripped`(`session.rs:118` · `supervisor.rs:8`). `fleet_core` 가 **할당에서 조용히 빼고**(:1782·:1808) 진행 중 작업을 실패 처리하는데(:1089) **로스터에는 흔적이 0** — 운영자는 `준비` 로 보이는 로봇이 왜 일을 안 받는지 알 수 없다. `wire.rs:44` 주석은 *"또는 회로 차단"* 이라 적었고 **코드가 그걸 안 했다** (#150 에서 주석을 코드에 맞게 되돌림). ⚠ **`Offline` 에 접으면 안 된다** — **저자가 다르다**(통신 없음 = 사실 / 연속 실패 제외 = **관제 자신의 판정**). 접으면 *"연락이 안 된다"* 와 *"우리가 뺐다"* 가 한 칸이 되는데 운영자가 할 일은 정반대다. **제자리는 알람 축(B20) 근처** — 「연속 실패로 제외됨」은 **등급 있는 조건**이지 상태 칸이 아니다 | **B20 설계 시** | #150 |
| **B54** | **VDA5050 connection(LWT) 소비자 0 — 통신 축의 재료가 `reported` 하나뿐이다 (#150 실측)** — `ConnectionState{Online,Offline,ConnectionBroken}` + `Vda5050Connection` 이 어댑터 `types.rs:245` 에 **타입만 있고 아무도 안 쓴다**(§3-4 「값은 있는데 아무도 안 만든다」의 또 한 건). TASK-166 ③ 이 통신 축을 `RobotSnapshot.reported` 로 이름을 되찾아 줬지만 그 값이 답하는 것은 *"한 번이라도 보고했나"* 뿐이다 — **연결이 끊긴 것**과 **한 번도 안 온 것**을 아직 못 가른다. MQTT LWT 가 정확히 그 사실을 나르므로 실어댑터 배선(B2) 자리에서 함께 본다 | **첫 실어댑터(B2)** | #150 |
| **B57** | **로그인 서버측 스로틀 (#190 Master 질문 「디도스와 연계해 생각해야 하는가?」)** — 없는 사용자명의 실패는 감사에 안 남긴다(판정 4 ✅ · 붙일 계정이 없다). 그 시도를 **막는 자리는 서버**다: IP · 사용자명 단위 실패 빈도 제한(`/auth/login` · 예 5회/분 초과 = 429 + `Retry-After`). 클라이언트에서 「아이디 없음」을 먼저 가르는 것은 **사용자 열거**(존재하는 계정을 알려 준다)라 하지 않는다 — 존재 여부와 무관하게 같은 응답 · 같은 지연. 현 상태 = 실재 계정만 `failed_login_count` → `locked_until` 잠금 · IP 제한 없음 · 리버스 프록시 없음 | **Master 승인(#190 「제안 승인」)** — 착수 트리거 = 출시 전 보안 경화(HC-2026-08-02-001 과 한 묶음) 또는 인터넷 노출 결정 시 | #190 |
| **B58** | **끄는 순간 진행 중 오더 즉시 재계획(「실시간 전 로봇 적용」)** — ADR-068 결정 5ⓒ 는 「발행된 오더는 못 막는다 · 새 할당 · 새 경로부터」. Master #194 질문 「나중에 실시간 모든 로봇 적용 기능으로 추가로 만들어야 할까?」 = 이 항목. 내용 = 링크 · 노드 · 설비가 꺼지면 그 구간을 지나는 진행 중 오더를 Fleet 이 즉시 재계획(VDA5050 order update · 갈 곳 없으면 정지 + 알림) · 꺼짐 사유 텍스트 · 예약 종료 시각(자동 복구) | TASK-179 S1(Fleet 적용) Done 뒤 · 현장 요구 도래 시 | #194 |
| **B60** | **비교 · 배포 · 관제 규칙을 한 묶음으로 재검토 (Master #198)** — 좌측 메뉴의 「솔루션 비교」 · 「솔루션 배포」는 여전히 `PlaceholderView` 이고, **관제 규칙(`/rules`)도 Master 가 원하는 방향으로 구현된 것이 아니다**. 셋을 따로 손대면 같은 논의를 세 번 하게 되므로, **기본 기능이 어느 정도 완료된 뒤 한 번에** 본다. 〔착수 신호〕 Master 가 「비교 · 배포 · 규칙 보자」고 꺼낸다 — AI 는 그때까지 이 셋에 대한 개별 개선 제안을 올리지 않는다(이월 원장에 있다는 사실만 브리핑에서 유지) | **Master 대기** — 기본 기능 완료 시점 | #198 |
| **B64** | **TASK-186 S3 접속 주소 계약 → MS-006 (#201 AI 판단)** — 규칙은 ADR-073 결정 4(파생 + 개체 덮어쓰기)가 적었고, 주소를 읽는 쪽(로봇마다 포트를 여는 시뮬레이터 · 주행 뷰)이 MS-006 전까지 없다. 소비처와 함께 세운다 · **되돌림 트리거** = 로봇마다 포트의 네트워크 처리 실측(ADR-073 결정 5) | **MS-006 착수 때** | #201 |
| **B71** | **mDNS 후보의 주소를 집합에서 아무거나 집는다 — 걸 수 없는 주소가 원장에 실린다 (#207 CI 실측)** — `agent_discovery.rs` 의 mDNS 갈래는 `info.get_addresses().iter().next()` 로 **정렬도 선호도 없이** 한 주소를 고른다. GitHub 러너에서 그것이 `fe80::944b:45ff:fe30:2279%eth0` 로 나왔다 — **링크-로컬 + 존 id** 라 그 호스트 밖에서는 걸 수 없는 주소이고, 승인·재결속이 이 값을 `sw_instances.host_address` 로 굳히면 원장이 **못 닿는 주소를 들고 있게 된다**(`{host_address}:{control_port}` 로 조작·헬스가 이 값을 탄다 — 683 · 936 줄). UDP 갈래는 관측한 출처(`from.ip()`)라 이 문제가 없다. 〔정할 것〕 주소 선호 순서 — 전역 > 사설 > 링크-로컬 · IPv4 우선 여부 · 여럿이면 `clone_addresses` 처럼 **여럿임을 말할지**. 〔곁가지〕 존 id 가 붙은 주소는 문자열로 저장해도 다른 호스트에서 파싱이 깨진다 | **실 다호스트 발견 착수 시** — 또는 agent 도커화(B43) | #207 |
| **B74** | **맵 툴바 「검색」 팝오버 — 디자인 답 ⓐ (#209 반입 · B37 의 남은 한 칸)** — 로봇 · 설비 · 노드 · 영역을 이름/id 로 찾아 맵을 그 자리로(팬 → 선택 → 팝오버 닫힘 · 노드/영역은 팝업이 없어 **강조 링만**). 여는 자리 = 레이어(눈) 메뉴와 같은 조각(238px · 서로 닫음) · 빈 입력 = 전체 목록 · 새 아이콘 없음. **계약 요청 없음** — 관제가 이미 든 넷 목록 위의 걸러내기. 시안 = `AppShell.dc.html`(#209 반입본 222,096 B). | TASK-060 잔여(관제 뷰)와 함께 — 지시만 하면 착수 가능 | #209 |
| **B56** | **로봇 초기 위치가 글로벌 개체에 있다 — `robot_instances.seed_pose` 는 배치 성격 (#182 ADR-062 곁가지)** — 설비를 타입·개체·배치로 가르면서 드러났다: 초기 위치는 솔루션마다 다를 수 있는 **배치**인데 글로벌 인스턴스 행이 든다. 후보 = 편집기에서 **배정된 로봇**의 초기 위치를 놓는다(솔루션 오버레이 소유). **로봇 인스턴스의 편집기 신설은 아니다**(ADR-062 결정 7 — 편집기가 로봇에 저작할 것은 초기 위치뿐·생성은 양식·배정 화면 존재). 트리거 = 복수 솔루션이 같은 로봇을 다른 자리에서 시작해야 할 때 · 레이아웃 편집기 개편 특별세션 | #182 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건·★14) — #117 실사로 C 줄에서 이동: §13 구현 전략(JIT — 신규 패턴만 착수 직전 제작)상 **미리 소진하면 안 되는 목록**이라 청산 대상이 아니다 | 해당 화면 착수 직전(JIT) | #086 → #117 |

〔**트리거 대기 (도래 시 해당 세션이 흡수)**〕
| ~~B3~~ | ~~robot_id↔serial 런타임 매핑~~ **해소(#109)** — `FleetUpdate.robots[].serial_number` + 클라 `matchRobot`(id·serial 양쪽). 후속은 B12 | ~~관제 상세 세션 내~~ | #101 → #109 |
| ~~B11~~ | **해소(#208)** — 잔여 넷이 전부 제 자리를 찾았다: **① 오더·임무 추가** = 오더 다이얼로그는 이미 관제에 있었고(일반 작업 오더 + SW 업데이트), **임무 직접 발행은 만들지 않는다**(Master 결정 — 임무는 주문이 만든다 · 정말 급한 것은 **오더의 강제 우선순위**로 푼다. 그 계약은 `OrderPriority{LOW,NORMAL,HIGH,URGENT}` 로 **이미 있고 읽는 쪽이 없다**). 꺼진 버튼은 이유를 말하게 했다(규칙 18). **② 복수 라이브·검색** = **IA-Q6 해소 후 TASK-144 로 이관**(크로스맵 계약이 없어 지금 지을 것이 없다). **③ 실시간 KPI** = **이미 구현**(`KpiStrip.tsx` = B19 + B11 KPI 한 몸). **④ WebRTC** = TASK-106. 〔옛 서술〕 **관제 심화 묶음** — ~~장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상~~ **슬라이스 1 완료(#118)** · ~~Live Rewind(Redis XRANGE 경로)~~ **해소(#134 — TASK-157·ADR-042 가 MCAP 재생기로 대체. 구 `/rewind` 는 핸들러째 소거되고 `REWIND_WINDOW_MIN` 은 설정돼 있으면 기동 거부라, 이 경로는 계약에서 표현 불가)**. **잔여 4건 — 귀속이 갈린다(#137 대조)**: ① 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지 · 발행 대상 = TASK-066/TASK-044 계약, **#135 로 전제 충족**) · ② 복수 라이브 동시 표시+검색(전제 = B12 robots scope #128 완료 · **'전체' 뷰 = IA-Q6 여전히 열림**) · ③ 실시간 KPI 스트립(**B19 와 헤더 자리를 다툰다** — 착수 시 *KPI vs 긴급 알람 전광판* 결정 + 시안 선행) — 여기까지 **TASK-060 본체** · ④ WebRTC = **TASK-106**(별도 TASK, dep **TASK-097 VideoStreamPort = MS-011·INT-003**) → **①②③ 과 ④는 축이 다르므로 착수 시 갈라야 한다** | 관제 심화 후속 슬라이스 착수 시 | #109 → #118 → #137 |
| ~~B19~~ | **해소(#208 실사 — 구현은 #170 무렵 섰고 원장만 뒤처져 있었다)** — 답은 *「둘 중 하나」가 아니라 「자리를 나눠 쓴다」* 였다: `KpiStrip.tsx` 가 평소 KPI 를 내고 **알람이 나면 그것이 자리를 차지하며, 창을 벗어나면 스스로 KPI 로 돌아온다**(주석 = *「지표는 상시 참이지만 알람은 지금 봐야 하는 것이다」*). e2e 둘이 지킨다. 〔옛 서술〕 **관제 헤더 빈 자리 활용 — KPI 스트립 or 긴급 알람 전광판** — #121 에서 헤더의 로봇 수·sim_time·WS 주소를 **하단 상태표시줄과 중복**이라 제거해 자리가 비었다. Master 구상 = 실시간 KPI, 또는 **현재 긴급 알람 전광판**(내용이 여럿이면 일정 시간마다 위로 흐르듯 전환). B11 잔여의 "실시간 KPI 스트립"과 같은 자리를 다툰다 — 착수 시 **둘 중 무엇을 놓을지 먼저 결정**하고 시안 선행 | 알람 축이 실데이터를 갖거나 KPI 정의가 서면 | #121 |
| ~~B24~~ | ~~**「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트**~~ **해소(#125, Master 답변)** — **작업양식으로 확정**. 현장에 실재하는 말은 **「작업지시서」 하나뿐**이고, 「작업양식」은 영어 template 을 한국어로 옮긴 **우리 어휘**(Master 명명). 작업지시서 = 종이 작업지시서의 디지털화(설명·이미지·동영상, 우리 아이디어) / 작업양식 = **단위작업 흐름 연속의 골격**(이동-적재-이동-이재 …). ko 로케일·E2E 문구 즉시 반영(영어는 `Job Templates` 유지 — 원 단어가 그것이다). **모델 함의**: 작업양식은 **가변 길이 시퀀스**이고 모드 A 의 2구간은 그 최단 사례일 뿐이다 | ~~②-b2 착수 전~~ | #124 → #125 |
| ~~**B30**~~ | ~~**Fleet gRPC 에 인증이 없다**~~ **해소(#129, ADR-041 ③)** — **mTLS**. `PROBE_TLS_CLIENT_CA` 가 설정되면 Fleet gRPC 가 **클라이언트 인증서를 요구**하고, Solution·order-sim 이 `probe_tls::grpc::endpoint` 한 곳을 공유해 서비스 신원을 제시한다. 서버 간 경계라 **사람 토큰이 아니라 인증서**가 답이었고(규모 판단 = ADR-041 ③), 그래서 **B23(JWT 3중복)은 도래하지 않았다**. 음성 대조 = 인증서 없는 클라이언트가 실제로 거절된다(`handshake.rs`). 〔원문〕 — WS 만 ADR-029 로 JWT 를 요구하고, **`FleetService`·`OrderService` gRPC 표면은 누구나 부를 수 있다**(`SyncFleet`·`SubmitMission`·`CancelMission` 포함 — 이번 세션이 그중 하나를 새로 열었다). 신뢰 경계를 사실상 *"같은 호스트/사설망"* 에 두고 있는데 **그 전제가 어디에도 적혀 있지 않다.** IEC 62443-4-2 의 식별·인증 통제(FR1)가 정확히 이 자리를 본다. **B29 의 TLS·mTLS 결정과 한 몸**이고, 토큰을 쓰기로 하면 **B23**(JWT 검증 3중복)도 같이 도래한다. ⚠ 규모 판단 필요 — Solution→Fleet 은 서버 간이라 사람 토큰이 아니라 **서비스 신원**이 맞을 수 있다(설계 결정) | B29 착수 시 함께 · 또는 첫 고객 사이트/보안 검토가 먼저 올 때 | #128 |
| ~~**B25**~~ | ~~**`StatusUpdate` 왕복이 반쪽이다**~~ **해소(#130, ②-b2 와 한 몸)** — 뿌리가 매퍼가 아니라 **포트 계약**이었다: `OrderStatusReport` 에 미션 자리가 아예 없었고, 링크 자체는 `OrderManager` 에 처음부터 살아 있었다(나갈 길이 없었을 뿐). 관통 = 포트 `mission_ids` → `report_upstream` 이 **보고 시점에 조회**(호출자마다 챙기게 하면 잊은 하나가 다리 없는 오더를 보고한다) → `linked_mission_ids` 실값 → order-sim `StatusUpdate` → `/state` → 화면(**2건 이상일 때만** 표기 — 1건이 대부분이라 늘 적으면 숫자가 정보가 아니라 배경이 된다). **개수가 아니라 id 인 이유** = `PartiallyCompleted` 에서 상위가 묻는 것은 *"몇 개였나"* 가 아니라 *"어느 구간이 남았나"* 다. **`OrderStatus.external_id` 신설이 딸려 나왔다** — `GetOrderStatus` 는 요청이 짝을 지어 주지만 **푸시된 메시지엔 짝지을 요청이 없어**, Probe id 만 적힌 보고는 상위가 주소를 못 찾는다(`CancelOrderRequest` 가 external_id 를 쓰는 이유와 같다). 실환경 확인 = 오더마다 미션 id 1건이 `/state` 까지 도달. **⚠ 화면 분기는 아직 안 켜진다**(모드 A = 오더당 미션 1건 — 다구간·협력 이송이 서야 켜진다) | ~~`PartiallyCompleted` 축~~ | #125 → #130 |
| ~~**B35**~~ | ~~되감기가 못쓸 수준이다~~ **해소(#134, ADR-042 Accepted · TASK-157 Done)** — 재생기 전환 완주: MCAP 세그먼트 녹화(5분 회전·zstd·24h 보존·크래시 입양·기동 배너) + 서버 시킹(`manifest` 풋터-스캔 · `window?at_ms&span_secs` 청크 해제 · run 그룹 — sim 반복 축 분리 · 라이브 꼬리 이음 · gzip/zstd 전송 압축) + 클라 창 버퍼 재생기(manifest 즉각 진입 · 프리페치). **구 `/rewind` 는 계약에서 소멸**(404 가드 테스트). **수락 실측(실스택 브라우저)**: 진입 **114 ms**(종전 8,080 ms) · 진입+스크럽 총 전송 **278 KB**(종전 351 MB) · 스크럽 = 창 1회 · **~1.3 MB/h** 녹화(8h+ 성립). Foxglove 육안 ✅(Master — manifest 값과 전항 일치). **잔여 갈래**: 프레임 다이어트 ⓪ 는 **진단 정정으로 보류**(#134 — 실측 220건 = live 적체 200 + 종결 20 캡 선재, 종결분 이탈은 ~6 KB 효과. 라이브 WS 경량화 = 독립 안건, 콘솔이 행을 집계에만 씀은 실사 확인) · 녹화 공백(sim 일시정지 구간) 스크럽 시 창이 앵커 프레임 없이 빌 수 있음(플레이어는 최근접 프레임 폴백 — 필요 시 서버가 `at` 직전 프레임을 동봉하는 후속) | ~~다음 세션 = 구현 착수~~ | #132 → #133 → #134 |
| ~~**B36**~~ | ~~**기본 브랜치에 워크플로가 없다 — 그래서 ADR-040 의 차단 게이트가 한 번도 돈 적이 없다**~~ **해소(#136, ADR-044 Accepted)** — **Master 방침 = 기본 브랜치를 `develop` 으로 옮기고 `main` 은 1.0.0 을 위해 비워 둔다**(첫 입주자가 1.0.0 · 목적지는 *이 리포 main 승격* / *코드만 담은 새 리포(공개 검토)* 두 갈래로 **유보**). 실행 = 기본 브랜치 전환 + 로컬 `origin/HEAD` 재지정, **커밋 0 · Actions 분 0**. **9/1 쿼터 리셋과 동시에 야간 스캔이 처음 발화**(비용 = ubuntu 1× 2잡 × 실측 ~1분 → 월 ~60분 = 쿼터 3%). **딸려 해소** = `SECURITY.md` 도 기본 브랜치에서 읽히므로 B29 창구가 GitHub UI 에 처음으로 선다. **실사 2건이 선택지를 갈랐다** — ⓐ **브랜치 보호·rulesets 403**(*"Upgrade to GitHub Pro **or make this repository public**"* — Free+Private 은 잠김 → *main 보호 + PR 강제* 모델은 **강제 수단 자체가 없다**) ⓑ **CI 마지막 판정이 red**(08-03 `Check formatting` · `caf0c53` 이 치료했으나 이후 **25커밋 전부 `[skip ci]`** 라 CI 미확인 — 9/1 후 첫 푸시는 마커 없이 태워 회수). **AI 원안(develop→main FF + 승격 규칙)은 Master 교정으로 기각** — 출하 형상의 자리를 *채워서* 만들려 했으나 1.0.0 전의 main 은 출하물이 아닌데 출하물인 척한다(SBOM 잡 주석 = *"the artifact that matters is the one describing what we ship"*); **비워 두는 편이 예약을 더 정확하게 한다**. 〔원문〕 ① 기본 브랜치 **`main` 에 `.github/workflows/` 가 통째로 없다**(`main` 0 / `develop` 533 커밋). 저장소 기본 브랜치 기준으로는 **CI 가 아예 없는 상태**로 보인다 ② GitHub `schedule:` 은 **기본 브랜치의 워크플로만** 발화하는데 `security.yml` 은 `develop` 에만 있다 → `gh run list --event schedule` 이 **빈 결과**. #129 가 설계한 *"스케줄이 막고 PR 은 보고만"* 의 **막는 쪽 절반이 처음부터 존재한 적이 없다**. 참고: 최근 push 런은 전부 success 이고 유일한 실패(08-02 08:27)는 #130 이 고친 macOS `tick_timer` flake 다. **→ #128(첫 관문이 막혀 뒤가 안 돎) · #129(게이트가 그 코드를 안 고름) · #130(경고의 출력 경로 미확인) · #131(가드가 옮겨 간 타입을 안 따라감)에 이은 다섯 번째 변주 — 이번엔 게이트가 놓인 브랜치.** ~~⚠ **Master 판단 대기** — `main` 에 무엇을 언제 올릴지는 브랜치 정책이라 AI 가 정하지 않는다~~ **→ #136 결정** | ~~Master 지시~~ | #132 → #136 |
| ~~B37~~ | **해소(#208)** — #133 이 셸을 절반 닫고 「잔여 = 맵 내부 시안 요소」라 적었는데, 실사해 보니 **넷 중 셋은 이미 서 있거나 여기 자리가 아니었다**: ⓐ **목적지 링은 이미 있었고**(점선 원) 없던 것은 **이름표**다 → `destChip` 대로 링 아래에 〔목적지 <노드 이름>〕을 경로 색으로 세웠다(`84f91014` · 로봇 팝업도 목적지를 말하지 않아 이름을 내는 표면이 화면에 없었다 · 실화면 촬영) ⓑ **맵 툴바 검색 버튼** = 시안에 버튼은 있으나 **`onClick` 이 없다** — 계약 없는 칸이라 만들지 않고 **디자인에 물었다**(§6) ⓒ **오더 시뮬 뷰 세부 대조** = TASK-158 ③ 자리 ⓓ **「콤보를 바꿔도 운영현황이 따라오지 않는다」**(#133 미조사) = **지금은 성립하지 않는 문제다** — 관제가 붙는 Fleet 은 `VITE_FLEET_WS_URL` **빌드 타임 하나**이고(WS · 되감기 · 타임라인이 그 하나를 쓴다) Fleet 은 아직 **맵을 구분하지 않는다**(`mission.rs` 에 맵 축 없음). 따라올 축이 생기는 자리는 **TASK-144**(B64 접속 주소 계약과 같은 줄)다. 〔옛 서술〕 **AppShell 시안 구현 — 관제가 셸 시안 안에 있었다 (Master #132 지시)** — *"관제 화면 및 오더 시뮬레이션 화면 봤는데, 왜 시안하고 너무 달라?"* 시안을 **`.cowork/03_design_artifacts/AppShell.dc.html`**(127 KB)로 받아 두었다. #132 가 처음에 *"관제 전용 `.dc.html` 이 없다"* 고 본 것은 **반쪽만 맞았다** — 관제는 셸 시안 **안**에 있다(props `startView: control|ordersim|robotsim|envsim|rules` · `selectedRobot` · `routeGraphVisible` · `panelCollapsed`). **IA 4섹션(운영·솔루션·시뮬레이션·기준정보)은 일치**하고, 어긋난 것은 **셸의 실물**이다 — 예: 하단 상태바가 시안은 `● WS 연결됨` + `로봇 12대 온라인 · 2대 충전 중` / `지연 24ms` / `v2.4.1 · 15:42 KST` 인데 지금은 `● 끊김` / `알림 0건` 뿐이고, 폰트는 시안이 **Pretendard** 를 명시한다. **함께 온 소소 3건** = 가동률 KPI 우측 정렬(`KpiStrip.tsx:198` `KpiCell`) · 솔루션 콤보박스 폭이 글씨 따라 흔들림(`FleetView.tsx:456` `minWidth:200`) · **콤보박스를 바꿔도 운영현황 패널이 그 맵을 따라오지 않는다**(미조사). **접근 경로** = 내장 `DesignSync` `get_file`, projectId `84e1f033-ee53-409c-993d-cc364d666311` — **MCP 불필요**(#132 실증). **⚡ 셸 절반 해소(#133, `4db21f9`)** — ⓐ **Pretendard 가 실제로 로드된다**(테마는 처음부터 선언했으나 로드하는 곳이 없어 Roboto 로 조용히 떨어지고 있었다 — 죽은 `ml:auto` 와 같은 클래스) ⓑ 상태바 우측 = 시안대로 `지연 Nms`(프레임 벽시계 대비 수신, 스큐 포함 근사) + `v{버전} · HH:MM TZ`(원천 = package.json `define`), 알림 건수는 앱바 벨 배지가 이미 말하므로 퇴장 ⓒ liveBar = `라이브 솔루션` 라벨 + **검색되는 드롭다운**(Autocomplete, 행마다 Live 배지, 고정폭 — 로케일의 `live.search`·`live.badge` 가 선재한 계약 조각이었다) ⓓ 화면 제목은 낭독기 전용(브레드크럼이 말한다 — E2E 기하 앵커를 셀렉터로 교체) ⓔ `<title>` = Probe Fleet Console · lang=ko. 검증 = 브라우저 실측(computed font·지연 12ms 표기·검색 필터링) + E2E **66/66**. **잔여 = 맵 내부 시안 요소**(맵 툴바 검색 버튼 · 목적지 링/칩 세부 등 — B11 관제 심화와 같은 자리) · 오더 시뮬 뷰 세부 대조(`OrderSimulation.dc.html` — TASK-158 ③에서 예약 편집과 함께) | ~~다음 세션 즉시~~ → 잔여는 B11 자리 | #132 → #133 |
| ~~**B47**~~ | ~~**솔루션의 SW 핀이 무엇을 가리키는지 정해지지 않았다 (#146 실측)**~~ ✅ **해소 (#208 · 0074).** 실사로 전제가 하나 뒤집혔다 — **정해지지 않았던 것이 아니다.** ADR-020 §4 가 Run Bundle 매니페스트를 「배경 버전@해시 + 오버레이 + 트래픽 정책 + 로봇 배정 + **SW 패키지 *버전들***」로 적고 **재현(Replay) 균일성을 그 위에 세웠다**. 그 문장이 쓰일 때(0012) `sw_packages` 는 버전을 든 표였고, **0031 의 3층 분리가 그 표를 `sw_releases` 로 개명해 나가면서 핀만 제자리에 남아** 계열 포인터가 된 것이다. 즉 갈림길이 아니라 **드리프트였고**, ⓑ 를 고르면 ADR 개정이 따라붙는 쪽이었다. **Master 결정 = ⓐ**(선언 + 승격 핀). 모양은 이 저장소가 이미 세 번 쓴 것과 같다(ADR-063 결정 6 규약 · ADR-065 작업지시서·작업양식 · #208 TASK-162): **선언** `sw_package_ids`(계열) → **핀** `sw_release_pins` `[{package_id, release_id, version}]`(승격이 각 계열의 그 순간 최신 판을 얼린다). 「최신」의 뜻은 계열 행의 `latest_version` 과 **같은 순서**로 맞췄다(`created_at DESC, version DESC` — 갈리면 화면과 승격이 같은 낱말로 다른 것을 말한다). **핀된 판은 회수 불가**(409 — 설치본 FK `RESTRICT` 와 같은 이유: 지우면 「무엇으로 돌았나」가 증발한다), 초안 선언은 막지 않는다. ADR-020 **Amendment(#208)** · `data_model.md`. **e2e 가 관통한다** — 처음엔 *"Developer 전용이라 admin 세션 spec 에서 시드할 수 없다"* 로 닫았으나 Master 지적으로 실사하니 계정 · 진입로가 **이미 다 있었고**(`DEVELOPER_USER` · `apiTokenAs` · `loginAs`), 막던 것은 헬퍼가 `sw-packages.spec` 안에 갇힌 것뿐이었다 → `e2e/software.ts` 로 공용화. 계열 하나에 판 둘을 시드해 **선언 → 승격 → `이름@1.1.0`** 을 관통하고, 기대값을 틀리게 바꿔 **단언이 실제로 도는 것까지 역검증**했다. 검증 = 서버 310 · vitest 338 · e2e 107. | ~~솔루션 폼 착수 시(**TASK-162**)~~ ✅ **닫힘** | #146 |
| ~~**B48**~~ | ✅ **종결 (#207 배선 — 판정은 9/21 풀런)** — `ci.yml` 에 **Linux 전용 `solution-db` 잡** 신설: `services: postgres:16`(DB 이름 `probe_solution_test` — 픽스처가 `_test` 로 끝나지 않는 이름을 거부한다 #206 B66) + `TEST_DATABASE_URL` + **`PROBE_REQUIRE_DB=1`** + `cargo test -p probe-solution-server --tests`. **3-OS 매트릭스에 서비스를 붙이지 않았다** — 서비스 컨테이너는 Linux 이미지에서만 돌고, 이 스위트가 보는 것은 SQL · HTTP 계약이라 한 레그면 된다. 마이그레이션 스텝 없음(픽스처 `connect_and_migrate` 가 스키마를 올린다) · 캐시는 자기 키 + `Linux-cargo-` 폴백. **로컬에서 같은 명령으로 재현했고, 그 자리에서 HEAD 의 적색 2건이 나왔다** — 0071 · 0072 가 들어왔는데 `lib.rs` 의 `MIGRATION_COUNT` 가 70 에 머물러 있었다(#206 부터 깨진 채 `[skip ci]` 뒤에 있었다 · 72 로 정정). B48 이 말하던 부류가 바로 그것이다. 〔#207 실측 — #146 진단을 더 날카롭게〕 같은 명령을 DB 있이 · 없이 돌리면 **둘 다 `308 passed; 0 failed; 0 ignored`** 다. 스킵은 `ignored` 가 아니라 **`passed` 로 세어지므로 숫자로는 구별이 되지 않는다** — 갈라 주는 것은 **소요 시간뿐**이다(있이 **35.90초** · 없이 **1.59초**). 그래서 `PROBE_REQUIRE_DB=1` 은 편의가 아니라 **유일한 판정 장치**다. ~~**CI 의 초록이 통합 테스트 78건에 대해 아무것도 안 본 초록이다 (#146 실측)**~~ — ⚠ **처음 진단이 틀렸다.** *"검증 명령을 문서에 고정하자"* 로 등재했는데, `dev_environment_guide` §3-2 가 **이미 정확히 적어 두고 있었다**(*"skip-그린 방지 플래그 필수"* — `PROBE_REQUIRE_DB=1`). **문서가 없던 게 아니라 안 읽혔다.** 〔진짜 빈 것〕 **CI 에 DB 가 없다** — `.github/` 전체에 `postgres`·`services:`·`TEST_DATABASE_URL` 이 **0건**. 그래서 Solution 통합 스위트가 전부 스킵되는데 **Rust 하네스는 스킵을 `passed` 로 센다** → 실측 **102건 중 78건이 스킵**이고 리포트는 초록이다. `ci.yml` 자신의 주석이 그 함정을 적어 뒀다 — *"a gate that does not reach the code reports green about code it never saw"*(#128 교훈). 같은 문장이 바로 아래 스텝에 그대로 적용된다. 〔CI 가 **잘 하고 있는 것**(정정)〕 「server edges」 전용 스텝이 `--features serve` 로 fleet·order-sim·**agent** 를 따로 돌리고, `npm run build` = `tsc -b` 라 클라 타입은 **CI 가 본다** — #145 의 tsc 오류 2건이 남은 이유는 CI 가 안 봐서가 아니라 **8/5부터 CI 자체가 안 돌아서**다. 〔고치는 법 — 한 걸음〕 `ci.yml` Rust 잡에 `services: postgres:16` + `solution-migrate` + `TEST_DATABASE_URL`·**`PROBE_REQUIRE_DB=1`** 을 건다(후자가 없으면 DB 붙여 놓고도 조용히 스킵할 수 있다). ⚠ **`.github/` 변경은 태워 봐야 확인된다** — 이미 「9/1 리셋 후 최우선」 목록에 있는 부류라 **그때 함께**. 〔로컬 쪽 보강 완료〕 `dev_environment_guide` §3-2 에 agent `--features serve` · clippy/fmt 추가 + **꼬리표를 빼면 무슨 일이 나는지 표**(78 스킵 · 51 vs 72+13 · `tsc --noEmit` 0파일) | **9/1 CI 리셋 직후** — `.github/` 미검증 2건과 한 묶음 | #146 |
| ~~**B51**~~ | 🔼 **TASK-167 로 승격 (#146)** — **`agent_id` 가 SSD 와 함께 복제된다.** 파일(`<root>/agent-id`)에 저장되므로 세팅 끝난 SSD 를 복제해 만든 기계들이 **같은 정체를 주장한다**(Master 현장 지식). ⚠ 막히는 게 아니라 **안 보인다** — `merge()` 가 `agent_id` 하나로 후보를 합쳐 50대가 **한 줄로 접힌다.** 판별자 = **같은 스캔에서 같은 id · 다른 주소**(Master: *"IP 가 다른데 uuid 가 같다? 이건 얘네 하드디스크 복사 방식으로 로봇 제조했네"*). 배경·설계는 TASK-167 이 든다 | 🔼 TASK-167 | #146 |
| ~~**B55**~~ | ✅ **종결 (#207)** — `FleetView` 의 `/timeline/summary` · `/timeline/throughput` 재조회에 요청 번호(`opsSeqRef`)를 두고 **최신 응답만 반영**한다(`stale()` 가드 넷 · 실패 경로도 같이). 라이브를 벗어날 때도 번호를 올려 아직 날아오고 있는 응답을 버린다 — 그러지 않으면 늦게 도착한 카운트가 비움을 덮는다. 게이트 = tsc 0 · eslint 0 · vitest 330. ~~**운영현황 카운트 재조회의 응답 순서 보호 부재 (#171 실사)**~~ — [`FleetView.tsx:318~333`](../../client/src/features/fleet/FleetView.tsx#L318-L333) 이 `/timeline/summary` 를 **15초 주기**로 갱신하고 새 알람이 오면 **즉시 한 번 더** 부른다. 두 요청이 겹칠 수 있는데 `opsCountsLoaded` 에 순서 보호가 없어, 늦게 보난 응답이 먼저 돌아오면 **옛 값이 새 값을 덮는다**. 〔부류〕 RSK-011 과 같은 「나중 것이 이겨야 하는데 그 보장이 없다」 — 다만 값이 찢어지는 것이 아니라 **어느 시점의 것인지가 뒤바뀌는** 문제다(JS 는 단일 스레드라 찢어지지 않는다). 〔심각도〕 **낮다** — 다음 주기(최대 15초)에 정정되고, 화면에 나오는 것은 숫자 하나이며 사람의 조작을 되돌리거나 로봇을 움직이는 값이 아니다. 〔고치는 법〕 요청마다 증가하는 번호를 두고 최신 응답만 반영 — 세 줄쓤. 〔왜 기록해 두는가〕 이 화면은 **#168 에서 같은 클래스에 한 번 물렸다**(「숫자≠목록」 → revert). 그때는 카운트와 목록의 **원천**을 하나로 모아 풀었고(TASK-172 S2), 지금 남은 것은 그 원천을 **읽는 순서**다. 다음에 「숫자가 이상하다」로 돌아올 때 진단을 짧게 하려는 메모다. | 지시 시 — 혹은 그 화면을 다시 만질 때 흔수로 | #171 |
| ~~**B59**~~ | ~~솔루션 섹션의 자리표시자 셋 — 승격 · 비교 · 배포~~ **→ 종결 (#198)** — Master 결정 = 「**2 승격만 걷자.** 나머지는 나중에 상세 검토해야겠어」 + 「승격게이트는 탭으로 옮기자」. **ADR-071** 로 기록하고 같은 세션에 구현했다(메뉴 항목 제거 · `/solutions/promote` → 목록 · 게이트 = 상세 탭 · 머리 버튼 제거 · 지난 판정 읽기). 비교 · 배포는 **B60** 으로 이월 | Done | #198 |
| ~~**B61**~~ | ✅ **종결 (#202) — TASK-187 S5 · S7 · S9 Done.** ~~**TASK-187 남은 슬라이스 (#201)**~~ — S5 편집 카드 한 틀(머리 = 종류 · id 입력 · `trash` · 라벨 84 / 값 오른쪽 · 순서 식별 → 종류 → 기하 → 운행 → 사용 · 노드 위치 mm · 링크 시작 / 도착 콤보) · S7 여러 개 고르기 + 정렬 여섯(`icon-map` §16) · S9 전체 게이트. ⚠ id 편집 = `edit` 명령이 id 로 대상을 찾으므로 **삭제 + 추가 + 참조 편집 batch** 가 필요 · 경고(도달 불가 · 배경 교차)는 편집기에 판정이 없다 | **다음 세션** | #201 |
| ~~**B62**~~ | ✅ **종결 (#205)** — 속성 격자 = 카드 폭 기준 `auto-fit`(`MasterDetailShell.attributeMinWidth` · 좁아도 두 칸) · 머리 칩은 제목 아래 줄로 · 조직 콤보 `inRow`(떠 있는 라벨 없음 · v 왼쪽) · 「포트 없음」 · `BatchCreateDialog` 제목 「개체 추가 · {타입}」(로봇 · 운반물 · 설비 공통). ~~**설비 세 칸 손질 (#201 · TASK-187 S3 후속)**~~ — 가운데 280 에서 타입 머리 · 속성 격자가 좁다(시안 = 속성 4칸 `auto-fit 150`) · 조직 콤보의 떠 있는 라벨이 행 라벨과 겹친다 · 「포트 없음 — 배치해도 …」 문장(P2) · 개체 추가 다이얼로그 제목(M14 「개체 추가 · 타입」) | TASK-187 안에서 | #201 |
| ~~**B63**~~ | ~~노드 제약 `bidirectional` 의 뜻 · 고아 운영 오버라이드 행 정리~~ — **종결 (#203)**: `bidirectional` = 뜻 없음(소비처 0 · 데이터 0 · 방향은 링크 속성) → **은퇴** · 고아 행 = **승격이 지운다**(ADR-068 A3 결정 15~17 · 로봇 예외 · 감사 `overrides_dropped`) — Master 「본체가 사라질 때 오버라이드도 사라지게」. 커밋 `d801da32`. 남은 한 줄 = 시안 제약 칩 「양방향」 제거 요청(🎨 21) | 종결 | #200 · #201 · #203 |
| ~~**B65**~~ | ✅ **종결 (#205)** — 스펙이 빈 세션에서 부트스트랩 `developer` 로 들어간다(UI · API · 자리가 없으면 skip) · 403 이 가리던 둘째 결함(세 탭 개편 · 상세 제목 = 계열 + 버전)도 함께 · 성공 경로까지 통과(픽스처 OTA 키). ~~**`sw-packages.spec` e2e 가 admin 으로 Developer 전용 API(`POST /sw-packages`)를 부른다 (#203 실측)**~~ — 로컬 admin = Administrator 라 준비 단계에서 403 · 서버 규칙(ADR-046 §3-1)이 맞고 스펙이 틀렸다 → 스펙이 `developer` 계정으로 토큰을 받거나 skip 조건을 세운다 · 성공 경로는 OTA 키 일치도 필요(스펙 헤더) | TASK-188 S3 와 함께 | #203 |
| ~~**B67**~~ | ✅ **종결 (#206) — `e0de4140` 0071 `sw_packages_list.os_list`(아티팩트 `os` DISTINCT 합집합 · 릴리즈 뷰와 같은 꼴) + `SwPackage.os_list` · like 필터 · openapi/generated · 배너 「제조사 · 분류 · 지원 OS」 읽기 칸(실측 「Linux · Windows」) · 목록 열은 시안에 없어 안 더함 · ota 테스트 단언.** ~~**SW 계열 「지원 OS」 서버 집계 (#203 5차 h · 6차 j 잔여)** — 배너 순서 「제조사 · 분류 · 지원 OS」 의 셋째는 릴리즈 아티팩트 `os` 유도값(`os_list`)인데 계열 행에 없다 → 계열 목록 뷰에 집계 열을 더하고 배너 · 읽기 칸에 잇는다(편집 아님 · 시안 정정 청함) | 다음 SW 축 손질 때 | #204 |
| ~~**B68**~~ | ✅ **종결 (#206) — 서버 `eb9c10b3` + 클라 `fe1bcbca` — `POST …/versions/{v}/republish { crs }`(PNG · DXF · probe-vec 한 모양 · 같은 원본 새 CRS → v{n+1} · 중복 409) · `GET …/source` 가 PNG 에 **그림의 틀**(픽셀 사각형 · `frame`) · 편집기 「보정만」 모드(도구 = 보정 · 타일은 v1 자리 = 집기 바탕 · 틀이 새 자리 · 저장 = republish) · PNG 잠금 둘 은퇴 · e2e backgrounds 6 · 시안과 갈린 곳 = 미리보기는 틀 + 옛 자리 타일(OL 타일 회전 · 축척 불가 · design-context ✅ 구현 반영에 적음).** ~~**래스터(PNG) 배경의 보정 발행 경로가 없다 (#205 실사)** — 서버 문구(`RASTER_HAS_NO_SOURCE`)는 「CRS 만 고칠 수 있다」고 말하는데 그 일을 하는 엔드포인트가 없다: `…/versions/vector` 는 선분 문서를 요구하고 `…/source` 는 PNG 에 422 · `POST …/versions` 는 스테이징(`import_id` = 파일 재업로드)을 요구한다. 렌더 쪽 회전 리샘플(bilinear)은 S0 에 이미 섰다. 필요한 것 = 저장된 원본 그림을 새 CRS 로 다시 발행하는 변형 하나 + 편집기 「보정만」 모드(시안에 있음 · 타일을 배경으로 깔고 변환해 보이는 미리보기). 지금은 PNG 에서 「편집기 열기」가 잠긴 채 사유를 단다 | TASK-175 S2 뒤 또는 PNG 현장이 올 때 | #205 |
| ~~**B66**~~ | ✅ **종결 (#206) — `9a424540` — 잔재는 전부 9/16 #203 이 solution 스위트 전체를 **개발 DB 로** 돌린 결과(스위트는 A10 부터 `t-<suite>-…` + 진입 시 reclaim = 테스트 DB 기준 delta 0) · purge 스크립트 둘이 `t-` 를 몰랐다 → ① `common::require_database_url` 이 `_test` 로 끝나지 않는 DB 거부(실측) ② `purge-test-data*.mjs` 에 `t-` · `zz-shot-` ③ README. 삭제는 Master 가 세 번 돌려 끝냈다(156 + 86 + 6 = **248건 · 잔재 0**) — 첫 실행의 막힘 49 = 설치본 엔티티 누락(`f8cc402f`), 둘째의 막힘 6 = 같은 엔티티 안 행끼리 참조(`e2c891e2` 두 바퀴). 이제 한 번 실행으로 끝난다.** ~~**개발 DB 테스트 잔재 정리 (#203 실측)** — `simulation_jobs` · `solution_overrides` 스위트가 솔루션 10 을, auth · authz 스위트가 `t-*` 사용자 16 을 남긴다(치우지 않음) · 화면 목록에 섞여 보인다 → 스위트 끝 정리 또는 `t-` 접두어 일괄 삭제 헬퍼 | 다음 solution 테스트 손질 때 | #203 |
| ~~**B69**~~ | ✅ **종결 (#206) — `6da23e88` 로케일 3벌 「적재 방식」 · 「인식 방식」 + 안내 문장 + e2e 콤보 이름 · 다른 화면에 같은 낱말 없음 · 시안은 요청 23 으로(Master 가 직접 청함 · 회신 대기).** ~~**운반물 타입의 칸 이름 둘 (#205 Master 결정)** — 「핸들링」 → 「적재 방식」 · 「라벨 규칙」 → 「인식 방식」. 바꿀 곳 = 로케일 3벌의 라벨 둘(`payloads` 폼 · 상세 두 블록) + 안내 드로어 문장 하나 · `payloads.spec` 의 콤보 이름 단언 둘 · `design-context.md` 에 🎨 요청(시안 `PayloadMasterDetail` 칸 이름 · 질의 규약대로). 서버 필드 · `field-values` 경로는 그대로. 같은 낱말이 다른 화면(작업지시서 · 설정)에 있는지 먼저 찾는다 | 다음 세션 첫 일 | #205 |
| ~~B70~~ | **해소(#207)** — S1 · S2 Done · 남은 것 없음(ⓒ 는 대응물 부재로 종결) · 〔S1 규약 목록〕 넷 중 **둘은 이미 있었고**(「매체」 열 · 참조/버전 두 칸) 상세 머리 배지는 구현에 **선 적이 없다** · 고친 것 = 참조 값 「n곳」 · 「없음」 · 매체 가운데 · 표준 템플릿 툴팁을 이 화면 낱말로 · 차단 툴팁에 건수. 〔S2 격자〕 단마다 판 따로 → **한 행렬**(왼쪽 30px 단 머리 · 위쪽 열 머리 · 빈 자리도 칸 유지) · shift 연속 · ctrl 다중 · 끌어서 영역 · 머리칸 단/열 전체 · 여럿이면 속성 한 벌이 **전부에**(별칭만 잠금 — 칸마다 다른 이름) · 도움 한 줄은 **고칠 수 있을 때만**(읽기 화면은 「칸이 말한다」 4차 M1 · M6 · 그 한 줄이 카드를 늘려 아래 버튼이 토스트에 가리는 것을 e2e 가 잡았다) · 3축(행 × 열 × 단)을 2축으로 펴는 자리는 시안 `mRowDefs` 와 같은 (단, 행) 쌍. 〔ⓒ SW 열 폭 = 종결〕 시안 릴리즈 표는 「이름 · 상태 · 등록 · 액션」인데 구현은 「이름 · 지원 OS · 서명 · 등록일」로 **열 구성이 다르고** 그 픽셀은 시안이 자기 트랙 문제를 고치며 잡은 짝이다. 〔💬 물은 것〕 `LayoutEditor` 시안이 표지에 없는 **카드 머리 변경**(ID · 자산번호 → 속성 행)도 함께 왔다 — 손대지 않고 창구에 물었다. ~~**목록 한 규격 · 격자 선택 한 조각 — 디자인 🧭 2026-09-20 지시의 구현 몫**~~ — 시안 열한 장이 같은 것을 말한다(머리를 스크롤 통 안에 넣어 `sticky` · 액션 칸 56px 고정 · gap 12px · 열 트랙 `minmax(0,Nfr)` · `scrollbar-gutter:stable`). **그런데 구현에서 그 대부분은 이미 성립한다**(실사 #207) — 기준정보 목록 열 장은 `components/CrudTable/CrudTable.tsx` 하나가 그리고 그것은 **MUI X DataGrid** 위에 선다: 머리는 원래 행과 한 열 모델을 쓰므로 어긋날 자리가 없고, 폭은 CSS 격자 트랙이 아니라 열 정의라 「그 행만 벌어진다」가 일어나지 않으며, 액션 열은 이미 `24 + 32×n`(아이콘 하나 = **56**)에 가운데 정렬이다. **남는 실제 몫 넷** = ⓐ 규약 목록 격자화(「매체」 칸 신설 · 「참조 · 버전」 한 칸을 둘로 · 참조 없음 = 「없음」 · 표준 템플릿 휴지통 = 비활성 + 사유 툴팁) · ⓑ `ProtocolsView` 상세 머리의 「삭제 불가 · n곳 참조」 배지 걷기(5차에 머리 삭제 버튼이 사라진 뒤로 없는 버튼을 설명하고 있다 · 사유는 행 끝 휴지통 툴팁 · 수는 「참조」 탭 배지) · ⓒ SW 계열 표의 열 폭(「등록」 · 「설치」 108px · 「상태」 44px · 두 줄 셀 말줄임) · ⓓ **셀 배열 · 포트 배열 = 같은 선택 조각** — 지금 `CellArrayField` 는 `selectedId` 하나짜리 단일 선택이고, 시안은 shift 연속 · ctrl 다중 · 끌어서 영역 · 머리칸으로 단/열 전체를 말한다(`LayoutEditor` 와 설비 양쪽 · 도움 한 줄 같은 문구). ⓓ 가 이 중 유일하게 슬라이스 크기다. 계약 요청 · 갈린 곳 없음(배치만 바뀌었고 값 · 동선 · 낱말은 그대로) | **다음 세션** | #207 |
| ~~B72~~ | **해소(#208)** — `playwright.config.ts` 에 **`workers: 1`**. ⚠ **원인은 특정하지 못했다** — #208 이 처음 적은 「전역 단일 라이브를 두 spec 이 주장한다」는 **틀렸다**: 라이브 스위칭은 `switch_live` 가 `WHERE map_id = $1` 로 하므로 **맵당 단일**이고(ADR-022 가 *「CAD당 단일 라이브 관제 연결」* 로 좁힌 그대로), 맵이 다른 두 파일은 서로의 라이브를 밀어내지 않는다. 증상은 실재한다(2 워커에서 한 번 red · 단독과 직렬은 초록) — 겹친 대상을 모르는 채 **증상만 막았다.** 파일 간 상호 배제 장치는 Playwright 에 없으므로(`fullyParallel: false` 는 파일 **안**만 직렬로 만든다) 워커를 하나로 두었다. 대가 = 1.1분 → 5.7분, 사는 것 = **재현되는 판정**. 〔옛 서술〕 e2e 가 2 워커에서 간헐로 깨진다 — `solutions.spec` 의 은퇴 솔루션 삭제 (#208 실측)** — `fullyParallel: false` 인데 워커는 둘이라 **파일 단위로 나란히 돈다.** 전체 실행 두 번에서 `expect(delRes.status()).toBe(204)`(169줄)가 한 번 깨졌고, 같은 파일을 단독으로 돌리면 6 통과다(`--workers=1` 전체도 **107 통과**). 즉 판정이 워커 수에 달려 있다 — 라이브 단일 보호 · 강제 삭제 경로가 다른 파일의 승격과 겹치는 자리로 보인다. 〔지금 하지 않는 이유〕 실패가 재현 조건에 달려 있어 먼저 **무엇이 겹치는지**를 봐야 하고, 그것은 픽스처 격리(A10 계열) 설계를 다시 여는 일이다. 〔당장의 대응〕 게이트로 쓸 때는 `--workers=1`. | **e2e 가 CI 게이트로 들어갈 때** — 또는 같은 실패가 두 번 더 | #208 |
| ~~B73~~ | **해소(#208)** — 카드 머리에서 읽기 id 를 걷었다(머리 = 종류 낱말 + 휴지통). ⚠ **내 첫 진단이 틀렸다** — 자산번호는 이미 온다: 서버가 개체의 `name` 을 `label` 로 채우고(`overlays.rs` `enrich_equipments`), 기준정보의 그 칸 도움말이 *「현장에서 부르는 이름 또는 자산번호」* 라 **우리 모델은 한 칸이 둘을 겸한다.** 시안은 `name` 과 `asset` 을 따로 들지만 그것은 시안의 데이터 모양이고, 계약 우선(#198 방침)이라 「이름」 한 행으로 둔다 — 디자인 창구에 적었다. 실화면 촬영 확인. 〔옛 서술〕 편집기 설비 카드가 시안과 갈린 자리 둘 — 🧭 2026-09-20 답 3 은 설비 카드 머리를 **비우고**(고칠 수 있는 id 만 머리에 선다 · 설비 id · 자산번호는 기준정보 소유라 속성 행으로) 속성 순서를 **자산번호 · 이름 · 타입 · 위치 X · Y · 각도 θ · 사용**으로 적었다. 구현은 ⓐ 머리에 **읽기 값**을 세우고(`CardFrame readId` = `label ?? equipment_id.slice(0,8) ?? equipment_type`) ⓑ **자산번호 속성 행이 없다** — `OverlayEquipment` 의 파생은 `type_name` · `manufacturer_id` · `type_is_system` 셋뿐이라 **그 값이 클라이언트에 오지 않는다**. 즉 ⓑ 는 화면 배치가 아니라 **서버 오버레이 계약**(설비 파생에 자산번호 한 칸)이다. 디자인은 「계약 요청 없음」이라 적었지만 우리 쪽에는 값이 없다. | **편집기 카드 다음 손질 때** — 또는 디자인에 계약 한 칸을 물을 때 | #208 |

〔**저심각·기록 (지시 시에만)** 안의 본문 조각〕
---

〔**저심각·기록 (지시 시에만)**〕
| ~~C1~~ | ~~#105 리뷰 기록 묶음~~ **해소(#117)** — ⓐ governance 테스트 사용자 누적은 **A10(#115)이 이미 해소**(default 스위트 delta 0 판정이 governance 포함, 토큰 헬퍼도 `common::role_token` 네임스페이스 경유 — 확인만 하고 종결) ⓑ determinism in-process 한계는 `determinism.rs` 독 코멘트에 기록(프로세스 전역 상태 클래스는 in-process N-run 이 못 잡는다 — **CI/타 머신 전용 diff 는 flake 가 아니라 이 게이트의 블라인드스팟으로 읽을 것**) ⓒ VDA5050 instant action 고정 `action_id`(`IA-pause` 등)는 **실재 확인 후 발행마다 유일화**(+유일성 테스트; order 경로 `ACT-*` 는 "오더 갱신 시 동일 액션 = ID 유지" 규칙이라 불변) ⓓ 삭제 다이얼로그 닫힘 잔상 = `ConfirmDeleteDialog` 가 마지막 이름을 유지(단일 관통점이라 호출부 전체 일괄 해소) ⓔ RBAC E2E = **Operator·Manager 파라미터화 + 캔버스 Modify 프로브**(DEV 전용 훅 `__probeLayoutTest` 로 월드→화면 좌표 변환·기하 비교, **쓰기 모드 양성 대조 테스트 동반** — 프로브가 빗나가도 통과하는 공허를 막는다) | #105 → #117 |
| ~~C2~~ | ~~장기 이월 묶음~~ **해소(#117) + 큰 작업 2건 트리거 이동(Master 승인)** — ⓐ TASK-049 리뷰 노트 3건: **트립 로봇 in-flight 태스크 스윕**(begin_tick, 에너지 경로의 트립 포기와 패리티 — task_robot 핀·미션이 영구 정체하지 않는다, 단위 테스트 동반) · interrupt `send().await` → **`send_timeout` 1s**(포화 Actor 가 호출 루프를 물고 늘어지지 않는다) · 고배율 rate 1ms hot-loop → **틱 배치**(슬립 바닥 10ms, 가속은 "덜 자기"가 아니라 **한 번 깨서 여러 틱**) ⓑ fleet e2e 헬퍼 추출(`scripted_robot`·`PortHandles::{started,completed,first_dispatched,pause_count}`·`sim_cfg`/`register_sim` — determinism.rs 는 #115 의 의도적 독립 유지) ⓒ TASK-130 struct de-sim: **`SimAdapter`→`StubAdapter` · `SimRobot`→`StubRobot`** 전소비처 10파일(당시 기록 보존), 거취 재결정만 TASK-052+ 트리거 잔존. **TASK-134 고급 traffic → B15 · TASK-104 실드라이버 후속 → B2 병합** | my_state → #117 |
| ~~C3~~ | ~~#097 리뷰 백로그 잔존~~ **해소(#117) + 2건 트리거 이동** — 실사부터 다시 했다(#097 이후 2단 개편·공통화로 지형이 변해 있었다): ⓐ MasterFormDialog 래퍼는 **9/11 이미 흡수돼 있었고** 잔여 `SolutionsView` 1건 교체로 완결 ⓑ CrudTable **제네릭화**(`rows: readonly T[]` — 이중캐스트 **12곳 → 0**, 캐스트는 컴포넌트 내부 1곳으로) ⓒ EditStep 동명 인터페이스 분리(`SkeletonStep` ↔ `InstructionEditStep`) ⓓ chip 공용화(`components/chips.ts` 신설 — `normalizeChips` 이주 + `booleanStateChip`; i18n 키·`isJsonObjectString` 중복은 이미 해소돼 있었음) ⓔ 경로 타입 **부분 조치**: `CrudResource` 유니온(12 세그먼트) — #097 A1(오타 경로가 런타임 404 로만 드러남) 재발 클래스를 `useCrudResource` 에서 컴파일 차단. **임시 경로 20여 곳의 전면 paths 코드젠 전환은 미착수로 기록** ⓕ **서버 CRUD 스캐폴드 = no-action 종결**: 공용 기계(페이지네이션·ETag·TOCTOU 술어)는 이미 `page.rs`, 잔여 반복은 엔티티 고유 SQL·타입 선언뿐이고 순수 CRUD 형태는 ~4개(나머지는 가드·논리삭제·검증으로 분화) — 매크로화는 가치보다 비용(디버깅·opt-out 드리프트)이 크다 ⓖ **DTO 접미사(D2) → B16 이동**(서버 utoipa 스키마 개명 + 재코드젠 동반이라 클라 단독 불가) ⓗ 2차 시안 트리는 **소진 대상이 아니었다**(§13 JIT 원칙 — 착수 직전에만 제작) **→ B17 이동** | #097 → #117 |

### AI 핸드오프 메모 (세션별 포인터 21줄)

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #146 (2026-08-09, ADR-030 Amendment 1 + 슬라이스 1 + 시안 왕복 4회)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`.
- **세션 #145 (2026-08-08~09, TASK-160 슬라이스 0 + 시안 왕복)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`.
- **세션 #141 (2026-08-06, 거버넌스 개정 + ADR-046·047 + TASK-159·161 + 시안 프롬프트)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#199 마무리 하베스트 이관분`.
- **세션 #138 (2026-08-05, 아이콘 단일화 + ADR-045 + CI 정책 + 디자인 채널)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#146 마무리 하베스트 이관분`.
- **세션 #133 (2026-08-04, 5건 처리 + CI 정산)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #130 (2026-08-02, TLS 관통 검증 + B31 ⓐ)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #129 (2026-08-02, B29 슬라이스 1+2)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #128 (2026-08-02, B12 robots scope)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #127 (2026-08-02, ADR-039 + F1·F2)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #114 (2026-07-26, A6·A11·A4-a 해소)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #113 (2026-07-26, A3·A8·A4-b 해소 + ADR-031)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #112-B / #112-A (2026-07-26, A7 조직 라벨 + A2 WS 인증)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #111 (2026-07-26, A1 종결 — 기준정보 9/9 2단)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #110 (2026-07-26, A1 시안↔실화면 동기화 착수)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#113 이관분`.
- **세션 #109 (2026-07-25, TASK-060 관제 상세 tracer + 공통 빈 상태)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#112 이관분`.
- **세션 #108 (2026-07-25, 갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#111 이관분`.
- **세션 #107 (2026-07-25, TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#110 이관분`.
- **세션 #106 (2026-07-23, 이월 백로그 A1~A4 청산 + 프레임 정합 ADR)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#109 이관분`.
- **세션 #105 (2026-07-21, 소규모 이월 2건 + 4앵글 리뷰)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#108 이관분`.
- **세션 #104 (2026-07-21, 지속 이월 일괄 청산 스위프)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#107 이관분`.
- **그 이전(#099, #098, #097, #033~#068) 핸드오프·재개지점 상세는 [state_archive.md](state_archive.md) (`#106 이관분`·`#105 이관분`·`#104 이관분` 포함).**

---


### Human 확인 필요 사항 — Resolved 행 + #204 핸들링 어휘 줄

- ~~**(#204) 운반물 「핸들링」을 고정 어휘로 갈 것인가**~~ ✅ **#206 결정 · 구현 — ADR-074**(두 칸 다 고정 · 적재 방식 = 시안 셋 · 저장값 코드 · 0072 · `0cb57610`). 〔#205 — 칸 이름은 정해졌다: 「적재 방식」 · 「인식 방식」(B69)〕 — 지금은 사이트 값(`field-values`) + 「직접 입력…」. 디자인 · 구현 둘 다 별 안건으로 두는 데 동의. 고정 어휘로 가면 CHECK 마이그레이션 + 콤보 고정 목록(라벨 규칙 D5 와 같은 꼴). 결정 전까지 화면은 그대로.
| **HC-2026-09-12-001** | **범용 로봇 모델 · 운반물 타입 시드** — ADR-069 는 「범용 시드 셋 다 있다」를 전제했으나 실사(#196)로 설비만 있었다. 0057 이 `robot_models.is_system` · `payloads.is_system` 표식을 세웠고 **시드 행은 비어 있다**. 정할 것 = ① 범용 로봇 모델을 종류 7 마다 하나씩 둘지(「범용 AMR」 · 「범용 AGV」 …) · 적재 자리 · 구동 기본값 ② 범용 운반물 타입을 하나 둘지(개체 추적 여부 · 치수 없음). 현장 감각이 필요한 값이라 AI 가 정하지 않는다. 시드가 들어가면 「실물 → 범용 409」 · 삭제 409 · 후보 「범용」 칩이 그대로 작동한다. **✅ Master 결정(#197)** = **① 범용 로봇 모델 = 종류 7 마다 하나씩**(agv · amr · forklift · cobot · manipulator · humanoid · quadruped) · **② 범용 운반물 타입 = 추적 · 비추적 하나씩**(2행). 남은 구현 판단 = 각 행의 구동 기본값 · 적재 자리 · 치수(범용이므로 미지정이 기본) | Medium | ADR-069 §구현 메모 · TASK-180 S8 · 마이그레이션 0057 · **0060(시드 구현 #197)** | **Resolved (2026-09-12 #197, Master) — 구현 완료(0060 · 로봇 7 + 운반물 2 · 실 DB 실측)** |
| HC-2026-04-24-001 | **SafetyZonePort 리네임 논의** — `ProtectiveStopPort` 로 확정 (2026-04-25 #054). IEC 61800-5-2 SS1/SS2 + ISO 13849 Protective Stop 매핑. ADR-012 Amendment 2026-04-25 + 12 파일 doc/doc-comment 치환 완료 | Medium | ADR-012 Amendment 2026-04-25, 세션 로그 #054 | **Resolved (2026-04-25 #054)** |

### 주요 리스크 — Closed 행 + #181 정정 주석

> ⚠ **#181 정정** — 이 표에 **닫힌 5건만** 남고 실제로 열려 있는 **RSK-013·RSK-015 가 빠져 있었다**(원장 [risk_register.md](../02_project_definition/risk_register.md) 에는 처음부터 있었다). 열린 것을 위에, 닫힌 것을 아래에 둔다. 상시 배경 리스크 RSK-001~008 은 원장에서 관리한다.
| ~~RSK-010~~ | ~~충전 세션 중 contactor Closed → 항상 Emergency alarm 표면화~~ | **Closed (2026-06-30 #071, TASK-104 Part B)** | `is_expected_charging_interlock` presentation contract — UI 소비는 MS-007 |
| ~~RSK-011~~ | ~~Fleet-facing 로봇 health snapshot 의 multi-mutex race 가능성~~ | **Closed (2026-08-23 #171)** | 세 값을 `RuntimeHealthSnapshot` 한 벌로 묶어 `SharedHealth`(arc-swap)가 통째 교체 — 혼합이 구조적으로 불가능. 은퇴된 3셀 모양은 200만 읽기 중 101만 혼합 실측. `risk_register.md` / TASK-103 RV-103-05 동반 해소 |
| ~~RSK-012~~ | ~~`MotionEnvelope` 회생 제동 CCL 제약 미표현~~ | **Closed (2026-06-30 #071, TASK-104 Part C, ADR-005 Amendment #4)** | `max_regen_accel` 분리 필드 + CCL 결선 |
| ~~RSK-014~~ | ~~**Depth-first 진행 순서 리스크 (트리거 3종)**~~ — ① 해소(#098, ADR-023 맵 엔진) · ② 해소(#104, determinism.rs CI 게이트 + ADR-026 sans-IO) · **③ 해소(#171, TASK-140 clippy unwrap/expect 게이트)** | **Closed (3/3, 2026-08-23 #171)** | 프로덕션 93건 → 25건 전환 + 68건 `#[expect(reason)]` 30블록. 정책 = `coding_convention.md` §C.5b / `risk_register.md` / TASK-140 |
| ~~RSK-009~~ | ~~Thermal safety grade 가 BMS flag 에만 의존~~ | **Closed (2026-04-23 #048)** | ADR-005 Amendment #3 + TASK-125 Done |

### 최근 승인된 결정 — #200 · #195 · #189 · #188 + ADR 누적 포인터 문단

**#200 (2026-09-14)**: **ADR-072** 링크는 방향 하나(양방향 = 반대 링크 둘 · `direction` 은퇴 · Master 판정 — 방향마다 규칙 · 한쪽 회피 링크) · **ADR-066 통합본**(Master 「Amendment 정리하고 마지막 결정으로」 · 「한 줄 요약으로 안 끊기게」) + **결정 4**(개체 포트 수 = 타입 · 기존 개체로 전파 · 끄기 ≠ 삭제 · Master 「동의」) · **UX 규칙** 22 개정 · 36(값 오른쪽 · 콤보 v 왼쪽) · 37(개발 용어 금지 · 「오버라이드」 → 「타임아웃」).
**#195 (2026-09-12)**: **ADR-069** 범용 → 실물 타입 교체 = 시뮬레이션 퍼스트 인계 축(설비 · 로봇 · 운반물 · 소프트웨어 제외) · **결정 11(D1~D11 권고대로)** — 편집 푸터 취소 · 저장 / 구동방식 종류별 / 배터리 · 통신 콤보 + 직접 입력 / 라벨 규칙 종류만 / 접두어 전역 `RBT-` + 모델 오버라이드 / 제목 = 브레드크럼 마지막 칸 / 권한 없음 = 숨김 · 상태 불가 = 비활성 + 사유 / 참조표 라이프사이클 무관 / 시뮬 · 라이브 = 배정 축 / `enabled` 낱말 「사용」 · **`frontend_ux_conventions.md` 등재**(한 줄 규칙 35 · CLAUDE.md 핵심 규칙).
**#189 (2026-09-06)**: **ADR-067** 월드팩 = 승격 산출물 — 솔루션 생성은 배경 + 배경 버전만, 승격이 핀된 버전 + 오버레이에서 월드팩을 자동 생성해 해시 기록 · 게이트 (a) = IR 조립 dry-run · 생성/재핀 계약과 시안에서 「월드팩」 칸 제거(Master 「동의」 · 0045 예고 후속 · #187 검수 「월드팩 셀렉트 잔류」 종결 · 구현 = TASK-178 S0). **역할 부여 규칙**(ADR 아님 · 정책): 자기 등급 이하만 부여 · 개발자는 개발자만 · 자기보다 높은 계정 편집 불가 — 서버 `require_role_within_reach` + 클라 잠금(#189 구현 ✅).
**#188 (2026-09-05)**: **ADR-065** 버전 있는 기준정보(배경 · 규약 · 작업지시서 · 작업양식) = 한 버전 모델(머리 + 스냅샷 + 핀 · 핀 있으면 저장 = 새 버전 · 롤백 = 복원 발행 · 작업지시서 승인 워크플로 폐지) · **ADR-066** 셀 배열 하나가 로봇 적재 자리와 설비 타입 포트 배열을 선언(배치 시 포트 자동 생성). 둘 다 Master 「이견없음」으로 Accepted. 함께 확정된 권고 = 설비 타입 전원 · 인터페이스 규격 칸 제거 · 연동 참조표 내보내기 = 라이브 솔루션 상세 · 상세 편집 = 읽기 전용 → 「편집」 토글 · 배치 = 선택 후 맵 클릭 + 잠금 기본 ON · 배경 추가 = 임포트 흡수(파일 | 빈 배경).
> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~039** (ADR-013 = Superseded by ADR-016). **최신: ADR-039(#127, Amendment 2 = #128 구현) 플릿 정합 — `SyncFleet` 신설, 스냅샷은 소속이지 가용성이 아니다. Amendment 2: 전체 스냅샷에는 **주인**이 붙는다(`fleet_id` 필수 · 주인별 로스터/해시 · 유효 집합은 합집합) · 회수는 **선언 회수**이지 등록 해제가 아니다 · 이번 슬라이스는 robots scope 만(QUIESCE 는 명시 거절, 구현은 `world` 와 함께).** **최근: ADR-031(#113) 측위 프로파일 도메인 — 프레임 정합의 소유 단위를 **로봇 → 측위 구성 집단**으로 이관하며 **ADR-027 §5 저장 키를 정정**(`(robot, frame, map)` → `(측위 프로파일, CAD 배경)`; robot 키는 8점 방문을 로봇 수에 비례시켜 현장 절차를 실행 불가능하게 만든다). 프로파일 = 센서 + 알고리즘 + 버전(센서는 프레임이 아니라 **품질**을 정한다 · 버전은 정체성이 아니라 **staleness 트리거**) · 로봇 **개체**가 참조(모델 아님) · **측위 맵 배포는 우리 책임이고 그것이 곧 재정합 트리거**(배포하면 그 집단 정합 전부 stale — ADR-027 §6 이 처음으로 판정 가능해진다) · 층위(ADR-030 원칙) = 프로파일 카탈로그 / 맵 아티팩트·정합 현장 · 배포는 SW패키지·OTA 축 재사용 검토 · **CAD 맵 ≠ 측위 맵**. 범위 밖: 정합 알고리즘(ADR-027 유지) · 동적 드리프트 · 3D · 자기보고 · 품질 모델.** 직전: **ADR-030(#112) 조직 도메인 확정 — 순수 라벨(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않음) · 스레딩 8종(현장·고객)/제외 3종(벤더 카탈로그, 로봇·페이로드는 개체에만) · 전부 nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive(새 참조 거부, 기존 유지) · 삭제는 사전 참조 검사 후 사유+대안 · 참조 수는 상세 전용 · 계층은 후속. 범위 밖: 인가·멀티테넌시.** 직전: **ADR-029(#112) Fleet `/ws` 인증 — 서브프로토콜 Bearer(쿼리스트링·단명 티켓 기각) · 공유 HS256 검증(Fleet 은 발급자가 아님, 비대칭 전환은 별도 신뢰 도메인 배포 시) · `token_type=access` 만 통과 · 실패는 종류 불문 업그레이드 전 401 · `JWT_SECRET` 없으면 기동 거부 · `exp` 도달 시 close 4401 + 클라 단일 비행 재발급 재연결. 범위 밖: 인가(역할별 스코프) · 로그아웃 즉시 폐기.** 직전: **ADR-028(#107) 배경 임포트 파이프라인 — 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각) · `MapVersion` 실체화(발행 후 불변) · 자산 = 파일시스템 + DB 메타 · 타일 = 256px z0~z9 희소 사전 렌더 · CRS 는 배경 버전에 고정, extent 는 산출값. OQ-UI-001 Closed, tech_stack·ui_spec "WASM" 표기 정정. 구현 = TASK-059B 스트림 B.** 직전: **ADR-027(#106) 로봇→CAD 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(스케일 1 고정)·점별 평균·폐형 최소제곱·순수 변환 적용(fusion 전 단계, A1과 직교). 구현=TASK-156(MS-012). 동적 드리프트·3D는 후속.** 직전: **ADR-026(#104) sans-IO 도메인 전이 규율 — 신규 전이 코드=순수 `step(state,input)→(state',events)` 기본값, 소급 없음, TASK-139 게이트가 최후 방어선.** 직전: **ADR-025(#101) Fleet 실시간 채널 utoipa 편입 · ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

### 작성/유지 규칙 — R1 #103 원문

- **완료 서사 하베스트 규칙 (R1 — #103 신설, 재발방지):** 구 규칙("길어지면 압축")은 트리거가 없어 `다음 시작점`·`AI 핸드오프 메모`가 #073까지 append-only로 쌓였다(#074 다이어트 후 재증식, #103 진단 67 KB). → **`다음 시작점`·`AI 핸드오프 메모`는 최근 3세션만 본문 유지.** `마무리` 선언 시 그보다 오래된 완료 서사(✅완료/핸드오프 블록)는 [state_archive.md](state_archive.md) `이관분` 섹션으로 **원문 이관(append-only)** 하고 본문엔 1줄 포인터만 남긴다.

## #209 my_state.md 이관분 (2026-09-21 · 전체 원문 — 다이어트 전 51 KB · append-only)

# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서. **현재 + 포인터만 유지**한다. 과거 세션 누적분은 [state_archive.md](../../../06_evolution/state_archive.md) `## my_state.md 이관분` 참조.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | **MS-005/007/008 병행 — #208(2026-09-20, 마감): 디자인 회신을 반영하고, 발견한 결함을 그 자리에서 닫은 뒤 TASK-162 와 B47 을 관통했다.** Master 교정 하나가 이 세션의 방식을 정했다 — *"업무만 진행하면 백로그나 트리거가 기하급수적으로 자가증식을 해서 못살겠어"* → 곁가지 결함은 등재하지 말고 **그 자리에서** 고친다(B72 · B73 즉시 종결 · 메모리 승격). **TASK-162** ⓐ 조직이 솔루션 폼의 후보를 좁힌다(ADR-030 §95 — 좁히는 자리는 서버가 아니라 폼 · 라벨 없는 행과 이미 고른 값은 남긴다 · `organizationScope.ts`) ⓑ **선언 → 핀**(0073) — `work_instruction_pins` 는 빈 칸이 아니라 **작업지시서 저장이 제자리냐 `version + 1` 이냐를 가르는 판정 입력**이었고, 기록자가 없어 **그 분기가 제품에서 영영 한쪽으로만 돌고 있었다**(ADR-065 가 서버 테스트의 수동 SQL 에서만 살아 있었다). 곁가지로 **초안이 딛고 선 팩이 삭제되던 구멍**과 `clone` 의 `organization_id` 누락도 닫혔다. **B47** — 표는 *"정해지지 않았다"* 였으나 실사하니 **ADR-020 §4 가 「SW 패키지 버전들」로 정해 두었고 0031 이 그 표를 개명해 나가며 생긴 드리프트**였다(즉 ⓑ 를 골랐다면 ADR 을 마이그레이션 부수효과에 맞춰 고치는 쪽). Master 결정 = ⓐ → 0074(계열 선언 + 승격이 릴리즈 핀 · 「최신」의 뜻을 `latest_version` 과 같은 순서로 · 핀된 판은 회수 불가) · ADR-020 **Amendment**. ⚠ **「e2e 로는 못 한다」고 적었다가 Master 지적으로 바로잡았다** — 계정 · 진입로가 이미 다 있었고 막던 것은 헬퍼가 한 spec 에 갇힌 것뿐이라, `e2e/software.ts` 로 꺼내 **선언 → 승격 → `이름@1.1.0`** 을 관통시켰다(기대값을 틀리게 바꿔 **단언이 실제로 도는 것까지 역검증**). **원장 정합** — registry 상태 칸이 **넷** 어긋나 있었고(내 추천 하나가 그 위에 섰었다) 전수 대조 후 `task_status_check.py` 를 「마무리」 절차에 넣었다. 검증 = 서버 310 · vitest 338 · e2e 107 통과 / 1 skip · clippy/fmt/tsc/eslint 0. **CI 는 태우지 않았다**(9월 잔여 ≈ 21 · 커밋 아홉 전부 `[skip ci]`). ▶ 다음 = TASK-165(**논의 선행**) · TASK-163/164(저장 위치 결정) · 디자인 회신 하나. 상세 = [세션로그 #208](session_logs/session_2026-09-20_002.md). 〔직전〕 **MS-005/007/008 병행 — #207(2026-09-20): 디자인 🧭 지시 한 판을 반입하고(시안 열하나 바이트 일치 · 계약 요청 없음) 백로그에서 지금 자리인 셋을 닫았다.** B55 = `FleetView` 카운트 재조회에 요청 번호를 둬 최신 응답만 반영 · 위저드 회전 칸 = 시안에 그 장치가 없어 종결 · B48 = `ci.yml` 에 Linux 전용 `solution-db` 잡(실 postgres · `PROBE_REQUIRE_DB=1`). 그 로컬 재현이 **HEAD 의 적색 2건**을 잡았다 — 0071 · 0072 가 들어왔는데 `MIGRATION_COUNT` 가 70 이었다(72 로 정정). 디자인 지시의 구현 몫 = **B70** 신설 후 **S1 · S2 Done** — 규약 목록(참조 「n곳」 · 매체 가운데 · 툴팁 둘) · 격자를 **한 행렬**로(단 · 열 머리칸 · shift · ctrl · 끌기 · 배치 편집 · 도움 줄은 편집 때만). 전체 e2e 107 통과 / 1 skip. **그리고 풀런을 하루 당겨 돌렸다**(Master 승인) — [run 35489656291](https://github.com/lim8603/dot-probe/actions/runs/35489656291) **5/6 초록**이라 9/5 이후 미검증 커밋 110건에 크로스 OS 결함은 없었고, 실패한 하나는 오늘 세운 `solution-db` 가 **자기 존재 이유를 증명한 것**이다(발견 테스트가 스캔 첫 항목을 자기 에이전트로 가정 → 나란히 도는 mDNS 광고 테스트의 후보를 묶었다 · `fc4bd9fb` 로 호스트 이름 선택 · 로컬 6 통과 · 곁가지 제품 결함은 **B71** 로). ⚠ **소모가 288 환산분으로 내 예상(100~130)을 두 배 넘겼다** — 근거였던 8월 표는 러너가 따뜻하고 코드가 적었을 때의 값이고 **Windows 가 macOS 만큼 비싸졌다**(64분 중 11분이 캐시 업로드). ⚠ **`gh run rerun --job` 은 옛 커밋으로 도는 재실행이라 수정 검증이 안 된다** → Master 승인으로 `ci.yml` 에 `only` 입력을 달아(`1619e2b2`) 한 레그만 돌렸고 **장치는 의도대로**(나머지 셋 skipped) 동작했으나 **`rust-lld` 가 SIGBUS 로 죽어 테스트는 컴파일도 못 끝냈다** — 디버그 정보 off · 캐시 폴백 분리 · 디스크 기록으로 `035b985e` 에 손보고 **한 번 더 태울지는 Master 결정으로 남겼다**(잔여 ≈ 21). ▶ 다음 = 그 결정 → 백로그(B60 묶음) · 디자인 회신 하나 대기(`LayoutEditor` 카드 머리). 상세 = [세션로그 #207](session_logs/session_2026-09-20_001.md). 〔직전 #206(2026-09-18, 마감) — **이 문서에 빠져 있던 것을 #207 이 채웠다**(마감 커밋은 동기화했다고 적었으나 my_state 는 #205 에 머물러 있었다)〕 B69 운반물 칸 이름 둘 · B67 SW 지원 OS 집계(0071) · B66 개발 DB 잔재(Master purge 248건 · 잔재 0) · B68 래스터 보정 발행(`republish`) · **ADR-074** 적재 방식 · 인식 방식 고정 어휘(0072) · 디자인 두 판 반입(요청 22 · 23). 상세 = [세션로그 #206](session_logs/session_2026-09-18_001.md). 〔#205 = [state_archive.md](../../../06_evolution/state_archive.md) `#208 하베스트 이관분`〕 〔#204 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#203 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#202 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#201 = [state_archive.md](../../../06_evolution/state_archive.md) `#204 마무리 하베스트 이관분`〕 〔#200 = [state_archive.md](../../../06_evolution/state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#198 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분`〕 〔#197 이하 = [state_archive.md](../../../06_evolution/state_archive.md)〕
| 마지막 갱신일 | 2026-09-20 (#208 **마감** — TASK-162 두 슬라이스 · B47 종결(ADR-020 Amendment · 0073 · 0074) · 디자인 구현 몫 셋 · B72 · B73 · B11 ① · B19 · B37 · 원장 어긋남 4건 + 대조 도구. 상세 = [세션로그 #208](session_logs/session_2026-09-20_002.md)) 〔직전〕 2026-09-20 (#207 **마감** — 디자인 반입 · B55 · B48 · B70 · HEAD 적색 정정 · **CI 풀런 5/6 초록 · 288 환산분 · `only` 입력 · B71 신설**. 상세 = [세션로그 #207](session_logs/session_2026-09-20_001.md)) 〔직전〕 2026-09-18 (#206 마감 — B69 · B67 · B66 · B68 종결 · ADR-074 · 디자인 두 판. 상세 = [세션로그 #206](session_logs/session_2026-09-18_001.md)) 〔직전〕 2026-09-18 (#205 마감 — 디자인 MCP 반입 경로 · TASK-175 Done · B68 신설 · B65 · B62 종결 + R1 하베스트. 상세 = [세션로그 #205](session_logs/session_2026-09-17_002.md)) 〔#204 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#203 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 하베스트 이관분`〕 〔#202 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분`〕 〔#201 = [state_archive.md](../../../06_evolution/state_archive.md) `#204 마무리 하베스트 이관분`〕 〔#200 = [state_archive.md](../../../06_evolution/state_archive.md) `#203 마무리 하베스트 이관분`〕 〔#199 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분`〕 〔#197 이하 = state_archive.md〕
| 참조 세션 로그 | session_2026-09-20_002.md (#208) · session_2026-09-20_001.md (#207) · session_2026-09-18_001.md (#206) |

---

## 현재 담당 작업

> 활성/근시일 Task만. 완료 Task 상세는 `04_implementation/task_registry.md` + [state_archive.md](../../../06_evolution/state_archive.md).

| Task ID | 제목 | 관련 Milestone | 상태 | 블로커 |
|---------|------|----------------|------|--------|
| **TASK-175** | **배경 편집기 (ADR-064)** | MS-007 | **Done (#205)** — S0 서버 계약(#188) · S1 골격 + 보정 · S2 벡터 편집 + 버전 행 「편집」 · S3 끝에서 끝 e2e | 남긴 것 = B68(래스터 보정 발행 경로) · 위저드 회전 칸 |
| **TASK-187** | **디자인 4차 반영 — 같은 대상은 한 조각으로** | MS-007 | **Done (#202)** — S5 편집 카드 한 틀 · S7 여러 개 고르기 + 정렬 · S9 게이트(#202) · S1~S4 · S6 · S8(#201) · S3 손질 = B62(#205 종결) | 없음 |
| **TASK-186** | **시뮬레이션과 실물은 접속 주소만 다르다 (ADR-073)** | MS-008 · MS-006 | **S1 · S2 Done (#201)** — 배정 = 개체 id · 커미셔닝 id 조인 · 0068 · 배정 탭 한 모양 | S3 = MS-006(소비처 · B64) |
| **TASK-188** | **기준정보 CRUD · UX 정합** | MS-007 | **Done (#204)** — S1 삭제 계약(0069 · 0070) · S2 5차 · 6차 · S3 두 표 대조(`RowIconButton` · 회색 외곽선 · RBAC 행렬 · 작업지시서 행 휴지통) · S4 게이트 · S5 🧭 운반물 원장. 미룬 것 = 6차 g(TASK-175 뒤) · SW 지원 OS(B67) | 없음 |
| **TASK-185** | **개체 포트 수 = 타입 (ADR-066 결정 4)** | MS-007 | **Done (#200)** — `follow_type` · 다른 키 422 · 접점 409 · 타입 저장 전파 · 0067 · 개체 화면 추가/삭제 제거 | 없음 — 화면 재설계 = 디자인 4차 M12 · M13 |
| **TASK-184** | **링크는 방향 하나 (ADR-072)** | MS-005 · MS-007 | **Done (#200)** — `direction` 은퇴 · 옛 입력 펼침 `{id}~r` · 0066 · 편집기 한 방향 | 없음 — 반대 링크 쌍 표현 = 디자인 4차 질문 B |
| **TASK-176** | **기준정보 보강 (디자인 2차 A 회신 기준 · ②③④⑤⑥⑧⑨)** | MS-007 | **Done (#192)** — 〔#207 정정: 셀 본문이 「→ TASK-176 Done (#192)」 로 끝나는데 머리만 `In Progress` 로 남아 있었다 — TASK-175 옛 행 · TASK-058E 와 같은 부류〕 — 화면 = 사용자 · 조직 · 운반물(#189) · 로봇(#190) · 설비 · 배경(#191) · 작업지시서 · 작업양식 다이얼로그(#192) Done · ⑨ 전역 설정 + `SettingsView` 정합 Done · 페이지 안내 드로어 · 주문 프레임 · 「잠김」 칩(#192) Done → **TASK-176 Done (#192)**. 인계 = TASK-177 · TASK-178.** 〔#192〕 임포트 = 서버 JSON 왕복(계약 0 · zip 팩 `*`) · v1 꼬리말 · 해시 · 승인 철거 = TASK-177. 〔#191 원문〕 〔배경 계획 원문〕 배경(0052 설명 제거) → 다이얼로그 → 안내 드로어** | 없음 — 시안 전부 확정(A·B·C · **#191 셀/포트 enable · 설정 페이지 수신**) |
| **TASK-177** | **공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)** | MS-007 | **Done (#193) — S0 서버(#192 · 0053) · S1 공통 조각 · S2 넷 화면 정합(규약 인라인 · 작업지시서 셸 · 작업양식 카드 편집 · 배경 이관 + 「편집기 열기」 잠김 · 드로어 · 꼬리말 · e2e 21)** | 없음 — 시안 괴리 5 는 일괄 정리 회차 · 핀 기록자 오더 축(`*`) |
| **TASK-180** | **3차 마스터 시안 요청의 구현 몫 (기준정보 · 솔루션 · 편집기 정합 · ADR-069)** | MS-007 · MS-005 | **Done (#198) — S1~S13**(S13 = 실행 모드 화면 넷 · ADR-070 Amendment 1) | 없음 |
| **TASK-178** | **솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C · ADR-067 월드팩 · ADR-066 Amendment 2)** | MS-007 · MS-005 | **Done (#199)** — S0(#194 · #195) · S1 솔루션 한 페이지(0065 · 선택 = URL) · S2 편집기 오버레이 정리(배치 칸 · 이동 잠금 · 「사용」 넷 · 위치 입력). 재범위 = TASK-178.md §S1 · S2 재범위 | 없음 — 후속 후보 넷(「정책」 칸 B60 · 노드 타입 칩 · 다중 포트 잇기 · 링크 통행 칩) |
| **TASK-179** | **관제 실시간 `enabled` 오버라이드 (ADR-068 · 여섯 = 영역 · 노드 · 링크 · 포트 · 설비 · 로봇)** | MS-005 · MS-007 | **Done (#198)** — S0 = `solution_overrides`(0064) · 엔드포인트 셋 · 매니저 이상 · 라이브만 · 승계(**ADR-068 A1** = 승계 축은 계열이 아니라 **현장**). S1 = **실효값이 관제에 선다** — 실사가 드러낸 것은 관제가 설계값 `enabled` 를 **전혀 읽지 않았다**는 사실이다(편집기에서 끈 링크로 계속 경로를 냈다). ⓐ 월드에 선다 ⓑ 도착(`InitFleet` 동봉 = **재시작 복원**) ⓒ 로봇 축(배차 제외 + 가동률 분모) · **ADR-068 A2**(라이브 층은 `FleetCore` 가 든다 · 로봇의 이름은 **시리얼** · 오버라이드는 **배차**를 막는다). S2 = **꺼짐이 화면에 선다** — 캔버스에 꺼짐 표현 자체가 없었다. 회색 · 점선 · 라벨 글자 한 어휘(편집기와 관제가 한 캔버스) · 객체 팝업 다섯이 한 카드 · 로봇 「비가용」 칩이 상태와 **나란히** · 「지금 꺼진 것」 맵 배지 · 가동률 부제가 분모를 설명. 현장 규칙 = 재승격 뒤 유지 · 매니저 이상 · 발행된 오더는 못 막음(B58) | 없음 — 후속 후보 = 예약 종료 시각 · B58
| ~~**TASK-173**~~ | ~~설비 세 층 (타입 · 개체 · 배치) 정합~~ | MS-007 · MS-005 | **Done (#182) — S1·S2·S3 한 세션 완주.** ADR-062. 후행 = ADR-060 Slice 2(`Port.equip_id` = 배치 id) → ADR-061 | 없음 |
| **TASK-059** | **레이아웃 편집기 (배경 핀 + 오버레이 편집)** | MS-007 | **In Progress — 059A·059B-A·059B-B + 스트림 B 심화 D1~D4 Done (#099·#100·#107·#108)** · 잔여=PDF 임포트(배포 형상 결정 선행)·벽 통과 링크 검출·오브젝트 스토리지 — 전부 트리거 대기 · 상세=[tasks/TASK-059.md](../../../04_implementation/tasks/TASK-059.md) | 없음 |
| **TASK-060** | **관제 뷰 (실시간 맵 · 운영현황 · Live Rewind)** | MS-007 | **In Progress — 상세 tracer Done (#109) · 시안 정합 (#110) · Live Rewind Done (#119) · KPI/알람 스트립 Done (#122) · Q2 오더 다이얼로그 4탭 Done (#177 운반·이동 + #178 작업양식).** 〔#178 작업 탭〕 자리(`{name}`) 형식화 — Solution 이 스켈레톤 target 에서 파생·노출(`JobTemplate.placeholders`·빈 자리 422), 오더 다이얼로그 작업 탭이 양식→자리 입력→`bindings` 제출(하류 `expand`=#176). D1 파생·문자열·범위 tracer([design_decisions_job_template_bindings.md](../../../03_design_artifacts/design_decisions_job_template_bindings.md)). Rust 5+실 바이너리 왕복·vitest 236·e2e 12. 〔#177 Q2〕 운반(origin→dest+payload)·이동(dest+지목 로봇) = 지점=라이브 오버레이·운반물=`/payloads`. 〔#178 둘째 층 L1〕 편집기 target 저작 Done(Master (가) 문자열 유지) — `MissionSkeletonEditor` 스텝 노드 입력·빈 자리 차단·미리보기 `@target`+상세 자리 칩, 자리 있는 템플릿 UI 저작 가능. 검증 jobTemplateMeta 6·vitest 242·job-templates e2e 5. 〔#178 Q4/Q5〕 **코드 완료 확정**(Explore) — Rewind·오버레이·경로 전부 구현됨, "잔여"는 ui_spec §3.2.1 문서 드리프트였고 정정. 유일 실갭=도어/엘리베이터 상태색=서버 계약 후속(설계상 충전기 중심). 〔#178 Q3〕 **처리량 카드 Done** — fleet `GET /timeline/throughput` → KpiStrip 「오늘 완료」(되감기 중 뺌). 평균 임무 소요는 후속(상관키 스키마). 〔#178 Q1〕 **별도 설계 세션 이월** — 백엔드 계약 선행(InitFleet 생명주기·주소 계약 부재·3축 A/B/C, B12). 잔여 = Q3 평균 소요 · Q1(설계 세션) · 자리 라벨/타입(D1 (A)→(B))·TASK-146(작업 탭 셋째 층) · WebRTC = §이월 B11 | 없음 |
| ~~**TASK-066**~~ | ~~servers/order-sim (오더 시뮬레이션)~~ | MS-008 | **Done (#159) — 종결.** ①②③(a:`DeadlineExceeded`·b:`AlarmRaised` 알람 ADR-050)④(재시작 생존 관측 tracer: `fleet-epoch` 헤더+고아 정리) 관통. 이월 라우팅: ④ 지속·복구→**TASK-170** · DB/3프로세스→TASK-067 · 대조 뷰→프론트 · B20→로봇축 · 복수 라이브→TASK-060. 상세=[task_registry](../../../04_implementation/task_registry.md) TASK-066 | 없음 |
| ~~**TASK-170**~~ | ~~Fleet 재시작 영속·복구 + 재커미션~~ | MS-005 + MS-008 | **S0~S5 Done + ㉮ 복구 드릴 실증 (#175) · ADR-051 Accepted (#160·#165).** ㉮(#175) = 전 mTLS·도커 3서버에서 Fleet mid-flight kill→동일 store 재시작 "restored 136 orders, 140 missions"·복구 후 처리 지속 · `run-local-stack.ps1 -RestartFleet` 재현 배선. 〔S5〕 무도커 2프로세스 "restored 12". S3b SQLite durable + S3 미션 재구성(conduit 실 gRPC). **잔여 = live 이어받기 루프**(=conduit-robot 구동 확장, `report_recovery` 계약 이미 존재 — B2/실 vda5050 게이트 아님). 상세=[tasks/TASK-170.md](../../../04_implementation/tasks/TASK-170.md)·[ADR-051](../../../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) | 없음 |
| **TASK-171** | **`conduit` 네이티브 로봇 프로토콜 (Phase 1~2)** | MS-005 + MS-008 | **Phase 1 + Phase 2 착지 (#162·#163)** — 매처 게이트(비선형 DAG→`dag_execution`→VDA5050 거절) + `recovery_policy_for` 배선 + 포트 dispatch 완전 충실도(mission_id·depends_on·mission_source) + **MQTT B2(#163)**: 워크스페이스 최초 실 MQTT(rumqttc dep·rumqttd dev-dep) · `MqttConduitAdapter`+`MqttConduitRobot`(gRPC 형제·**연결방향 역전** robot→broker) · 같은 `pb` 계약(prost)·`to_pb_dispatch` 추출 · **앱-레벨 ack**(DispatchAck.task_id 상관·ack 토픽·dispatch accept/reject 왕복, gRPC 동등) · **mTLS**(probe-tls 재사용·`connect_mtls`/`serve_mtls`·rumqttc use-rustls-no-provider ring 일원화·rumqttd verify-client-cert·무인증서 거부 실증) · **오더 래퍼 전선**(external_id → §D2 ✗ 전량 커버) · **adapter I/O 전용 스레드**(런타임 소유 제거·단일 I/O 스레드·채널 통신·drop-guard 종료) · tracer 7. 검증 conduit 7·fleet lib 190·serve 233·probe-tests 72(라이선스 tripwire green)·workspace green·clippy/fmt 0. **Phase 2 코어 닫힘** — 잔여=실3프로세스(TASK-067). 상세=[tasks/TASK-171.md](../../../04_implementation/tasks/TASK-171.md) | 없음 |
| **TASK-160** | **소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)** | MS-007 | **슬라이스 0·1·2 Done · B46-A Done (#165) · B46-B Done (#166).** **B46-B** = 강제 종료 액션(`CONTROL_FORCE_STOP` verb·`kill_matching` pid kill·`POST /force-stop` developer·개체 결속 409 거절·확인 다이얼로그) — **실 hung 프로세스 브라우저 관통 실측 완료, 이월 없음**. 상세 = [tasks/TASK-160.md](../../../04_implementation/tasks/TASK-160.md §B46) | 없음 |
| ~~**TASK-172**~~ | ~~운영현황 하루 이력 (서버측 보존·집계, 달력일)~~ | MS-008 | **S0~S3 + S4a·S4b Done → 완주 (#169·#170, ADR-056).** 〔S4b #170〕 보존 설정 UI = **되감기 바 톱니 → 다이얼로그**(시안 회신이 Master 개입 3건으로 전역 페이지에서 이동 — 보존값은 fleet마다 다르니 관제 뷰 맥락에). `RetentionSettings.tsx`·RewindBar 톱니·`getRetention`/`putRetention`·RBAC `fleet:configRetention`(사다리 구현). vitest 235·e2e 24/24 실 스택 왕복. 〔S4a〕 fleet 소유·영속·런타임 실효 `GET/PUT /config/retention`(Administrator+). 상세=[tasks/TASK-172.md](../../../04_implementation/tasks/TASK-172.md) 〔S3 #170〕 프루닝을 이벤트 결속→**실 벽시계·유휴 안전**: 채널 `std::sync::mpsc`(`recv_timeout`)·startup+시간 기반 프루닝·`RETENTION_DAYS_DEFAULT` SSOT. **Master 결정 = mcap(24h)↔ops(30d) 두 축 유지 + 관계 문서화**(S4에서 함께 노출). writer_tests 3·serve 244·실 바이너리 구동(stale 프루닝·라이브 4행). 〔S0~S2 #169〕 카운트·목록을 클라 200-cap(개수축) 아닌 **서버 SQLite 이벤트 인덱스**에서 **오늘(달력일·서버 로컬 TZ) 창** 집계·페이지 → 세션 내내 누적 안 함·자정 리셋·리와인드 무관. S1=`timeline_index.rs`+writer 스레드+serve 세 번째 sink+`/timeline/summary`·`/list`(보존 30일 config). S2=클라 카운트(summary)+「더 보기」(list 페이징·카운트=목록 일치). 검증 serve 241·vitest 231·e2e 23/23. **다음 = S3 프루닝 정착 → S4 설정 페이지.** ⚠ S2b 교차 run 벽시계 후속. 상세=[tasks/TASK-172.md](../../../04_implementation/tasks/TASK-172.md)·[ADR-056](../../../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md) | 없음 |
| **B20** | **로봇 fault 축 (알람 계약 배선 + 상시 활성 패널 + 원천 분류)** | MS-005 + MS-007 | **백엔드 관통(#167 ADR-054) + 프론트(#168 알람 탭 「활성」) + 원천 분류·미스매치(#169 ADR-055).** #169: 알람 원천 3값(Robot/Control/Platform 예약)·`AlarmOrigin` 필드·미스매치 감지기(`robot_state_mismatch` Control 상시)·타임라인 축 기동(접속 시 실 녹화 시드). 상세=[ADR-055](../../../03_design_artifacts/adrs/ADR-055_Alarm_Origin_Taxonomy.md). 〔#167 원문 ADR-054〕 — `AlarmGrade`/`SafetyZone`/`core/probe-alarm` 배선(호출자 0이었음): probe-alarm(`recovery`+`reconcile_source`)·계약(`ReportedAlarm`+`RobotStateUpdated.alarms`)·Fleet(`AlarmManager`·`FleetUpdate.alarms`+`RobotLive.alarm_grade`·AlarmRaised/**첫 AlarmCleared** 발행)·conduit(첫 발행자·loopback `report_alarms`)·vda5050(빈). 트레이서 `conduit_alarms`(실 gRPC 래치 E-stop→raise→clear). 상세=[ADR-054](../../../03_design_artifacts/adrs/ADR-054_Robot_Alarm_Contract_Shape.md)·[설계노트](../../../03_design_artifacts/design_decisions_robot_alarm_axis.md) | **프론트 상시 알람 패널 = 시안 대기**(Master 수정 후 회신) |
| ~~**TASK-064**~~ | ~~`servers/agent` — 대리인(발견 · 코디네이션 · 원격 설치)~~ | MS-008 | **Done (#157) · 종결 (#158).** ①②③·④-a/b/c/d 전부(발견·헬스·전송·설치·롤백·콘솔 SW 업데이트 주문 브리지). ⚠ 실 3서버 왕복·mTLS·per-robot 거부 → TASK-067. 상세=[tasks/TASK-064.md](../../../04_implementation/tasks/TASK-064.md)·[task_registry](../../../04_implementation/task_registry.md) | 없음 |
| **TASK-149** | **SW 패키지 서명 발급 도구 + 키 관리 절차** | MS-008 | **In Progress — 도구 Done (#144)** · `solution-sign-package`(keygen/sign/public/verify). 개인키는 파일로만 · 덮어쓰기 거절 · 종료 코드로도 말한다 · 회전은 `OTA_PUBLIC_KEY` 쉼표 목록. 잔여 = **키 보관·교체 운영 절차 문서** | 없음 |
| **TASK-065** | **OTA 배포 파이프라인 (첫 설치 · 개체 결속)** | MS-008 | **In Progress — 결속 Done (#144)** · 마이그레이션 0030(FK 2 + 최대 한 대 CHECK + 뷰가 시리얼) · `instance_config`→`env` 관통 · 첫 설치는 **사람만** 승인(`install::admit`). 잔여 = 안전 검사 순서 심화 · 무인 재설치 근거(TASK-150 과) | 없음 |
| ~~TASK-166~~ | ~~로봇 상태 축 분리 (모드=물리 키 / 활동 / 이상)~~ | MS-005 | **Done (#148·#150) — ①~④ 전부.** ④ 에서 시안이 ③ 의 로스터 확장을 되돌리게 했다(칩+태그 두 축). 색 규범 조사로 `docs/hmi/` 신설. 브라우저 실측 완료 | 해소 |
| **TASK-169** | **운반물 보유 잠금 (판정 · 할당 게이트 · 화면에서 푸는 자리)** | MS-005 + MS-007 | **Planned — #150 신설(B26 승격)** — Master 현장 지식: 짐 실은 로봇은 치우기 전까지 새 작업을 못 받는다. 실측 = 강제 취소가 `current_task` 를 지워 **할당 풀에 돌아온다**. 설계는 ADR-035 에 이미 있다 | TASK-166 ①②③ (해소) |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | MS-011 | **In Progress** — ①~④ Done (#104) · **⑤ 분리 이월** | 첫 실어댑터 착수 전 |
| TASK-129 | SimulatorControlPort (Solution↔Simulator 관리 평면) | MS-006 | Planned — **⚠ 형태 재고(#136)**: ADR-043/TASK-158 이 *"Solution DB = 설정 SSOT + 스냅샷·해시 push"* 관용구를 실증했다. 새 포트 신설 vs **그 관용구의 두 번째 소비자** | TASK-052/087/016 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 SE(2) 강체변환) | MS-012 | Planned (#106 신설, ADR-027 · 저장 키는 ADR-031 로 정정) | **이월 B14 트리거** — sim 측위 오차 모델 또는 첫 실어댑터 |

> **#207 정리** — `TASK-175` 가 **두 줄이었다**(위 = Done #205 · 아래 = In Progress #188 옛 행) · `TASK-058E` 는 #141 이 「다음 정리에서 퇴장」 이라 적어 둔 행 · `TASK-176` 은 셀 본문이 Done 인데 머리만 In Progress — 셋 다 이 표에만 남아 있던 잔존이고 완료분 SSOT 는 원장(`task_registry.md`)이다. 세 건 정리.

> **#136 정정** — `TASK-058`(**Done #111**)과 `TASK-130`(**Done #117**)이 이 표에만 활성으로 남아 있었다(원장 `task_registry.md` 는 둘 다 Done). 완료분 SSOT 는 원장이므로 이 표에서 퇴장. 진행 중 4건(059·060·066·152)과 근시일 3건만 남긴다. 전수 현황 = [work_status_snapshot.md](../../../06_evolution/work_status_snapshot.md).

- **직전 완료(요약):** MS-005(TASK-044~051+104) · MS-003(TASK-014~019) · MS-010(TASK-081~089+107~110) · MS-004 Infra(TASK-123A~H). 각 상세는 task_registry / state_archive.

---

## 오늘의 세션 Intent

> 최근 세션만. #001~#067 전체 이력은 [state_archive.md](../../../06_evolution/state_archive.md) `오늘의 세션 Intent`.

| 세션 | 날짜 | 세션 Intent | 대상 | 결과 |
|------|------|------------|------|------|
| **#207** | 2026-09-20 | **브리핑 → 「디자인 동기화 해주고, 백로그 남은것 처리하자」(반입 + B55 · B48 · 위저드 회전 칸) → 「my_state 는 적절히 수정」 → 「B70 시작하자」(S1 · S2) → 「커밋 푸쉬하고, 풀런한번 돌려봐」 → 풀런 뒷일 → 「마무리」** | design/ 시안 11 · FleetView · ci.yml · lib.rs · ProtocolsView · PortLayout · cellArray(신설) · CellArrayField · EquipmentPortsField · editorCards · 로케일 3벌 · e2e(protocols · equipments) · agent_discovery.rs · CLAUDE.md | **B55 · B48 · 위저드 회전 칸 · B70 종결 · B71 신설 · HEAD 적색 정정 1** — e2e 107 통과(skip 1) · tsc/eslint 0 · vitest 334 · **CI 2회(풀런 5/6 초록 · 288 환산분 + 한 레그 8 · 잔여 ≈ 21)** · 커밋 12 · 푸시 5 |
| **#206** | 2026-09-18 | **B 시리즈 넷 + ADR-074 + 디자인 두 판 반입 · 요청 23 발행**(마감 커밋이 my_state 동기화를 적었으나 실제로는 갱신되지 않아 **#207 이 채웠다**) | 로케일 3벌 · sw 집계 · BackgroundEditor · purge 스크립트 · 0071 · 0072 | **B69 · B67 · B68 · B66 종결 · ADR-074** — 개발 DB purge 248건(잔재 0) |
| **#205** | 2026-09-17~18 | **브리핑 + 디자인 MCP 실측 → 「권고 처리하고 작업시작」(반입 경로 개정 · 시안 30 원본화 · 요청 22) → TASK-175 S1 → 「이어서하자」 S2 → S3 → Done → 「B65, B62 처리하고 세션마감」 → 마감** | design_import.py · CLAUDE.md · features/background(신설) · VersionTab · BackgroundsView · MasterDetailShell · OrganizationField · BatchCreateDialog · e2e(background-editor 신설 · sw-packages · helpers) | **TASK-175 Done · B68 신설 · B65 · B62 종결** — tsc/eslint 0 · vitest 330 · e2e 전체 106 통과(skip 1) · 스크린샷 14 · 서버 변경 없음 · 커밋 12(코드 6) 전부 `[skip ci]` · 마감 푸시 1회 |
| — | — | 〔#204 · #203 세션 Intent 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#207 마무리 하베스트 이관분`〕 (R1 — 최근 3세션 = #207·#206·#205) | — | — |
| — | — | 이전 세션(#202) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분` (R1 — 최근 3세션 = #205·#204·#203) | — | — |
| — | — | 이전 세션(#201) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#204 마무리 하베스트 이관분` (R1 — 최근 3세션 = #204·#203·#202) | — | — |
| — | — | 이전 세션(#200) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#203 마무리 하베스트 이관분` (R1 — 최근 3세션 = #203·#202·#201) | — | — |
| — | — | 이전 세션(#199) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` (R1 — 최근 3세션 = #202·#201·#200) | — | — |
| — | — | 이전 세션(#198 · #197) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` (R1 — 최근 3세션 = #201·#200·#199) | — | — |
| — | — | 이전 세션(#196 ~ #137) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (R1 — 최근 3세션 = #199·#198·#197) | — | — |
| — | — | 이전 세션(#140) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#143 마무리 하베스트 이관분` | — | — |
| — | — | 이전 세션(#139) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#142 마무리 하베스트 이관분` (R1 — 최근 3세션 = #142·#141·#140) | — | — |
| — | — | 이전 세션(#138) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#141 마무리 하베스트 이관분` (R1 — 최근 3세션 = #141·#140·#139) | — | — |
| — | — | 이전 세션(#136·#135·#134) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#139 마무리 하베스트 이관분` (R1 — 최근 3세션 = #139·#138·#137) | — | — |
| — | — | 이전 세션(#133) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#136 마무리 하베스트 이관분` (R1 — 최근 3세션 = #136·#135·#134) | — | — |
| — | — | 이전 세션(#132) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` (R1 — 최근 3세션 = #135·#134·#133) | — | — |
| — | — | 이전 세션(#131·#130) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#134 마무리 하베스트 이관분` (R1 — 최근 3세션 = #134·#133·#132) | — | — |
| — | — | 이전 세션(#129~#124) 요약 = [state_archive.md](../../../06_evolution/state_archive.md) `#133 마무리 하베스트 이관분` (R1 — 표 원문의 SSOT 는 각 세션 로그·git 이력) | — | — |
| — | — | 이전 세션(#123) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#126 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#122) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#125 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#121) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#124 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#120) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#119 · #118) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#122 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#117) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#116) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분` (R1) | — | — |
| — | — | 이전 세션(#112-B~#106) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#105~#095) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분`·`#107 이관분` (R1 하베스트) | — | — |
| — | — | 이전 세션(#104~#097) 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#107 이관분` (R1 하베스트) | — | — |

---

## 다음 시작점

**#207 마감 → 다음 = ① `solution-db` 를 한 번 더 태울지 Master 결정**(≈ 8 환산분 · **잔여 ≈ 21** · 내 권고는 10/1 리셋까지 미루기 — 고친 코드는 로컬 통과이고 실패는 러너의 링커에서 났다) **② 백로그에서 고른다**(B71 은 **트리거 대기** — 주소 선호 순서가 현장 배치에 달린 Master 판단 자리다 · B60 묶음) **③ 🎨 디자인 회신 하나**(`LayoutEditor` 카드 머리 변경이 의도인지 — Master 가 「동기화」 한마디) **④ 리셋 뒤 `only=rust-linux` 갈래 확인**(매트릭스를 `fromJSON` 으로 좁히는 표현식이 아직 안 돌았다). ⚠ **로컬** — `solution-serve-test`(:8080) · docker `probe-postgres` · `probe-redis` **마감에서 셋 다 내렸다.**

> 단일 SSOT = `project_state.md` §다음 시작점. 아래는 요약.

**#206 마감 → 다음 = ① ⏰ 9/21 CI 풀런**(미검증 ≈ 108 · 크로스 OS 위험 없음 · 잔여분 · 예상 소모를 Master 에게 먼저) ② 백로그 표에서 고른다(B60 묶음 · 위저드 회전 칸). Master 손 · 디자인 대기 = 없음. ⚠ **로컬** — `solution-serve-test` 는 마감 때 내렸다(다음 기동 = 픽스처 OTA 키 · 0072 까지 적용된 빌드) · docker `probe-postgres` · `probe-redis` 켜 둔 채. 〔#206 중반〕 **다음 = ① Master 손 셋**(ⓐ 개발 DB 청소 `node deploy/purge-test-data-api.mjs --apply` — 권한 분류기가 AI 실행을 막았다 · 서버 :8080 떠 있음 ⓑ 디자인 「동기화」 = 요청 23 운반물 칸 이름 시안 ⓒ 핸들링 고정 어휘 결정) ② ⏰ **9/21 CI 풀런**(미검증 코드 커밋 ≈ 103 · 크로스 OS 위험 없음) ③ 백로그 표에서 고른다(B60 묶음 · 위저드 회전 칸). ✅ 이번 세션 = B69 · B67 · B68 · B66 종결 + 디자인 반입 + 요청 23 푸시. ⚠ **로컬** — `solution-serve-test`(:8080 · 오늘 빌드 = 0071 + republish) 떠 있음 · docker `probe-postgres` · `probe-redis` Up.
〔이전〕 **#205 마감 → 다음 = ⓪ B69**(운반물 칸 이름 「적재 방식」 · 「인식 방식」 — Master 결정 · 기록만 하고 마감했다) **① 백로그**(B66 개발 DB 잔재 · B67 SW 지원 OS 집계 · B68 래스터 보정 발행 경로) ② ⏰ **9/21 CI 풀런**(미검증 코드 커밋 98 · 크로스 OS 위험 없음 · 실행 전 잔여분 · 예상 소모를 Master 에게) ③ Master 결정 = 핸들링 고정 어휘 · 🎨 회신 대기 = 요청 22(규약 §2 · 시안 아님). ⚠ **로컬** — `solution-serve-test` 는 마감 때 내렸다(마지막 기동은 **픽스처 OTA 키** — `sw-packages` 성공 경로를 돌리려면 그 키로 띄운다 · 스펙 헤더) · docker `probe-postgres` · `probe-redis` 는 켜 둔 채.
〔이전〕 **#204 마감 → 다음 = TASK-175 S1** · B62 · B65 · B66 · B67 · 9/21 풀런(92) · 핸들링 고정 어휘. 〔#205 보충 — #203 · #204 마감이 이 줄을 남기지 않았다〕
〔이전〕 **#202 마감 → 다음 = ① B63**(노드 제약 `bidirectional` · 고아 운영 오버라이드 행 — Master 「디자인 수정 반영이 끝나면 같이」 · TASK-187 이 닫혔으니 차례) ② 🎨 요청 19 회신(+ 항목 10 icon-map §16 정정 · `design-context.md` 미커밋) ③ ⏰ 9/21 CI 풀런(미검증 코드 커밋 83 · 크로스 OS 위험 없음) ④ 그 뒤 = TASK-188 → TASK-175 S1 · B62(규칙 36 콤보 v 왼쪽을 설비 속성 카드에도 · `COMBO_CHEVRON_LEFT_SX` 공용). ⚠ **로컬** — `solution-serve-test`(:8080) 는 마감 때 **껐다** · docker `probe-postgres` · `probe-redis` Up · 스크래치 OTA 키는 세션마다 새로. 상세 = project_state §다음 시작점.
〔#201 · #200 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#205 마무리 하베스트 이관분` (R1)〕
〔#199 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` (R1)〕
〔#198 · #197 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` (R1)〕
〔#195 이하 다음 시작점 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (R1)〕

## 최근 결정/작업 메모

> 최근만. #061~#031 상세는 [state_archive.md](../../../06_evolution/state_archive.md) `최근 결정/작업 메모`.

- **#207 (2026-09-20)**: **Master 결정** — 「디자인 동기화 + 백로그」 · 「B70 시작」 · 「풀런 한번 돌려봐」(9/21 예정을 하루 당김) · 갈래 질문에 **ⓐ**(잡 선택 입력을 달아 한 레그만). **AI 판단** — 위저드 회전 칸을 시안 근거로 종결 · B70 ⓒ(SW 열 폭)는 열 구성이 달라 대응물 부재로 종결 · 도움 한 줄은 **고칠 수 있을 때만**(읽기 화면은 「칸이 말한다」) · 두 번째 CI 태우기는 임의로 하지 않고 보고. **교훈** — ⓐ **초록 리포트도 효과가 아니다**(안 돈 테스트가 `passed` 로 세어져 건수가 같다 · 가르는 것은 소요 시간) ⓑ **내 예상치의 근거가 낡았는지 먼저 본다**(8월 표로 288분을 100~130 이라 말했다) ⓒ **재실행은 옛 커밋을 돈다** — 수정 검증에 쓸 수 없다.
- **#206 (2026-09-18)**: **Master 결정** — 「B 시리즈 진행」 · 「두 칸 다 고정 어휘 · 적재 방식 = 시안 셋」(ADR-074) · purge 세 번 직접 실행 · 「디자인 로컬도 읽어」(요청 푸시 불필요). **AI 판단** — B67 목록 열 안 더함(시안) · B68 republish 는 세 포맷 한 모양 · 래스터 미리보기 = 틀 + 옛 자리 타일(OL 제약) · B66 = 가드로 봉인(원인 = #203 이 스위트를 개발 DB 로 돌림). **교훈** — 「없다」는 코드로(「맞출 각도」) · 기록과 기억이 다르면 묻는다(고정 어휘) · purge 는 두 바퀴.
- **(#202 · #201 · #200 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#206 마무리 하베스트 이관분` — R1 최근 3세션 = #206·#205·#204)**
- **(#199 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` — R1 최근 3세션 = #202·#201·#200)**
- **(#198 · #197 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` — R1 최근 3세션 = #201·#200·#199)**
- **(#194 · #187 · #186 · #185 · #182 · #164-B · #164 · #163 · #158 · #159 · #149 · #143 · #141 · #135 · #134 · #129 · #125 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` — R1 최근 3세션 = #199·#198·#197)**
- **(#160 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#163 마무리 하베스트 이관분` — R1 최근 3세션 = #163·#162·#161)** — A(order-sim 대조 뷰) + B(TASK-170 재시작 복구 ADR-051 S0~S4). 교훈: 경계 주장은 구조체로 실측(복원 단위=미션·(미션+태스크)⊃VDA5050) · 파급은 코드가 정정(16곳→1곳) · tracer→slice→seam 점증 → 메모리 `verify-expressiveness-boundaries-against-structs`.
- **(#157 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#160 마무리 하베스트 이관분` — R1 최근 3세션 = #160·#159·#158)** — TASK-064 ④-d 콘솔 SW 업데이트 주문 다이얼로그 + 제출 브리지. 교훈: 「전선까지 서 있다」가 반쪽(`declared-is-not-effective`, ADR-049 신설) · 실 브라우저가 heading vs dialog 갈랐다(`verify-by-running`).
- **(#156 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#159 마무리 하베스트 이관분` — R1 최근 3세션 = #159·#158·#157)** — TASK-064 ④-c-②-a(신호→설치)+③(완료 loopback)+②-b(전송 mTLS) → ④ 백엔드 관통. 교훈: 신설 전 있는 것부터(4번째 재발) · 실사가 두 슬라이스 연속 계획 정정.
- **(#155 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#158 마무리 하베스트 이관분` — R1 최근 3세션 = #158·#157·#156)** — TASK-064 ④-b-②b 주차·hold + ④-c-① Fleet→Solution 신호. 교훈: Master 결정이 hold 를 2 task 로 갈랐다 · 큰 슬라이스는 tracer 로 방향부터 · ⚠ Solution 통합 미실행(DB 게이트).
- **(#154 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#157 마무리 하베스트 이관분` — R1 최근 3세션 = #157·#156·#155)** — TASK-064 ④-b-②a 배차 전 핀 + `Move.robot` 소비처. 교훈: **실사가 설계를 굳혔다**(`mission_robot` 재사용 = 배정 코드 무변경) · 의도적 경계(전선 미탑재는 ②b).
- **(#153 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#156 마무리 하베스트 이관분` — R1 최근 3세션 = #156·#155·#154)** — TASK-064 ④-b-① 엔드투엔드. 교훈: **설계 서사가 약속한 배선은 실사로 확인**(포트 주석·§1-2 둘 다 미구현이었다 → 메모리 `declared-is-not-effective`).
- **(#124 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` — R1)**
- **(#123 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#135 마무리 하베스트 이관분` — R1)**
- **(#122 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#125 마무리 하베스트 이관분` — R1 최근 3세션 유지)**
- **(#121 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#124 마무리 하베스트 이관분` — R1 최근 3세션 = #124·#123·#122)**
- **(#120 · #119 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#123 마무리 하베스트 이관분` — R1 최근 3세션 = #123·#122·#121)**
- **(#118 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#121 마무리 하베스트 이관분` — R1 최근 3세션 = #121·#120·#119)**
- **(#117 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#120 마무리 하베스트 이관분` — R1 최근 3세션 = #120·#119·#118)**
- **(#116 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#119 마무리 하베스트 이관분`)**
- **(#114 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#118 마무리 하베스트 이관분` — R1 최근 3세션 = #118·#117·#116)**
- **(#113 · #112-B · #112-A · #111 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#117 이관분` — R1 최근 3세션 유지)**
- **(#106 이전 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#109 이관분` — R1 최근 3세션 유지)**
- **(#105~#095 결정/작업 메모 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#108 이관분` — R1 최근 3세션 유지)**
- **(#091 이전 메모는 [state_archive.md](../../../06_evolution/state_archive.md) `#106 이관분` 등 참조.)**

---

## 이월 항목

- **#207 — `solution-db` 재실행 여부(Master 결정 · 잔여 ≈ 21) · B71(트리거 대기) · 🎨 `LayoutEditor` 카드 머리 회신 · `only=rust-linux` 갈래 확인(리셋 뒤)** · ~~B55 · B48 · 위저드 회전 칸 · B70~~(✅ #207 종결) · ~~⏰ 9/21 풀런~~(✅ 9/20 실행)
- **#206 — ⏰ 9/21 풀런(≈108 · 첫 일) · 임포트 위저드 회전 칸 · 래스터 미리보기 타일 재샘플(현장 요구 때)** · ~~B69 · B67 · B68 · B66~~(✅ #206 종결) · ~~요청 22 · 23 회신~~(✅ 반입) · ~~purge~~(✅ 248) · ~~고정 어휘~~(✅ ADR-074)
- 〔#202 · #201 · #199 이월 줄 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#206 마무리 하베스트 이관분`〕
- **#205 — ~~B69~~ · ~~B66 · B67 · B68~~(✅ #206) · 임포트 위저드의 회전 칸 · ~~🎨 요청 22 회신~~(✅ #206) · ⏰ 9/21 풀런(98) · Master 결정 = 핸들링 고정 어휘** · ~~B62 · B65~~(✅ #205 종결) · ~~TASK-175~~(✅ Done)
- **#188 — TASK-176 화면**(A 회신 기준 · ⑧ 운반물 타입 계약 + `reach_mm` 서버 포함) · **TASK-175 S1~S3**(B 회신 뒤 · 위저드 `description` 필수 전환) · **디자인 B·C 회신 대기**(RBAC 표 되돌림 · 「출발점」 셀렉트 판단) · **TASK-174 ⓕ**(C 회신 뒤) · **조직 컬럼 rename**(화면과 함께) · **배치 시 포트 자동 생성**(ADR-066 결정 4 · C 뒤) · **Master 검수 대기 서버 판단**(조직 소유 = 필터 축 · `referenced_by.live` 은퇴 포함 · `comm_id` 보존 · 없는 사용자명 미기록 · #188 AI 판단 = 위저드 설명 선택 유지 · 잠금 = 무기한 `locked_until` · 활동 이력 = 행위자 기준 · 설비 배치 이름 = 시리얼 채번) · ⏰ 9/21 CI 풀런(미검증 코드 커밋 #187 4 + #188 1).
- **#187 — TASK-174 ⓕ**(설비 카드 오버라이드 축소 · Master 시안 손질본 뒤) · **ADR-064 확인** · **TASK-176**(②③⑥⑤④ 화면) · **TASK-175**(S0~S3) · **디자인 2차 마스터 요청 대기**(「출발점」 셀렉트 존치 판단 포함) · **월드팩 → 승격 산출물 정렬 ADR 후보** · **Master 검수 판단 15건**(#186 7 + #187 8) · 기존 결함 2(`sw_instances` 테스트 원시 파라미터 · `test_support_gate` expect_used).
- ~~**#186 — TASK-174 후속 6건**~~(5/6 Done #187 · ⓕ 만 위로) · ~~**Master 검수 판단 7건**~~(위 15건에 합류) · **⏰ 9/21 CI 풀런**(그전 `[skip ci]`) · **표준 행 표 액션 숨김**(공용 CrudTable) · **`tests/test_support_gate.rs` expect_used 3**(feature clippy 조합, CI 무관) · **`sw_instances` 테스트 원시 `?organization_id=`**(누적 행에 밀리는 기존 결함).
- **#130 신설 — CI 는 무료 분을 쓴다.** 비공개 리포라 실행마다 계정 쿼터를 소모하고(Free 월 2,000분 · macOS 10× · 결제수단 없으면 소진 시 **차단**), 8/1~8/2 이틀에 **69%** 를 썼다. 정책 SSOT = `CLAUDE.md` §CI 실행 정책(**기본 스킵**, 6조건일 때만 실행). **9월 이후 이 정책으로 무료 분을 쓴다**(Master).
- **#130 신설 — 공개 전환은 열린 판단.** 표준 러너가 무료가 되지만 **커밋 521개 전부**가 공개되고, `b9e0b3f`(#106 기록 문구 정리) **이전 327 커밋에 옛 문구가 남아 있다**. 실제 비밀키는 히스토리에 없다(확인 완료). **IP·고용 경계 판단이 선행하므로 AI 가 정하지 않는다.**
- **단일 SSOT = project_state §이월 백로그 표(상시 휴대, #105 신설).** ⚠ **#141**: 그 표가 `0663d97`(#139 마감)의 R1 하베스트에 딸려 나가 **두 세션 동안 없었고**, `git show 0663d97^:…` 로 **전문 복원**했다. R1 규칙에 *"이 표는 하베스트 대상이 아니다"* 를 박았다. 본 문서의 구 저심각 목록(TASK-134·TASK-104 실드라이버 후속·e2e 헬퍼 추출·TASK-049 리뷰 노트 3건·TASK-130 de-sim)은 그 표의 C2 행으로 이관.

---

## 참조 세션 로그

> 최근만. #001~#043 전체 표는 [state_archive.md](../../../06_evolution/state_archive.md) `참조 세션 로그`.

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| **#207** | 2026-09-20 | **디자인 반입 · B55 · B48 · B70 종결 · B71 신설 · CI 풀런(5/6 초록 · 288 환산분) · `only` 입력** → [session_2026-09-20_001.md](session_logs/session_2026-09-20_001.md) |
| **#206** | 2026-09-18 | **B69 · B67 · B68 · B66 종결 · 디자인 반입(규약 §2 · BackgroundEditor) · 요청 23** → [session_2026-09-18_001.md](session_logs/session_2026-09-18_001.md) |
| **#205** | 2026-09-17~18 | **디자인 MCP 반입 경로 · TASK-175 Done(S1 · S2 · S3) · B68 신설 · B65 · B62 종결** → [session_2026-09-17_002.md](session_logs/session_2026-09-17_002.md) |
| **#204** | 2026-09-17 | **TASK-188 S3 · S4 · S5 → Done · 디자인 회신 반입(앞 판 여덟)** → [session_2026-09-17_001.md](session_logs/session_2026-09-17_001.md) |
| **#203** | 2026-09-16~17 | **B63 종결(ADR-068 A3) · 디자인 5차 · 6차 반입 · TASK-188 S1 · S2** → [session_2026-09-16_002.md](session_logs/session_2026-09-16_002.md) |
| **#202** | 2026-09-16 | **TASK-187 S5 · S7 · S9 → Done** — 편집 카드 한 틀(`editorCards` · `CardRow`) · id 편집 `rename` · 링크 끝 콤보 + 집기 · Ctrl 여러 개 고르기 + 정렬 여섯 · e2e 신설 · 스크린샷 7 → [session_2026-09-16_001.md](session_logs/session_2026-09-16_001.md) |
| **#201** | 2026-09-15~16 | **디자인 회신 반입 · ADR-073 · TASK-186 S1 · S2 · TASK-187 S1~S4 · S6 · S8** → [session_2026-09-15_001.md](session_logs/session_2026-09-15_001.md) |
| **#200** | 2026-09-14 | **디자인 4차 요청 · ADR-072 · ADR-066 통합본 · TASK-184 · 185** → [session_2026-09-14_001.md](session_logs/session_2026-09-14_001.md) |
| — | — | #199 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#202 마무리 하베스트 이관분` |
| — | — | #198 · #197 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#201 마무리 하베스트 이관분` |
| — | — | #196 이하 행 원문 = [state_archive.md](../../../06_evolution/state_archive.md) `#199 마무리 하베스트 이관분` (이 표는 #189~#196 · #124~#142 가 원래 비어 있었다 — 세션별 상세 = 각 세션 로그) |

- 더 이전(#001~#066)은 `session_logs/` 디렉토리 + [state_archive.md](../../../06_evolution/state_archive.md).

## #211 하베스트 이관분 (2026-09-22 · R1 — `project_state.md` 스트림 최근 3세션 = #211 · #210 · #209 유지 · 결정 최근 3 = #211 · #209 · #208 유지 · append-only)

### 현재 작업 스트림 — #208 한 줄 (원문 보존)

- **#208** — TASK-162 선언 → 핀(0073) · B47 SW 릴리즈 핀(0074) · B11 · B19 · B37 · B72 · B73 해소.

### 최근 승인된 결정 — #205 (원문 보존)

**#205 (2026-09-18)**: **운반물 타입의 칸 이름 둘 (Master 「그걸로 정하기만 하고」)** — 「핸들링」 → **「적재 방식」** · 「라벨 규칙」 → **「인식 방식」**. 이름만 정했다 — 구현은 B69(다음 세션). 서버 필드 `handling` · `label_rule` 은 그대로(코드 식별자). 「인식」이 로봇 쪽 낱말과 겹치게 되면 「식별 방식」이 예비(AI 우려 1회 — Master 는 듣고 「인식 방식」으로 정했다). **고정 어휘로 갈 것인가는 별개로 열려 있다**(Human 확인 필요 사항). ADR 은 세우지 않았다 — 화면 낱말이고 계약이 바뀌지 않는다.
**#203 (2026-09-16)**: **ADR-068 Amendment 3** 고아 운영 오버라이드 = 승격이 지운다(결정 15~17 · 본체가 새 라이브 오버레이에 없는 행 · 로봇 예외 · 감사 `overrides_dropped` — Master 「본체가 사라질 때 오버라이드도 사라지게」) · 노드 제약 `bidirectional` **은퇴**(Master 승인 · 방향은 링크 속성 ADR-072) · 디자인 🧭 6차 규칙 셋 수용(「액션」 열 · 지울 수 없는 행 = 꺼진 휴지통 + 사유 · 값마다 맞는 입력기) — 5차 「자리 비움」 되돌림.

## #212 하베스트 이관분 (2026-09-24 · R1 — `project_state.md` 스트림 최근 3세션 = #212 · #211 · #210 유지 · 결정 최근 3 = #212 · #211 · #209 유지 · append-only)

### 현재 작업 스트림 — #209 한 줄 (원문 보존)

- **#209** — 승격 게이트 정직화 TASK-165 S0 · S1 · S2(ADR-075 · 카탈로그 19) · 용량 다이어트 · 방화벽 프롬프트 · 진입점 넷 재작성 · dot-cowork 1.4.0 · project_state 다이어트. 〔함정〕 승격 스위트 전부가 로봇 0대 · 노드 0개였다 · `filter[name]` 은 LIKE · 8 KB 넘는 편집은 heredoc 대신 파일 · heredoc 뒤 줄바꿈으로 이은 명령은 앞 실패에도 돈다.

### 최근 승인된 결정 — #208 (원문 보존)

**#208 (2026-09-20)**: TASK-162 선언 → 핀(0073) · B47 SW 릴리즈 핀(0074) · 「승격 게이트는 논의 후」(#141) 유지.

### AI 핸드오프 메모 — #211 (원문 보존)

- **#211 (2026-09-22)** — S4 Done · 요청 24 반입(33장 · 디자인 시스템 저장소 사본) · TASK-189 S1 테마 층 Done. 이어받을 것 = S2 공통 조각(잔차 목록은 세션 로그 #211) → S3 → TASK-190. e2e 서버는 세션 끝에 내린다(`taskkill //IM solution-serve-test.exe //F`). 미푸시 커밋은 10/1 이후. 세션마다 갱신할 곳은 핵심 필드 · 한 줄 상태 · 스트림 3줄 · 다음 시작점 · 백로그 표 · 이 메모뿐.

## #213 하베스트 이관분 (2026-09-24 · R1 — `project_state.md` 스트림 최근 3세션 = #213 · #212 · #211 유지 · 결정 최근 3 = #213 · #212 · #211 유지 · append-only)

### 현재 작업 스트림 — #210 한 줄 (원문 보존)

- **#210** — TASK-165 S3(운반물 선언 0078 · `payload_handling_covered` · 적재 봉투 · `service_point` 왕복 수리 · `wait_nodes_enough`) + B9 `links_avoid_walls` + B74 관제 툴바 검색. 〔함정〕 `ensure()` 시드는 있는 행을 안 고친다(운반물 · 모델은 PUT 으로 채운 뒤 재시드) · 적재 봉투 1,000 폭이면 데모 남 회랑 양방향 링크(1.87 m)가 걸린다 → 시드 운반물 600 × 400.

### 최근 승인된 결정 — #209 (원문 보존)

**#209 (2026-09-21)**: **ADR-075** 승격 게이트 = 검사 목록(상태 넷 · 심각도 둘 · 그룹 다섯 · 항목 예외 · Master 축 1 현장 목록 열여덟 · 축 2 「미실행」) · 충전기 비율 기본 30%(현장 휴리스틱 · 설정 오버라이드) · 링크 폭 = 배경 자동 + 카드 덮어쓰기 · 방화벽 프롬프트는 테스트 쪽(되돌릴 수 있게) · 용량 관리 AI 위임 · Gemini Antigravity 개명 · dot-cowork 1.4.0 흡수 · 상태 문서 크기 예산 초과는 규모상 감수.

### AI 핸드오프 메모 — #212 (원문 보존)

- **#212 (2026-09-24)** — TASK-189 S2 · S3 · 디자인 리뷰 반영 Done(미진 사항은 Master 가 한 번에 넘긴다) · TASK-191 등재. 디자인 쪽에는 `design-context.md` §🎨 알림 둘(고정폭 글꼴 · 리뷰 결정 26건)이 커밋 없이 놓여 있다 — Master 「동기화」 때 회신을 본다. 리뷰 스크린샷 · 지시서는 세션 scratchpad(`review/`)라 다음 세션엔 없다(결정 원문 = 세션 로그 #212 §2). e2e 서버는 세션 끝에 내린다(`taskkill //IM solution-serve-test.exe //F`). 미푸시 61 은 10/1 이후.

## #214 하베스트 이관분 (2026-09-25 · R1 — `project_state.md` 스트림 최근 3세션 = #214 · #213 · #212 유지 · 결정 최근 3 = #214 · #213 · #212 유지 · append-only)

### 현재 작업 스트림 — #211 한 줄 (원문 보존)

- **#211** — TASK-165 S4(0079 `runtime_min` · `charge_time_min` · `SwapStation` 스펙 `spare_batteries` · `battery_swap_enough` 경고 · 재료 없으면 무엇을 입력할지 이름으로 skipped) + TASK-189 · 190 등재. 〔함정〕 `cargo test` 는 첫 실패 바이너리에서 멈춘다 — 전 스위트 판정은 `--no-fail-fast` · auth 스위트의 사용자 수 단언은 병렬 경합으로 한 번 빨갛다(단독 통과). `design/design-context.md` 는 Master 가 Claude Design 에서 고치는 중이라 커밋에서 뺀다.

### 최근 승인된 결정 — #211 (원문 보존)

**#211 (2026-09-22)**: **TASK-165 S4 공식 = A 시간값 순환 모델**(로봇 모델 `runtime_min` · `charge_time_min` + 교체장치 스펙 `spare_batteries` · 필요 예비 = ⌈Σ 배정 로봇 × 충전 ÷ 가동⌉ · 교체장치 없으면 미실행 · `chargers_enough` 30% 유지) · **추석 특별 TASK 둘 승인**(TASK-189 시안 · 구현 디자인 정합 = B75 발동 · TASK-190 전체 주석 정리 · 순서 165 S4 → 189 → 190) · **규약 §2 「디자인은 로컬을 읽는다」**(커밋 · 푸시 불필요 — 문서와 실제가 같아짐) · **서브에이전트 모델은 AI 가 일 성격으로 고른다**(전부 Fable 금지 — 기계 작업 sonnet · 조사 opus).

### AI 핸드오프 메모 — #213 (원문 보존)

- **#213 (2026-09-24)** — TASK-190 S0~S4 Done, **S5 client 부터**. 방식 = analyst-opus 병렬(커밋 없이 · cargo/tsc 는 오케스트레이터가 모아서) → 게이트 → 영역별 커밋 → 「눈에 띈 코드 결함」을 **읽기 전용 검증 에이전트**로 판정 → 실결함만 수정 에이전트(테스트 먼저 실패 확인) → 결함별 커밋 · 설계 안건은 B 로. S5 지시문에는 S4 판 그대로(절 보존 · 서버 한국어 문구 비교 단언 유지)에 더해 e2e 화면 문구 선택자는 그대로 · 테스트 이름은 영문. e2e 전 `solution-serve-test` 재빌드 · 기동(메모리 `solution-serve-test-local-e2e-env`) · 보존 설정 PUT · 활동 이력 패널을 브라우저 경로로 확인. `fleet-serve.exe` 는 `--features serve` 테스트로 TLS 전용이 되어 있다(로컬 스택 `-Plaintext` 는 재빌드).

## #215 하베스트 이관분 (2026-09-25 · R1 — `project_state.md` 스트림 최근 3세션 = #215 · #214 · #213 유지 · 결정 최근 3 = #215 · #214 · #213 유지 · append-only)

### 현재 작업 스트림 — #212 한 줄 (원문 보존)

- **#212** — TASK-189 S2(A1~A12) · S3(화면 열넷) · 디자인 리뷰 R1~R26 반영(공통 층 = 본 세션 · 화면 = 오퍼스 넷 파일 소유 분리) · 보안 `d61dbe12`(사용자 비밀번호 · 잠금 · 삭제에 대상 권한 범위) · TASK-191 등재. 〔함정〕 정의 파일(`.claude/agents/`)은 세션 시작 때만 로드된다 · 리뷰의 「은퇴」 권고는 결정 이력부터(Signup = #140 확정이었다) · e2e 전체를 다른 무거운 일과 겹치면 워커가 `0xC0000142` 로 죽는다(실패 스펙만 워커 2 로 재실행해 가른다) · MUI Tooltip 은 기본으로 감싼 버튼의 접근성 이름을 덮는다(`describeChild`).

### 최근 승인된 결정 — #212 (원문 보존)

**#212 (2026-09-24)**: **디자인 리뷰 R1~R26 = 권고대로**(「깔끔하고 모던한 UI 가 되는 방향이면」 — 계약 없는 칸 걷기 · 낱말 「개체」/패키지 · 릴리즈 · 설치본 · 날짜 `YYYY-MM-DD` · 단위 셀 한 벌(#204 번복) · 칸 설명 → 툴팁/안내 · 솔루션 편집 토글 · 배경 위저드 전면 · 추가 폼 필수만 등, 표 = 세션 로그 #212 §2) · **관리자는 개발자 계정을 고치지도 지우지도 못한다**(비밀번호 · 잠금 · 삭제 포함) · **자가 등록은 열어 두고 관리자가 사용자 화면에서 활성화**(#140 재확인 → TASK-191 · 규칙 31 에 한 문장) · **서브에이전트 effort 고정**(sonnet = max · opus = medium — 정의 파일 `worker-sonnet` · `analyst-opus`).

### AI 핸드오프 메모 — #214 (원문 보존)

- **#214 (2026-09-25)** — TASK-190 Done(S5~S7) · PROP-003 보안 셋 수정 · PROP-006 리뷰 클론 구축(Master). **다음 세션은 PROP-002~005 Master 검토부터**(`members/lim8603/proposals/` · 데스크톱 논의 세션 작성 · PROP-003 의 B1 · B2 는 결정 불필요 즉시 수정 권고, D1~D5 는 결정). 리뷰 클론(`D:\GitHub\lim8603\dot-probe-review`)의 `_reviews/` 에 결과가 오면 PROP-006 「처리 결과」의 반입 절차대로(복사 → 지적마다 읽기 전용 판정 → 실결함만 테스트 먼저 실패 확인 → 「처리」 절 → 원본 삭제) · 첫 회차 실행 모델을 Sage `profile.md` 에. `comment_lint.py` 는 이제 `#` 주석 파일(ps1 · yml · toml)도 본다 — 새 주석은 영문 · 추적 흔적 없이(스킬 `code-comments`). e2e 서버는 모두 내렸다.

## #216 하베스트 이관분 (2026-09-25 · R1 — `project_state.md` 스트림 최근 3세션 = #216 · #215 · #214 유지 · 결정 최근 3 = #216 · #215 · #214 유지 · append-only)

### 현재 작업 스트림 — #213 한 줄 (원문 보존)

- **#213** — TASK-189 종료(B76) · TASK-190 계획 · 스킬 `code-comments` · 도구(판정기 · lint · recomment) · **S0~S4 Done**(core · ports · plugins · proto · agent · robot · order-sim · deploy · fleet · solution · 루트 TOML — 사실 교정 약 600건) · 주석 정리가 드러낸 **실결함 약 35건 수정**(conduit 로봇 영구 busy · 틱 멈춤 · 재업로드 파일 삭제 · 설치본 칸 소실 · 같은 버전 재설치 등) · Master 결정 둘(마지막 Administrator 가드 · 활동 이력 범위) · B77~B86

### 최근 승인된 결정 — #213 (원문 보존)

**#213 (2026-09-24)**: **TASK-189 종료** — Master 디자인 검수는 B76 백로그 · **TASK-190 계획 승인**(목표 여섯 · G1~G10 · S0~S7 · 테스트 이름 · 단언 메시지 영문 G8) · **주석 규칙 = 프로젝트 스킬 `.claude/skills/code-comments/`**(`.claude/` 는 `settings.local.json` 만 제외하고 추적) · **ADR-076 서버는 코드 + 인자, 화면이 번역**(→ TASK-192 · TASK-190 에서 분리). · **밀도 A + 호출처 목록 금지**(주석) · **B79 트리거 = TASK-052**(로봇 시뮬레이터와 함께) · **마지막 Administrator 는 Developer 가 있어도 삭제 · 역할 변경 불가**(Developer = 인계 때 빠지는 공급사 자리 · 재시드와 같은 상수) · **활동 이력 = Administrator 이상 + 본인**.

### AI 핸드오프 메모 — #215 (원문 보존)

- **#215 (2026-09-25)** — PROP-003 D2 C2 까지 커밋(`8eb7bb7a`). **다음 세션은 「다음 시작점」 ① 부터**: 로컬 스택(`deploy/run-local-stack.ps1`, mTLS) → 라이브 솔루션 `demo-1층-운영` stop/start → `GET /world` 의 막는 미션 판정. 스택은 내렸다. D2 C3 설계는 PROP-003 「W2-b 구체안」에 확정돼 있다. 리뷰 클론 보고서는 SessionStart 훅의 `review.py pull` 이 가져온다(REQ-003 · REQ-004 대기). Bash heredoc 안에서 Rust 문자열 줄 이음을 쓰지 말 것(Write 로 만든 스크립트나 Edit).

## #217 하베스트 이관분 (2026-09-26 · R1 — `project_state.md` 스트림 최근 3세션 = #217 · #216 · #215 유지 · 결정 최근 3 = #217 · #216 · #215 유지 · append-only)

### 현재 작업 스트림 — #214 한 줄 (원문 보존)

- **#214** — 디자인 회신 26~28 반입 · archive(열린 것 0) · `MONO_FONT` = 토큰 · **TASK-190 S5~S7 Done → Task Done**(client 전체 · 레인 여덟 · S6 i18n 5곳 · S7 측정 + Sonnet 독립 표본 검토 · CI 워크플로 주석 · ADR-040 #180 개정 기록) · 주석 정리가 드러낸 결함 수정(알람 해제가 건수에 섞임 · e2e 가 tsc 밖 · 목록 100건 절단 약 30곳 · 편집기 배경 툴팁 해시) · **PROP-003 보안 셋**(A1 SW 업데이트 주문 = Administrator · A2 MQTT 브로커 TLS 누락 시 기동 거부 · A3 agent 다운로드 TLS 경로) · B87 · B88

### 최근 승인된 결정 — #214 (원문 보존)

**#214 (2026-09-25)**: **Fleet SW 업데이트 주문 = Administrator 이상**(Solution 호스트 설치 가드와 같은 역할 · 화면 권한 `solution:write` 재사용 · 권한 없으면 SW 탭 숨김 · 운반 · 이동 · 작업양식은 operator) · **ADR-053 개정 — TLS 빌드의 conduit 브로커는 mTLS 필수**(재료 하나라도 없으면 기동 거부) · **PROP-006 승인 · 구축**(Master — 다른 회사 모델이 별도 클론에서 리뷰만 하는 Sage 좌석) · 새 PROP 은 커밋만 하고 검토는 TASK-190 뒤(Master).

### AI 핸드오프 메모 — #216 (원문 보존)

- **#216 (2026-09-25)** — PROP-003 D2 · D5 본체까지 커밋(`3f44c636` 무렵) · PROP-007 승인(`ad5a8bd3`). **다음 세션은 TASK-169(= PROP-007 구현)부터**: Fleet 예외 대기(원인이 붙은 보류 · 짐 유무 판단 = 집하 전 없음 / 집하 뒤 하역 전 로봇 위 / 도중 모름) + 로봇 잠금 → 상위 보고 짐 위치 칸(늘) · 옵션 셋 → 이번 세션 두 경로(복원 실패 · IMMEDIATE)를 짐 유무로 가르기 → 콘솔 화면 디자인 요청(Master 확인 후). 리뷰 005(Sage GPT-6)는 미처리. 스택은 내렸다.

### 이월 백로그 표 — B82 (종결 #217, 원문 보존)

| **B82** | **`FleetCore.missions` 가 정리되지 않는다** — 넣기만 하고 지우는 곳이 없다(`fleet_core.rs`). 결과: ① `FLEET_PERSIST_PATH` 를 켜면 매 틱 전체 미션을 JSON 으로 **틱 스레드에서 동기 저장**하고 크기가 끝없이 는다 ② `finish_tick` · `find_task_mut` · `mission_of_task` 가 매 틱 O(전체 미션) ③ 끝난 태스크 · 미션의 로봇 바인딩이 다시 심긴다. 필요 = 끝난 미션의 보존 · 정리 규칙(Live Rewind 기록과의 관계) + 저장을 틱 밖으로. **같은 축(#215 리뷰 002 R4)**: 호스트 큐의 주문 상태 맵(`host_queue.rs` `status`)도 종결 주문을 지우지 않고, 구독 · Lagged 복구마다 전량을 복제한다 — 지우면 상위 시스템 `GetOrderStatus` · 대사가 그 주문을 못 찾으므로 보존 기간 · 상한을 미션과 함께 정한다 | 장시간 운전 · 영속화 사용 전 | #213 |

## #218 하베스트 이관분 (2026-09-26 · R1 — `project_state.md` 스트림 최근 3세션 = #218 · #217 · #216 유지 · 결정 최근 3 = #218 · #217 · #216 유지 · append-only)

### 현재 작업 스트림 — #215 한 줄 (원문 보존)

- **#215** — dot-cowork 1.5.0 → 1.5.1(PR #11 · 태그 · 이월 감시 · git 실태 복원) · Gemini 리뷰 001 F1~F6 · `review.py` 왕복(PROP-006 D3 개정 · D8) · 규칙 30 개정 · **PROP-003**: B1 Fleet 바인드 env · B2 로컬 스택 배선 · Master 결정 D1~D5 · D5 계약 정리(solution/simulation proto 삭제 · 미션 RPC 넷) · D1 운영 중 동기화(ADR-039 Am.3) · D3 채널 capability(ADR-052 Am.) · D4 OTA 이어받기 · D2 월드 인계 C1 · C2(ADR-039 Am.4 · `GET /world` · `POST /world/withdraw`) · 리뷰 002~004 처리(getBlob 401 · 주문 제출 401 · 외부 바인드 gRPC CA 필수 · CA 단독 거절 · SW 업데이트 = 콘솔 전용) · REQ-001~004 · 메모리(리뷰 요청은 주 세션이 알아서). 〔함정〕 Bash 의 `python - <<'EOF'` 안 `\` 줄 이음이 사라진다(Rust 문자열에 긴 공백 · 네 번) · `cargo test` 필터는 하나만 · 월드 해시는 정렬 키 JSON 문자열이라 JSONB 왕복이 재현한다.

### 최근 승인된 결정 — #215 (원문 보존)

**#215 (2026-09-25)**: **dot-cowork 1.5.1**(이월 감시 · git 실태 복원) · **규칙 30 = 실제로 준비 중인 칸은 `*` + 계약 준비 중, 안 올 칸은 없앤다** · **리뷰 요청은 주 세션이 알아서 쓴다** · **PROP-003**: D1 운영 중 작업양식 · 적재물 동기화 · D2 번들 하나(솔루션끼리 파일 · Solution → Fleet 네트워크) · D3 채널 = capability(`vda5050` · `conduit`) · D4 OTA 이어받기 · D5 SolutionService · SimulationService 걷음(새 이름 `SimulatorSwitchService`) · 솔루션 정지 = 묶인 Fleet · 시뮬레이터를 순서대로(라이브 = GRACEFUL 고정 · 시뮬 = 선택 · IMMEDIATE = 가장 빠른 안전 정지) · 미션 RPC 는 gRPC 에서 걷고 내부 유지(미션 스위칭 = B89) · **SW 업데이트 주문은 콘솔 전용**(gRPC `PERMISSION_DENIED`) · **D2 설계 W1 = InitFleet 한 번 + 64 MiB 한도 · W2 = 예약 교체(새 주문은 받아 새 월드로 판정 · 강제 취소 없음 · 기한 초과 = 철회) · W2-b = 긴 변 × 1.5 넘으면 교체 뒤 경로 이탈 알람 · W3 = `WORLD_IR_PATH` 는 부팅 월드**.

### AI 핸드오프 메모 — #217 (원문 보존)

- **#217 (2026-09-26)** — TASK-169 S0(ADR-077) 전부 커밋(`7e9978b9`~`6862bfcc` · `af0b5288`) · 리뷰 005 처리 커밋 · 푸시 완료. **다음 세션은 Master 에게 재개 커서를 먼저 묻고**(권고안 있음), S0 뒤 정리 → S1. 로컬 개발: `probe-timescale`(5433) 컨테이너가 떠 있어야 원장 경로를 탄다(`FLEET_LEDGER=off` 는 개발 탈출구) · 서버 exe 는 `serve,insecure-plaintext` 로 다시 빌드한 뒤 `-Plaintext -NoBuild` · `target/s0e` 14 GB 는 Master 판단 대기.

## #219 하베스트 이관분 (2026-09-26 · R1 — `project_state.md` 스트림 최근 3세션 = #219 · #218 · #217 유지 · 결정 최근 3 = #219 · #218 · #217 유지 · append-only)

### 현재 작업 스트림 — #216 한 줄 (원문 보존)

- **#216** — PROP-003 막힘 판별(복원 미션 23건이 사라진 로봇에 묶임 → ADR-051 Am.1 되찾지 않으면 실패) · 로컬 스택 전체 기동이 복원 저장소를 비움 · D2 C3a(`distance_to_network` · `off_graph` · `RobotConfig` 크기) · C3b(교체 전 공통 노드 이동 · `parking_robots`) · D5 정지 순서 본체(Fleet Draining → Released · `FleetReleased` · Solution `Stopping` · `confirm-stop` · `FLEET_STOP_UNSTARTED`) · S4 에이전트 우회는 다음 조각(Master 계획: 하트비트 · 관제 SW 목록) · REQ-005 · **PROP-007 Approved**(짐을 든 채 멈춘 주문 = 예외 대기 · 원인별 자동 복귀 · 짐 위치 포트 > 설비 > 기타 · 옵션 셋) · TASK-169 재정의. 〔함정〕 Git Bash 가 `/…` 인자를 경로로 바꾼다(API 호출은 Python) · `async fn(&self)` 가 await 너머로 `&self` 를 쥐면 Send 가 아니다 · 로컬 데모 모델 `capabilities: []` 가 `InitFleet` 뒤 할당을 멈췄다(데이터).

### 최근 승인된 결정 — #216 (원문 보존)

**#216 (2026-09-25)**: **되찾지 않은 복원 작업 = 실패 처리**(ADR-051 Am.1 · 60초 · 재할당 안 함) · **정지 S1 = 관제 옵션**(취소하고 알림 / 오더를 쥐고 다음 솔루션) · S2 · S3 · S5 권고대로 · **S4 = `Stopping` 유지 + 관제 연결은 관측 축 + Administrator 확정** · **에이전트 우회는 다음 조각**(Master: Fleet 이 에이전트에 호스트 자원을 주기적으로 물음 · Solution 이 관제 SW 목록을 넘김) · **PROP-007 Approved** — 짐을 든 채 멈춘 주문은 예외 대기(자동으로 끝내지 않음) · 자동 복귀가 기본이고 사람 종결은 충돌 · 고장 때만 · 정리 = 대부분 사람이 원래 목적지로(때로 출발지 · 다른 곳) · 예외 상태 보고 기본 = 알리지 않음 · 센서 없을 때 재개 확인 대기(옵션 · 기본) · 짐 위치 = 포트 > 설비 > 기타.

## #220 하베스트 이관분 (2026-09-26 · R1 — `project_state.md` 스트림 최근 3세션 = #220 · #219 · #218 유지 · 결정 최근 3 = #220 · #219 · #218 유지 · append-only)

### 현재 작업 스트림 — #217 한 줄 (원문 보존)

- **#217** — 푸시(255) · **리뷰 005 처리**(analyst 여섯 병렬 · 실결함 10: OTA 크기 초과 · 같은 릴리즈 동시 Stage · conduit 로봇 중복 등록 · 첫 부팅 테스트 조용한 skip · SPDX 괄호 · CA 키 불일치 발급 · Stub 계약 넷) · **TASK-169 설계 확정**(`TASK-169_design.md` — 미션이 끝나는 한 곳에서 짐 판단 · 원인이 붙은 예외 대기 · 최저 등급 = 재개 확인 한 축 · 사유 · 단계 · 짐 위치 세 칸 · 정지 때 승계 옵션) · **최상위 원칙 「오더를 잃지 않는다」 → PROP-005 개정 승인 → ADR-077**(한 인스턴스 `ledger` + `history` · 적고 나서 수락 · outbox · Redis 는 커밋된 원장 행만 · DB 없으면 접수 거절) · **S0 여섯 조각 Done**(`probe-timescale` 5433 · 멱등 재전송 · 재시작 복원 33건 드릴 · 보존 90일 · 노출 기한 벽시계 고정 · Redis 시간 trim · 키 유지) · 곁가지(중복이 원래 주문을 거절로 덮음 · Dropped 침묵 · 빈 작업양식 / 빈 target 이 InitFleet 전체 거절 · order-sim id 재사용 · 승격 게이트 `job_templates_have_steps` = ADR-076 첫 코드 경로). 〔함정〕 `-Plaintext -NoBuild` 가 테스트 빌드로 TLS 전용이 된 `solution-serve.exe` 를 씀(로컬 스택이 이제 생존 확인) · 실행 중 서버 exe 가 기본 target 을 잠가 에이전트가 `target/s0e`(14 GB)를 만듦 — 삭제는 Master 가 거부.

### 최근 승인된 결정 — #217 (원문 보존)

**#217 (2026-09-26)**: **최상위 원칙 「오더를 잃지 않는다」**(삭제돼 무응답 · 왔는지도 모름 = 상위 계약 위반) · **PROP-005 승인 → ADR-077**(관제 인스턴스당 TimescaleDB 하나 · `ledger` 권위 원장 + `history` 재구축 가능 인덱스 · 적고 나서 수락 · 커밋된 이벤트만 상위 · Redis(outbox) · DB 없으면 제어 계속 · 접수 거절 · 원장 보존 90일 현장 설정 · RDB = 주문 행 + 상태 컬럼 + `order_events` 같은 트랜잭션) · **ADR-051 D1 기본값 = 영속** · ADR-003 Am.2 · **TASK-169 설계**: 사람이 목적지로 가져감 = `COMPLETED` + 위치 · 최저 등급 축 = 재개 확인 옵션과 한 축(기본 L2) · 사유(`EndReason` 신설) · 단계(`CancelKind` 유지 · `Unknown` 추가 안 함) · 짐 위치 세 칸 · 정지 때 예외 대기 = 옵션(승계 기본 / 대기) · 월드 교체는 예외 대기를 기다리지 않음 · 옵션 자리 = `policy_json` · **S0-b 중복 = 같은 내용이면 같은 영수증 · 다른 내용이면 그 제출만 거절**.

### AI 핸드오프 메모 — #219 (원문 보존)

- **#219 (2026-09-26)** — 모두 커밋 · 푸시(`[skip ci]`). ~~다음 세션은 PROP-002 D1 A안부터~~(#220 Done): `servers/solution/tests/common/mod.rs` 에 임시 DB 도우미(`TEST_DATABASE_URL` 서버에 새 DB · 마이그레이션 · 끝나면 DROP · DB 없으면 스킵 · `PROBE_REQUIRE_DB` 면 단언) → `auth.rs` 의 `bootstrap_seeder_noops_while_an_active_admin_exists`(경합) · `first_boot_seeds_both_bootstrap_seats`(손으로 만든 임시 DB)를 옮긴다. 측정 = 새 DB + 마이그레이션 81 ≈ 1.4 s. 그 뒤 ④ TASK-195. 미확인 둘: 임무 이름 화면(다음 로컬 스택) · Solution 의 ack → `Refused` 옮김(R5 드릴). 하위 축 수동 호출 = `~/go/bin/grpcurl.exe -plaintext -import-path proto -proto managed_sw.proto`. 원장 스위트는 `TEST_FLEET_DATABASE_URL` 도 필요.


## #221 하베스트 이관분 (2026-09-26 · R1 — `project_state.md` 스트림 최근 3세션 = #221 · #220 · #219 유지 · 결정 최근 3 = #221 · #220 · #219 유지 · append-only)

### 현재 작업 스트림 — #218 한 줄 (원문 보존)

- **#218** — 리뷰 006 · 001 · 002 처리 · **TASK-169** S0-g 재개 커서 · S1 예외 대기 · S3 재개 · S4 사람 종결 · S2 상위 보고 두 칸(종결 사유 · 짐 위치) · **재시작 = 부팅 · 종료 시퀀스**(TASK-193 신설 · Master 「시작/재시작 구분 없이」) · **이중화**(메인 · 백업 · 승격 = 부팅 시퀀스 · 다수결 리스 = 활성 · 대기 · 감시자 Solution · 에이전트 = 자원 에이전트 · `FLEET_HA` · DB 배치 a/b) · **시간 동기화**(TASK-194 · T0 = 녹화 구간 번호 · 단조 회전 · 보존 가드 · JWT leeway · 에이전트 수신 순번) · **ADR-078** PREEMPT_RT → TASK-195 · MS-014 · PROP-002 · 004 재스케줄 · **R1** 실행 기록(`ledger.fleet_runs` · `fleet_unclean_stop`) · **R2** 부팅 단계(인계 전 접수 `UNAVAILABLE` · 되찾기 창 = 인계부터 · `GET /status`) · **R3** `RequestHandover`(Solution 이 직전 솔루션 / 최근 Running 을 인계) · 로컬 스택 드릴 · Master 질문 「fleet 은 agent 가 띄우나」 → 에이전트 실사 네 구멍 · **D6** 정지 경로. 〔함정〕 로컬 스택 스크립트가 Bash 파이프를 잡아 끝나지 않는다(로그로 확인) · heredoc 치환 스크립트가 백슬래시 줄끝 앵커를 못 맞춤(→ Edit).

### 최근 승인된 결정 — #218 (원문 보존)

**#218 (2026-09-26)**: **`StreamOrderStatus` 에 원장 `seq` 싣기 = Master 승인**(→ S0-g · `after_seq` 재개) · **순서 = TASK-169 먼저, PROP-003 둘째 조각은 그 뒤**(Master 위임 → AI 판단: 주문 유실과 무관 · 탈출구 있음 · 전제가 B44 · B46 · B87 과 한 뿌리). · **재시작 = 부팅 시퀀스 하나 · 종료 시퀀스 하나**(TASK-193 D1~D5 · 인계는 Fleet 이 Solution 에 청함 · 종료 때 로봇에 명령 안 함 · 인계 기한 30 s · 현장 구성은 기한 뒤에도 진행 안 함) · **이중화**(H1 active-standby · H2 자동 전환 옵션 기본 off · H3 비동기 복제 금지 · H4 다수결 리스 · 잃으면 멈춤(이중화 구성만) · DB 배치 a/b · W1 감시자 = Solution + 에이전트 · W2 뒤처진 동안만 보류 · W3 옛 활성은 대기로만) · **시간 동기화 = 에이전트 담당 · 허용 오차는 Solution 설정 · 에이전트는 기본 구성** · **ADR-078 주행 서버 Linux + PREEMPT_RT**(할당 · 잠금 제한 · EtherCAT > CANopen > CAN · RT 기본값은 RT 타겟에서만 자동) · **D6 정지 경로 = OS 신호 + 에이전트의 선택 정상 정지 RPC**.

## #222 하베스트 이관분 (2026-09-26 · R1 — `project_state.md` 스트림 최근 3세션 = #222 · #221 · #220 유지 · 결정 최근 3 = #222 · #221 · #220 유지 · 핸드오프 = #222 · #221 유지 · append-only)

### 현재 작업 스트림 — #219 한 줄 (원문 보존)

- **#219** — 디자인 회신 29 · 30 반입 · 예외 대기 = 주문 + 미션 두 층(S4b) · **TASK-193 R4** 종료 시퀀스(`RequestStop` · ADR-048 Am.2 · Fleet 하위 축) · **R12** 에이전트 재기동 · 반복 죽음 · 자동 롤백 옵션 · 부팅 격리(`restart_suspect`) · 드릴 · 리뷰 003(실결함 4) · **B84 종결**(보고에서 설치본 행 삽입 · ADR-047 Am.1) · **TASK-196 Done**(알람 코드 + 값 · `users.language` · `reason_code` ADR-048 Am.3 · 설치 경로 · 임무 이름) · **PROP-002 D2 · D3** · D1 = A안. 〔함정〕 방화벽 알림 끄기는 프로필별(이 PC = Public) · 테스트 exe 이름 = cargo 해시(기능 조합마다 새 이름) · `review.py pull` 은 HEAD 의 `> 처리 =` 줄을 본다.

### 최근 승인된 결정 — #219 (원문 보존)

**#219 (2026-09-26)**: **예외 대기 = 주문(집계) + 미션(개별) 두 층 · 조작 입구 = 미션 · 결합 그룹으로 번지는 범위는 `CouplingConstraint`**(군집 = 단체줄넘기 — 그룹 전체 · 릴레이 · 독립 = 그 미션만) — Master 모델 · TASK-169 설계 §2-b · S4b. · **R4 Q1~Q3 · R12 Q1~Q4 = 권고대로**(Fleet `QuerySafety` = 도는 미션 · 충전 없을 때만 · 새 설치본 = 재기동 · 10분 3번 초과 = 반복 죽음 · 격리 = 예외 대기) · **재기동 옵션 = 끔 / 재기동 / 재기동 + 자동 롤백 한 번**(Solution 이 설정 주인) · **B84 = 보고에서 삽입**(승인된 에이전트 · 카탈로그 빌드만) · **TASK-196** 알람 = 코드 + 값 · 언어 = 로그인 사용자 설정 · 번역 못 하는 글은 원문 · 설치 경로 거부 · 임무 이름도 코드 + 값 · **PROP-002 D1 = A안**(`#[sqlx::test]` 대신 `TEST_DATABASE_URL` · 스킵 관례를 따르는 공용 임시 DB 도우미 · 자기 DB 가 필요한 테스트에만).

### AI 핸드오프 메모 — #220 (원문 보존)

- **#220 (2026-09-26)** — PROP-002 D1 Done: `servers/solution/tests/common/mod.rs` `scratch_database()` → `ScratchDb`(삭제는 `Drop` · 패닉에도 남지 않음). 전역 상태를 단언하는 테스트만 이것을 쓴다. 두 번째 소비자 = 1.0.0 마이그레이션 통합본 검증(#197). TASK-195 P1 실사(`tasks/TASK-195_p1_audit.md`) · P2 `realtime.rs`(`f5a089a6` · `[realtime] mode` auto/required/off). P3 = 교환 도구(`exchange.rs` · loom) · 운영 코드 잠금 0 · 절대 기한 주기(Linux 드릴 1.000099 s / 1 s). ADR-079 승인(로봇 상태 = 상태 제어 + 알람 제어). **다음 = P3 나머지(`tick_into` · `rtrb` 큐 · 알람 비트맵) → P4.** Master 판단 대기 셋 = 조이스틱 등급 · attachment 자리 · 소프트웨어 E-Stop 이 안전 스레드에 안 닿음(실사 §7). Linux 검증 = Docker `rust:1.96-slim` + 볼륨 `probe-rt-target`.

## #223 하베스트 이관분 (2026-09-27 · R1 — `project_state.md` 스트림 최근 3세션 = #223 · #222 · #221 유지 · 결정 최근 3 = #223 · #222 · #221 유지 · 핸드오프 = #223 · #222 · #221 유지 · append-only)

### 현재 작업 스트림 — #220 (원문 보존)


### 최근 승인된 결정 — #220 (원문 보존)

**#220 (2026-09-26)**: **PROP-002 D1 = A안 유지**(도우미의 두 번째 소비자 = 1.0.0 마이그레이션 통합본 검증) · **TASK-195 권고대로 셋**(소프트웨어 E-Stop → 안전 스레드 · 브레이크 · 해제 명령으로만 / 조이스틱은 읽기 분리 뒤 실시간 / attachment 권고 확인 대기) · **라이브러리 원칙**(검증된 크레이트 먼저 · 아주 가벼운 것만 직접 · `loom` 증명 · MPMC 큐 직접 금지 · MPL 허용 대신 트리플 버퍼 직접) · **ADR-079 로봇 상태 = 상태 제어 + 알람 제어**(원천은 신호만 · 카탈로그 + 모델 덮어쓰기 · 등급 → 행동 표 · 관제는 등급 · 복구 · 분류만 강요 · 카탈로그는 SW 릴리즈에 딸림 · 코드 뜻 불변).

## #224 하베스트 이관분 (2026-09-27 · R1 — `project_state.md` 스트림 최근 3세션 = #224 · #223 · #222 유지 · 결정 최근 3 = #224 · #223 · #222 유지 · 핸드오프 = #224 · #223 · #222 유지 · append-only)

### 현재 작업 스트림 — #221 (원문 보존)


### 최근 승인된 결정 — #221 (원문 보존)


### AI 핸드오프 메모 — #221 (원문 보존)

- **#221 (2026-09-26)** — 모두 커밋 · 푸시(`[skip ci]`). 다음 = ⑦ **TASK-193 이중화**(R7 · R10 · R11 · R13 · R14 · R8 드릴 · InfluxDB 는 execution tier 로봇 단위로 · ADR-006 수정). 대기 = 디자인 요청 **31**(다시 운반 · 사유 통계) · **32**(시계 표 · 전체 동기화 · 관리 방식 · 동기화 설정 · 스캔 화면 소속 칩) — 회신 반입 때 요청 29 · 30 을 §📦 로 옮긴다. 실 서비스 드릴 둘 = TASK-194 T4(chrony · w32time 실기 · 관리자 권한 · 이 PC 는 w32time 꺼짐) · TASK-195 P5~P7 — 실물 PC 와 함께. 후속 과제 = 제3자 알람 계약 매뉴얼(TASK-195). 한계 = Fleet 단독 재시작 때 `policy_json` 기본값(S0 ⑦과 같은 공백).

## #225 하베스트 이관분 (2026-09-27 · R1 — `project_state.md` 스트림 최근 3세션 = #225 · #224 · #223 유지 · 결정 최근 3 = #225 · #224 · #223 유지 · 핸드오프 = #225 · #224 · #223 유지 · append-only)

### 현재 작업 스트림 — #222 (원문 보존)

- **#222** — 오늘 업무일지 · 링크드인 요약(대화) · **디자인 회신 31 · 32 반입**(시안 여섯 바이트 일치 · 작은 시안은 세션 transcript 의 도구 결과에서 꺼내 `unwrap` · 256 KiB 넘는 `AppShell` 은 두 구간 이어 붙여 크기 대조 · 📥 = 다시 운반 자리에 노드도 됨 · 「관리자 이상」 = administrator + developer · 계약 `redirect` · `stale_after_ms` 받음) · 요청 29 · 30 + 🧭 둘 → archive `arc-69`~`arc-72` · **TASK-193 R7**(`8316d22f` · 원장 리스 한 행 · DB 시계 판정 · 쥔 쪽 단조 시계 가드 · `FLEET_HA=external` ⓪ 대기 = `/status` 만 · 리스 상실 = 종료 코드 3 · 정상 종료 = 즉시 놓기 · `fleet_host_switched`) · 드릴(kill → 4.5 s 승격 · 정상 종료 → 1.0 s · 가로챔 → 0.9 s 종료 · DB 정지 → 3.7 s 종료 · 대기는 DB 복귀 뒤에만) · **ADR-081**(#218 결정 기록 · ADR-077 개정). 〔함정〕 표 셀 안 백틱 코드의 `|` 도 셀을 가른다 · 원장 테이블 목록을 못박은 스키마 테스트.

### 최근 승인된 결정 — #222 (원문 보존)

**#222 (2026-09-26)**: **ADR-081 = #218 의 부팅 · 종료 · 이중화 결정 기록**(D1 · D2 · D3 · D5 · D6 · H1~H5 · W1~W4 · ADR-077 개정 — 이중화 구성은 리스를 잃으면 멈춤) · **R7 리스 모양 = 원장 만료 시각 행**(구현 선택 — 세션 잠금은 망 분리 때 DB 가 늦게 풀어 순서 보장이 없다) · 리스 상실 = 프로세스 종료(내장 브로커를 멈추는 API 가 없다) · 디자인 31 · 32 계약 둘 받음(`redirect` · `stale_after_ms` — 화면 구현과 함께) · 「관리자 이상」 = administrator + developer(시안 정정 청함).

### AI 핸드오프 메모 — #222 (원문 보존)

- **#222 (2026-09-26)** — 디자인 회신 31 · 32 반입(`d89f4997`) · TASK-193 R7(`8316d22f`) · ADR-081. 모두 커밋 · 푸시(`[skip ci]`). 다음 = **R8 이중화 드릴**(`fleet-backup` 도커 + 에이전트 — 대기 노드는 하위 축을 열지 않아 대기 중 설치의 `Alive` 판정이 비고, 리스 상실 종료(코드 3)가 에이전트 반복 죽음에 세어진다 · 둘 다 R8 에서 본다). `builtin` 은 R10 까지 기동을 거절한다. 드릴 스크립트 모양 = 두 프로세스를 `COMPUTERNAME` · 포트 · `REWIND_DIR` 만 갈라 띄우고 `/status` 는 HS256 토큰을 직접 서명(#222 세션 로그). 구현 몫 = 디자인 31 · 32 화면(계약 둘 포함).

## #226 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #226 마감 때 옮긴 #223 원문.

### 현재 작업 스트림 — #223

- **#223** — 리뷰 요청 셋(REQ-008 R7 리스 · REQ-009 에이전트 등록 · 시간 동기화 · REQ-010 TASK-169 조작) · **TASK-193 R8**(이름 `fleet-redundancy` = 역할이 아니라 쓰임새 · F1 `38f8ab5f` 대기 하위 축 · 대기 중 정지 = 코드 0 · F2 `a0f73e54` `respawn_exit_codes` ADR-048 Am.4 · G3 `f2862667` 에이전트 UDP 발견 소켓이 자식에 상속돼 에이전트 재기동 불가 → `socket2` · 드릴 `dc61c4be` 가상 주소 전달기 + 컨테이너 · 22/22). 〔함정〕 `cargo test --features serve` 가 `agent-serve.exe` 도 TLS 전용으로 덮는다(→ 드릴이 스스로 평문 빌드) · Git Bash 가 `taskkill /F` 를 경로로 바꾼다 · Docker Desktop 은 네트워크를 떼면 게시 포트 전달도 멈춘다 · 로그의 ANSI 색 코드가 문자열 판정을 깬다. 〔이어서〕 리뷰 기준점 = 요청서 `기준점` 칸(`6709e2ea` · REQ-011 · REQ-012) · **리뷰 001 실결함 넷**(R1 `64dbc051` 리스를 양쪽 단조 시계로 · R3 `463425fa` 시간 동기화 성공 = 동기화됨 + 지시한 원천 · R4 `f7b8d270` 예외 대기 조치 = outbox 한 트랜잭션 · 커밋 뒤 응답 · R2 `72f3e455` 소속 토큰 · TLS 에 클라이언트 CA 없으면 에이전트 기동 거절) · **R15** `d071256c`(대기는 마이그레이션 없이 · `ignore_missing` · `compat.min_reader` · `standby_incompatible` · 버전 전환 · 읽지 못한 주문 알람) · R8 드릴 재실행 22/22. 〔함정〕 Windows 에서 heredoc 으로 넘긴 파이썬 소스의 한글 · 엠대시가 stdin 인코딩에 깨져 치환 앵커가 어긋난다(→ 스크립트 파일) · 새 마이그레이션은 Solution 의 마이그레이션 개수 테스트 · 관제 원장 표 목록 테스트를 함께 고친다.

### AI 핸드오프 메모 — #223

- **#223 (2026-09-27)** — REQ-008 ~ 012 · TASK-193 R8 Done · 리뷰 001 실결함 넷(`64dbc051` · `463425fa` · `f7b8d270` · `72f3e455`) · R15 ◐(`d071256c`) · ADR-077 Am.1 · ADR-047 Am.2 개정 · ADR-081 D7 개정. 모두 커밋 · 푸시(`[skip ci]`). **다음 = TASK-193 R16 전환 알람**(`fleet_failover` — 되찾기가 끝난 시점 · 직전 · 새 호스트 · 공백 시간 · 되찾은 주문 · 예외 대기로 간 주문 · 같은 호스트도) → **R15 나머지**(읽지 못한 주문을 예외 대기에 세워 사람이 정리 · 미션 없는 예외 대기 항목이 필요) · R10 자동 전환. R15 의 K5 업데이트 순서 안내 = R9 배포 문서 · 짝 관리 화면 = R6 디자인 요청 · 「B 만 새 버전」 드릴 = R8 드릴 확장(새 마이그레이션을 가진 두 번째 빌드가 필요). 리뷰 클론 대기 = REQ-011(기준점 `6709e2ea`) · REQ-012(`72f3e455`). 드릴 = `python deploy/drills/r8_redundancy.py`.

## #227 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #227 에 옮긴 #224 원문.

### 핵심 필드 「상태」 칸 — #224 · #223 · #222 · #219 게이트

**#224(2026-09-27)**: fleet 533 · order-sim 66 · agent 147 · Solution 등록 · 발견 · 시간 역할 11(`PROBE_REQUIRE_DB=1`) · `probe-tls` 17 · fmt · clippy(fleet · agent · solution · order-sim · tls · host-interface) `-D warnings` · 워크스페이스 `cargo check --all-features` · tsc · eslint · vitest 379 · R8 드릴 23/23 / **#223(2026-09-27)**: fleet + agent 658 · agent 139(`PROBE_REQUIRE_DB=1`) · fmt · clippy fleet · agent `-D warnings` · R8 드릴 22/22(Windows + `fleet-redundancy` 컨테이너) / **#222(2026-09-26)**: fleet 519(`PROBE_REQUIRE_DB=1`) · clippy fleet `-D warnings` · tsc · eslint · vitest 379 · R7 드릴 둘(두 프로세스 · DB 정지) / **#219**: fmt · clippy `-D warnings` · fleet 494 · Solution 385(`PROBE_REQUIRE_DB=1`) · agent 123 · order-sim 66 · tsc · eslint · vitest 376 · e2e 134(L2 때) · `cargo deny` licenses · bans · sources ok · 로컬 스택 드릴(R4 · R12)

### 현재 작업 스트림 — #224

- **#224** — 리뷰 002(GPT-6 · REQ-011/012) 실결함 셋: R1 `cdd5bcc9`(승인 = 검사 → 트랜잭션 행 삽입 → 등록 → 토큰) · R2 `4c81c63e`(Master 「인증서에 역할 표시」 — `solution-client.crt` URI SAN `urn:probe:role:solution` · 에이전트는 mTLS 에서 그 인증서의 `Enroll` 만 · 로컬 `deploy/certs` 재발급) · R3 `31fe25d7`(대기 표면 · 하위 축 먼저 바인드) · **TASK-193 R16** `d8a6f2cd` · `8b9a6cb6`(`fleet_failover` · `Serving` 에 처음 닿을 때 · 공백은 박동 주기만큼 길 수 있다 · 드릴 3e') · **R15 K4** `3e9474ea`(`GET /orders/unreadable` · `POST /orders/{id}/settle-unreadable` · 사유 `unreadable_record` · proto 12) · 곁가지 `9a32f8d3`(셸이 뭉갠 문자열 줄 이음) · 디자인 요청 33 · REQ-013. 〔함정〕 heredoc · `python -c` 로 넘긴 소스의 `\` 가 바뀐다 → Write 로 스크립트 · raw 문자열은 백슬래시로 끝날 수 없다 · 대체 문자열에 앵커 끝 줄을 빠뜨리면 함수 머리가 사라진다(컴파일이 잡음).

### AI 핸드오프 메모 — #224

- **#224 (2026-09-27)** — 리뷰 002 처리(실결함 3 · 옛 코드 실패 확인 R1 · R2) · TASK-193 R16 Done · R15 K4 뒷부분 Done · 모두 커밋(`[skip ci]` · 푸시 전). **다음 = TASK-193 R10 자동 전환**(Solution 감시자 리스 · 하트비트 망 둘) 또는 R5 드릴 · R9 배포 문서(K5 업데이트 순서 포함). 리뷰 클론 대기 = REQ-013(기준점 `3e9474ea`). 디자인 회신 대기 = 33(읽지 못한 주문 자리). **로컬 `deploy/certs` 는 `solution-client.crt` 가 필요하다**(`probe-cert-issue --reissue`) — 없으면 로컬 스택이 기동을 멈춘다.

## #228 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #228 에 옮긴 #225 원문.

### 핵심 필드 「상태」 칸 — #225

**#225(2026-09-27)**: 뒤 조각(R11a · R10b-1) = Solution 단위 204 · 감시자 통합 2 · authz 전수 · fleet 감시자 2 · 원장 리스 7 · clippy(fleet + `test-support` · solution) `-D warnings` · R11a 드릴 16/16 / 앞 조각(R10a) = fleet 535 · Solution 395(`PROBE_REQUIRE_DB=1`) · probe-tls 14 · conduit · order-sim · fmt · clippy(fleet + `test-support` · solution · order-sim · tls · conduit) `-D warnings` · tsc -b · eslint · vitest(fleet 167) · R8 드릴 `--builtin` 30/30 · `external` 30/30 · 미푸시는 `[skip ci]` 로 푸시(10/1 리셋 뒤 첫 푸시는 마커 없이)

### 현재 작업 스트림 — #225

- **#225** — TASK-193 §19 R10 설계(실사: 방식 a 는 원장 리스가 이미 판정 · 주소는 모두 하나 · 리스 갱신이 별도 태스크라 멈춘 관제가 자리를 쥔다 · 방식 b 몫은 하나도 없다) → Master 「승인」 = R10a 지금 · R10b 는 R11 과 함께 · 주소 둘 규칙. **R10a** `cd75a3ea`(`LoopBeat` · 박동이 리스 절반 넘게 늦으면 `LoopStalled` → 종료 코드 4 · 루프가 닫히면 감시 밖 · `builtin` 수용) · `fdb27813`(`probe_tls::grpc::connect_first` · Solution · order-sim · 로봇 `CONDUIT_BROKER_ADDRS` · **콘솔 `VITE_FLEET_WS_URL` 목록 — 실사에서 빠졌던 네 번째 클라이언트**) · `d96b674d`(드릴 `--builtin` + 8단계 루프 멈춤 · fleet `test-support` 훅) · ADR-081 #225 개정(D8) · **방식 b** §20 · D9(Master 「권고대로」) · R11a `f2e561d1`(`r11_replication.py` 16/16) · R10b-1 `5fa752dc`(Solution 감시자 · 짝 표) · `2ce0dec2`(관제 `FLEET_HA_DB=replicated` · 승격 · `hold_lease` 일반화). 〔함정〕 `docker pause` 는 커널 소켓 버퍼가 WAL 을 받아 둔다(응답 전 쓰기가 살아남음 → 네트워크 떼기로 시험) · `wal_log_hints` 는 설정 파일에(`pg_rewind` 단독 모드 복구가 `-c` 를 안 읽음) · `wal_keep_size` · `--checkpoint=fast` · `AsyncFnMut` 퓨처는 `Send` 증명 불가 → `FnMut() -> Future` · 딱 100 줄이던 `main` 이 한 줄에 clippy `too_many_lines` · 드릴 파일 작업 사본 CRLF(속성 `eol=lf`)라 앵커 불일치 · `/status` 무거운 확인 칸은 R9 로 미룸.

### AI 핸드오프 메모 — #225

- **#225 (2026-09-27)** — TASK-193 R10a · R11a · R10b-1 Done(`cd75a3ea` · `fdb27813` · `d96b674d` · `f2e561d1` · `5fa752dc` · `2ce0dec2` · ADR-081 #225 개정 D8 · D9) · 거절 사유 `ExternalIdConflict`(`8c278264` · ADR-034 #225 개정) · 모두 커밋 · 푸시(`[skip ci]`). **다음 = 리뷰 003 처리부터**(`members/sage/reviews/review_2026-09-27_003.md` · GPT-6 · REQ-013 응답 — 읽지 못한 주문의 동시 수동 정리가 두 번 성공하는 결함 후보 등 · 지적마다 읽기 전용 검증 → 실결함은 테스트 먼저 실패 확인 → 처리 절) → **R10b-2**(관제 ↔ 관제 박동 — 대기도 ⓪ 에서 연다 · 주소 둘 · 활성은 감시자 · 상대 중 하나만 답해도 계속 · 대기는 활성 박동이 들리면 청하지 않음) → **R11b**(D-3 동기 목록 비우기 · 뒤처짐 보고 · 두 관제 + DB 둘 드릴 = `r11_replication.py` 환경 + R8 드릴) → R11c. 응답 못 받은 주문의 재전송은 ADR-077 원장이 이미 첫 수락 응답으로 답하고 있었다(R11a 기록의 「`DuplicateOrder` 거절」은 오기 · 정정) → 같은 번호 · 다른 내용의 거절 사유만 `ExternalIdConflict` 로 개정(ADR-034 #225 · proto `rejection_reason`). 드릴 = `python deploy/drills/r8_redundancy.py [--builtin]`(8단계 = 루프 멈춤 · `test-support` 빌드를 드릴이 스스로 한다). 리뷰 클론 대기 없음(REQ-013 보고서 도착 · 미처리). 디자인 회신 대기 = 33.

## #229 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #229 에 옮긴 #226 원문.

### 핵심 필드 「상태」 칸 — #226

**#226(2026-09-27)**: fleet 552(`PROBE_REQUIRE_DB=1`) · witness 5 · clippy fleet(`serve,test-support` · 기능 없음) · solution · agent `-D warnings` · fmt · tsc -b · 로케일 vitest · 드릴 `r10b_votes.py` 13/13 · `r11b_failover.py` 17/17

### 현재 작업 스트림 — #226

- **#226** — 디자인 반입 `bb9166fd`(요청 33 회신 · 32 권한 맞춤 · 🧭 코멘트 열셋 · 시안 열 개 바이트 일치) · 리뷰 003 처리(R1 `4d8c45d8` 읽지 못한 주문 이중 정리 · R2 `49509e76` 주석 · 곁가지 `610e1ab9` fleet 라이브러리가 `serve` 없이 안 빌드되던 것) · **TASK-193 R10b-2** `a6595005`(`FleetPairService` · 감시자 답이 권위 · 무응답이면 상대 표 · 대기는 마지막 박동이 「동기 아님」이면 청하지 않음 · ADR-081 D9 #226 개정) · 드릴 `2d1dba7b` `r10b_votes.py` 13/13 · REQ-014 · **TASK-193 R11b** `00e1072b`(`SyncGuard` — 붙은 대기가 없고 알렸으면 동기 목록을 비우고 흐르면 켬 · 승격 직후 마이그레이션 전 비움 · `fleet_standby_lost` · 갱신 안 DB 질의 시간 예산 = R10b-1 부터 있던 「DB 가 느리면 리스를 잃음」 결함) · 드릴 `e45bc67d` `r11b_failover.py` 17/17(B 가 4.6 s 에 승격 · 응답받은 쓰기 20/20) · REQ-015 · Master 「이중화 끝나면 `docs/manual/` 에 설명서」 → TASK-193 R17. 〔함정〕 드릴 DB 주소 `localhost` 는 Windows 에서 새 연결마다 약 2 s(`::1` 먼저) · `--all-features` 만 재면 기능 없는 빌드 깨짐이 가려진다 · `cargo run … > openapi.json` 이 실패하면 파일이 빈다.

### AI 핸드오프 메모 — #226

- **#226 (2026-09-27)** — 디자인 반입 `bb9166fd` · 리뷰 003 처리(`4d8c45d8` · `49509e76` · `610e1ab9`) · TASK-193 R10b-2(`a6595005` · 드릴 `2d1dba7b`) · R11b(`00e1072b` · 드릴 `e45bc67d`) · ADR-081 D9 #226 개정 · REQ-014(기준점 `2d1dba7b`) · REQ-015(`e45bc67d`). 모두 커밋 · 푸시(`[skip ci]`). **다음 = R11c**(옛 주 DB 복귀 — 에이전트가 `pg_rewind` → 안 되면 base backup · 버린 범위 기록 · 알람 · 게이트 = 전환 전후 `seq` 연속 · 유실 0 · 드릴 = `r11b_failover.py` 뒤에 이어 붙임) → **B90 설계**(관제 짝 여럿: Solution `FLEET_GRPC_URL` · 콘솔 `VITE_FLEET_WS_URL` 이 서버 전역 하나 → 솔루션 · 짝 · 주소를 Solution 원장 관계로 — 실사 후 제안, R9 전에) → R9 배포 문서 → **R17 `docs/manual/` 이중화 설명서**(Master #226). 드릴 = `python deploy/drills/r10b_votes.py` · `python deploy/drills/r11b_failover.py`(DB URL 은 `127.0.0.1` — `localhost` 는 Windows 에서 새 연결마다 2 s). 리뷰 클론 대기 = REQ-014 · REQ-015. 디자인 회신 대기 없음 · 구현 몫 = 31 · 32 · 33 · 🧭 열셋.

## #230 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #230 에 옮긴 #227 원문.

### 핵심 필드 「상태」 칸 — #227

**#227(2026-09-27)**: B90 = Solution 전 스위트 429(`PROBE_REQUIRE_DB=1` · 90 s) · 규칙 15 · 가짜 관제 둘 라우팅 1(변이 확인) · fleet clippy · 인계 테스트 · fmt · tsc(생성 타입) — e2e · r10b/r11b 드릴은 재실행 안 함 / 리뷰 004 처리 = Solution 전 스위트(`PROBE_REQUIRE_DB=1`) · fleet lib 422 · `witness` 7 · `lease` 5 / R11c = fleet 전 스위트 554 · agent 158(`serve,insecure-plaintext`) · Solution 412(서브에이전트 · 99 s) · fmt · clippy 워크스페이스(기능 없음 · `--all-features`) `-D warnings` · tsc · eslint · vitest 381 · 드릴 `r11c_rejoin.py` 30/30

### 현재 작업 스트림 — #227

- **#227** — 리뷰 004(GPT-6 · REQ-014) 실결함 셋: R1 `eb18ea34`(짝의 리스 길이 불일치 — 감시자 재시작 없이도 짧은 길이의 대기가 활성이 버티는 동안 청할 수 있었다 · 박동이 길이를 싣고 감시자는 `0088` 에 보유자 길이 · 다른 길이의 다른 호스트엔 끊긴 리스를 안 줌) · R2 `11ee55f8`(클라이언트 CA 없는 TLS 에선 감시자를 열지 않음) · R3 `d608f03b`(주석 흔적 27줄) · **TASK-193 R11c** 설계 C1~C6(Master 「승인」) → `f5501589` 에이전트 상태 파일 원자적 쓰기(Master 「sqlite?」 질문에서 발견) · `83a082a4` 에이전트 복귀(`SetDatabaseRole` · `dbrole` · `dbwatch`) · `3c90edb8` 관제 `0007_db_rejoins` · `fleet_db_rejoined` · `453d9fc2` Solution `0089` · `PUT /fleet-pairs/{id}/databases`(서브에이전트) · 드릴 `b066fdc2` 30/30 · REQ-016 · **B90**(실사 · 설계 · Master 방향 → ADR-082 · M3 `68d10051` · M1 `8f680b9b`(서브에이전트 + 「키 빠지면 유지」 수정 · 짝 칸 main/backup — Master) · `01faa04b` 라이브 관제 변경 · M2 `c43dabd9` · 결함 `5261cf67` 빈 명단 `InitFleet`) · 디자인 요청 34. 〔함정〕 `docker stop` 기본 SIGTERM 은 PostgreSQL 의 smart 종료라 사라진 대기를 기다리는 세션이 끝나기를 기다린다 → `--signal SIGINT` · Bash 에서 `cat > 파일` 뒤 heredoc 을 다른 명령에 주면 `cat` 이 멈춘다 · 부분 스테이징 blob 은 `sys.stdout.buffer` 로(텍스트 출력은 CRLF).

### AI 핸드오프 메모 — #227

- **#227 (2026-09-27)** — 리뷰 004 처리(`eb18ea34` · `11ee55f8` · `d608f03b`) · TASK-193 R11c Done(`f5501589` · `83a082a4` · `3c90edb8` · `453d9fc2` · 드릴 `b066fdc2`) · REQ-016(기준점 `b066fdc2`) · **B90 = ADR-082**(솔루션이 관제 설치본을 고르고 이중화를 켜면 백업 + 메인 · 짝 기록은 설치본 둘의 것 한 벌 · 한 관제에 Running 하나) M3 `68d10051` · M1 `8f680b9b` · `01faa04b` · M2 `c43dabd9` · 결함 `5261cf67` · 디자인 요청 34. 모두 커밋 · 푸시(`[skip ci]`). **다음 = B90 M4 콘솔**(요청 34 회신 반입 뒤 — 솔루션 다이얼로그 관제 · 이중화 · 메인 · 층 전환 · `generated.ts` 에 새 칸 있음) · **M5 드릴**(관제 둘 · 솔루션 둘 · `r10b_votes.py` · `r11b_failover.py` 는 짝 칸 이름만 바꿨고 재실행 안 함) · **e2e 재확인**(로봇 없는 솔루션도 이제 `InitFleet` 을 보냄) → R9 → R17. 테스트 DB 는 옛 0090 체크섬 때문에 다시 만들었다(개발 DB 는 89 까지 — 새 0090 이 짝 칸 이름을 바꾼다). 리뷰 클론 대기 = REQ-015 · REQ-016(B90 코드는 REQ-017 로 보낼 것). 디자인 회신 대기 = 34.

## #231 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #231 에 옮긴 #228 원문.

### 핵심 필드 「상태」 칸 — #228

**#228(2026-09-27)**: 리뷰 005 = fleet 전 스위트 557 · agent 전 스위트(`PROBE_REQUIRE_DB=1`) · clippy(fleet `serve,test-support` · 기능 없음 · agent 둘) `-D warnings` · 변이 5 · 드릴 `r11c_rejoin.py` 30/30 / B90 M4 = Solution 전 스위트 434(`PROBE_REQUIRE_DB=1`) · fleet 557 · clippy · fmt · tsc · eslint · vitest 408 · e2e 전체 142 통과 / 1 skip(기록된 환경 = `FLEET_GRPC_URL` 없음 · 실 관제 없음) · 층 → 라이브 개명 뒤 tsc · eslint · vitest 재실행(e2e 는 개명 전)

### 현재 작업 스트림 — #228

- **#228** — 리뷰 005(GPT-6 · REQ-015/016) 실결함 5: R1 치명(에이전트가 타임라인만으로 활성 DB 를 되감을 수 있었다 → 관제가 리스로 승격한 타임라인을 `0008 db_promotions` 에 쓰고 에이전트는 그 행이 있을 때만 되감음 · 없으면 「설명 없는 승격」 기록) · R2(승격 직후 목록 비우기 실패 = 리스 놓고 종료) · R3(기록 재시도) · R4(알람 올린 뒤 표시) · R5(보호 = 동기 대기를 읽은 뒤) `80b58046` · ADR-081 D9 #228 · 드릴 30/30. 디자인 반입 `646a53a0`(Master 「다시 확인」 → 첫 반입 직후 34 회신이 올라와 있었다). **B90 M4** 서버 `26de0446` · `fef94178` · `17b40917` · 화면 `5efd0692`(주 세션 = 솔루션 · 설치본 / 분석 에이전트 = 관제 화면). 곁가지 `4f3de295` · `63a998f8`(등록이 행 주소에서 답한 아무 에이전트나 묶었다 — 테스트 둘이 결함을 정상으로 굳혀 둠) · `81355b2d`(승격이 시뮬레이터를 풀지 않음). Master 결정 `796ab2bb` = 솔루션은 배경 하나 · 크로스맵 임무는 솔루션 사이(B28 이 실행 경로) · 배경 ≠ 층(화면 「층」 → 「라이브」). 〔함정〕 e2e 에 `FLEET_GRPC_URL` 을 넣으면 G2 가 관제 모니터 스펙의 두 번째 라이브 시작을 거절(스펙이 시작 응답을 안 봐 60 s 타임아웃으로만 드러남) · 관제 모니터 스펙은 실 관제(8081) 없이 · MUI select 의 접근 이름엔 표시 값이 붙는다 · 256 KiB 넘는 시안 두 구간 이음매에 줄바꿈 더하면 1 B 초과.

### AI 핸드오프 메모 — #228

- **#228 (2026-09-27)** — 리뷰 005 처리(실결함 5 · `80b58046` · 드릴 30/30) · 디자인 반입(34 회신 · 🧭 둘 · `646a53a0`) · B90 M4 Done(서버 `26de0446` · `fef94178` · `17b40917` · 화면 `5efd0692`) · 곁가지 실결함 `4f3de295` · `81355b2d` · ADR-082 D8(`796ab2bb`). 모두 커밋 · 푸시(`[skip ci]`). **Master 원칙(#228 마감 뒤) = 에이전트는 수행만 · 판단은 Solution** — R11c 는 에이전트가 두 DB 를 읽고 옛 주 DB 를 스스로 판정 · 되감기 · 원장 기록까지 한다(#227 C1 · 리뷰 005 R1 수정이 판단을 더 키움) → **감시자(Solution)가 판정하고 에이전트에 되감기 명령 · 에이전트는 수행 + 결과 보고 · 기록 · 알람은 Solution** 으로 옮기는 설계(ADR-081 D9 개정 · `db_promotions` 불필요 가능성 · 복귀는 급하지 않아 Solution 을 기다려도 됨)를 §22 와 함께 올린다. **다음 = §22 라이브 전환 · 관제 인계 설계를 그림(Mermaid)과 함께 올리고 Master 결정 받기**(권고: 새 라이브는 같은 배경의 밀려나는 라이브의 관제 설치본을 물려받음 · 복제는 관제를 안 물려받음(#197 시뮬레이터 선례) · 첫 라이브는 게이트에서 관제 확인 + 다른 배경 라이브가 쥔 관제면 막기 · 전환은 지금처럼 멈춤 전환) → **관제 모니터 e2e 스펙 G2 정합**(`seedLiveSolution` 이 시작 응답을 확인하고 자기 관제 설치본(`console_url` = 가로채는 `ws://127.0.0.1:8081/ws`)을 가진다 → `FLEET_GRPC_URL` 있고 없고 둘 다 통과) · 관제 화면 코드 주석의 「floor」 낱말 → 라이브(식별자 · 화면 문구는 #228 에 고침) → M5 드릴 → R9 → R17. e2e 기동 = 메모리 기록대로(`FLEET_GRPC_URL` 없음 · 실 관제 없이). 리뷰 요청 REQ-017(기준점 `b066fdc2` → `796ab2bb`) 보냄 · 디자인 회신 대기 없음 · 구현 몫 = 31 · 32 · 33 · 🧭 열셋 · 🧭 가상 주문.

## #232 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #232 에 옮긴 #229 원문.

### 핵심 필드 「상태」 칸 — #229

**#229(2026-09-28)**: TASK-197 A0 = 에이전트 전 스위트 160 · `exec_file` 4(변이 둘 — 해시 대조 · 트리 종료) / A1 = Solution 전 스위트 450(`PROBE_REQUIRE_DB=1` · 테스트 DB 재생성 — 0091 체크섬) · fleet 563(`PROBE_REQUIRE_DB=1`) · `fleet_rejoin` 3(변이 둘 — 리뷰 R1 · R4) · clippy 워크스페이스(기능 없음 · `--all-features`) `-D warnings` · fmt · tsc · eslint

### 현재 작업 스트림 — #229

- **#229** — 브리핑(리뷰 2026-09-28 반입 · `target/` 92 GB) → **Master 원칙**(에이전트 = MCP 처럼 자기 일만 · 수정할 일이 거의 없게) · 감사(분석 에이전트: 관리 SW 축은 이미 도구 모양 · 판단과 결합은 시간 · DB 에 · `DatabaseControl` 임의 argv 실행 · `Rollback` 호출자 없음 · 크래시 루프 자동 되돌림) · Master 개정 = 선언 동작 대신 **표준 동작**(파일 받기 · 보내기 · 설치본 수명 · 지정 파일 실행 + 회신 · 스케줄 · 관리 SW 실행) · 개념 설계 · 발명신고서 대조(「능동형 OTA 자율 판단」 = 관리 SW 에 묻고 기다리는 흐름 — Master 해설 · 구현엔 「기다림」 공백 → I-w) · **ADR-083** `02db1c2b` · §22 설계 → 승인 `ba0749bb`(ADR-082 D9 · L1~L11) · **A0** `a251d1ca` · **A1** `161ea173` · `e7aaa26a` · 리뷰 처리 `6dbe072f` · REQ-018 `77d1e391`. 〔함정〕 Windows 에서 파이썬 `write_text` 는 LF 를 CRLF 로 바꾼다(`write_bytes` 로) · 셸 heredoc 안의 파이썬 소스는 `\` 가 꼬인다(스크립트 파일로) · 이미 적용한 마이그레이션을 고치면 테스트 DB 를 다시 만든다 · 셸 명령 안전 검사가 한동안 판정을 못 내면 셸 없는 작업으로 잇는다 · `Result<_, tonic::Status>` 반환은 clippy `result_large_err`.

### AI 핸드오프 메모 — #229

- **#229 (2026-09-28)** — ADR-083(에이전트는 표준 동작만 가진 도구 · `02db1c2b`) · ADR-048 Am.5 · ADR-080 · ADR-081 D9 #229 개정 · ADR-082 D9(§22 승인 `ba0749bb`) · TASK-197 A0 `a251d1ca` · A1 `161ea173` · `e7aaa26a` · 리뷰 2026-09-28 처리 `6dbe072f` · REQ-018 `77d1e391`. 커밋 후 세션 끝에 한 번 푸시(`[skip ci]`). **다음 = 드릴 `r11c_rejoin.py` 개편**: 지금 드릴은 Solution `PUT /fleet-pairs/{id}/databases` 에 `control`(docker 명령)을 실어 에이전트 `SetDatabaseRole` 로 보내던 옛 경로 — 이제 ① 관제를 에이전트가 **서명 릴리즈로 설치**해야(`probe-manifest.json` · 서명 · 스테이징 · 포인터) `Exec` 가 파일을 대조하고 ② DB 명령은 관제 설치본의 개체값 `FLEET_DB_STOP` · `START` · `REWIND` · `BASEBACKUP`(JSON 배열) · `FLEET_DB_DATA_DIR` 으로 ③ 감시자가 판정하려면 옛 주 관제가 대기로 떠서 `ReportDatabase` 를 보내야 한다(에이전트 재기동 경로) ④ 알람은 활성 관제가 리스 응답 알림으로 올린다. 새 표 `fleet_pair_events`(Solution) · 짝 `lease_db`. 드릴 전 agent-serve · fleet-serve 는 평문 빌드로(메모리 함정). 그 뒤 §22 구현(N1~N4 · 콘솔).

## #233 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #233 에 옮긴 #230 원문과, 최근 승인된 결정의 #224 · #223 원문.

### 핵심 필드 「상태」 칸 — #230

**#230(2026-09-28)**: 드릴 `r11c_rejoin.py` **34/34**(새 경로 — 에이전트 서명 설치본 · 감시자 판정 · `Exec` · 실 DB 되감기 12,136 B) · `r11b_failover.py` 17/17 · agent 전 스위트 161(`serve,insecure-plaintext`) · `install_phase` 8(개체값 유지 — 옛 코드에서 실패 확인) · clippy agent `-D warnings` · fmt

### 현재 작업 스트림 — #230

- **#230** — TASK-197 A1 마지막 게이트: 새 경로 실사(감시자 → 설치본 행 → 에이전트 `Exec` · 환경 = 관리 항목 개체값 · Solution 설치 경로는 개체값을 보내지 않음 · 에이전트는 재기동 때 관리 항목을 띄우지 않음) → 곁가지 결함 `575974c7`(Solution 업데이트마다 첫 설치의 개체값이 지워짐 → 빈 값 = 유지) → 드릴 개편 `fb1f10dc`(R11b 훅 · 관제 A = 에이전트 서명 설치본 · 짝은 두 설치본을 함께 · 복귀 = Solution `Start`) → **34/34** · R11b 17/17.

### AI 핸드오프 메모 — #230

- **#230 (2026-09-28)** — TASK-197 A1 Done: 곁가지 결함 `575974c7`(업데이트가 개체값을 지움) · 드릴 `fb1f10dc`(`r11c_rejoin.py` 34/34 · `r11b_failover.py` 훅). 커밋 후 세션 끝에 한 번 푸시(`[skip ci]`). **다음 = TASK-193 §22 구현**(N1~N4 · 콘솔 · 리뷰 R2 · R3) → e2e G2 정합 → M5 드릴 → R9 → R17. 드릴 = `python deploy/drills/r11c_rejoin.py`(데이터 계층 · 로컬 스택 없음 · 새 경로의 `fleet-serve.exe` 라 방화벽 창이 뜰 수 있다) — 에이전트 설치본 경로가 필요하면 이 드릴의 `set_up_host_a` 가 선례. 리뷰 대기 = REQ-018.

### 최근 승인된 결정 — #224 · #223

**#224 (2026-09-27)**: **리뷰 002 R2 = 인증서에 역할 표시**(Master — Solution 전용 클라이언트 인증서 · 에이전트 등록은 그 인증서에서만 · ADR-047 Am.2 개정 · 서비스별 신원 전체는 ADR-058) · 전환 알람 시점 = 되찾기 창이 닫혀 서비스에 처음 들어갈 때(구현 선택 · H6 의 「되찾기가 끝난 뒤」) · 읽지 못한 주문 정리 = 예외 대기 정리 규칙 그대로(전달 = 완료 · 그 밖 = 실패 `unreadable_record`).

**#223 (2026-09-27)**: **ADR-048 Am.4 = 매니페스트 선택 칸 `respawn_exit_codes`**(Master 승인 — 이 코드로 끝나면 재기동 옵션이 켜져 있을 때 1 s 뒤 다시 띄우고 반복 죽음에 세지 않음 · 0 거절 · systemd `RestartForceExitStatus=` 선례) · 이중화 짝의 컨테이너 이름 = `fleet-redundancy`(Master 가 둘 중 고르라 함 — 역할은 전환마다 바뀐다) · **SW 오류 때 활성 자리 = 경쟁에 맡김**(같은 호스트 우선을 강제하지 않음 · Master 「권고대로」). · **리뷰 기준점 = 주 세션이 요청서 `기준점` 칸으로**(PROP-006 개정 · `review.py finish --advance <커밋>`) · **H6 전환 알람 `fleet_failover`**(되찾기 끝난 뒤 · 같은 호스트도 · R16) · **버전이 다른 짝 = 묶어서 관리 · 버전 차이는 「업그레이드 중」으로만 · 호환 창 밖은 오류**(동기화는 막지 않는다 — 막으면 되돌아갈 때 주문을 잃는다 · ADR-077 **Am.1**) · **리뷰 R2 = 소속 토큰**(ADR-047 Am.2 개정) · 리스 판정 = 양쪽 단조 시계(ADR-081 D7 개정 · 구현 선택).

## #234 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #234 에 옮긴 #231 원문과, 최근 승인된 결정의 #225 원문.

### 핵심 필드 「상태」 칸 — #231

**#231(2026-09-28)**: Solution 450 · 에이전트 163(`serve,insecure-plaintext`) · 관제 564(`PROBE_REQUIRE_DB=1` · `--no-fail-fast`) · vitest 410 · tsc · eslint · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · fmt · 새 테스트 모두 옛 코드 실패 확인 · 변이 11

### 한 줄 상태 — #231

#231(2026-09-28): TASK-193 §22 N1~N4 Done — 라이브 관제는 배경의 것 · 인계 = 설치본 id · 디자인 요청 35 · TASK-198 등록 · PROP-008 기각.

### 현재 작업 스트림 — #231

- **#231** — §22 N1~N4: 실사에서 은퇴 행이 짝 규칙을 막는 구멍 발견 · L7 설계 충돌(개체값 통째 교체 #230) → Master 논의(설정 파일 · 패치 · SLAM 맵 중계 · 반사판 일괄 · 로그 수집 → **TASK-198**) → Master 「PC 이름은 바뀜 — 설치본 UUID」 → `Configure` 로 id · 헬스 보고로 어긋남 재전송 · 관제 `PROBE_SW_INSTANCE_ID` → 인계. 디자인 요청 35 · Sage PROP-008(리뷰 전용 DB 티어) 기각 → 대안 = 보고서에 재현 테스트 초안(리뷰 계약 · PROP-006 D5).

### AI 핸드오프 메모 — #231

- **#231 (2026-09-28)** — 커밋 `841b38b8`(N1 · 0092) · `b2c9de8c`(N2) · `a18eca44`(L8 · 0093) · `7dea5dd6`(테스트 정리 `ILIKE`) · `d2affa41`(L7 — proto 칸 셋 · 에이전트 · Solution · 관제) · `74f38be9`(N4) · 기록 커밋 · `401b62dc`/`f64565cb`(PROP-008 반입 · 기각). 모두 푸시(`[skip ci]`). **남은 위험(기록)**: 이중화 짝 · 감시자 구성원은 아직 PC 이름으로 가린다 — 설치본 id 로 옮길지 R9 · M5 전에 판단(TASK-193 §22 진행). 에이전트 `Configure.sw_instance_id` 는 옛 에이전트에 매 프레임 「없음」으로 보여 1분 간격으로 재전송된다(의도). 리뷰 클론 계약(`REVIEWER.md` · `AGENTS.override.md`, git 제외)에 「DB · 순서가 얽힌 지적 = 재현 테스트 초안」 추가.

### 최근 승인된 결정 — #225

**#225 (2026-09-27)** (끝): **거절 사유 `ExternalIdConflict`**(Master 승인) — 같은 `external_id` 에 같은 내용 = 첫 수락 응답(ADR-077 원장이 이미 그렇게 판정) · 다른 내용 = `ExternalIdConflict`(`DuplicateOrder` 는 더 보내지 않고 proto 번호 · 저장 별칭만 남김) → ADR-034 #225 개정.

**#225 (2026-09-27)** (뒤): **방식 b = §20 권고대로**(Master) — 표는 관제 프로세스가 쥔다(W1 개정) · 옛 주 DB 복귀는 에이전트 자동 · 짝 = Solution 원장 표 + API · 순서 = R11a 드릴 환경부터 → ADR-081 **D9**. 감시자 판정 세부(구현 선택): 끊긴 리스는 직전 보유 호스트 또는 동기로 보고된 대기 호스트만 · 감시자 재시작 뒤에는 자기 시작부터 리스 길이를 센다 · 보유 중 짝 삭제 409.

**#225 (2026-09-27)** (앞): **R10 분할**(Master 「승인」 — R10a = 방식 a 의 `builtin`: 주소 둘 · 멈춤 울타리 / R10b = 감시자 리스 · 다수결 · 짝 모델은 R11 과 함께) · **활성 찾기 = 주소 둘 규칙**(새 활성이 자기 주소를 알리는 방식 대신 · 로봇과 같은 규칙 · 새 상태 없음) · 멈춘 관제 = 종료 코드 4(구현 선택 — 반복 죽음에 셈) · `/status` 무거운 확인 칸은 R9 로 미룸(구현 선택) → ADR-081 #225 개정.

## #235 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #235 에 옮긴 #232 원문과, 최근 승인된 결정의 #229 원문.

### 핵심 필드 「상태」 칸 — #232

**#232(2026-09-29)**: 관제 573(`PROBE_REQUIRE_DB=1` · `--no-fail-fast`) · Solution 453 · 에이전트 168(`serve,insecure-plaintext`) · vitest 410 · tsc · eslint · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · fmt · 새 테스트 모두 옛 코드 실패 확인 · 변이 18(리뷰 002 처리 6 · 후손 옵션 2 · 관문 1 · 취소 2 · 재접속 대조 7) · 드릴 `r11c_rejoin.py` 34/34 두 번(`--from` 경로 · 관문 뒤) · `cargo deny` 통과(`process-wrap` 추가)

### 한 줄 상태 — #232

#232(2026-09-29): 리뷰 2026-09-28 002 처리(실결함 4 · 부분 1 — 한 버전 전 관제의 원장 표 되살림 · 끊긴 복귀 재개 · 위조 보고로 DB 를 되감지 못하게 · 설치 경합 · 출력 유예) · `Exec` 후손 옵션(Master) · 디자인 회신 35 반입 · **로봇 명령과 취소도 원장에 적은 뒤에(ADR-077 Am.2)** · **재접속 「다를 때」 가지(ADR-051 Am.2)** · ADR 빈 가지 감사(영향 높음 19) → TASK-199(H3 + B79 당김) · REQ-019.

### 현재 작업 스트림 — #232

- **#232** — 브리핑(리뷰 002 미처리 · 디자인 회신 35 도착 · `target/` 107 GiB — `du64` 로 7 초) → 디자인 반입 `9e8f319a` · 리뷰 002 검증(분석 에이전트 둘) → R4 · R5 `e60ccfa7` · R1 `ea44c205`(`0010` · `build.rs` — 새 마이그레이션이 빌드에 안 들어가던 함정) · R2 · R3 `b64a03b4`(갱신마다 짝 단위 재개 · 보유 호스트 가드 · `db-rejoin --from`) · 처리 `51be6e45` · Master 「R5 는 Exec 옵션으로」 `5a758aa1`(`process-wrap`) · Master R3 설명 두 번 → 「버려지는 조각」 논의에서 **로봇 명령이 커밋 전에 나감** 발견 → Master (가) · 「번호 계약 · 접속 동기화는 이미 적었다」 · **「야그니야그니 하면서 그때그때 안만들어서」** → 조각 셋 `2d2cbfea` · `80b8fb79` · `6f762c21` · ADR 감사(79건 × 2) · ADR-077 Am.2 · ADR-051 Am.2 `46382cdf` · REQ-019 · TASK-199. 〔함정〕 heredoc 8 KB+ 파싱 실패 · `sqlx::migrate!` 새 파일 · `SERIAL` 잠금 없는 재시작 테스트 · 헬퍼 `--nocapture` 없으면 pid 줄이 삼켜짐 · 트레이트 async 에서 `&self` await = `Sync` 요구 · mutate 명세에 `--features serve` 빠지면 0건 실행(도구가 이제 「깨짐」).

### AI 핸드오프 메모 — #232

- **#232 (2026-09-29)** — 코드 커밋 `e60ccfa7` · `ea44c205` · `b64a03b4` · `5a758aa1` · `2d2cbfea` · `80b8fb79` · `6f762c21` · 기록 `9e8f319a` · `c549775e` · `51be6e45` · `46382cdf` · `5be4edb4` · 마감 커밋. 세션 끝에 한 번 푸시(`[skip ci]` — 10/1 리셋 뒤 첫 푸시는 마커 없이 태우고 `.github/` 미검증 변경 · 이번 `Cargo.lock`(`process-wrap`) · Windows Job Object 를 세 OS 로 확인). **남은 위험(기록)**: 관문의 250 ms 대기는 원장이 멈추면 틱마다 걸린다(틱이 초당 ~3 번으로 느려짐 — 교통 인터럽트는 관문 앞이라 늦지 않지만 다음 틱이 늦다) · 원장 장애 알람 없음(S4) · 재접속 대조는 stub 이 실행 중 작업을 보고하지 않아 단위 테스트로만 검증 · conduit 자동 취소는 B79 전까지 알람으로 넘어감. 디자인 캔버스에 「실행 모드」 걷기가 남음.

### 최근 승인된 결정 — #229

**#229 (2026-09-28)**: **ADR-083 에이전트는 표준 동작만 가진 도구**(Master 「MCP 처럼 자기 할 일만 · SW 업데이터처럼 수정할 일이 거의 없게」 · 「상세 동작 지정보다 표준화 — 타사 SW 도 같은 동작으로」 · 「승인」) — 표준 동작 여섯 · 실행은 서명된 패키지 안 파일만 · 판단은 Solution · 설치 뒤 크래시 루프 되돌림 = Solution · 안전해질 때까지 기다리는 설치 · DB 복귀 · 시간은 패키지로 · rpc 추가 = ADR. **ADR-082 D9 라이브 관제는 배경의 것**(Master 「승인」 · 「시뮬레이션 관제라는 말은 쓰지 않는다 · 라이브 = 실물 로봇 · 화면에서 확실히 가른다 · 승격은 시뮬레이션 설정을 떼고 패키징」 · L10 「라이브 복제 이유가 거기 있으니까」 시나리오는 복제 때 따라감).

## #236 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #236 에 옮긴 #233 원문.

### 핵심 필드 「상태」 칸 — #233

**#233(2026-09-30)**: conduit 21(격리 넷은 기능을 켜기 전 실패 확인) · probe-tls 20 · 관제 573 · Solution 453 · 에이전트 168 · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · 허브 변이 3 · `cargo deny` · 문서 빌드 · 로컬 스택 `-Conduit` mTLS 실물(로봇 자기 인증서 = 작업 할당 왕복 · 공용 인증서 = 거절)

### 한 줄 상태 — #233

#233(2026-09-30): RSK-015 해소 = TASK-200 Done — conduit 브로커가 로봇을 제 토픽 안에 둔다(로봇마다 인증서 · rumqttd `validate-tenant-prefix` · 관제는 프로세스 안 링크 · ADR-053 Am.1) · 교통(TASK-134 · 135)은 Master 「리스크가 아니라 관제 정책 · 마일스톤 후보」로 보류 · VDA5050 = 3.0 이상만 · rumqttd 는 고치지 않음 · 타사 로봇은 로봇 곁 중계 쪽으로 고민 · `target/` 경고선 60 GB · REQ-020.

### 현재 작업 스트림 — #233

- **#233** — 브리핑 → Master 「RSK-013 · RSK-015 부터」 → 두 리스크 실사 · 설계 초안 `7d98fa9a` → Master: 교통은 정책 논의(MS 후보)라 보류 `8e9d3fdc` · RSK-015 세 결정의 성격(로봇별 인증서 · 호환 없음 = 보안 필수 / 관제 자리 = 방법의 귀결) · 「주어를 넣어 다시」(브로커는 이미 `fleet-serve` 안 · 바뀌는 것은 어댑터가 자기 포트로 돌아 들어가던 길) · VDA5050 대조(표준 권장 토픽은 접두 없이는 거절 · 실험 11~14) · OPC UA 가정(지장 없음) `b31c5253` → 「구현 끝내고 조금 더 논의」 → K1 `016af403` · K2 `dbdb0edb` · K3 `93f38b6d` · 기록 → 뒷논의: 타사 VDA5050 로봇에 예외를 두면 격리가 무너짐 · 내용에 신원을 담는 방식은 서지 않음(증명 칸 없음 · 받는 쪽은 보낸 쪽을 모름) · Master 「예전에 url 에 관제 구분을 넣자고 했다」 → #006 `probe/v3/{fleetId}/{serial}/{topic}` 확인(계약을 놓치고 표준 권장형으로 분석했다) → `probe/v3/` · 일련번호 자리 불필요 · VDA5050 3.0 이상만 · rumqttd 패치 안 함 · 「중계 쪽으로 고민」. `target/` 60 GB · `cargo clean` `c77cb4aa`. 〔함정〕 rumqttd: TLS 파일을 연결마다 읽음 · 재구독은 retained 를 안 줌 · 버퍼 찬 링크는 `ready()` 까지 멈춤(인사이트 63) · 큰 heredoc 은 또 파싱 실패 → 스크립트 파일 · 스크래치패드 `rm -rf` 는 거절됨.

### AI 핸드오프 메모 — #233

- **#233 (2026-09-30)** — 코드 `016af403`(발급기) · `dbdb0edb`(토픽 · 허브 · 브로커 기능 · 관제 배선) · `93f38b6d`(스택 · 안내서) · `c77cb4aa`(`target/` 기준) · 기록 커밋 열. 세션 끝에 한 번 푸시(`[skip ci]` — 10/1 리셋 뒤 첫 푸시는 마커 없이 태워 #232 의 `.github/` 미검증 변경과 함께 이번 `Cargo.lock`(conduit 크레이트의 자기 dev-의존 한 줄) · rumqttd `validate-tenant-prefix` 를 세 OS 로 확인한다). **남은 위험(기록)**: 평문 빌드는 아무도 가두지 않음 · 위반은 로그뿐(알람 아님) · 접두 못 붙이는 타사 VDA5050 로봇 · 기동 때마다 관제 자신의 준비 확인 접속이 브로커 로그에 `Tls accept error … handshake eof` 한 줄을 남긴다(전부터 있던 것) · 로컬 `deploy/certs` 에 시연 로봇 인증서 `robot-1111….crt` 를 더했다(git 제외 자리).

### 최근 승인된 결정 — #233

**#233 (2026-09-30)**: **ADR-053 Amendment 1 — 브로커는 로봇을 제 토픽 안에 둔다**(Master 「구현 끝내고 조금 더 논의」 — 로봇마다 인증서 · 관제는 프로세스 안 링크 · 호환 기간 없음 · RSK-015 Closed) · **교통(TASK-134 · 135)은 리스크가 아니라 관제 정책 — 마일스톤 후보 · 일정 확인 뒤 재논의**(Master) · **VDA5050 은 3.0 이상만 지원**(Master 「확실하게 이야기하는 건」) · **rumqttd 는 고치지 않는다 · 가능한 있는 그대로 쓴다 · 보안 예외 없음**(Master) · **타사 VDA5050 로봇은 로봇 곁 중계 쪽으로 고민**(Master 마감) · VDA5050 토픽에서 `probe/v3/` 와 일련번호 자리는 불필요(Master — 기본형 `/tenants/{로봇}/{topic}` · 계약 개정은 TASK-142) · `target/` 경고선 60 GB · `cargo clean`(Master).

## #237 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #237 에 옮긴 #234 원문.

### 핵심 필드 「상태」 칸 — #234

**#234(2026-09-30)**: 관제 579(`PROBE_REQUIRE_DB=1` · `--features serve` · `--no-fail-fast`) · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · 관제 문서 빌드 `-D warnings` · 새 테스트 R1 · R3 옛 코드 실패 확인 · 변이 9 모두 잡힘

### 한 줄 상태 — #234

#234(2026-09-30): 리뷰 2026-09-30 001(REQ-019 회신) 실결함 3 처리 — 복원이 미처리 취소 · 최근 끝난 작업을 두 경로 모두 가져온다 · 취소는 그 주문을 받아들일 때까지 기다린다 · 명령 관문은 밀린 원장을 한 번만 기다린다(ADR-077 Am.2 보강) · 디자인 회신 35 의 💬 답 판 반입 · REQ-021. 세션 도중 리뷰 좌석이 보고서 반입 커밋을 되돌렸다가 Master 지시로 되살렸다(`dbd21e03` → `a83004d0` · 보고서 바이트 동일).

### 현재 작업 스트림 — #234

- **#234** — 요청 「진행현황 · 리뷰 처리 · 디자인 동기화」 → 디자인 반입 `3ba636c5`(`SolutionListView` 45,139 B · 「실행 모드」 걷은 판 · 35 디자인 몫 닫힘) → 리뷰 001 지적 셋 검증 = 모두 실결함. R1 은 지적보다 넓다(부팅 경로도 「접수만 된 주문」의 취소를 첫 틱에 버렸다) → `97e99e2c`(취소 · 끝난 작업을 복원 스냅샷에 · 읽기 한 자리 `ledger_restore::load` · 코어 `waiting_withdrawals`) · `9b6fb0f8`(관문 = 한 번만 기다림 · 주문 단위 판정 `Sent.tick`) · `d025832e`(곁가지 문서 링크). ADR-077 Am.2 보강 · REQ-021. **세션 밖 변화**: 22:08 리뷰 좌석(GPT-6)이 Master 의 「커밋 취소」 요청을 자기 보고서 반입의 되돌림으로 잘못 수행(`dbd21e03` · 주 클론에도 썼다) → Master 지시로 22:43 되살림(`a83004d0` · 원본과 바이트 동일) → 보고서에 「처리」 절 기록. `worker-sonnet` `effort: max → high` 는 Master 결정(Sonnet 5.5 로 바뀌며 충분해졌다). 〔함정〕 변이 도구가 도는 동안 소스는 변이본 · 작은 시안은 transcript 에서 꺼낸다(스크래치패드 `extract_canvas.py`).

### AI 핸드오프 메모 — #234

- **#234 (2026-09-30)** — 코드 `97e99e2c`(복원) · `9b6fb0f8`(관문) · `d025832e` · 디자인 `3ba636c5` · 기록 커밋. 푸시 한 번(`[skip ci]` — 이력에 리뷰 반입의 되돌림 `dbd21e03` · 되살림 `a83004d0` 이 남는다 · 트리 영향 없음). **남은 위험(기록)**: 늦은 경로 재시도의 취소 중복 방지(`handed`)와 「주문 작업이 없는 틱은 원장을 기다리지 않는다」는 테스트가 없다 · 인계 전에는 모르는 취소를 모두 쥔다(같은 id 는 한 번만) · 원장이 250 ms 넘게 걸리는 구간에서는 행이 바뀐 주문의 명령이 한 틱 늦게 나간다(의도 — 틱을 지킨다). 리뷰 클론 `sage/reviews` 에 보고서 밖 커밋 셋(`9b95f017` worker-sonnet · 되돌림 · 되살림)이 남아 있다 — `pull` 은 보고서만 집으므로 무해하고 다음 `review.py sync` 가 `main/develop` 으로 되돌리며 걷는다(손댈 것 없음).

### 최근 승인된 결정 — #234

**#234 (2026-09-30)**: **`worker-sonnet` 서브에이전트 effort `max → high`**(Master — Sonnet 5.5 로 바뀌며 충분해졌다 · `c44d3959`) · **리뷰 좌석이 주 클론에 쓴 건은 이번은 그냥 둔다**(Master — 좌석 계약 문구를 고치지 않는다 · 리뷰 클론의 잔여 커밋은 다음 `review.py sync` 가 걷는다).

## #238 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #238 에 옮긴 #235 원문.

### 핵심 필드 「상태」 칸 — #235

**#235(2026-10-02)**: CI 풀런 셋 — 셋째 `37011252475` 여섯 잡 모두 통과(#232 ~ #235 코드 세 OS 검증) · 관제 585(`PROBE_REQUIRE_DB=1` · `--features serve` · `--no-fail-fast`) · `probe-tls`(발급 CLI 3 포함) · `fleet-serve` 바이너리 21 · `probe-runtime` 152 · 에이전트 스위트 Linux 컨테이너 `--no-fail-fast` · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · 관제 문서 빌드 · 새 테스트 모두 옛 코드 실패 확인 · 변이(소켓 상속 · 경합 자기 점검) · `review.py` 왕복 14

### 한 줄 상태 — #235

#235(2026-10-02): 리뷰 셋 처리(2026-09-30 002 · 2026-10-02 001 · 002 — 실결함 6 + 주석 1: 반쪽 CA · 점유된 브로커 포트 · 멈춘 기록기 · 거절 주문과 관문 · 한 틱의 같은 취소 · 없는 주문의 취소) · 리셋 뒤 CI 풀런 셋으로 #232 ~ #235 세 OS 검증(드러난 실패 넷은 모두 테스트 쪽) · 리뷰 좌석이 처리 전 보고서를 정정할 수 있게(`review.py`) · **CI 정기 = 2주마다(Master)** · REQ-022 회신까지 받아 리뷰 대기 없음.

### 현재 작업 스트림 — #235

- **#235** — 브리핑(리뷰 002 미처리 · CI 리셋 도래 · `target/` 26 GB) → Master 「리뷰 처리 · CI 풀런 · 같은 보고서 정정은 되게」 → R1 `2feb4f0b`(반쪽 CA — 지적보다 넓음: `--host` · `--reissue` 도 덮었다) · R2 `f475bbfe`(점유 포트 — rumqttd 가 바인드 실패를 알리지 않는다) · `review.py` 정정 `4264f4f8`(경계 = 처리 절 전 · `docs(sage):` 커밋만 · `git cherry`) → 풀런 1(Windows 통과 · ubuntu `discovery_socket` · macOS 비상정지 테스트 실패) → Linux 컨테이너 재현(discovery 재현 안 됨 · 가려졌던 `exec_file` 이 `/bin/kill` 이 없어 실패) → `4f165e98` · `0f17aba8` → 풀런 2(ubuntu · macOS 통과 · Windows 경합 테스트 자기 점검) → `bbddae33` → 리뷰 2026-10-02 001(REQ-021 정식 회신) 확인 · 요청 닫힘 판정 결함 `4120d7e6` → 처리 R1~R4 `f8e1af80` · `0fa806de` · `e1d93be1` · REQ-022 → 풀런 3 초록(수동 실행) → 리뷰 2026-10-02 002(주석 1) `b443de00` → Master 「CI 2주마다 · 다음 16일쯤」 진입점 넷. 〔함정〕 커밋 **본문**의 마커 문자열도 CI 를 끈다 · cargo 는 첫 실패 바이너리에서 멈춰 뒤 스위트를 가린다(CI 에서도) · 테스트 도우미가 외부 `kill` 에 기대면 슬림 이미지에서 거짓 실패 · 선언 사이에 함수를 끼우면 앞 문서 주석이 밀린다.

### 다음 시작점 — #235

**▶ 다음 (#235 · 2026-10-02)** — 리뷰 셋(2026-09-30 002 · 2026-10-02 001 · 002) 처리 끝 · 실결함 6 + 주석 규칙 1 수정 · REQ-022 도 회신을 받아 닫혔다(리뷰 대기 없음). **CI 초록**: 풀런 셋(≈ 210 + 237 + 181 환산분) — 셋째(`37011252475` · `07225815` · 수동 실행)가 여섯 잡 모두 통과해 #232 ~ #235 코드가 세 OS 에서 검증됐다(드러난 실패 넷은 모두 테스트 쪽). 그 뒤는 주석 한 줄(`b443de00`)뿐이다. 그다음 말로 정할 것 둘(#233 이월): ① **교통 정책의 일정상 자리** — TASK-134 · 135 는 리스크 처리가 아니라 관제 정책 논의이고 마일스톤 하나가 될 수 있다(Master) · 일정(milestone_registry)에서 자리를 확인해 다시 이야기한다 · 재료 = [TASK-134_design.md](../04_implementation/tasks/TASK-134_design.md)(확정 아님) ② **타사 VDA5050 로봇 = 로봇 곁 중계** 쪽으로 고민(rumqttd 패치 없음 · 예외 없음 · 3.0 이상만 · 기본 토픽형 `/tenants/{로봇}/{topic}`) — 설계 자리는 TASK-142 · 재료 = [TASK-200.md](../04_implementation/tasks/TASK-200.md) §6. 구현 순서는 그대로 **TASK-199 S1 = H3 + B79**(conduit 인터럽트 rpc · 토픽 · 교통 Pause/Resume · 태스크 실패 · 취소 신호 · 교차로 드릴 — 새 토픽은 `/tenants/{로봇}/conduit/…` 아래 · `HubConduitAdapter::interrupt` 도 함께) · 사이에 **TASK-193 §22 L11 콘솔**(회신 35 반입 `9e8f319a` · 계약 없음) · e2e G2 정합 · M5 드릴. 리뷰 대기 = 없음 · REQ-019 ~ 022 는 닫혔다(리뷰 2026-09-30 001 · 002 · 2026-10-02 001 · 002 — 처리 #234 · #235). **`target/` 기준(#233 확정)**: 게이트 한 바퀴 + TLS 스택 빌드 뒤 20.0 GiB → 경고선 60 GB · 정리 = `cargo clean`(진입점 넷 · `deploy/doctor.ps1`).

### AI 핸드오프 메모 — #235

- **#235 (2026-10-02)** — 코드 `2feb4f0b` · `f475bbfe` · `4f165e98` · `0f17aba8` · `bbddae33` · `f8e1af80` · `0fa806de` · `e1d93be1` · `b443de00` · 도구 `4264f4f8` · `4120d7e6` · 기록 커밋 열. 마지막 CI = `37011252475` 초록(`07225815`) — 그 뒤는 주석 한 줄과 문서뿐. 다음 정기 CI = 10/16 무렵(Master). **남은 위험(기록)**: 취소 합치기는 한 틱만 — 다음 틱에 다시 온 같은 취소는 「보류를 끝내는 취소」로 읽힌다(요청 id 없음 · 정책 거리) · 기록기 오류 backoff 동안 정상 주문의 커밋도 늦어진다(원장 장애 알람 TASK-199 S4 몫) · `Volatile` 은 없는 주문의 취소도 큐에 넣는다(개발 전용) · ubuntu `discovery_socket` 첫 실패의 원인은 재현되지 않았다(다른 프로세스의 포트 점유로 추정 — 이제 자식 탓만 실패) · 리뷰 클론 `REVIEWER.md` · `AGENTS.override.md` 는 git 제외라 정정 규칙이 그 두 파일과 PROP-006 §D3 에만 있다.

### 최근 승인된 결정 — #235

**#235 (2026-10-02)**: **리뷰 좌석은 「처리」 절 전까지 자기 보고서를 정정할 수 있다**(Master 「동일한 보고서 수정 정도는 할 수 있게」 — `finish` = revise 커밋 · `pull` 이 처리 전 정정을 가져옴 · 손 되돌림은 오지 않음 · PROP-006 §D3) · **CI 정기 = 2주마다 한 번 · 다음 10/16 무렵**(Master — 크로스 OS 위험 · `Cargo.lock` · 툴체인 · `.github/` 변경은 정기를 기다리지 않는다 · 진입점 넷) · 세 번째 풀런 대신 `[skip ci]` 로 올리고 다음 코드 푸시에 함께 검증(Master 「권고대로」 — 그 뒤 리뷰 처리 푸시가 그 실행이 됐다).

## #239 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #239 에 옮긴 #237 · #236 원문(병행 데스크탑 #240 이 최근 3 에 들어왔다).

### 핵심 필드 「상태」 칸 — #237 · #236

**#237(2026-10-03)**: 관제 610(`PROBE_REQUIRE_DB=1` · `--features serve,insecure-plaintext` · `--no-fail-fast` — 새 18: S2 15 · 리뷰 3) · conduit 27 · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · tsc · eslint · vitest 410 · e2e 143 통과 / 1 skip(7.1분) · 변이 12 모두 잡힘 · 리뷰 테스트 셋은 옛 코드 실패 확인 / **#236(2026-10-02)**: 관제 592(`PROBE_REQUIRE_DB=1` · `--features serve` · `--no-fail-fast` — 새 7: 세션 2 · 코어 3 · 드릴 2) · conduit 27(새 6 — 세 전송의 인터럽트 왕복 · 거절 · 무응답 · 모르는 kind) · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · `cargo deny` · 변이 셋 잡힘 · 차단기 테스트는 옛 코드 실패 확인

### 한 줄 상태 — #237 · #236

#237(2026-10-03): TASK-199 S2 Done — 침묵한 로봇이 Offline 이 된다(conduit 박동 1 s · 보고 나이 판정 · `robot_comms_lost` · 든 작업은 그 로봇에 · 액터 panic 보호) · 판정 시간 = 관제 설정(Master: 기본 10 s · 화면에서 변경 — 관제 DB 저장 · 보존 설정도 같은 표로) · 리뷰 2026-10-03 001(REQ-023 회신) 실결함 4 처리 · REQ-024. 다음 = S3. / #236(2026-10-02): TASK-199 S1 Done — conduit 계약에 인터럽트 · 태스크 끝 · `paused`(ADR-052 Am.2) · 세 어댑터가 실제로 보내고 답을 기다림 · 전달 못 한 교통 Pause/Resume 은 다음 틱에 다시 · 곁가지 실결함 = 관제가 끝낸 태스크를 차단기 실패로 세던 것 · B79 · 감사 H3 종결 · REQ-023. 다음 = S2(판정 시간은 브리핑 때 Master 에게 묻는다).

### 현재 작업 스트림 — #237 · #236

- **#237** — 브리핑 → Master 「기본 10초 · 옵션 · 관제 설정 UI 에서 변경」 → S2 실사(Explore) · 설계 그림 `TASK-199_S2_design.md` → Master 「관제 설정(권고 A) · 기존 관용구로」 → 박동 `7df18629` · 판정 · 설정 저장소 · 액터 보호 · 리뷰 R2 `5f7c7f2c` · 콘솔 `a56314c4` → 세션 도중 리뷰 2026-10-03 001 도착(07:26) · 데스크탑 세션의 TASK-195 P5 커밋 `4bc05efb` → R1 · R3 · R4 테스트 먼저(셋 다 옛 코드 실패) → `95e8bbed` → 게이트 · e2e → REQ-024. 〔함정〕 Windows 경로 `src/x` 와 `src\x` 가 dict 키로 갈려 같은 파일을 두 번 고친 분할 스크립트 · 스테이징해 둔 blob 이 다른 커밋에 딸려 감(커밋 전 `git diff --cached --stat`) · fmt 뒤에는 텍스트 앵커가 어긋난다 · 열리는 중인 MUI 다이얼로그를 찍으면 반투명.
- **#236** — 브리핑 → Master 「TASK-199 는 논의 없이 진행 가능해?」(조각별 결정 필요 여부: S1 · S3 · S4 · S5 · S6 · S9 · S11 없음 · S2 판정 시간 · S7 · S8 · S10) → 「진행하자」 → S1 실사(Explore) · 설계 그림 `TASK-199_S1_design.md` → proto · 어댑터 셋 · 최소 로봇 `150308f2` · 차단기 곁가지 결함 `eb115492`(옛 코드 6 실패 먼저) · 관제 재무장 · 드릴 `76b68168` → 변이 셋 · 스위트 592 → 기록 `55dd2435` · REQ-023 `504bcaf2` → Master 「피곤 — 마무리, 내일 브리핑 때 물어봐」. 〔함정〕 gRPC 어댑터에서 `tokio::time::timeout` 을 런타임 밖에서 만들면 패닉 · gRPC 어댑터는 자기 런타임 `block_on` 이라 관제 액터 안에서 못 씀(관제 드릴 = 허브 + MQTT) · clippy 함수 길이 100 줄 → 반응 루프를 `Reactor` · 수신 분기를 `Inbound` 로.

### 다음 시작점 — #237 · #236

**▶ 다음 (#237 · 2026-10-03)** — **TASK-199 S2 Done**(판정 시간 = Master 「기본 10 s · 관제 설정에서 변경」 → 관제 뷰 기어 「관제 설정」 · `/config/comms` · 관제 DB `ledger.fleet_settings`). 리뷰 2026-10-03 001 처리 끝(R1 ~ R4 실결함). ⏰ **오늘(10/03) 저녁 · 밤에 CI 풀런**(Master #237 — 새 드릴의 3 s 판정 · 1 s 박동이 느린 러너에서 흔들리는지 · `gh workflow run ci.yml --ref develop` · 약 180~240 환산분 · 잔여 ≈ 1,370) — 그 세션이 먼저 꺼낸다. **다음 세션 = S3 운영 꺼짐 전달로 바로 시작**(Master #237 · 결정 필요 없음) → S4 원장 장애 알람 → S5 · S6 · 사이에 TASK-193 §22 L11 콘솔 · e2e G2 · M5 드릴. 리뷰 대기 = **REQ-024**. 아래 #236 문단의 「S2 판정 시간을 묻는다」는 끝났다.

**▶ 다음 (#236 · 2026-10-02)** — ❓ **브리핑 때 Master 에게 먼저 묻는다(#236 Master 「내일 브리핑할 때 물어봐줘」)**: TASK-199 S2 의 **Offline 판정 시간**(로봇 보고가 끊긴 뒤 몇 초에 Offline + `robot_comms_lost` 알람인가) — 기본값을 근거와 함께 제안하고 확인받은 뒤 S2 착수. **TASK-199 S1 Done**: conduit 계약에 인터럽트 rpc/토픽 · 태스크 끝 사건 · `paused` · 세 어댑터가 실제로 보내고 답을 기다림(거절 = `Rejected` · 2 s 무응답 = 오류) · 최소 로봇이 네 인터럽트 처리 · 전달 못 한 교통 Pause/Resume 은 다음 틱에 다시 · 곁가지 실결함 = 관제가 끝낸 태스크를 차단기 실패로 세던 것(stub 에도). 관제 592(`PROBE_REQUIRE_DB=1` · `--features serve`) · conduit 27 · 변이 셋 잡힘. 다음 = **S2 연결 끊김**(Offline 판정 시간 기본값을 제안해 Master 확인) · 사이에 TASK-193 §22 L11 콘솔 · e2e G2 · M5 드릴. 리뷰 대기 = **REQ-023**. 아래 #235 문단의 「TASK-199 S1」 은 끝났다.

### AI 핸드오프 메모 — #237 · #236

- **#237 (2026-10-03)** — 코드 `7df18629`(박동) · `5f7c7f2c`(판정 · 설정 · 액터 · R2) · `a56314c4`(콘솔) · `95e8bbed`(리뷰 R1 · R3 · R4) · 기록 커밋. 세션 끝에 한 번 푸시(`[skip ci]` — 정기 CI 10/16 · 크로스 OS 위험 = 단조 시계 대기 · 3 s 드릴). **남은 위험(기록)**: 실제 로봇 서버는 아직 conduit 를 말하지 않아 박동은 계약과 최소 로봇에만 · 넘겨받은 관제는 세션을 새로 만들므로 첫 보고 전 로봇은 「보고 안 함」 Offline(침묵 알람은 아님) · 액터는 panic 뒤 반쯤 바뀐 세션으로 계속 돈다(세 번이면 멈춤) · 보존 파일은 원장 없는 구성에만 남는다 · 데스크탑 세션(TASK-195 P5)이 같은 클론에 커밋한다 — 커밋 전 `git log` 재확인.
- **#236 (2026-10-02)** — 코드 `150308f2` · `eb115492` · `76b68168` · 기록 `55dd2435` · `504bcaf2` · 마감 커밋. 세션 끝에 한 번 푸시(`[skip ci]` — 정기 CI 10/16 · 크로스 OS 위험 = 루프백 포트 · 2 s 대기 테스트). **남은 위험(기록)**: 최소 로봇은 움직이지 않아 「멈춘다」는 `paused` 보고로만 확인 · 관제가 내려가 있던 동안 생긴 끝은 잃음(재접속 대조가 맡음) · 닿지 않는 로봇의 비상정지는 로그뿐(S2) · 계속 거절하는 로봇에는 매 틱 Pause 재전송 + 경고 로그 · `--features serve` 로 돌려 `fleet-serve.exe` 가 TLS 전용 빌드(평문 스택 전에 다시 빌드).

### 최근 승인된 결정 — #237 · #236

**#237 (2026-10-03)**: **CI 풀런 = 오늘 저녁 · 밤 · S3 = 다음 세션 첫 작업**(Master 마감 지시) · **Offline 판정 시간 = 기본 10 s · 관제 설정에서 변경**(Master — 브리핑 권고 5 s 를 10 s 로) · **옵션 자리 = 관제 설정(권고 A)**(관제 DB 에 저장해 짝이 같은 값 · 재시작 없이 · 보존 설정도 같은 표로) · **화면 = 기존 관용구로 바로**(시안은 나중에 필요하면) → ADR-052 Amendment 3 · ADR-056 Amendment.

**#236 (2026-10-02)**: **ADR-052 Amendment 2 — 인터럽트 · 태스크 끝 · 멈춤을 conduit 계약에 싣는다**(Master 「TASK-199 진행하자」 — S1 은 Master 결정이 필요 없는 조각) — 인터럽트 rpc/토픽 · `request_id` 짝 · 응답 = 「받아 실행했다」 · 2 s 무응답 = 오류(`Accepted` 를 지어내지 않음) · 끝 = 사건(retained 상태 아님 · `cancelled`/`emergency_stop`) · `paused` · 전달 못 한 교통 Pause/Resume 은 가장자리를 되돌려 다음 틱에 다시 · 관제가 끝낸 태스크는 차단기 실패가 아니다. 설계 = [TASK-199_S1_design.md](../04_implementation/tasks/TASK-199_S1_design.md).

## #241 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #241 에 옮긴 #238 원문.

### 핵심 필드 「상태」 칸 — #238

**Green — #238(2026-10-03)**: 관제 616(`PROBE_REQUIRE_DB=1` · `--features serve,insecure-plaintext` · `--no-fail-fast` — 리뷰 처리 · S4 새 시험) · conduit 27 · order-sim 45 · e2e 145 통과 / 1 skip · S3 = Solution 454(`PROBE_REQUIRE_DB=1` · `--no-fail-fast` — 새 통합 1 · 승격 승계 단언 1) · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · tsc · eslint · vitest 413 · e2e 144 통과 / 1 skip(7.3분) · 변이 4 모두 잡힘

### 한 줄 상태 — #238

#238(2026-10-03): 리뷰 2026-10-03 002(REQ-024 회신) 실결함 4 처리(복원 전 이력 삭제 · 멈춘 액터 · 설정 경합 · 동기 서버) · TASK-199 S4 Done — 원장 장애가 서 있는 알람 `fleet_ledger_stalled` · `/status` · 콘솔 띠로 보이고 접수는 `FleetNotReady` 로 곧바로 거절 · H12 종결 · REQ-026. 앞서 S3 Done — 운영 꺼짐(오버라이드)이 관제에 닿을 때까지 다시 보낸다(Solution 이 세대 번호로 「관제가 받았다」를 든다 · 통지 · 수동 sync · 5 s 일꾼 · `InitFleet` 이 같은 기록) · 화면 「지금 꺼진 것」 배지에 「관제 미반영」 · H19 종결 · REQ-025. 다음 = S5

### 현재 작업 스트림 — #238

- **#238** — 「진행현황 확인 · 이어진 작업 바로」 → S3 실사(직접 — 감사 H19 자리 넷 확인) · 설계 그림 `TASK-199_S3_design.md` → 서버 `1c1d34b2`(0094 · `override_delivery` · 전달 경로 넷 · `GET …/delivery`) → 변이 넷(하나가 처음엔 살아남아 단계 수정) → 콘솔 `6bce9969`(배지 · 팝오버 · 로케일 셋 · e2e) → 게이트 → REQ-025 → Master 「리뷰부터 · S4」 → 리뷰 002 실결함 4(`1c5aa92d` · `2660577a` · 처리 `3ed54f11`) → S4 실사(Explore) · 설계 그림 → 서버 `57d983ae` · 콘솔 `cf105780` → REQ-026. 〔함정〕 `cat > f || true; python - <<EOF` 의 `cat` 이 표준 입력을 기다려 멈춘다 · i18n 키는 타입이 있어 `t(string)` 거절 → 키 유니온 반환형 · 마이그레이션을 더하면 `lib.rs` `MIGRATION_COUNT` 도 · 세션 도중 데스크탑 세션이 `ba821125` 등을 얹었다(새 커밋으로 이어 감) · tokio 작업 스레드를 동기 `recv` 로 막는 시험은 부하에서 멈춘다(e2e 와 나란히 20분) — 핸들을 직접 세우는 시험으로.

### 다음 시작점 — #238

**▶ 다음 (#238 마감 · 2026-10-03)** — **다음 세션 = TASK-199 S5 작업 대상 판정으로 바로 시작**(Master #238 마감 지시 · 결정 없음 — 상위 `steps` · 작업양식을 펼친 대상이 월드에 없으면 `DestinationUnavailable` · 경로 계획 실패면 route 없이 보내지 않고 `NoRoute` · Solution 이 빈 대상 · 모르는 동작을 조용히 바꾸지 않는다 · 근거 = 감사 H8). ⏰ **CI 풀런이 아직이다**(Master #237 「10/03 저녁 · 밤」) — 그 세션이 먼저 꺼내 잔여분(≈ 1,370)과 예상(180~240)을 말하고 `gh workflow run ci.yml --ref develop`(S2 ~ S4 · 리뷰 수정 · 데스크탑 세션의 TASK-195 P6 스크립트를 함께 검증). 리뷰 2026-10-03 002 처리 끝 · **TASK-199 S4 Done**(원장 장애 알람 · `FleetNotReady` · ADR-077 Am.3). 리뷰 대기 = REQ-024 회신 받음 · **REQ-025 · REQ-026**. 이 아래 S3 문장의 「다음 = S4」는 끝났다. **TASK-199 S3 Done**(운영 꺼짐 전달 — 세대 번호 · 5 s 재시도 · 「관제 미반영」 · ADR-068 Am.4). ⏰ **오늘(10/03) 저녁 · 밤 CI 풀런은 그대로**(Master #237) — 이제 S2 · S3 를 함께 검증한다(새 드릴의 3 s 판정 · 1 s 박동 · Solution 일꾼). 푸시는 `[skip ci]` 로 올렸으니 저녁에 `gh workflow run ci.yml --ref develop` · 태우기 전 잔여분(≈ 1,370)과 예상(180~240)을 말한다. **다음 = S4 원장 장애 알람**(결정 필요 없음) → S5 · S6 · 사이에 TASK-193 §22 L11 콘솔 · e2e G2 · M5 드릴. 리뷰 대기 = **REQ-024 · REQ-025**. 아래 #237 문단의 「S3 로 바로 시작」은 끝났다.

### AI 핸드오프 메모 — #238

- **#238 (2026-10-03)** — 코드 `1c1d34b2`(S3 서버) · `6bce9969`(S3 콘솔) · `1c5aa92d` · `2660577a`(리뷰 002) · `57d983ae`(S4 서버) · `cf105780`(S4 콘솔) · 기록 커밋. S4 남은 위험: 감지 최대 약 10 s(점검 5 s + acquire 5 s) · 콘솔 띠는 `/status` 15 s 주기(새 알람이 오면 곧바로) · 원장을 끝내 못 읽는 동안 보존 삭제가 멈춘다 · 이중화에서 DB 멈춤은 리스 · 단계와 겹쳐 단독 구성에서만 검증. 푸시 한 번(`[skip ci]` — 저녁 풀런이 함께 검증). **남은 위험(기록)**: 재시작한 관제가 아직 `InitFleet` 을 못 받은 동안은 「반영됨」으로 남는다(인계 전이라 운행하지 않는다는 전제) · 화면은 다른 브라우저의 쓰기로 생긴 밀림을 새로고침 전까지 모른다(목록과 같은 경계) · 일꾼은 솔루션을 직렬로 돈다 · 데스크탑 세션(TASK-195 P5/P6)이 같은 클론에 커밋한다 — 커밋 전 `git log` 재확인 · amend 금지.

### 최근 승인된 결정 — #238

**#238 (2026-10-03)**: Master 「리뷰 결과부터 확인하고, S4 진행하자」 → 「세션 마무리하고 다음 세션에서 S5 이어서 시작」. Master 결정 없음(S3 · S4 = 결정 필요 없는 조각 · #236 분류). S4 AI 설계 결정 = **ADR-077 Amendment 3**(원장 상태를 `Ledger` 가 들고 · 틱이 알람의 주인 · 접수 거절 `FleetNotReady` · 취소 · 상태 조회는 `UNAVAILABLE`) · 리뷰 처리 결정 = ADR-056 보강(저장된 보존 값을 알기 전에는 지우지 않는다). AI 설계 결정 = **ADR-068 Amendment 4 — 관제가 받았는지를 Solution 이 들고, 받을 때까지 다시 보낸다**(세대 번호 · 세대를 행보다 먼저 읽음 · `GREATEST` · 모든 전달 경로가 같은 기록 · 5 s 일꾼 · 사유 셋 · 「지금 꺼진 것」 배지). 설계 = [TASK-199_S3_design.md](../04_implementation/tasks/TASK-199_S3_design.md).

## #243 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #243 에 옮긴 원문(#240 · #239 와 끝난 「다음 시작점」 문단).

### 핵심 필드 「상태」 칸 — #241 · #240 · #239

| 상태 | **Green — #241(2026-10-03)**: 리뷰 003 · TASK-199 S5 · 리뷰 004 — `gates.py` 전부(fmt · clippy 둘 · Solution 457 → 458 · agent 169 · 관제 626 → 628 · tsc · eslint · vitest 413) · e2e 145 통과 / 1 skip(7.3분) · 변이 13 모두 잡힘 · CI 풀런 `37093715876`(head `f7827a1d`) 여섯 잡 초록 / **#240 · #239(2026-10-03)**: #240(데스크탑) = `probe-runtime` 152 + 실시간 드릴 둘(RT PC · PREEMPT_RT 커널) · Windows fmt · clippy · realtime 10 · `task_status_check` 0 / #239 = 문서 · 메모리 정리(제품 코드 변경 없음) — 훅 스크립트 합성 입력 시험 · `git_guard` 회귀 사례 11 · KB 표 칸 검사 0 · `task_status_check` 0 |

### 한 줄 상태 — #241 · #240 · #239

**Build Phase — #241(2026-10-03): 리뷰 003(Step1 재검사) 실결함 3 — 자동 롤백 설치 잠금 · 짝의 리스 길이(마이그레이션 0012) · 격리 저장 재시도 · REQ-027 / TASK-199 S5 Done — 스텝 대상 판정 · 현장 옵션 `order_targets`(`id` / `auto` · Master) · 수락 뒤 길 없으면 보류 + `fleet_route_unavailable`(Master) · Solution 어휘 닫기 · ADR-037 Am.2 · REQ-028 / 리뷰 004(Step2 재검사) 실결함 3 — 리스 재취득이 설명 없는 승격을 세탁(치명) · 원장 대기 예산 · 인터럽트 회수 채널 · REQ-029. 다음 = S6. / Build Phase — #240(2026-10-03 · 데스크탑): 실물 RT 타겟 PC 구축 · 측정(TASK-195 P5 · P6) — 튜닝 전 기준선 · 원인 추적(스왑 쓰기 → NVMe 가 타이머 인터럽트를 1.4 ms 늦춤) · ADR-078 Amendment 1(플랫폼 인증 · 코어 선택 · 로봇 메모리 · 격리 개수) · 실시간 스레드 = 첫 격리 CPU · 격리 적용(CPU 6 · 7). 다음 = 격리 측정 · 메모리 정책. / #239(2026-10-03): 메모리 · 지식 정리 — 메모리 92 → 12(색인 28 KB → 1.8 KB) · 전역 `~/.claude/CLAUDE.md` · 도메인 원칙 기준 문서 · KB 165 → 75 KB(원문 아카이브 · 번호 유지) · dev guide 함정 · 훅(한국어 판정 · amend 거부 · 커밋 · 푸시 맥락 · 주석 스킬 · 메모리 점검).**

### 현재 작업 스트림 — #240 · #239

- **#240**(데스크탑 · 07:40 ~ 12:00 · VSCode 세션과 나란히) — 「새 리눅스 PC 에 PREEMPT_RT」 → 원격 접속 · 1단계 루트 설정 · RT 커널 → 기준선 · Deskflow 비교 · 추적(스왑 → NVMe) → ADR-078 Am.1(A1 ~ A5) · `docs/hardwares/` · 격리 · 메모리 스크립트 · 런타임 R 코어 배정 `64129739` → 격리 적용(11:50). 〔함정〕 남의 커밋을 amend(손실 0 복구 → 이제 훅이 막는다) · `pkill -f` 가 자기 SSH 셸까지 죽임(`pkill -x`) · PowerShell 파이프로 보낸 공개키에 BOM. 상세 = session_2026-10-03_004.md.
- **#239** — 브리핑 → Master 「메모리 정리 계획」 → 진단(색인만 로드 · 이력형 색인 · 기록 ≠ 교정) → Master 승인(전역 CLAUDE.md · 도메인 원칙 문서 · 훅) · 정리 주기 = 임계값 + 32세션 백스톱 → 훅 여섯 · 분류표 → Master 「KB 도 · 데스크탑 끝나면」 → KB 에이전트 넷 · 도메인 원칙 · dev guide · 진입점 · 메모리 12 → 커밋 넷. 〔함정〕 진입점 작업 사본이 CRLF 라 `\n` 앵커 불일치 · `git_guard` 가 메시지 본문 · heredoc 을 명령으로 오인(고침) · `rm -rf` 거부(옛 경로 메모리 폴더는 Master 가 지운다).

### 다음 시작점 — #242 · #241 · #239

**▶ 다음 (#242 마감 · 2026-10-03)** — **다음 세션 = Master 에게 S8 결정 둘을 먼저 묻고 시작**(Master #242 마감 「다음 세션에서 시작하자」). **TASK-199 S6 · S7 Done.** S6 = 재시작 뒤 교통 경로 재구성(ADR-051 Am.3 · `Task.route` 원장 · 보고된 멈춤 다시 들기). S7 = SW 업데이트 실패는 사람 대기 + 알람(ADR-048 Am.6 · `SoftwareUpdateSettled` · 「업데이트 기록」 탭 · 시한 기본 20분 관제 설정) + SW 권한 정리(설치 · 업데이트 = Administrator · 등록 = Developer · 클라 `solution:sw:install`). 다음 = **S8(승격 · 고정 집행 · 감사 H13 · H14 · H16 · H17)은 Master 결정 둘이 먼저** — ① B85: 런타임이 작업양식 핀을 따를지 ② 롤백의 뜻(옛 월드팩을 해시 대조로 되살리는가). 결정 전이면 S9(로봇 서버 안전 입력 · 결정 없음)를 당기거나 TASK-193 남은 일과 번갈아. 권고 = ① 핀을 따른다 ② 해시가 맞는 옛 팩을 되살리고 안 맞으면 롤백 거절. 리뷰 대기 = REQ-025 ~ 031. #242 코드 푸시는 `[skip ci]`(크로스 OS 위험 · 의존성 변경 없음) — 정기 CI = 10/16 무렵(잔여 ≈ 1,196).

**▶ 다음 (#241 마감 · 2026-10-03)** — **다음 세션 = TASK-199 S6 으로 바로 시작**(Master #241 마감 지시 · 결정 없음 — 재시작 뒤 이어 달리는 로봇의 route 를 다시 세워 구역 요청 · Pause 대상에 넣는다 · 감사 H15 · 근거 = [TASK-199.md](../04_implementation/tasks/TASK-199.md) §2 S6). 이 아래 #239 문단의 「먼저 CI 풀런」 · 「S5」는 끝났다(풀런 `37093715876` 여섯 잡 초록 · S5 Done). 리뷰 대기 = REQ-025 · 026 · 027 · 028 · 029. 정기 CI 다음 = 10/16 무렵(잔여 ≈ 1,196).

**▶ 다음 (#239 마감 · 2026-10-03)** — **다음 세션 = 새로 시작**(Master). ⏰ **먼저 CI 풀런** — #239 가 데스크탑의 코드 커밋 `64129739`(`probe-runtime` 실시간 코어 배정)까지 `[skip ci]` 로 푸시했다 → `gh workflow run ci.yml --ref develop`(잔여 ≈ 1,370 · 예상 180 ~ 240 — Master 에게 먼저 말한다). 그다음 후보 = **TASK-199 S5**(결정 없음 · 아래 #238 문단) · **TASK-195 RT PC 격리 측정**(session_2026-10-03_004.md §다음 시작점 — Master 에게 PC 데스크톱 프로그램 닫기 알림 → `measure-latency.sh` → 메모리 정책 `setup-3-memory.sh`(Master sudo) → 재측정 · 가이드 빈칸). 새 장치 = 메모리 점검 훅(넘을 때만 알림) · 한국어 판정 Stop 훅 · `git_guard`(amend 거부 · 커밋 · 푸시 맥락) · 첫 코드 편집 전 주석 스킬 게이트. 도메인 원칙 = `domain_principles.md` · KB 원문 = `knowledge_base_archive.md`. 리뷰 대기 = REQ-025 · REQ-026.

### AI 핸드오프 메모 — #239

- **#239 (2026-10-03)** — 커밋 `a2c434a3`(KB) · `b92d6e86`(도메인 원칙 · 진입점) · `9f1b590b`(dev guide) · `17af2662`(훅 · 스킬 · 도구 가이드 §5) · 마감 기록. 저장소 밖 = `~/.claude/CLAUDE.md` · `~/.claude/hooks/korean_reply_check.py` + `settings.json` Stop 훅 · `.claude/settings.local.json` 훅 등록 · 메모리 12. **남은 위험**: Stop 훅은 마지막 기록이 도구 호출이면 판정하지 않고(fail-open) 중간 보고의 언어는 못 본다 · 주석 게이트는 서브에이전트가 SKILL.md 를 읽었는지 모른다(세션당 한 번만 막음) · `git_guard` 는 heredoc 밖 따옴표 안의 명령 문자열을 명령으로 볼 수 있다 · KB 압축은 에이전트가 했고 #2 · #8 같은 진행 상태는 코드로 확인하지 않았다. 데스크탑 #240 이 맡긴 `project_state` · `my_state` 동기화는 반영했다.

### 최근 승인된 결정 — #239

**#239 (2026-10-03)**: Master 승인 — **메모리 정리 = 성격대로 층을 나눈다**(매 턴 행동 규칙 = 전역 `~/.claude/CLAUDE.md` · 도메인 원칙 = **새 기준 문서 `domain_principles.md`**(문서 구조 변경 승인) · 순간 규칙 = 훅 · 환경 함정 = `dev_environment_guide` · 메모리 = 프로필 · 판단 습관 근거 · 하네스 요령) · **훅 도입**(Stop 한국어 판정 포함) · **KB 요약 정리**(원문 아카이브 · 번호 유지) · 정리 점검 = 매 세션 측정 + 임계값(파일 25 · 색인 6 KB · 한 줄 200 B · 고아) + 32세션 백스톱(Master 질문 「10세션? 32세션?」에 대한 AI 권고). 운영 규칙 = 같은 실수가 다시 나면 메모리에 이력을 덧붙이지 않고 한 층 올린다(메모리 → CLAUDE.md → 훅). / **#240(데스크탑)**: ADR-078 Amendment 1(플랫폼 인증 · 코어 선택 규칙 · 로봇 메모리 정책 · A5 격리 개수 · 하드웨어 지침) · CPU 활용 계획(0 = H0 · 1 ~ 5 = H · 6 = R · 7 = B) · 런타임 역할별 코어 배정 앞당김 · 디스크 배정 · 무선 기본 — 상세 = session_2026-10-03_004.md §결정.

## #245 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #245 에 옮긴 원문(#243 의 상태 칸 · 한 줄 상태 · 끝난 「다음 시작점」 문단, #242 · #241 의 작업 스트림, #241 의 핸드오프).

### 핵심 필드 「상태」 칸 — #243

| 상태 | **Green — #243(2026-10-03)**: 리뷰 005 처리 · TASK-199 S8 — `gates.py` 전부(fmt · clippy 둘 · Solution 477 · agent 169 · 관제 649 · tsc · eslint · vitest 419) · `cargo doc -D warnings`(관제 `serve` · Solution) · e2e 147 통과 / 1 skip(리뷰 005 뒤) → S8 뒤 145 통과 + 고친 두 시나리오 통과 · 변이(R1 · R10 · 세대 비교) 잡힘 / **#242 · #241** = [state_archive.md](state_archive.md) §#243 하베스트 이관분 · 세션 색인 |

### 한 줄 상태 — #243

**Build Phase — #243(2026-10-03): 리뷰 005(REQ-025 ~ 029) 실결함 10 모두 처리 — 늦은 옛 오버라이드 전송(세대 판정 · ADR-068 Am.5) · 옛 스키마 리스 · 답 없는 DB · 답 없는 관제 · 전달 상태 조회 · 게이트 판정 · REQ-032 / TASK-199 S8 Done — 라이브에는 언제나 월드팩 · 롤백 = 기록된 팩 복원 · 작업양식 = 핀(초안 = 선언) · SW 핀 드리프트 경고 · 검증 + 전환 한 판(ADR-020 Am. · ADR-065 Am.2) · REQ-033 / **Pulse 좌석 신설**(로봇 측 실시간 · worktree `dot-probe-rt` · TASK-195 P5 ~ P7 · TASK-199 S9) / 이월 B91 드라이런 · B92 무중단 전환. / #242: TASK-199 S6 · S7. / #241: 리뷰 003 · 004 · S5.**

### 현재 작업 스트림 — #242 · #241

- **#242** — TASK-199 S6(재시작 뒤 교통 경로 · ADR-051 Am.3) · S7(SW 업데이트 실패 · ADR-048 Am.6) · SW 권한 정리 · REQ-030 · 031. 상세 = session_2026-10-03_006.md.
- **#241** — 브리핑 → Master 「권고대로」 → CI 풀런 `37093715876`(초록 · ≈ 174 환산분) → 리뷰 003 실결함 3(`64d5f372` · `1d690ccb` · `106bdc6a` · REQ-027) → S5 실사(Explore) · 설계 그림 → Master D1(「Fleet 이 푼다」가 뭔가 → 「대상 이름은 계약 · 옵션대로」 → `order_targets`) · D2(보류) → 관제 `6b638959` · Solution `e128ef8a` · ADR-037 Am.2 `0e9af8c4` → Master 「리뷰 결과부터 반입」 → 리뷰 004 실결함 3(`ea2197ed` · `8a728647` · REQ-029). 〔함정〕 긴 heredoc 이 잘림(스크립트 파일로) · Docker Desktop 이 꺼져 있었음 · clippy `too_many_lines` · `result_large_err` · `struct_excessive_bools` · 시험 데이터가 대상을 `params.to` 로만 적음. 상세 = session_2026-10-03_005.md.

### 다음 시작점 — #243

**▶ 다음 (#243 마감 · 2026-10-03)** — **다음 세션 = 새로 시작**(Master 「다음 세션에서 이어서」). 할 일 후보 = ① **TASK-199 S10**(설비 규약 실행 · 설계 조각 — 설비 연동 현장 절차는 추론하지 말고 Master 에게 묻는다) · ② **S11**(우선순위 · 감사 H10) · ③ **TASK-193 남은 일**(§22 콘솔 L11 → 관제 모니터 e2e G2 정합 → B90 M5 드릴 → R9 → R17). **Pulse** = worktree `D:\GitHub\lim8603\dot-probe-rt` · `pulse/task-195` — #245 에 merge `db81d701`(9 커밋 · REQ-034). 다음 merge 요청이 오면 같은 절차(merge 커밋 · 상태 문서 동기화 · REQ 요청자 = Pulse). 리뷰 대기 = REQ-030 ~ 033. #243 은 마감 때 한 번 푸시(head `[skip ci]` — proto 필드 추가 · 크로스 OS 위험 · 의존성 변경 없음) · 정기 CI = 10/16 무렵(잔여 ≈ 1,196).

### AI 핸드오프 메모 — #241

- **#241 (2026-10-03)** — 코드 `64d5f372` · `1d690ccb` · `106bdc6a`(리뷰 003) · `6b638959` · `e128ef8a`(S5) · `ea2197ed` · `8a728647`(리뷰 004) · 기록 · REQ 커밋 · 마감 커밋. 푸시 한 번(head `[skip ci]` — 풀런 직후 · 로컬 게이트 · e2e 통과). **남은 위험**: 리뷰 003 R1 은 잠금 상태로만 판정(실제 프로세스 경합 없음) · R2 는 옛 빌드가 쥔 쪽의 TTL 차이를 못 막음 · R3 은 DB 가 끝내 저장을 거절하면 부팅이 멈춘다(로그뿐) · S5 주차 · 충전 이동은 길이 없어도 예전처럼 보낸다 · 콘솔 action 칸은 자유 입력(목록 밖 = 저장 422 · 콤보 = B76) · 리뷰 004 R1 드릴(옛 주 DB 의 쓰기 보존)은 미실행 · R2 는 단위 시험만.

## #246 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #246 에 옮긴 원문(#245 의 상태 칸 · 한 줄 상태 · 끝난 「다음 시작점」 문단, #243 의 작업 스트림 · 핸드오프).

### 핵심 필드 「상태」 칸 — #245

| 상태 | **Green — #245(2026-10-04)**: 리뷰 006 실결함 6 처리(R1 티켓 · R4 세션 · R2 · R3 · R5 · R6) + 업데이트 취소 · 운영자 취소 = 취소 — 마지막 수정 뒤 `gates.py` 전부(fmt · clippy 둘 · Solution 487 · agent 169 · 관제 670 · tsc · eslint · vitest 424 / 0) · e2e 영향 스펙 69 통과 / 1 skip · **미푸시(Master: 리뷰 007 처리 뒤 푸시 · CI 한 번 권고)** / #244 = Pulse(TASK-195 P6) / #243 = [state_archive.md](state_archive.md) §#245 하베스트 이관분 · 세션 색인 |

### 한 줄 상태 — #245

**Build Phase — #245(2026-10-03 ~ 04): 질의응답(Q1 ~ Q9 · F1 ~ F5) → ADR-084 통신 규칙(서비스 세션 · 대기 요청 티켓 · 세대) · 리뷰 006 실결함 6 처리 · 「포기」 → 「취소」 · 취소 ≠ 실패(업데이트 취소 · 운영자 취소) · REQ-035 / Pulse merge `db81d701` · REQ-034 / 리뷰 007(REQ-033 · 4 건) 미처리. / #244 Pulse: TASK-195 P6 측정 · 모든 CPU 동시 정지 = 펌웨어 SMI(TPM · 정황). / #243: 리뷰 005 · S8.**

### 다음 시작점 — #245

**▶ 다음 (#245 마감 · 2026-10-04)** — ① **리뷰 007 처리**(REQ-033 S8 · 지적 4 — 작업양식 핀 ↔ 게이트 head 어긋남 · 오버레이 편집이 version 가드를 통과해 운영 꺼짐 유실 · 롤백 게이트가 오늘의 포트 별칭을 판정 · DB 읽기 실패를 해시 불일치로 안내) → ② **관제가 거두는 미션 = 취소 + 사유**(Master #245 「취소와 그 사유가 남겠지」 — 솔루션 정지 · 월드 교체의 `withdraw_mission` 을 취소 결과로 · 종료 사유 `SolutionStop` · `WorldSwap` 유지 · 상위 철회 · 노출 기한 · 보류 형제는 판단해 같은 패스) · conduit CANCEL_TASK 의 `TaskFailed{error:"cancelled"}` 확인 → ③ **푸시 + CI 한 번**(Master: 리뷰 007 처리 뒤 · proto 추가 · 마이그레이션 0096 ~ 0098 · 기한 / 무응답 TCP 시험 = 크로스 OS 위험 · 잔여 ≈ 1,196) → ④ TASK-193 L11 → G2 정합 + 라이브 메인 관제 필수(Q6-2) → 짝 설치본 id(Q5) → M5 → R14 막기 → 강제 승격 → 복구(Q7) → R9 · R17 운영서(Q6) → ⑤ TASK-199 S10 설계(F1 · F2 · B50) · S11(Q9 · F5). **Pulse 몫(Master 가 전달)** = S9 + 로봇 `QuerySafety` · S10 로봇 쪽 핸드셰이크 상태기계 경계. 결정 상세 = session_2026-10-03_009.md §결정 · §현장 사실.

### 현재 작업 스트림 — #243

- **#243** — 브리핑 → S8 결정 둘 설명 → Master 결정(핀을 따른다 · 롤백 = 해시 대조) + 이월 B91 · B92 → 리뷰 005 실결함 10(`10e68db7` · `6da4346a` · `f0250b44` · REQ-032 · R4 = 분석 에이전트) → Pulse 좌석 · worktree(`d32de75c` · 브랜치 규칙 · 세션 로그 · 리뷰 흐름) → S8 실사 · 설계 → Master 「초안 = 선언한 것만」 → `24571bcc` · `6067c595` · `7cca9079`(REQ-033). 〔함정〕 R3 재현은 쿼리를 본 뒤 응답만 버려야(빌리기 전 ping) · 단언에서 멈춘 시험이 `Running(Live)` 행을 남김 · worktree 에 복사한 `review.py pull` 훅. 상세 = session_2026-10-03_007.md.

### AI 핸드오프 메모 — #243

- **#243 (2026-10-03)** — 코드 `10e68db7` · `6da4346a`(리뷰 005) · `24571bcc` · `6067c595`(S8) · 기록 `d32de75c` · `57f2b482` · `4efd458d` · `5033ae20`(Pulse) · `f0250b44` · `7cca9079` · 마감 커밋. **남은 위험**: 늦은 옛 전송의 순서 경합은 두 실서버로 재현하지 않음(관제 단위 + 대역) · 판정-전환 틈은 DB 트리거로 재현(실제 동시 요청 아님) · `InitFleet` 의 작업양식 집합은 코드 읽기로 확인 · S8 뒤 e2e 는 고친 두 시나리오만 다시 돌림 · 시험 DB 에 `t-` 없는 행이 남으면 이웃 스위트가 실패(이번에 한 번 손으로 지움).

## #247 하베스트 이관분

> project_state 최근 3 세션 규칙(R1)으로 #247 마감 때 옮긴 원문.

### 현재 작업 스트림 — #244 (Pulse)

- **#244 (Pulse)** — TASK-195 P6: 격리 측정(R 75 µs) · 메모리 정책 · 조용한 측정 · 모든 CPU 동시 정지 1 ~ 2.3 ms = 펌웨어 SMI · TPM 끄자 30 분 SMI 0(정황). 상세 = session_2026-10-03_008.md.

### AI 핸드오프 메모 — #245

- **#245 (2026-10-04)** — 코드 `9bb1c71c` · `eea2c4aa` · `e087e9cd` · `3b8e7703` · `8ce6173a` · `0d51d731` · `69ca7abe` · 기록 `6a2e1b3d` · `659ea12e` · `903ef55a` · `b84e402a` · `d5e873a7` · merge `db81d701` · 마감 커밋. **미푸시**(Master: 리뷰 007 뒤). **남은 위험**: 실제 두 서버 경합(늦은 신호 · 세션 교체) 재현 없음 — 판정 · 적용이 한 틱 명령이라는 것은 코드 구조로 · 고치기 전 실패는 변이로만(공유 트리) · forwarder 합치기 루프 · 시작 트랜잭션의 세션 행 삭제 · 정지 화면 폴링 정지는 시험이 약함 · 시험 DB · 개발 DB 에 0096 ~ 0098 적용(파일 바이트 고정).

### 끝난 다음 시작점 — #246 마감

**▶ 다음 (#246 마감 · 2026-10-04)** — ① **리뷰 001 수정**(검증 끝 · 처리 절의 표가 수정안): R5 · R6 = 아래 ②와 한 패스(R6 단계 누적 먼저 → ② → R5 「관제가 끊은 태스크」 집합) · R1 · R2 · **R2b** = 세션 소비자 쪽(솔루션별 commission 직렬화 · 보낸 번호로만 삭제 · `mark_stopped` 한 트랜잭션 · 정지 요청은 Stopping 판정과 같은 읽기 · ADR-084 D1 구현 규칙 한 줄) · R3 = 신호 report 전체 기한(+ pair · witness · handover · agent peers 같은 꼴 확인) · **R4 = Master 결정**(sqlx `[patch.crates-io]` + upstream PR — `Cargo.lock` 변경 · 안 하면 남은 창 기록) · R7 · R8 = **Pulse 몫**(Master 전달 · `watch-stalls.sh` · #244 결론 영향 없음) → ② **관제가 거두는 미션 = 취소 + 사유**(#245 그대로 · conduit `TaskFailed{cancelled}` 의 답 = R5) → ③ **푸시 + CI 한 번**(#246 마감 때 Master 확인 대기 · 미푸시 33 · proto · 마이그레이션 0096 ~ 0098 · 크로스 OS 위험 · 잔여 ≈ 1,196 · 풀런 ≈ 180 ~ 240) → ④ TASK-193 L11 → G2 정합 + 라이브 메인 관제 필수(Q6-2) → 짝 설치본 id(Q5) → M5 → R14 막기 → 강제 승격 → 복구(Q7) → R9 · R17 운영서(Q6) → ⑤ TASK-199 S10 설계(F1 · F2 · B50) · S11(Q9 · F5). **Pulse 몫(Master 가 전달)** = S9 + 로봇 `QuerySafety` · S10 로봇 쪽 핸드셰이크 상태기계 경계 · 리뷰 001 R7 · R8. 결정 상세 = session_2026-10-03_009.md §결정 · session_2026-10-04_001.md.

### #247 중간 다음 시작점(마감 판으로 교체)

**▶ 다음 (#247 · 2026-10-05)** — ~~① 리뷰 001 수정 · ② 관제가 거두는 미션 = 취소 + 사유~~ ✅ #247 → ③ **푸시 + CI 한 번**(Master 확인 대기 · proto · 마이그레이션 0096 ~ 0098 · 크로스 OS 위험 · 잔여 ≈ 1,196 · 풀런 ≈ 180 ~ 240) → ④ TASK-193 L11 → G2 정합 + 라이브 메인 관제 필수(Q6-2) → 짝 설치본 id(Q5) → M5 → R14 막기 → 강제 승격 → 복구(Q7) → R9 · R17 운영서(Q6 · B94 ⓑ 함께) → ⑤ TASK-199 S10 설계(F1 · F2 · B50) · S11(Q9 · F5). ~~Pulse = 리뷰 001 R7 · R8 · S9 + `QuerySafety`~~ ✅ merge `052132b5`(#247 · REQ-038 · 로컬 게이트만 — `Cargo.lock` 변경이나 CI 잔여 부족). **Master 결정(#247)**: ① TPM 끔은 **필수 절차가 아니다** — 이 미니 PC 의 사정이고 제조사마다 같지 않다 · 플랫폼 프로필 · 설치 점검에는 「TPM 켬 / 끔에 따른 SMI · 지터 검증 결과」를 가능하면 넣는다(측정으로 판단) ② 세트 확인 기한 기본값 **200 ms**(모델 설정으로 바꿈) → 둘 다 Pulse 에 전달(같은 파일을 Pulse 가 고치는 중). 경고 필드 코드 4 개는 답 없음 = 기본값 유지. Pulse 다음 = TASK-195 후속(TPM 끔을 설치 점검 · 플랫폼 프로필에 · P7) · S9 꼬리(ISO 출발 전 2 s 신호 · 구역별 자동 재개 금지 · 별개 시스템 어태치먼트 해제 · 실 BMS · protective-stop 배선). 새 알람 코드 8 개 콘솔 번역 · 관제 대응 = B20 때.

### 상태 칸 · 한 줄 상태 — #247 진행 중 판

| 상태 | **Green — #247(2026-10-05) 후반**: Pulse merge 다섯(`052132b5` · `e0737499` · `72cd2573` · `81549d71` · `672320bb`) · 리뷰 2026-10-05 001 처리(R1 · R2 `c454844b` 메인 · R3 ~ R8 Pulse) · REQ-038 · 039 · CI 잔여 ≈ 146(사실상 없음 · 11/1 까지 `[skip ci]`). 전반 =  리뷰 001 처리 — R6 · ② · R5 `30642750`(관제가 거둔 일 = 취소 · 시작 전 취소 = BeforeStart · 끝낸 태스크의 `cancelled` 응답 흡수) · R1 · R2 · R2b `bd3dadb1`(커미셔닝 차례 · 번호로만 삭제 · 정지는 Stopping 과 번호를 한 번에) · R3 `450a71d0`(호출 전체 기한 + 박동 · 증인 · 인계 · agent 같은 꼴) · R4 = 패치 안 함(Master · `61a17353` 주석 · B94) · R7 · R8 = Pulse 진행 중 — clippy 0 · Solution 505 / 0 · 관제 675 / 0 · agent 169 / 0 · e2e 미실행 · **미푸시 37 + 기록**(CI 한 번 = Master 확인 대기) / #246 이전 = [state_archive.md](state_archive.md) §세션 색인 |

**Build Phase — #247(2026-10-05): 리뷰 001 처리 끝(`30642750` · `bd3dadb1` · `450a71d0` · `61a17353` · ADR-084 D1 소비자 규칙 · REQ-037) — Master 「R4 = 패치하지 않음(B)」 · 이월 B94 / #246: 리뷰 007 · 리뷰 001 검증 / #245: ADR-084 · 리뷰 006.**

### AI 핸드오프 메모 — #246

- **#246 (2026-10-04)** — 코드 `58b7b84f` · `f03c14df` · `398f47d1` · `7e4d360d` · 기록 `e86fdc64` · `215a4bd6` · 마감 커밋. **미푸시 33**(Master 확인 대기). **남은 위험**: R1 · R2 의 동시 요청 경합은 트리거 · SQL 로 틈만 재현(두 연결 barrier 없음) · 「PUT 이 먼저 잠근」 순서는 잠금 규칙으로만 · R3 경고의 키 이름(`label` · `removed`)이 화면에 원문 · e2e 미실행(게이트 목록은 데이터 구동) · 리뷰 001 은 검증만.

### 끝난 다음 시작점 — #252 마감

**▶ 다음 (#252 마감 · 2026-10-05)** — ⓪ **게이트 한 번**(전체 범위 — `gates.py --skip client` · 로봇 서버 기본 끔 clippy · `cargo test --workspace` · DB 주소 셋 내보내기 · 클라이언트는 #252 에 통과) → **푸시**(`[skip ci]` · CI 잔여 ≈ 146 · 다음 정기 10/16) → Master 에게 「REQ-040 리뷰 시작 가능」 → ① REQ-040 리뷰 보고서 처리(Pulse 몫은 Pulse) → ② TASK-193 **e2e G2 정합** + 라이브 메인 관제 필수 → 짝 설치본 id → M5 → R14 → 강제 승격 → 복구 → R9 · R17 · ③ TASK-199 S10 설계(F1 · F2 · B50) · S11. Pulse 다음 = TASK-195 후속 · S9 꼬리. 이번 세션 = P7 · 배선 · 리뷰 003 R1 ~ R4 · 가상 BMS merge(`60213d8e` · `68c71df2` · `a0817545` · `121f45c3`) · 리뷰 002 R1 · R2(`9064ab92`) · 리뷰 003 R5(`c1cdf0c4` · `e81e4857`) · **TASK-193 L11 ✅**(복제 계약 `3bbe6a6e` · 화면 `c736cbb3`) · B97 ~ B99 · REQ-040. e2e 는 `solution-serve-test` 하나만(실 관제를 띄우면 `fleet-monitor.spec` 이력 시험 실패). 결정 상세 = session_2026-10-05_006.md.

### 끝난 다음 시작점 — #253 마감

**▶ 다음 (#253 마감 · 2026-10-06)** — ⓪ **`pulse/pio-device` 반입**(2 커밋 · `start-warning` 위 — 이미 merge 됨) + Pulse 의 `TASK-199_S10_design.md` §7 커밋 확인 → 범위 게이트(장치 크레이트 = fmt · clippy 둘 · 로봇 서버 기본 끔 · Linux `probe-runtime` · `cargo test --workspace` · 메모리 `local-gates`) → 푸시(`[skip ci]`) → ① REQ-041 · REQ-042 리뷰 보고서 처리(Pulse 몫 = ㊷ ~ ㊿ · (51) ~ (56)) → ② **TASK-199 S10 N1 계약**(ADR-085 D1 ~ D17 — conduit `DispatchRequest` `target` · `equipment`(풀린 규약 · 도킹 목표 · 허용 오차) · 구조화된 실패 · 상태 보고 짐 센서 · 월드팩 `protocols` · 포트 규약 `executor` · 신호 `role` · 단계 `action` · 로봇 능력 `pio_rf` / `pio_ir`) → N2 Solution → N4 관제 → N5 시뮬레이션 한 경로(Pulse = N3 실행기 · §7) → ③ TASK-193 짝 설치본 id(§23 Q5) → M5 드릴 → R14 → 강제 승격 → 복구 → R9 · R17 · ④ TASK-197 A2(크래시 루프 되돌림 + 한 번의 죽음 보고) · TASK-199 S11. 세션 번호: Pulse #254 · #255 → 다음 메인 = **#256**(새 로그 전 그날 폴더와 Pulse 기록을 다시 본다 · Master 께 여쭐 질문은 Pulse 로그에 같은 질문이 이미 갔는지 먼저). e2e 는 빈 DB 로도 돈다(시드가 대역 설치본으로 데모 라이브를 만든다). 결정 상세 = session_2026-10-06_001.md.
