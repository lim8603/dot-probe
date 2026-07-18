# Architecture Decision Record — ADR-023

## ADR ID
`ADR-023`

## 제목
맵 렌더링 엔진 선정 — OpenLayers (MapLibre GL JS 대체, 단일 엔진)

## 상태
Accepted

## 날짜
2026-07-18

---

## Context (맥락)

Probe 클라이언트의 맵 렌더링 엔진 결정에 문서화되지 않은 **반전(reversal)** 이력이 있었다.

- **개념설계 SDD §7.6.2 (2026-02-24)** 는 **OpenLayers 9+ 를 명시 선정**하고 MapLibre GL JS 를 "커스텀 CRS(비지리 좌표계) 지원 제한적, Mapbox Vector Tile 규격 전제"로 탈락시켰다. OpenLayers 선정 근거 = 미터 좌표계 **네이티브 지원**, 대형 이미지 타일링 최적화, Draw/Modify/Select 내장.
- 그러나 **캐노니컬 `tech_stack.md`(2026-03-31 스택 전면 확정 세션)** 는 정반대로 **MapLibre 채택**(OpenLayers 탈락 사유 = "WebGL 활용도 낮음, 벡터 타일 성능 열세")으로 뒤집었고, **이 반전에 ADR 이 없었다**. 맵 엔진 ADR 자체가 부재했다.
- 반전 결정일(2026-03-31, 커밋 2026-04-01)은 공개적으로 문서화된 Claude Code 품질 저하 구간(2026-03-04~04-20, 벤더 공식 포스트모템 2026-04-23) 중앙에 위치한다. tech_stack 의 OpenLayers 탈락 사유("벡터 타일 성능")는 우리 워크로드(비지리 미터 CRS 위 대형 래스터 CAD)와 어긋난다.

이 정합성 부재를 해소하기 위해 **TASK-138 맵 엔진 비교 스파이크**를 수행했다(격리된 dev 하네스, 두 모드: ① CRS·피라미드·오버레이·편집 정합 ② 성능 부하). 스파이크는 본 결정 확정 후 폐기했다.

## Decision Drivers (결정 요인)

- **비지리 미터 CRS**: CAD = 80,000×60,000px, 1px=1cm → 800×600m, 지리 좌표계가 아님.
- **CAD 편집기가 1급 기능**: 존·노드·링크·앵커·경로를 스냅·정밀 편집(TASK-059). 구현 복잡도의 무게중심.
- **무한 증설 맵 규모**: 대형 현장 = 노드 · 링크 수만 개 규모이며 지속 증설(상한 없음). → 뷰포트 컬링 또는 전부-부드러움이 제약.
- **통합/확장성**: 오버레이 메뉴·컨텍스트 메뉴·메시지 다이얼로그·이벤트 모델의 React/MUI 결합 용이성.
- **유지보수 비용**: 편집기와 모니터링이 기반(배경 타일·CRS·존/노드/링크/로봇 렌더)을 공유 → 단일 엔진이 유리.

## Options Considered (검토한 옵션)

### Option A: OpenLayers (채택)
- 장점: 비지리 미터 CRS **네이티브**(`Projection{units:'m'}`) · 커스텀 TileGrid z0~z9 네이티브 피라미드 · 편집 인터랙션 `Modify/Draw/Snap/Translate/Select` **내장** · `Overlay`+interaction 으로 컨텍스트 메뉴·다이얼로그·이벤트 1급 · Canvas2D 렌더러가 뷰포트 자동 컬링 · WebGL 레이어(`WebGLTile/WebGLPoints/WebGLVector`) 보유 · BSD-2.
- 단점: WebGL **벡터** 렌더러가 실험적 — 컬링 없는 render-all 시 피처 수 비례 비용(하단 벤치마크). 대규모 live 벡터는 명시적 컬링(bbox 전략) 또는 래스터 타일화 필요.

### Option B: MapLibre GL JS (미채택)
- 장점: 단일 WebGL 렌더러(래스터+벡터 전부 GPU) · 벡터 타일(MVT) 네이티브 → 뷰포트 컬링/무한 규모가 표준 파이프라인으로 해결 · render-all 최고 성능(하단 벤치마크) · BSD-3.
- 단점: EPSG:3857(웹 메르카토르) 전제 → 비지리 미터 CRS 를 **적도 평면 트릭**으로 우회(전 좌표가 위경도 변환층 상시 통과, 영구 마찰) · 우리 로컬 z0~z9 피라미드가 전역 그리드 z14~24 밴드로 밀림 · 편집 내장 없음(`maplibre-gl-draw` = 외부·지리 전제, cm 스냅/정밀 부적합).

### Option C: 분리 (편집기=OL, 모니터링=MapLibre) (미채택)
- 미채택 사유: 편집기와 모니터링이 기반을 공유하므로 공유 표면을 두 idiom·두 의존성·두 좌표 모델로 이중 구현/유지 → 시각·거동 불일치 + 버그 2배 + `MapRenderer` 실구현 2개. 그 대가는 모니터링 61 vs 47fps(둘 다 부드러움)뿐 — 유지보수 비용 대비 이득 없음.

## 벤치마크 근거 (TASK-138 스파이크, 2026-07-18)

