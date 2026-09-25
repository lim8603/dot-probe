# Probe — CLAUDE.md

이 프로젝트는 **AI-Human Cowork 프레임워크** 기반으로 Claude Code와 함께 개발된다.
이 파일은 Claude Code가 세션 시작 시 참조하는 **프로젝트 컨텍스트 파일**이다. 4대 진입점(`CLAUDE.md` · `AGENTS.md` ·
`GEMINI.md` · `.github/copilot-instructions.md`)은 같은 본문을 도구 이름만 바꿔 든다 — 공통 계약이 바뀌면 넷을 함께 고친다
(`tooling_environment_guide.md` §2).

---

## 세션 시작 시 (Session Start Checklist)

1. 이 파일을 읽고 프로젝트 컨텍스트와 협업 규칙을 파악한다.
2. `.cowork/cowork.md` · `.cowork/01_cowork_protocol/document_role_inventory.md` — **첫 세션에서 1회 숙지** (이미 파악했으면 생략).
3. `.cowork/06_evolution/project_state.md` — 현재 Phase · 활성 Intent · Milestone · **다음 시작점**. 안의 Context Loading Guide 대로 registry/canonical 을 먼저 로드한다.
4. 대화 언어(기본 **한국어**) · 작업 문서 언어 · export 문서 언어를 확인한다.
5. `.cowork/members/<이름>/workspace/session_logs/` 최신 개인 세션 로그로 이전 맥락을 복원한다.
6. `.cowork/06_evolution/imported_context/` 는 필요할 때만 — 원문을 기준 문서로 쓰지 않고 사실만 추출한다.
7. `.cowork/members/` 에 사용자 폴더가 없으면 이름을 확인해 프로필과 `workspace/` 를 만든다(1인 프로젝트 = solo default).
8. `.cowork/members/*/proposals/` 에 Pending Proposal 이 있으면 Master 에게 알린다.
9. 키워드를 공지한다: `마무리` · `~로 가자` · `제안` · `~단계로 넘어가자` · `릴리즈`.
10. 현황 · 활성 Intent/Milestone · 활성 Task 를 **브리핑으로 먼저** 낸다. 브리핑에는 `git status` · 미푸시 커밋 · 디자인 미반입 변경 · `target/` 크기(100 GB 초과 시 `cargo sweep --maxsize 60` 권고)를 적는다.
11. Human 의 응답을 브리핑과 매칭해 작업 모드를 정한 뒤 **Plan → Approve → Execute** 로 진행한다.

---

## 핵심 규칙

- 의사결정 권한 = `.cowork/01_cowork_protocol/decision_authority_matrix.md` · 문서 역할 = `document_role_inventory.md` · 표현 규칙 = `communication_convention.md` · 도구 운영 = `tooling_environment_guide.md`.
- 주요 설계 결정은 ADR (`03_design_artifacts/adrs/ADR-NNN_[요약].md`) — `~로 가자` / `~로 결정` 이 트리거다.
- 세션 로딩은 registry/canonical 우선, template/log/archive 는 필요할 때만.
- 문서 구조 변경과 Registry 승격은 Human 승인 뒤에. 불확실하면 추측하지 말고 묻는다 — 단 답에 따라 작업이 실제로 갈릴 때만.
- Human 의 최종 결정을 존중하고, AI 의 우려 표명은 1회로 제한한다.
- 대화 · 문서 한국어, 코드 · 커밋 · **주석 영문**. 주석 규칙 = `.claude/skills/code-comments/SKILL.md`(추적 흔적 · 논의 서사 금지, ADR 은 한 줄 포인터). 커밋 여부 · 분할 · 메시지는 AI 가 정한다.
- 코딩 컨벤션 = `.cowork/04_implementation/coding_convention.md`. **프런트엔드 화면 · 조각은 `frontend_ux_conventions.md`(한 줄 규칙 39)를 먼저 대조한다.**
- 기록에 고객사 · 다른 회사 제품의 고유명을 남기지 않는다(주석 · 문서 · 커밋 메시지).

---

## 자동 기록 (Auto-Recording)

Claude Code는 다음을 **별도 허락 없이** 수행한다:

- 세션 시작 시 `session_YYYY-MM-DD_NNN.md` 생성(헤더 번호 = 일별 + 글로벌) · `.gitignore` 의 세션 로그 제외 규칙 확인(1회).
- 주요 결정 · 파일 변경 · 승인/거부를 세션 로그에 즉시 기록. 주요 상태 변경 시 `project_state.md` 를 함께 갱신.
- `마무리` 선언 시: Enrichment Check → **`python .cowork/tools/task_status_check.py`**(registry 상태 칸 ↔ Task 문서 대조) → 세션 로그 마감 → `my_state.md` 동기화 → **완료 서사 하베스트**(`project_state.md` · `my_state.md` 는 최근 3세션만 본문, 초과분은 `state_archive.md` 로 원문 이관 — R1).
- registry 비고 셀은 **재개 핵심만** 갱신하고 상세 서사는 세션 로그에 둔다. 현재 작업에 맥락이 닿는 셀은 커도 그대로 둔다(churn 금지) — 비대 정리는 `tasks/TASK-*.md` 분리 또는 세션 로그 포인터(R2).

