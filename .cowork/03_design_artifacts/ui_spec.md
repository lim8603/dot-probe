# UI Spec

> UI 설계 명세 — 솔루션 통합 클라이언트의 화면 구조, 뷰별 명세, 프론트엔드 기술 선정

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-005 (Solution Client) |
| 기술 스택 | React 19+ / TypeScript 5+ / Vite / MUI / ECharts / Redux Toolkit / react-i18next |
| 버전 | 2.1 |
| 상태 | Review |
| 작성일 | 2026-04-03 |
| 개정일 | **2026-07-26 (#111, A1 시안↔실화면 동기화 — 기준정보 전건)** — §3.1.1 아키타입 A/B = *인스턴스 tier 유무*이지 배치가 아님을 명시(9뷰 공통 2단) + 뷰별 구현/미구현 사유 기재 · §3.1.2 솔루션 상세 매니페스트에 **오버레이 행** 편입 + "배경 업데이트" Draft 한정 근거(ADR-020) · 시안 오류 2건 기록(Live 배경 업데이트 · org 참조 스레딩). 이전: 2026-07-25 (#109, TASK-060) — 관제 상세 구현 반영: §3.2.0 라이브 판정 2축 · §3.2.1 맵 = 편집기 `LayoutCanvas` 공용 · §3.2.2 로스터 상태 5종(오프라인 추가, 판정 주체=서버) · **§5.4 `MapRenderer` 추상화 폐지**(ADR-023 단일 엔진). 이전: 2026-07-14 (#087, TASK-141) — IA 3섹션(운영/솔루션/기준정보)·관제 개편·기준정보 패턴 카탈로그·핀 통일 반영. 원천: [design_decisions_solution_client.md](design_notes/design_decisions_solution_client.md) §1~13 + ADR-020/021/022 |

---

## 1. 프론트엔드 라이브러리 확정

### 1.1 확정 목록

| 영역 | 기술 | 버전 | 선정 근거 | 비고 |
|------|------|------|----------|------|
| UI 컴포넌트 | MUI (Material UI) | 7.x | Material Design 기반, 풍부한 컴포넌트, 테마 커스터마이징 | DataGrid + Tanstack Table (용도별 분리, 아래 §1.3 참조) |
| 차트 | Apache ECharts | 5.x | Canvas 렌더링으로 대량 데이터 성능, 실시간 증분 업데이트(appendData), 30+ 차트 종류, KPI Gauge/트렌드/비교 커버 | echarts-for-react 래퍼 |
| 상태 관리 | Redux Toolkit | 2.x | DevTools 타임트래블 디버깅, 명확한 상태 추적, 서버 WebSocket 배치 메시지(초당 3~10회) 처리에 충분 | createListenerMiddleware로 WebSocket 이벤트 처리 |
| i18n | react-i18next | 최신 | Vite SPA 호환, 동적 언어 전환, namespace 분리, 한/영/중 3개 언어 | MUI locale과 동시 전환 |
| DXF 파서 | dxf-rs (Rust → WASM) | 최신 | 서버와 동일 Rust 파싱 로직 공유 (Simulation-First), WASM으로 대형 CAD 성능 유리 | fallback: dxf-parser (JS) |

### 1.2 검토했으나 채택하지 않은 기술

| 기술 | 검토 사유 | 미채택 사유 |
|------|----------|-----------|
| Ant Design 5 | UI 컴포넌트 후보 | CRUD ProTable 생산성 우수하나 디자인 톤이 MUI 대비 제한적. Probe CRUD 비중이 절대적이지 않음 |
| shadcn/ui | UI 컴포넌트 후보 | 커스터마이징 자유도 높으나 기본 CRUD 직접 구현 부담, i18n 미내장 |
| Recharts | 차트 후보 | React 네이티브이나 SVG 기반으로 대량 데이터(10K+) 성능 열세, 실시간 증분 업데이트 미지원 |
| Zustand | 상태 관리 후보 | 경량·보일러플레이트 최소이나 DevTools 디버깅/상태 추적이 Redux 대비 약함 |
| Jotai | 상태 관리 후보 | atom 단위 구독 매력적이나 WebSocket 이벤트 통합 불편 |
| dxf-parser (JS) | DXF 파서 후보 | 안정적이나 서버와 파싱 로직 분리됨. dxf-rs 불안정 시 fallback으로 사용 |

### 1.3 DataGrid vs Tanstack Table 역할 분담

| 용도 | 라이브러리 | 이유 | 대상 화면 예시 |
|------|----------|------|-------------|
| 단순 CRUD 목록 | MUI DataGrid | 정렬/필터/페이지네이션 내장, MUI 테마 일관성, 빠른 구현 | 사용자·설비·운반물·소프트웨어 관리 |
| 복합 테이블 | Tanstack Table + MUI 컴포넌트 | headless이므로 커스텀 셀 렌더링·다중 선택·복합 필터에 자유도 높음 | Run Bundle 비교, Event Log 검색, Plugin 조합 비교 |

- 단독 사용이 원칙이며, 하나의 화면에서 두 라이브러리를 혼용하지 않는다.

---

## 2. 앱 구조

### 2.1 IA — SideNav 3섹션 트리 + SPA 라우팅

> 확정 IA(#081~#086, `design_decisions_solution_client.md` §1/§7.2/§9.4). 통합 IA 1장(사이트맵·RBAC·데이터소스) = [ia_map.md](ia_map.md). 라우트 경로는 **확정(#087 TASK-058 §A, IA-Q4)**.

```
운영        관제 · 규칙 · 분석
솔루션      관리 · 비교 · 승격 · 배포
기준정보    조직 · 사용자 · 배경 · 로봇 · 설비 · 운반물 · 작업지시서 · 작업양식 · 소프트웨어
```

- **3섹션 = 3접근모드**: 운영 = within-one-solution 동작(현재 관제 · 미래 규칙 · 과거 분석) / 솔루션 = across-solutions 관리 / 기준정보 = 선택 불필요 전역 마스터.
- 섹션 헤더 = 비클릭 대분류 라벨, 전 항목 동일 뎁스(1레벨), 외톨이 항목 없음.
- "현장(Site)" 단어 배제. 배경 마스터 항목 = **"배경"**(CAD/도면/BIM 소스·표현 중립, 역할 기반 명명).

```
/                                 → 리다이렉트 → /fleet (인증 시) 또는 /login
/login                            → 로그인
--- 운영 ---
/fleet                            → 관제 뷰 (라이브 셀렉터 내장)
/fleet/:solutionId/robot/:robotId → 주행 뷰 (새 창)
/analysis                         → 분석 뷰
--- 솔루션 ---
/solutions                        → 솔루션 관리 (목록)
/solutions/:id                    → 솔루션 상세 (탭)
/solutions/:id/layout             → 레이아웃 편집기 (배경 핀 + 오버레이)
/solutions/compare                → 비교 (Run Bundle 벤치마크)
/solutions/promote                → 승격 (게이트)
--- 기준정보 ---
/master/{organizations|users|backgrounds|robots|equipments|payloads|
         work-instructions|job-templates|sw-packages}
--- 공통 ---
/settings                         → 사용자 설정, 프로필
```

### 2.2 레이아웃 구조

```
┌──────────────────────────────────────────────┐
│  AppBar (로고, 언어, 알림, 사용자)             │
├──────┬───────────────────────────────────────┤
│      │                                       │
│ Side │          Main Content                 │
│ Nav  │                                       │
│ (3섹 │                                       │
│  션) │                                       │
│      │                                       │
├──────┴───────────────────────────────────────┤
│  StatusBar (연결 상태, sim_time, 알림 배지)    │
└──────────────────────────────────────────────┘
```

| 영역 | 설명 |
|------|------|
| AppBar | **브랜드 마크 + `Probe` + `Fleet Console`**, 알림, 언어 전환, 테마, 사용자 메뉴 — **뷰 전환 탭 폐지**(SideNav 트리로 흡수, #081) |
| SideNav | **전역 5섹션 고정 트리** (운영 / 설계 / 자산 / 작업 / 시스템 — 정본 [ia_map.md](ia_map.md) §1 · §3) — 구 "뷰별 서브 메뉴" 모델 폐지. **접기(240↔64 px)** + **뒤로/앞으로** 를 트리 상단 바에 둔다 |
| 브레드크럼 | Main 상단 한 줄, `<섹션> / <화면>`. 라벨 출처는 SideNav 와 같은 트리라 메뉴 이름과 어긋날 수 없다 |
| Main Content | 현재 활성 화면. 관제/분석 세부는 메뉴가 아니라 뷰 내부(라이브 콤보·필터·탭)에서 |
| StatusBar | 서버 연결 상태 (WebSocket), 로봇 요약(온라인/충전 중), 시간 표시 (Simulation: sim_time, Live: wall_time — Environment Profile에 따라 전환), 미확인 알림 수 |

> **구현 현황(#110, 시안 동기화)**: 접기·뒤로/앞으로·브레드크럼은 시안(`AppShell`
> `navCollapsed`/`viewHistory`/`crumbParts`)에는 있었으나 미구현이었다. 규율 3개를
> 함께 못 박는다.
>
> | 항목 | 규율 |
> |------|------|
> | AppBar 문구 | **제품 이름만** 말한다. 예전 `app.title` = "Probe 관제"는 기준정보 화면에서도 "관제"라고 적혀 SideNav 항목 이름과 충돌했다 |
> | 뒤로/앞으로 | 자체 스택을 들지 않고 **세션 히스토리 위치**(`history.state.idx`)로 판정한다 — 스택을 따로 들면 브라우저 버튼·뒤로 제스처와 갈라진다 |
> | StatusBar 로봇 요약 | **연결돼 있을 때만** 표시한다. 관제를 떠나면 소켓은 닫히지만 store 스냅샷은 남으므로, 그대로 띄우면 다른 화면 하단이 "로봇 N대 온라인"이라고 말하면서 아무 데도 연결돼 있지 않다 |
>
> 접힘 상태는 지속한다(localStorage) — 작업 습관이라 새로고침마다 되돌아오면 안 된다.

### 2.3 뷰 전환 흐름

```
[로그인] → [관제 뷰] (기본 진입)
              │ 라이브 셀렉터 바: 가동 중 라이브 솔루션 선택 → 해당 관제 서버 연결
              │   (라이브 복수 동시 가동 가능 — 배경(CAD) 1개당 단일 라이브 "관제 연결", ADR-022)
              ↓ 로봇 우클릭 → 컨텍스트 메뉴
              ├─ "주행 뷰 열기" → [주행 뷰] (새 창, window.open)
              └─ "링크 복사"   → 클립보드
         [관제 뷰]는 유지 (다중 모니터 / 동시 모니터링)

[기준정보] 인스턴스 상세 "운영" 딥링크 → [관제 뷰] (해당 로봇/운반물 포커스)
[작업양식] "관제에서 임무 생성 →" 핸드오프 → [관제 뷰] (파라미터 전달 — 임무 생성 = 운영 소속)
[분석 뷰] ← 관제 뷰 또는 SideNav에서 진입
[솔루션 > 승격] 게이트 통과 → 라이브 전환 → 관제 라이브 셀렉터에 반영
```

**주행 뷰 새 창 전략:**
- 관제 뷰에서 로봇 우클릭 → "주행 뷰 열기" → `window.open(/fleet/:solutionId/robot/:robotId)`
- 관제 뷰는 닫히지 않으며, 주행 뷰 창을 여러 개 열어 다중 로봇 동시 모니터링 가능
- 주행 뷰 URL은 자체 반응형으로 PC/태블릿/모바일 모두 동작 (§8 참조)

### 2.4 Redux Store 구조

```typescript
interface RootState {
  auth: AuthState;              // JWT, 사용자 정보, 역할
  solutions: SolutionsState;    // 솔루션 목록, 선택된 솔루션
  fleet: FleetState;            // 로봇 위치/상태, Mission, KPI
  robot: RobotState;            // 선택된 로봇 상세 (주행 뷰)
  analysis: AnalysisState;      // Replay, RunBundle, KPI 리포트
  layout: LayoutEditorState;    // 레이아웃 편집기 상태
  ui: UIState;                  // 사이드바, 모달, 알림, 언어
}

// fleet slice — createEntityAdapter 사용
const robotsAdapter = createEntityAdapter<RobotSummary>({
  selectId: (robot) => robot.robotId,
});
const missionsAdapter = createEntityAdapter<MissionSummary>({
  selectId: (mission) => mission.missionId,
});

interface FleetState {
  robots: EntityState<RobotSummary>;      // normalized (ids + entities), upsertMany()로 배치 갱신
  missions: EntityState<MissionSummary>;  // normalized
  kpi: KpiSnapshot | null;
  events: ProbeEvent[];           // 최근 500건 (UI 표시용, 상한 초과 시 FIFO 퇴출)
  alerts: Alert[];
  connectionStatus: 'connecting' | 'connected' | 'disconnected';
}
```

---

## 3. 뷰별 화면 명세

### 3.1 기준정보 + 솔루션 섹션

**서버:** 솔루션 관리 서버 (REST + WebSocket)
**진입:** SideNav 기준정보/솔루션 섹션 (로그인 후 기본 진입은 관제 뷰)

#### 3.1.1 기준정보 — UI 패턴 카탈로그 (9종)

기준정보 9종은 **2 아키타입 + 2 재사용 서브컴포넌트**로 구성한다(#084 §10). 화면은 패턴 반복이며 커스텀은 스키마/컬럼/필드뿐 — TASK-058 §A 공통 CRUD 프레임(`useCrudResource` + `CrudTable` + 폼 다이얼로그)의 직접 입력.

**관통 원리:** 기준정보 = "무엇이 존재하는가(정의+등록)" / 운영 = "지금 어떤 상태인가(런타임)". 인스턴스는 양쪽에 다른 얼굴을 가진다(기준정보=레지스트리, 운영=실시간 상태 — 중복 아님). 런타임 값은 기준정보 화면에 인라인하지 않고 **"운영" 딥링크**로만 연결한다(#086 §11).

| 아키타입 | 구조 |
|----------|------|
| **A. 단일 마스터** | 목록 → 상세 (+ 선택적 버전/승인 계보) |
| **B. 레퍼런스+인스턴스(2-tier)** | 레퍼런스 목록 → 상세 **+** 인스턴스 목록 → 상세(마스터-디테일 하위 목록) |

**아키타입 A/B 는 *인스턴스 tier 의 유무*이지 화면 배치가 아니다 (#111 확정).** 9종 전부 동일한 **2단 마스터-디테일 배치**를 쓴다 — 좌 452 px 목록(`MasterDetailLayout`) + 우 상세(`MasterDetailShell` = 헤더 + **3열 속성 격자** + 본문). 시안 `*MasterDetail` 9장이 모두 이 골격이다. A 와 B 가 갈리는 곳은 **우측 본문**뿐이다: B 는 인스턴스 하위 목록, A 는 그 자리에 해당 화면의 고유 표면(권한 격자·버전 계열·스텝 체인·계보 등)이 온다.

- 목록 컬럼은 **고르기 위한 정보만** 싣는다(좁은 폭). 나머지는 상세 속성 격자로 옮긴다.
- 이름 셀의 보조 서브라인은 `aria-hidden` 으로 접근성 이름에서 제외한다 — 넣으면 셀 이름이 "이름 + 보조값" 한 덩어리가 되어 낭독기와 이름 기반 조회가 함께 어긋난다(#111).
- **예외 1건**: 작업지시서는 상세가 자체 승인 헤더(`ApprovalWorkflowHeader`)를 갖고 있어 `MasterDetailShell` 로 감싸지 않는다(제목 중복). 시안도 이 화면만 속성 격자가 없다.
- 배치 회귀는 조용하다(쌓아도 렌더는 정상) → `e2e/master-layout.spec.ts` 가 **기하**로 고정한다.

##### 계약 부재 항목 표기 규칙 (`*`) — #113 A8, 릴리즈 1.0.0 전까지

시안에 있으나 **아직 서버 계약에 없는 속성**은 자리를 비우지도, 항목을 빼지도 않는다. `DetailAttribute.pending` 을 켜면 셸이 일관되게 처리한다:

- 라벨 뒤에 **`*`** (경고색, `aria-hidden` — **장식이다**)
- 값 자리에 **"계약 준비 중"**(흐림·이탤릭). 별표만 두면 낭독기 사용자는 어느 항목이 미구현인지 알 수 없다 — 뜻은 **글이 진다**
- 격자 아래 **범례 한 줄**(격자당 1회, `pending` 이 하나라도 있을 때만)

**왜 빼지 않는가**: 항목이 없으면 다음 사람이 "이건 왜 없지"를 처음부터 다시 조사한다. 빈칸만 두면 "값이 없음"과 "못 읽음"이 같은 모양이 된다. 이 표기는 조용히 사라질 수 있어 `e2e/users.spec.ts` 가 개수·범례·`aria-hidden` 을 고정한다.

**적용 대상 판별** — 세 가지를 섞지 않는다:

| 종류 | 처리 |
|------|------|
| **아직 계약에 없는 속성** | `pending` (`*`) — 사용자 표시명·이메일·최근 로그인 / 배경 층 / SW 설명·호환성·MES/WMS 엔드포인트·인증 |
| **화면 기능·패널·액션** (속성이 아님) | 기존 사유 문구 관용구(Alert/caption) — 배경 미리보기 캔버스·버전 비교 · 비밀번호 리셋 · 설비 설치 유닛 · SW 배포 인스턴스 · 작업양식 DAG |
| **의도적으로 기각한 것** | **표시하지 않는다.** 조직 담당자(ADR-030)가 그 예 — "아직 없음"으로 보이면 없는 계획을 만든다 |

| 재사용 서브컴포넌트 | 공유 대상 |
|--------------------|-----------|
| 버전/승인 계보 (불변 버전 + 해시 + 승인 이력) | 배경 · 작업지시서 · 작업양식 · 소프트웨어 |
| 인스턴스 런타임 링크 (컬럼 헤더 = **"운영"**, 실시간 상태 복제 금지) | 로봇 · 운반물 인스턴스 |

| 화면 | 타입 | 주요 구성 요소 | 데이터 소스 (REST) |
|------|:-:|-------------|------------------|
| 조직 | A | 그룹/식별 라벨 CRUD (명칭·코드·연락처·메모·**상태**) — **용도 중립**(고객사도, 내부 부서도 가능, #086 §12). 격리·권한·과금 경계 아님. **#112 A7 종결(ADR-030)**: 라벨 스레딩 구현 — 우측 본문 = **"이 조직의 데이터" 통계 카드 8종**(인스턴스 tier 가 없는 조직에서 하위 목록 자리를 대신한다. 0 도 표시 — 숨기면 "아직 없음"과 "못 셌다"가 같은 모양이 된다. 카드 클릭 = `?organization=<id>` 로 해당 목록 이동). 참조 수는 **목록 컬럼이 아니다**(행마다 8집계). 삭제는 **사전 참조 검사** 후 거부하며 사유 목록 + "비활성 전환" 대안을 함께 띄운다. 시안이 그렸던 *담당자*는 채택하지 않았다 — 조직이 권한을 가진 것처럼 읽힌다 | `/api/v1/organizations`, `/organizations/{id}/references` |
| 사용자 | A | DataGrid, Dialog (생성/편집), 역할 선택, admin-only 쓰기. **#111 2단 적용** — 우측 본문 = **유효 권한 격자**(`rbac.ts` `ROLE_PERMISSIONS` 파생, 서버는 역할 문자열만 준다). **#112: 조직 추가**(ADR-030) — 상세 속성 + 목록 필터 + **폼 필수**(스키마는 nullable, 필수는 운영 정책이라 폼에 둔다). 시안의 *이메일·최근 로그인·비밀번호 리셋·계정 잠금*은 여전히 계약 부재 | `/api/v1/users` |
| 배경 | A | 버전 계열(불변+해시) 목록, CAD/도면/BIM **임포트**, "이 배경을 핀한 솔루션", "업데이트 가능" 칩. **미리보기 = 배경만**(오버레이 렌더 금지 — 오버레이는 레이아웃 편집기에서, #086 §11). **#111 2단 적용** — "핀한 솔루션"+"업데이트 가능" 구현(`GET /solutions?map_id=` 파생, 핀 판정 = `world_pack_hash` vs 최신 월드팩). 좌표계·원점·축척은 **발행 버전(`MapVersion.crs`)** 유래(ADR-028). **주의: `Map.version` 은 낙관적 잠금 카운터이지 발행 버전이 아니다** — 목록에 "버전"으로 노출하지 않는다(#111 오독 수정). 미구현 = 미리보기 캔버스·버전 비교·층·조직 | `/api/v1/maps` (신규 — 구 Layout 대체) |
| 로봇 | B | 모델(factsheet·능력 Chip+Autocomplete·기구학 = 상세 탭) → 인스턴스(시리얼·**초기 위치(시드 지정/미지정)**·"운영" 딥링크). **#090 구현(Done)**: Pattern B 마스터-디테일 신설(RobotsView→RobotInstancePanel). **초기 위치(시드 pose) 영속 컬럼은 서버 확장 이월**(`robot_instances`에 seed_pose 필드 부재 — 시드/실측/측위는 관제 런타임 소유, §11.3) → 현재는 등록 시점 정보 + "운영" 딥링크만 | `/api/v1/robot-models`, `/api/v1/robot-instances` |
| 설비 | B | 타입(제원, JSON Schema 동적 폼) → 설치 유닛(위치별). 충전소/도킹 스테이션 포함(#084 §9.2). **#089: 058C는 단일 마스터(A)+동적 폼까지 — 설치 유닛 2-tier는 서버 확장 시점으로 이월**. **#111 2단 적용** — 우측 본문 = 타입 스키마 기반 제원 격자. 설치 유닛(자산번호·설치 위치·점검 이력)은 계약 부재라 **패널에 사유를 표시**한다(빈 자리로 두지 않는다) | `/api/v1/equipments` |
| 운반물 | B | 타입(규격) → 개체(시리얼·등록일·"운영" 딥링크). **#090 구현(Done)**: Pattern B 신설(PayloadsView→PayloadInstancePanel). 개체 tier는 **`instance_tracking=true` 타입에서만** 노출(꺼진 타입은 안내). 사용 이력(usage_count)·마지막 위치/로봇은 런타임 → 인라인 없이 "운영" 딥링크(§11.3) | `/api/v1/payloads`, `/api/v1/payload-instances` |
| 작업지시서 | A | Pack 정의, Step 편집기 (순서 drag-and-drop), 버전·승인 워크플로우 — 실행(Task/Mission)은 운영 소속. **#111 2단 적용**(위 예외 1건 — 자체 승인 헤더 유지) | `/api/v1/work-instructions` (TASK-137) |
| 작업양식 | A | 임무 골격(+버전), 스텝이 작업지시서 참조 가능. **"관제에서 임무 생성 →"** 핸드오프(인스턴스화 없음). **#111 2단 적용** — 우측 본문 = **순차 스텝 체인**(`mission_skeleton` 파생, 끊긴 PackRef 는 사유 표시). 시안의 *분기 DAG·파라미터 슬롯·임무 프리뷰*는 모델이 순차 배열인 동안 그릴 것이 없다 → **이월 B5 / TASK-146**. UI 라벨은 캐노니컬 **"작업양식"**(#111 — i18n 만 "작업양식"으로 드리프트해 네비·브레드크럼과 충돌했다) | `/api/v1/job-templates` (신규, ADR-021) |
| 소프트웨어 | B | 패키지+버전 카탈로그 → 배포 인스턴스(서버/로봇). 파일 업로드(서명 검증 결과 표시). 상위 시스템 연동(MES/WMS) 설정 흡수. **#089: 058C는 카탈로그+업로드까지 — 배포 인스턴스 2-tier는 MS-008 Agent 연계 시점으로 이월**. **#111 2단 적용** — 우측 본문 = **버전 계열**(계약에 "계열" 엔티티가 없어 `name` 그룹핑으로 파생, 서버 `name` 은 LIKE 라 정확 일치 재필터 필수). 검증 칩은 상수라 목록에서 상세로 이동. 시안의 *설명·호환성·MES/WMS·인증*은 계약 부재 | `/api/v1/sw-packages` |

- CRUD 공통 패턴: MUI DataGrid + Tanstack Table 조합, 서버사이드 페이지네이션(§7.4, 갭 G1 해소는 058A).
- Simulation-First 관점: 기준정보 = "고객에게 받아 미리 돌려보는 시뮬레이션 입력 데이터" → 화면은 임포트/수집 성격(CAD/BIM 임포트, 콘텐츠 입력)을 가진다(#084 §10.6).

#### 3.1.2 솔루션 라이프사이클 (ADR-020 핀 통일)

솔루션 = [배경 버전@해시 핀 + 자기 오버레이 + 트래픽 정책 + 규칙 + 로봇 배정 + SW 핀]의 합성. **Draft부터 배경을 핀**하며(움직이는 참조 없음), Run Bundle = 항상 존재하는 핀 매니페스트(Draft·Live 균일).

| 화면 | 주요 구성 요소 | 인터랙션 |
|------|-------------|---------|
| 솔루션 목록 | Card 그리드 또는 DataGrid, 상태 Chip, 배경 핀(버전) 표시 | 생성, **복사(clone)** — 배경 핀 유지 + 오버레이/트래픽/정책/배정 deep copy, 상세 보기 |
| 솔루션 상세 | 탭: 구성 / 로봇 배정 / 정책(규칙 저작 포함, Draft) / 실행 이력. **구성 탭 매니페스트 = ADR-020 합성 5요소 전건**(배경 핀 · **오버레이** · 정책 · 규칙 · SW 핀) — #111 에서 오버레이 행 신설(노드/링크/존 수 + 편집기 링크). 오버레이가 빠져 있으면 "이 번들이 고정한 구성"을 읽고도 레이아웃을 그렸는지 알 수 없다 | 시작/정지, Profile 전환, **"배경 업데이트"**(재핀 + Layout Integrity 재검증 — 자동 전파 없음, **Draft 한정**: ADR-020 이 Live·Retired 번들을 동결하므로 서버가 거부한다. 시안 `SolutionDetailFrame` 이 Live 에도 이 버튼을 그린 것은 **시안 오류**, #111 관측), Promotion Gate |
| 로봇 배정 | 모델 선택 → 수량(시뮬레이션) 또는 인스턴스 선택(Live) | Drag-and-drop 또는 Select |
| Promotion Gate (승격) | 체크리스트 (Replay/Benchmark/Contract/Compatibility/**Layout Integrity**), 강제 승인 사유 입력 | 자동 점검 + 수동 승인. **게이트 = 검증 + active 전환**(빌드/스냅샷 단계 없음). 통과 시 라이브 전환(스위칭), 롤백 = 직전 번들 재활성화 |

- 상태 모델(승격 축): `Draft → (게이트 통과) → Live ⇄ (스위칭) → Retired/보존`. 실행 축(Created/Running/Stopped/Error)과 별개.
- 불변식: **배경(CAD) 1개당 단일 라이브 "관제 연결"**(ADR-022로 좁힌 해석 — 임무 소유·라우팅 축과 분리).

#### 3.1.3 배포 — 하이브리드 (전역 OTA + 솔루션 필터)

> **배포 메뉴 지움(#580 Master).** 같은 일은 기준정보 소프트웨어 화면 · 관제 소프트웨어 업데이트 탭 · 솔루션 상세가 한다. 아래 설계 가운데 아직 없는 것(예약 배포 · 「솔루션에서 채우기」 · 소속 솔루션 열 · 단계 진행 표시)은 소프트웨어 화면에 보탤 몫이다(공개 뒤).

전역 OTA 골격을 유지하되 솔루션 컨텍스트를 1급으로 결합한다(#086 §12). 근거: 배포 동기 대부분 = 솔루션 롤아웃(버전 섞임 방지), 그러나 전사 보안 패치·관제 서버(인프라) 배포는 솔루션 무관 — 두 시나리오 모두 1급.

| 화면 | 주요 구성 요소 |
|------|-------------|
| 에이전트/대상 목록 | DataGrid (장치명, 상태, SW 버전, 헬스) + **소속 솔루션 컬럼·필터** |
| 배포 실행 | 패키지 선택 → 대상 선택 → 배포 모드 (즉시/예약). **"솔루션에서 채우기"** 단축: 솔루션 선택 → Run Bundle이 핀한 SW 버전 자동 선택 + 배정 로봇 자동 체크 → 선택 요약 칩 |
| 배포 진행 | Progress 표시 (Safety Check → Download → Install → Health Check → Complete), 실패 시 자동 롤백 캡션 |

#### 3.1.4 (이동) Order 시뮬레이션 설정 → 규칙 뷰 (#580 규칙 뷰 지움 — §3.5 머리)

구 "Order 패턴 편집기"는 상시 규칙(`OrderPattern`) 도메인으로 재정의되어 **운영 > 규칙 뷰(§3.5)**로 이동했다(#084 §9.1). 규칙 데이터 소유 = 솔루션 서버(Run Bundle에 핀), 저작은 솔루션 상세 정책 탭(Draft)에서도 가능.

#### 3.1.5 솔루션 비교 (벤치마크 — 구 §3.4.2에서 이동)

비교 = **across-solutions 행위**(후보들의 시뮬 결과를 견줘 승격 결정) → 솔루션 섹션 소속(#086 §12). 분석(§3.4)은 within-one-solution 회고로 분리.

| 구성 요소 | 설명 |
|----------|------|
| Run Bundle 다중 선택 | 체크박스로 2~5개 선택 (2~5 제약 + diff 하이라이트) |
| KPI 비교 차트 | ECharts Bar/Radar 차트 (Makespan, Utilization, Autonomy **3축** — 레이더 그리드 = 3축 삼각) |
| Plugin 조합 비교 | 테이블 (Run Bundle별 Plugin 세트 + KPI) |

---

### 3.2 관제 뷰 (#081/#083/#086 개편)

**서버:** 관제 서버 (REST + WebSocket)
**진입:** 로그인 후 기본 뷰 (운영 > 관제). 솔루션 Running 상태의 라이브에 연결 (BR-CLI-01)

#### 3.2.0 라이브 셀렉터 바

- 뷰 상단 고정. 가동 중 라이브 솔루션을 세그먼트/콤보로 나열(예: `1층 피킹 [Live] · 2층 반송 [Live]`) → 선택 시 해당 **관제 서버 연결**.
- 라이브는 복수 동시 가동 가능 — **배경(CAD) 1개당 단일 라이브 "관제 연결"**(ADR-022). 한 건물 1·2·3층 = 배경 3개 → 라이브 3개 동시.
- 라이브 셀렉터 = **뷰(관제 연결) 축**. 임무 소유는 플릿 전역이며 맵 경계를 넘을 수 있다(크로스맵, ADR-022) — 플릿 전역 작업 큐의 노출 위치는 **#208 Master 결정으로 확정**(IA-Q6 해소): 셀렉터에 '전체' 를 두지 않고 맵은 라이브 하나를 그대로 그린다. 맵을 넘은 임무는 현재 층 목록에 섞지 않고 「중계임무」 별도 항목으로 관리한다. 지을 것은 크로스맵 계약이 서는 TASK-144 와 함께 온다.

> **구현 현황(#109)**: 셀렉터는 **드롭다운 최소형**으로 구현했다. "라이브"의
> 판정은 두 축이 동시에 참일 때다 — 승격 축 `lifecycle = live` **그리고** 실행
> 축 `Running(...)`. 한 축만 보면 승격만 되고 안 도는 솔루션이 관제 대상으로
> 딸려 들어온다. 아무것도 고르지 않으면 첫 항목이 열린다(관제 = 로그인 후 기본
> 뷰, BR-CLI-01). 미구현(후속): 검색 입력 · 복수 라이브 동시 표시 · '전체' 뷰
> (IA-Q6 는 여전히 열려 있다).

#### 3.2.1 실시간 맵

> **구현 현황(#109, TASK-060)**: 맵 캔버스는 편집기와 **같은 `LayoutCanvas`**
> 를 읽기 전용으로 쓴다(§5.4) — 배경 타일·존·경로가 그대로 따라온다. 배경과
> 오버레이의 출처는 **선택된 라이브 솔루션**이다(그 솔루션이 핀한 배경의 최신
> 발행 버전 + 그 솔루션의 오버레이 문서).
>
> **개정(#178, TASK-060 Q4/Q5 잔여 실사)**: #109 이 "미구현(후속)"으로 적었던 **Zone 점유
> 색상 · 선택 로봇의 계획 경로/궤적 · Live Rewind** 은 이후 B11(#119·#122)에서 **전부 구현**됐다
> (문서 드리프트 정정 — `FleetMap`·`LayoutCanvas`·`fleetRewind`·`RewindBar`). **설비 상태 색상**은
> 충전기만 실효다: 클라 렌더러는 5색 범용(`LayoutCanvas`)이나 WS 계약에 `ChargerLive`만 있고
> `DoorLive`/`ElevatorLive` 가 없어 도어·엘리베이터는 상태색 없이 정적 도형뿐 — 설계상 "충전기
> 중심" 이월(서버 계약 후속, 아래 표 「설비 오버레이」 행이 그 미완을 가리킨다).
>
> **개정(#110, 시안 동기화 — 실화면 점검)**: 맵 위 요소 3종을 시안대로 채우고,
> 렌더링 규율 2개를 못 박는다.
>
> | 요소 | 내용 |
> |------|------|
> | 맵 툴바 | 좌상단 세로 — 확대 / 축소 / **화면 맞춤** / 표시 옵션(오버레이 레이어 5종 토글). 검색은 후속(B11 복수 라이브와 함께) |
> | 로봇 팝업 | 로봇 선택 시 마커에 붙어 배터리·구역·연결을 보여 준다. 붙는 방향은 대상이 화면 어디에 있느냐로 **뒤집는다** — 한 방향 고정이면 가장자리(원점·벽면 도킹)의 로봇에서 잘린다. **표시할 위치가 없는 로봇**(측위 전 + 시드 없음, §3.2.1 표시 위치 우선순위)은 마커가 없으므로 팝업이 **현장 중앙**에 서고, 구역 행 대신 **"위치 미상"**을 낸다 — 팝업을 마커에만 매면 시드가 가장 필요한 로봇에게만 초기 위치 지정이 닿지 않는다 |
> | 미니맵 | 좌하단. **배경 타일까지** 깐다(존만 있으면 도면 없는 현장에서 빈 흰 상자). **접기/펼치기 토글**(이월 A6) — 좌하단 고정이라 원점 부근 로봇·팝업과 겹치는데, 어느 자리로 옮겨도 다른 대상과 겹친다. 지도 도구의 표준 관용구대로 사용자가 치울 수 있게 하고 그 선택을 **기억한다**(`probe.minimapCollapsed`). 화살표는 장식(`aria-hidden`)이고 버튼 이름은 글로 준다 |
>
> **규율 1 — 초기 뷰는 현장 전체를 담는다.** 초기 줌 상수는 현장 규모·창 크기에
> 따라 아무 데나 걸린다. `view.fit` 도 답이 아니다: 뷰가 타일 피라미드 계단 위에서만
> 움직이므로 fit 이 계산한 값이 **더 확대된 계단으로 스냅**되어 가장자리가 잘린다.
> 담기는 계단 중 가장 확대된 것을 고르고(`fitResolution`), 뷰 제약 범위에는 여백을
> 둔다. 이게 없던 동안 원점의 로봇은 어떤 줌에서도 화면 밖이었다.
>
> **규율 2 — 배경 도착으로 지도가 재생성되면 레이어 스타일과 피처를 다시 얹는다.**
> extent 가 바뀌면 OL 지도·레이어·소스가 통째로 새 객체가 된다. 스타일/피처를 다시
> 걸지 않으면 존·경로·앵커가 사라지고 로봇은 OL 기본 점으로 퇴화한다(상태색·방향·
> 라벨·선택 링 소실). **증상이 조용해서** — 지도는 그려지고 히트테스트도 통과한다 —
> 캔버스 관련 effect 는 전부 extent 를 물어야 한다.

| 구성 요소 | 설명 | 데이터 소스 |
|----------|------|-----------|
| 맵 캔버스 | OpenLayers 2D 맵(ADR-023), CAD 기반 타일 피라미드 배경 | 배경 버전 타일(ADR-028) + 솔루션 오버레이 |
| 로봇 오버레이 | 로봇 아이콘 (위치, 방향, **로스터 상태 색상**), 선택 시 강조 | WS `FleetUpdate.robots[]` |
| Zone 오버레이 | Zone 폴리곤 (점유 상태 색상 코딩), Zone 라벨 | World Pack + WS `fleet.events` |
| Route 오버레이 | Route Graph 노드/링크 (선택적 표시) | World Pack |
| 설비 오버레이 | 충전기/도어/엘리베이터 아이콘 (상태 색상) | WS `fleet.events` |
| 경로 표시 | 선택 로봇의 계획 경로 (점선) + 이동 궤적 (실선) | WS `fleet.robots.{id}.state` |

**인터랙션:**
- 줌/팬 (마우스 휠, 드래그)
- 로봇 클릭 → 정보 팝업 / 로봇 우클릭 → 컨텍스트 메뉴 ("주행 뷰 열기" 새 창, "링크 복사")
- Zone 클릭 → Zone 정보 (점유 상태, 규칙)
- 설비 클릭 → 설비 상태 (충전기: 사용 중/가용, 도어: 열림/닫힘)
- **Live Rewind**: 시간 슬라이더로 최근 N분 되감기 (ADR-003, Redis XRANGE)

**표시 위치의 우선순위 (#113 A4-b → #114 A4-a).** 마커 위치는
`실측(livePose) ?? 시드(seedPose)` 다. 여기서 **실측은 서버가 `localized: true`
로 보낸 것만**이다 — 측위 전 로봇도 프레임에 좌표를 담아 오지만(VDA5050 은 안
보낼 방법이 없다) 그건 자리표시자이지 위치가 아니고, 대개 **원점**이다. 원점은
맵 위의 실재하는 자리라서, 그대로 승격하면 운영자가 찍어 준 시드가 **아무도 재지
않은 (0,0) 에 영구히 진다**(초기 위치 지정이 화면에서 아무 일도 하지 않는 것처럼
보인다).

| 상태 | 마커 | 팝업 |
|------|------|------|
| 측위됨 | 실측 위치, 정상 색 | 구역 표시 |
| 측위 전 + 시드 있음 | **시드 위치**, 45% 반투명 | 구역 표시 |
| 측위 전 + 시드 없음 | **없음**(그릴 좌표가 없다) | 현장 중앙에 서고 **"위치 미상"** + 초기 위치 지정 액션 |

#### 3.2.2 "운영 현황" 통합 패널 (구 사이드 패널 대체, #081 1a 통합 타임라인)

| 구성 | 설명 | 데이터 소스 |
|------|------|-----------|
| 필터 칩 | **전체 · 주문 · 임무 · 로봇 · 알람** (알람 미읽음 배지) | — |
| 통합 타임라인 | **주문·임무·알람 = 시간축 이벤트 스트림** | WS `fleet.events` / `fleet.alerts` + REST `/api/v1/fleet/missions` |
| 로봇 로스터 | **로봇 = 현재상태 로스터** ("로봇은 이벤트가 아니라 상태") — 로봇 필터 선택 시 타임라인 대신 실시간 목록으로 전환. 세부 상태: 준비/작업중/**충전중**/오류/**오프라인** (충전 = 로봇 필터 흡수, §3 결정) | WS `FleetUpdate.robots[].status` |
| 컨텍스트 통계 행 | 통계 행 = 필터 (선택 칩마다 세부 상태로 재구성) | — |
| 컨트롤 바 | 컨텍스트 액션: **주문 추가 / 임무 추가**(수동 작업 명령의 홈, #084 §7.1 — Dialog: 목적지·로봇·운반물 선택, CLI-FLT-007) / 로봇 등록 / 모두 읽음 + 삭제 | REST |

**로스터 상태 어휘(#109 확정)** — 판정 주체는 **서버**(`wire.rs::roster_status`).
클라는 표시만 한다: 같은 로봇이 맵에서는 초록, 로스터에서는 회색으로 보이는
어긋남이 생기지 않게 판정을 한 곳에 둔다.

| 상태 | 판정 | 비고 |
|------|------|------|
| 오프라인 | health = Offline | **§3.2.2 4종에 더해진 5번째** — 보고가 없는 로봇을 "준비"로 두면 배차 가능처럼 보이고, "오류"로 두면 없는 고장을 만든다 |
| 오류 | health = Critical (Fault/E-Stop) | 충전 중이어도 오류가 먼저 |
| 충전중 | 플릿 관리 충전 사이클(예약·도킹·급전 전부) | 사이클이 띄운 합성 nav task 는 작업으로 세지 않는다 |
| 작업중 | `current_task` 있음 | |
| 준비 | 그 외 | Degraded(저배터리)는 별도 상태가 아니다 — 여전히 배차 가능 |

**배치/이월 결정(#081 §3):**

| 항목 | 결정 |
|------|------|
| 충전(로봇) | 운영현황 > 로봇 > 충전중 상태 필터로 흡수 |
| 충전소 가용성·스케줄 | 후속(고급) defer — 충전소 관점(TASK-104 에너지 정책 산출물) |
| 트래픽 패널 | defer — 기본 사항 완비 후 재판단(TASK-134 정합) |
| KPI (회고형) | 분석 뷰로 (§3.4) |
| KPI (실시간 앰비언트) | 선택 — 미정 (경량 스트립 or 상태바 흡수 or defer) |
| 관제 뷰 설정(톱니바퀴) | **표시 설정만**(색상·범주·필터 프리셋). 관제 서버 설치·등록·연동은 기준정보 > 소프트웨어 소관(#084 §9.3) |

#### 3.2.3 Live Rewind 컨트롤

```
┌────────────────────────────────────────────┐
│  ◀◀  ◀  ▶  ▶▶  │  ──●──────────── LIVE  │
│  -2m -30s    +30s  시간 슬라이더           │
└────────────────────────────────────────────┘
```

| 상태 | WebSocket | 맵 데이터 소스 | 비고 |
|------|-----------|--------------|------|
| **LIVE** | 구독 활성 (`XREAD BLOCK`) | 실시간 스트림 | 기본 상태 |
| **Rewind** | 구독 유지 (백그라운드 버퍼링) | Redis `XRANGE` 응답 → 맵에 과거 상태 재생 | 최신 상태는 Redux에 계속 갱신, 맵은 과거 시점 표시 |
| **LIVE 복귀** | 버퍼 드레인 → 최신 상태 즉시 반영 | Redux 최신 상태 | 재연결 지연 없음 |

---

### 3.3 주행 뷰

**서버:** 주행/시뮬레이션 서버 (WebSocket)
**진입:** 관제 뷰에서 로봇 선택 (BR-CLI-02)

| 구성 요소 | 설명 | 데이터 소스 |
|----------|------|-----------|
| 로봇 상태 패널 | 위치(x,y,θ), 속도, 배터리, 모드, 내부 상태 | WS `robot.{id}.detail` |
| 현재 Task | Task 유형, 진행률, 목적지, 제약 조건 | WS `robot.{id}.detail` |
| 로컬 맵 | LiDAR 스캔 데이터 시각화, 장애물, 계획 경로 | WS `robot.{id}.detail` |
| 수동 제어 | 가상 조이스틱 (방향키/터치), 속도 슬라이더 | WS `robot.{id}.manual` (양방향) |
| **E-Stop 버튼** | 화면 최상위 고정, 빨간색 대형 버튼 (BR-CLI-03) | WS → interrupt(EmergencyStop) |
| 알람 목록 | 로봇 활성 에러/경고, 심각도별 색상 | WS `robot.{id}.detail` |

**E-Stop 설계:**
- 화면 우상단 고정 (스크롤 무관)
- 2단계: 클릭 → 확인 다이얼로그 → 실행 (오조작 방지)
- 실행 후 시각적 피드백 (버튼 색상 변경 + 상태 표시)

---

### 3.4 분석 뷰

**서버:** 관제 서버 (REST)
**진입:** SideNav 운영 > 분석 (관제 뷰에서 딥링크 가능)
**성격:** within-one-solution 회고 (Replay · 이벤트 로그 · 트렌드). across-solutions 비교(벤치마크)는 §3.1.5로 이동(#086 §12).

#### 3.4.1 Replay

| 구성 요소 | 설명 |
|----------|------|
| Run Bundle 선택 | DataGrid (seed, 날짜, Plugin 조합, KPI 요약) |
| 재생 컨트롤 | Play / Pause / Step / Fast-forward (1x/2x/5x/10x) |
| 맵 재생 | 관제 뷰와 동일 맵 컴포넌트, 재생 시점의 로봇 위치/상태 표시 |
| 타임라인 | sim_time 슬라이더, 이벤트 마커 (MissionStarted, TaskFailed 등) |
| KPI 패널 | ECharts 라인 차트 (시간 경과에 따른 KPI 변화) |

#### 3.4.2 (이동) Benchmark 비교 → 솔루션 > 비교

**§3.1.5로 이동**(#086 §12) — 비교는 across-solutions 행위(승격 결정 입력)라 솔루션 섹션 소속.

#### 3.4.3 Event Log 검색

| 구성 요소 | 설명 |
|----------|------|
| 필터 | 이벤트 타입 (멀티 선택), 로봇 ID, 시간 범위 (DateRangePicker) |
| 결과 | DataGrid (sim_time, event_type, robot_id, 요약), 클릭 → 상세 JSON |

#### 3.4.4 트렌드 분석

| 구성 요소 | 설명 |
|----------|------|
| 알람 트렌드 | ECharts 스택 바 차트 (시간대별 알람 빈도, 심각도별) |
| 작업 트렌드 | ECharts 라인 차트 (시간대별 완료/실패 건수) |
| KPI 리포트 | 요약 카드 + 상세 테이블, 파일 저장 (CSV/PDF) / 인쇄 |

---

### 3.5 규칙 뷰 (신규 — 운영 > 규칙, #084 §9.1)

> **지움(#580 Master).** 아래 설계의 상시 주문 규칙은 가상 주문의 `Schedule`(`servers/order-sim/src/lib.rs` · 출발지 · 목적지 · 운반물 · 주기 · 흔들림)로 구현되어 주문 시뮬레이션 화면과 겹친다. 남는 몫 = 규칙을 실행 묶음(Run Bundle)에 고정해 재현하는 것 = 공개 뒤 비교 화면 · 새 시드와 함께(이월 B60). MES 없는 현장의 정기 순회 운반(실제 주문 생성)이 필요해지면 운영 기능으로 새로 등재한다. 아래는 기록.

**서버:** 솔루션 관리 서버 (규칙 = 솔루션 구성물, Run Bundle에 핀 — 트래픽 정책과 동일 취급)
**진입:** SideNav 운영 > 규칙. **솔루션 셀렉터 필수** (관제 라이브 셀렉터와 동형)

상시 규칙(`OrderPattern`) = "조건/시각 → 주문 자동 생성" (cron/스케줄 유비). 실시간 관제와 다른 정신 모드라 분리 — 운영 = 관제(현재) · 규칙(미래·반복 자동화) · 분석(과거)의 시간축 삼분. 일회성 수동 주문/임무는 관제 흡수 유지(§3.2.2 컨트롤 바).

| 구성 요소 | 설명 |
|----------|------|
| 솔루션 셀렉터 | 필수 — 선택한 솔루션(핀 버전)의 규칙 표시 |
| 규칙 목록 | Rule 목록 (출발지/목적지 Zone 선택, 빈도 패턴(Uniform/Random/Peak), 운반물 타입, 우선순위), 시간대별 프로파일 |
| 관측/토글 | 활성/비활성 on-off, 최근 생성 주문 관측 |
| 저작 이중성 | 저작(규칙을 솔루션 레시피로 편집) = 솔루션 상세 정책 탭(Draft)에서도 가능 — 레이아웃의 "솔루션 저작/관제 관측" 이중성과 동형 |

- 라벨 후보(규칙/스케줄/자동화)는 후속 확정(저위험, IA-Q5).

---

## 4. 레이아웃 편집기

솔루션 상세의 핵심 기능(`/solutions/:id/layout`). **레이아웃 = 애그리거트가 아니라 솔루션이 [배경 핀 + 오버레이]를 조립한 합성**(ADR-020) — 편집기는 "빈 캔버스"가 아니라 **핀한 배경(전역 기준정보 마스터, 버전@해시)을 로드한 위에** 솔루션 소유 오버레이(노드·링크·포트/앵커·존·배치)를 편집한다. 배경 임포트(CAD/도면/BIM)는 기준정보 > 배경 화면 소관(§3.1.1). "레이아웃"이라는 단어는 합성이 일어나는 솔루션 상세에만 사용한다(§4 네이밍 결정, design_decisions §4).

### 4.1 편집기 구조

```
┌──────────────────────────────────────────────┐
│  Toolbar (도구 선택, Undo/Redo, 저장, 내보내기)│
├──────┬───────────────────────────────────────┤
│      │                                       │
│Layer │       Canvas (OpenLayers)               │
│Panel │       CAD 배경 + 편집 오버레이          │
│      │                                       │
│      │  ┌────────┐                           │
├──────┤  │Minimap │                           │
│Prop  │  └────────┘                           │
│Panel │                                       │
├──────┴───────────────────────────────────────┤
│  StatusBar (좌표, 줌 레벨, 선택 객체 정보)     │
└──────────────────────────────────────────────┘
```

| 패널 | 설명 |
|------|------|
| Layer Panel | CAD 레이어 목록 (DXF 레이어 자동 인식), Semantic 레이어 (Zone, Equipment, Anchor, RouteGraph), 가시성 토글 |
| Property Panel | 선택된 객체의 속성 편집 (Zone: taxonomy/rules, Equipment: type/properties, RouteLink: direction/speed_limit/cost) |
| Toolbar | 선택, Zone 그리기 (Polygon), Route Node 배치, Route Link 연결, Anchor 배치, Equipment 배치, 기준 좌표계 설정, 측정 |
| Canvas | OpenLayers 위에 편집 오버레이 — 내장 `Draw`/`Modify`/`Snap`(정점·모서리 스냅), 비지리 m CRS (ADR-023) |
| Minimap | 좌하단 축소 미리보기 — 현재 뷰포트 위치 표시, 클릭으로 이동 |

### 4.2 편집 도구

| 도구 | 동작 | 단축키 |
|------|------|--------|
| Select | 클릭 선택, 드래그 이동, 복수 선택 (Shift+클릭) | V |
| Zone Draw | 폴리곤 점 클릭, 더블클릭 완성, Taxonomy 태그 부여 | Z |
| Route Node | 캔버스 클릭 → 노드 생성 | N |
| Route Link | 노드 클릭 → 노드 클릭 → 링크 생성 | L |
| Anchor | 캔버스 클릭 → Anchor 배치, 회전 | A |
| Equipment | 캔버스 클릭 → Equipment 배치, 타입 선택 | E |
| Coordinate | 원점 클릭, 축 방향 지정, 단위 설정 | C |
| Measure | 두 점 클릭 → 거리 표시 | M |
| Delete | 선택 객체 삭제 | Del |
| Undo/Redo | 편집 이력 | Ctrl+Z / Ctrl+Y |

**Undo/Redo 구현 방침:** Command Pattern 기반. 각 편집 동작(Zone 추가, Node 이동, Link 삭제 등)을 `Command` 객체로 캡슐화하고, `execute()` / `undo()` 쌍으로 이력 스택을 관리한다. 상태 스냅샷 방식은 World Pack 전체를 복제하므로 대형 레이아웃에서 메모리 부담이 크다.

| 항목 | 값 |
|------|-----|
| 패턴 | Command Pattern (`execute` / `undo`) |
| 이력 상한 | 100단계 (메모리 제한) |
| 단위 | 사용자 동작 1회 = Command 1건 (드래그 이동은 mouseup 시점에 1건) |

### 4.3 배경 임포트 → 오버레이 편집 흐름 (ADR-020 반영)

```
[기준정보 > 배경 (§3.1.1)]
1. DXF(CAD/도면/BIM) 파일 업로드 → 배경 버전 생성 (발행 후 불변 + 콘텐츠 해시)
2. 서버가 `dxf`(Rust)로 파싱 → 레이어 구조 추출 (ADR-028 — 파싱·렌더·해시 전부 서버. 구 표기 "dxf-rs (WASM)"는 #107 정정)
3. 레이어별 Semantic 매핑:
   - "벽" 레이어 → Geometry (structures)
   - "설비" 레이어 → Semantic (equipments)
   - "작업 영역" 레이어 → Semantic (zones)
4. 기준 좌표계(CRS) 설정 (원점, 축, 단위) → 파생 타일 생성

[솔루션 상세 > 레이아웃 편집기]
5. 솔루션이 핀한 배경 버전@해시 로드 → Canvas에 렌더링
6. 오버레이 편집 (Zone 추가, Route Node/Link, Anchor, Equipment 배치)
7. 저장 → REST API → 솔루션 오버레이 갱신 (Run Bundle 핀 매니페스트에 반영)

[배경 새 버전 발행 시]
8. 자동 전파 없음 — 솔루션 상세에서 명시적 "배경 업데이트"(재핀) → Layout Integrity 재검증 → 게이트 → 스위칭
```

---

## 5. 맵 렌더링

### 5.1 기술 구성

| 계층 | 기술 | 역할 |
|------|------|------|
| 배경 타일 | OpenLayers `TileLayer` + 커스텀 `TileGrid` | CAD 기반 타일 피라미드 렌더링 (WebGL) |
| 벡터 오버레이 | OpenLayers `VectorLayer` | Zone 폴리곤, Route Graph, 설비 아이콘 |
| 로봇 오버레이 | OpenLayers `WebGLPoints` 레이어 | 로봇 아이콘 (위치/방향/상태), 경로 표시 |
| 편집 오버레이 | OpenLayers 내장 `Draw`/`Modify`/`Snap` (외부 플러그인 불요) | 레이아웃 편집기 도구 |

### 5.2 타일 피라미드

```
CAD(DXF) → 서버사이드 타일 생성
         → /{z}/{x}/{y}.png (줌 레벨별)
         → OpenLayers TileLayer(커스텀 TileGrid, z0~z9)로 로딩
```

| 항목 | 값 |
|------|-----|
| 타일 크기 | 256px × 256px |
| 줌 레벨 | **z0~z9** — z0 = 현장 전체가 타일 1장, 레벨마다 해상도 절반 (ADR-023, 구현 `client/src/features/layout/mapProjection.ts`). 편집기 뷰의 줌 계단도 같은 해상도 배열에서 파생시켜 타일과 어긋나지 않게 한다 |
| 생성 시점 | 배경(Map) 버전 발행 시 사전 렌더링 — 구 표기 "World Pack 생성 시"는 ADR-020 이전 어휘다(Run Bundle 은 핀 매니페스트이지 타일 생성 단위가 아니다) |
| 캐시 | 브라우저 Cache API (PWA) |

### 5.3 실시간 업데이트

```
WebSocket fleet.robots.positions (초당 3~10)
  → Redux fleet slice 갱신
  → React 컴포넌트 → OpenLayers VectorSource 갱신
  → 맵 위 로봇 위치 갱신 (requestAnimationFrame 기반 보간)
```

300대 로봇 위치를 매 프레임 갱신하되, GeoJSON FeatureCollection 단일 업데이트로 처리하여 DOM 조작을 최소화한다.

### 5.4 맵 컴포넌트 — 편집기·관제 공용 (#109 개정)

**구 설계(엔진 교체용 `MapRenderer` 추상화)는 폐지한다.** ADR-023 이 렌더링
엔진을 OpenLayers 단일로 확정하면서 "구현체를 갈아끼운다"는 전제가 사라졌고,
Slice 0 의 임시 2D 캔버스(`CanvasRenderer`)는 배경 타일·오버레이를 그리지
못해 관제 상세를 받칠 수 없었다.

대신 **편집기와 관제가 같은 컴포넌트를 쓴다**: `features/layout/LayoutCanvas`
(OpenLayers)가 배경 타일 피라미드(ADR-028)·존·경로·앵커·설비를 그리고, 관제는
거기에 **로봇 마커 레이어**를 얹은 읽기 전용 모드로 연다.

| 관심사 | 소유 |
|--------|------|
| 좌표계·타일 그리드·미니맵·줌 계단 | `LayoutCanvas` (양쪽 공용) |
| 배경 타일 소스 | `backgroundTiles` prop — 발행된 배경 버전(ADR-028) |
| 오버레이(존·노드·링크·앵커·설비) | `doc` prop — 솔루션 오버레이 문서 |
| 실시간 로봇 마커 | `robots` prop — 관제만 전달(편집기는 `undefined`) |
| 편집 상호작용(Draw/Modify/Snap) | `readOnly` 로 차단 |

3D(Three.js) 확장은 **필요해질 때 별도 컴포넌트로** 다룬다 — 쓰이지 않는
추상화를 미리 유지하는 비용이 교체 비용보다 컸다(KB YAGNI 예외 판정과 동일 축).

---

## 6. WASM 모듈

### 6.1 클라이언트에서 사용하는 WASM 크레이트

| 크레이트 | 용도 | 콘솔이 지금 부르는 것 | 바인딩만 있는 것 |
|---------|------|---------|---------|
| `probe-world` (`probe-math` · `probe-motion` 을 함께 묶음) | 링크 곡선 · 주행 한계 · 지도 질의 | 곡선 여덟(`curvePolyline` · `curveFacts` · `curveHeadings` 등 · 편집기와 관제 지도) · `driveLimits`(주행 제한값 미리보기) · `kernelIdentity`(시험) | `WasmWorldModel`(구역 · 설비 · 최단 경로 · 통행 가능) · `WasmWorldPack`(해시 · 읽기) |
| `probe-event` | 이벤트 기록과 실행 묶음 읽기 | 없음 — 관제의 타임라인은 서버가 펼친 꼴(OpenAPI 생성 타입)로 받는다. 처음 쓰는 화면 = 실행 묶음 재생(§3.4.1 · TASK-062) | `WasmEventLog`(기간 · 종류로 고르기) · `parseRunBundle` |

**같은 판정 = 같은 시뮬레이션(ADR-112)** — 콘솔과 서버가 같은 검출 · 평가 코드를 쓰게 하려고 WASM 으로 공유한다 · 콘솔에서 같은 판정을 따로 구현하지 않는다 · 콘솔이 아직 부르지 않는 바인딩도 설계의 일부.

### 6.2 WASM 빌드 및 로딩

```
core/probe-world/ → npm run gen:wasm → client/src/wasm/probe-world/ (커밋함 · 소스 해시를 vitest 가 대조)
core/probe-event/ → CI 가 빌드만 함 — 콘솔이 쓰기 시작할 때 client/src/wasm/probe-event/ 를 만든다
```

| 항목 | 값 |
|------|-----|
| 빌드 타겟 | `wasm32-unknown-unknown` |
| 로딩 | 비동기 (`await init()`) |
| 크기 최적화 | `wasm-opt -Oz`, gzip 압축 |
| I/O 분리 | `#[cfg(target_arch = "wasm32")]`로 파일/네트워크 의존 제거 |

---

## 7. 공통 컴포넌트

### 7.1 권한 (RBAC)

> **역할은 4단계 포함관계다** (Master #142 — *"단순하고 쉬운 권한관계를 유지하고 싶어서"*):
> **Developer ⊃ Administrator ⊃ Manager ⊃ Operator.** 상위는 하위의 권한을 전부 가진다.
> 그래서 모든 규칙은 **최소 등급 하나**로 적히고 예외 어휘가 없다 —
> **「dev/admin」 = admin 급 이상** · **「dev」 = Developer 전용**(Administrator 도 불가).

| 역할 | 기준정보/솔루션 섹션 | 관제 뷰 | 주행 뷰 | 규칙 뷰 | 분석 뷰 |
|------|-------------|---------|---------|---------|---------|
| Developer | 전체 접근 (+ **패키지 등록은 이 등급만**) | 전체 접근 | 전체 접근 | 전체 접근 | 전체 접근 |
| Administrator | 전체 접근 | 전체 접근 | 전체 접근 | 전체 접근 | 전체 접근 |
| Manager | 조회 + 솔루션 운영(생성·복사·시작/정지) | 전체 접근 | 전체 접근 | 조회 + 활성/비활성 | 전체 접근 |
| Operator | 조회만 (설정 변경 불가) | 조회 + 수동 주문/임무 | 조회 + 수동 제어 | 조회만 | 조회만 |

**권한별 최소 등급** — 클라 `rbac.ts` `MINIMUM_ROLE` · 서버 `auth.rs` `MIN_*` 와 1:1.

| 최소 등급 | 권한 |
|---|---|
| Operator | 전 뷰 `*:read` · `fleet:manualTask` · `robot:manualControl` |
| Manager | `solution:operate` (start/stop · sync-fleet) |
| **Administrator** | `solution:write` · `users:manage` · **`solution:promote`** · `simulation:read` · 호스트 설치/업데이트/회수 |
| **Developer** | **패키지·릴리즈 등록·삭제** (Administrator 가 못 하는 유일한 행위) |

⚠ **#142 정정 2건.**
① 위 표의 Manager 행에 있던 **「승격 승인」을 뺐다** — 승격은 #092 Master 결정으로
Administrator 등급이고, 서버·클라 구현도 그렇다. 이 문서만 Manager 에게 주고 있었다.
② *"승격은 Administrator 전용"* 을 **「Developer 는 못 한다」로 읽던 오독**을 바로잡았다 —
포함관계에서 그 말은 **Administrator 등급 이상**이다. 서버 `require_administrator` 와
클라 `rbac.ts` 가 그 오독대로 서 있었고(클라는 `administrator ⊃ developer` 였다),
#142 에서 함께 고쳤다.

- 사용자 관리 쓰기 = Administrator 등급 이상(서버 `require_user_admin`, TASK-136). 노드별 상세 가시성/권한 키 = [ia_map.md](ia_map.md) §4.

```typescript
// 권한 체크 Hook
function usePermission(action: string): boolean;
function ProtectedRoute({ requiredRole, children }): JSX.Element;
```

### 7.2 다국어 (i18n)

| 항목 | 값 |
|------|-----|
| 지원 언어 | 한국어 (ko), 영어 (en), 중국어 (zh) |
| 첫 언어 | 로그인 앞 = 이 브라우저에서 고른 언어 → 브라우저 언어 → 영어 · 로그인 뒤 = 계정의 언어, 없으면 보던 언어(TASK-275) |
| namespace | `common`, `solution`, `fleet`, `robot`, `analysis`, `layout` |
| 전환 | AppBar 와 로그인 · 계정 신청 화면의 언어 선택기 → `i18n.changeLanguage()` + MUI locale 동시 전환 |

```
client/src/locales/
  ko/
    common.json
    solution.json
    fleet.json
    robot.json
    analysis.json
    layout.json
  en/
    ...
  zh/
    ...
```

### 7.3 알림/토스트

| 유형 | 컴포넌트 | 자동 닫힘 |
|------|---------|----------|
| 성공 | MUI Snackbar (green) | 3초 |
| 경고 | MUI Snackbar (orange) | 5초 |
| 에러 | MUI Snackbar (red) | 수동 닫기 |
| 알람 (관제) | 알림 패널 + 배지 | 확인 처리까지 유지 |

### 7.4 테이블/폼 패턴

| 패턴 | 구현 |
|------|------|
| 서버사이드 페이지네이션 | DataGrid(단순 CRUD) 또는 Tanstack Table(복합) → REST `?page=0&page_size=20`, 응답 = `{ items, page, page_size, total }` 봉투 |
| 정렬 | 컨트롤드 sort model → REST `?sort=field:asc` (서버 화이트리스트 검증 — 미허용 필드 400) |
| 필터 | MUI TextField/Select → REST `?filter[field]=value` (exact/ILIKE, 화이트리스트) |
| 폼 유효성 | react-hook-form + zod 스키마 (`CrudFormDialog` 프레임) |
| Optimistic Locking | `If-Match` / `ETag`(`updated_at` 유래) — 불일치 시 412 → 폼 conflict 배너 + 재로드 |
| 계약 SSOT | **스키마 우선(#087)**: 서버 Rust DTO(utoipa `ToSchema`) → `servers/solution/openapi.json` → `npm run gen:api` → `client/src/api/generated.ts` (G1류 드리프트 방지) |
| 공통 훅 | `useCrudResource` — list 상태(페이징·정렬·필터) + CRUD + 낙관 잠금 + 토스트 |

---

## 8. 반응형 / PWA

### 8.1 반응형 대응

| 화면 크기 | 대상 | 레이아웃 변경 |
|----------|------|-------------|
| ≥1280px | PC (주력) | 풀 레이아웃 (SideNav + Main) |
| 768~1279px | 태블릿 | SideNav 접힘(Drawer), Main 풀 너비 |
| <768px | 모바일 | 주행 뷰(수동 제어/E-Stop)만 지원, 나머지 미지원 |

**모바일 주행 뷰 진입 경로:**

주행 뷰 URL(`/fleet/:solutionId/robot/:robotId`)이 자체 반응형이므로, 별도 QR/딥링크 기능 없이도 다양한 경로로 진입 가능하다.

| 진입 경로 | 설명 |
|----------|------|
| PC 관제 뷰 컨텍스트 메뉴 → "링크 복사" → 모바일 전송 | 가장 일반적 |
| 현장 태블릿 PWA 즐겨찾기 | 담당 로봇 URL을 미리 등록 |
| 브라우저 탭 동기화 (Chrome/Edge) | PC에서 열린 주행 뷰 탭이 모바일에 자동 노출 |
| 알림 푸시 → 링크 클릭 (향후 확장) | 장애/알람 발생 시 해당 로봇 주행 뷰 직접 진입 |

### 8.2 PWA 설정

| 항목 | 값 |
|------|-----|
| 플러그인 | vite-plugin-pwa |
| 설치 | PC: Chrome/Edge "앱으로 설치", 태블릿: 홈 화면 추가 |
| 오프라인 | 정적 자산 캐시 (App Shell), API는 온라인 필수 |
| 업데이트 | SW 업데이트 감지 → 사용자에게 새로고침 안내 |

---

## 9. 가정 (Assumptions)

| ID | 가정 | 영향 |
|----|------|------|
| ASM-UI-001 | MUI DataGrid 무료 버전 + Tanstack Table 조합으로 CRUD 테이블 커버 가능 | 유료 DataGrid Pro 불필요 |
| ASM-UI-002 | dxf-rs (WASM)가 DXF 2000~2018 파일을 안정적으로 파싱한다 | Build Phase 초기 검증 필요, fallback: dxf-parser |
| ASM-UI-003 | OpenLayers로 300대 로봇 위치를 초당 10회 갱신해도 60fps 유지 가능 | GeoJSON batch 업데이트 + requestAnimationFrame 보간 |
| ASM-UI-004 | Redux Toolkit의 createListenerMiddleware로 WebSocket 이벤트 처리가 충분 | 배치 메시지(초당 3~10회) 기준 |

---

## 10. 미확정 사항 (Open Questions)

| ID | 항목 | 질문 | 상태 |
|----|------|------|------|
| OQ-UI-001 | 타일 피라미드 생성 | ~~서버사이드 (Python/Rust CLI) vs 클라이언트 WASM 렌더링~~ → **ADR-028 이 해소** — 파싱·타일 렌더·해시 산출 전부 **서버사이드 Rust**(`dxf` + `tiny-skia`). 클라 WASM 기각(해시 산출 주체 단일화 = ADR-020 콘텐츠 주소화 전제) | **Closed (#107)** |
| OQ-UI-002 | 레이아웃 편집기 draw 구현 | ~~MapLibre draw plugin vs 커스텀 Canvas 구현~~ → **ADR-023(OpenLayers) 이 해소** — 내장 `Draw`/`Modify`/`Snap` 사용(외부 플러그인·커스텀 Canvas 모두 불요), TASK-059 §A 에서 실증 | **Closed (#099)** |
| OQ-UI-003 | 모바일 주행 뷰 | 모바일 브라우저에서 수동 제어(조이스틱) UX 최적화 수준 | Deferred |
| OQ-UI-004 | DWG 지원 | Rust DWG 파서 실현 가능성 (현재 라이브러리 1개, 성숙도 낮음) | Deferred |

---

## 11. 관련 근거 / 출처 (Evidence & Sources)

| ID | 근거 | 출처 문서 | 비고 |
|----|------|----------|------|
| SRC-001 | 4개 뷰 구조, 뷰 전환 흐름 | INT-005, functional_spec.md S-CLI-01~03 | |
| SRC-002 | 레이아웃 편집기 요구사항 | requirement_spec.md CLI-LAY-001~009 | |
| SRC-003 | 관제 뷰 요구사항 | requirement_spec.md CLI-FLT-001~010 | |
| SRC-004 | 주행 뷰 요구사항 | requirement_spec.md CLI-ROB-001~007 | |
| SRC-005 | 분석 뷰 요구사항 | requirement_spec.md CLI-ANA-001~009 | |
| SRC-006 | REST/WebSocket 채널 명세 | interface_contract.md §5, §6 | |
| SRC-007 | Live Rewind (Redis XRANGE) | ADR-003 | |
| SRC-008 | WASM 공유 크레이트 | domain_model.md §6 | probe-world, probe-event |
| SRC-009 | 미확정 라이브러리 후보 | tech_stack.md 프론트엔드 섹션 | 본 문서에서 확정 |
| SRC-011 | IA 3섹션·관제 개편·기준정보 패턴·비교/배포/조직 결정 (#081~#086) | design_decisions_solution_client.md §1~13 | v2.0 개정 원천 (TASK-141) |
| SRC-012 | 핀 통일 레이아웃 모델 (배경 마스터 + 솔루션 오버레이 + Run Bundle) | ADR-020 (개정 #084) | §3.1.2, §4 |
| SRC-013 | 작업 명령 도메인 (Order/Mission/Task 3-tier, JobTemplate, 작업지시서=기준정보) | ADR-021 | §3.1.1, §3.2.2 |
| SRC-014 | 크로스맵 임무 / 라이브 = 관제 연결 축 | ADR-022 | §3.2.0 |
| SRC-015 | 1차 뎁스 시안 16페이지 (Claude Design "프로브") | 세션 로그 #086 | 시안 리뷰 클린 |