절차적 합성 데이터(실 CAD·디스크 타일 없이 CRS·피라미드·렌더 경로 재현), 격리 하네스, Playwright 실측.

### ① 정합 (CRS·피라미드·오버레이·편집)

| 축 | OpenLayers | MapLibre |
|----|-----------|----------|
| 비지리 m 좌표 정확도(1px=1cm) | 네이티브, 왜곡 0 | 적도 트릭(왜곡 무시 가능하나 변환층 상시) |
| z0~z9 타일 피라미드 | 커스텀 TileGrid 네이티브 | 전역 그리드 z14~24 로 밀림 |
| 벡터 오버레이 정합 | 같은 m CRS 자동 | 위경도 변환 필요 |
| 편집 hit-test | Modify/Draw/Snap 내장 | 외부 plugin(지리 전제) |

### ② 성능 — 실규모(노드 40k·링크 30k·로봇 300, 오토팬), median fps

| 경로 | AOI 줌(뷰포트 ~64m, 실사용) | render-all(전체 확대, 비현실) |
|------|:---:|:---:|
| MapLibre (전부 WebGL) | **61** | 17 |
| OpenLayers WebGL + 뷰포트 컬링(bbox) | **47** | — |
| OpenLayers Canvas2D | **40** (렌더러 자동 컬링) | 9 |
| OpenLayers WebGL 컬링 없음 | 2 | 2 |

**해석**: "OL 이 느리다"는 인상은 오직 **컬링 없는 render-all**에서만 발생하는데, 이는 비현실 시나리오다. 실 아키텍처(ui_spec §5.2)는 정적 콘텐츠를 **래스터 타일 피라미드로 사전 렌더**(두 엔진 동등·부드러움)하고 동적 객체만 가벼운 벡터 오버레이로 얹는다. 이 패턴에서 OL 은 AOI 편집·모니터링 모두 40~47fps 로 충분히 부드럽다. MapLibre 가 raw live-벡터에서 앞서나(61 vs 47) 둘 다 usable 범위이며 결정적이지 않다.

## Decision (결정)

**맵 렌더링 엔진 = OpenLayers, 단일 엔진으로 편집기·모니터링 공통.**

Option B(MapLibre) 가 앞서는 유일 축(raw live-벡터 성능)은 (a) 정적 콘텐츠를 래스터 타일화하는 검증된·스펙화된 아키텍처가 엔진 무관하게 상쇄하고, (b) live 벡터 편집이 AOI 바운드라 OL 이 충분히 부드러우며, (c) 우리 시스템의 본질(비지리 CAD 편집기 + 모니터링)을 지배하는 CRS·편집·통합·유지보수 축에서 OL 이 결정적으로 우세하므로 무력화된다. 2026-03-31 의 MapLibre 선택은 품질 저하 구간의 미검증 직관 + "OL 은 WebGL/부드럽지 않다"는 오해에 근거했고, 본 스파이크 측정으로 반증됐다.

## Consequences (영향)

- `tech_stack.md` 맵 렌더링 기본 = MapLibre → **OpenLayers** 로 정정, "검토했으나 미채택" 표에 MapLibre 이관(탈락 사유 = 비지리 CRS 우회·편집 비내장), 본 ADR 포인터.
- 클라이언트 의존성: `maplibre-gl` 제거, `ol` 유지. `MapRenderer` 추상화의 실구현 = OpenLayers 단일.
- 렌더 아키텍처(ui_spec §5.2 유지): 정적 배경(CAD+레이아웃 그래프) = 서버 래스터 타일 피라미드 / 동적 로봇 = WebGLPoints 오버레이 / 편집 = OL Modify·Draw·Snap. 대규모 live 벡터가 필요한 화면은 bbox 컬링 또는 벡터 타일.
- 3D 확장(Three.js) 결정은 불변(별도 MapRenderer 구현).
- TASK-059(레이아웃 편집기)는 OpenLayers 기준으로 진행. TASK-138 Done, 스파이크 폐기.

## 결정 범위 (Validity Boundary) — 재평가 트리거

본 결정은 **실내 비지리 CAD 워크로드(미터 좌표계) + 편집 1급** 에 특정된다. "OpenLayers 가 언제나 우월"이 아니다. **지리 좌표계(WGS84/GPS, 실외) 워크로드가 도입되면 재평가한다** — 그 경우 MapLibre 가 유리해진다(네이티브 EPSG:3857 → 적도 트릭 불요, 전역 웹메르카토르 그리드 + MVT 가 표준, 베이스맵·지형·globe 생태계 우세). 즉 본 결정의 결정타(비지리 m CRS 네이티브)가 지리 워크로드에선 무효화되고 축이 뒤집힌다. `MapRenderer` 추상화를 유지하는 이유가 이 교체 경로 보존이다. 실외/혼합(실내+실외 GPS) AMR 도입 = 재평가 트리거.

## 기록 정정 (사실 정합)

- 본 문서 및 관련 코드·기록에는 직접 고객사명·국가·산업 특정을 넣지 않는다(익명화).

## 관련
- Requirement / Story: INT-005
- 관련 Milestone: MS-007
- 관련 Task: TASK-138(스파이크), TASK-059(편집기), TASK-060(관제 맵)
- 관련 문서: `tech_stack.md`, `ui_spec.md` §4·§5, `risk_register.md` RSK-014