---

## 자동화 규칙 (Automation Rules)

| 트리거 | Claude Code 자동 동작 |
|--------|-----------------|
| 파일 생성/수정/삭제 | 세션 로그 변경 파일 섹션에 즉시 기록 |
| `~로 가자` / `~로 결정` · 설계 결정 발생 | ADR 파일 생성 · 채번 · `adr_registry.md` 등재 |
| `제안` | Change Proposal 파일 생성 |
| Execute 사이클 완료 | Phase Document Map 기준 소스 문서 갱신 (§12 Passive Extraction) |
| `~단계로 넘어가자` · Phase 전환 | Pre-Gate Harvest → `quality_gate.md` 점검 |
| `릴리즈` / `문서 생성` / `export` | Pre-Release Harvest → Gate 5 → `deliverable_plan.md` 활성 항목을 `export_spec.md` 규칙으로 `docs/` 에 생성 |
| 외부 대화/메모 반입 | `imported_context/` 에 원문 보관 후 사실만 registry/canonical 에 반영 |
| 디자인 질의/회신 | **`design/design-context.md` 한 곳으로만** (§디자인 소통 채널) |
| 기술적 인사이트 발견 | `knowledge_base.md` 에 재사용 가능한 요약만 승격 |
| 발견한 곁가지 결함 | 고칠 수 있으면 그 자리에서 고친다 — 등재는 Master 결정이 필요한 것만 |
| 푸시 | §CI 실행 정책에 따라 head 커밋의 `[skip ci]` 여부를 판단 |
| `업그레이드` | `tooling_environment_guide.md` + `upgrade_manifest.md` 기준으로 프레임워크 갱신 |
| 컨텍스트 윈도우 포화 | 세션 전환 권고 → Enrichment Check → 새 세션 안내 |
| 공통 컨텍스트 변경 | 4대 진입점 함께 갱신 |

---

## CI 실행 정책 (판단은 AI 몫 — Master #138 위임)

리포가 비공개라 CI 는 계정의 **GitHub Free 월 2,000분**을 쓴다(청구 환산 = Linux 1× · Windows 2× · macOS 10× · 잡마다 분 단위
올림). 초과하면 요금이 아니라 **실행 차단**이므로 판단 기준은 가용성이다: *지금 태우면 정작 필요할 때 못 도는가.*

- **풀런 한 번 ≈ 288 환산분**(2026-09-20 실측: macOS 12분 × 10 · Windows 64분 × 2(그중 캐시 업로드 11분) · ubuntu 28 · solution-db 8). 줄일 자리는 ① macOS 레그 ② Windows 캐시 단계 순.
- **지금(9월 잔여)** — 모든 푸시에 `[skip ci]`. 로컬 게이트(fmt · clippy `-D warnings` · 전 스위트 `PROBE_REQUIRE_DB=1` · tsc · eslint · vitest · e2e)가 CI 대신이다. **리셋(10/1) 뒤 첫 푸시는 마커 없이** 태우고, 그때 `.github/` 미검증 변경(`solution-db` 잡 · `PROBE_TEST_MDNS`)을 확인한다.
- **여유가 있을 때 돌린다** — TASK·슬라이스 완료의 마지막 푸시 · 크로스 OS 위험(경로 · 개행 · 시간 · 프로세스 · 파일시스템) · `Cargo.lock` · `rust-toolchain.toml` · `.github/` 변경 · CI 의 마지막 판정이 red 이거나 오래됐을 때. 태울 때는 Master 에게 잔여분과 예상 소모를 먼저 말한다.
- **스킵한다** — 문서 · 기록만 바꾼 푸시(마커는 늘 붙인다 — `paths-ignore` 는 `ci.yml` 에만 있고 `security.yml` 에는 없다) · 직전 코드 푸시가 이미 통과했고 코드가 안 바뀐 경우 · 잔여분이 바닥인데 릴리즈 · 크로스 OS 검증이 예정된 경우.
- 마커는 **head 커밋만** 본다(코드 커밋 뒤 문서 커밋을 얹으면 앞의 코드까지 스킵된다) · 그 푸시의 **모든 워크플로**를 끈다(Security 포함 — push 실행은 보고일 뿐이고 차단 게이트는 수동 dispatch 라 성립 · ADR-040). 깜빡하면 CI 가 도는 방향이 맞다.
- 연속 푸시는 앞 실행을 `concurrency` 로 취소한다 — 슬라이스 푸시는 세션 끝에 **한 번**. 푸시 뒤 `gh run list` 로 결론까지 본다. 푸시 없이 검증만 = `gh workflow run ci.yml --ref develop`. `gh run rerun` 은 옛 커밋으로 돈다.
- 실측 이력(8월 표 · 8/5 차단 · 9월 소진 경위)은 `knowledge_base.md` 인사이트 12.

