---
name: probe-code-comments
description: Probe 저장소에서 코드 주석 · 문서 주석을 쓰거나 고치거나 검토할 때, 전역 `code-comments` 스킬(공통 규칙)에 더하는 Probe 전용 규칙 — OpenAPI 설명 재생성, 용어집, 건드리지 않는 생성물 · 마이그레이션, 주석 정리 도구(TASK-190). 전역 `code-comments` 를 먼저 불러온 뒤 함께 읽는다.
---

# 코드 주석 규칙 — Probe 덧붙임

주석 규칙의 **정본은 전역 스킬 `code-comments`** 다(모든 저장소 공통 — 원본 `lim8603/orca-extensions` 의 `skills/code-comments/SKILL.md`). 이 파일은 Probe 에서만 더하는 규칙이고, 공통 규칙과 같은 절 번호를 쓴다. 둘이 어긋나면 이 파일을 따른다.

- 먼저 `code-comments` 를 불러온다(Skill: code-comments). 편집 전 훅(`.claude/hooks/comment_skill_gate.py`)이 세션 첫 코드 편집에서 이를 확인한다.
- Probe 에서 주석은 **영문으로만** 쓴다.

## 2. 형식 — Probe 추가

- Solution · Fleet · order-sim 의 DTO · 핸들러에 붙은 `///` 와 `description = "…"` 는 **OpenAPI 설명**이 된다(utoipa). 고쳤으면 `openapi.json` 을 재생성하고(바이너리는 stdout 출력 → `> openapi.json`) 클라이언트는 `npm run gen:api`. 커밋본 일치 테스트가 강제한다.

## 3. 남긴다 — Probe 밀도 기준

- 밀도 기준의 파일럿 = `core/probe-tls` · `client/src/components/master`(Master #213). 선언 머리의 목적 · 사유 · 함정은 필요한 만큼 문단으로 남긴다.

## 4. 걷는다 — Probe 추가

- 추적 흔적의 Probe 예: `TASK-013(b-1)` · `#153` · `MS-007` · `S2` · `B63` · `D10` · `Amendment 2` · `Master`.
- 이 저장소의 `.cowork/` 문서는 `docs/` 로 정제되므로, 코드에서 TASK · 세션 번호를 가리켜도 읽는 사람에게 닿지 않는다. ADR 만 한 줄 포인터(`See ADR-066.`)로 남긴다.
- 주행 · 교통 정책의 핵심 판정 함수에는 문서 주석 끝에 `Policy TP-NN.` 한 줄을 둔다(대응표 = `docs/policies/README.md`). 추적 흔적이 아니므로 걷지 않고, 함수를 옮기면 함께 옮긴다.

## 5. 자리와 정돈 — Probe 추가

- 연속 빈 줄은 하나 — Rust = `rustfmt` · TS = eslint `no-multiple-empty-lines`.
- 문서 주석 · 속성 밀림: 편집 전 훅이 기존 항목 앞 끼워 넣기를 한 번 막고 알린다(의도면 다시 시도). 훅은 Edit 도구만 보고 **스크립트 편집은 못 본다** — 스크립트로 끼웠으면 그 자리 위 15줄을 다시 읽는다(#355).

## 6. 언어 · 용어 — Probe 추가

- 한국어 도메인 낱말은 [`domain_glossary.md`](../../../.cowork/02_project_definition/domain_glossary.md) 의 영문 열로 쓴다(운반물 = payload · 설비 = equipment · 작업양식 = job template · 규약 = protocol · 주문 = order · 임무 = mission · 개체 = instance). **코드 식별자와 같은 낱말**을 고른다.
- 사람이 화면에서 읽는 문구는 i18n 의 몫이다(ADR-076) — 코드에 한국어 문구를 새로 박지 않는다.

## 7. 표식 — Probe 추가

- `#[allow(..., reason = "...")]` 의 `reason` 문자열과 `Cargo.toml` 의 `description` 도 주석과 같은 규칙이다.

## 8. 건드리지 않는 것 — Probe 목록

- **마이그레이션 SQL**(`servers/*/migrations/`) — `sqlx::migrate!` 가 체크섬을 기록한다. 주석 한 줄만 바꿔도 기존 DB 가 기동을 거부한다.
- 생성물 — `proto/probe-proto` 의 생성 코드 · `client/src/api/generated*.ts`(재생성만) · `openapi.json`(재생성만).
- `.cowork/` · `design/` · `docs/` — 문서이지 소스가 아니다.

## 10. 정리 작업(TASK-190)의 확인 — Probe 도구

- 동작 불변: `.cowork/tools/comment_only_diff.py` 로 주석 · 공백만 바뀌었는지 확인한다. 문자열 리터럴 변경(테스트 메시지 · OpenAPI 설명)은 목록으로 보고, 코드 토큰이 바뀌면 실패다.
- 재발 방지: `.cowork/tools/comment_lint.py` 가 주석 안의 한글 · 추적 흔적을 잡는다.
- 손 도구: `.cowork/tools/dump_comments.py <file>…` = 주석마다 시작 줄 + 뒤따르는 코드 한 줄 · `.cowork/tools/recomment.py <spec.py>` = `COMMENTS = {path: {시작 줄: 새 글 | None}}` 로 표식 · 들여쓰기를 맞춰 바꾼다(`None` = 지움, JSX `{/* */}` 는 괄호째). 주석을 **옮기는** 일(엉뚱한 선언 위의 문서 주석)은 손으로 한다.
- 절 보존: `python .cowork/tools/doc_sections.py <base> <경로>…` 가 기준 커밋 대비 `# Errors` · `# Panics` 절 개수를 대조한다(줄면 종료 1 · TASK-190 S3 사고).
- Rust 게이트: `cargo fmt --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test --doc` · `cargo doc` 깨진 링크 0.
- TS 게이트: `tsc` · `eslint .` · vitest.
