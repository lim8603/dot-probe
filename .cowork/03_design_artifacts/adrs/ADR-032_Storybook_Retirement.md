# ADR-032 — Storybook 은퇴: 컴포넌트 카탈로그에서 실앱 기반 UI 검증으로

## ADR ID
`ADR-032`

## 제목
Storybook 은퇴 — UI 개발·검증 표면을 컴포넌트 카탈로그에서 **실앱 + Playwright E2E**로 단일화한다.

## 상태
Accepted

## 날짜
2026-07-27

---

## ADR 필요성 판단

- [x] 비용: CI 가 13개 렌더 스모크를 위해 매 실행 Chromium 을 프로비저닝하고 있었다. 의존성 10개와 브라우저 모드 테스트 프로젝트 하나가 상시 유지 비용을 낸다.
- [x] 운영 영향: 검증 파이프라인의 구성과 보고 숫자가 바뀐다(`vitest 131` → `118`). 기록 없이 바뀌면 다음 세션이 이를 **회귀로 오독**한다.
- [x] 제약: Storybook 의 존재가 실제로 아키텍처 결정을 제약하고 있었다(§Context ④). 도구를 유지하는 한 그 제약이 계속 세를 받는다.
- [x] 위 축이 얽혀 있고, `tech_stack.md`(캐노니컬)에서 도구 한 종을 제거하는 변경이라 ADR 로 남긴다.

---

## Context (맥락)

**① 최초 결정은 Claude Design 이 없던 시절의 것이다.**
Storybook 은 세션 #007~#008(2026-04)에 프론트엔드 스택과 함께 채택됐다. 당시 판단은 옳았다 — 코드 기반 UI 카탈로그가 **AI 와 시안을 주고받을 수 있는 유일한 표면**이었고, `tech_stack.md` 는 이를 "디자인 협업" 행에 등재했으며 MS-007 은 "Storybook 기반 **컴포넌트 퍼스트** 개발"을 명시했다.

**② Claude Design 출시 후, AI 는 병행(Design + Storybook)을 권고했고 Master 가 채택했다.**
그 흔적이 `design_decisions_solution_client.md` §13 시안 판별 기준 ②에 남아 있다 — *"확정 패턴 반복은 생략 — 구현+Storybook(→Claude Design 역연동)으로 대체"*. 즉 Storybook 을 **시안의 역방향 산출물**로 쓰겠다는 구상이었다.

