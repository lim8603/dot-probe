> **이 폴더가 디자인 시스템의 저장소 사본이다** (2026-09-22). 보기용 페이지 = claude.ai 아티팩트 「Probe Design System」(미리보기 · 표지 · 토큰 표). 값을 바꿀 때는 이 파일과 아티팩트를 **함께** 고친다 — 한쪽만 고치면 갈린다(#145).

Probe는 다중 로봇 관제(Fleet Console) 화면이다. 인상은 **촘촘하고 조용한 산업용 콘솔** — 회색 캔버스(`bg-default`) 위에 흰 패널(`bg-paper`), 파란 주색 하나(`primary`), 본문은 12~13.5px, 컨트롤은 30~34px. 값의 정본은 `design/*.dc.html` 시안이고, 구현은 MUI 테마(`client/src/theme/theme.ts`)가 이 토큰을 받아 쓴다.

## 밀도가 이 시스템의 핵심이다

- 본문은 `body`(13px), 라벨은 `label`(12.5px), 보조는 `caption`(12px)·`help`(11.5px). MUI 기본(14~16px)을 그대로 쓰지 않는다.
- 폼 입력·셀렉트는 `control-height`(34px), 검색·필터 입력은 `control-height-sm`(30px), 메뉴 항목은 `menu-item-height`(32px).
- 버튼은 `button`(13px/600), 패딩 6px 13px, `radius-sm`. 그림자 없음(disableElevation), 대문자 변환 없음.
- 상태 칩은 `chip-height`(22px) · 패딩 0 9px · `radius-pill` · `chip`(12px/500). 채움은 테마와 무관하게 `fill-success` + `text-on-success`, `fill-warning` + `text-on-warning`(짙은 글자), 중립은 `fill-neutral` + `text-on-neutral`. 중립 태그는 `tag-height`(20px) · `radius-sm` · `chip-bg`/`chip-text`.
- 목록 행 패딩 9px 16px, 행 사이 `border-soft` 1px, 선택 행 = `bg-selected` + 왼쪽 `row-select-bar`(3px) `primary`.
- 표 머리는 `bg-subtle` 위 `table-head`(11.5px/600, 대문자, 0.03em) `text-faint`. DataGrid는 compact.

## 레이아웃

- 앱 셸: 앱바(`bg-paper`) · 사이드 내비 레일(`bg-nav`, 접기 가능) · 본문(`bg-default`). 페이지 제목은 **브레드크럼 마지막 칸** — 따로 큰 제목을 두지 않는다.
- 마스터-디테일: 본문 여백 `space-5`(20px), 좌 목록 패널 `list-panel-width`(452px) + 우 상세 패널(가변, 최소 380px), 사이 `space-4`. 패널은 `bg-paper` + `border` 1px + `radius-lg`, 그림자 없음.
- 패널 머리: 패딩 14px 16px, `panel-title`(15px/600) + 카운트 배지 + 오른쪽 주 액션 하나. 아래 `border`.
- 페이지 머리 카드: 패딩 16px 20px, `page-title`(16px/600) + 한 줄 필터(검색 `control-height-sm`).
- 필터는 한 줄: 요소 간격 `space-2`, 패딩 10px 16px 12px, 아래 `border-soft`.
- 페이지네이션: 패딩 10px 16px, 위 `border`, 라벨 `caption` tabular-nums(“1–20 / 48”). 영문 기본 페이지네이션 문구를 쓰지 않는다.
- 다이얼로그: 폭 420px, `bg-paper`, `radius-xl`, `shadow-dialog`, 뒤 `scrim`. 드로어는 `shadow-drawer`, 메뉴·팝오버는 `shadow-popover`.

## 색

- 면: `bg-default`(캔버스) → `bg-paper`(패널) → `bg-subtle`(표 머리) 세 단. hover `bg-hover`, 선택 `bg-selected`.
- 글자: `text-primary`(값·제목) · `text-secondary`(라벨·설명) · `text-faint`(표 머리·도움말·아이콘). 세 단계 모두 두 테마의 `bg-paper`·`bg-subtle` 위 4.5:1 이상.
- 주 액션 하나만 `primary` 채움. 보조 액션(편집·취소·교체)은 **회색 외곽선**: `border` 테두리 + `text-secondary` 글자. 파랑 외곽선(`primary-outline`)은 주 액션과 헷갈리니 드물게.
- 상태: `success`(정상·실측·연결됨) · `warning`(주의·시드·연결 중) · `error`(Critical·E-Stop·삭제) · `info`=`primary`. 알람 배지는 해당 색 12~13% 바탕 + 글자 토큰(`error-text` · `warning-text` · `primary`) + `badge`. **색만으로 말하지 않는다** — 등급·상태는 항상 글자로도.
- 오류 배너: `error-bg` + `error-border` + `error-text` 글자 + `radius-md`, 성공 배너: `success` 8~12% + `success-border`.
- 채움 위 글자는 항상 짝 토큰: `text-on-primary` · `text-on-error` · `text-on-success` · `text-on-warning`. 다크에서 `primary`·`error` 채움 위 글자는 흰색이 아니라 짙은 `#121212`다.
- 다크 테마는 같은 이름의 토큰이 바뀐다: 주색 `#42A5F5`, 보조 `#26A69A`, 성공 `#66BB6A`, 경고 `#FFB74D`, 오류 `#EF5350`.
- 대비 보정(시안과 다른 값, 모든 텍스트 쌍 4.5:1 이상): `mode-maintenance` 다크 `#546E7A`(흰 글자), `secondary` 라이트 `#00796B`(시안 `#00897B`), `text-faint` `#6B6B6B` / `#999999`(선택 행 바탕까지 · 시안 `#9E9E9E` / `#777777`), 경고 채움 위 짙은 글자, 다크 주색·오류 채움 위 짙은 글자, 옅은 바탕 위 경고·오류 글자 `warning-text` · `error-text`.

## 타이포그래피

- `sans` 한 가족: Pretendard Variable(가변 45–920, `fonts/PretendardVariable.woff2`) → Roboto → Helvetica Neue → Arial. 굵기는 600(라벨·제목)과 700(숫자·배지)이 주력, 400은 본문·도움말.
- 숫자(KPI·좌표·페이지 수)는 `font-variant-numeric: tabular-nums`. KPI는 `kpi-value`(16.5px/700) + `micro` 라벨.
- ID·해시·로그는 `mono`의 `code`.

## 간격·모서리

- 간격 척도: `space-0.5`(4) · `space-1.5`(6) · `space-2`(8, 기본) · `space-2.5`(10) · `space-3`(12) · `space-4`(16) · `space-5`(20).
- 모서리: 컨트롤 `radius-sm`(4) → 행·배너 `radius-md`(6) → 패널 `radius-lg`(8) → 프레임·다이얼로그 `radius-xl`(10). 칩은 높이의 절반.

## 콘텐츠

- 문구는 구현이 로케일(ko/en/zh)에서 정한다. 어휘: 「소프트웨어」(SW 약어 안 씀) · 「주문」 · 「임무」 · 「설비」 · 「운반물」.
- 메뉴 낱말은 짧게, 페이지 제목은 그 화면의 이름(메뉴 「비교」 → 제목 「솔루션 비교」).
- 편집 푸터는 「취소 · 저장」. 「되돌리기」는 버전 복원 전용.
- 설명을 줄인다 — 예외는 감지된 순간 그 자리에서. 비활성 버튼은 사유 툴팁(“이미 실행 중입니다”).
- 권한이 없으면 숨기고, 상태 때문에 못 쓰면 비활성 + 사유.
- 계약 없는 칸은 라벨에 `*` + 「계약 준비 중」. 빈칸으로 두지 않는다.
- 로봇 도메인 용어는 원어: pose, x (m), y (m), θ (rad). 상태 어휘 고정: 실측 / 시드 / 미상, 연결됨 / 연결 중 / 끊김.

## 아이코노그래피

- 아이콘 이름의 정본은 저장소 `design/icon-map.md` — 표에 없는 이름을 추론하지 않는다. 구현은 `@mui/icons-material`.
- 로고는 이 시스템에 없다(시안의 앱바는 사각 마크 + 「Probe」 글자 + 「Fleet Console」). 이름은 `sans` 글자로 표기한다.

## 컴포넌트

번들(`window.ProbeDesignSystem_d700e7`)에는 아직 내보낸 컴포넌트가 없다 — 구현은 MUI 컴포넌트에 이 토큰을 입힌다. 세 쇼케이스 페이지는 시안(`RobotMasterDetail` 등) 치수로 그린 참고 마크업이다.

- **Buttons**(Components): 주 액션 `primary` 채움 · 보조 액션 회색 외곽선(`border` + `text-secondary`, 12.5px, 패딩 7px 14px) · 파괴 `error` 채움 + `text-on-error` · 글자 버튼 · 28px 아이콘 버튼 · 비활성. 한 영역에 채움 버튼은 하나.
- **StatusChips**(Components): 위치 출처(실측 / 시드 / 미상) · 연결(연결됨 / 연결 중 / 끊김) 22px 칩, 계약 준비 중 점선 칩, 20px 중립 태그, 알람 등급 배지(19px, 모서리 5px, 해당 색 12~13% 바탕 + `error-text` · `warning-text`), 카운트 배지.
- **InitialPosePanel**(Patterns): `bg-paper` 패널 — 머리(`panel-title`), 필드(`label` + 34px 입력, x/y/θ는 오른쪽 정렬 tabular-nums), 전폭 주 버튼, 로봇 목록 행(칩 + `body-strong` ID + `help` 좌표, 시드 행엔 글자 버튼 「시드 지우기」).
