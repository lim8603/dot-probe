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
| 팀 규모 | 소규모(1인 + AI 3역할) |
| 협업 모드 | Active(Task 할당 완료) |
| 협업 실행 모드 | **solo** (Master 1인이 Forge/Lux/Sage 좌석 겸임 — 좌석 정의 유지, 역할별 부기 생략. F-06) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-007 Solution Client(In Progress) · MS-005 Fleet · MS-008 오더·SW 축** — 병행. 현황 · 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) |
| 활성 Task | **TASK-199 ADR 빈 가지 메우기(#237 · In Progress — S1 · S2 Done = 인터럽트 · 태스크 끝 · 교통 재전송(Am.2) · 침묵한 로봇 Offline · 관제 설정(Am.3) · 다음 S3 운영 꺼짐 전달)** / **TASK-197 에이전트 = 수행자(ADR-083 · #229)** — A0 `Exec` · A1 옛 주 DB 판정 → 감시자 Done(드릴 34/34 #230) · 다음 A2 · A2-w · A3 · A4 · A5 / **TASK-193 부팅 · 종료 시퀀스 · 이중화(#218)** — §22 라이브 전환 · 관제 인계 N1~N4 Done(#231 · ADR-082 D9 — 콘솔 L11 = 디자인 요청 35) · R0~R4 · R7 · R8 · R12 · R16(#224 전환 알람) · **R10a · R11a · R10b-1(#225 주소 둘 · 멈춤 울타리 · 동기 복제 실측 · 감시자 리스) · R10b-2 · R11b(#226 박동 · 동기 목록) · R11c(#227 옛 주 DB 자동 복귀)** Done · **B90 관제 여럿(ADR-082) M1~M4 Done(#227 · #228 — M4 = 콘솔 관제 칸 · 상세 카드 · 층마다가 아닌 라이브마다 관제 연결) · M5 드릴 · 관제 모니터 스펙 G2 정합** (실행 기록 · 부팅 단계 · 인계 요청 · 종료 시퀀스 · 에이전트 재기동 · 부팅 격리 · 로컬 스택 드릴 셋 · R7 원장 활성 리스 · ⓪ 대기 #222 · ADR-081 · **R8 대기 하위 축 · `respawn_exit_codes`(ADR-048 Am.4) · 이중화 드릴 22/22 #223**) · **④ TASK-195 P1~P4 Done**(#220 · #221 — 잠금 0 · 절대 기한 · `rtrb` 큐 · 알람 카탈로그 + 비트맵 · 할당 가드 · clippy 금지 목록 · 리뷰 REQ-007) · 남은 P5~P7 = 실물 PC 뒤 · PROP-002 D1 · D2 · D3 Done(#220 · #219) · TASK-196 Done(L1~L4) · **TASK-194** 시간 동기화 T0 · T1 · T3 Done(#221 · 재기 · 솔루션이 책임지는 맞추기 ADR-080 · 에이전트 등록 ADR-047 Am.2) · 남은 것 = T2 화면(회신 32 반입 #222 · 구현 대기) · T4 실 서비스 드릴 · **TASK-195** PREEMPT_RT(ADR-078) Planned · **TASK-169** S0~S6 Done · 백엔드 전부(#221) · 남은 화면 둘 = 디자인 회신 31 반입(#222) · 구현 대기. 스케줄 = §다음 시작점. 상세 = §활성 Task 요약 |
| 상태 | **Green — #237(2026-10-03)**: 관제 610(`PROBE_REQUIRE_DB=1` · `--features serve,insecure-plaintext` · `--no-fail-fast` — 새 18: S2 15 · 리뷰 3) · conduit 27 · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · tsc · eslint · vitest 410 · e2e 143 통과 / 1 skip(7.1분) · 변이 12 모두 잡힘 · 리뷰 테스트 셋은 옛 코드 실패 확인 / **#236(2026-10-02)**: 관제 592(`PROBE_REQUIRE_DB=1` · `--features serve` · `--no-fail-fast` — 새 7: 세션 2 · 코어 3 · 드릴 2) · conduit 27(새 6 — 세 전송의 인터럽트 왕복 · 거절 · 무응답 · 모르는 kind) · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · `cargo deny` · 변이 셋 잡힘 · 차단기 테스트는 옛 코드 실패 확인 / **#235(2026-10-02)**: CI 풀런 셋 — 셋째 `37011252475` 여섯 잡 모두 통과(#232 ~ #235 코드 세 OS 검증) · 관제 585(`PROBE_REQUIRE_DB=1` · `--features serve` · `--no-fail-fast`) · `probe-tls`(발급 CLI 3 포함) · `fleet-serve` 바이너리 21 · `probe-runtime` 152 · 에이전트 스위트 Linux 컨테이너 `--no-fail-fast` · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · 관제 문서 빌드 · 새 테스트 모두 옛 코드 실패 확인 · 변이(소켓 상속 · 경합 자기 점검) · `review.py` 왕복 14 |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-10-03 (#237 마감 · [세션로그](../members/lim8603/workspace/session_logs/session_2026-10-03_001.md)) — 지난 세션 = [state_archive.md §세션 색인](state_archive.md#세션-색인) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-10-03_001.md (#237) · session_2026-10-02_002.md (#236) · session_2026-10-02_001.md (#235) |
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

**Build Phase — #237(2026-10-03): TASK-199 S2 Done — 침묵한 로봇이 Offline 이 된다(conduit 박동 1 s · 보고 나이 판정 · `robot_comms_lost` · 든 작업은 그 로봇에 · 액터 panic 보호) · 판정 시간 = 관제 설정(Master: 기본 10 s · 화면에서 변경 — 관제 DB 저장 · 보존 설정도 같은 표로) · 리뷰 2026-10-03 001(REQ-023 회신) 실결함 4 처리 · REQ-024. 다음 = S3. / #236(2026-10-02): TASK-199 S1 Done — conduit 계약에 인터럽트 · 태스크 끝 · `paused`(ADR-052 Am.2) · 세 어댑터가 실제로 보내고 답을 기다림 · 전달 못 한 교통 Pause/Resume 은 다음 틱에 다시 · 곁가지 실결함 = 관제가 끝낸 태스크를 차단기 실패로 세던 것 · B79 · 감사 H3 종결 · REQ-023. 다음 = S2(판정 시간은 브리핑 때 Master 에게 묻는다). / #235(2026-10-02): 리뷰 셋 처리(2026-09-30 002 · 2026-10-02 001 · 002 — 실결함 6 + 주석 1: 반쪽 CA · 점유된 브로커 포트 · 멈춘 기록기 · 거절 주문과 관문 · 한 틱의 같은 취소 · 없는 주문의 취소) · 리셋 뒤 CI 풀런 셋으로 #232 ~ #235 세 OS 검증(드러난 실패 넷은 모두 테스트 쪽) · 리뷰 좌석이 처리 전 보고서를 정정할 수 있게(`review.py`) · **CI 정기 = 2주마다(Master)** · REQ-022 회신까지 받아 리뷰 대기 없음.**

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **#237** — 브리핑 → Master 「기본 10초 · 옵션 · 관제 설정 UI 에서 변경」 → S2 실사(Explore) · 설계 그림 `TASK-199_S2_design.md` → Master 「관제 설정(권고 A) · 기존 관용구로」 → 박동 `7df18629` · 판정 · 설정 저장소 · 액터 보호 · 리뷰 R2 `5f7c7f2c` · 콘솔 `a56314c4` → 세션 도중 리뷰 2026-10-03 001 도착(07:26) · 데스크탑 세션의 TASK-195 P5 커밋 `4bc05efb` → R1 · R3 · R4 테스트 먼저(셋 다 옛 코드 실패) → `95e8bbed` → 게이트 · e2e → REQ-024. 〔함정〕 Windows 경로 `src/x` 와 `src\x` 가 dict 키로 갈려 같은 파일을 두 번 고친 분할 스크립트 · 스테이징해 둔 blob 이 다른 커밋에 딸려 감(커밋 전 `git diff --cached --stat`) · fmt 뒤에는 텍스트 앵커가 어긋난다 · 열리는 중인 MUI 다이얼로그를 찍으면 반투명.
- **#236** — 브리핑 → Master 「TASK-199 는 논의 없이 진행 가능해?」(조각별 결정 필요 여부: S1 · S3 · S4 · S5 · S6 · S9 · S11 없음 · S2 판정 시간 · S7 · S8 · S10) → 「진행하자」 → S1 실사(Explore) · 설계 그림 `TASK-199_S1_design.md` → proto · 어댑터 셋 · 최소 로봇 `150308f2` · 차단기 곁가지 결함 `eb115492`(옛 코드 6 실패 먼저) · 관제 재무장 · 드릴 `76b68168` → 변이 셋 · 스위트 592 → 기록 `55dd2435` · REQ-023 `504bcaf2` → Master 「피곤 — 마무리, 내일 브리핑 때 물어봐」. 〔함정〕 gRPC 어댑터에서 `tokio::time::timeout` 을 런타임 밖에서 만들면 패닉 · gRPC 어댑터는 자기 런타임 `block_on` 이라 관제 액터 안에서 못 씀(관제 드릴 = 허브 + MQTT) · clippy 함수 길이 100 줄 → 반응 루프를 `Reactor` · 수신 분기를 `Inbound` 로.
- **#235** — 브리핑(리뷰 002 미처리 · CI 리셋 도래 · `target/` 26 GB) → Master 「리뷰 처리 · CI 풀런 · 같은 보고서 정정은 되게」 → R1 `2feb4f0b`(반쪽 CA — 지적보다 넓음: `--host` · `--reissue` 도 덮었다) · R2 `f475bbfe`(점유 포트 — rumqttd 가 바인드 실패를 알리지 않는다) · `review.py` 정정 `4264f4f8`(경계 = 처리 절 전 · `docs(sage):` 커밋만 · `git cherry`) → 풀런 1(Windows 통과 · ubuntu `discovery_socket` · macOS 비상정지 테스트 실패) → Linux 컨테이너 재현(discovery 재현 안 됨 · 가려졌던 `exec_file` 이 `/bin/kill` 이 없어 실패) → `4f165e98` · `0f17aba8` → 풀런 2(ubuntu · macOS 통과 · Windows 경합 테스트 자기 점검) → `bbddae33` → 리뷰 2026-10-02 001(REQ-021 정식 회신) 확인 · 요청 닫힘 판정 결함 `4120d7e6` → 처리 R1~R4 `f8e1af80` · `0fa806de` · `e1d93be1` · REQ-022 → 풀런 3 초록(수동 실행) → 리뷰 2026-10-02 002(주석 1) `b443de00` → Master 「CI 2주마다 · 다음 16일쯤」 진입점 넷. 〔함정〕 커밋 **본문**의 마커 문자열도 CI 를 끈다 · cargo 는 첫 실패 바이너리에서 멈춰 뒤 스위트를 가린다(CI 에서도) · 테스트 도우미가 외부 `kill` 에 기대면 슬림 이미지에서 거짓 실패 · 선언 사이에 함수를 끼우면 앞 문서 주석이 밀린다.
- 그 이전 = [state_archive.md §세션 색인](state_archive.md#세션-색인) (세션마다 한 줄 + 원문 위치).

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **PROP-003** | **프로토콜 적합 · 배선 공백 (D1~D5 구현)** | Forge + Sage | **In Progress (#216)** | 2026-09-25 (#216) | ① 정지 순서 둘째 조각 = 에이전트 우회(관제 응답 없음의 원인 판정 · 전제 P1 Solution 이 관제 설치본을 안다 · P2 Fleet `ManagedSoftwareService` — Master 계획: Fleet 이 에이전트에 호스트 자원을 주기적으로 물어 하트비트 · Solution 이 관제 SW 목록을 에이전트에 넘김) ② 콘솔 표시(예약 상태 · 철회 · 정지 모드 · 정지 확정 · 막는 미션) 디자인 요청. 근거 = [PROP-003](../members/lim8603/proposals/PROP-003_protocol_fit_and_wiring_gaps.md) · ADR-039 Am.4 · ADR-051 Am.1 · ADR-070 Am.3 |
| **TASK-134 · 135** | **교통 막힘 (RSK-013)** | Forge + Sage | **Planned — 보류 (#233 Master)** | 2026-09-30 (#233) | Master #233: 「리스크가 아니라 관제 정책 — 아직 논의할 MS · TASK 까지 못 갔다 · 이야기에 따라 MS 하나가 될 수 있다 · 일정에서 확인하고 다시」. 착수하지 않는다. 실사 자료(막힘의 모양 넷 · 있는 재료 · 질문 넷) = [TASK-134_design.md](../04_implementation/tasks/TASK-134_design.md) — 정책 논의 때 재료로만 쓴다 |
| **TASK-199** | **ADR 빈 가지 메우기 (급한 것 당김)** | Forge + Sage | **In Progress (#237) — S1 · S2 Done** | 2026-10-03 (#237) | ~~S1 = H3 + B79~~ ✅ #236 → ~~S2 연결 끊김~~ ✅ #237(`7df18629` · `5f7c7f2c` · `a56314c4` · ADR-052 Am.3 · ADR-056 Am. · 리뷰 처리 `95e8bbed` · REQ-024) → **S3 운영 꺼짐 전달 → S4 원장 장애 알람 → S5 작업 대상 판정 → S6 재시작 뒤 교통 경로 → S7 SW 업데이트 실패 → S8 승격 · 고정(B85 결정 필요) → S9 로봇 안전 입력 → S10 설비 규약 실행(설계) → S11 우선순위. 근거 = [TASK-199.md](../04_implementation/tasks/TASK-199.md) · [감사](adr_gap_audit_2026-09-29.md) |
| **TASK-197** | **에이전트 = 수행자 (표준 동작 · 얼림)** | Forge + Sage | **In Progress (#230) — A0 · A1 Done** | 2026-09-28 (#230) | A1 게이트 = 드릴 `r11c_rejoin.py` 34/34(#230). 다음 = TASK-193 §22 · M5 · R9 → A2(크래시 루프 되돌림 → Solution) · A2-w(안전해질 때까지 기다리는 설치) → A3(시간 → 호스트 키트 · T4 전) → A4(제거 · 정리 · 파일 보내기 · 스케줄) → A5(얼림). 근거 = [TASK-197.md](../04_implementation/tasks/TASK-197.md) · ADR-083 |
| **TASK-193** | **Fleet 부팅 시퀀스 · 종료 시퀀스 · 이중화** | Forge + Sage | **In Progress (#231) — §22 N1~N4 Done · R0~R4 · R7 · R8 · R12 · R16 · R10a · R11a · R10b-1 · R10b-2 · R11b · R11c Done · B90 M1~M4 Done · R15 ◐** | 2026-09-28 (#231) | 다음 = **§22 콘솔 L11**(회신 35 반입 #232 · 계약 없음 — 배지 · 「실행 중 솔루션」 · 「실시간」 · 복제 안내 · 물려받음) → 관제 모니터 e2e 스펙 G2 정합 → **B90 M5 드릴** → **R9 배포 문서**(`FLEET_DB_*` 포함) → **R17 `docs/manual/` 이중화 설명서** · R5 · R6. 근거 = [TASK-193.md](../04_implementation/tasks/TASK-193.md) §20 · §21 · §22 · ADR-082 |
| **TASK-194** | **시간 동기화 (Solution · 관제 · 로봇)** | Forge + Sage | **In Progress (#221) — T0 · T1 · T3 Done** | 2026-09-26 (#221) | T2 콘솔 = 디자인 요청 32 · T4 실 서비스 드릴 = 스케줄 ⑥. 근거 = [TASK-194.md](../04_implementation/tasks/TASK-194.md) |
| **TASK-169** | **운반물 보유 잠금 = PROP-007 구현 (예외 대기 · 짐 위치 보고 · 사람 종결)** | Forge + Lux | **In Progress (#221) — S0~S6 Done · 백엔드 전부 Done** | 2026-09-26 (#221) | 남은 것 = 화면 둘(「다시 운반」 입구 · 사유 통계) — 디자인 요청 31 회신 뒤. #221 = S4b 조작 입구 미션(`846d8121`) · S5 콘솔 + PROP-003 콘솔 · 현장 옵션(`policy_json`) · 다시 운반 · 원장 집계 · S6 문서. 설계 = [TASK-169_design.md](../04_implementation/tasks/TASK-169_design.md) |
| **TASK-191** | **자가 등록 + 관리자 활성화** | Forge + Lux + Sage | **Planned (#212)** | 2026-09-24 (#212) | #140 확정 정책(Inactive 로 등록 · developer/administrator 가 사용자 화면에서 역할 · 조직과 함께 활성화)이 Task 없이 비어 있었다. 등록 API · Inactive 로그인 차단 · 활성화 API · `/signup` · 목록 「대기」. 근거 = [tasks/TASK-191.md](../04_implementation/tasks/TASK-191.md) |
| **TASK-165** | **승격 게이트 정직화 (검사 목록 · 현장 규칙 · 시뮬 결선)** | Forge + Lux | **In Progress (#211) — S0~S4 Done** | 2026-09-22 (#211) | S5 = 시뮬 결선(MS-006 · TASK-134 대기)만 남았다. 카탈로그 23. 근거 = [ADR-075](../03_design_artifacts/adrs/ADR-075_Promotion_Gate_Is_A_Check_List.md) · [tasks/TASK-165.md](../04_implementation/tasks/TASK-165.md) |
| **TASK-060** | **관제 뷰 (실시간 맵 · KPI 스트립 · 되감기)** | Lux | **In Progress (트리거 대기)** | 2026-08-04 (#134) | 슬라이스 1~2 + 되감기 재생기(ADR-042) + 툴바 검색(B74 · #210) Done. 잔여 = 복수 라이브 + 검색(IA-Q6) · 실시간 KPI · WebRTC(TASK-106) |
| **TASK-059** | **레이아웃 편집기 (CAD 임포트 · Zone/Route 편집)** | Lux | **In Progress** | 2026-07-25 (#107) | 059A · 059B-A · 059B-B tracer Done(#099·#100·#107). 잔여 슬라이스는 트리거 대기 |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | Forge | **In Progress** | 2026-07-21 (#104) | ①~④ Done. **⑤ 분리 이월** — 첫 실어댑터 착수 전 |

> 완료 행은 이 표에서 퇴장한다(#218: TASK-190(#214) · #213: TASK-189 · #209: TASK-175(#205) · TASK-180(#198) · TASK-181(#198) · TASK-183(#198) · TASK-182(#198) · TASK-178(#199) · TASK-179(#198) · TASK-064(#157) · TASK-160(#165) · TASK-166(#148) · TASK-161(#141) · TASK-066(#159) · TASK-058E(#092) → 원문 `#209 다이어트 이관분`). 현재 상태 SSOT = [task_registry.md](../04_implementation/task_registry.md) · 전수 현황 = [work_status_snapshot.md](work_status_snapshot.md).

- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`. `담당` · `상태` · `마지막 갱신일` · `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점

> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**✅ Docker 티어 분리 (#221 Master)** — data tier(`probe-data-tier`) + **execution tier**(`probe-execution-tier` · `deploy/docker-compose.execution.yml`). test tier 는 두지 않는다 — Linux 테스트 · 드릴은 execution tier 의 `linux-build`(프로필 `tools` · `run --rm`)가 맡는다. 백업 관제 + 에이전트 · 주행 서버 + 에이전트는 TASK-193 R8 · B43 때 이 파일에 서비스로 얹는다. 옛 `probe-rt-drill` 컨테이너 · `probe-rt-target` 볼륨은 Master 가 지웠다(#221).

**▶ 다음 (#237 · 2026-10-03)** — **TASK-199 S2 Done**(판정 시간 = Master 「기본 10 s · 관제 설정에서 변경」 → 관제 뷰 기어 「관제 설정」 · `/config/comms` · 관제 DB `ledger.fleet_settings`). 리뷰 2026-10-03 001 처리 끝(R1 ~ R4 실결함). ⏰ **오늘(10/03) 저녁 · 밤에 CI 풀런**(Master #237 — 새 드릴의 3 s 판정 · 1 s 박동이 느린 러너에서 흔들리는지 · `gh workflow run ci.yml --ref develop` · 약 180~240 환산분 · 잔여 ≈ 1,370) — 그 세션이 먼저 꺼낸다. **다음 세션 = S3 운영 꺼짐 전달로 바로 시작**(Master #237 · 결정 필요 없음) → S4 원장 장애 알람 → S5 · S6 · 사이에 TASK-193 §22 L11 콘솔 · e2e G2 · M5 드릴. 리뷰 대기 = **REQ-024**. 아래 #236 문단의 「S2 판정 시간을 묻는다」는 끝났다.

**▶ 다음 (#236 · 2026-10-02)** — ❓ **브리핑 때 Master 에게 먼저 묻는다(#236 Master 「내일 브리핑할 때 물어봐줘」)**: TASK-199 S2 의 **Offline 판정 시간**(로봇 보고가 끊긴 뒤 몇 초에 Offline + `robot_comms_lost` 알람인가) — 기본값을 근거와 함께 제안하고 확인받은 뒤 S2 착수. **TASK-199 S1 Done**: conduit 계약에 인터럽트 rpc/토픽 · 태스크 끝 사건 · `paused` · 세 어댑터가 실제로 보내고 답을 기다림(거절 = `Rejected` · 2 s 무응답 = 오류) · 최소 로봇이 네 인터럽트 처리 · 전달 못 한 교통 Pause/Resume 은 다음 틱에 다시 · 곁가지 실결함 = 관제가 끝낸 태스크를 차단기 실패로 세던 것(stub 에도). 관제 592(`PROBE_REQUIRE_DB=1` · `--features serve`) · conduit 27 · 변이 셋 잡힘. 다음 = **S2 연결 끊김**(Offline 판정 시간 기본값을 제안해 Master 확인) · 사이에 TASK-193 §22 L11 콘솔 · e2e G2 · M5 드릴. 리뷰 대기 = **REQ-023**. 아래 #235 문단의 「TASK-199 S1」 은 끝났다.

**▶ 다음 (#235 · 2026-10-02)** — 리뷰 셋(2026-09-30 002 · 2026-10-02 001 · 002) 처리 끝 · 실결함 6 + 주석 규칙 1 수정 · REQ-022 도 회신을 받아 닫혔다(리뷰 대기 없음). **CI 초록**: 풀런 셋(≈ 210 + 237 + 181 환산분) — 셋째(`37011252475` · `07225815` · 수동 실행)가 여섯 잡 모두 통과해 #232 ~ #235 코드가 세 OS 에서 검증됐다(드러난 실패 넷은 모두 테스트 쪽). 그 뒤는 주석 한 줄(`b443de00`)뿐이다. 그다음 말로 정할 것 둘(#233 이월): ① **교통 정책의 일정상 자리** — TASK-134 · 135 는 리스크 처리가 아니라 관제 정책 논의이고 마일스톤 하나가 될 수 있다(Master) · 일정(milestone_registry)에서 자리를 확인해 다시 이야기한다 · 재료 = [TASK-134_design.md](../04_implementation/tasks/TASK-134_design.md)(확정 아님) ② **타사 VDA5050 로봇 = 로봇 곁 중계** 쪽으로 고민(rumqttd 패치 없음 · 예외 없음 · 3.0 이상만 · 기본 토픽형 `/tenants/{로봇}/{topic}`) — 설계 자리는 TASK-142 · 재료 = [TASK-200.md](../04_implementation/tasks/TASK-200.md) §6. 구현 순서는 그대로 **TASK-199 S1 = H3 + B79**(conduit 인터럽트 rpc · 토픽 · 교통 Pause/Resume · 태스크 실패 · 취소 신호 · 교차로 드릴 — 새 토픽은 `/tenants/{로봇}/conduit/…` 아래 · `HubConduitAdapter::interrupt` 도 함께) · 사이에 **TASK-193 §22 L11 콘솔**(회신 35 반입 `9e8f319a` · 계약 없음) · e2e G2 정합 · M5 드릴. 리뷰 대기 = 없음 · REQ-019 ~ 022 는 닫혔다(리뷰 2026-09-30 001 · 002 · 2026-10-02 001 · 002 — 처리 #234 · #235). **`target/` 기준(#233 확정)**: 게이트 한 바퀴 + TLS 스택 빌드 뒤 20.0 GiB → 경고선 60 GB · 정리 = `cargo clean`(진입점 넷 · `deploy/doctor.ps1`).

**▶ 다음 (#219 · 스케줄 확정 · #220 갱신)** = ② ~~TASK-193 R4 · R12~~ ✅(#219) → ~~**TASK-196** 알람 · 거부 사유 · 임무 이름을 사용자 언어로~~ ✅(#219 L1~L4) → ~~③ PROP-002 D1 = A안~~ ✅(#220 공용 임시 DB 도우미 `scratch_database()` · 두 테스트) → **④ TASK-195** ~~P1 실사 · P2 프로세스 설정~~ ✅(#220) → ~~P3 · P4~~ ✅(#221 · 리뷰 REQ-007) ⑤ TASK-169 나머지(~~S4b 조작 입구 = 미션~~ ✅ · ~~S5 콘솔 + PROP-003 콘솔~~ ✅ · ~~`policy_json` · 「다시 운반」 · 원장 집계 · S6 문서~~ ✅ #221 → 화면 둘 = 회신 31 반입 #222 · 계약 `redirect` 함께) ⑥ TASK-194 ~~T1 · T3a~T3e~~ ✅(#221 · ADR-080 · ADR-047 Am.2 등록 절차) → T2 콘솔(회신 32 반입 #222 · 계약 `stale_after_ms` 함께) · T4 드릴(실 chrony · w32time · 관리자 권한) · REQ-007 리뷰 실결함 4 ✅(#221) ⑦ TASK-193 이중화(~~R7 활성 리스~~ ✅ #222 · ~~R8 드릴~~ ✅ #223 · R15 ◐(`d071256c` K1 · K2 · K3 · K4 알람 · K6 — 남음 K4 정리 경로 · K5 · 짝 관리 화면 · 드릴) · ~~R16 전환 알람~~ ✅ #224 · R15 K4 뒷부분 ✅ #224(콘솔 = 디자인 요청 33) · ~~R10a 주소 둘 · 멈춤 울타리 · R11a 동기 복제 실측 · R10b-1 감시자 리스~~ ✅ #225 · ~~R10b-2 · R11b~~ ✅ #226 · ~~R11c~~ ✅ #227 · B90 ◐ #228(ADR-082 · M1~M4 ✅ · D8 솔루션 = 배경 하나) · **다음 = §22 라이브 전환 · 관제 인계 설계(Master) · 관제 모니터 스펙 G2 정합 · M5 드릴 → R9 배포 문서 → R17 설명서** · R13 · R14 · R15 남음 = K5 안내(R9) · 짝 관리 화면(R6) · 「B 만 새 버전」 드릴) ⑧ TASK-195 P5~P7(Master 실물 PC 뒤) · 뒤 = TASK-191 · 192 · PROP-002 D4/D6 · PROP-003 정지 순서 둘째 조각(R4 · R12 와 한 길) · PROP-004 = MS-014(트리거 = 첫 현장 파일럿).

상시 —
💬 **비교 · 배포 · 관제 규칙은 묶어서 나중에 = B60** (Master #198) — 기본 기능이 어느 정도 완료되면 한 번에 재검토한다.
⚠ **화면 작업 방침(#198 Master)** — 시안은 참고로만 쓰고 **계약과 기존 관용구를 우선**한다. 통일성 · 깔끔함 판단은 AI 몫으로 위임됐다(「반드시 시안대로 안 해도 되니 더 나아지게」).
⏰ **CI(Master #186 · #208 · #235)**: 10월 잔여 ≈ 1,370 환산분(#235 풀런 셋 뒤 · 실측 한 번 ≈ 180~240 · 마커 문자열은 커밋 본문에 설명으로도 쓰지 않는다 — 본문에서도 CI 가 꺼진다). `.github/` 변경 중 `solution-db` 잡(09-20 SIGBUS 대응 · `PROBE_TEST_MDNS` 포함) · `security.yml` 은 #235 에 초록. 아직 안 돈 것 = `only` 입력의 `rust-linux` 갈래.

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

**지금 지시만 하면 착수 가능 (트리거 없음)**

종결 목록: A1(#111) · A7(#112) · A8(#113) · A8-원안(#113) · A2(#112) · A3(#113) · A10(#115) · A10-원안(#113) · A11(#114) · A11-원안(#113) · A9(#115) · A9-원안(#110) · A4-a(#114) · A4-b(#113) · A5(#110) · A6(#114)

**트리거 대기 (도래 시 해당 세션이 흡수)**

| # | 항목 | 트리거 | 출처 |
|---|------|--------|------|
| **B1** | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | 첫 실어댑터(TASK-142) 전 | #104 |
| **B2** | **실드라이버 전 묶음** — ports 생성자 `non_exhaustive` ~15곳(서드파티 유입 경로가 생길 때 · B41) · 센서 출력 struct 생성자(시뮬 센서 합성 계층과 함께) · TASK-104 실충전 후속(벤더 사양 필요). ①② 는 #171 · #175 에 끝났다 | 첫 실드라이버/실어댑터 착수 전 — 트립와이어 `plugin_inventory.rs` | #104 → #175 |
| **B4** | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| **B5** | TASK-146 모델 상세화(분기 · 동기 DAG · 파라미터 슬롯 · 미션 프리뷰) + PackRef Approved 서버 검증 — 모델이 순차 배열인 동안 그릴 것이 없다 | 작업양식 모델을 순차 배열 밖으로 넓힐 때 | #096 → #111 |
| **B13** | **설비 설치 유닛 2-tier** — SW 쪽은 `SwInstance`(ADR-046)로 해소, 설비 쪽은 같은 형상이 선례 | 설비 설치 유닛 계약이 생길 때 | #089 → #141 |
| **B6** | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| **B7** | TASK-156 로봇↔CAD 프레임 정합(ADR-027) + 후속(무효 정합 품질 강등 · 동적 드리프트 · 3D) | MS-012 착수 시 | #106 |
| **B8** | **PDF 배경 임포트** — Rust 네이티브 렌더러가 없어 pdfium 계열 동봉 = 배포 형상 결정이 선행 | 배포 형상 결정 뒤 | #107 → #108 |
| **B10** | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — `storage_path` 가 절대 경로라 루트 이동 = DB 전량 UPDATE(이관 때 상대 경로로) · `storages/rewind/` MCAP(~1.3 MB/h)도 같은 소비자 | 배포 형상 확정 시 | #107 → #134 |
| **B12** | **`SyncFleet` 나머지 scope** — ⚡ `world` 해소(#215 · #216 · ADR-039 Am.4). 남은 것 = `equipments`(플릿에 설비 개념) · `policy`(첫 소비자 = TASK-169 현장 옵션(#221) — `InitFleet` 으로 온다. `SyncFleet` 정책 scope 는 운영 중 정책 편집이 생길 때) | scope 별 소비자 도래 시 | #109 → #217 |
| **B14** | **측위 프로파일 구현**(ADR-031 Accepted · 8덩어리: 엔티티 · 로봇 개체 참조 · SE(2) 추정 · 정합 아티팩트 · 제어점 UX · 측위 맵 배포(MS-008) · stale 결선 · 파이프라인 적용). 미루는 이유 = 소비처 없는 화면 · FK 가 먼저 생긴다 | ⓐ 시뮬레이터 측위 오차 모델 도입 또는 ⓑ 첫 실로봇 — 먼저 오는 쪽 | #113 → #115 |
| **B15** | **TASK-134 고급 traffic + TASK-135 재계획**(priority · 예약 lookahead · head-on 회피 · 이동 중 재계획 — RSK-013) | head-on 데드락이 실제로 도래하거나 MS-005 post-MVP 지시 | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(6가지 규칙 공존) — 서버 개명 + `gen:api` + 클라 일괄 | 릴리즈 1.0.0 전 계약 정리 시 | #097 → #117 |
| **B18** | **관제 설정(기어) 다이얼로그** — 자리만 예약 · 시안 선행(JIT) | 레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때 | #121 |
| **B21** | 거부 5종을 **원인**(세계 · 로봇 조작)으로 만든다 — 판정자는 ADR-034 로 섰고 원인 쪽은 🔼 TASK-163 · 164 로 승격. 근거 기록 | → TASK-163 · 164 | #123 → #141 |
| **B22** | **관제 되감기 배속 라벨** — `1× 2× 4×` 가 sim 배속으로 읽힌다 · 화면 라벨만 | 관제 화면 손질 라운드 | #123 |
| **B20** | **알람 발행자 부재** — `AlarmRaised/Cleared/EmergencyTriggered` 런타임 발행자 없음 → 「현재 활성 알람」 불성립. ⚡ 로봇 fault 축(#167~#169 · ADR-054 · 055)이 절반을 세웠다 · ⚡ **#220 ADR-079 가 로봇 쪽 해소 경로** · ⚡ **#221 로봇 쪽 발행자 성립**(카탈로그 51 · 비트맵 · 코드마다 `AlarmRaised` / `AlarmCleared` 한 번 · `d23b9ff7`) → 남은 것 = Fleet `AlarmManager` 로 보고(ADR-079 ④) | 시뮬레이터 고장 시나리오 또는 첫 실어댑터(B2) | #122 |
| **B23** | **JWT 검증 3중복**(Solution · Fleet · order-sim) → 공용 크레이트 — 검증기 코어만 | 네 번째 소비자 또는 비대칭 키 전환 | #124 |
| **B24-원안** | 낱말은 B24 로 「작업양식」 확정 · 남은 것 = 발행 모드 B 가 `JobTemplate` 배선을 세울 때 화면 두 곳 동시 정합 | 발행 모드 B(②-b2) 착수 시 | #124 |
| **B27** | **현장 발원 오더** — `OrderSource` 를 브랜드가 아니라 계층(상위 / 관제 · 사람 / 현장 단말 · 로봇 UI / 시뮬)으로 재설계 + 호출형 오더 + 사람 게이트 인계 미션(ADR-035 L2h) | 발행 모드 축(②-b2) 또는 현장 단말 요구 | #125 |
| **B28** | **동적 로봇 편입 경로 하나 + 입구 셋**(발견 · 수동 추가 · 위임) — 제어 가능 집합(자동 갱신 · 단일 저자) · 인계 3상(예고 → 로봇이 쥔다 → 도착 보고로 권한 이전 · 끊긴 구간 작업을 로봇에 실어 보냄) · 가용성 어휘(연결 안 됨 / 위임 중 / 정비 중) · 매퍼는 한 다리만 확약(여러 다리 한 order). ⚠ 위임 로봇이 든 오더 · 미션의 소유 = **Master 미결** · **#228: 크로스맵 임무(솔루션 사이의 임무)의 실행 경로가 이것이다** — 솔루션 = 배경 하나 · 솔루션마다 관제(ADR-082 D8) | 복수 라이브 · 다층 현장 요구 또는 `SyncFleet` 제어 가능 축 요구 · 크로스맵 임무 착수 | #127 → #228 |
| **B31** | **인증서 만료 감시** — ⓐ 기동 경고는 해소(#130). 잔여 = ⓑ 관제/헬스 표면 노출 · ⓒ 회전 절차 + 무중단 재적재 | 첫 고객 사이트 또는 개발 인증서 397일 만료 | #129 → #130 |
| **B29** | **제품 보안 규제 대응** — ①(취약점 절차 + SBOM · ADR-040) ②(TLS + mTLS · ADR-041) 완료. 남은 것 = ③ 62443-4-2 인증 · C6 기계류 변조 증거 로그(Fleet 개입 감사) · C3 보안 업데이트 경로(MS-008) · 보안 연락처(HC-2026-08-02-001 · 공개 전환이 함께 푼다). 조사 = [docs/security/](../../docs/security/) · 절차 = [vulnerability_management.md](../04_implementation/vulnerability_management.md) | 첫 고객 사이트 · 인증 준비 · 배포 형상 확정 중 먼저 | #128 → #136 |
| **B26** | 🔼 **TASK-169**(운반물 소재 · ADR-035) — **#216 트리거 도래**: 재논의 1차 = PROP-007 Approved(짐을 든 채 멈춘 주문 = 예외 대기 · 짐 위치 보고 · 사람 종결 · 옵션 셋) → TASK-169 를 그 범위로 재정의(Planned). 남은 재논의 = 증거 사다리 · 정책 축 · 신원 축 | 나머지는 첫 실어댑터가 `loads` 를 들고 올 때 | #125 → #216 |
| **B25-원안** | `OrderStatus.linked_mission_ids` 를 Fleet 이 빈 벡터로 채운다 — 상위가 부분 완료 뒤 남은 구간을 되물을 수 없다 | `PartiallyCompleted` 가 실제로 생기거나 상위가 미션 단위 조회를 요구할 때 | #125 |
| **B33** | **라이브 솔루션에서 시뮬레이션 발행 차단** — ⓐ order-sim `SyncSimulation`(ADR-043) 성립 · 트리거 축은 ADR-070 · TASK-181 로 갔다. 남은 것 = 라이브 발행 차단 자체 — 대체 경로(관제 수동 발행 · B27)가 먼저 | 관제 수동 발행이 서거나 첫 실사이트 준비 | #131 → #197 |
| **B34** | **권한 전체 표** — 모델은 #142 확정(4단계 전순서 · 구현 정렬 완료). 남은 것 = 전 기능이 동작할 때의 전체 권한 표 | 개발 막바지(Master #131) | #131 → #142 |
| **B32** | **`CancelOrder` 가 모르는 오더도 202** — ADR-034 「큐에 넣음 = 수용」의 귀결. 실 MES 가 붙으면 오타 id 취소가 성공으로 보인다 | 실 MES/WMS 연동 | #131 |
| **B38** | **라이브 WS 프레임 경량화** — 오더 · 미션 행 전체를 집계 카운터로(소비처 0곳 확인) | 라이브 WS 가 병목이 되거나 프레임 계약을 여는 작업 | #134 |
| **B39** | **발행 자산 고아 회수 없음** — janitor 는 staging 만. 후보 = DB 기준 sweep · 부모 디렉터리 동반 회수 · E2E 디스크 delta 게이트 | 재축적이 보이거나 배포 형상 확정 시 | #136 |
| **B40** | **콘솔 경고 2건** — 관제 알람 스트립 React 중복 키(B20 실데이터에서 물린다) · `<h2>` 안 `<h6>` | 관제 손질 라운드 또는 B20 | #137 |
| **B41** | **플러그인 경계 = 라이선스 효력**(ADR-045) — 지금은 전부 정적 링크라 회색지대 없음. 남은 결정 = 제3자 어댑터에 out-of-process 를 열 것인가 · 직무발명 경계 문서화(Master) | B2 첫 실어댑터 착수 시 | #138 → #139 |
| **B42** | **icon-map §9** — 네 화면의 MUI 아이콘 이름은 구현이 고른 것(디자인 확정 대기) | 디자인 회신 | #138 |
| **B43** | **agent 도커화**(시뮬레이터마다 하나) — #147 검증용 Dockerfile 실측: mDNS 가 NAT 를 못 넘는다(발견 한 갈래 상실) · 컨테이너 호스트명 = id(이름 출처 결정) | 별도 논의 후(Master) | #143 → #147 |
| **B44** | 🔼 **TASK-167 ③** — 후보에 hwinfo/osInfo: `GetHostInfo`(정적 · `host_info_revision` 해시) + `ReportHealth` 는 동적만 · 발견 응답엔 싣지 않는다(정찰 방송) · arch 는 설치 전 판정용 | TASK-160 착수 시(④ 뒤) — B46 과 함께 | #144 |
| **B46** | **agent 프로세스 목록** — 「멎었다」(무응답)와 「안 돈다」를 갈라 강제 종료를 연다. ⚡ #165 · #166 에 상태 5값 · `force-stop`(developer) 실현 → 잔여 = agent 재시작 뒤 프로세스 재발견(`SystemMonitorPort` 확장) | B44 와 함께 | #145 → #166 |
| **B45** | **호스트 1급화** — 결속이 설치본마다 따로 서서 같은 호스트의 두 설치본이 다른 로봇을 가리킬 수 있다(200대 현장 = 400+ 설치본). 지금은 화면 처방으로 기회를 줄인다 | 결속이 실제로 어긋난 사례 · B44 hwinfo 저장 위치 · 호스트 단위 조작 요구 | #145 |
| **B49** | **설비 종류는 열고**(7종 닫힌 어휘 → 라벨) **판정은 능력이 든다**(입출력 수 · 버퍼 수 = `Capacity` 층) — 종류 판정은 `serve.rs` CHARGER 비교 두 줄뿐 | 설비 연동 첫 실물 또는 B50 과 함께 | #146 |
| **B50** | **작업이 설비를 이름으로만 안다** — `TaskBinding{node, zone, equipment_id, payload, slot}` 미구현(`Task.target: Option<String>`) · `StepKind` 와 한 몸 | MS-006 착수 또는 설비 어댑터 첫 실물 | #146 |
| **B53** | **Circuit Breaker 로 뺀 로봇을 화면이 모른다**(`TaskFailed` 3회 → 할당 제외 · 로스터 흔적 0) — `Offline` 에 접지 말고 알람 축의 등급 조건으로 | B20 설계 시 | #150 |
| **B54** | **VDA5050 connection(LWT) 소비자 0** — 끊김과 미보고를 못 가른다 | 첫 실어댑터(B2) | #150 |
| **B57** | **로그인 서버측 스로틀**(IP · 사용자명 실패 빈도 → 429) — 사용자 열거 방지 | 출시 전 보안 경화 또는 인터넷 노출 결정 | #190 |
| **B58** | **끄는 순간 진행 중 오더 즉시 재계획** + 꺼짐 사유 · 예약 종료 시각 | TASK-179 S1 뒤 현장 요구 | #194 |
| **B60** | **비교 · 배포 · 관제 규칙 한 묶음 재검토** — AI 는 개별 제안을 올리지 않는다 | Master 「보자」(기본 기능 완료 시점) | #198 |
| **B64** | TASK-186 S3 접속 주소 계약 → MS-006(소비처와 함께) | MS-006 착수 | #201 |
| **B71** | **mDNS 후보 주소를 아무거나 집는다**(링크-로컬 + 존 id 가 원장에 실림) — 선호 순서 · 여럿 표기 | 실 다호스트 발견 또는 B43 | #207 |
| **B76** | **TASK-189 Master 디자인 검수** — TASK-189(S1 · S2 · S3 · 리뷰 R1~R26)는 #213 에 닫혔다. Master 가 화면을 보고 미진한 점을 한 번에 넘기면 그 세션이 반영한다. 함께 이월 = 잔차 §F 「남김」 셋: 편집기 브라우저 「뒤로」 막기(data router 전환) · 작업양식 스텝 「동작」 콤보(동작 카탈로그 필요) · 벨 배지는 관제 화면 밖에서 0. 근거 = [TASK-189_residuals.md](../04_implementation/tasks/TASK-189_residuals.md) §F | Master 검수 목록 전달 | #213 |
| **B77** | **supervisor 가 joystick · attachment · device 스레드의 heartbeat 를 보지 않는다** — `core/probe-runtime/src/process.rs` 는 Safety · Control 둘만 등록한다. 나머지 스레드는 supervisor 기동 뒤에 spawn 되어 등록할 경로가 없다(설계 사안: 늦게 붙는 스레드의 등록 API 또는 기동 순서 변경) | 실 장치 스레드 멈춤 사고 또는 robot 서버 안전 경화 | #213 |
| **B78** | **PDH(Windows 디스크 I/O) 첫 유효 표본을 한 번 더 버린다** — `core/probe-system/src/io_backend.rs` 의 `try_new` 가 이미 한 번 수집해 두는데 `sample()` 이 `warmed` 로 두 번째 표본까지 버린다. 첫 I/O 수치가 한 주기 늦을 뿐 값은 맞다 | probe-system 을 다시 만질 때 | #213 |
| **B80** | **hierarchical-mppi 참조 크레이트의 설계 결함 셋**(소비자 0 · 기본 모델 navigation = stub 이라 실행 영향 없음) — ① U턴 필렛(175°–180°)의 중심이 접점에서 r√2 떨어져 호가 끝점을 지나지 않고 거의 한 바퀴를 돈다(`smoother.rs` · 기하 재정의 필요) ② `TwirlingCost` · `ConstraintCost` 가 제어 벡터의 축 뜻을 모른다(DoubleSteer `ω_rear` 만 회전으로 봄 · Mecanum `vy` 를 각속도로 봄 → CostContext 에 kinematics 필요). A* 방향 벌점 근사는 문서화된 절충이라 제외 | 이 크레이트를 로봇 모델에 처음 조립할 때 | #213 |
| **B81** | **reflector 검출의 저역 필터가 가장자리 빔에 배경 거리를 섞는다** — 기본값 `low_pass_filter: true` 에서 반사판 가장자리 빔이 뒤 배경(20 m)과 평균되어 거리가 크게 부푼다(합성 스캔에서 약 8.75 m). 지금은 런타임이 스캔을 넣지 않아(`control_thread.rs` `scan: None`) 무증상 — 실 스캐너 데이터로 편향이 문제인지 확인 | 스캐너 배선 시 | #213 |
| **B83** | **Fleet 견고성 묶음(실 로봇 · VDA5050 전)** — ① 충전 `Releasing` · `Charging` 단계에 워치독 없음(보고가 끊긴 로봇이 충전기를 붙든다) ② 이벤트 큐가 차면 종료 이벤트도 버려질 수 있다(#213 에 경고 로그만 추가 — 우선순위 정책 필요) ③ 로봇이 막힌 동안 밀린 dispatch 가 복귀 때 한꺼번에 도착(오래된 보고 판정 · MQTT LWT 없음) ④ localize 안 된 로봇도 SW 업데이트 service point 가 (0,0) 근처로 해소(거부 · 보류와 사유 코드 선택) ⑤ stub 로봇은 SW 업데이트 hold 태스크를 3~4 s 뒤 스스로 끝내 Solution 설치 완료 보고 전에 풀린다 | 실 로봇 · VDA5050 연결 전 또는 TASK-052 | #213 |
| **B84** | **콘솔에서 설치 · 업데이트한 SW 가 원장에 반영되지 않는다** — 「업데이트」(같은 계열 새 버전) 뒤 원장 행의 `artifact_id` 는 옛 버전 그대로이고, 헬스 프레임은 (계열명, 버전)으로 맞추므로 새 버전과 맞는 행이 없어 로그만 남는다(원장이 영구히 옛 버전). 「설치」(새 계열)는 행 자체가 없다(`sw_operations::install_one` · `agent_reporting::apply_frame`). 결정 = 업데이트는 행의 `artifact_id` 교체 · 설치는 행 삽입, 또는 「먼저 등록한 행에만 설치」로 화면 흐름 변경 | ✅ **종결(#219)** — 업데이트 = 보고한 버전의 같은 OS 빌드로 `artifact_id` 교체(`215427c7`) · 설치 = 승인된 에이전트가 돌리는 카탈로그 서명 빌드면 보고로 행 추가(`ee6139df` · ADR-047 Am.1) | #213 → #219 |
| **B85** | **작업양식 핀이 런타임 계약이 아니다** — 기동 때 `job_template_configs` 가 선언 · 핀 · 조직과 무관하게 **모든 작업양식의 head** 를 Fleet 에 보낸다. 핀은 기록 · 참조표용이고 런타임 소비자가 없다(롤백 게이트가 head 를 보는 것은 지금은 실제와 맞다). 참조표도 조직으로만 거른다. 결정 = 런타임이 핀(또는 선언)을 따를지 | 솔루션 여럿을 한 Fleet 에서 돌리거나 롤백을 실운영할 때 | #213 |
| **B86** | **Solution API 일관성 둘** — ① sw_instances 의 관측 쓰기(15초 헬스 · host-info)가 낙관적 동시성 토큰(`updated_at`)을 올린다 — 콘솔이 If-Match 를 쓰기 시작하면 가짜 412 ② 참조 중인 삭제가 대부분 사전 카운트로 409 인데 FK 에 맡긴 곳(`sw_releases` 삭제 등)은 23503 → 422. 결정 = 관측 칸을 토큰에서 분리 · 참조 중 삭제 409 통일 | 콘솔 ETag 도입 또는 API 외부 공개 전 | #213 |
| **B87** | **에이전트 발견 승인의 「버전」이 아무 패키지 릴리즈나 받는다** — 콤보는 `/sw-releases` 전체(모든 패키지 · 최신 100건)를 보이고, 서버 approve(`agent_discovery.rs`)도 `release_id` 로 산출물만 찾을 뿐 그것이 agent 패키지인지 보지 않는다. 코드 어디에도 「agent 패키지」를 가리키는 이름 상수 · 속성이 없다(`target_device_type` 은 자유 글). 결정 = agent 패키지를 식별하는 기준(이름 상수 또는 패키지 속성) → 클라 필터 + 서버 검증 | 원격 agent 설치 · 업데이트를 실제로 쓰기 전(B84 와 함께) | #214 |
| **B88** | **편집기가 오버레이 항목의 모르는 키를 저장 때 버린다** — 봉투의 모르는 키는 `preserved` 로 보존하지만 `parsePort` · `parseNode` · `parseLink` 는 아는 필드만 골라 새 객체를 만든다. 지금 버려지는 소비자 키는 포트 `workspace` 하나(`world_ir.rs` `PORT_KEYS`)이고 읽는 코드가 없어 실손실은 없다. 결정 = 항목 단위 passthrough 를 둘지 | API 로 항목 필드를 넣는 소비자가 생기거나 `workspace` 를 쓰기 시작할 때 | #214 |
| **B89** | **재스케줄링(미션 스위칭)** — 오더를 받은 뒤 급한 업무가 끼어들면, 주로 **운반물이 없는 로봇**을 대상으로 목적지 변경 · 작업 교체 · 로봇끼리 작업 맞바꾸기를 해서 작업 효율을 높인다(Master #215). Fleet 내부 `submit_mission` · `cancel_mission` 위에 스케줄러가 얹는다. 외부 입구는 오더 하나라서 gRPC `SubmitMission` 은 걷는다(PROP-003 D5). 이웃 항목 = B15(경로 재계획) · B58(끄는 순간 재계획) | 스케줄러 고도화 착수(B15 · TASK-135 와 함께 검토) 또는 현장 효율 요구 | #215 |
| **B90** | 🔼 **TASK-193 §21 · ADR-082(#227)** — **관제 짝이 여럿인 현장**(Master #226 「1층 관제 한 짝 · 2층 관제 한 짝 … 계속 늘어날 수 있다」) — 이중화 층은 이미 짝 단위(감시자 `fleet_pairs` 행마다 리스 · 박동은 짝 id 로 거절 · 짝마다 DB · 관제마다 브로커). 관제 하나를 가정하는 곳 = ① Solution `FLEET_GRPC_URL` 서버 전역 환경 변수 하나(솔루션 · 짝의 속성이어야) ② 콘솔 `VITE_FLEET_WS_URL` 빌드 때 목록 하나(층 · 솔루션을 고르면 그 짝으로) ③ 층을 오가는 로봇 = B28 ④ `fleet_pairs` 가 한 호스트의 두 짝 소속을 막지 않음. 상위(MES)의 층별 주소 선택은 상위 몫 | **R9 배포 문서 · R17 설명서 전**(현장 구성을 「Solution 하나 + 짝 여럿」으로 적을지가 여기서 갈림) | #226 |
| **B56** | **로봇 초기 위치가 글로벌 개체(`seed_pose`)에 있다** — 배치 성격 → 편집기에서 배정 로봇의 초기 위치 | 복수 솔루션이 같은 로봇을 다른 자리에서 시작할 때 | #182 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건 · ★14) — JIT 라 미리 소진하지 않는다 | 해당 화면 착수 직전 | #086 → #117 |

종결 목록: B3(#109) · B9(#210) · B79(#236 · TASK-199 S1 · ADR-052 Am.2) · B82(#217 · ADR-077 — 끝난 주문 · 미션은 원장 커밋 뒤 메모리에서 빠지고 원장은 보존 90일 · 호스트 큐 상태 맵은 종결 1024 창 · 남은 `EventLog` 증가는 TASK-169 설계 §8) · B11(#208) · B19(#208) · B24(#125) · B30(#129) · B25(#130) · B35(#134) · B36(#136) · B37(#208) · B47(#208) · B48(#207) · B51(#146) · B55(#207) · B59(#198) · B61(#202) · B62(#205) · B63(#203) · B65(#205) · B67(#206) · B68(#206) · B66(#206) · B69(#206) · B70(#207) · B72(#208) · B73(#208) · B74(#210) · B75(#213 · TASK-189 Done)

**저심각·기록 (지시 시에만)**

종결 목록: C1(#117) · C2(#117) · C3(#117)

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **#237 (2026-10-03)** — 코드 `7df18629`(박동) · `5f7c7f2c`(판정 · 설정 · 액터 · R2) · `a56314c4`(콘솔) · `95e8bbed`(리뷰 R1 · R3 · R4) · 기록 커밋. 세션 끝에 한 번 푸시(`[skip ci]` — 정기 CI 10/16 · 크로스 OS 위험 = 단조 시계 대기 · 3 s 드릴). **남은 위험(기록)**: 실제 로봇 서버는 아직 conduit 를 말하지 않아 박동은 계약과 최소 로봇에만 · 넘겨받은 관제는 세션을 새로 만들므로 첫 보고 전 로봇은 「보고 안 함」 Offline(침묵 알람은 아님) · 액터는 panic 뒤 반쯤 바뀐 세션으로 계속 돈다(세 번이면 멈춤) · 보존 파일은 원장 없는 구성에만 남는다 · 데스크탑 세션(TASK-195 P5)이 같은 클론에 커밋한다 — 커밋 전 `git log` 재확인.
- **#236 (2026-10-02)** — 코드 `150308f2` · `eb115492` · `76b68168` · 기록 `55dd2435` · `504bcaf2` · 마감 커밋. 세션 끝에 한 번 푸시(`[skip ci]` — 정기 CI 10/16 · 크로스 OS 위험 = 루프백 포트 · 2 s 대기 테스트). **남은 위험(기록)**: 최소 로봇은 움직이지 않아 「멈춘다」는 `paused` 보고로만 확인 · 관제가 내려가 있던 동안 생긴 끝은 잃음(재접속 대조가 맡음) · 닿지 않는 로봇의 비상정지는 로그뿐(S2) · 계속 거절하는 로봇에는 매 틱 Pause 재전송 + 경고 로그 · `--features serve` 로 돌려 `fleet-serve.exe` 가 TLS 전용 빌드(평문 스택 전에 다시 빌드).
- **#235 (2026-10-02)** — 코드 `2feb4f0b` · `f475bbfe` · `4f165e98` · `0f17aba8` · `bbddae33` · `f8e1af80` · `0fa806de` · `e1d93be1` · `b443de00` · 도구 `4264f4f8` · `4120d7e6` · 기록 커밋 열. 마지막 CI = `37011252475` 초록(`07225815`) — 그 뒤는 주석 한 줄과 문서뿐. 다음 정기 CI = 10/16 무렵(Master). **남은 위험(기록)**: 취소 합치기는 한 틱만 — 다음 틱에 다시 온 같은 취소는 「보류를 끝내는 취소」로 읽힌다(요청 id 없음 · 정책 거리) · 기록기 오류 backoff 동안 정상 주문의 커밋도 늦어진다(원장 장애 알람 TASK-199 S4 몫) · `Volatile` 은 없는 주문의 취소도 큐에 넣는다(개발 전용) · ubuntu `discovery_socket` 첫 실패의 원인은 재현되지 않았다(다른 프로세스의 포트 점유로 추정 — 이제 자식 탓만 실패) · 리뷰 클론 `REVIEWER.md` · `AGENTS.override.md` 는 git 제외라 정정 규칙이 그 두 파일과 PROP-006 §D3 에만 있다.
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

**#237 (2026-10-03)**: **CI 풀런 = 오늘 저녁 · 밤 · S3 = 다음 세션 첫 작업**(Master 마감 지시) · **Offline 판정 시간 = 기본 10 s · 관제 설정에서 변경**(Master — 브리핑 권고 5 s 를 10 s 로) · **옵션 자리 = 관제 설정(권고 A)**(관제 DB 에 저장해 짝이 같은 값 · 재시작 없이 · 보존 설정도 같은 표로) · **화면 = 기존 관용구로 바로**(시안은 나중에 필요하면) → ADR-052 Amendment 3 · ADR-056 Amendment.

**#236 (2026-10-02)**: **ADR-052 Amendment 2 — 인터럽트 · 태스크 끝 · 멈춤을 conduit 계약에 싣는다**(Master 「TASK-199 진행하자」 — S1 은 Master 결정이 필요 없는 조각) — 인터럽트 rpc/토픽 · `request_id` 짝 · 응답 = 「받아 실행했다」 · 2 s 무응답 = 오류(`Accepted` 를 지어내지 않음) · 끝 = 사건(retained 상태 아님 · `cancelled`/`emergency_stop`) · `paused` · 전달 못 한 교통 Pause/Resume 은 가장자리를 되돌려 다음 틱에 다시 · 관제가 끝낸 태스크는 차단기 실패가 아니다. 설계 = [TASK-199_S1_design.md](../04_implementation/tasks/TASK-199_S1_design.md).

**#235 (2026-10-02)**: **리뷰 좌석은 「처리」 절 전까지 자기 보고서를 정정할 수 있다**(Master 「동일한 보고서 수정 정도는 할 수 있게」 — `finish` = revise 커밋 · `pull` 이 처리 전 정정을 가져옴 · 손 되돌림은 오지 않음 · PROP-006 §D3) · **CI 정기 = 2주마다 한 번 · 다음 10/16 무렵**(Master — 크로스 OS 위험 · `Cargo.lock` · 툴체인 · `.github/` 변경은 정기를 기다리지 않는다 · 진입점 넷) · 세 번째 풀런 대신 `[skip ci]` 로 올리고 다음 코드 푸시에 함께 검증(Master 「권고대로」 — 그 뒤 리뷰 처리 푸시가 그 실행이 됐다).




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
