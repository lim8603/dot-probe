# TASK-189 — 시안 · 구현 디자인 정합 (추석 특별 ①)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#213)** — S1 · S2 · S3 + 디자인 리뷰 R1~R26 반영 · Master 디자인 검수는 **B76** 으로 이월(Master #213) |
| 담당 | Lux + Sage |
| Milestone | MS-007 |
| Intent | INT-005 |
| 유래 | Master #210 「화면이 시안과 같은 디자인이라 할 수 없다」 → B75 등재 → Master #211 「괴리가 너무 큰데, 일치시킬 방안 강구 및 실행」(B75 트리거 발동) |

## 진단 (#210 실측 · #211 재확인)

차이는 화면별 오류가 아니라 **밀도와 척도**다. 시안(`design/*.dc.html` 33장 + `support.js`)은 본문 12~13.5px · 칩 6/14px · 표 머리 11.5px · 페이지 머리 카드 · 한 줄 필터 행이고, 앱은 MUI 기본(본문 14~16px · `medium` 컨트롤 · 영문 페이지네이션 · 카드 전면 빈 상태)이다. `client/src/theme/theme.ts` 는 82줄(팔레트 · 글꼴 · 버튼 변형 · DataGrid compact)이라 **밀도 층이 없다** — 화면마다 `size="small"` 을 손으로 붙여 왔다.

## 방침

