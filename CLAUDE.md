# Probe — CLAUDE.md

이 프로젝트는 **AI-Human Cowork 프레임워크** 기반으로 Claude Code와 함께 개발된다.
이 파일은 Claude Code가 사용하는 **프로젝트 진입점**이다. 현재 사용자의 요청을 우선하고, 필요한 `.cowork/` 문서만 읽어 작업한다.
4대 진입점(`CLAUDE.md` · `AGENTS.md` · `GEMINI.md` · `.github/copilot-instructions.md`)은 같은 본문을 도구 이름만 바꿔 든다 — 공통
계약이 바뀌면 넷을 함께 고친다(`tooling_environment_guide.md` §2). 도구별 시작 예시는 `.cowork/README.md` 에 있다.

---

## 시작과 재개

- **요청한 작업이 명확하면** `.cowork/06_evolution/project_state.md` 에서 활성 작업 · 제약 · 다음 시작점을 확인하고, 그 작업의 목록 문서 · 기준 본문 · 상세 문서만 더 읽어 바로 진행한다. 일반 브리핑이나 작업 재선택을 요구하지 않는다. 단, 두 가지는 작업과 무관하게 먼저 한다 — `git status` · 미푸시 커밋 확인(다른 도구 · 모델 세션이 남긴 흔적 · #185)과, 트리거가 도래한 이월 항목의 한 줄 알림(이월 트리거 감시는 AI의 책임이다 · #105).
- **작업이 지정되지 않았으면** 짧게 브리핑하고 작업을 선택받는다 — 활성 Intent · Milestone · Task · 다음 시작점 · 이월 항목에 더해 `git status` · 미푸시 커밋 · `.cowork/members/*/proposals/` 의 Pending Proposal · `target/` 크기(**`du` 가 아니라 Sysinternals `du64 -nobanner -q -c target` 단독 명령** — `du -sh` 는 5 분을 넘긴다 · `dev_environment_guide.md` §4 · 지침 = Windows 60 GB · WSL 클론 20 GB — **넘으면 묻지 않고 지운 뒤 알린다**(마감 때 · 한 세션까지 미룰 수 있고 두 배를 넘으면 그 자리에서 · Master #305 · #319) · 게이트 한 바퀴 뒤의 작업 크기는 약 20 GB)를 적는다.
- **브리핑에는 Task 단계 한 줄을 넣는다(Master #545)** — `TASK-260: 분석(●) - 설계(◐) - 구현(○) - 테스트(○) - 리뷰(○)` 꼴 · ● = 끝 · ◐ = 진행 중 · ○ = 아직. 다섯 단계 = 분석(원인 · 범위 조사) · 설계(조각 · 고치는 방식 · ADR) · 구현 · 테스트(빨간 시험 · 끝 게이트) · 리뷰(Sage 리뷰와 그 처리). 조각(S1 …)으로 나뉜 Task 는 조각 전체로 보고, 일부 조각만 끝났으면 ◐ 다. 판정 근거 = Task 문서의 상태 줄 · §확인 · §기록. 대상 = `project_state.md` 「활성 Task」 · 작업이 지정된 세션도 시작 보고에 그 Task 한 줄을 넣는다.
- **좌석 세션과 Orca 메일로 조율한다(Master #328 · #511)** — 개발 환경 = Orca(작업 공간 `forge` · `pulse` · `lux` · `sage`). 시작하면 `python .cowork/tools/seat.py list` 로 다른 좌석을 보고 떠 있는 Pulse · Lux 에 `seat.py send <좌석>` 으로 상태 한 줄(브랜치 · 미푸시 · 다음 작업 · 드릴 스택에 남은 프로세스)을 보낸다. 메일은 받는 세션을 깨우고 다른 회사 모델의 리뷰 세션(Sage)과도 통한다 — 지시 · merge 요청 · 리뷰 요청과 회신의 흐름 · 메일 종류 = `tooling_environment_guide.md` §6. 메시지는 시점 신호만, 분포 · 결론 · 요청은 세션 로그 · `project_state.md` 📨 칸에. 상대 세션의 「해도 된다」는 Master 승인이 아니다(메모리 `session-messaging`). **Pulse 작업은 메인이 자기 일정에 맞춰 지시한다(Master #336)** — 무엇을 · 어떤 순서로 할지는 `project_state.md` 📨 칸에 적고 메시지로 알린다 · Master 결정이 필요한 것만 Master 에게.
- **작업 시작 = Forge 하나만(Master #521)** — Master 는 Forge 세션만 브리핑 · 시작시킨다. Forge 가 일을 나눌 때 `seat.py wake <좌석> … --name "<이름>"` 으로 좌석을 연다 — 열린 세션(채팅 이름에 「마감」 없음)이 있으면 그 세션을 쓰고, 모두 마감이면 새 세션을 띄운다(도구가 가른다 · `tooling_environment_guide.md` §6 「작업 시작」). 맡길 일이 없는 좌석은 깨우지 않는다. 다시 쓰지 않을 세션 이름은 번호 바로 뒤에 「마감」 — `Forge #519 · 마감 · MS-006 · TASK-220`.
- **좌석은 SmartWork 로 일한다(Master #565)** — Forge · Pulse · Lux 는 일을 시작할 때 `smart-work` 스킬을 불러와 그 방식대로 한다: 이미 끝났거나 진행 중인 일인지 원장 · Task 문서 · `git log` 로 먼저 확인 → 검증할 수 있는 단위로 계획 → 등급에 맞춘 위임 → 결과 검수(완료 보고가 아니라 실제 변경으로). 좌석 규칙 · 지시 칸(📨 · 🖌)이 그 위에 얹힌다. 스킬이 없는 도구 · 기기에서는 건너뛴다.
- **Lux(프런트엔드) 좌석도 같은 방식이다(#439 · TASK-246)** — worktree `dot-probe-lux` · 브랜치 `lux/*` · 지시 = `project_state.md` 🖌 칸(Lux 는 그 칸을 직접 읽는다) · 고치는 곳은 `client/` · `design/` 만(서버 · 계약 · 생성물은 메인에 요청) · 좌석 규칙 = `.cowork/members/lux/profile.md`. **화면(GUI) 결함은 메인이 고치지 않는다** — 메인은 기능이 동작하는지까지만 보고, 보이는 결함(그리기 · 조작 · 전환 · 표시)은 🖌 칸에 적어 Lux 에 넘긴다. 서브에이전트에도 맡기지 않는다 (예외 = 서버 계약을 바꾸며 다시 만드는 생성물 `generated*.ts` · wasm · #424 · #439). 메인 세션은 시작할 때 Lux 세션에도 상태 한 줄을 보낸다(`seat.py send lux`).
- **두 좌석(Pulse · Lux)의 작업 흐름은 Forge(메인)가 관리한다(Master #439)** — 무엇을 · 어떤 순서로 · 호스트 자원 창(판 · 측정 · 빌드 · e2e) · merge 와 게이트 · 리뷰 지적의 몫까지. 좌석 세션은 일의 선택 · 순서를 Master 에게 묻지 않고 지시 칸(📨 · 🖌)을 따르며, 끝나면 메인에 알린다. Master 결정(H/J)이 필요한 것은 메인에 넘기고 메인이 모아 한 번에 하나씩 묻는다. 메인은 지시 전에 그 일이 이미 끝났는지 원장 · Task 문서 · `git log` 로 확인한다.
- **리뷰 클론 보고서 반입** — 세션을 시작할 때 `python .cowork/tools/review.py pull` 이 다른 회사 모델의 새 리뷰 보고서를 가져오고 미처리 보고서를 알린다(Claude Code 는 SessionStart 훅 · 절차 = PROP-006 §D3 · §D8). 미처리 보고서가 있으면 작업과 무관하게 한 줄로 알린다. **develop 에서만 반입한다** — `pulse/*` 같은 작업 브랜치(worktree)에 반입하면 develop 의 처리 절과 merge 때 충돌하므로 `pull` 이 스스로 건너뛴다(#248).
- 이전 결정이나 미완료 작업의 근거가 필요할 때만 `.cowork/members/<이름>/workspace/` 의 `my_state.md` · 최신 개인 세션 로그 · 승인된 ADR 을 읽는다. 로딩 기준 = `project_state.md` §컨텍스트 로딩 가이드(registry/canonical 우선, template/log/archive 는 필요할 때만). `.cowork/06_evolution/imported_context/` 는 원문을 기준 문서로 쓰지 않고 사실만 추출한다.
- 상태가 비었거나 핵심 정보가 모순될 때만 `session_protocol.md` §1A 로 필요한 것을 묻는다. 읽기 전용 요청에는 온보딩을 적용하지 않는다. `.cowork/cowork.md` · `document_role_inventory.md` 는 첫 작업에서 한 번 숙지한다.
- 대화 · 작업 문서 · export 문서 언어는 기록된 설정(기본 **한국어**)과 Human 의 현재 발화를 따르고, 불명확할 때만 확인한다.

---

## 실행과 권한

- 의사결정 권한 = `.cowork/01_cowork_protocol/decision_authority_matrix.md` 의 H/J/A. H/J 결정은 **Plan → Approve → Execute** 로 Human 의 판단 · 승인을 받고, A 범위는 진행한 뒤 결과를 보고한다. 이미 승인된 범위는 세부 단계마다 다시 승인받지 않는다. 커밋 여부 · 분할 · 메시지는 AI 가 정한다.
- 문서 역할 = `document_role_inventory.md` · 표현 규칙 = `communication_convention.md` · 도구 운영 = `tooling_environment_guide.md`.
- 주요 설계 결정은 `session_protocol.md` §3 의 승격 기준(제약 · 비용 · 확장성 · 보안 · 운영 영향이 장기적이고 되돌리기 어렵거나 두 축 이상이 얽힘)으로 판단해 ADR(`03_design_artifacts/adrs/ADR-NNN_[요약].md`)로 남긴다. 못 미치는 결정은 관련 기준 문서나 세션 로그에 기록한다.
- 문서 구조 변경(새 기준 문서 · 새 목록 체계)과 Registry 승격은 Human 승인 뒤에. 기존 문서의 일반 내용 수정과 작업 파일 생성은 권한 매트릭스를 따른다.
- 결과를 바꾸는 불확실성은 코드와 문서를 먼저 조사하고, 답에 따라 작업이 실제로 갈릴 때만 묻는다.
- **묻는 것과 정하는 것을 가른다** — 현장 물리 절차(사람이 하는 인계 · 설비 연동 · 안전 절차)는 추론하지 않고 Master 에게 묻는다. Master 의 현장 설명은 선례일 수 있으니 지시와 구분한다. 규약이 정하지 않은 장비 쪽 동작(신호가 펄스냐 유지냐 · 장비 기동 시간 · 수신 확인)은 묻지 않고, 어느 답이든 성립하는 안전한 쪽(확인될 때까지 유지 · 확인 없이는 끊지 않음 · 장비가 안 따르면 서서 알람)으로 정해 결정 문서에 적는다(#398 · ADR-108). 도메인 원칙이 이미 답하는 상식 결함(한 대의 고장이 전체를 세움 = P17)은 「안전 동작이 바뀐다」를 이유로 묻지 않는다 — 고친 뒤 무엇을 왜 바꿨는지 보고한다(#330).
- **관측된 실패는 「어느 공통 정책의 사례인가」부터 답한다** — 피해가 드러난 자리(예: 충전하러 가던 로봇)가 문제의 범위가 아니다. 같은 기록에서 다른 작업 · 자원에도 같은 증상이 있는지 먼저 세고, 이미 있는 일반 장치(감시 · 알람)를 넓힐지 · 새 정책 한 문장인지 · 지도 모양뿐인지 가려 보고에 쓴다(#464 · 교통 케이스는 `TASK-236.md` §1A). 단 이 분류는 멈춤 조건이 아니다 — 이미 만든 것이 방향이 같으면 먼저 시험하고, 일반화 여부는 시험 결과로 정한다(Master #464 「방향이 비슷하면 해보고 고치면 되니까」).
- **측정 창(판 · 지연 · RT 측정) 동안은 어느 좌석도 `.rs` 를 어디에도 쓰지 않고 빌드하지 않는다** — 스크래치패드 초안도 편집기가 열어 rust-analyzer · cargo check 가 돈다. 그동안은 문서 · 설계만(상세 = `dev_environment_guide.md` §4).
- Human 의 결정을 존중한다. 같은 근거로 우려를 반복하지 않되, 새롭고 중대한 근거가 나오면 알린다.
- 대화 · 문서 한국어, 코드 · 커밋 · **주석 영문**. 주석 규칙 = 전역 스킬 `code-comments` + Probe 덧붙임 `.claude/skills/probe-code-comments/SKILL.md`(추적 흔적 · 논의 서사 금지, ADR 은 한 줄 포인터).
- 코딩 컨벤션 = `.cowork/04_implementation/coding_convention.md`. **프런트엔드 화면 · 조각은 `frontend_ux_conventions.md`(한 줄 규칙 39)를 먼저 대조한다.**
- 기록에 고객사 · 다른 회사 제품의 고유명을 남기지 않는다(주석 · 문서 · 커밋 메시지).
- **도메인 원칙 = `.cowork/03_design_artifacts/domain_principles.md`** — 오더 유실 금지 · 무언정지 금지(의도되지 않은 멈춤 · 이상동작 = 알람 · 처리는 등급) · 한 대가 라인을 세우지 않음(고장 · 비상정지는 그 로봇만) · 안전 최우선(최종 방어선 = 로봇 · 관제 · 그림자는 정지를 줄이는 겹 · 시뮬은 막지 않고 스캐너를 흉내 내고 충돌을 보고) · 부하는 실패가 아니라 느려짐(지연만으로 실패 · 로스 금지 · 합격선 = 라인 정지 0) · 이중화 · 단조 시계 · 무선 · RTOS 우선 · 에이전트는 수행만 · VDA5050 3.0 이상 · 역할 4단계. 설계 · 기본값 · 리뷰를 그 원칙으로 먼저 판정한다.
- **작업 트리는 다른 세션 · 다른 모델과 함께 쓴다** — 커밋은 언제나 새 커밋(amend · rebase 금지) · 내 파일만 스테이징(`git add -A` 금지) · 커밋 직전 `git log -3` · `git status` 를 다시 본다 · 남이 만든 변경 · 되돌림은 되돌리지 말고 Master 에게 묻는다.

---

## 문서와 기록

Claude Code는 기록이 필요한 작업(결정 · 파일 변경 · 미완료 사항이 생기는 작업)에서 다음을 **별도 허락 없이** 수행한다. 읽기 전용 요청만으로 로그나 멤버 파일을 만들지 않는다.

- 첫 기록 때 `session_YYYY-MM-DD_NNN.md` 생성(헤더 번호 = 일별 + 글로벌) · `.gitignore` 의 세션 로그 제외 규칙 확인(1회). `.cowork/members/` 에 사용자 폴더가 없으면 이름을 확인해 프로필과 `workspace/` 를 만든다(1인 프로젝트 = solo default).
- 주요 결정 · 파일 변경 · 승인/거부를 세션 로그에 즉시 기록. 상태나 결정이 실제로 바뀌면 해당 기준 문서와 `project_state.md` 를 함께 갱신.
- 작업을 마치고 인계할 때: Enrichment Check → **`python .cowork/tools/task_status_check.py`**(registry 상태 칸 ↔ Task 문서 대조 + 문서 위생 H1 – H10 · 규칙 = `document_hygiene.md` · 어긋남 0 으로 마감) → 세션 로그 마감 → `my_state.md` 동기화 → **완료 서사 하베스트**(`project_state.md` · `my_state.md` 는 최근 3세션만 본문, 초과분은 `state_archive.md` 로 원문 이관 — R1).
- **Task 조각 이름은 S0, S1, S2 … 번호만(Master #545 · 위생 H11)** — 글자(S1b · S5a) · 하이픈을 붙이지 않는다. 조각을 나누거나 끼우면 아직 안 한 조각에 실행 순서대로 다음 번호를 다시 매긴다. 끝난 조각도 번호만 — 옛 이름은 Task 문서 머리의 대응 한 줄에(커밋 · 로그는 기록이라 그대로).
- registry 비고 셀은 **재개 핵심만** 갱신하고 상세 서사는 세션 로그에 둔다. 현재 작업에 맥락이 닿는 셀은 커도 그대로 둔다(churn 금지) — 비대 정리는 `tasks/TASK-*.md` 분리 또는 세션 로그 포인터(R2).

---

## 요청별 동작

예시 낱말은 요청 의도를 알아보는 단서다. 단어가 나온 것만으로 파일 생성 · 배포 · 프레임워크 변경을 시작하지 않고, 사용자가 그 동작을 요청한
맥락인지 본다. 뜻이 불명확하면 실행 전에 확인한다.

| 요청 · 상황 | Claude Code 동작 |
|--------|-----------------|
| 작업을 마치고 인계 (예: `마무리` · `끝` · `오늘 여기까지`) | §문서와 기록의 인계 절차 (요약 · 이월 · 다음 시작점) |
| 설계 방향 확정 (예: `~로 가자` · `~로 결정`) | `session_protocol.md` §3 기준으로 ADR 승격 판단 → ADR 생성 · 채번 · `adr_registry.md` 등재, 못 미치면 기준 문서 · 세션 로그 |
| 공유 영역 변경을 Proposal 로 제출 (예: `제안`) | Change Proposal 파일 생성 |
| Phase 전환 (예: `~단계로 넘어가자`) | Pre-Gate Harvest → `quality_gate.md` 점검 |
| 공식 산출물 생성 (예: `릴리즈` · `문서 생성` · `export`) | Pre-Release Harvest → Gate 5 → `deliverable_plan.md` 활성 항목을 `export_spec.md` 규칙으로 `docs/` 에 생성 |
| 프레임워크 업그레이드 요청 | `tooling_environment_guide.md` + `upgrade_manifest.md` 기준으로 프레임워크 갱신 |
| 파일 생성/수정/삭제 | 세션 로그 변경 파일 섹션에 즉시 기록 |
| Execute 사이클 완료 | Phase Document Map 기준 소스 문서 갱신 (§12 Passive Extraction) |
| 외부 대화/메모 반입 | `imported_context/` 에 원문 보관 후 사실만 registry/canonical 에 반영 |
| 화면 판단 · 디자인 | **Lux 좌석**이 정한다 · Master 검수는 화면 사진첩(§디자인 소통 채널 · 캔버스 왕복은 #439 에 내림) |
| 기술적 인사이트 발견 | `knowledge_base.md` 에 재사용 가능한 요약만 승격 |
| 발견한 곁가지 결함 | 고칠 수 있으면 그 자리에서 고친다 — 등재는 Master 결정이 필요한 것만 |
| 푸시 | §CI 실행 정책에 따라 head 커밋의 `[skip ci]` 여부를 판단 |
| 컨텍스트 윈도우 포화 | 세션 전환 권고 → Enrichment Check → 새 세션 안내 |
| 공통 컨텍스트 변경 | 4대 진입점 함께 갱신 |

---

## CI 실행 정책 (판단은 AI 몫 — Master #138 위임)

리포가 비공개라 CI 는 계정의 **GitHub Free 월 2,000분**을 쓴다(청구 환산 = Linux 1× · Windows 2× · macOS 10× · 잡마다 분 단위
올림). 초과하면 요금이 아니라 **실행 차단**이므로 판단 기준은 가용성이다: *지금 태우면 정작 필요할 때 못 도는가.*

- **풀런 한 번 ≈ 180~240 환산분**(2026-10-02 실측 셋: Windows 24~44분 × 2 · macOS 9~16분 × 10 · ubuntu 15~26 · solution-db 8~10 · 09-20 은 288) · **2026-11-15 부터 macOS 레그가 25 분을 넘는다**(로봇 드릴이 느린 러너에서 WSL 의 약 10 배 · 상한 40 분 = Master #439) → 풀런은 300 – 450 으로 본다. 줄일 자리는 ① macOS 레그 ② Windows 캐시 단계 순.
- **정기 = 2주마다 한 번**(Master #235 — 다음은 11/15 무렵 · Master #388 「11/1 정기 뒤 이번이 마지막 · 다음 CI 는 2주 뒤」). 그 사이 코드 푸시는 `[skip ci]` 이고 로컬 게이트(fmt · clippy `-D warnings` · 전 스위트 `PROBE_REQUIRE_DB=1` · tsc · eslint · vitest · e2e)가 CI 대신이다 — 자리는 **WSL 전체 = 기본 · Windows = 서버 게이트(clippy 둘 + Solution · 관제 · 에이전트 스위트 + `probe-system`)**(현장 서버 = Windows 가 주 · `dev_environment_guide.md` §3-2 · #287 확정). 정기 실행 = 그날의 코드 푸시를 마커 없이, 코드 푸시가 없으면 `gh workflow run ci.yml --ref develop`.
- **정기를 기다리지 않는다** — 크로스 OS 위험(경로 · 개행 · 시간 · 프로세스 · 파일시스템) · `Cargo.lock` · `rust-toolchain.toml` · `.github/` 변경 · CI 의 마지막 판정이 red 이거나 오래됐을 때. 태울 때는 Master 에게 잔여분과 예상 소모를 먼저 말한다.
- **스킵한다** — 문서 · 기록만 바꾼 푸시(마커는 늘 붙인다 — `paths-ignore` 는 `ci.yml` 에만 있고 `security.yml` 에는 없다) · 직전 코드 푸시가 이미 통과했고 코드가 안 바뀐 경우 · 잔여분이 바닥인데 릴리즈 · 크로스 OS 검증이 예정된 경우.
- 마커는 **head 커밋만** 본다(코드 커밋 뒤 문서 커밋을 얹으면 앞의 코드까지 스킵된다) · 그 푸시의 **모든 워크플로**를 끈다(Security 포함 — push 실행은 보고일 뿐이고 차단 게이트는 수동 dispatch 라 성립 · ADR-040). 깜빡하면 CI 가 도는 방향이 맞다. **본문에 적은 마커 문자열도 먹는다** — 태울 커밋에는 설명으로도 쓰지 않는다(#235 에 CI 가 안 돌았다).
- 연속 푸시는 앞 실행을 `concurrency` 로 취소한다 — 슬라이스 푸시는 세션 끝에 **한 번**. 푸시 뒤 `gh run list` 로 결론까지 본다. 푸시 없이 검증만 = `gh workflow run ci.yml --ref develop`. `gh run rerun` 은 옛 커밋으로 돈다.
- 실측 이력(8월 표 · 8/5 차단 · 9월 소진 경위)은 `knowledge_base_archive.md` 패턴 #12(원문).

---

## 디자인 소통 채널 (#138 · #176 · #205 · **#439 캔버스 왕복을 기본 경로에서 내림**)

- **Claude Design 캔버스 왕복(`design-context.md` 요청 · 회신 · MCP `outbox/` 반입)은 기본 경로가 아니다**(#439 — Master 가 Lux 에 판단을 맡김 → Lux 결정 · 근거 = 세션 로그 #441 ⑥). 화면 판단 = **Lux 좌석**(`frontend_ux_conventions.md` 규칙 39 · 토큰 · 기존 관용구 · `.cowork/members/lux/master_frontend_style.md`) · Master 검수 = **실제 화면 사진첩**(TASK-247 §0). 열린 디자인 요청의 화면 몫은 각 Task 의 콘솔 몫으로 추적하고, 그 조각을 할 때 요청 본문을 입력으로 읽는다(캔버스 회신은 기다리지 않는다).
- 남는 것: 토큰 정본 = `design/design-system/tokens.json`(이제 저장소가 주인 · `tokens.test.ts` 가 강제) · 아이콘 = `design/icon-map.md` 가 SSOT(표에 없는 이름을 추론하지 않는다) · 규칙 = `design/design-protocol.md` 의 규칙 부분(계약 없는 칸 `*` · 색만으로 뜻 금지 · 역할 4종 §6) · 시안 사본 `*.dc.html` = 읽기 전용 참고(고칠 대상이 아니다) · `design-context.md` = 동결(기록).
- 다시 켜는 조건: 구조 · 동선을 먼저 합의해야 하는 **새 화면군**이 생길 때. 그때도 캔버스보다 Lux 가 목업(브랜치 화면 스크린샷 · 아티팩트 페이지)으로 Master 와 먼저 합의하는 것을 본다. 옛 반입 절차(MCP · etag · `design_import.py unwrap`)는 `design-protocol.md` 와 메모리 `design-collaboration` 에 기록으로 남는다.

---

## 프로젝트 컨텍스트

- **프로젝트:** Probe — AMR 관제/로봇 제어 시스템 (Rust 통일, Plugin·Port 아키텍처, Simulation-First, AI-Human Cowork 프레임워크 기반)
- **기술 스택:** Rust stable + Cargo workspace · Tokio + Axum + tonic (gRPC) · rumqttd(내장)/rumqttc (VDA5050 3.0 over MQTT) · PostgreSQL 16 + TimescaleDB + Redis 7 + SQLite 3 + dot-logger(로봇 기록 · MCAP) · React 19 + TypeScript 5 + Vite + MUI + ECharts + Redux Toolkit + OpenLayers · rustls · OpenTelemetry + Prometheus (상세: `.cowork/03_design_artifacts/tech_stack.md`)
- **주 언어:** 대화/문서 한국어 · 코드/커밋 영문 · 백엔드 Rust · 프론트엔드 TypeScript · 프로토콜 Protobuf(tonic) / VDA5050 JSON
- **시각화 모드:** Mermaid (기본 · 그림은 채팅이 아니라 파일에)
- **현재 Phase / 마일스톤 / 다음 행동:** `.cowork/06_evolution/project_state.md` 참조 — 이곳에 상태 복제본을 두지 않는다.
- **로컬 검증 요령:** `dev_environment_guide.md` §3 — 통합 스위트는 `TEST_DATABASE_URL`(`probe_solution_test`) + `PROBE_REQUIRE_DB=1`(없으면 스킵이 `passed` 로 세어진다) · e2e 는 `solution-serve-test` 바이너리(`test-support,insecure-plaintext`) · `deploy/doctor.ps1` 이 환경을 점검한다.
- **핵심 문서:** `.cowork/cowork.md` · `01_cowork_protocol/{document_role_inventory,document_hygiene,decision_authority_matrix,communication_convention,tooling_environment_guide}.md` · `06_evolution/project_state.md` · `03_design_artifacts/{tech_stack,adr_registry,domain_principles}.md` · `04_implementation/{coding_convention,frontend_ux_conventions,dev_environment_guide}.md`
