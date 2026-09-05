# TASK-175 — 배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#188)** — ADR-064 **Accepted (#188)** · 시안 `BackgroundEditor.dc.html` 도착(#187) → **착수 가능** |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) |
| Intent | INT-005 |
| 선행 | [ADR-064](../../03_design_artifacts/adrs/ADR-064_Background_Authoring_Publishes_A_New_Version.md) Accepted · 0045 배경 버전 핀 Done (#187) · 디자인 시안(`design/design-context.md` §🎨 배경 에디터) |
| 후행 | 래스터 벡터화 · 원본 곡선 보존 · 버전 diff (ADR-064 후속 후보) |
| ADR | ADR-064 · ADR-028(발행 단위) · ADR-023(OpenLayers) |
| 유래 | 디자인 1차 수정 회신 마스터 요청 ⑦ + Master 범위 결정(#187: 벡터 편집 + 원점·스케일·회전 보정(보간) + 타일 재생성) |

---

## 배경

배경 버전을 만드는 길이 임포트 위저드 하나라 발행 전에 배경을 고칠 자리가 없다. 현장 도면은 늘 조금 틀린다(벽 누락 ·
원점 · 축 회전). ADR-064 가 저작을 **새 버전 발행**으로 정했다 — 0045 로 솔루션이 버전을 핀하므로 고쳐도 기존 솔루션은
움직이지 않는다.

## 슬라이스 (tracer 순)

| # | 범위 | 상태 |
|---|---|---|
| S0 | 서버 계약 — `CrsParams.rotation_deg` + 변환식 · `map_versions.description`(발행 필수, ⑥) · `source_format='probe-vec'` · `GET /maps/{id}/versions/{v}/source` · 발행 본문 변형(벡터 세트 + CRS + 설명) · 래스터 회전 리샘플(bilinear) · **되돌리기 = 복원 발행**(`POST /maps/{id}/versions/{v}/restore` → v{n+1} · ADR-065 결정 5) · **저장 폴더 = 콘텐츠 해시 기준 공유**(`storage_path` 를 해시로 · 같은 해시 버전은 폴더 공유 · 참조 0 일 때 삭제) + `idx_map_versions_map_content` 유일 인덱스 제거(Master #188 확인) · 테스트 | Planned |
| S1 | 화면 골격 — `MapMasterDetail` 「편집」 진입 · `BackgroundEditorView`(캔버스 + 도구 열 + 속성 패널) · 벡터 미리보기(OL) · 「새 버전 발행」 다이얼로그(설명 필수) — **보정 도구부터**(원점 집기 · 두 점 스케일 · 두 점 회전) | Planned |
| S2 | 벡터 편집 — 선분 추가/삭제/끝점 이동 · 레이어 이동/추가/삭제 · 스냅(격자·끝점) · 되돌리기 | Planned |
| S3 | e2e — DXF 임포트 v1 → 편집기에서 회전 보정 + 벽 추가 → 발행 v2(설명) → 솔루션 재핀 → 편집기 타일이 v2 | Planned |

## 경계

- 오버레이(존·노드·포트·설비)는 보지 않는다 — 레이아웃 편집기의 것.
- 래스터(PNG) 원본은 벡터 편집 대상이 아니다(보정 + 타일 재생성만).
- 임포트 위저드는 그대로 첫 버전을 만든다.

## 이월 · 후속

- (없음 — 착수 전)