- 시안은 참고이고 **계약 · 기존 관용구가 우선**(Master #198). 이 Task 가 닫는 것은 「인상」 = 밀도 · 척도 · 공통 조각의 모양.
- 한 화면에서 고친 규칙은 전 화면 규칙으로 먼저 적용한다(`frontend_ux_conventions.md` 한 줄 규칙 · #200 교정 방식).
- 시안 사본은 고칠 대상이 아니다 — 시안이 틀렸으면 `design-context.md` 로 묻는다.

## 슬라이스

| # | 범위 | 상태 |
|---|---|---|
| S1 | **테마 층** — `theme.ts` 에 타이포 스케일(시안 12/13/16px 계열) · 컨트롤 기본 `size="small"`(TextField · Select · Button · Chip · IconButton · Pagination) · 간격 · 표 머리 · 칩 치수 · 페이지네이션 로케일 → 한 파일로 전 화면이 내려간다. 20 경로 × 4 뷰포트 스크린샷을 다시 찍어 시안과 나란히 대조 | **Done (#211)** |
| S2 | **공통 조각** — 페이지 머리 카드 · 한 줄 필터 행(꺾임 금지) · 빈 상태(크기 · 문구) · 마스터-디테일 프레임(`CrudFormFrame` · `SolutionDetailFrame` 시안)을 `features/ui` 조각으로 세우고 화면들이 그것을 쓴다 | **Done (#212)** — A1~A11 ✅ · A12 절반(리터럴 글자 크기는 S3) |
| S3 | **화면별 잔차** — 33 시안을 화면과 1:1 로 대조해 남는 차이만 고친다(계약 · 관용구 우선 유지). 회귀 게이트 = e2e 전체 · vitest | **Done (#212)** — 화면 열넷 + 디자인 리뷰 R1~R26(잔차 §B · §F) |

## 경계

- 기능 제거 · 추가는 하지 않는다 — 있는 항목이 시안의 모양을 갖게 한다.
- 아이콘은 `icon-map.md` 가 SSOT(표에 없는 이름을 추론하지 않는다).
- 이 Task 가 닫히면 B75 를 종결한다.

## S1 실물 (#211 · 2026-09-22)

- **정본** = `design/design-system/tokens.json` · `README.md`(Master 가 Claude Design 에서 시안 32장 값 + 대비 보정 여덟으로 세움). 사본 = `client/src/theme/tokens.ts` — `tokens.test.ts` 가 JSON 과 항목마다 대조해 갈리면 실패한다(값은 정본에서 먼저 고친다).
- `theme.ts` 82 → 약 440 줄. 팔레트: 라이트/다크 모두 토큰(주 · 보조 · 상태 넷 · 면 셋 · 글자 셋 · 테두리 둘 · action) + `palette.probe.*` 확장 칸 20(`textFaint` · `bgSubtle` · `chipBg` · `fillSuccess` · `warningText` · `errorText` · `errorBg` · `scrim` …) · 채움 위 글자 = 짝 토큰(`contrastText`, 다크 주색 · 오류 채움 위 `#121212`). 타이포: h5 = page-title 16 · h6 = panel-title 15 · subtitle1 = body-strong · subtitle2 = label · body1 13 · body2 12.5 · caption 12 · overline = table-head(11.5 · 600 · 대문자) · button 13/600 · 커스텀 `help` · `kpi` · `tag` · `badge` · `micro` · `code`. 컨트롤: `size="small"` 기본 10종 · 입력 34px · 버튼 6px 13px · 아이콘 버튼 28 · 칩 22px/pill(중립 = `chip-bg` · 성공 · 경고 = `fill-*`) · 메뉴 항목 32 · 배지 18. 면: Paper elevation1 = 테두리(그림자 없음) · 카드 outlined · 앱바 paper + 아래 선 · 표 머리 `bg-subtle` · 행 구분 `border-soft` · 선택 행 왼쪽 3px 주색 막대(Table · DataGrid · ListItemButton) · 다이얼로그 10px + `shadow-dialog` + `scrim` · 메뉴 · 팝오버 6px + `shadow-popover` · 드로어 `shadow-drawer` · Alert 네 색 = 배너 토큰. 툴팁 `disableInteractive`(열린 메뉴를 가리던 실결함 — e2e 로 잡음).
- **영문 페이지네이션의 원인** = DataGrid 로케일 미주입(`@mui/x-data-grid/locales` 는 코어 로케일과 별개). 주입했고, koKR 도 「of」를 남기므로 「1–20 / 48」 언어 중립 표기를 로케일 뒤에 얹었다. `App.tsx` 는 `createAppTheme(mode, lang)`.
- 게이트: tsc 0 · eslint 0 · vitest 341(+3) · e2e 109 통과 / 1 skip(첫 실행에서 툴팁이 열린 메뉴를 가린 실결함 하나 → `disableInteractive` 로 닫고 재실행 그린).
- 조사 수치(다음 슬라이스 재료): 손지정 `size="small"` 401건/72파일(medium 명시 0 → 전부 중복, 걷어도 됨) · `fontSize` 리터럴 400건/20값(10.5~13 여섯 값이 76%) · Chip 132(sx 척도 손지정 40) · 채움 위 `#fff` 리터럴 16 · 다크 리터럴은 `RewindBar` 집중 · 공통 조각은 `features/ui` 가 아니라 `components/`(`CrudTable` · `MasterDetailLayout/Shell` · `EmptyState` · `CardRow` · `CrudForm/*`).
- 스크린샷 21 경로 × 4 폭(1920/1536/1366/1280) + 다크 3장 = 세션 스크래치 `shots-after/`(저장소 밖). 시안과의 잔차 목록 = [TASK-189_residuals.md](../../03_design_artifacts/design_notes/TASK-189_residuals.md)(S2 공통 12 · S3 화면별 · 제외 · 범위 밖 · 디자인 되물음 7) → S2 · S3 의 입력.

## 종료 (#213 · 2026-09-24)

- **Master 결정** — 「마스터 디자인 검수는 백로그로 옮기고 TASK-189 는 종료」. 검수 목록이 오면 그 세션이 흡수한다 = **B76**(잔차 §F 「남김」 셋도 함께 이월). B75 는 이 Task 로 종결.
- 닫기 전 점검(`design-context.md` 2차 이관 때 요청 34절 대조)에서 나온 구현 잔여 넷을 고쳤다 — 재핀 「고른 버전」에 출처(시안 · `originLabel` 을 버전 탭과 공유) · 로봇 모델 구동방식 잠김 사유 = 툴팁(규칙 18) · 설정 접두어 입력 · 미리보기 = 본문 글꼴(#212 Master 지시가 답 7ⓒ 를 뒤집음 · `6975596b` 가 되돌려 놓았던 것) · 상세 속성 값 `<p>` → `<div>`(칩 줄 값의 DOM 경고).