**③ 그 구상은 실행되지 않았다 — 관측 사실(#116 실사).**

| 축 | 실측 |
|---|---|
| 스토리 | 5파일 / **13 스토리**. `play` 함수 0 · 단언 0 → 전부 "렌더되는가" 스모크 |
| 커버리지 | 컴포넌트 **56개 중 5개**. #109 이후 신설 표면(MasterDetailShell · EmptyState · LayoutCanvas · 기준정보 9뷰 · RobotPopup · OperationsPanel …)은 스토리 **0** |
| 마지막 신설 | 4개가 2026-07-01~07-14, FleetMap 하나만 07-25 |
| 실제 UI 검증 경로 | #109~#115 전부 **실앱 기동 + Playwright**(E2E 48). 시안 대조도 실화면 캡처로 했다 |
| 그럼에도 살아 있던 곳 | `vite.config.ts` 의 `storybook` vitest 프로젝트(실 Chromium) + `ci.yml` 이 그 때문에 Chromium 설치 |

즉 매 세션 보고하던 **`vitest 131` 은 unit 118 + storybook 13** 이었다. 카탈로그로서는 쓰이지 않으면서 게이트로만 조용히 돌고 있었다.

**④ 안 보는 카탈로그가 설계를 제약하고 있었다.**
#114 에서 미니맵 접힘 상태를 `uiSlice` 에 두지 않은 근거가 *"`LayoutCanvas` 는 스토어를 모르는 leaf 이고 **Storybook preview 에 redux Provider 가 없다**"* 였다. 결정 자체는 다른 근거로도 성립하지만, **쓰지 않는 도구가 아키텍처 논거로 인용되는 상태**는 그 자체로 비용이다.

**⑤ 왜 이렇게 됐는가.** Storybook 의 값은 *격리된 컴포넌트를 여러 상태로 보는 것*인데, 이 프로젝트의 UI 결함은 #109·#110·#111 이 보여 주듯 대부분 **격리에서 보이지 않는 것**이었다 — 실 데이터 결선, 배치 기하, 맵 재생성 시 피처 유실, 401 처리, 소켓 수명. 그 결함들은 실앱을 열어야 보이고, 그래서 검증 무게가 자연스럽게 E2E 로 옮겨 갔다.

---

## Decision Drivers (결정 요인)

- **쓰이지 않는 것은 유지 비용만 낸다** — 커버리지 5/56, 신규 표면 0.
- **CI 비용이 값에 비례하지 않는다** — 단언 없는 스모크 13개를 위한 Chromium 프로비저닝.
- **표면이 둘이면 규율이 갈린다** — 새 컴포넌트마다 "스토리를 쓸 것인가"를 매번 판단해야 하고, 실제로는 매번 "아니오"였다.
- **대체 표면이 이미 더 강하다** — E2E 48 은 로그인·CrudTable·삭제 다이얼로그·FleetMap 을 **실제로 조작**하며, 스토리가 하던 렌더 스모크를 포함한다.
- **되돌리기 쉽다** — 재도입은 `npx storybook init` 한 번이고, 이 ADR 이 재도입 조건을 적어 둔다.

## Options Considered (검토한 옵션)

### Option A — 은퇴 (채택)
- 장점: 의존성 10개·설정 4곳·CI 스텝 1개 제거. 검증 표면이 하나로 단일화. 안 쓰는 도구가 설계 논거로 인용되는 상태 종료.
- 단점: 렌더 스모크 13개 상실(단언이 없어 손실은 작다). 향후 순수 프레젠테이션 컴포넌트를 여러 상태로 훑어보고 싶을 때의 표면이 사라진다.

### Option B — 남기되 정리만 (`.mdx` 글롭 수정 + 문서에서 "레거시 카탈로그"로 격하)
- 장점: 변경 최소. 언젠가 쓸 여지 유지.
- 단점: **문제를 이름만 바꿔 유지**한다. CI 비용·의존성·설계 제약이 그대로 남고, "레거시"라는 딱지는 다음 사람에게 판단을 다시 시킨다.

### Option C — 재투자 (9뷰 등에 스토리 신설)
- 장점: 원래 구상(컴포넌트 퍼스트)의 완성.
- 단점: E2E 와 **정면 중복**. 이 프로젝트의 실제 결함 유형(결선·기하·수명)은 격리 렌더로 잡히지 않으므로 투자 수익이 낮다. 3개월간 자발적으로 일어나지 않은 일을 지시로 만드는 셈이다.

## Decision (결정)

**Storybook 을 은퇴시킨다(Option A).** UI 개발·검증 표면은 **실앱 + Playwright E2E** 단일 경로로 간다.

**절단 범위**
- 삭제: `client/.storybook/`(main.ts · preview.ts) · 스토리 5파일
- `package.json`: 스크립트 `storybook` · `build-storybook` 제거, 패키지 **10종** 제거
  (`@storybook/{addon-themes,addon-a11y,addon-docs,addon-onboarding,addon-vitest,react-vite}` · `@chromatic-com/storybook` · `eslint-plugin-storybook` · `storybook` · `@vitest/browser-playwright`)
- `vite.config.ts`: `storybookTest` 플러그인·브라우저 프로젝트 제거 → 단일 node 테스트 설정으로 평탄화
- `eslint.config.js`: 플러그인 제거 + `storybook-static` ignore 제거
- `.gitignore`: `client/storybook-static/` 제거
- `.github/workflows/ci.yml`: **Chromium 설치 스텝 제거**(`npx vitest run` 은 유지)

**남기는 것**: `@playwright/test` · `playwright`(E2E 48) · `@vitest/coverage-v8` · vitest 자체 — Storybook 과 무관하고 E2E 는 영향받지 않는다.

**문서 처리 원칙(#114 교훈 적용)** — *당시 기록은 개명 대상이 아니다*:
- **정정**(지금 읽히는 지침): `tech_stack.md` §프론트엔드 "디자인 협업" 행 · `MS-007` 개요의 "Storybook 기반 컴포넌트 퍼스트" 서술 · `verification_evidence.md` EV-004(삭제가 아니라 **Superseded** 표기 + 대체 증거 지시)
- **보존**(그때 사실): MS-007 §TASK-057 Done 셀 · "#008 세팅 완료" · `deliverable_plan` 2026-04-04 완료 비고 · `design_decisions` §13 시안 판별 기준 · 세션 로그 · `state_archive`

## Consequences (결과)

### 긍정적
- 프론트엔드 검증 표면이 **하나**가 된다 — 새 컴포넌트마다 "스토리를 쓸 것인가"를 판단할 일이 없다.
- CI 가 Chromium 프로비저닝 한 단계를 잃는다(E2E 잡은 별도로 유지).
- `@storybook/addon-themes` 가 `dependencies`(프로덕션 목록)에 잘못 올라가 있던 것이 함께 해소된다.
- 안 쓰는 도구가 아키텍처 논거로 인용되는 상태가 끝난다(§Context ④).

### 부정적 / Trade-off
- **렌더 스모크 13개 상실.** 대상(LoginPage · CrudTable · CrudFormDialog · ConfirmDeleteDialog · FleetMap)은 E2E 48 이 실제 조작으로 덮지만, "컴포넌트 단독으로 터지지 않는가"를 **서버 없이** 확인하던 값싼 경로는 사라진다.
- **접근성 자동 점검 표면 상실**(`@storybook/addon-a11y`, 현재 `test: 'todo'` 로 강제되지 않던 상태). 접근성은 지금까지도 E2E 의 역할 기반 셀렉터와 코드 리뷰가 실질적으로 지켜 왔으나(#111 셀 보조 텍스트 오염 적발 · #113 별표 + 글 · #114 화살표 대신 글), **자동 점검은 0** 이 된다.
- **보고 숫자가 바뀐다: `vitest 131` → `118`.** 회귀가 아니다 — 131 은 unit 118 + storybook 13 이었다. 이 줄이 오독 방지의 SSOT 다.

### 재도입 조건 (이 결정을 뒤집을 트리거)
- **디자인 시스템을 별도 산출물로 배포**하게 될 때(외부 소비자가 카탈로그를 필요로 함), 또는
- **접근성을 자동 게이트로** 세우기로 결정할 때(그때는 Storybook a11y 애드온과 `axe` 계열 E2E 통합을 비교해 고른다).
- 재도입 비용은 낮다(`npx storybook init`). 이 ADR 은 "다시 쓰지 말라"가 아니라 **"쓰지 않으면서 유지하지는 말라"** 는 기록이다.

## 관련 문서
| 항목 | 참조 |
|------|------|
| 관련 Intent | `INT-005` |
| 관련 Milestone | `MS-007` |
| 관련 Requirement / User Story | 없음 (개발·검증 도구 결정) |
| 관련 ADR | `ADR-023`(맵 엔진 단일화 — 같은 성질의 "표면 단일화" 결정) |
| 캐노니컬 반영 | `tech_stack.md` · `04_implementation/milestones/MS-007_Solution_Client.md` · `05_verification/verification_evidence.md` |
| 출처 세션 | #116 (2026-07-27) — Master 결정 |
