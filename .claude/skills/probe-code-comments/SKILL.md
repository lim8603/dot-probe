---
name: probe-code-comments
description: Probe 저장소의 코드 주석 · 문서 주석(rustdoc `///` `//!` · TSDoc/JSDoc `/** */`)을 쓰거나 고치거나 검토할 때의 규칙과 절차. Rust · TypeScript · JavaScript · `.proto` 소스에 주석을 새로 달 때, 기존 주석을 정리할 때(TASK-190), 리뷰에서 주석을 판정할 때 먼저 읽는다.
---

# 코드 주석 규칙 (Probe)

> 전역 스킬 `code-comments`(모든 저장소 공통판)와 같은 뼈대에 Probe 전용 규칙을 더한 파일이다. Probe 에서는 이 파일이 우선한다 — 이 파일만으로 완결되게 유지한다(저장소 밖 스킬에 기대지 않는다).

주석 규칙의 **정본은 이 파일**이다. `coding_convention.md` §주석 규칙과 네 진입점은 여기를 가리킨다.
문서는 한국어로 적었지만, **주석은 영문으로만 쓴다.**

## 1. 목표

주석은 **코드만 봐서는 알 수 없는 것**을 적는다 — 목적 · 사유 · 불변조건 · 단위 · 함정.
무엇을 하는지는 코드가 말한다. 주석이 없어도 되는 줄에는 주석을 두지 않는다.

## 2. 형식

| 언어 | 형식 | 비고 |
|---|---|---|
| Rust | rustdoc — 항목 `///` · 모듈/크레이트 `//!` | 첫 줄 = 한 문장 요약(마침표). 필요하면 빈 줄 뒤 본문 · `# Errors` · `# Panics` · `# Safety` 절. 식별자는 `` [`Type`] `` 인트라 링크 |
| TypeScript / JavaScript | TSDoc/JSDoc `/** … */` | **타입을 적지 않는다**(`@param {string}` 금지 — 시그니처에 있다). `@param name - 설명` 은 설명이 이름 이상일 때만 · `@returns` · `@example` · `@deprecated` · `@throws` 위주 |
| `.proto` | 메시지 · 필드 · rpc 위 `//` | 생성 코드의 문서가 된다 |
| 본문 안 | `//` 한 줄 | 아래 §3 「본문 안」에 해당할 때만 |

- Rust 문서 주석의 코드 블록은 **doctest** 다 — 고치면 `cargo test --doc` 로 확인한다. 돌릴 수 없는 예는 ` ```ignore ` / ` ```text `.
- Solution · Fleet · order-sim 의 DTO · 핸들러에 붙은 `///` 와 `description = "…"` 는 **OpenAPI 설명**이 된다(utoipa). 고쳤으면 `openapi.json` 을 재생성하고(바이너리는 stdout 출력 → `> openapi.json`) 클라이언트는 `npm run gen:api`. 커밋본 일치 테스트가 강제한다.

## 3. 남긴다 (간결하게)

| 종류 | 자리 |
|---|---|
| 선언 설명 — 클래스 · 구조체 · 트레이트 · 함수 · 컴포넌트 · 훅의 **목적과 사유** | 선언 머리 |
| 불변조건 · 단위(mm · ms · rad · 0-based) · 좌표계 | 선언 머리 또는 필드 |
| 알고리즘 · 수식 · 특별 상수의 출처 | 선언 머리, 식이 길면 그 식 위 |
| 어려운 코드 · 약어 풀이(`ku`/`ki`/`kd`) · 어려운 조건문 | 해당 줄 위 한 줄 |
| 긴 함수 안의 **단락 구분** | 한 줄 머리 |
| 함정 · 안전 — `// SAFETY:` · `#[allow]` 직전 근거 · 순서 · 동시성 함정 | 해당 줄 위 |
| **부재가 설계인 자리** — 일부러 `Eq` 를 파생하지 않은 이유 · 「여기서는 전달하지 않는다」 — 없으면 다음 사람(과 AI)이 결함으로 읽고 되돌린다 | 해당 선언 · 줄 위 |
| 설계 근거 포인터 | **한 줄로만** `See ADR-066.` |

반드시 있어야 한다고 판단한 계약 · 함정 주석은 **길어도 된다.** 짧게 줄이는 것이 목적이 아니라 읽는 사람이 필요한 것만 남기는 것이 목적이다.

