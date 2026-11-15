# TASK-246 — 프런트엔드 전담 좌석 세우기 (Lux 겸임을 풀어 별도 세션으로)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#439)** — S0 메인 몫 Done: worktree `D:\GitHub\lim8603\dot-probe-lux`(`lux/next`) · 좌석 문서(`members/lux/profile.md` · 네 진입점 · 좌석 표) · 지시 칸(`project_state.md` 🖌) · 빌드 표 `dev_environment_guide.md` §2-5(피처 · 산출물 자리 · e2e 를 판 스택과 따로) · 첫 일감 TASK-247 · 전역 지침 문구 「모은다」 → 「Lux 에 넘긴다」(Master 승인 #439) · 디자인 로그인(Master 터미널 CLI · 12/14 까지 = B156) · 남음 = Master 가 Lux 세션 띄우기 · Lux 첫 고침(`playwright.config.ts` 가 포트 env 를 읽게) → S1 TASK-247 첫 조각의 merge 왕복 → S2 |
| 경위 | Master #436 「서버에 관제 도메인 로직이나 알고리즘 몰두하는 메인이 프론트엔드까지 순차적으로 담당하는게 맞나 싶어서」 → 권고(전담 세션 병행 · 「화면 결함은 모은다」 규칙은 한 세션이 순차로 맡아 생긴 임시방편) → Master 「.cowork 위생 정리 → 프론트엔드 전용 좌석 늘리기 → 업무 복귀」 · 「각각 하나씩 새로운 TASK 로 예약해줘」 → #439 「TASK-246 시작 · 리뷰 내용도 프런트엔드 좌석의 업무로」 · 「rust 프로젝트들의 피처랑 타겟도 정리」→ 「권고대로」(빌드 표 하나 · 피처 자체의 정리는 표를 본 뒤) |
| Milestone | 협업 과정 · 첫 일감은 MS-007 Solution Client |
| 담당 | 메인(세우기 · 지시) · Master(전역 지침 문구 · 디자인 로그인) |
| 착수 시점 | **TASK-245(`.cowork` 위생 정리) 뒤** — 새 좌석이 낡은 문서로 시작하지 않게. TASK-244(관제 코어 파일 분리)와는 무관(프런트엔드는 `client/` 만 건드린다) |
| 연결 | TASK-245 · TASK-214(콘솔 구현 몫) · TASK-191 · TASK-239 · 이월 B147(화면 결함 모음) · Pulse 좌석 선례(#243 · #328 · #336 · 메모리 `session-messaging`) |

## 1. 왜

- 관제 정책 · 알고리즘은 판 → 분석 → 고침이 이어져 「서버가 한 단락 끝나면 화면」이 오지 않는다 — 화면이 늘 밀린다.
- 모아 둔 화면 결함(B147)은 서버가 바뀔 때마다 재현 조건이 달라져 낡는다.
- 화면은 운영자가 관제를 보는 창이다 — 「무언정지 금지」는 알람이 사람에게 보이는 것까지다.
- 화면이 API 를 실제로 써야 계약의 빠진 칸이 드러난다 — 지금은 그 확인이 늦다.
- 프런트엔드는 `client/` 안에서 일해 메인 · Pulse 와 파일이 겹치지 않는다(Pulse 는 `fleet_core.rs` 를 함께 건드려 함수 단위 조율이 필요하다).

## 2. 정할 것 · 준비 (S0)

- **작업 자리**: worktree(`lux/next` 가칭) · merge 는 메인이 모아서 받고 게이트 한 번(클라이언트 게이트 = tsc · eslint · vitest · e2e).
- **지시 방식**: Pulse 와 같게 — `project_state.md` 에 프런트엔드 지시 칸 · 메시지는 시점 신호만 · 결론은 파일에.
- **경계**: `client/` · `design/` 만. 서버 API 가 필요하면 고치지 않고 메인에 요청(계약 변경) → 메인이 일정에 넣음. OpenAPI · wasm 생성물은 메인의 서버 변경 뒤 재생성 순서를 정한다.
- **이 호스트 자원**: e2e 는 Solution 서버(8080) · DB 가 필요하고 판 스택이 같은 포트를 쓴다 → 판 동안 e2e · 빌드 멈춤(시작 · 끝 메시지) 또는 e2e 용 포트 분리.
- **디자인 창구**: `design/design-context.md` 왕복을 그 좌석이 맡는다. `claude_design` MCP 가 403 으로 연결 실패 중(#434 · #436) → Master `/design-login` 뒤 미반입 변경부터 반입.
- **규칙 바꿈(Master 몫)**: 전역 `~/.claude/CLAUDE.md` 의 「Probe 의 화면(GUI) 결함은 지금 고치지 않고 모은다」 · 메모리 `design-collaboration` 의 「GUI 는 나중 MS」 → 「메인은 화면 결함을 프런트엔드 지시 칸에 적고, 프런트엔드 좌석이 고친다」로. 문구는 메인이 제안 · Master 가 고친다.
- **문서로 시작할 수 있는지**: TASK-245 §4 의 확인(새 좌석이 상태 문서 → 원장 → Task 문서로 읽어 낡은 사실 없이 시작).

## 3. 조각

- **S0** — 위 준비 · 4대 진입점에 좌석 한 줄 · `decision_authority_matrix.md` 좌석 표 · `team_board.md`.
- **S1** — 좁은 첫 범위로 조율 방식 검증: 서버 변경 없이 되는 일(B147 화면 결함 · TASK-214 뒤쪽 조각).
- **S2** — 계약이 얽힌 조각으로 넓힘(TASK-214 앞쪽 A1 · A2 · TASK-191 · TASK-239 S5).

## 3A. S0 에서 정한 것 (#439)

| 칸 | 정한 것 | 왜 |
|---|---|---|
| 작업 자리 | worktree `D:\GitHub\lim8603\dot-probe-lux` · 브랜치 `lux/<작업>`(첫 브랜치 `lux/next`) · `.claude/settings.local.json` = Pulse worktree 판(리뷰 반입 훅 없음) | Pulse 선례 그대로 — 반입은 develop 에서만(#248) |
| 지시 · 기록 | `project_state.md` 🖌 칸(메인이 쓴다) · 메시지 = 시점 신호 · 세션 로그 = Master 폴더에 Lux 좌석으로 | Pulse 와 같은 방식(#328 · #336) |
| 경계 | `client/` · `design/` 만 · 생성물(`openapi.json` · `generated*.ts` · wasm)은 서버를 바꾼 메인이 같은 커밋에서 다시 만든다 | 생성물을 두 좌석이 만들면 서로 덮는다 · Lux 가 빌드하는 Rust 를 하나로 줄인다 |
| 피처 · 산출물 자리 | `dev_environment_guide.md` §2-5 빌드 표(바이너리 14 · 피처 · 좌석 · `target/` 자리마다 지침 · Lux 15 GB) | Master #439 — 피처를 빠뜨린 사고(#129 · #436)와 worktree 마다 커지는 `target/` |
| 판 ↔ e2e | **포트 분리**(Solution 8180 · 27520 · 27521 · vite 5273) + **e2e 전용 DB** `probe_solution_e2e` + 저장소 `storages/e2e/` | 멈추고 기다리는 방식은 판(30 분 이상)마다 Lux 를 세운다 · 개발 DB 에 남은 e2e 데이터가 첫 화면을 차지했다(B147 ⑥) · `playwright.config.ts` 의 `reuseExistingServer` 가 판 스택의 vite(5173)를 그대로 쓸 수 있다 |
| Pulse 측정 창 | Lux 는 Pulse 가 지연 · RT 를 재는 동안 빌드하지 않는다 — e2e 서버 빌드 전에 메인에 시점 신호 | 전역 지침(#388 ⑱-27) |
| 디자인 창구 | Lux 가 `design/design-context.md` 왕복을 맡는다 · `/design-login` 은 VS Code 확장에 없어 Master 가 터미널 CLI 에서 승인(#439) · 그 로그인은 단독 Claude Design 용이라 2026-12-14 까지 = 이월 B156 | Master 몫 Done |
| 첫 일감 | TASK-247(B147 + 리뷰 2026-11-11 2부 · 3부) | Master #439 |

## 4. 확인 (끝났다고 말할 조건)

- 프런트엔드 세션이 worktree 에서 일감 하나를 끝내 메인이 merge · 게이트한 왕복이 한 번 돌았다.
- 판과 e2e 가 서로를 깨지 않는 방식이 정해져 한 번 실제로 겹쳐 봤다.
- 전역 지침 · 메모리의 「화면 결함은 모은다」가 새 규칙으로 바뀌었다.
