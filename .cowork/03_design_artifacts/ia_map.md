# IA Map — Solution Client 정보구조

> 클라이언트 정보구조(IA) 통합 1장 — 사이트맵 · SideNav 그룹핑 · 노드별 RBAC 가시성 · 서버/데이터소스. ui_spec §2.1/§2.2/§3/§7.1의 흩어진 IA 요소를 코딩 전 한 장으로 정렬한다.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-005 (Solution Client) |
| 상위 문서 | [ui_spec.md](ui_spec.md) (§2.1 라우팅, §2.2 레이아웃, §3 화면 명세, §7.1 RBAC) |
| 관련 Task | TASK-058A ⓪ 설계 스파이크 (#078 결정) |
| 버전 | 0.1 (Draft) |
| 작성 | 2026-07-03 (#078) |
| 상태 | Draft — Master 리뷰 대기 |

- **역할:** 이 문서는 ui_spec의 파생 정렬 뷰(Instance)다. 요구/화면 명세의 SSOT는 ui_spec이며, 충돌 시 ui_spec이 우선한다.

---

## 1. 사이트맵 (Sitemap)

> 열: 경로 / 뷰 / 서버 / 접근 권한(뷰 진입) / 구현 상태 / 범위. 상태 = 🟢구현 · 🟡Placeholder · ⚪미착수 · ⛔후속(범위 외).

```
/                                    → redirect → /fleet (인증 시) | /login
/login                               로그인                      🟢
─────────────────────────────────────────────────────────────────────
[AppShell]  (AppBar + SideNav + Main + StatusBar)
│
├─ /solutions                        솔루션 관리 뷰 (홈/허브)     🟡→058A
│  │   서버: 솔루션 관리(REST/WS) · 진입: 로그인 후 기본
│  │
│  ├─ 【기준정보】 (SideNav 그룹 1)
│  │  ├─ /solutions/users            사용자 관리                 ⚪058B
│  │  ├─ /solutions/robot-models     로봇 모델·인스턴스          ⚪058D
│  │  ├─ /solutions/equipments       장비 관리                   ⚪058C
│  │  ├─ /solutions/payloads         페이로드 관리               ⚪058D
│  │  ├─ /solutions/sw-packages      SW 패키지 관리              ⚪058C
│  │  └─ /solutions/work-instructions 작업지시서 관리            ⛔TASK-137
│  │
│  ├─ 【솔루션】 (SideNav 그룹 2)
│  │  ├─ /solutions (목록)           솔루션 목록                 ⚪058E
│  │  ├─ /solutions/:id              솔루션 상세(탭)             ⚪058E
│  │  │     탭: 구성 / 로봇 배정 / 정책(Promotion Gate) / 실행 이력
│  │  └─ /solutions/:id/layout       레이아웃 편집기             ⛔TASK-059
│  │
│  └─ 【배포】 (SideNav 그룹 3)
│     └─ (OTA 배포 §3.1.3)           에이전트/배포/진행          ⛔후속(타 서버)
│         (Order 시뮬 §3.1.4)        Order 패턴 편집기           ⛔후속(INT-007)
│
├─ /fleet                            관제 뷰                     🟢(Slice0)
│  └─ /fleet/:solutionId/robot/:robotId  주행 뷰(새 창)         ⛔TASK-061
│
├─ /analysis                         분석 뷰                     🟡→TASK-062
└─ /settings                         사용자 설정/프로필          🟡
```

- **MS-007 / TASK-058 범위:** `/solutions` 허브 + 기준정보 5화면(사용자·로봇·장비·페이로드·SW) + 솔루션 라이프사이클(058E). **작업지시서·레이아웃 편집기·OTA·Order 시뮬은 범위 외(후속).**
- ui_spec §2.1의 `/solutions/robot-instances`는 로봇 모델 화면의 **마스터-디테일 하위 목록**으로 통합(별도 최상위 메뉴 아님). 페이로드 인스턴스도 동일.

---

## 2. SideNav 그룹핑 (솔루션 관리 뷰)

> ui_spec §2.2: "SideNav = 뷰별 서브 메뉴". 솔루션 관리 뷰의 서브 메뉴를 3그룹으로 조직한다.

| 그룹 | 항목 | 라우트 | i18n 키(`solution` ns) |
|------|------|--------|------------------------|
| **기준정보** | 사용자 | `/solutions/users` | `nav.users` |
| | 로봇 | `/solutions/robot-models` | `nav.robots` |
| | 장비 | `/solutions/equipments` | `nav.equipments` |
| | 페이로드 | `/solutions/payloads` | `nav.payloads` |
| | SW 패키지 | `/solutions/sw-packages` | `nav.swPackages` |
| | (작업지시서) | `/solutions/work-instructions` | `nav.workInstructions` — ⛔후속 비활성 |
| **솔루션** | 솔루션 목록 | `/solutions` | `nav.solutions` |
| **배포** | (OTA / Order) | — | ⛔후속 |

- 상단 AppBar 뷰 탭(솔루션 관리 / 관제 / 분석)은 [navConfig.ts](../../client/src/components/layout/navConfig.ts)의 `NAV_ITEMS`(최상위 4종) 유지. 본 그룹핑은 **솔루션 관리 뷰 내부 SideNav**용 별도 구성(058A에서 신설).
- 기준정보 허브(`/solutions` 랜딩)는 그룹/항목을 카드로 요약 노출(각 엔티티 건수 + 바로가기).

---

## 3. 노드별 RBAC 가시성

> ui_spec §7.1 + TASK-136 서버 게이팅. **뷰 진입 = `solution:read`**(전 역할 보유). **쓰기(생성/수정/삭제)**는 화면별로 분기.

| 화면 | 조회(read) | 쓰기(create/update/delete) | 서버 강제 |
|------|-----------|---------------------------|-----------|
| 사용자 관리 | 전 역할 | **Developer/Administrator만** | `require_user_admin` (TASK-136) → 403 |
| 로봇/장비/페이로드/SW | 전 역할 | `solution:write` = **Developer/Administrator** (Manager/Operator 조회만) | `require_auth` + 클라 `usePermission('solution:write')` |
| 솔루션 라이프사이클 | 전 역할 | 생성/시작·정지 = `solution:operate`(Manager 이상) | `require_auth` |

- 클라: 쓰기 액션(추가/편집/삭제 버튼)은 `usePermission`으로 **가림**(hide) + 라우트는 `solution:read`로 진입 허용. 사용자 관리 쓰기는 `solution:write` 대신 별도 판정(admin-only) 필요 → 058B에서 `usePermission` 확장 또는 role 직접 확인.
- **정합 메모:** 현행 [rbac.ts](../../client/src/features/auth/rbac.ts)에는 사용자관리 admin-only를 표현할 권한 키가 없음(`solution:write`는 dev/admin 공통이라 우연히 일치하나 의미가 다름). 058B에서 `users:manage` 같은 명시 권한 추가 검토(저심각).

---

## 4. 화면 ↔ 데이터소스 맵

> ui_spec §3.1.1 + 서버 엔티티 실측([servers/solution/src/entities/](../../servers/solution/src/entities/)). 전 엔드포인트 `/api/v1` 하위, `require_auth` 게이트.

| 화면 | REST 엔드포인트 | 형태 | 특이사항 |
|------|-----------------|------|----------|
| 사용자 | `/users` | list/get/post/put/delete | 역할 4종·논리삭제(state→Deleted)·비번(password_hash 비노출)·admin-only 쓰기 |
| 로봇 모델 | `/robot-models` | CRUD | Capability(Chip+Autocomplete) |
| 로봇 인스턴스 | `/robot-instances` | CRUD | 모델의 마스터-디테일 하위 목록 |
| 장비 | `/equipments` | CRUD | `properties` JSON → 동적 폼 |
| 페이로드 | `/payloads` | CRUD | 마스터 |
| 페이로드 인스턴스 | `/payloads/:id/instances` | CRUD | instance_tracking 활성 시 하위 목록 |
| SW 패키지 | `/sw-packages` | CRUD | 파일 업로드·서명 검증 결과 표시 |
| 솔루션 | `/solutions` | CRUD | 상태 Chip(Created/Running/Stopped/Error) |
| Promotion Gate | `/promotion-gates` | — | 솔루션 상세 정책 탭 |
| (작업지시서) | `/work-instructions` | — | ⛔ TASK-137 (핸들러 미구현) |

- **공통 갭 G1:** 현행 list = `SELECT * ORDER BY created_at → Vec<T>` (페이지네이션/total/sort 없음). 058A에서 `?page&page_size&sort` + total 계약 도입(ui_spec §7.4). 클라 [buildPageQuery](../../client/src/api/client.ts)는 이미 해당 쿼리스트링 생성.

---

## 5. 핵심 화면 와이어프레임 대상 (⓪ 후속 — Claude Design)

> 발산 리스크가 큰 4화면만 시각 와이어프레임. 단순 CRUD(사용자·장비·SW)는 CrudTable 패턴이 규정 → 생략.

| # | 화면 | 왜 와이어프레임이 필요한가 |
|---|------|---------------------------|
| W1 | 기준정보 허브 랜딩(`/solutions`) | 그룹/항목 카드 배치·건수 요약·바로가기 레이아웃 미규정 |
| W2 | 마스터-디테일(로봇 모델→인스턴스 / 페이로드→인스턴스) | 좌우 분할 vs 아코디언 vs 하위 DataGrid — 상호작용 결정 필요 |
| W3 | 솔루션 상세(탭: 구성/로봇배정/정책/실행이력) | 탭 구성·로봇 배정 UX(drag-drop vs select) |
| W4 | Promotion Gate | 체크리스트 + 강제 승인 사유 입력 흐름 |

- 산출: Claude Design 시안 → DesignSync 핸드오프. **claude_design MCP OAuth 인증 필요**(local 스코프 등록됨, #076) — 인증 후 진행 가능.

---

## 6. 열린 항목

| ID | 항목 | 상태 |
|----|------|------|
| IA-Q1 | 사용자관리 admin-only 권한 표현(`users:manage` 신설 vs role 직접 확인) | 058B에서 결정 |
| IA-Q2 | 기준정보 허브를 별도 랜딩 카드 뷰로 둘지, 첫 항목(사용자)로 바로 리다이렉트할지 | W1 와이어프레임에서 결정 |
| IA-Q3 | SideNav 3그룹(기준정보/솔루션/배포) 표기 — 배포 그룹은 후속이라 초기엔 숨길지 | 058A |