**밀도 기준(Master #213 · 파일럿 `core/probe-tls` · `client/src/components/master`)** — 선언 머리의 목적 · 사유 · 함정은 필요한 만큼 문단으로 남긴다. 줄 수를 줄이려고 사유를 한 줄 요약으로 깎지 않는다. 줄어드는 것은 추적 흔적 · 서사 · 호출처 · 코드 되풀이다.

## 4. 걷는다

| 종류 | 예 |
|---|---|
| 프로세스 추적 흔적 | `TASK-013(b-1)` · `#153` · `MS-007` · `S2` · `B63` · `D10` · `Amendment 2` · `Master` · 세션 · 슬라이스 · 백로그 번호 |
| 코드 설명이 아닌 서사 | 결정 경위 · 논의 원문 · 의견 · 「예전에는 ~였다」 · 은퇴한 설계 참조 |
| 코드를 되풀이하는 설명 | `// increment the counter` |
| 타입을 적은 JSDoc | `@param {string} name` 의 `{string}` |
| 고객사 · 다른 회사 제품의 고유명 | 제품 · 시스템을 특정하는 이름 |
| 주석 처리된 코드 | 되살릴 일이 있으면 git 이 기억한다 |
| **호출처 목록** | 「설비 속성과 편집기가 같이 쓴다」 · 「A · B 에서 쓴다」 · 「`x` 와 같은 관용구」 — 개발이 진행되면 낡고 갱신되지 않는다(찾기는 IDE 의 참조 찾기가 한다). 단 **공유 자체가 설계 사유**면 목록 없이 사유만 남긴다: 「Every listener goes through this crate so they all make the same decision.」 |

결정 경위는 ADR · 세션 로그의 몫이다. 이 저장소의 `.cowork/` 문서는 `docs/` 로 정제되므로, 코드에서 TASK · 세션 번호를 가리켜도 읽는 사람에게 닿지 않는다. ADR 만 한 줄 포인터로 남긴다.

## 5. 자리와 정돈

- 설명은 **선언 머리로 모은다.** 본문 곳곳에 흩어진 설명은 머리 주석으로 올리거나 지운다.
- 기능을 덧붙이며 **추가분에만 주석이 붙은 파일**은 파일 전체의 밀도를 맞춘다 — 추가분 주석은 줄이고, 머리 주석이 없는 핵심 선언에는 한 줄을 채운다.
- 주석을 지워 생긴 빈 줄 · 어색한 배치는 소스까지 정돈한다. 연속 빈 줄은 하나(Rust = `rustfmt` · TS = eslint `no-multiple-empty-lines`).
- 행 끝 주석은 짧은 단위 · 약어 풀이일 때만.
- **주석이 사실인지 코드로 확인한다.** 번역만 하지 않는다 — 없는 파일 · 테스트를 가리키거나(「`tests/policy.rs` 가 확인한다」인데 그 파일이 없다), 단언보다 더 많이 약속하는 주석은 사실대로 고친다.
- **문서 주석 · 속성이 제 선언 위에 있는지 본다.** 기존 항목 **앞에** 끼워 넣으면 그 항목 위의 문서 주석(`///` · `/** */`)과 속성(`#[cfg]` · `#[allow]` · `#[must_use]` · `@decorator`)이 새 코드에 붙는다 — 앵커를 그 줄들부터 잡거나 새 코드를 그 위에 둔다(문서 주석 두 개가 연달아 붙어 있으면 의심한다). `#[cfg]` · `#[allow]` 가 옮겨 붙으면 컴파일러 · clippy 가 대개 잡지만 문서 주석 밀림은 아무것도 못 잡는다 — 편집 전 훅(`.claude/hooks/comment_skill_gate.py`)이 그런 끼워 넣기를 한 번 막고 알린다(의도면 다시 시도). 훅은 Edit 도구만 보고 **스크립트 편집은 못 본다** — 스크립트로 끼웠으면 그 자리 위 15줄을 다시 읽는다(#355).

## 6. 언어 · 용어

- 영문만. 한 문장이 끝나면 마침표. 간결한 평서문(`Returns …` · `Rejects …` · `Fails when …`).
- 한국어 도메인 낱말은 [`domain_glossary.md`](../../../.cowork/02_project_definition/domain_glossary.md) 의 영문 열로 쓴다(운반물 = payload · 설비 = equipment · 작업양식 = job template · 규약 = protocol · 주문 = order · 임무 = mission · 개체 = instance). **코드 식별자와 같은 낱말**을 고른다.
- 테스트 이름 · 단언 메시지도 개발자가 읽는 문자열이라 영문이다. e2e 의 **화면 문구 선택자**(`getByText('저장')`)는 한국어 로캘을 검사하는 것이라 그대로 둔다.
- 사람이 화면에서 읽는 문구는 주석 규칙이 아니라 i18n 의 몫이다(ADR-076) — 코드에 한국어 문구를 새로 박지 않는다.

## 7. 표식

| 표식 | 형식 |
|---|---|
| TODO | `// TODO: <what, in English>` — 추적은 백로그가 든다(작업 번호를 적지 않는다) |
| FIXME | `// FIXME: <defect> — <how to reproduce>` |
| SAFETY | `// SAFETY: <why this is sound>` — 모든 `unsafe` 블록 |
| allow 근거 | `#[allow(...)]` 직전 줄에 왜 예외인지 · 또는 `#[allow(..., reason = "...")]` — **`reason` 문자열과 Cargo.toml `description` 도 주석과 같은 규칙**(영문 · 추적 흔적 없음 · 호출처 없음). 동작에 닿지 않는 문서 값이다 |
| `SAFETY` 는 `unsafe` 에만 | `unsafe` 가 아닌 캐스트 · `#[allow]` 근거에 `SAFETY:` 표식을 쓰지 않는다 — 평문 근거로 |

## 8. 건드리지 않는 것

- **마이그레이션 SQL**(`servers/*/migrations/`) — `sqlx::migrate!` 가 체크섬을 기록한다. 주석 한 줄만 바꿔도 기존 DB 가 기동을 거부한다.
- 생성물 — `proto/probe-proto` 의 생성 코드 · `client/src/api/generated*.ts`(재생성만) · `openapi.json`(재생성만).
- `.cowork/` · `design/` · `docs/` — 문서이지 소스가 아니다.

## 9. 예

```rust
// Before
/// 승격 게이트 검사 (ADR-075 · TASK-165 S2 · #209 Master 축 1).
/// 예전에는 bool 하나였다 — #141 에서 목록으로 바꾸기로 했다.
pub fn run_checks(ctx: &GateContext) -> Vec<CheckResult> {
    // 결과 벡터를 만든다
    let mut out = Vec::new();

// After
/// Runs every promotion gate check and returns one result per catalogue entry.
///
/// Checks never short-circuit: a failed prerequisite yields `skipped` with a
/// reason so the operator sees the whole list. See ADR-075.
pub fn run_checks(ctx: &GateContext) -> Vec<CheckResult> {
    let mut out = Vec::new();
```

```tsx
// Before
/** 재핀 다이얼로그 (#189 · TASK-178 S1) — 고른 버전 = 발행자 · 출처(시안). @param {Solution} solution 솔루션 */

// After
/** Dialog that re-pins a solution to another published background version. */
```

## 10. 정리 작업(TASK-190)의 확인

- 동작 불변: 주석 · 공백만 바뀌었는지 기계로 확인한다(`.cowork/tools/comment_only_diff.py` — TASK-190 S0 에서 세운다). 문자열 리터럴 변경(테스트 메시지 · OpenAPI 설명)은 목록으로 보고, 코드 토큰이 바뀌면 실패다.
- 재발 방지: `.cowork/tools/comment_lint.py` 가 주석 안의 한글 · 추적 흔적을 잡는다(S0).
- 손 도구: `.cowork/tools/dump_comments.py <file>…` = 주석마다 시작 줄 + 뒤따르는 코드 한 줄 · `.cowork/tools/recomment.py <spec.py>` = `COMMENTS = {path: {시작 줄: 새 글 | None}}` 로 표식 · 들여쓰기를 맞춰 바꾼다(`None` = 지움, JSX `{/* */}` 는 괄호째). 주석을 **옮기는** 일(엉뚱한 선언 위의 문서 주석)은 손으로 한다.
- 절 보존: 머리 문단을 다시 쓰다 `# Errors` · `# Panics` 절까지 덮어쓰는 사고가 있었다(TASK-190 S3). `python .cowork/tools/doc_sections.py <base> <경로>…` 가 기준 커밋 대비 절 개수를 대조한다(줄면 종료 1).
- Rust 게이트: `cargo fmt --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test --doc` · `cargo doc` 깨진 링크 0.
- TS 게이트: `tsc` · `eslint .` · vitest.
