# TASK-174 — 규약(직접 통신 프로파일) 기준정보 구현 (ADR-063)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#187)** — **①~⑤ 완주 (#186) — TASK Done** (② 는 「이미 있음」으로 종결) · **후속 계약 3건 ⓐⓑⓒ Done (#187, c07d38bd)** · **화면 정합 ⓓⓔ Done (#187, 8fbd04d7)** · ⓕ = Master 시안 손질본 대기 |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) · MS-005 (실행 구동은 범위 밖 — ADR-061 규율) |
| Intent | INT-004 · INT-005 |
| 선행 | ADR-060 Slice 2(`Port.equip_id`) Done (#183) · ADR-063 Accepted (#183) · 시안 회신 반입 (#185) |
| 후행 | 실행 구동(`PIO_TIMEOUT` 실 발행 · conduit 결선) — ADR-061 §범위 밖 |
| ADR | [ADR-063](../../03_design_artifacts/adrs/ADR-063_Protocol_Is_Organization_Owned_Master_Data.md) · [ADR-061](../../03_design_artifacts/adrs/ADR-061_Direct_Communication_Profile_Model.md) · 설계 노트 [design_decisions_direct_comm_profile.md](../../03_design_artifacts/design_notes/design_decisions_direct_comm_profile.md) |
| 시안 | `design/ProtocolMasterDetail.dc.html` 외 (#185 수신) · `design/design-context.md` §🎨 규약 기준정보 |

---

## 배경

ADR-063 이 「규약」을 **고객사 조직이 소유하는 기준정보**로 승격했다(솔루션 소유 프로파일 컬렉션을 대체). 우리 표준은
시스템 제공 **표준 템플릿**(불변 · 복제만)이고, 설비 배치는 규약을 **참조**하며, 승격 시 매니페스트가 `{protocol_id, version}`
을 **핀**한다. 구현은 #185 까지 0 이었다.

## 슬라이스

| # | 범위 | 상태 |
|---|---|---|
| ① | 서버: `protocols` 테이블 + 버전 스냅샷 + 시드 6 + CRUD/복제/버전 조회 + openapi 재생성 | **Done (#186, 044c08ab)** |
| ② | 기준정보 목록 계약 통일(페이지 · 이름 검색 · 제조사 필터) — 있는 것 실사 후 빈 곳만 | **이미 있음 — 종결 (#186)**: 10개 목록 전부 `fetch_page`(`page`·`page_size`·`total`) + `filter_like` 이름 계열 + 설비 타입 `filter[manufacturer_id]` 보유. 시안 어휘 `size`·`q` 는 클라 공용 쿼리 빌더(`buildPageQuery`)가 이미 `page_size`·`filter[name]` 로 만든다 — 서버 변경 0 |
| ③ | 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}` 검증(존재 · 조직 일치) + GET 조인 표시 | **Done (#186, 503bb311)** |
| ④ | 매니페스트 `protocol_pins` 채우기(승격 시 오버레이 참조 집합) + 승격 게이트 compatibility 「규약 핀 전건 존재」 | **Done (#186, 4번째 커밋 — ③+④ 푸시)** |
| ⑤ | 화면: AppShell 「규약」 메뉴(`FactCheckOutlined`) · `ProtocolMasterDetail` · 편집기 설비 카드 「규약」 절 · 매니페스트 「규약 핀」 행 · 조직 참조 다이얼로그에 `protocols` 항목(라우트 필요라 여기서) | **Done (#186, fdf8c5d6)** |

## ① 서버 (#186) — 실물

- **마이그레이션 0042** — `protocols`(id · name · `organization_id` NULL=시스템 · `is_system` · `medium` IR/RF · `template`
  transfer/load/door/charger/custom · `direction` · `active_low` · `version` · `body` JSONB) · CHECK `is_system OR organization_id`
  (전역 사용자 규약 없음) · UNIQUE NULLS NOT DISTINCT (owner, name) · `protocol_versions`(protocol_id, version, name, medium,
  active_low, body — 모든 버전의 스냅샷, head 포함) · `solutions.protocol_pins JSONB '[]'` + GIN(④가 채움) · 뷰 `protocol_rows`
  (`referenced_by_count` = 핀한 솔루션 수).
- **본문 모양** — `{signals:{robot_to_equipment:[{bit,name,behavior}], equipment_to_robot:[…]}, stages:[{name, expect:[설비→로봇 신호명],
  output:[로봇→설비 신호명], timeout_s}]}`. **단계는 마스크가 아니라 신호 이름**을 든다(비트는 신호맵에 있어 마스크는 파생값 ·
  없는 신호 참조 = 422). 거동 5종(`LEVEL_HOLD`·`REQ`·`STATE_MIRROR`·`FAULT`·`DONT_CARE`) · 방향당 8비트 상한 · 비트/이름 유일.
- **시드 6행** — 「프로브 표준 이재 RF/IR」(설비→로봇 · 11단계) · 「프로브 표준 적재 RF/IR」(로봇→설비 · 11단계) = 설계 노트 §프로브
  표준 표 그대로(6단계 설비 먼저 완료 · 7단계 로봇 내림 · 2단계 180s). 「프로브 표준 도어」·「프로브 표준 충전기」 = 설계 노트
  **초안** 표(시안의 축약본이 아님 — 시안은 레퍼런스). 충전기 3·4 단계 타임아웃은 표에 값이 없어 3600/60 으로 채움(현장 확정 대상).
- **엔드포인트** — `GET/POST /protocols` · `GET/PUT/DELETE /protocols/{id}` · `POST /protocols/{id}/clone`(이름·조직·매체 선택 →
  v1) · `GET /protocols/{id}/versions` · `GET /protocols/{id}/versions/{v}`(핀이 읽는 자리). 쓰기 = Administrator+(master 그룹).
- **규칙** — 시스템 행 PUT/DELETE 409 · 핀된 행 DELETE 409 · **초안 아닌 솔루션이 head 버전을 핀하고 있으면 PUT 이 새 버전**
  (아니면 제자리 수정 + 스냅샷 갱신) · 조직 참조 카운트/삭제 가드에 `protocols` 합류(12→13).
- **검증** — solution lib 116 · `tests/protocols.rs` 3(시드·복제·검증·제자리 수정·버전 규칙·삭제 가드) · authz sweep · crud ·
  전 스위트 그린(sw_instances 1건은 테스트 DB 누적 행 22 로 첫 페이지 밀림 = 기존 결함, 규약 무관) · clippy/fmt 0 · tsc/eslint 0.
  CI run 33930228137.
- **판단 3건**(Master 사후 확인 대상) — 조직 소유 = 기존 관용구대로 **필터 축**(이 코드베이스의 `organization_id` 는 어디에서도
  접근 경계가 아님) · 단계 = 신호 이름 배열 · 도어/충전기 = 설계 노트 초안.
  **#190 판정** — ① 필터 축 = ✅ Master 승인. ②③ 은 #188 검수 목록 압축(15 → 4)에서 사유 없이 빠졌던 것 → #190 재상정 → ✅ **Master 승인(#190 「B 승인」)**. ③ 의 실값은 이월 「도어 · 충전기 표준 현장 확정」 때 교체. 후속 계약 판단(버전 안내 n 술어 · RF 통신 ID 누락 = 경고 · `referenced_by_count` 유지)도 같은 답으로 승인.

## ③ 오버레이 참조 (#186) — 실물

- **probe-world** `Equipment.direct_comm: Option<DirectComm{protocol_id, timeout_overrides: BTreeMap<u32,u32>}>`(없으면 물리만 · 직렬화 생략).
- **overlays** — 순수 검증(`validate_direct_comm`: UUID · `{단계:초}` 양의 정수) + 쓰기 전 DB 검사(`check_protocol_refs`: 규약 존재 · **표준 템플릿이거나 솔루션 조직 소유** · 오버라이드 인덱스 < 단계 수 — 셋 다 422) + 읽기 후 `enrich_protocols`(`protocol_name`·`protocol_medium`·`protocol_version`·`protocol_stage_count`·`protocol_is_system`) + 저장 시 그 파생 키 벗김.
- **0043** `protocol_rows.referenced_by_count` = 핀한 솔루션 ∪ 오버레이가 참조하는 솔루션(초안의 참조도 삭제 가드가 된다).
- 검증 `tests/overlays.rs::equipment_placement_references_a_protocol`(표준 참조 200+조인 · 유령 422 · 인덱스 초과 422 · 타 조직 422 → 조직 일치 200 · 카운트 1 · 삭제 409).

## ④ 매니페스트 핀 (#186) — 실물

- `Solution.protocol_pins`(와이어 노출) · `protocol_pins_for`: **초안** = 오버레이 참조 집합 × 각 규약 head 버전 → `switch_live` 가 기록 · **은퇴(롤백)** = 갖고 있던 핀 유지 + 각 `{protocol_id, version}` 스냅샷 존재 검사. `compatibility_passed = SW 핀 ∧ 규약 핀`.
- 검증 `tests/protocols.rs::promotion_pins_referenced_protocols_at_head_version`(승격 → v1 핀 → 편집 = v2 · 핀은 v1 · versions/1 옛 본문 · 삭제 409 · 사라진 참조 = 게이트 실패·초안 유지). 테스트 정리 헬퍼 `reclaim` 에 `protocols` 합류.

## ⑤ 화면 (#186) — 실물

- AppShell 「규약」(설비 다음 · `FactCheckOutlined`, icon-map §11) · `/master/protocols` · `CRUD_RESOURCES` 에 `protocols`.
- `ProtocolsView` = 마스터-디테일 관용구(좌 목록: 이름 · 표준 템플릿 점선 배지 · 매체 칩 · 참조 · 버전, 필터 이름·조직·매체 / 우: 헤더 칩 3 · 속성 격자 6 · **단계 시퀀스 격자**). 표준 템플릿 = 읽기 전용 + 복제 · 조직 규약 = 편집·복제·삭제(참조 중 비활성). 생성 = 출발 템플릿(표준 6 · 사용자 정의) → 본문 복사 → 이름·조직·매체·접점.
- `ProtocolBodyEditor` = 타이밍 차트 격자가 곧 저작 UI(칸 토글 · 단계 이름/타임아웃 · 신호 이름/비트/거동 · 단계/신호 추가 삭제). 규칙 검증의 SSOT 는 서버 422.
- 편집기 `EquipmentProtocolSection`(설비 카드 「규약」 절): 규약 고르기(표준 + 솔루션 조직 규약 = `useProtocolCatalog(pin.organizationId)`) · 요약 칩(매체·버전·단계 수) · 「기준정보에서 열기」 · 단계별 타임아웃 오버라이드. `overlayTypes` 에 `direct_comm` 파싱/직렬화(파생 키 벗김).
- 솔루션 상세 「규약 핀」 행: 초안 = "승격 시 … n건을 핀합니다 — 이름들" · 라이브/은퇴 = `이름 @vN` 칩.
- 조직 참조: `ORGANIZATION_ENTITIES`·라우트·로케일 3종에 `protocols`(통계 카드 9).
- 검증 tsc/eslint 0 · vitest 253 · build · **e2e 실 브라우저 5/5**(`protocols.spec` 2 = 템플릿→생성(11단계)→복제→삭제 · 편집기 참조→저장→서버 `direct_comm`+조인→상세 「규약 핀」 행) + 회귀 layout-editor/solutions/organizations 15/15(조직 통계 8→9 기대값 갱신).

## 후속 계약 3건 (#187, c07d38bd) — 디자인 회신 2026-09-05 「계약 요청(구현 몫)」

- **ⓐ `referenced_by{live, draft}`** — 0044 가 `protocol_rows` 를 다시 만들어 참조 솔루션을 라이프사이클로 가른다: `live` = 초안 아닌 것(라이브 **·은퇴** — 둘 다 핀을 든다, 은퇴는 롤백용) · `draft` = 오버레이 참조(승격 시 핀). `referenced_by_count` 는 합계로 **유지**(정렬 키 · 삭제 가드). 행 = `{…, referenced_by_count, referenced_by: {live, draft}}`.
- **ⓑ `GET /protocols/{id}/pins`** — `[{solution_id, solution_name, lifecycle, organization_id, version|null, placements}]`, 라이브 → 은퇴 → 초안 순. `version` 은 핀한 버전이고 초안은 `null`(head 예정). `placements` = 그 솔루션 오버레이에서 이 규약을 참조하는 설비 배치 수. 없는 규약 404.
  - **판단(AI)**: 저장 시 버전 안내 문장("라이브 n건이 v2 를 핀하고 있어 …")의 n 은 **행 카운트가 아니라 이 목록에서 「초안 아님 ∧ version = head」** 로 센다(`headPinnedBy`). 행의 `live` 는 어느 버전이든 참조하는 수라, 은퇴 솔루션이 v1 을 들고 있는데 head 가 v2 이면 안내가 틀린다. 서버의 bump 판정(`pinned_by_non_draft`)과 같은 술어다.
- **ⓒ `Port.comm_id`** — probe-world `Port.comm_id: Option<String>`(직렬화 생략 · ADR-061 결정 1 「통신 ID 는 포트에」). 오버레이 검증 = 있으면 비어 있지 않은 문자열, `null` 허용(`validate_ports`). **RF 포트에 비어 있는 것은 422 가 아니라 편집기 경고**(시안 `portCommIdMissing` — 결선 전에 도면을 그리는 것이 정상, 실효는 실행 구동에서). 편집기 포트 패널 「통신 ID」 칸은 **소유 설비의 규약 매체가 RF 일 때만** 선다(카탈로그 우선 · 없으면 GET 파생 `protocol_medium`), 규약이 IR 이거나 소유가 없으면 칸 자체가 없다.
- **화면(계약 소비처)** — `ProtocolsView` 상세 「참조 솔루션」 목록(이름 링크 · 라이프사이클 칩 · `v{n}` / 점선 「예정」 · `n대`) · 속성 「참조 솔루션」 = 「라이브 n · 초안 n」 · 편집 다이얼로그 하단 버전 안내(시안 C 두 문장). 표 행 연필로 연 편집도 그 행의 참조를 따로 읽는다.
- **검증** — solution lib 117 · 통합 protocols 4(초안 참조 `{live:0,draft:1}`·`/pins` version null → 승격 후 `{live:1,draft:0}`·version 1 · 404) · overlays 9 + 단위 `a_port_comm_id_is_a_non_empty_string_or_absent` · probe-world 58 · clippy/fmt 0 · tsc/eslint 0 · vitest 254 · **e2e 실 브라우저** protocols 5/5(포트 통신 ID 칸 등장 조건 → 저장 → 서버 `comm_id` · `/pins` · 규약 상세 「예정」·「1대」 · 편집 다이얼로그 「제자리 수정」 안내) + layout-editor 12/12(캔버스 도구 헬퍼 `selectTool`·`waitForNodeHitTestable` 를 `e2e/helpers.ts` 로 이동). 커밋 c07d38bd `[skip ci]`(9월 규칙).

## 이월 · 후속

- ~~⑤ 에서 조직 참조 다이얼로그 `ORGANIZATION_ENTITIES` 에 `protocols` + 라우트 + 로케일 3종~~ — ⑤ 에서 완료.
- ~~**Port 통신 ID(RF)**~~ — **#187 ⓒ Done**(위 §후속 계약 3건).
- ~~ⓓ 상세 카드 인라인 저작 · ⓔ 초안 핀 점선 「예정」 칩~~ — **#187 Done (8fbd04d7, Master 결정 「ⓓⓔ 지금, ⓕ 대기」)**. ⓓ = 「+ 추가」 다이얼로그 = 출발 템플릿·이름·조직·매체·접점(격자 없음 · 부제 + 「만들면 상세 카드가 열립니다」) → 만들면 상세 카드가 열린다(현재 필터·페이지에 없어도 `created` 폴백, 목록에 나타나면 목록 행이 이김) · 카드 격자가 조직 규약이면 편집 가능(`data-protocol-editor="editable"`) · 고치면 저장 막대(`Alert warning`: 버전 안내 + 「되돌리기」·「저장」) · 저장 = `getForEdit` 로 `updated_at` 대조(다르면 충돌 토스트 + 초안 폐기 + 새로고침) → `If-Match` PUT(412 도 같은 처리) · 초안은 (id, version) 에 묶여 행·버전이 바뀌면 저절로 버려짐. 이름·조직 편집 다이얼로그는 남고 안내도 남는다(같은 PUT). ⓔ = 초안 「규약 핀」 행 = 점선 칩 + 칩 안 「예정」 + 행 끝 「승격 시 head 버전으로 핀합니다」(없으면 「오버레이가 참조하는 규약이 없습니다」) · 라이브/은퇴 = 실선 `이름@v{n}`(없으면 「핀된 규약이 없습니다」) · 색 구분 없음(WCAG). e2e protocols 2/2(만든 뒤 카드 자동 열림 → 인라인 240 → 안내 「제자리」 → 저장 → 목록 v1 · 카드 240) + solutions 2/2. **e2e 함정**: 방금 만든 행은 이미 선택돼 있어 같은 행을 또 누르면 토글로 닫힌다.
- **ⓕ 오버라이드 = 걸린 것 + 설비 응답 단계 + 「＋ 단계 오버라이드」** — 설비 카드는 Master 시안 손질 대상(#186 마감: 편집기 오버레이 탭 재편)이라 **손질본 반입 뒤**(Master 결정 #187). **→ #188**: 디자인 2차 요청 **C**(오버라이드 = 모든 단계 표 · 기준값/현재값 · 변경 표식 · 「기본값」 버튼 · 「비우면…」 문구 제거)가 이 항목을 덮는다 — C 회신 뒤 구현.
- 표 셀의 행 액션(연필·휴지통)은 공용 `CrudTable` 것이라 표준 템플릿 행에도 보인다 — 누르면 서버 409 토스트. 숨기려면 `CrudTable` 에 행별 액션 게이트가 필요(공용 변경이라 보류).
- `tests/test_support_gate.rs` 는 `--features test-support` 로 clippy 를 돌리면 기존 `expect_used` 3건이 걸린다(CI 는 그 조합을 안 돌려 무관 · 이번 변경과 무관).
- 도어 · 충전기 표준 현장 확정 — 시드 본문 교체는 마이그레이션 추가.
- ~~통일 규격 목록 계약(②) 이름~~ — ② 실사로 종결(서버 어휘 유지, 클라 빌더가 흡수).