---

## 디자인 소통 채널 (#138 · #176 · #205)

- 규약 = [`design/design-protocol.md`](design/design-protocol.md)(디자인 발급 · 서식 SSOT). 창구 = **`design/design-context.md` 한 파일**. 시안(`*.dc.html`) · `support.js` · `icon-map.md` 도 `design/` 에.
- 내장 `DesignSync` 는 이 환경에서 인증 불가(anthropics/claude-code #75024) — 왕복은 **파일로**.
  - **구현 → 디자인**: `design-context.md` 에 `## 🎨 새 요청` 블록. 커밋 · 푸시 불필요(디자인이 로컬을 읽는다) — Master 가 「동기화」.
  - **디자인 → 구현**: Master 「동기화」 → `mcp__claude_design__*` 로 캔버스 `outbox/` 를 직접 읽는다(`ToolSearch select:` 로 스키마 먼저 · 「프로브」 = `84e1f033-ee53-409c-993d-cc364d666311`). `outbox/urls.md` = 이번 판 정본 표 · `*-append*.md` 는 엔티티 복원해 `design-context.md` 에 얹기 · 시안은 **바이트 그대로**(큰 파일은 tool-results txt → `python design/design_import.py unwrap <txt> <제자리> --size N`, `--size` = `list_files` 의 캔버스 크기 · 안 맞으면 쓰지 않는다) → 커밋. **캔버스에는 쓰지 않는다 · `outbox` 폴더는 저장소에 만들지 않는다.** 브리핑 때 `list_files` etag 를 마지막 반입 커밋 시각과 대조해 미반입 변경을 먼저 말한다.
- 마스터 지시로 바뀐 시안은 `design-protocol.md` §3 「🧭 마스터 요청」 서식으로 `design-context.md` 맨 아래에 온다 — 계약 요청만 골라내면 닫는다.
- 아이콘은 `icon-map.md` 가 SSOT — 표에 없는 이름을 추론하지 않는다. 계약 없는 칸 `*` · 색만으로 뜻 금지 · 역할 4종 = `design-protocol.md` §6.
- 시안 사본은 **레퍼런스이지 고칠 대상이 아니다** — 틀렸으면 캔버스에서 고친다.

---

## 키워드 요약

| 키워드 | 자동 동작 |
|--------|-----------|
| `마무리` / `끝` / `오늘 여기까지` | Enrichment Check → 세션 종료 처리 (요약 · 이월 · 다음 컨텍스트) |
| `~로 가자` / `~로 결정` | ADR 생성 |
| `제안` | Change Proposal 생성 |
| `~단계로 넘어가자` | Pre-Gate Harvest → Quality Gate 점검 |
| `릴리즈` / `문서 생성` / `export` | Pre-Release Harvest → Gate 5 → 기본 추천 14종 + 승인된 확장 산출물 생성 (`docs/`) |
| `업그레이드` | 프레임워크 갱신 |

---

## 프로젝트 컨텍스트

- **프로젝트:** Probe — AMR 관제/로봇 제어 시스템 (Rust 통일, Plugin·Port 아키텍처, Simulation-First, AI-Human Cowork 프레임워크 기반)
- **기술 스택:** Rust stable + Cargo workspace · Tokio + Axum + tonic (gRPC) · rumqttd(내장)/rumqttc (VDA5050 3.0 over MQTT) · PostgreSQL 16 + TimescaleDB + Redis 7 + SQLite 3 + InfluxDB 2.x · React 19 + TypeScript 5 + Vite + MUI + ECharts + Redux Toolkit + OpenLayers · rustls · OpenTelemetry + Prometheus (상세: `.cowork/03_design_artifacts/tech_stack.md`)
- **주 언어:** 대화/문서 한국어 · 코드/커밋 영문 · 백엔드 Rust · 프론트엔드 TypeScript · 프로토콜 Protobuf(tonic) / VDA5050 JSON
- **시각화 모드:** Mermaid (기본 · 그림은 채팅이 아니라 파일에)
- **현재 Phase / 마일스톤 / 다음 행동:** `.cowork/06_evolution/project_state.md` 참조 — 이곳에 상태 복제본을 두지 않는다.
- **로컬 검증 요령:** `dev_environment_guide.md` §3 — 통합 스위트는 `TEST_DATABASE_URL`(`probe_solution_test`) + `PROBE_REQUIRE_DB=1`(없으면 스킵이 `passed` 로 세어진다) · e2e 는 `solution-serve-test` 바이너리(`test-support,insecure-plaintext`) · `deploy/doctor.ps1` 이 환경을 점검한다.
- **핵심 문서:** `.cowork/cowork.md` · `01_cowork_protocol/{document_role_inventory,decision_authority_matrix,communication_convention,tooling_environment_guide}.md` · `06_evolution/project_state.md` · `03_design_artifacts/{tech_stack,adr_registry}.md` · `04_implementation/{coding_convention,frontend_ux_conventions,dev_environment_guide}.md`
