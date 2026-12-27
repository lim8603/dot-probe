# IA Map — Solution Client 정보구조

> 클라이언트 정보구조(IA) 통합 1장 — 사이트맵 · SideNav 5섹션 트리 · 노드별 RBAC 가시성 · 서버/데이터소스. `design_decisions_solution_client.md` §1~13(#081~#086 확정)과 ADR-020/021/022를 캐노니컬로 정렬한 결과다.

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-005 (Solution Client) |
| 상위 문서 | [ui_spec.md](ui_spec.md) (§2 앱 구조, §3 화면 명세, §7.1 RBAC) |
| 원천 결정 | [design_decisions_solution_client.md](design_notes/design_decisions_solution_client.md) §1~13 · ADR-020(핀 통일) · ADR-021(작업 명령) · ADR-022(크로스맵/라이브 경계) |
| 관련 Task | TASK-141 (캐노니컬 반영, #087) → TASK-058 §A–E (구현) |
| 버전 | 1.0 |
| 상태 | Active (TASK-141 반영, 2026-07-14 #087) |

- **역할:** ui_spec의 파생 정렬 뷰(Instance). 화면 명세의 SSOT는 ui_spec이며, 충돌 시 ui_spec이 우선한다. (v0.1 Draft의 구 IA — 기준정보/솔루션/배포 3그룹, AppBar 뷰 탭 — 는 본 개정으로 대체됨.)

---

## 1. IA 원칙 (5 섹션 = 찾는 사람의 말)

SideNav 는 **운영 / 설계 / 자산 / 작업 / 시스템** 5 섹션이다(TASK-273 · Master 12-27 안 C). 모든 항목은 **동일 뎁스(1레벨)**, 섹션 순서는 **여는 횟수 내림차순**(추정)이다.

| 섹션 | 무엇을 찾는가 |
|------|------|
| **운영** | 지금 도는 라인 — 관제 · 분석 |
| **설계** | 라인을 만들고 시험하는 것 — 솔루션 · 배경 도면 · 시뮬레이션 |
| **자산** | 등록해 두고 쓰는 것 — 로봇 · 설비 · 설비 규약 |
| **작업** | 무엇을 어떻게 나르는가 — 작업양식 · 작업지시서 · 운반물 · 주행 프로파일 |
| **시스템** | 이 제품을 돌리는 데 필요한 것 — 소프트웨어 · 관제 이중화 · 사용자 · 조직 · 설정 |

- **지킬 것**: 항목 이름은 섹션 없이도 뜻이 선다(접으면 섹션 이름이 툴팁에만 남는다) · 항목 하나짜리 섹션을 만들지 않는다 · 섹션 이름에 두 말을 잇지 않는다 · 같은 언어에서 같은 이름이 둘 없다 · 화면 문구에 「현장」을 쓰지 않는다. `navConfig.test.ts` 가 앞의 것과 역할별 메뉴를 잰다.
- **주소는 섹션을 따르지 않는다**(`/master/…` 그대로). 메뉴를 다시 나눠도 링크가 끊기지 않는다.
- **시뮬레이션은 운영에 두지 않는다**(#122): 운영은 *일어나는 일*을, 시뮬레이션은 *일어나게 만드는 일*을 다룬다. 초안이 아닌 솔루션의 시나리오 변경은 서버가 막는다(`simulation_not_draft`). 메뉴 이름은 「시뮬레이션」이고 화면 제목은 「주문 시뮬레이션」이다. 로봇 · 환경이 같은 화면의 탭으로 들어와도 메뉴 이름은 그대로다.
- **접힘**: 섹션 헤더를 누르면 접히고, 역할마다 따로 기억한다(PC 하나를 여러 사람이 쓴다). 정의를 고칠 권한이 없는 역할(오퍼레이터 · 매니저)은 자산 · 작업 · 시스템이 접힌 채로 시작한다. 감추지는 않는다.
- AppBar = 로고 · 언어 · 알림 · 사용자 (구 뷰 전환 탭 폐지 — SideNav 트리로 흡수).

---

## 2. 사이트맵 (Sitemap)

> 상태 = 🟢구현 · 🟡Placeholder · ⚪미착수 · ⛔후속(범위 외). **라우트 경로 확정(#087 TASK-058 §A, IA-Q4 해소)** — 전 노드 라우트 골격 + Placeholder 구현됨, 설비(`/master/equipments`) = 공통 CRUD 프레임 레퍼런스 🟢.

```
/                                     → redirect → /fleet (인증 시) | /login
/login                                로그인                          🟢
──────────────────────────────────────────────────────────────────────
[AppShell]  (AppBar + SideNav 5섹션 + Main + StatusBar)
│
├─ 【운영】
│  ├─ /fleet                          관제 (라이브 셀렉터 + 맵 + 운영현황)
│  │  └─ /fleet/:solutionId/robot/:robotId   주행 뷰 (새 창)               ⛔TASK-061
│  └─ /analysis                       분석 (Replay · 이벤트 로그 · 트렌드)   →TASK-062
│
├─ 【설계】
│  ├─ /solutions                      솔루션 (목록/상세)
│  │  ├─ /solutions/:id               솔루션 상세 (탭: 구성/로봇배정/정책/**승격 게이트**/실행이력)
│  │  └─ /solutions/:id/layout        레이아웃 편집기 (배경 핀 + 오버레이)
│  ├─ /solutions/compare              비교 — 공개 판 숨김 #580 · 돌아올 때는 솔루션 목록에서 둘을 골라 엶(메뉴 아님)
│  ├─ /master/backgrounds             배경 도면 (버전 계열 마스터, CAD/BIM 임포트)
│  ├─ /simulation/orders              시뮬레이션 (화면 제목 = 주문 시뮬레이션) — 관리자 이상
│  ├─ /simulation/robots              로봇 시뮬레이션 — 공개 판 숨김 #580 · 돌아올 때는 같은 화면의 탭
│  └─ /simulation/environment         환경 시뮬레이션 — 위와 같음
│
├─ 【자산】
│  ├─ /master/robots                  로봇 (모델 → 인스턴스 2-tier)
│  ├─ /master/equipments              설비 (타입 → 설치 유닛 2-tier)
│  └─ /master/protocols               설비 규약 (조직 소유 · 버전 · ADR-063)
│
├─ 【작업】
│  ├─ /master/job-templates           작업양식 (임무 골격, 버전)
│  ├─ /master/work-instructions       작업지시서 (Pack 정의, 버전)
│  ├─ /master/payloads                운반물 (타입 → 개체 2-tier)
│  └─ /master/payload-tags            주행 프로파일 (짐의 성질마다 주행 제한값)
│
└─ 【시스템】
   ├─ /master/sw-packages             소프트웨어 (패키지 · 릴리즈 · 설치본 · 발견)
   ├─ /fleet-pairs                    관제 이중화 (ADR-081 · ADR-082)
   ├─ /master/users                   사용자
   ├─ /master/organizations           조직 (용도 중립 그룹 라벨)
   └─ /settings                       설정 (솔루션 서버의 전역 값)
```

- **MS-007 / TASK-058 §A–E 범위:** 공통 CRUD 프레임 + 기준정보 셸(058A) → 사용자(058B) → 설비·SW(058C) → 로봇·운반물(058D) → 솔루션 라이프사이클(058E). **작업지시서(TASK-137)·작업양식·배경 임포트 상세·레이아웃 편집기(TASK-059)·배포(OTA)·규칙 뷰는 범위 외/후속.**
- 로봇/운반물/설비/소프트웨어 인스턴스는 각 레퍼런스 화면의 **마스터-디테일 하위 목록**(별도 최상위 메뉴 아님). Pattern B, §5.
- `/solutions/:id` 와 `/solutions/compare` 등의 라우트 충돌은 정적 세그먼트 우선 매칭으로 해소(구현 시 확인).

---

## 3. SideNav 5섹션 트리

| 섹션 (ko · en · zh) | 항목 (ko · en · zh) | 라우트 | i18n 키 |
|------|------|--------------|---------------|
| **운영** · Operations · 运营 | 관제 · Fleet · 管控 | `/fleet` | `nav.fleet` |
| | 분석 · Analysis · 分析 | `/analysis` | `nav.analysis` |
| **설계** · Design · 设计 | 솔루션 · Solutions · 解决方案 | `/solutions` | `nav.solutions` |
| | 배경 도면 · Floor plans · 底图 | `/master/backgrounds` | `nav.backgrounds` |
| | 시뮬레이션 · Simulation · 仿真 | `/simulation/orders` | `nav.orderSim` |
| **자산** · Assets · 资产 | 로봇 · Robots · 机器人 | `/master/robots` | `nav.robots` |
| | 설비 · Equipment · 设备 | `/master/equipments` | `nav.equipments` |
| | 설비 규약 · Equipment protocols · 设备协议 | `/master/protocols` | `nav.protocols` |
| **작업** · Work · 作业 | 작업양식 · Job templates · 作业模板 | `/master/job-templates` | `nav.jobTemplates` |
| | 작업지시서 · Work instructions · 作业指导书 | `/master/work-instructions` | `nav.workInstructions` |
| | 운반물 · Payloads · 载荷 | `/master/payloads` | `nav.payloads` |
| | 주행 프로파일 · Drive profiles · 行驶配置 | `/master/payload-tags` | `nav.payloadTags` |
| **시스템** · System · 系统 | 소프트웨어 · Software · 软件 | `/master/sw-packages` | `nav.swPackages` |
| | 관제 이중화 · Fleet redundancy · 管控冗余 | `/fleet-pairs` | `nav.fleetPairs` |
| | 사용자 · Users · 用户 | `/master/users` | `nav.users` |
| | 조직 · Organizations · 组织 | `/master/organizations` | `nav.organizations` |
| | 설정 · Settings · 设置 | `/settings` | `nav.settings` |

- 메뉴에 없는 것: 규칙(지움 #580 — 상시 주문 규칙은 주문 시뮬레이션의 예약 · 정책은 솔루션 상세) · 배포(지움 #580 — 소프트웨어 화면 · 관제 업데이트 탭 · 솔루션 상세) · 승격(솔루션 상세의 탭 — ADR-071) · 능력/Factsheet=로봇 상세 탭 · 역할/RBAC=사용자 내부 · 존/트래픽=솔루션 오버레이.
- 앞으로 생길 화면: 주행 뷰 · 관제 영상 · 키오스크 = 관제에서 엶 · 되감기 · 벤치마크 = 분석의 탭 · 외부 연동의 접속 설정 = 시스템에 항목 하나.
- 본문의 「배경」 · 「규약」 · 「관제 짝」(짝 하나를 가리킬 때)은 그대로 쓴다. 화면 안에서는 무엇인지 이미 안다.

---

## 4. 노드별 RBAC 가시성

> ui_spec §7.1(역할 4종) + TASK-136 서버 게이팅 기준. 조회는 전 역할, 쓰기/실행은 노드별 분기. 권한 키 상세(예: `users:manage`, `rules:*`)는 구현 시 확정(IA-Q1 계승).

| 노드 | 조회 | 쓰기/실행 | 서버 강제 |
|------|------|-----------|-----------|
| 관제 | 전 역할 | 수동 주문/임무 생성 = Operator 이상(`fleet` 조작) · 표시 설정은 개인 설정 | 관제 서버 |
| 규칙 | 전 역할 | 활성/비활성 = Manager 이상(잠정) · 저작/편집 = Developer/Administrator(솔루션 구성물) | 솔루션 서버 |
| 분석 | 전 역할 | — (읽기 전용 + 리포트 내보내기) | 관제 서버 |
| 솔루션 관리 | 전 역할 | 생성·복사·시작/정지 = `solution:operate`(Manager 이상) · 구성 편집 = `solution:write`(Dev/Admin) | `require_auth` |
| 비교 | 전 역할 | — (읽기 전용) | |
| 승격 게이트 (상세 탭) | 전 역할 **판정 읽기** | 게이트 실행·승인 = `solution:promote`(Dev/Admin) · **강제 승인 = 사유 필수 + 감사 로그**(BR-SOL-03) | ADR-071 — 메뉴 항목이 아니라 솔루션 상세의 탭이다 |
| 배포 | 전 역할 | 배포 실행 = Developer/Administrator(잠정) · 서명 검증 실패 = 무조건 거부(BR-SOL-04) | |
| **시뮬레이션 (3종)** | **Developer/Administrator 만** | 지목형 취소 = 같은 등급(#131) · 시작/정지는 후속 슬라이스 | **서버 강제됨(#131, IA-Q9 해소)** — order-sim 이 `SIMULATION_ROLES` 로 **읽기·제어 모두** 판정(401/403 분리). 클라 `simulation:read` 는 이제 서버 등급의 거울이다 |
| 기준정보 공통 | 전 역할 | `solution:write` = Developer/Administrator (Manager/Operator 조회만) | `require_auth` + 클라 `usePermission` |
| 기준정보 > 사용자 | 전 역할(목록 · 상세) · **활동 이력 = Administrator 이상 + 본인**(#213 Master — 실패한 로그인 · 권한 변경 감사가 들어 있다) | **Developer/Administrator만** · **마지막 Administrator 는 Developer 가 있어도 삭제 · 역할 변경 불가**(#213 Master — 재시드 조건과 같은 `BOOTSTRAP_GUARD_ROLE` · Developer 는 인계 때 빠지는 공급사 자리) | `require_user_admin`(TASK-136) → 403 · 활동 이력은 남의 것일 때만 같은 가드 · 콘솔 패널도 `users:manage` 또는 본인일 때만 |

- 클라: 쓰기 액션(추가/편집/삭제 버튼)은 `usePermission`으로 가림(hide), 라우트 진입은 조회 권한으로 허용.
- **시뮬레이션만 조회가 전 역할이 아니다** — 권한 없는 역할에게는 항목이 전부 걸러져 **섹션 자체가 사라진다**(비활성 자리표시자를 남기지 않는다). 시안은 축을 `Engineer · Developer` 로 적었으나 우리 역할 4종에 **Engineer 는 없다**(§7 IA-Q8).
- **정합 메모(IA-Q1, 해소 #088):** [rbac.ts](../../client/src/features/auth/rbac.ts)에 `users:manage` 키 신설(TASK-058 §B) — 사용자 쓰기 액션은 `usePermission('users:manage')` 게이팅. 규칙 권한 키는 규칙 뷰 구현 시 동일 패턴.

---

## 5. 화면 ↔ 데이터소스 맵

> 서버 실측([servers/solution/src/entities/](../../servers/solution/src/entities/)) + 신규(서버 미구현 ⚪) 구분. 전 REST 엔드포인트 `/api/v1` 하위, `require_auth` 게이트.

| 노드 | 서버 | 소스 | 상태/특이사항 |
|------|------|------|---------------|
| 관제 | 관제(Fleet) | WS `fleet.robots.positions`/`fleet.events`/`fleet.alerts` + REST `/fleet/missions` | 🟢 Slice 0 (WS 실시간 로봇 뷰). 라이브 셀렉터 = 가동 중 라이브 솔루션 목록(솔루션 서버 조회) |
| 규칙 | 솔루션 | `/order-patterns`(⚪ 신규) | **규칙(OrderPattern) 데이터 소유 = 솔루션 서버**(§9.1) — Run Bundle에 핀. 운영 뷰는 관측·on/off, 저작은 솔루션 상세(Draft)에서도 |
| 분석 | 관제 | REST Run Bundle/EventLog/KPI | Replay·이벤트 검색·트렌드 |
| 솔루션 관리 | 솔루션 | `/solutions` CRUD | 상태 Chip. 복사(clone)·배경 핀·상태 모델은 ADR-020 |
| 비교 | 관제(+솔루션) | Run Bundle 다중 조회 | KPI 3축 비교 |
| 승격 | 솔루션 | `/promotion-gates` | 게이트 항목: Replay/Benchmark/Contract/Compatibility/**Layout Integrity**(ADR-020 §6) |
| 배포 | 솔루션↔Agent | OTA 명령 + 에이전트 헬스 | ⛔ Agent 서버 후속. "솔루션에서 채우기" = Run Bundle 핀 SW 자동 선택 + 배정 로봇 자동 체크 |
| 주문 시뮬레이션 | **order-sim(직접)** | `GET /state`(`ORDER_SIM_URL`, 공유 HS256 Bearer) | 🟢 ②-a. **한 스냅샷**(예약·최근 발행·대조를 같은 순간에) — 따로 받으면 그 시차가 대조 불일치로 보고된다. 관제가 fleet `/ws`·`/rewind` 를 직접 읽는 것과 같은 관용구(Solution 프록시 기각 — 외부 시스템을 우리가 대리하는 경로는 실 MES 에 없다) |
| 로봇 시뮬레이션 · 환경 | — | — | 🟡 계약 없음(MS-006 / 이월 B21) |
| 조직 | 솔루션 | `/organizations`(⚪ 신규) | 라벨 전용(id·명칭·코드·연락처·메모). 각 엔티티 **선택적** org 참조/필터 |
| 사용자 | 솔루션 | `/users` | 역할 4종 · 논리삭제 · admin-only 쓰기(TASK-136 완비) |
| 배경 | 솔루션 | `/maps`(⚪ 신규 — 구 Layout 대체) | 버전 계열(불변+해시) · "이 배경을 핀한 솔루션" · "업데이트 가능" 칩 · 임포트. **미리보기 = 배경만**(오버레이 렌더 금지, #086 §11) |
| 로봇 | 솔루션 | `/robot-models` + `/robot-instances` | Pattern B. 인스턴스: 시리얼·**초기 위치(시드 지정/미지정)**·"운영" 딥링크(#086 §11) |
| 설비 | 솔루션 | `/equipment-types` + `/equipments` (+ `/equipment-kinds` 카탈로그) | Pattern B (ADR-062 #182). 타입 = 레퍼런스(종류·제조사·공유 `spec` = 종류 스키마 동적 폼 · 범용 시스템 시드 7) · 개체 = `type_id` 결속(소유 조직·능력·개체 속성). 배치는 레이아웃 편집기(TASK-173 S2) |
| 운반물 | 솔루션 | `/payloads` + `/payloads/:id/instances` | Pattern B. 인스턴스: 시리얼·등록일·"운영" 딥링크(계보/현재 구역 없음) |
| 작업지시서 | 솔루션 | `/work-instructions`(⛔ 핸들러 미구현) | TASK-137. 버전·승인 계보 |
| 작업양식 | 솔루션 | `/job-templates`(⚪ 신규) | ADR-021 신규 애그리거트. 버전 계보 |
| 소프트웨어 | 솔루션 | `/sw-packages` | 파일 업로드·서명 검증. 서버 인스턴스 설치·연동 설정 확장은 후속 논의(§13 도메인 미결) |

- **공통 갭 G1:** 현행 list = `SELECT * ORDER BY created_at → Vec<T>` (페이지네이션/total/sort 없음). 058A에서 `?page&page_size&sort` + total 계약 도입(ui_spec §7.4). 클라 [buildPageQuery](../../client/src/api/client.ts)는 이미 해당 쿼리스트링 생성.

---

## 6. 기준정보 UI 패턴 매핑 (요약)

> 상세 = ui_spec §3.1.1 (패턴 카탈로그). 2 아키타입 + 2 서브컴포넌트로 9종 전부 커버.

| 기준정보 | 아키타입 | 버전/승인 계보 | 인스턴스 런타임 딥링크 |
|---|:-:|:-:|:-:|
| 조직 | A 단일 마스터 | — | — |
| 사용자 | A | — | — |
| 배경 | A | ✅ (버전+해시) | — |
| 로봇 | B 레퍼런스+인스턴스 | — | ✅ ("운영") |
| 설비 | B | — | — |
| 운반물 | B | — | ✅ ("운영") |
| 소프트웨어 | B | ✅ | — |
| 작업지시서 | A | ✅ (버전+승인) | — |
| 작업양식 | A | ✅ | — |

---

## 7. 열린 항목

| ID | 항목 | 상태 |
|----|------|------|
| ~~IA-Q1~~ | ~~사용자관리 admin-only 권한 키 표현~~ — **해소(#088 TASK-058 §B)**: `users:manage` 키 신설(rbac.ts, Developer/Administrator만) — 서버 `require_user_admin`과 1:1 대응. 규칙 권한 키(`rules:*`)는 규칙 뷰 구현 시 같은 방식으로 신설 | Resolved |
| ~~IA-Q4~~ | ~~라우트 경로 확정~~ — **해소(#087 TASK-058 §A)**: `/master/*` 프리픽스 + `/rules` + `/solutions/{compare,promote,deploy}` 확정, App.tsx/navConfig 구현 | Resolved |
| ~~IA-Q5~~ | ~~규칙 노드 라벨 확정~~ — **닫음(#580)**: 규칙 메뉴를 지웠다 | — |
| ~~IA-Q6~~ | ~~플릿 전역 작업 큐 노출 위치~~ — **해소 (#208, Master 결정)**: **관제 화면의 축을 흔들지 않는다.** 맵은 라이브 하나를 그대로 그리고, 라이브 셀렉터에 「전체」를 두지 않는다(배경이 여럿이라 그릴 수 없는 것을 억지로 그리게 된다). 맵을 넘은 임무는 현재 층 목록에 **섞지 않고** 「**중계임무**」라는 **별도 항목**으로 관리한다(Master 의견 — 섞으면 어느 층 것인지 목록이 말하지 못한다). ⚠ **지을 것은 아직 없다** — 크로스맵 미션은 계약에 없다(`mission.rs` 에 맵·층 축이 없고 ADR-022 가 *「맵 전환 조율은 구현 후속」* 이라 적었다). 이 결정은 **TASK-144 의 설계 입력**으로 간다. | **Resolved (#208)** |
| IA-Q7 | 소프트웨어 라벨 재검토(실제 스코프 = 배포·에이전트·서버 구성 축) | 파킹(#084 §9.3) |
| **IA-Q8** | **`Engineer` 역할 신설 여부** — 시안이 시뮬레이션 접근 축을 `Engineer · Developer` 로 적었으나 역할 4종(Developer/Administrator/Manager/Operator)에 Engineer 가 없다. #124 는 `simulation:read` 를 Developer/Administrator 에 부여해 열었다. 신설은 **서버·DB·JWT 클레임**이 함께 움직이는 일이라 별도 판단 | 실사용자에게 시운전 전용 역할이 필요해질 때 |
| ~~**IA-Q9**~~ | ~~주문 시뮬 뷰의 접근 통제는 클라에만 있다~~ — **해소(#131, Master 승인)**: order-sim 이 역할을 본다(`SIMULATION_ROLES = Developer/Administrator`, `http.rs::authorize`). **읽기도 같은 등급으로 올렸다** — 콘솔이 시뮬레이션 섹션 전체를 그 등급으로 가리므로(`rbac.ts`), 제어 라우트만 지키면 IA-Q9 가 지목한 구멍(Operator 토큰의 직접 조회)이 그대로 남는다. **401 과 403 을 가른다**(멀쩡한 토큰의 Operator 에게 재로그인을 시키면 성공할 수 없는 고리를 돈다). 게이트는 **라우트마다가 아니라 한 곳** — 다음에 붙는 라우트가 잊히는 자리다. 역할 어휘는 발급자 철자 그대로 **정확 비교**(느슨하면 세 벌이 조용히 갈린다, B23). 음성 대조 = Operator·Manager 실토큰이 두 표면에서 403 | **Resolved (#131)** |

- (해소) 구 IA-Q2 기준정보 허브 랜딩 → 3섹션 IA로 허브 개념 소멸. 구 IA-Q3 배포 그룹 표기 → 솔루션 섹션 통합으로 소멸.
