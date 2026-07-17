# Design Brief — TASK-058E JIT 시안 2장 (Claude Design 핸드오프)

> Claude Design(프로젝트 "프로브")이 읽고 시안을 제작하기 위한 작업 계획서. 산출물(`.dc.html`)은 DesignSync `get_file`로 임포트되어 React+MUI로 구현된다.
> **v1 (#092)** — 058E(솔루션 라이프사이클 뷰) 착수 직전 JIT 시안. 신규 패턴 2종만 제작한다(design_decisions §13): **J5 탭 상세 레이아웃** · **J6 Promotion Gate 체크리스트**. 솔루션 목록(DataGrid+상태 Chip)·폼·삭제는 기존 패턴(J1 CrudFormFrame·Pattern A/B) 준용이라 재제작하지 않고, 계보 패널은 J2(VersionLineagePanel, 기제작) 구현으로 충당한다.

---

## 0. 제품 컨텍스트

**Probe** — AMR 관제/로봇 제어 시스템의 웹 클라이언트. 산업용 관제 도구로, 신뢰감 있고 정보 밀도 높은 전문가용 UI. 이번 2장도 **컴포넌트 단위 프레임**(J1~J4 선례와 동일)으로, AppShell 임베드 없이 단독 제작한다.

- 디자인 시스템 = **Probe Design System**(앱 등록됨) — 색/폰트 재지정 불필요. Light + Dark 둘 다.
- 상태 변형은 별도 캔버스 나열 대신 **컴포넌트 `$preview` props 토글**로 표현(#086 정리 원칙: 컴포넌트 파일이 SSOT).
- 데모 데이터는 한국어, 도메인 값 사용.

## 1. 도메인 컨텍스트 (두 시안 공통 — ADR-020 핀 통일)

- **솔루션** = [배경 버전@해시 핀 + 자기 오버레이 + 트래픽 정책 + 규칙 + 로봇 배정 + SW 핀]의 합성. Draft부터 배경을 핀하며(움직이는 참조 없음), **Run Bundle = 항상 존재하는 핀 매니페스트**(Draft·Live 균일).
- **승격 축 상태 모델**: `Draft → (게이트 통과) → Live ⇄ (스위칭) → Retired/보존`. **실행 축**(Created/Running/Stopped/Error)과 별개 — 두 축을 한 배지에 섞지 않는다.
- 불변식: **배경(CAD) 1개당 단일 라이브 "관제 연결"**(ADR-022).
- 게이트 = **검증 + active 전환**(빌드/스냅샷 단계 없음). 롤백 = 직전 번들 재활성화.
- 쓰기 액션은 권한 보유 상태로 그리되 버튼에 권한 주석(RBAC: 솔루션 쓰기 = Dev/Admin).
- 성공/에러 Snackbar(토스트)는 구현 몫 — 시안엔 인라인 에러/배너 상태만.

---

## 2. 시안 J5 — 솔루션 상세 탭 레이아웃 (`SolutionDetailFrame.dc.html`)

**목적:** 기준정보 Pattern A(단일 그리드)/B(마스터-디테일) 어디에도 없는 **탭 상세 아키타입** 확정 — 이후 관제 상세 등 탭 화면의 준거가 된다(ui_spec §3.1.2 솔루션 상세 행).

**구성:**
- **헤더 밴드**: 솔루션 이름(예: `1층 피킹 라인`) + **승격 축 배지**(Draft/Live/Retired) + 실행 축 칩(예: Running — Live일 때만) + **배경 핀 표시**(예: `배경 B동-1층 v3 @a1b2c3d4` — 버전+해시 축약, 핀 아이콘) + 우측 액션 버튼 그룹: `승격`(Draft, Promotion Gate 진입) · `배경 업데이트`(재핀 + Layout Integrity 재검증 — 자동 전파 없음이 캡션으로 읽혀야 함) · `복사(clone)` · `시작/정지`(Live).
- **탭 4개**: `구성` / `로봇 배정` / `정책` / `실행 이력`.
  - **구성 탭**(기본): Run Bundle 핀 매니페스트를 카드/정의 목록으로 — 배경(버전@해시) · 오버레이(자기 소유) · 트래픽 정책 · 규칙 N건 · SW 핀(패키지명+버전 목록). 각 항목에 핀 아이콘 — "이 번들이 고정하고 있는 것"이라는 문법. 계보 패널(J2 VersionLineagePanel) 진입 링크 자리 표시.
  - **로봇 배정 탭**: 모델 선택 → **수량 입력(시뮬레이션)** 또는 **인스턴스 선택(Live)** 두 모드가 구분되어 보이게. 배정 목록 테이블(모델·수량 또는 시리얼).
  - **정책 탭**: 규칙(OrderPattern) 목록 + Draft에서만 편집 가능(Live면 읽기 전용 캡션 "Live 솔루션의 정책은 편집할 수 없습니다 — 복사 후 수정").
  - **실행 이력 탭**: 실행 축 이벤트 테이블(시각·상태 전이·트리거 주체) — 이 탭만 런타임 데이터 허용.
- Draft/Live/Retired에 따라 액션·편집 가능성이 달라지는 것이 핵심 문법: **Draft = 편집+승격 가능 / Live = 운영 액션(시작/정지·스위칭)+편집 잠금 / Retired = 전부 읽기 전용 + 재활성화(롤백) 버튼**.

**상태(`$preview` props):**
| prop | 값 | 표현 |
|------|-----|------|
| `lifecycle` | draft / live / retired | 헤더 배지·액션 버튼 세트·편집 잠금 전환 |
| `tab` | composition / robots / policies / history | 활성 탭 |

## 3. 시안 J6 — Promotion Gate 체크리스트 (`PromotionGateDialog.dc.html`)

**목적:** Draft → Live 승격 관문 다이얼로그 — **자동 점검 체크리스트 + 수동 승인 + 강제 승인 사유** 패턴 확정(ui_spec §3.1.2 Promotion Gate 행). 게이트 통과 = 즉시 라이브 전환(스위칭)임이 읽혀야 한다.

**구성:**
- 다이얼로그 타이틀: `승격 — 1층 피킹 라인 (Draft → Live)` + 부제 "게이트 통과 시 이 배경의 라이브가 전환됩니다"(현장당 단일 라이브 불변식 — 기존 라이브가 있으면 대체됨을 명시: `현재 라이브: 1층 피킹 라인 v2 → 전환됨`).
- **체크리스트 5항목**(고정): `Replay` · `Benchmark` · `Contract` · `Compatibility` · `Layout Integrity`. 각 행 = 항목명 + 상태 아이콘(대기/진행 중 스피너/통과 ✓/실패 ✕) + 한 줄 결과 요약(예: Layout Integrity 실패 = "오버레이 Zone 3개가 배경 v4 벽과 충돌").
- **강제 승인 영역**: 실패 항목이 있을 때만 노출 — 경고 배너 + **사유 입력(필수, multiline)** + "실패 항목을 무시하고 승격합니다" 체크박스. 사유 없인 승격 버튼 비활성.
- 푸터: `취소` · `승격 실행`(전건 통과 시 primary / 강제 승인 시 warning 색 + 자물쇠 해제 아이콘). RBAC 주석 = 승격은 Admin.

**상태(`$preview` prop `state`):**
| state | 표현 |
|-------|------|
| `checking` | 자동 점검 진행 중 — 항목별 순차 스피너, 푸터 비활성 |
| `passed` | 5/5 통과 — 승격 버튼 primary 활성 |
| `failed` | 일부 실패(예: Layout Integrity ✕) — 강제 승인 영역 노출, 승격 비활성 |
| `force-ready` | 실패 + 사유 입력·체크 완료 — warning 승격 버튼 활성 |

---

## 4. 산출물 규격

- 파일 2개: `SolutionDetailFrame.dc.html` · `PromotionGateDialog.dc.html` — 컴포넌트 단독 프레임(AppShell 없음), light/dark.
- 이후 React+MUI 구현이 시안과 시각적으로 일치해야 함. 상태 변형은 `$preview` props로.

## 5. 참조

- [design_brief_058A.md](design_brief_058A.md) J1 CrudFormFrame(폼 골격) · **J2 VersionLineagePanel(기제작 — 058E에서 구현)**
- [ui_spec.md](ui_spec.md) §3.1.2(솔루션 라이프사이클 — 화면 4행·상태 모델·불변식) / [ia_map.md](ia_map.md)
- [design_decisions_solution_client.md](design_decisions_solution_client.md) §13(JIT 원칙)
- ADR-020(핀 통일·게이트=검증+전환·롤백=재활성화) · ADR-022(배경당 단일 라이브 "관제 연결")
