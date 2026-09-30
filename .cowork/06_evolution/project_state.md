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
| 활성 Task | **TASK-199 ADR 빈 가지 메우기(#232 · Planned — S1 = conduit 인터럽트 H3 + B79 당김)** / **TASK-197 에이전트 = 수행자(ADR-083 · #229)** — A0 `Exec` · A1 옛 주 DB 판정 → 감시자 Done(드릴 34/34 #230) · 다음 A2 · A2-w · A3 · A4 · A5 / **TASK-193 부팅 · 종료 시퀀스 · 이중화(#218)** — §22 라이브 전환 · 관제 인계 N1~N4 Done(#231 · ADR-082 D9 — 콘솔 L11 = 디자인 요청 35) · R0~R4 · R7 · R8 · R12 · R16(#224 전환 알람) · **R10a · R11a · R10b-1(#225 주소 둘 · 멈춤 울타리 · 동기 복제 실측 · 감시자 리스) · R10b-2 · R11b(#226 박동 · 동기 목록) · R11c(#227 옛 주 DB 자동 복귀)** Done · **B90 관제 여럿(ADR-082) M1~M4 Done(#227 · #228 — M4 = 콘솔 관제 칸 · 상세 카드 · 층마다가 아닌 라이브마다 관제 연결) · M5 드릴 · 관제 모니터 스펙 G2 정합** (실행 기록 · 부팅 단계 · 인계 요청 · 종료 시퀀스 · 에이전트 재기동 · 부팅 격리 · 로컬 스택 드릴 셋 · R7 원장 활성 리스 · ⓪ 대기 #222 · ADR-081 · **R8 대기 하위 축 · `respawn_exit_codes`(ADR-048 Am.4) · 이중화 드릴 22/22 #223**) · **④ TASK-195 P1~P4 Done**(#220 · #221 — 잠금 0 · 절대 기한 · `rtrb` 큐 · 알람 카탈로그 + 비트맵 · 할당 가드 · clippy 금지 목록 · 리뷰 REQ-007) · 남은 P5~P7 = 실물 PC 뒤 · PROP-002 D1 · D2 · D3 Done(#220 · #219) · TASK-196 Done(L1~L4) · **TASK-194** 시간 동기화 T0 · T1 · T3 Done(#221 · 재기 · 솔루션이 책임지는 맞추기 ADR-080 · 에이전트 등록 ADR-047 Am.2) · 남은 것 = T2 화면(회신 32 반입 #222 · 구현 대기) · T4 실 서비스 드릴 · **TASK-195** PREEMPT_RT(ADR-078) Planned · **TASK-169** S0~S6 Done · 백엔드 전부(#221) · 남은 화면 둘 = 디자인 회신 31 반입(#222) · 구현 대기. 스케줄 = §다음 시작점. 상세 = §활성 Task 요약 |
| 상태 | **Green — #234(2026-09-30)**: 관제 579(`PROBE_REQUIRE_DB=1` · `--features serve` · `--no-fail-fast`) · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · 관제 문서 빌드 `-D warnings` · 새 테스트 R1 · R3 옛 코드 실패 확인 · 변이 9 모두 잡힘 / **#233(2026-09-30)**: conduit 21(격리 넷은 기능을 켜기 전 실패 확인) · probe-tls 20 · 관제 573 · Solution 453 · 에이전트 168 · fmt · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · 허브 변이 3 · `cargo deny` · 문서 빌드 · 로컬 스택 `-Conduit` mTLS 실물(로봇 자기 인증서 = 작업 할당 왕복 · 공용 인증서 = 거절) / **#232(2026-09-29)**: 관제 573(`PROBE_REQUIRE_DB=1` · `--no-fail-fast`) · Solution 453 · 에이전트 168(`serve,insecure-plaintext`) · vitest 410 · tsc · eslint · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · fmt · 새 테스트 모두 옛 코드 실패 확인 · 변이 18(리뷰 002 처리 6 · 후손 옵션 2 · 관문 1 · 취소 2 · 재접속 대조 7) · 드릴 `r11c_rejoin.py` 34/34 두 번(`--from` 경로 · 관문 뒤) · `cargo deny` 통과(`process-wrap` 추가) / **#231(2026-09-28)**: Solution 450 · 에이전트 163(`serve,insecure-plaintext`) · 관제 564(`PROBE_REQUIRE_DB=1` · `--no-fail-fast`) · vitest 410 · tsc · eslint · clippy 워크스페이스(기능 없음 · 전체) `-D warnings` · fmt · 새 테스트 모두 옛 코드 실패 확인 · 변이 11 |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-09-30 (#234 진행 중 · [세션로그](../members/lim8603/workspace/session_logs/session_2026-09-30_002.md)) — 지난 세션 = [state_archive.md §세션 색인](state_archive.md#세션-색인) |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-09-30_002.md (#234) · session_2026-09-30_001.md (#233) · session_2026-09-29_001.md (#232) · session_2026-09-28_003.md (#231 — 마감 때 하베스트) |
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

**Build Phase — #234(2026-09-30): 리뷰 2026-09-30 001(REQ-019 회신) 실결함 3 처리 — 복원이 미처리 취소 · 최근 끝난 작업을 두 경로 모두 가져온다 · 취소는 그 주문을 받아들일 때까지 기다린다 · 명령 관문은 밀린 원장을 한 번만 기다린다(ADR-077 Am.2 보강) · 디자인 회신 35 의 💬 답 판 반입 · REQ-021. 세션 도중 리뷰 좌석이 보고서 반입 커밋을 되돌렸다가 Master 지시로 되살렸다(`dbd21e03` → `a83004d0` · 보고서 바이트 동일). / #233(2026-09-30): RSK-015 해소 = TASK-200 Done — conduit 브로커가 로봇을 제 토픽 안에 둔다(로봇마다 인증서 · rumqttd `validate-tenant-prefix` · 관제는 프로세스 안 링크 · ADR-053 Am.1) · 교통(TASK-134 · 135)은 Master 「리스크가 아니라 관제 정책 · 마일스톤 후보」로 보류 · VDA5050 = 3.0 이상만 · rumqttd 는 고치지 않음 · 타사 로봇은 로봇 곁 중계 쪽으로 고민 · `target/` 경고선 60 GB · REQ-020. / #232(2026-09-29): 리뷰 2026-09-28 002 처리(실결함 4 · 부분 1 — 한 버전 전 관제의 원장 표 되살림 · 끊긴 복귀 재개 · 위조 보고로 DB 를 되감지 못하게 · 설치 경합 · 출력 유예) · `Exec` 후손 옵션(Master) · 디자인 회신 35 반입 · **로봇 명령과 취소도 원장에 적은 뒤에(ADR-077 Am.2)** · **재접속 「다를 때」 가지(ADR-051 Am.2)** · ADR 빈 가지 감사(영향 높음 19) → TASK-199(H3 + B79 당김) · REQ-019. / #231(2026-09-28): TASK-193 §22 N1~N4 Done — 라이브 관제는 배경의 것 · 인계 = 설치본 id · 디자인 요청 35 · TASK-198 등록 · PROP-008 기각.**

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **#234** — 요청 「진행현황 · 리뷰 처리 · 디자인 동기화」 → 디자인 반입 `3ba636c5`(`SolutionListView` 45,139 B · 「실행 모드」 걷은 판 · 35 디자인 몫 닫힘) → 리뷰 001 지적 셋 검증 = 모두 실결함. R1 은 지적보다 넓다(부팅 경로도 「접수만 된 주문」의 취소를 첫 틱에 버렸다) → `97e99e2c`(취소 · 끝난 작업을 복원 스냅샷에 · 읽기 한 자리 `ledger_restore::load` · 코어 `waiting_withdrawals`) · `9b6fb0f8`(관문 = 한 번만 기다림 · 주문 단위 판정 `Sent.tick`) · `d025832e`(곁가지 문서 링크). ADR-077 Am.2 보강 · REQ-021. **세션 밖 변화**: 22:08 리뷰 좌석(GPT-6)이 Master 의 「커밋 취소」 요청을 자기 보고서 반입의 되돌림으로 잘못 수행(`dbd21e03` · 주 클론에도 썼다) → Master 지시로 22:43 되살림(`a83004d0` · 원본과 바이트 동일) → 보고서에 「처리」 절 기록. `worker-sonnet` `effort: max → high` 는 Master 결정(Sonnet 5.5 로 바뀌며 충분해졌다). 〔함정〕 변이 도구가 도는 동안 소스는 변이본 · 작은 시안은 transcript 에서 꺼낸다(스크래치패드 `extract_canvas.py`).
- **#233** — 브리핑 → Master 「RSK-013 · RSK-015 부터」 → 두 리스크 실사 · 설계 초안 `7d98fa9a` → Master: 교통은 정책 논의(MS 후보)라 보류 `8e9d3fdc` · RSK-015 세 결정의 성격(로봇별 인증서 · 호환 없음 = 보안 필수 / 관제 자리 = 방법의 귀결) · 「주어를 넣어 다시」(브로커는 이미 `fleet-serve` 안 · 바뀌는 것은 어댑터가 자기 포트로 돌아 들어가던 길) · VDA5050 대조(표준 권장 토픽은 접두 없이는 거절 · 실험 11~14) · OPC UA 가정(지장 없음) `b31c5253` → 「구현 끝내고 조금 더 논의」 → K1 `016af403` · K2 `dbdb0edb` · K3 `93f38b6d` · 기록 → 뒷논의: 타사 VDA5050 로봇에 예외를 두면 격리가 무너짐 · 내용에 신원을 담는 방식은 서지 않음(증명 칸 없음 · 받는 쪽은 보낸 쪽을 모름) · Master 「예전에 url 에 관제 구분을 넣자고 했다」 → #006 `probe/v3/{fleetId}/{serial}/{topic}` 확인(계약을 놓치고 표준 권장형으로 분석했다) → `probe/v3/` · 일련번호 자리 불필요 · VDA5050 3.0 이상만 · rumqttd 패치 안 함 · 「중계 쪽으로 고민」. `target/` 60 GB · `cargo clean` `c77cb4aa`. 〔함정〕 rumqttd: TLS 파일을 연결마다 읽음 · 재구독은 retained 를 안 줌 · 버퍼 찬 링크는 `ready()` 까지 멈춤(인사이트 63) · 큰 heredoc 은 또 파싱 실패 → 스크립트 파일 · 스크래치패드 `rm -rf` 는 거절됨.
- **#232** — 브리핑(리뷰 002 미처리 · 디자인 회신 35 도착 · `target/` 107 GiB — `du64` 로 7 초) → 디자인 반입 `9e8f319a` · 리뷰 002 검증(분석 에이전트 둘) → R4 · R5 `e60ccfa7` · R1 `ea44c205`(`0010` · `build.rs` — 새 마이그레이션이 빌드에 안 들어가던 함정) · R2 · R3 `b64a03b4`(갱신마다 짝 단위 재개 · 보유 호스트 가드 · `db-rejoin --from`) · 처리 `51be6e45` · Master 「R5 는 Exec 옵션으로」 `5a758aa1`(`process-wrap`) · Master R3 설명 두 번 → 「버려지는 조각」 논의에서 **로봇 명령이 커밋 전에 나감** 발견 → Master (가) · 「번호 계약 · 접속 동기화는 이미 적었다」 · **「야그니야그니 하면서 그때그때 안만들어서」** → 조각 셋 `2d2cbfea` · `80b8fb79` · `6f762c21` · ADR 감사(79건 × 2) · ADR-077 Am.2 · ADR-051 Am.2 `46382cdf` · REQ-019 · TASK-199. 〔함정〕 heredoc 8 KB+ 파싱 실패 · `sqlx::migrate!` 새 파일 · `SERIAL` 잠금 없는 재시작 테스트 · 헬퍼 `--nocapture` 없으면 pid 줄이 삼켜짐 · 트레이트 async 에서 `&self` await = `Sync` 요구 · mutate 명세에 `--features serve` 빠지면 0건 실행(도구가 이제 「깨짐」).
- **#231** — §22 N1~N4: 실사에서 은퇴 행이 짝 규칙을 막는 구멍 발견 · L7 설계 충돌(개체값 통째 교체 #230) → Master 논의(설정 파일 · 패치 · SLAM 맵 중계 · 반사판 일괄 · 로그 수집 → **TASK-198**) → Master 「PC 이름은 바뀜 — 설치본 UUID」 → `Configure` 로 id · 헬스 보고로 어긋남 재전송 · 관제 `PROBE_SW_INSTANCE_ID` → 인계. 디자인 요청 35 · Sage PROP-008(리뷰 전용 DB 티어) 기각 → 대안 = 보고서에 재현 테스트 초안(리뷰 계약 · PROP-006 D5).
- 그 이전 = [state_archive.md §세션 색인](state_archive.md#세션-색인) (세션마다 한 줄 + 원문 위치).

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **PROP-003** | **프로토콜 적합 · 배선 공백 (D1~D5 구현)** | Forge + Sage | **In Progress (#216)** | 2026-09-25 (#216) | ① 정지 순서 둘째 조각 = 에이전트 우회(관제 응답 없음의 원인 판정 · 전제 P1 Solution 이 관제 설치본을 안다 · P2 Fleet `ManagedSoftwareService` — Master 계획: Fleet 이 에이전트에 호스트 자원을 주기적으로 물어 하트비트 · Solution 이 관제 SW 목록을 에이전트에 넘김) ② 콘솔 표시(예약 상태 · 철회 · 정지 모드 · 정지 확정 · 막는 미션) 디자인 요청. 근거 = [PROP-003](../members/lim8603/proposals/PROP-003_protocol_fit_and_wiring_gaps.md) · ADR-039 Am.4 · ADR-051 Am.1 · ADR-070 Am.3 |
| **TASK-134 · 135** | **교통 막힘 (RSK-013)** | Forge + Sage | **Planned — 보류 (#233 Master)** | 2026-09-30 (#233) | Master #233: 「리스크가 아니라 관제 정책 — 아직 논의할 MS · TASK 까지 못 갔다 · 이야기에 따라 MS 하나가 될 수 있다 · 일정에서 확인하고 다시」. 착수하지 않는다. 실사 자료(막힘의 모양 넷 · 있는 재료 · 질문 넷) = [TASK-134_design.md](../04_implementation/tasks/TASK-134_design.md) — 정책 논의 때 재료로만 쓴다 |
| **TASK-199** | **ADR 빈 가지 메우기 (급한 것 당김)** | Forge + Sage | **Planned (#232)** | 2026-09-29 (#232) | S1 = H3 + B79(conduit 인터럽트 · 교통 Pause/Resume · 태스크 실패 · 취소 신호) → S2 연결 끊김 → S3 운영 꺼짐 전달 → S4 원장 장애 알람 → S5 작업 대상 판정 → S6 재시작 뒤 교통 경로 → S7 SW 업데이트 실패 → S8 승격 · 고정(B85 결정 필요) → S9 로봇 안전 입력 → S10 설비 규약 실행(설계) → S11 우선순위. 근거 = [TASK-199.md](../04_implementation/tasks/TASK-199.md) · [감사](adr_gap_audit_2026-09-29.md) |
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

**▶ 다음 세션 (#233 마감)** — 새로 시작한다(Master). 먼저 말로 정할 것 둘: ① **교통 정책의 일정상 자리** — TASK-134 · 135 는 리스크 처리가 아니라 관제 정책 논의이고 마일스톤 하나가 될 수 있다(Master) · 일정(milestone_registry)에서 자리를 확인해 다시 이야기한다 · 재료 = [TASK-134_design.md](../04_implementation/tasks/TASK-134_design.md)(확정 아님) ② **타사 VDA5050 로봇 = 로봇 곁 중계** 쪽으로 고민(rumqttd 패치 없음 · 예외 없음 · 3.0 이상만 · 기본 토픽형 `/tenants/{로봇}/{topic}`) — 설계 자리는 TASK-142 · 재료 = [TASK-200.md](../04_implementation/tasks/TASK-200.md) §6. 구현 순서는 그대로 **TASK-199 S1 = H3 + B79**(conduit 인터럽트 rpc · 토픽 · 교통 Pause/Resume · 태스크 실패 · 취소 신호 · 교차로 드릴 — 새 토픽은 `/tenants/{로봇}/conduit/…` 아래 · `HubConduitAdapter::interrupt` 도 함께) · 사이에 **TASK-193 §22 L11 콘솔**(회신 35 반입 `9e8f319a` · 계약 없음) · e2e G2 정합 · M5 드릴. 리뷰 대기 = **REQ-020** · **REQ-021**(#234 — 복원 · 관문 수정) · REQ-019 는 닫혔다(리뷰 2026-09-30 001 · 처리 #234). **`target/` 기준(#233 확정)**: 게이트 한 바퀴 + TLS 스택 빌드 뒤 20.0 GiB → 경고선 60 GB · 정리 = `cargo clean`(진입점 넷 · `deploy/doctor.ps1`).

**▶ 다음 (#219 · 스케줄 확정 · #220 갱신)** = ② ~~TASK-193 R4 · R12~~ ✅(#219) → ~~**TASK-196** 알람 · 거부 사유 · 임무 이름을 사용자 언어로~~ ✅(#219 L1~L4) → ~~③ PROP-002 D1 = A안~~ ✅(#220 공용 임시 DB 도우미 `scratch_database()` · 두 테스트) → **④ TASK-195** ~~P1 실사 · P2 프로세스 설정~~ ✅(#220) → ~~P3 · P4~~ ✅(#221 · 리뷰 REQ-007) ⑤ TASK-169 나머지(~~S4b 조작 입구 = 미션~~ ✅ · ~~S5 콘솔 + PROP-003 콘솔~~ ✅ · ~~`policy_json` · 「다시 운반」 · 원장 집계 · S6 문서~~ ✅ #221 → 화면 둘 = 회신 31 반입 #222 · 계약 `redirect` 함께) ⑥ TASK-194 ~~T1 · T3a~T3e~~ ✅(#221 · ADR-080 · ADR-047 Am.2 등록 절차) → T2 콘솔(회신 32 반입 #222 · 계약 `stale_after_ms` 함께) · T4 드릴(실 chrony · w32time · 관리자 권한) · REQ-007 리뷰 실결함 4 ✅(#221) ⑦ TASK-193 이중화(~~R7 활성 리스~~ ✅ #222 · ~~R8 드릴~~ ✅ #223 · R15 ◐(`d071256c` K1 · K2 · K3 · K4 알람 · K6 — 남음 K4 정리 경로 · K5 · 짝 관리 화면 · 드릴) · ~~R16 전환 알람~~ ✅ #224 · R15 K4 뒷부분 ✅ #224(콘솔 = 디자인 요청 33) · ~~R10a 주소 둘 · 멈춤 울타리 · R11a 동기 복제 실측 · R10b-1 감시자 리스~~ ✅ #225 · ~~R10b-2 · R11b~~ ✅ #226 · ~~R11c~~ ✅ #227 · B90 ◐ #228(ADR-082 · M1~M4 ✅ · D8 솔루션 = 배경 하나) · **다음 = §22 라이브 전환 · 관제 인계 설계(Master) · 관제 모니터 스펙 G2 정합 · M5 드릴 → R9 배포 문서 → R17 설명서** · R13 · R14 · R15 남음 = K5 안내(R9) · 짝 관리 화면(R6) · 「B 만 새 버전」 드릴) ⑧ TASK-195 P5~P7(Master 실물 PC 뒤) · 뒤 = TASK-191 · 192 · PROP-002 D4/D6 · PROP-003 정지 순서 둘째 조각(R4 · R12 와 한 길) · PROP-004 = MS-014(트리거 = 첫 현장 파일럿).

상시 —
💬 **비교 · 배포 · 관제 규칙은 묶어서 나중에 = B60** (Master #198) — 기본 기능이 어느 정도 완료되면 한 번에 재검토한다.
⚠ **화면 작업 방침(#198 Master)** — 시안은 참고로만 쓰고 **계약과 기존 관용구를 우선**한다. 통일성 · 깔끔함 판단은 AI 몫으로 위임됐다(「반드시 시안대로 안 해도 되니 더 나아지게」).
⏰ **CI(Master #186 · #208)**: 9월 잔여 ≈ 21 환산분 — 10/1 리셋까지 모든 푸시 `[skip ci]` · 로컬 게이트가 CI 대신 · 리셋 뒤 첫 푸시는 마커 없이 태우고 `.github/` 미검증 변경(`solution-db` 잡 · `only` 입력 · `PROBE_TEST_MDNS` · `security.yml` 의 `cargo deny` 단계)을 그때 확인한다.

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
| **B79** | 🔼 **TASK-199 S1(#232 Master 「H3 와 묶어서 당겨서」 — 감사 H3: 교통 Pause/Resume 도 같은 no-op)** · **Fleet 전체 비상정지가 conduit(gRPC · MQTT) 로봇에 닿지 않는다** — `probe-fleet-interface-conduit` 두 어댑터의 `interrupt` 가 로봇에 아무것도 보내지 않고 `Accepted` 를 돌려준다(`conduit.proto` 에 인터럽트 메시지가 없다). Fleet 는 안전 방송 · 수신 지연(`Lagged`) 때 모든 세션에 `EmergencyStop` 을 부르므로, stub 로봇만 실제로 멈춘다. 필요 = proto 인터럽트 rpc/토픽 · 로봇 쪽 처리 · 전달 실패 시 거절 응답. 같은 뿌리: conduit 프로토콜에 **태스크 실패 · 취소 신호가 없어** 취소된 conduit 태스크는 Fleet 세션의 `current_task` 를 풀지 못한다(완료는 `completed_tasks` 로 풀림 — #213 수정) | **로봇 시뮬레이터 작업(MS-006 · TASK-052 Three-Tier 시뮬레이션 엔진)과 함께**(Master #213) — 늦어도 실 로봇 연결 전 | #213 |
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

종결 목록: B3(#109) · B9(#210) · B82(#217 · ADR-077 — 끝난 주문 · 미션은 원장 커밋 뒤 메모리에서 빠지고 원장은 보존 90일 · 호스트 큐 상태 맵은 종결 1024 창 · 남은 `EventLog` 증가는 TASK-169 설계 §8) · B11(#208) · B19(#208) · B24(#125) · B30(#129) · B25(#130) · B35(#134) · B36(#136) · B37(#208) · B47(#208) · B48(#207) · B51(#146) · B55(#207) · B59(#198) · B61(#202) · B62(#205) · B63(#203) · B65(#205) · B67(#206) · B68(#206) · B66(#206) · B69(#206) · B70(#207) · B72(#208) · B73(#208) · B74(#210) · B75(#213 · TASK-189 Done)

**저심각·기록 (지시 시에만)**

종결 목록: C1(#117) · C2(#117) · C3(#117)

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **#234 (2026-09-30)** — 코드 `97e99e2c`(복원) · `9b6fb0f8`(관문) · `d025832e` · 디자인 `3ba636c5` · 기록 커밋. 푸시 한 번(`[skip ci]` — 이력에 리뷰 반입의 되돌림 `dbd21e03` · 되살림 `a83004d0` 이 남는다 · 트리 영향 없음). **남은 위험(기록)**: 늦은 경로 재시도의 취소 중복 방지(`handed`)와 「주문 작업이 없는 틱은 원장을 기다리지 않는다」는 테스트가 없다 · 인계 전에는 모르는 취소를 모두 쥔다(같은 id 는 한 번만) · 원장이 250 ms 넘게 걸리는 구간에서는 행이 바뀐 주문의 명령이 한 틱 늦게 나간다(의도 — 틱을 지킨다). 리뷰 클론 `sage/reviews` 에 보고서 밖 커밋 셋(`9b95f017` worker-sonnet · 되돌림 · 되살림)이 남아 있다 — `pull` 은 보고서만 집으므로 무해하고 다음 `review.py sync` 가 `main/develop` 으로 되돌리며 걷는다(손댈 것 없음).
- **#233 (2026-09-30)** — 코드 `016af403`(발급기) · `dbdb0edb`(토픽 · 허브 · 브로커 기능 · 관제 배선) · `93f38b6d`(스택 · 안내서) · `c77cb4aa`(`target/` 기준) · 기록 커밋 열. 세션 끝에 한 번 푸시(`[skip ci]` — 10/1 리셋 뒤 첫 푸시는 마커 없이 태워 #232 의 `.github/` 미검증 변경과 함께 이번 `Cargo.lock`(conduit 크레이트의 자기 dev-의존 한 줄) · rumqttd `validate-tenant-prefix` 를 세 OS 로 확인한다). **남은 위험(기록)**: 평문 빌드는 아무도 가두지 않음 · 위반은 로그뿐(알람 아님) · 접두 못 붙이는 타사 VDA5050 로봇 · 기동 때마다 관제 자신의 준비 확인 접속이 브로커 로그에 `Tls accept error … handshake eof` 한 줄을 남긴다(전부터 있던 것) · 로컬 `deploy/certs` 에 시연 로봇 인증서 `robot-1111….crt` 를 더했다(git 제외 자리).
- **#232 (2026-09-29)** — 코드 커밋 `e60ccfa7` · `ea44c205` · `b64a03b4` · `5a758aa1` · `2d2cbfea` · `80b8fb79` · `6f762c21` · 기록 `9e8f319a` · `c549775e` · `51be6e45` · `46382cdf` · `5be4edb4` · 마감 커밋. 세션 끝에 한 번 푸시(`[skip ci]` — 10/1 리셋 뒤 첫 푸시는 마커 없이 태우고 `.github/` 미검증 변경 · 이번 `Cargo.lock`(`process-wrap`) · Windows Job Object 를 세 OS 로 확인). **남은 위험(기록)**: 관문의 250 ms 대기는 원장이 멈추면 틱마다 걸린다(틱이 초당 ~3 번으로 느려짐 — 교통 인터럽트는 관문 앞이라 늦지 않지만 다음 틱이 늦다) · 원장 장애 알람 없음(S4) · 재접속 대조는 stub 이 실행 중 작업을 보고하지 않아 단위 테스트로만 검증 · conduit 자동 취소는 B79 전까지 알람으로 넘어감. 디자인 캔버스에 「실행 모드」 걷기가 남음.
- **#231 (2026-09-28)** — 커밋 `841b38b8`(N1 · 0092) · `b2c9de8c`(N2) · `a18eca44`(L8 · 0093) · `7dea5dd6`(테스트 정리 `ILIKE`) · `d2affa41`(L7 — proto 칸 셋 · 에이전트 · Solution · 관제) · `74f38be9`(N4) · 기록 커밋 · `401b62dc`/`f64565cb`(PROP-008 반입 · 기각). 모두 푸시(`[skip ci]`). **남은 위험(기록)**: 이중화 짝 · 감시자 구성원은 아직 PC 이름으로 가린다 — 설치본 id 로 옮길지 R9 · M5 전에 판단(TASK-193 §22 진행). 에이전트 `Configure.sw_instance_id` 는 옛 에이전트에 매 프레임 「없음」으로 보여 1분 간격으로 재전송된다(의도). 리뷰 클론 계약(`REVIEWER.md` · `AGENTS.override.md`, git 제외)에 「DB · 순서가 얽힌 지적 = 재현 테스트 초안」 추가.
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

**#233 (2026-09-30)**: **ADR-053 Amendment 1 — 브로커는 로봇을 제 토픽 안에 둔다**(Master 「구현 끝내고 조금 더 논의」 — 로봇마다 인증서 · 관제는 프로세스 안 링크 · 호환 기간 없음 · RSK-015 Closed) · **교통(TASK-134 · 135)은 리스크가 아니라 관제 정책 — 마일스톤 후보 · 일정 확인 뒤 재논의**(Master) · **VDA5050 은 3.0 이상만 지원**(Master 「확실하게 이야기하는 건」) · **rumqttd 는 고치지 않는다 · 가능한 있는 그대로 쓴다 · 보안 예외 없음**(Master) · **타사 VDA5050 로봇은 로봇 곁 중계 쪽으로 고민**(Master 마감) · VDA5050 토픽에서 `probe/v3/` 와 일련번호 자리는 불필요(Master — 기본형 `/tenants/{로봇}/{topic}` · 계약 개정은 TASK-142) · `target/` 경고선 60 GB · `cargo clean`(Master).

**#229 (2026-09-28)**: **ADR-083 에이전트는 표준 동작만 가진 도구**(Master 「MCP 처럼 자기 할 일만 · SW 업데이터처럼 수정할 일이 거의 없게」 · 「상세 동작 지정보다 표준화 — 타사 SW 도 같은 동작으로」 · 「승인」) — 표준 동작 여섯 · 실행은 서명된 패키지 안 파일만 · 판단은 Solution · 설치 뒤 크래시 루프 되돌림 = Solution · 안전해질 때까지 기다리는 설치 · DB 복귀 · 시간은 패키지로 · rpc 추가 = ADR. **ADR-082 D9 라이브 관제는 배경의 것**(Master 「승인」 · 「시뮬레이션 관제라는 말은 쓰지 않는다 · 라이브 = 실물 로봇 · 화면에서 확실히 가른다 · 승격은 시뮬레이션 설정을 떼고 패키징」 · L10 「라이브 복제 이유가 거기 있으니까」 시나리오는 복제 때 따라감).

**#225 (2026-09-27)** (끝): **거절 사유 `ExternalIdConflict`**(Master 승인) — 같은 `external_id` 에 같은 내용 = 첫 수락 응답(ADR-077 원장이 이미 그렇게 판정) · 다른 내용 = `ExternalIdConflict`(`DuplicateOrder` 는 더 보내지 않고 proto 번호 · 저장 별칭만 남김) → ADR-034 #225 개정.

**#225 (2026-09-27)** (뒤): **방식 b = §20 권고대로**(Master) — 표는 관제 프로세스가 쥔다(W1 개정) · 옛 주 DB 복귀는 에이전트 자동 · 짝 = Solution 원장 표 + API · 순서 = R11a 드릴 환경부터 → ADR-081 **D9**. 감시자 판정 세부(구현 선택): 끊긴 리스는 직전 보유 호스트 또는 동기로 보고된 대기 호스트만 · 감시자 재시작 뒤에는 자기 시작부터 리스 길이를 센다 · 보유 중 짝 삭제 409.

**#225 (2026-09-27)** (앞): **R10 분할**(Master 「승인」 — R10a = 방식 a 의 `builtin`: 주소 둘 · 멈춤 울타리 / R10b = 감시자 리스 · 다수결 · 짝 모델은 R11 과 함께) · **활성 찾기 = 주소 둘 규칙**(새 활성이 자기 주소를 알리는 방식 대신 · 로봇과 같은 규칙 · 새 상태 없음) · 멈춘 관제 = 종료 코드 4(구현 선택 — 반복 죽음에 셈) · `/status` 무거운 확인 칸은 R9 로 미룸(구현 선택) → ADR-081 #225 개정.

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
