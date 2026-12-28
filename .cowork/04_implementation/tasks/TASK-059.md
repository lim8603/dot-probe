# TASK-059 — 레이아웃 편집기 (배경 핀 + 오버레이 편집)

> **문서 역할:** Instance (상세 Task 문서). registry 본문은 요약+이 문서 포인터. 진행 중 다세션 Task 라 분리 관리(재발방지 규칙 R2).

| 항목 | 내용 |
|------|------|
| Task ID | TASK-059 |
| 제목 | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) |
| 관련 Milestone | MS-007 Solution Client |
| 관련 Intent | INT-005 |
| 담당 | Lux |
| 상태 | **Done (#291)** — 잔여 주인 = PDF B8 · 오브젝트 스토리지 B10 · 발행 자산 고아 회수 B39 · 벽 통과 링크 검출 = TASK-165 S3 에서 끝남 〔닫기 전: **In Progress — 059A Done (#099) · 059B 스트림 A Done (#100) · 059B 스트림 B tracer Done (#107)**〕 |
| 의존 | TASK-057, TASK-138(맵 엔진 스파이크 Done → ADR-023) |
| 근거 문서 | ui_spec §4 · ADR-020(하이브리드 배경+오버레이) · ADR-023(OpenLayers) · ADR-024(배경/`Map`/레이아웃 3층 명명) · **ADR-028(배경 임포트 파이프라인)** |

---

## 개요

편집기 = **참조한 배경(전역 마스터) 로드 위에 오버레이(노드·링크·경로·앵커·설비·존) 편집**. 배경(CAD+CRS)은 기준정보 맵 마스터(전역·버전·불변), 오버레이는 솔루션 소유. 엔진 = OpenLayers 단일(ADR-023, 네이티브 m CRS + `Modify/Draw/Snap` 내장, 배경=래스터 타일 피라미드).

---

## 완료분

### 059A — tracer (Done #099, 5커밋)

- **서버** `overlays`(migration 0020): 단일 문서 GET/PUT + ETag + draft 전용 SQL 가드 + 구조검증 422. 행 없음 = version 0 빈 오버레이(GET이 행 생성 안 함).
- **클라** `features/layout/*`: m CRS 투영(`Projection{units:'m'}`) · 타일 피라미드 해상도 배열 파생 · **존 폴리곤 Draw/Modify/Snap**(내장) · Command Pattern Undo/Redo 100단계(ui_spec §4 스냅샷 기각 준수) · 5패널 셸 · RBAC 읽기전용 · i18n 3언어 · 라우트 `/solutions/:id/layout`(lazy, 메인 번들 분리).
- **브라우저 구동이 발견한 실결함 3건 수정**: setState 업데이터 안 setState → redo 이중적용(useReducer 원자화) · 그리기 완료 더블클릭 후행 click이 존 선택 해제(OL `singleclick`) · Undo/Redo 접근성 이름 부재(aria-label).
- 검증: 서버 실DB 72 · 클라 vitest 67 · E2E 19/19.

### 059B 스트림 A — 오버레이 도구 확장 (Done #100, 3커밋 `17f873a`·`f5e851e`·`cd3f0de`)

- **overlay 스키마 5종** = `probe_world::entity` 캐노니컬 준수(RouteNode/RouteLink/Anchor/Equipment — 합성 시 필드 변환 0). 파서 = 끊어진 링크 drop·미지 키 보존.
- **서버 구조검증 확장**: 노드 position·앵커/설비 pose·링크 from/to **교차참조 422**(끊어진 링크)·방향 3종·음수 speed_limit/cost 거부.
- **명령 컬렉션 제네릭** + **batch**(`deleteNodeCommand` — 딸린 링크 동반 삭제, 링크 index를 순차 시뮬레이션으로 기록해 undo 1회 정확 복원).
- **캔버스**: 레이어 8종 · 링크 선 = 노드 위치 **파생 채널**(드래그 즉시 추종, renderKey 무관) · 방향 화살표(중점) · Draw Point 배치 · 링크 2클릭 연결(`singleclick`+pending ref) · 측정(LineString 2점, 읽기 전용 허용) · 미니맵(OL `OverviewMap`, 소스 공유).
- **뷰**: 도구 5종 활성(노드 `N`·링크 `L`·앵커 `A`·설비 `E`·측정 `M`, 좌표계 `C`만 잠금=스트림 B) · 선택 일반화({kind,id}) · 속성 패널 4종 · 레이어 가시성 토글 · 설비 타입 서버 유래(`GET /equipment-types` 세션 캐시, 목록 밖 값 원문 유지=058C 규칙).
- 검증: 서버 실DB 74 · 클라 vitest 79 · E2E 21/21.

---

### 059B 스트림 B — 배경 파이프라인 tracer (Done #107, ADR-028)

종단 관통 슬라이스: **DXF 업로드 → 레이어 매핑 → CRS → 타일 발행 → 편집기가 실제 배경을 깔고 뜬다.**

- **결정(ADR-028)**: 파싱·렌더·해시 **전부 서버**(클라 WASM 기각 — 해시 산출 주체 단일화가 ADR-020 콘텐츠 주소화의 전제) · 자산 = **파일시스템 + DB 메타** · `MapVersion` 실체화.
- **서버**: migration 0023 `map_versions` · `cad/parse.rs`(dxf 크레이트, 레이어 인벤토리 + 선분 평탄화, 이름순·고정 각도 tessellation = 결정론) · `cad/tiles.rs`(tiny-skia, **희소** 피라미드 + 격자 순회 + 빈 타일 스킵 + 현장 규모가 정하는 깊이) · `entities/map_versions.rs`(스테이징 → 재파싱 발행 → 타일 서빙, 없는 타일 = 투명 PNG).
- **클라**: `BackgroundImportWizard` 4단계(시안 정합) · `BackgroundsView` 임포트 진입점 + 배경 버전 계보 · **extent 서버 유래 전환**(`DEFAULT_SITE_EXTENT` 800×600m 은 임포트 전 폴백으로만 잔존) · `LayoutCanvas` 타일 레이어(인증 tileLoadFunction, 다크 테마 반전).
- **좌표계 도구 `C`**: 활성화하지 않는다 — CRS 는 배경 버전에 고정되고 배경은 편집기에서 읽기 전용이라, 변경 = 기준정보에서 새 버전 발행. 툴팁을 "후속 제공"에서 **"기준정보 > 배경 임포트에서 설정"**으로 교체.
- **실행이 적발한 결함 2건**(둘 다 단위/통합 테스트가 못 잡음): ① 콘텐츠 해시 유일 인덱스가 **전역**이라 같은 도면을 다른 배경에 임포트할 수 없었다 → `(map_id, content_hash)`로 스코프 ② **`clone` 이 오버레이를 복사하지 않았다**(ADR-020 축 2 위반) — A3(#106)가 게이트를 오버레이 인지로 바꾼 뒤부터 복사본은 영영 승격 불가였다 → 같은 트랜잭션에서 복사 + 회귀 테스트.
- 검증: 서버 실DB 전 스위트 0 failed(map_versions 8 신규) · 클라 tsc·lint·vitest 89 · **E2E 23/23**(임포트 위저드 1종 신규).

### 잔여 — 스트림 B 심화

- **비동기 발행 + 진행 조회**(현재 발행은 동기 요청 1회 — 위저드 체크리스트가 서버 단계별 진척을 반영하지 못한다).
- **PDF/PNG 래스터 임포트**(포맷 셀렉트에 자리만).
- **Layout Integrity 실검사** (route graph 도달불가 노드 — 현행 게이트는 핀 팩 + 오버레이 구조 재검증까지, A3 #106).
- 스테이징 고아 파일 정리(janitor) · 배경 버전 삭제 시 자산 회수 · 오브젝트 스토리지 이관.

---

## 관련 세션 로그

- #099 (session_2026-07-18_*, 059A) · #100 (059B-A) · #101 (임포트 위저드 시안 리뷰) · #102 (extent 이월 확정).
- 명명/축 이력: ADR-024(3층 명명) · ZoneTaxonomy 운영용도축 개정(#099→#102 정합).
