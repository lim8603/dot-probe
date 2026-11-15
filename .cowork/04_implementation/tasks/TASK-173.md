# TASK-173 — 설비 세 층 (타입 · 개체 · 배치) 정합

| 항목 | 값 |
|---|---|
| 상태 | **Done (#182)** — **S1·S2·S3 Done (#182) — TASK 완주** |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) · MS-005 (Fleet 계약 무변경 검증) |
| Intent | INT-004 · INT-005 |
| 선행 | 없음 (ADR-062 Accepted #182) |
| 후행 | ADR-060 Slice 2(포트 소유 — `Port.equip_id` = 배치 id) → ADR-061 통신(배치에 산다) |
| ADR | [ADR-062](../../03_design_artifacts/adrs/ADR-062_Equipment_Is_Type_Instance_Placement.md) · 설계 노트 [design_decisions_equipment_identity.md](../../03_design_artifacts/design_notes/design_decisions_equipment_identity.md) |

---

## 배경

설비 한 대가 두 신원을 갖는다 — 기준정보 `equipments`(개체)와 오버레이 `equipments`(편집기가 `crypto.randomUUID()`
로 발급)가 서로를 가리키지 않는다. 레퍼런스(타입) 층은 `equipment_types.rs` 코드 상수 7종으로만 있어 같은 모델
12대가 제조사·전원·치수를 12번 든다. ADR-060 S2·ADR-061 이 가리킬 "설비"가 미정이라 둘 다 막혀 있었다.

## 확정된 축 (ADR-062, Master #182)

- 세 층 ① 타입(글로벌·AppShell 만 생성) → ② 개체(글로벌·**AppShell 만 생성**, #182 정련) → ③ 배치(솔루션·편집기만 —
  등록된 개체를 골라 놓는다).
- 오버레이는 `equipment_id` 참조만 들고 이름·타입·속성은 읽어서 표시. 편집기는 개체를 만들지도 고치지도 못한다(고르고 놓기만).
- 코드 상수 7종 → 시스템 제공 범용 타입 시드 행. 벤더 확정 = `type_id` 교체.
- 솔루션 배정 단계 없음(배치 = 배정). Fleet 계약 무변경 목표(IR 조립 시 조인).

## 순서·범위 결정

**S1(타입 층) → S2(오버레이→개체 참조) → S3(설치 위치) 순차, 각 슬라이스는 완결 단위.**
S1 을 먼저 하는 이유: S2 의 편집기는 등록된 개체를 고르기만 하므로, 타입 아래 개체를 등록하는 AppShell 2단이
먼저 서야 고를 목록이 생긴다. S1 은 오버레이를 안 건드려 편집기 위험이 없다.

---

## S1 — 타입(레퍼런스) 층 신설 · 개체가 타입을 가리킨다

**서버 (`servers/solution`)**
- 마이그레이션 `0039_equipment_types.sql`: `equipment_types(id, name UNIQUE, kind VARCHAR(30), manufacturer_id FK organizations,
  spec JSONB, properties_schema JSONB, is_system BOOL, created_at, updated_at)` · 범용 시드 7행(`is_system=true`, kind = 현
  상수 7종, `properties_schema` = 현 `equipment_types.rs` 스키마) · `equipments.type_id UUID FK` 신설 → 백필(`manufacturer_id`
  NULL = 종류의 범용 시드 / 있으면 (kind, manufacturer) 타입 자동 생성 후 연결) → `NOT NULL` · `equipments.manufacturer_id`
  제거(타입으로 이동) · `equipments.equipment_type` 는 이행기 유지(뷰·필터 호환) 후 S2 말에 제거 여부 판단.
- `entities/equipment_types.rs`: 정적 목록 → DB CRUD(`GET/POST /equipment-types`, `GET/PUT/DELETE /{id}`, 시스템 행
  삭제 409, 개체가 쓰는 타입 삭제 409). 응답에 `equipment_type`(=kind)·`schema` 유지해 클라 `useEquipmentTypes` 호환.
- `entities/equipments.rs`: `type_id` 필수, `manufacturer_id` 제거, 모듈 doc(#146 "모델 층을 두지 않는다") → ADR-062 로 개정.
  `sw_instance_rows` 뷰 재빌드(`equipment_name` 유지). authz: 타입 쓰기 = Administrator+.
- openapi 재생성(`> openapi.json` 리다이렉트 필수) · 클라 `generated.ts` 재생성.

**클라 (`client/src/features/master/EquipmentsView.tsx`)**
- 단일 목록 → **2단 마스터-디테일**(시안 `EquipMasterDetail`): 좌 타입(이름·종류·인스턴스 수·제조사·전원·치수·통신 규격,
  범용 행 표식) / 우 개체(이름·자산번호·조직·상태·**설치 위치 = S3 에서 채움**). 개체 폼: 타입 선택(제원 상속 표시) +
  개체 속성(타입 `properties_schema` 동적 폼). 로케일 ko/en/zh.

**검증** — solution 통합(`list_contract`·`authz_sweep`·`sw_instances` 갱신 + equipment_types CRUD 신규) · `equipment_types.rs`
7종 고정 테스트 → 시드 테스트 · vitest · e2e `equipments.spec.ts` 2단 흐름 · **실 바이너리 왕복**(시드 7행·타입 생성·개체 연결·
시스템 행 삭제 409).

## S2 — 오버레이 설비가 개체를 가리킨다 (③→②)

**모델 (`core/probe-world/src/entity.rs`)** — `Equipment { id(배치 id), equipment_id: Option<String>(이행기) , pose, label?/
equipment_type?/properties?(이행기 Optional) }`. `equipment_type` 모듈 상수 4종(lowercase) 은 IR 조인 결과가 채우는 값으로만
남기고 저작 경로에서 제거. 라운드트립 테스트.

**검증 (`servers/solution/src/entities/overlays.rs`)** — 배치 id 고유 · `equipment_id` 존재 확인(DB 조회 — 순수 `validate()` 밖
핸들러 층) · 같은 오버레이 내 개체 중복 배치 422 · 승격 게이트 동일 규칙.

**IR 조립 지점(착수 실사)** — Fleet 은 월드 IR 만 읽는다. 오버레이 → `semantic.equipments` 로 나가는 자리에서 ②·① 를 조인해
`id(=배치 id 또는 개체 id, 실사 후 확정)`·`label`·`equipment_type(=kind)`·`pose`·`properties` 를 채운다 → **Fleet 무변경.**
`serve.rs` 충전기 식별·`ChargerLive.charger_id`·클라 `FleetView.equipmentStates` 키가 그대로 도는지 실 스택으로 확인.

**편집기 (`client/src/features/layout/`)** — `handlePlace` 설비 분기 → **개체 선택 패널**(`GET /equipments` · 미배치 우선 ·
다른 솔루션 배치됨 표시 · 이 오버레이에 이미 놓인 개체 비활성 · 목록이 비면 「기준정보에서 등록」 링크). **편집기는
`POST /equipments` 를 부르지 않는다**(Master 정련 — 생성은 AppShell 만). 설비 속성 패널: 개체 정보 읽기 전용(이름·타입·제조사·
AppShell 링크) + 배치 속성(회전·접점 노드). 라벨·타입·속성 편집 칸 제거. `overlayTypes.ts` parse/serialize · `editorCommands` · `LayoutCanvas`
표시명 = 개체 이름.

**참조 보호** — `DELETE /equipments/{id}` 가 어느 오버레이(버전 포함)에서든 참조되면 409. 솔루션 복사 = 배치 복사·개체 공유.

**시드·픽스처** — `client/e2e/seed.setup.ts`(두 신원 → 개체 생성 후 그 id 로 배치) · `deploy/examples/demo-world.ir.json`(IR 은
조인 결과 모양이라 유지) · `world_packs`·`e2e.rs` 픽스처.

**검증** — probe-world 라운드트립 · overlays 통합(존재·중복) · fleet `demo_world.rs` 그린 · vitest(`overlayTypes`·`editorCommands`) ·
e2e `layout-editor.spec.ts`(개체 고르기 흐름·빈 목록 안내)·`order-dialog.spec.ts`(지점 라벨 = 개체 이름) · **실 스택 브라우저 관통**
(AppShell 등록→편집기에서 골라 배치→충전기 Fleet 인식).

## S3 — 설치 위치 · 미배치

- 서버: `GET /equipments` 응답에 `placements: [{solution_id, solution_name, map_id}]`(오버레이 JSONB 역조회, 라이브 버전 기준)
  또는 별도 `GET /equipments/{id}/placements`. 필터 `unplaced=true`.
- 클라: 개체 표 「설치 위치」 칼럼(솔루션·맵 / 「미배치」) · 「미배치」 필터 · 타입 교체 액션(범용→실모델).
- 검증: 통합 1 · vitest · e2e 1.

## 시안 (디자인 창구 요청 = `design/design-context.md` §🎨 설비 세 층)

- `EquipMasterDetail.dc.html`: 2단 유지 · 좌측 범용(시스템) 행 표식 · 우측 「설치 위치」= 솔루션·맵 또는 「미배치」 · 타입 교체 액션.
- `LayoutEditor.dc.html`: 설비 배치 시 **개체 고르기** 패널(신설 없음) · 설비 카드 상단 읽기 전용 개체 정보 + AppShell 링크 ·
  이름·타입·속성 편집 칸 제거.
- `SolutionAssign.dc.html`: 변경 없음(설비 배정 단계 없음) 확인.
- 열린 질문: 타입 표의 「통신」(RS-485·Wi-Fi) 은 인터페이스 규격이고 ADR-061 매체(RF/IR)·프로파일과 다른 칸인지.

## 이월(이 TASK 밖)

- 로봇 초기 위치(`robot_instances.seed_pose`)가 글로벌 개체에 있는 문제 → 배치 성격, 별도 안건(project_state 이월 표).
- `equipments.equipment_type` 문자열 컬럼 제거 시점(S2 말 판단).

### S2 — Done (#182, 2026-09-03)

- **착수 실사**: Fleet 은 `WORLD_IR_PATH` 파일 IR 만 읽는다 — 오버레이 → Fleet 서버 경로가 없으므로 "IR 조인 지점"은 존재하지 않고
  **Fleet 무변경은 자동 성립**. 오버레이 소비자는 클라 둘(편집기·오더 다이얼로그) → 조인 자리 = **오버레이 GET 응답(서버)**.
- **모델**: `probe_world::Equipment.equipment_id: Option<String>`(직렬화 생략 기본). 오버레이 계약 = `{ id, equipment_id, pose, … }` 참조 배치
  또는 옛 오버레이(종류 문자열). 검증(`overlays.rs`): `equipment_id` 는 UUID·오버레이 내 유일, 없으면 `equipment_type` 필수(승격 게이트 동일).
- **서버**: PUT = 참조 개체 존재 확인(422) + 파생 키 6종 벗김(저장 = 참조만) · GET/PUT 응답 = `equipment_rows` 조인으로 `label`·
  `equipment_type`·`properties`·`type_name`·`manufacturer_id`·`type_is_system` 채움. **0040** = `overlays.data` GIN 인덱스 +
  `equipment_rows.placements`(JSONB 배열 `{solution_id, solution_name, map_id, lifecycle}`) · `DELETE /equipments/{id}` 배치 있으면 409.
  MIGRATION_COUNT 40. openapi/클라 재생성.
- **클라**: `overlayTypes`(equipment_id·파생 3필드, parse 규칙 = 참조 또는 종류, serialize 가 참조 배치의 파생값 벗김) ·
  `LayoutEditorView` = 설비 도구 → **개체 고르기 패널**(맵 클릭 = 놓을 위치 → 행 클릭 = 배치, 미배치 먼저·타 솔루션 배치 배지·
  이 도면에 있음 비활성·「＋ 기준정보에서 등록」 링크) · 참조 배치 카드 = 개체 정보 읽기 전용 + 「기준정보에서 열기」 + 회전·위치 ·
  옛 배치는 이행기 편집 유지 · `chooseTool` 한 곳(고르기 진입 시 선택 해제·이탈 시 위치 해제) · 로케일 3종 `layoutEditor.picker.*`.
- **시드·테스트**: e2e 시드 = 충전기 개체 3(A·B·C) + 오버레이 배치가 개체를 가리킴(IR 순서) · `layout-editor.spec` 설비 흐름 재작성
  (위치 전 비활성 → 클릭 → 배치 → 읽기 전용 카드 → 저장 → `equipment_id`·채워진 이름/종류 → 놓인 개체 409 → 걷어내면 204) ·
  서버 `overlays.rs` 신규 1(존재/저장 벗김/채움/placements/409/204) + 422 케이스 3 · vitest `overlayTypes` 2.
- **검증**: solution lib 113·overlays 8·equipment_types 3·list_contract 4·world_packs 4 · probe-world 그린 · clippy `-D warnings` 0 ·
  fmt 0 · tsc 0 · eslint 0(`set-state-in-effect` 1건 → `chooseTool` 로 해소) · vitest layout 25 · **e2e 실 서버+브라우저 50**
  (layout-editor 11·equipments·master-layout·order-dialog·fleet-monitor). 개발 DB 0040 실적용.
- 결정 한 줄: 파생 `properties` = 개체 속성(공유 제원은 타입 — 소비자 도래 시 실어 나름). 옛 오버레이(라이브 데모 솔루션)는 그대로
  유효 — 라이브는 불변이라 복제 후 편집기에서 참조 배치로 바꾸는 것이 이행 경로.

### S3 — Done (#182, 2026-09-03) → **TASK-173 완주**

- **서버**: 0041 `equipment_rows.placed`(placements 비어 있지 않음의 불리언 그림자) · `filter[placed]` Bool · MIGRATION_COUNT 41 · openapi/클라 재생성.
  `placements` 자체는 S2(0040)에 이미 있었다.
- **클라 (`EquipmentInstancePanel`)**: 「설치 위치」 칼럼(첫 배치의 솔루션 이름 + 라이프사이클 + 「외 n곳」 / 없으면 경고색 「미배치」 칩) ·
  「전체 | 미배치」 칩 필터(`placed=false`) · 편집 다이얼로그 「타입 교체」 셀렉트(같은 종류의 실제 모델 + 현재 타입, 범용은 후보 아님 ·
  안내 "배치 · 포트 · 직접통신은 바뀌지 않습니다" / 후보 없으면 "실제 모델이 아직 없습니다") · 로케일 3종.
- **검증**: equipment_types 테스트에 `placed`/`placements` 단언 + 필터 양방향 · list_contract 허용 목록 · clippy/fmt 0 · tsc/eslint 0 · vitest 247 ·
  **e2e 실 서버+브라우저**: equipments(미배치 칩·필터·타입 교체 다이얼로그)·master-layout·layout-editor 20 통과. 개발 DB 0041 실적용.
- 시안 대비 남긴 것: 「자산번호」 칼럼(개체 속성 계약 없음) · 「타입 교체」를 상세 액션이 아니라 편집 다이얼로그 안의 셀렉트로 둠(같은 계약).

## 이월 (TASK 종결 시점)

- 라이브 데모 솔루션의 오버레이는 옛 배치(종류 문자열)로 남아 있다 — 라이브는 불변이라 복제 후 편집기에서 참조 배치로 바꾸는 것이 이행 경로.
  옛 배치 편집 UI(이름·종류 칸)의 퇴장 시점은 그 이행이 끝난 뒤.
- `probe_world::equipment_type` 상수 4종(lowercase)과 서버 종류 7종(PascalCase)의 어휘 수렴 — 오버레이 저작이 참조로 바뀌어 더는 새로 생기지
  않으나 IR 파일·Fleet 충전기 식별(`eq_ignore_ascii_case`)은 그대로다. 시드 IR 을 PascalCase 로 맞추는 것으로 충분(트리거 대기).
- 개체 「자산번호」 필드 계약(시안 §3·§7) — 지금은 `properties` 자유 JSON.
