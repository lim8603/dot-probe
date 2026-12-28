# Architecture Decision Record — ADR-024

## ADR ID
`ADR-024`

## 제목
배경 / Map / 레이아웃 3층 명명 확정 — `layouts` 식별자 폐기

## 상태
Accepted

## 날짜
2026-07-18

---

## Context (맥락)

같은 대상을 가리키는 이름이 계층별로 **3중으로 분기**해 있다. #097 전체 흐름 코드리뷰가 이를 백로그 **D1**("layouts ↔ map ↔ 배경 3중명 ADR 결정")으로 등재했고, TASK-059(레이아웃 편집기) 착수 시점에 해소 판단이 필요해졌다.

현재 분기 상태:

| 계층 | 현행 표기 | 유래 |
|------|----------|------|
| UI 라벨 / SideNav | **배경** | #084 결정 — 역할 기반 명명(소스·표현 중립), `맵/CAD·도면·베이스맵` 폐기 |
| 캐노니컬 도메인 모델 | **Map (배경)** 애그리거트 | TASK-141(#087) domain_model v1.2 — "구 Layout 대체" 명시 |
| 서버 테이블 / 엔티티 / REST | **`layouts`** | migration `0002_create_layouts`(2026-03), ADR-020 이전 |
| 클라이언트 데이터 소스 | `/api/v1/layouts` | 위를 따름 |
| ia_map 데이터 소스 표기 | `/maps` (⚪ 신규 — 구 Layout 대체) | TASK-141 — **아직 구현 안 됨** |

즉 **캐노니컬 문서는 이미 `Map`으로 이행했으나 코드만 `layouts`에 남아 있고**, ia_map은 존재하지 않는 `/maps`를 가리키는 상태다. 여기에 "레이아웃"이라는 세 번째 단어가 **다른 것**(솔루션의 합성 결과, ADR-020)을 가리키며 공존한다.

TASK-059 편집기는 이 세 단어를 **한 화면에서 동시에** 다룬다(핀한 배경 위에 오버레이를 편집해 레이아웃을 만든다). 지금 정리하지 않으면 3중명이 편집기 코드에 한 번 더 굳는다.

## Decision Drivers (결정 요인)

- **의미가 실제로 다른 두 개념**(배경 = 전역 불변 마스터 / 레이아웃 = 솔루션의 합성)이 같은 식별자 `layout`을 공유하고 있어, 코드를 읽을 때 어느 쪽인지 문맥 추론이 필요하다.
- 캐노니컬 문서(domain_model v1.2 · ia_map v1.0 · ui_spec v2.0)가 이미 `Map`/"배경"으로 이행 완료 — **코드가 문서를 따라가지 못한 드리프트**이지, 열린 설계 논쟁이 아니다.
- 편집기(TASK-059) 및 후속(TASK-122 반사판 맵핑)이 이 이름을 대량으로 소비한다. 이행 비용은 시간이 갈수록 단조 증가한다.
- 리네임 비용은 현재 최저점: `layouts`를 소비하는 클라이언트 뷰가 **`BackgroundsView` 1개**뿐이고, 오버레이 스키마는 아직 존재하지 않는다.

## Options Considered (검토한 옵션)

### Option A: 3층 분리 명명 + 코드 리네임 (채택)
계층별 역할을 분리해 고정하고, 서버·클라 식별자를 `maps`로 이행한다.

### Option B: 명명만 결정, 리네임 이연 (미채택)
ADR로 이름만 박고 코드는 `layouts` 유지. → 문서-코드 드리프트가 지속되고, 편집기가 그 드리프트 위에 얹힌다. 이행 비용이 최저점인 시점을 놓친다.

### Option C: 전부 `layout`으로 통일 (미채택)
캐노니컬 3종(domain_model·ia_map·ui_spec)을 역방향 개정해야 하고, **"배경"과 "레이아웃"이 서로 다른 개념**이라는 ADR-020의 핵심 구분이 소멸한다.

---

## Decision (결정)

**3층 명명을 다음으로 확정하고, 서버·클라 식별자 `layouts`를 `maps`로 리네임한다.**

| 층 | 용어 | 적용 범위 | 가리키는 것 |
|----|------|----------|------------|
| **UI 라벨(한국어)** | **배경** | SideNav·화면 제목·i18n 값·사용자 대면 문구 | 전역 기준정보 마스터 |
| **도메인·코드·API** | **`Map` / `maps`** | 애그리거트명·테이블·엔티티·REST 경로·타입·FK | 위와 동일 대상의 기술 식별자 |
| **합성 결과** | **레이아웃 / layout** | 솔루션 상세·편집기 화면명·라우트 `/solutions/:id/layout` | `[배경 핀 + 오버레이]`의 합성 (**별개 개념**) |

**규칙:**
1. `layout`이라는 식별자로 **배경을 가리키지 않는다.** `layout`은 합성에만 쓴다.
2. UI에 `Map`/`맵`을 노출하지 않는다 — 사용자에게는 항상 **"배경"**.
3. 영문 UI(en) 라벨은 `Background`, 중문(zh)은 `背景` — 기존 i18n 값 유지(변경 없음).
4. 폐기 어휘: `맵`, `CAD`(라벨로서), `도면`(라벨로서), `베이스맵`, 그리고 배경을 뜻하는 `layout`.

**리네임 범위(이번 이행):**
- 테이블 `layouts` → `maps`, `world_packs.layout_id` → `map_id`
- 엔티티 `entities/layouts.rs` → `entities/maps.rs`, `Layout`/`UpsertLayout` → `Map`/`UpsertMap`
- REST `/layouts`·`/layouts/{id}/world-packs` → `/maps`·`/maps/{id}/world-packs`
- openapi 재생성 → 클라 `generated.ts` → `BackgroundsView`·`useWorldPacks`·E2E 소비 지점

## Consequences (영향)

- **긍정**: 코드를 읽을 때 `map` = 배경 / `layout` = 합성이 문맥 없이 구분된다. ia_map v1.0의 `/maps` 표기가 실제와 일치하게 된다(현재는 미구현 참조). TASK-059가 올바른 이름 위에서 시작한다.
- **비용**: forward-only 마이그레이션 1건 + `MIGRATION_COUNT` bump + openapi/`generated.ts` 재생성 + 클라 1뷰·1훅·1 E2E 치환. 파괴적 API 변경이지만 **소비자가 자사 클라이언트뿐**이라 조정 대상이 없다.
- **하위호환 별칭 없음**: `/layouts`를 유지하는 alias 라우트를 두지 않는다. 두 이름이 공존하면 D1이 해소되지 않고 형태만 바뀐다.
- **UI 무변화**: 사용자 대면 문구는 이미 "배경"이므로 i18n 값 변경 없음. 변경은 전부 식별자 층.
- **문서**: `design_decisions_solution_client.md` §4(명명)에 3층 표를 반영. `ui_spec`·`domain_model`·`ia_map`은 이미 정합(개정 불요).

## 결정 범위 (Validity Boundary)

- 본 결정은 **Solution 서버의 배경 마스터**에 한정된다. World BC의 `WorldModel` IR 내부 명명(`GeometryLayer`/`SemanticLayer` 등)과 Run Bundle 매니페스트 용어는 대상이 아니다.
- ADR-014의 "bundle"(크레이트 빌드 단위)과 ADR-020의 "Run Bundle"은 기존대로 별개 어휘로 유지한다.

## 관련

- **D1** — #097 전체 흐름 코드리뷰 백로그(네이밍), 본 ADR로 해소
- ADR-020 — 배경(Map) 마스터 / 오버레이 소유 분리, "레이아웃 = 합성" 재프레이밍
- ADR-023 — 맵 렌더링 엔진(OpenLayers), TASK-059 기준
- `domain_model.md` v1.2 §Map(배경) 애그리거트 · `ia_map.md` v1.0(데이터 소스 `/maps`) · `design_decisions_solution_client.md` §4(#084 라벨 결정)
- TASK-059 레이아웃 편집기 — 본 결정의 첫 소비자
