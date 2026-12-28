# TASK-178 — 솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C · ADR-062 / ADR-066)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#199)** — S0(① #195 · ② ③ #194) · S1(#199 · 솔루션 한 페이지) · S2(#199 · 편집기 오버레이 정리). 후속 후보 = 「정책」 칸(B60) · 노드 타입 칩(계약 없음) · 여러 포트 한 번에 잇기(선택 모델) · 링크 통행 칩(계약은 셋) — §S1 · S2 재범위 「이번에 짓지 않는 것」. Planned #189 · 디자인 C 회신 반입 2026-09-06 |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) · MS-005 (Fleet) |
| Intent | INT-004 · INT-005 |
| 선행 | ADR-067(월드팩 = 승격 산출물 · #189) · 시안 = `design/SolutionListView.dc.html` · `SolutionDetailFrame.dc.html`(embedded) · `LayoutEditor.dc.html` · `icon-map.md` §4 (C 회신 #189) · ADR-066(셀 배열 → 포트 자동 생성) · TASK-174 ①~⑤ Done |
| 흡수 | TASK-174 ⓕ(설비 카드 오버라이드 축소) · 이월 「레이아웃 편집기 개편 특별세션」(Master #179) · TASK-060 잔여 중 솔루션 상세 쪽 |
| 유래 | `design/design-context.md` §🎨 2차 마스터 수정 C + §✅ 시안 반영 (2026-09-06) + §📥 수신 #189 + 🧭 마스터 요청(흰 바탕) |

> **#199** — #195 이후 #196~#198 이 같은 화면을 먼저 건드렸다(ADR-071 게이트 탭 · TASK-180 S13 실행 모드 · TASK-182/183 포트 절 · TASK-179 S2 꺼짐 도형). 목표의 절반이 이미 섰거나 은퇴했고, 남은 것은 §S1 · S2 재범위가 든다.
>
> **#195** — 시안 회신 전부 반입(#194 포트 = 개체 소유 · 3차 C 솔루션 1페이지 + 편집기 규약/포트 절). S0 ① 착수 가능 · S2 편집기 시안 = `LayoutEditor.dc.html`(#195 판). 계약 답 = `design/design-context.md` §🎨 #194 📥 · §🎨 3차 C 📥.

---

## 목표 (#199 기준)

- **솔루션 한 페이지**: 좌 목록 452(이름 + 상태 칩 + 「업데이트 가능」 · 조직 · 배경 @ vN · 로봇 n대 · 행 「복제」) + 우 상세(임베드) = **남은 것**.
  이미 선 것 — 브레드크럼(앱셸 공통 · D7) · 탭 한 층 다섯(구성 · 로봇 배정 · 정책 · 게이트 · 이력 — ADR-071) · 「연동 참조표 내보내기」(xlsx · csv · json — S0 ③ · 초안도 D9) · 탭 본문 흰 바탕.
- **레이아웃 편집기**: 「배치 · 오버레이」 세그먼트(배치가 첫 탭 · 미배치 개체 → 고르고 맵 클릭) · 툴바 **이동 잠금**(열 때 잠김 · 로컬 상태) · 다섯 객체 「사용」 · 위치 입력 · 포트 카드 순서 = **남은 것**.
  이미 선 것 — 오버레이 머리 = 이름 + 「기준정보」 링크 · 포트 「사용」 토글 · 개체 포트 행 목록(별칭 · 접점). **은퇴** — 규약 콤보 · 타임아웃 오버라이드 전 단계 표 · 포트 방향 · 오프셋 편집(개체가 소유 — ADR-063 A1 · ADR-066 A4 · 편집기 오버레이 정리 7차 지시).

## 서버 실사 (#189)

| 항목 | 지금 | 이 TASK 에서 |
|---|---|---|
| 연동 참조표 | 없음 | `GET /solutions/{id}/reference-sheet?format=xlsx\|csv\|json` · 라이브만(그 외 409) · 구역·노드 / 설비 / 포트(키 · 방향 · 별칭) / 운반물 타입 / 작업양식 자리 스키마 |
| ~~배치 시 포트 자동 생성~~ **#194 폐기** → 포트 = 설비 개체 소유(S0 ①) | 설비 타입 `ports: CellArray` 는 있음(0047) · 오버레이 배치에서 포트를 만들지 않음 | ~~배치 생성 시 셀마다~~ `Port{id = <설비 배치 id>-<cell.id>, label = cell.label, direction 기본}` 생성(ADR-066) · 타입 교체 시 규칙 = 설계 메모 |
| 포트 별칭 | probe-world `Port.label: Option<String>` 있음 | 편집기 포트 표 별칭 열이 읽고 편집 |
| 이동 잠금 | 없음(라이프사이클 잠금만) | 편집기 로컬 상태 · 열 때 잠김 · 저장 없음 |
| 월드팩 | 생성 계약 필수 입력(`world_pack_hash`) · UI 생산자 없음(API/시드만) · 게이트 (a) = 팩∈배경 | **ADR-067**: 승격 산출물 — 생성은 배경 + 버전 · promote 가 자동 생성 · 게이트 (a) = 조립 dry-run · 화면/시안에서 칸 제거 |

## 슬라이스

| # | 내용 | 상태 |
|---|---|---|
| S0 | 서버 — **② ✅ ADR-067 월드팩 = 승격 산출물(#194 7afc6376)**: 0054 NULL 허용 · 생성/재핀 계약에서 `world_pack_hash` 제거(키가 오면 422) · 복제 NULL · promote 게이트 (a) = `world_ir::assemble` dry-run → tx 안 `world_packs::store` → 해시 기록 · `POST …/world-packs` test-support 전용 · 시드/스위트/클라 최소 정합 · **③ ✅ 연동 참조표(#194 a3b2f6d3)**: `GET /solutions/{id}/reference-sheet?format=json\|csv\|xlsx` · 라이브만 409 · 절 6 · csv 한 파일(BOM · CRLF) · xlsx 시트 7(`rust_xlsxwriter`) · openapi · **① ✅ 포트 = 개체 소유 + 오버레이 다섯 `enabled` + 접점 노드 선택(#195 — §S0 ① 결과)** | **Done (#195)** |
| S1 | 솔루션 한 페이지 — **S1-a** 서버 파생 칸 셋(0065 뷰 · `SolutionRow` · `e26c240d`) · **S1-b** `MasterDetailLayout`(좌 452 · 선택 = URL · 라우트 둘이 한 화면) · **S1-c** 상세 = 오른쪽 칸(뒤로 가기 제거 · `onChanged` · 테두리 한 겹) · **S1-d** 로케일 셋 · vitest 4 · e2e `solutions` 정합(행 한 줄 · 「업데이트 가능」 · URL 선택). 행 액션 = 복사 · 삭제 한 칸(낱말 「복사」로 통일 — 시안 「복제」). ~~탭 5 · 내보내기 · 흰 바탕~~ = #195~#198 에 섰다 | **Done (#199)** |
| S2 | 편집기 — **S2-a** 「배치 · 오버레이」 세그먼트(배치 = 열 때 첫 칸 · 놓는 순서 = 고르기 → 도면 · Esc = 내려놓기) · **S2-b** 이동 잠금(열 때 잠김 · 캔버스 `moveLocked` = 노드 · 설비 `Modify` 미부착 · 영역 꼭짓점은 그대로) · **S2-c** 「사용」 넷(`UseRow` 한 조각 · 포트와 같은 모양) · **S2-d** 설비 위치 X · Y · 각도 입력(`MeterField` — 초안 + Enter/blur 한 번 반영) · 포트 칩 둘 · **S2-e** 노드 위치 입력 · **S2-f** 포트 카드 순서(이름 · 사용 → 읽기 → 접점 → 끝줄 · 개체 포트 「단」 행 걷음) · **S2-g** e2e(새 테스트 = 이동 잠금 양성/음성 대조 · 「사용」 · 위치 입력 / 설비 놓기 두 spec 을 새 순서로). ~~규약 콤보 · 오버라이드 전 단계 표(TASK-174 ⓕ)~~ = 은퇴(ADR-063 A1 · 7차 지시) · ~~포트 표 별칭 열 · 포트 「사용」 토글~~ = TASK-182 S5 · TASK-183. 〔실측이 잡은 것〕 MUI 7 `Switch` 의 입력 슬롯 병합 — `inputProps` 는 이름을, `slotProps.input` 은 role 을 잃는다 → 둘을 함께 적는다(관제 `OverrideSwitch` 동반 수정) · 놓는 클릭의 늦은 `singleclick` 이 방금 놓은 설비를 다시 고른다(제품 무해 · 테스트 대기) | **Done (#199)** |

## S1 · S2 재범위 (#199 실사)

> #195 이후 #196~#198 이 같은 화면을 먼저 건드렸다(TASK-180 S13 실행 모드 · ADR-071 게이트 탭 · TASK-182/183 포트 절 · TASK-179 S2 꺼짐 도형).
> 그래서 표의 S1 · S2 를 그대로 짓지 않고, 지금 코드와 편집기 오버레이 정리 1~7차 지시(`design-context.md` §🧭)를 대조해 **남은 것만** 남긴다.

### 이미 된 것 (지을 것 없음)

| 표에 적힌 것 | 지금 | 누가 |
|---|---|---|
| 상세 탭 다섯 · 게이트 탭 | 구성 · 로봇 배정 · 정책 · 게이트 · 이력 | ADR-071 (#198) |
| 연동 참조표 내보내기(xlsx · csv · json) | 머리 버튼 + 형식 메뉴 | S0 ③ · #195 D9 |
| 탭 본문 흰 바탕 | `Paper` 안 | — |
| 규약 콤보 · 타임아웃 오버라이드 전 단계 표 | **편집기에서 은퇴** — 규약은 개체 포트 소유 | ADR-063 A1 · 7차 지시 |
| 포트 표 별칭 열 · 포트 「사용」 토글 | 개체 포트 행 목록 · 포트 카드 스위치 | TASK-182 S5 · TASK-183 |
| 꺼짐 도형(회색 · 점선 · 라벨) | 편집기와 관제가 한 캔버스 | TASK-179 S2 |

### 구조

```mermaid
flowchart LR
  subgraph route["라우트 (둘 다 한 화면)"]
    R1["/solutions"]
    R2["/solutions/:id"]
  end
  subgraph page["SolutionsView = MasterDetailLayout"]
    L["좌 452 목록\n행 두 줄: 이름 + 상태 칩 + 「업데이트 가능」\n조직 · 배경 이름 @ vN · 로봇 n대\n행 액션: 복제 · 삭제"]
    D["우 SolutionDetailView embedded\n(뒤로 가기 없음 · id 는 URL)"]
  end
  subgraph server["servers/solution"]
    V["뷰 solution_rows (0065)\n+ map_name · map_version_no · map_latest_version_no"]
  end
  R1 --> page
  R2 --> page
  L -- "행 클릭 = navigate(/solutions/:id)" --> D
  D -- "저장 · 전이 · 복제 후 onChanged" --> L
  L -. "GET /solutions (목록)" .-> V
```

```mermaid
flowchart TB
  subgraph editor["LayoutEditorView 오른쪽 패널 (S2)"]
    SEG["세그먼트: 배치 | 오버레이 (정책 = B60 · 제외)"]
    P["배치 탭(열 때 기본)\n미배치 개체 목록 → 고르고 → 맵 클릭\n이동 잠금 안내 · ＋ 기준정보에서 등록"]
    O["오버레이 탭 = 선택 요소 속성\n다섯 객체 모두 「사용」 맨 위"]
  end
  TB["툴바: 이동 잠금 (열 때 잠김 · 로컬)"] -- "잠김이면 onMove 거절" --> CAN["LayoutCanvas"]
  SEG --> P
  SEG --> O
  CAN -- "객체 선택" --> O
```

### S1 — 솔루션 한 페이지 (남은 것)

| # | 무엇 | 비고 |
|---|---|---|
| S1-a | **서버 파생 칸 셋** — 목록 행이 `map_name` · `map_version_no` · `map_latest_version_no` 를 싣는다 | 마이그레이션 0065 뷰 · openapi · `generated.ts` · 목록 계약 테스트. 「업데이트 가능」 = 핀 버전 번호 < 그 배경의 최신 번호(화면 판정) |
| S1-b | **`SolutionsView` → `MasterDetailLayout`** — 좌 452 행 두 줄 + 필터(상태 칩 넷 · 조직 · 이름) · 우 임베드 상세 | 라우트 `solutions/:id` 도 이 화면. **선택의 정본 = URL**(참조표 · 로봇 개체 링크 · 복제 이동이 그대로 산다) |
| S1-c | **`SolutionDetailView` `embedded`** — 뒤로 가기 버튼 없음 · 상세 안 변경이 목록을 새로 읽는다 | 복제는 행 액션과 머리 버튼 둘 다(행 = 시안, 머리 = 기존) |
| S1-d | 로케일 ko · en · zh · e2e `solutions.spec.ts` 정합 + 브라우저 실측 | |

**시안과 갈리는 곳** — 행 액션에 **삭제 아이콘을 남긴다**(시안은 「복제」 하나). 초안 삭제의 입구가 사라지고, 다른 마스터 화면 열 곳이 전부 같은 행 액션 관용구를 쓴다(#198 Master: 계약 · 기존 관용구 우선).

### S2 — 편집기 오버레이 정리 (남은 것)

| # | 무엇 | 근거 |
|---|---|---|
| S2-a | 오른쪽 패널 **세그먼트 「배치 · 오버레이」** · 배치가 첫 탭 · 설비 도구의 개체 고르기를 배치 탭으로 옮기고 순서를 **고르기 → 맵 클릭**으로 뒤집는다 | C 판단 A · 목표 표 |
| S2-b | 툴바 **이동 잠금** — 열 때 잠김 · 로컬 상태 · 잠김이면 드래그 이동을 캔버스가 거절(놓기는 된다) | C 판단 D · 구현 답 |
| S2-c | **「사용」 스위치 넷**(영역 · 노드 · 링크 · 설비) — 포트와 같은 조각 · 카드 맨 위 · 켜짐 = 토글만 · 꺼짐 = 「사용 안 함」 글자 | S0 ① 이월 · 1차 · 3차 지시 |
| S2-d | 설비 카드 — 위치 X(m) · 위치 Y(m) · 각도 θ(°) **칸마다 한 줄 입력**(지금 X · Y 는 읽기) · 포트 행 목록에 칩 둘 「전체 · 접점 없음」 | 3차 · 7차 지시 |
| S2-e | 노드 카드 — 위치 X · Y 입력(m) | 7차 지시 |
| S2-f | 포트 카드 순서 — 이름 머리 · 「사용」 → 읽기(소유 설비 · 방향 · 오프셋 · 규약 · 통신 ID) → 접점 노드 → 끝줄 「… 는 개체가 듭니다 · 기준정보」. 개체 포트의 「단」 행은 걷는다(키 `A1-L2` 가 든다) | 6차 · 7차 지시 |
| S2-g | e2e `layout-editor.spec.ts`(세그먼트 · 잠금이 드래그를 막음 · 「사용」 넷 · 위치 입력) + 브라우저 실측 | |

**이번에 짓지 않는 것 (근거)**

- **「정책」 탭** — 시안도 「계약 준비 중」 자리표시자이고, 규칙 축은 B60(비교 · 배포 · 관제 규칙 일괄 재검토)에 묶였다.
- **노드 타입 칩(정차 · 작업)** — probe-world `RouteNode` 에 대응 계약이 없다(`constraints` 는 자유 문자열 · `service_point` 는 다른 축). 계약 없는 칸을 추론해 세우지 않는다(`design-protocol.md` §6).
- **여러 포트 한 번에 같은 노드로 잇기** — 편집기 선택 모델이 단일 선택이다. 다중 선택은 선택 모델 · 명령 · 되돌리기를 함께 바꾸는 별도 조각이라 후속으로 둔다.
- **링크 통행 칩 둘** — 시안은 양방향 · 단방향 둘이지만 계약은 셋(`Forward` · `Backward` · `Bidirectional`)이다. 둘로 접으면 역방향 링크를 그릴 수 없다 → 지금 콤보를 유지한다.

### 순서 · 게이트

S1-a(서버 · 커밋 1) → S1-b~d(클라 · 커밋 2) → S2-a · b(패널 · 잠금 · 커밋 3) → S2-c~g(카드 · 커밋 4) → 로컬 게이트 = fmt · clippy · solution 스위트 · tsc · eslint · vitest · e2e 전체 → 브라우저 실측 → 세션 끝 푸시 1회 `[skip ci]`(9/21 규칙 · 크로스 OS 위험 없음 = 뷰 하나).

## 디자인 C 회신 (#189 반입)

- 판단 A = 선택 → 맵 클릭(드래그 배치 없음 · 드래그는 「이동」) · B = 좁으면 열 접기 · C = 「기본값」 행마다(「모두 기본값」 없음) · D = 잠금은 이동만.
- 구현 답 = 이동 잠금은 열 때마다 잠김(기억 없음 · 추가 표시 불필요) · 복원 설명 = 사람 한 줄 · 연동 참조표 엔드포인트 = S0 · `Port.label` 있음 + 자동 생성 시 복사.
- **#190 정정(Master 판정 9)** — #189 「배치 포트 ＋/－ 유지」 답은 뒤집혔다: 포트 집합은 타입 셀 배열이 소유하고 편집기는 **끄고 켠다**(`Port.enabled`). 「지운 포트 되살리기」 청함 철회 · 새 시안 요청 = design-context §🎨 셀 · 포트 사용 여부 → **#191 시안 수신**(`LayoutEditor` · `icon-map` §13): ＋/－ 걷음 · 행마다 「사용」 스위치 · Del = 사용 안 함 토글 · 여러 포트 「선택 사용 안 함/사용」 · 포트 속성 「사용」 · 매트릭스 비활성 「✕」 · 변경 목록 「포트 {id} · 사용 안 함」 · 포트 절 사유 한 줄 · 빈 상태 문구. 월드팩 칸 제거 시안(`SolutionListView` · `SolutionDetailFrame`)도 #191 수신 — S1 몫 + 재핀 다이얼로그 「고른 버전 = 발행자 · 출처」.
- 검수 프롭 `SolutionDetailFrame.embedded`.

## S0 ① 결과 (#195)

- **probe-world**: 다섯 엔티티 `enabled: bool`(기본 true · true 는 직렬화 생략 · `Cell.enabled` 관용구). 구조체 리터럴 29곳 `enabled: true`(fleet · router · perception · layer). IR `Port.node_id` 는 그대로 필수 — 접점 검사는 조립 때.
- **0055** `equipments.ports JSONB`(타입 셀 배열에서 백필 · 단은 stacked 일 때만) · `equipment_rows.ports` · `ports_mismatch`(개수 어긋남). `EquipmentPort{id,label?,level?,comm_id?,enabled}` · 생성/일괄 = 타입 seed(`ports` 있으면 그대로 · 유일 id · comm_id 비어 있으면 422) · 수정 = `COALESCE`(타입 교체 무영향).
- **오버레이**: `node_id` 선택 · 다섯 컬렉션 `enabled` bool · 포트 `equipment_port_id`(`equip_id` 필수) · **정합 `reconcile_unit_ports`**(개체 참조 배치마다 개체 포트 하나씩 `{배치}-{키}` 로 세움 · 옛 물리 포트 `{배치}-{키}` 는 참조로 승격 · 개체에서 사라진 참조는 걷음 · 개체 없는 배치의 참조 422 · 멱등) · 저장 때 참조 포트의 별칭 · 단 · 통신 ID · `enabled` 벗김 · 읽을 때 개체에서 채움(`apply_unit_ports` · 고아 걷음) · `route_graph_defect` 는 켜진 노드 · 링크만(ADR-068 결정 4) · `enrich` pub(crate) → 승격 게이트(`enriched_overlay`) · 참조표가 보강본을 읽는다.
- **클라**: 오버레이 타입 다섯 `enabled?` · `node_id?` · `equipment_port_id?` · `isUnitPort` · 참조 포트 저장 시 파생 4키 벗김 · `deleteNodeCommand` = 접점 풀기(삭제 아님) · `deleteEquipmentCommand` = 참조 포트 삭제 + 물리 포트 소유 해제 · 배치 시 개체 포트 동반(batch) · 포트 패널 = 참조 포트 카드 + 개체 값 읽기 칸 + **접점 노드 콤보**(없음 허용) · 배치 카드 「이 개체의 포트 n개 · 접점 없음 m」 행 → 선택 · 설비 개체 편집 다이얼로그 **포트 절**(`EquipmentPortsField` · 키 · 별칭 · 단 · 통신 ID · 「사용」 · ＋ 포트[A1 · A2 … 안 쓰는 순] · 삭제 · 타입 어긋남 띠 · seed 사유 한 줄) · 개체 표 「포트」 열(「n포트 · 비활성 m」 + 「타입과 다름」 칩) · `CrudTable columnBufferPx 480`(좁은 패널에서 액션 열 가상화 탈락 방지).
- **검증**: cargo fmt/clippy 0 · solution 스위트(default + test-support) 전부 그린(신설 `tests/equipment_ports.rs` 2 · `overlays::unit_ports_follow_the_placement` · `reference_sheet` 갱신 = 별칭은 개체 포트) · probe-world 66 · fleet 그린 · tsc/eslint 0 · vitest 271 · e2e 91 통과 · 2 실패 = sw-packages(기존) · 1 skip · 브라우저 실측 3장(편집 다이얼로그 포트 절 · 개체 표 · 편집기 포트 3 카운트).
- **S2 로 넘기는 것**(#199 대조 — 꺼짐 도형 ✅ TASK-179 S2 · 포트 표 규격 ✅ TASK-183 · 카드 인라인 ✅ TASK-180 S9 · 남은 것 = 「사용」 넷 · 이동 잠금 → §S1 · S2 재범위. 아래는 #195 원문): 다섯 객체 「사용」 스위치 UI · 꺼짐 도형(점선 · 빗금 · 취소선) · 변경 목록 행 · 포트 표 시안 규격(`LayoutEditor` #195 판) · 트레이 · 무결성 「접점 없는 포트 n」 카운트(켜진 것만) · 이동 잠금. **S9(TASK-180)**: 개체 편집 다이얼로그 → 카드 인라인(지금은 다이얼로그가 길어 스크롤 — 규칙 11 위반 · 임시).

## 메모

- 마스터 지시(2026-09-06): 탭 아래 바탕 흰색 · 참조 솔루션 표 넷 = 규약 표 규격(테두리 + radius 7 · 머리 회색 · 1fr / 62 / 58 · 패딩 9·12) — 표 조각은 TASK-177 S1 이 만들고 이 TASK 는 쓴다.

---

## S0 설계 (#194 실사 · Plan)

> 실사 결과 위에 세운 구조. 세 묶음(① 포트 자동 생성 + `Port.enabled` · ② 월드팩 = 승격 산출물 · ③ 연동 참조표)이 서로 독립이라 **커밋도 셋**으로 나눈다.

### 실사가 바꾼 전제

| 전제(TASK 표) | 실물 | 설계에 미치는 것 |
|---|---|---|
| `Cell.enabled` 신설 | **이미 있다**(`cell_array.rs` · #190) — `Port.enabled` 만 없다 | ① 는 probe-world `Port` 한 필드 + 오버레이 검증 한 줄 |
| 배치 시 포트 생성 = 「놓은 노드」 | 배치(`Equipment`)는 **pose** 만 있고 노드가 없다. C 시안은 **접점 노드 없는 포트를 트레이**에 두고 무결성 수 「접점 없는 포트 n」 으로 센다(`LayoutEditor` L1291 · L1526 · L1550) | 자동 생성 포트는 **노드 없이 태어나고** 사람이 편집기에서 접점을 준다 → 오버레이 `node_id` 는 **선택**, IR 조립 때 강제 |
| 오버레이 = 개별 엔드포인트? | **문서 통째 교체** 하나(`PUT /solutions/{id}/overlay` · If-Match) | 「배치 시」 = 저장된 문서에서 **포트가 하나도 없는 배치**를 서버가 채우는 규칙 |
| 월드 IR 조립기 | **없다.** `POST /maps/{id}/world-packs` 는 완성 IR 을 받을 뿐 · Fleet 은 파일 IR(#182) | ② 가 조립기를 새로 세운다(오버레이 → semantic · navigation / 배경 버전 → manifest · meta_mapping) |
| 배경 버전 「발행」 상태 | 0053 이후 **행이 곧 발행**(approval_state 없음) | 게이트 (a) 의 「발행됨」 = `map_version_id` 가 그 배경의 행을 가리킴 |
| xlsx · csv | **크레이트 없음** · CSV 규칙은 클라 `fleetExport.ts`(RFC 4180 · CRLF · BOM) | ③ 는 새 의존 1(`rust_xlsxwriter`) · CSV 는 손으로(규칙 이식) |
| 솔루션 ↔ 작업양식 | `job_template_pins` 는 **늘 빈 배열** | 참조표 「작업양식 자리」 범위 = 솔루션 조직의 양식(판단 2) |

### 구조

```mermaid
flowchart LR
  subgraph client["client (S0 최소 정합)"]
    ED["레이아웃 편집기\nPUT /solutions/{id}/overlay"]
    CR["솔루션 생성 · 재핀\n(월드팩 축 제거)"]
    PG["승격 다이얼로그\n(게이트 문구)"]
    RSD["참조표 다이얼로그 (S1)"]
  end
  subgraph server["servers/solution"]
    OV["overlays::upsert\nvalidate → refs → auto_ports → strip → INSERT"]
    AP["overlays::auto_ports\n배치 × 타입 ports.cells → Port{id,label,level,enabled}"]
    PR["solutions::promote\n게이트 (a) = assemble dry-run\ntx: world_packs upsert → switch_live(hash)"]
    ASM["world_ir::assemble\n(map_version, overlay) → WorldModel JSON"]
    RS["reference_sheet::export\nlive 만 → 5 절 → json | csv | xlsx"]
    TS["test_support::world-packs POST\n(feature 만)"]
  end
  DB[(postgres\nsolutions.world_pack_hash NULL 허용)]
  ED --> OV --> AP --> DB
  CR --> DB
  PG --> PR --> ASM --> DB
  RSD -.-> RS --> DB
  TS -.-> DB
```

### ① 포트 자동 생성 + `Port.enabled` (ADR-066 결정 4 · Amendment 1)

```mermaid
sequenceDiagram
  participant E as 편집기
  participant U as overlays::upsert
  participant T as equipment_types
  E->>U: PUT overlay (배치 P 추가 · 포트 0)
  U->>U: validate (node_id 선택 · enabled bool)
  U->>T: SELECT e.id, t.ports FROM equipments e JOIN equipment_types t (배치의 equipment_id 들)
  U->>U: P 에 equip_id==P 인 포트가 없고 cells>0 이면 셀마다 Port 생성
  Note over U: id = "{P.id}-{cell.id}" · label = cell.label · level = cell.level<br/>enabled = cell.enabled · direction = Both · node_id 없음
  U->>E: 200 (문서에 포트가 실려 돌아온다 → 트레이)
```

- probe-world `Port.enabled: bool`(`#[serde(default = true, skip_serializing_if = is_true)]` — `Cell.enabled` 와 같은 관용구). IR 계약 `node_id: String` 은 **그대로**(Fleet `PortMap` 소비자).
- 오버레이 검증: `node_id` 가 **있으면** 노드 존재 검사(지금과 같음) · 없으면 통과(트레이). `enabled` 는 bool 만.
- 생성 규칙 = **「그 배치에 포트가 하나도 없다」** 일 때만(멱등 · 사람이 방향 · 소유 · 노드를 고친 뒤에는 손대지 않음 = 결정 5 「생성 시점 복사본」). 옛 배치(포트 0)는 다음 저장에서 채워진다(백필 · 의도).
- 타입 셀 배열이 비었으면(Charger 0) 아무것도 만들지 않는다. 열 2 이상 「열마다 노드」(결정 4 괄호)는 노드가 생성 시점에 없으므로 **소멸** — 사람이 포트마다 접점을 준다.
- 테스트: `tests/overlays.rs` 에 배치 → 포트 n 생성 · 재저장 멱등 · 셀 `enabled=false` 복사 · 노드 없는 포트 통과 · `enabled` 비 bool 422.

### ② 월드팩 = 승격 산출물 (ADR-067)

```mermaid
sequenceDiagram
  participant C as 승격 다이얼로그
  participant P as solutions::promote
  participant A as world_ir::assemble
  participant W as world_packs
  C->>P: POST /solutions/{id}/promote
  P->>P: map_version_id 가 이 배경의 행인가 (없으면 (a) 실패 「배경 버전 미핀」)
  P->>A: assemble(map_version, overlay)
  A-->>P: Ok(WorldModel JSON) | Err(사유: 접점 없는 포트 n · 노드 미존재 …)
  P->>P: (b) validate · (c) route_graph_defect (그대로)
  P->>W: tx: INSERT world_packs ON CONFLICT (hash) DO NOTHING → SELECT hash
  P->>P: switch_live(… world_pack_hash = hash)
```

- **조립 규칙**: `semantic.zones/equipments/ports` · `navigation.route_nodes/route_links` ← 오버레이(이름이 이미 캐노니컬 · `enrich` 파생 키는 벗긴 저장본). `geometry` · `operational` 은 빈 층(배경 선형은 표시용이고 Fleet 은 파일 IR — #182). `manifest.layout_id = map_id` · `description = "map {name} v{version_no} {content_hash}"` · `meta_mapping = {map_version_id, version_no, content_hash, crs, extent, layer_mapping}` → **배경 버전이 바뀌면 해시가 바뀐다**(핀 정체성).
- **포트**: `enabled=false` 포트는 IR 에서 **뺀다**(Fleet 이 못 쓰는 자리) · `enabled` 인데 `node_id` 가 없으면 조립 실패 = 게이트 (a) 사유 「접점 없는 포트 n」(시안 무결성 문구와 같은 낱말).
- 계약: `CreateSolution.world_pack_hash` 삭제 + 키가 오면 **422**(`#[serde(default)] world_pack_hash: Option<Value>` 묘비 필드로 잡는다 — `deny_unknown_fields` 는 다른 미래 필드까지 막는다) · `UpdateSolution.world_pack_hash` 삭제(같은 묘비) + 같은 배경 검사 블록 제거 · `Solution.world_pack_hash: Option<String>` · 복제는 NULL.
- 마이그레이션 **0054** `ALTER TABLE solutions ALTER COLUMN world_pack_hash DROP NOT NULL`(FK 유지) · `MIGRATION_COUNT` 54.
- `POST /maps/{id}/world-packs` → `src/test_support.rs` 로 **이사**(feature 만 · `authz_sweep` EXPECTED 행 삭제 · `test_support_gate` 부재 단언 추가). GET 셋은 남는다.
- 테스트 갱신: lifecycle(복제 hash 단언) · world_packs · e2e.rs · list_contract · authz_sweep(probe 본문) · 그 외 `world_pack_hash` 를 보내던 픽스처 ~10 파일 → 시드 헬퍼 하나로 모은다.
- **S1 에서 당겨오는 최소 클라 정합**(계약이 깨지면 e2e 가 선다): 생성 폼 월드팩 셀렉트 제거 · 재핀 다이얼로그 월드팩 축 제거 · 상세 머리 `@해시` = 라이브만 + 초안 「승격 시 생성」 한 줄 · 게이트 문구 `layout_integrity_passed` ko/en/zh · e2e 시드 6 파일에서 `world-packs` POST 제거. 1페이지 개편은 S1 그대로.

### ③ 연동 참조표 `GET /solutions/{id}/reference-sheet?format=json|csv|xlsx`

| 절 | 원천 | 열 |
|---|---|---|
| zones | 오버레이 `zones` | id · name · taxonomy |
| nodes | 오버레이 `nodes` | id · label |
| equipments | 오버레이 `equipments` × `equipment_rows` | placement id · name(개체) · equipment_id · type_name · kind |
| ports | 오버레이 `ports` | id(키) · label(별칭) · direction · equip_id · node_id · level · enabled |
| payload_types | `payloads`(조직 필터 · 판단 2) | id · name |
| job_template_slots | `job_templates`(조직 필터) → `skeleton_placeholders` | template id · template name · version · slot name · kind(있으면) |

- 라이브만 — 초안 · 보관은 **409** `"only a live solution has a reference sheet — {lc} names are not (yet|any longer) real"` 꼴(기존 `sync_fleet` 어조).
- `json` = 한 객체(`solution{id,name,version,world_pack_hash}` + 6 배열) · `csv` = **한 파일** 첫 열 `section` + 공통 열(BOM · CRLF · RFC 4180 = `fleetExport.ts` 규칙 이식) · `xlsx` = 시트 6(`rust_xlsxwriter` — 순수 Rust · MIT · zip 내장 · 새 워크스페이스 의존 1 · 사유 주석). `Content-Disposition: attachment; filename="reference-sheet-{id}.{ext}"`(ASCII 만 — 이름 붙이기는 클라 다이얼로그가 blob 저장 때 한다).
- openapi: `ReferenceSheet` 스키마 등재(paths 는 원래 비어 있다) → `openapi.json` · `generated.ts` 재생성.
- 테스트: 라이브 → 3 형식 200 + Content-Type · 초안 409 · csv 첫 줄 BOM + 헤더 · xlsx 매직(`PK`) · json 절 6.

### AI 판단 (Master 확인 대상)

1. **자동 생성 포트는 노드 없이 태어난다**(시안 트레이 그대로) — 오버레이 `node_id` 선택 · IR 조립이 강제. 대안(배치 pose 에 가장 가까운 노드 자동 지정)은 틀린 접점을 조용히 만들 수 있어 택하지 않았다.
2. **참조표의 운반물 타입 · 작업양식 범위 = 솔루션 조직**(조직 없으면 전체) — 핀이 비어 있는 동안의 규칙. 핀이 생기면 핀으로 좁힌다.
3. **비활성 포트는 IR 에서 제외** · 활성인데 접점 없음 = 게이트 실패. 
4. **`rust_xlsxwriter` 신규 의존 1**(zip 으로 손수 짜는 것보다 작고 안전).
5. **S1 몫 최소 클라 정합을 S0 에 포함**(생성 폼 · 재핀 · 게이트 문구 · 시드) — 계약과 화면이 한 커밋 안에서 맞아야 e2e 가 선다.

### 순서 · 게이트

① probe-world + overlays(커밋 1) → ② ADR-067 서버 + 시드 + 최소 클라(커밋 2) → ③ 참조표(커밋 3) → 로컬 게이트 = fmt · clippy(all-features) · solution 스위트(default + `test-support`) · probe-world 테스트 · tsc · eslint · vitest · e2e 전체 → 문서 → 세션 끝 푸시 1회 `[skip ci]`(9/21 규칙 · 크로스 OS 위험 = xlsx 바이트 생성뿐 · 경로 없음).

### #194 재범위 (Master 결정 · ADR-066 Amendment 2 · ADR-068)

- **① 은 다시 짠다.** 「배치 시 포트 자동 생성」 → **포트 = 설비 개체 소유**(`equipments.ports` · 타입 배열은 등록 시 기본값 · 개체 화면에서 가감 · 별칭 · `comm_id` · `enabled`) + 오버레이 포트 = 개체 포트 참조 + 배치 몫(접점 노드[선택] · 방향 · 위치) + **오버레이 다섯 객체 `enabled` 설계값** + IR 조립 시 「켜진 포트 중 접점 없는 것」 게이트. 위 §S0 설계 ① 의 시퀀스(auto_ports)는 **폐기**. 착수 = 시안 회신 뒤(`design-context.md` §🎨 #194 · Master 직접 수정).
- **② ③ 은 그대로** — 먼저 구현한다(편집기 시안과 무관). ② 의 IR 조립은 다섯 객체 `enabled` 를 싣는다(①이 오기 전엔 기본 `true`).
- 판단 1(접점 노드 선택 · 게이트가 거름) = **Master 확정**. 판단 3 은 「비활성 포트 제외」에서 **「IR 에는 전부 싣고 게이트 · Fleet 이 켜진 것만 본다」**(ADR-068 결정 6)로 바뀐다. 판단 2 · 4 · 5 유지.
- 실시간 `enabled`(운영 오버라이드 · 관제 맵 · Fleet · KPI 분모) = **TASK-179**(별도).
