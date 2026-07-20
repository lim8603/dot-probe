# TASK-059 — 레이아웃 편집기 (배경 핀 + 오버레이 편집)

> **문서 역할:** Instance (상세 Task 문서). registry 본문은 요약+이 문서 포인터. 진행 중 다세션 Task 라 분리 관리(재발방지 규칙 R2).

| 항목 | 내용 |
|------|------|
| Task ID | TASK-059 |
| 제목 | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) |
| 관련 Milestone | MS-007 Solution Client |
| 관련 Intent | INT-005 |
| 담당 | Lux |
| 상태 | **In Progress — 059A Done (#099) · 059B 스트림 A Done (#100) · 059B 스트림 B 이월** |
| 의존 | TASK-057, TASK-138(맵 엔진 스파이크 Done → ADR-023) |
| 근거 문서 | ui_spec §4 · ADR-020(하이브리드 배경+오버레이) · ADR-023(OpenLayers) · ADR-024(배경/`Map`/레이아웃 3층 명명) |

---

## 개요

편집기 = **참조한 배경(전역 마스터) 로드 위에 오버레이(노드·링크·경로·앵커·장비·존) 편집**. 배경(CAD+CRS)은 기준정보 맵 마스터(전역·버전·불변), 오버레이는 솔루션 소유. 엔진 = OpenLayers 단일(ADR-023, 네이티브 m CRS + `Modify/Draw/Snap` 내장, 배경=래스터 타일 피라미드).

---

## 완료분

### 059A — tracer (Done #099, 5커밋)

- **서버** `overlays`(migration 0020): 단일 문서 GET/PUT + ETag + draft 전용 SQL 가드 + 구조검증 422. 행 없음 = version 0 빈 오버레이(GET이 행 생성 안 함).
- **클라** `features/layout/*`: m CRS 투영(`Projection{units:'m'}`) · 타일 피라미드 해상도 배열 파생 · **존 폴리곤 Draw/Modify/Snap**(내장) · Command Pattern Undo/Redo 100단계(ui_spec §4 스냅샷 기각 준수) · 5패널 셸 · RBAC 읽기전용 · i18n 3언어 · 라우트 `/solutions/:id/layout`(lazy, 메인 번들 분리).
- **브라우저 구동이 발견한 실결함 3건 수정**: setState 업데이터 안 setState → redo 이중적용(useReducer 원자화) · 그리기 완료 더블클릭 후행 click이 존 선택 해제(OL `singleclick`) · Undo/Redo 접근성 이름 부재(aria-label).
- 검증: 서버 실DB 72 · 클라 vitest 67 · E2E 19/19.

### 059B 스트림 A — 오버레이 도구 확장 (Done #100, 3커밋 `17f873a`·`f5e851e`·`cd3f0de`)

- **overlay 스키마 5종** = `probe_world::entity` 캐노니컬 준수(RouteNode/RouteLink/Anchor/Equipment — 합성 시 필드 변환 0). 파서 = 끊어진 링크 drop·미지 키 보존.
- **서버 구조검증 확장**: 노드 position·앵커/장비 pose·링크 from/to **교차참조 422**(끊어진 링크)·방향 3종·음수 speed_limit/cost 거부.
- **명령 컬렉션 제네릭** + **batch**(`deleteNodeCommand` — 딸린 링크 동반 삭제, 링크 index를 순차 시뮬레이션으로 기록해 undo 1회 정확 복원).
- **캔버스**: 레이어 8종 · 링크 선 = 노드 위치 **파생 채널**(드래그 즉시 추종, renderKey 무관) · 방향 화살표(중점) · Draw Point 배치 · 링크 2클릭 연결(`singleclick`+pending ref) · 측정(LineString 2점, 읽기 전용 허용) · 미니맵(OL `OverviewMap`, 소스 공유).
- **뷰**: 도구 5종 활성(노드 `N`·링크 `L`·앵커 `A`·장비 `E`·측정 `M`, 좌표계 `C`만 잠금=스트림 B) · 선택 일반화({kind,id}) · 속성 패널 4종 · 레이어 가시성 토글 · 장비 타입 서버 유래(`GET /equipment-types` 세션 캐시, 목록 밖 값 원문 유지=058C 규칙).
- 검증: 서버 실DB 74 · 클라 vitest 79 · E2E 21/21.

---

## 이월 — 059B 스트림 B (배경 파이프라인)

**착수 시 JIT 시안 선행** (임포트 UI 신규 패턴 — 임포트 위저드 시안 `BackgroundImportWizard` 는 #101 에서 리뷰 클린). **구현 확정 1건**(#102 브리핑): 일괄 지정 '나머지' = 미매핑 레이어만.

- **CAD/도면/BIM 임포트** (DXF 레이어 → 오버레이/존 매핑 UI).
- **타일 피라미드 생성 파이프라인** (배경 래스터 z0~z9).
- **CRS 설정 UI** (도구 `C` 활성화 — 현재 유일 잠금 도구).
- **배경 extent 서버 유래** (현재 800×600m 고정 → 서버 배경 메타에서).
- **Layout Integrity 실검사** (route graph 생겼으므로 도달불가 노드 검사 설계 가능 — promotion_gates.layout_integrity 실판정 연결).

---

## 관련 세션 로그

- #099 (session_2026-07-18_*, 059A) · #100 (059B-A) · #101 (임포트 위저드 시안 리뷰) · #102 (extent 이월 확정).
- 명명/축 이력: ADR-024(3층 명명) · ZoneTaxonomy 운영용도축 개정(#099→#102 정합).
