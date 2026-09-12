# TASK-175 — 배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#188)** — ADR-064 Accepted · **S0 서버 계약 Done (#188)** · **3차 B 회신 수신(#195)** → S1 착수 가능. 시안 = 페이지 교체형 · 「편집기 닫기」 · 「저장」 하나 = `POST /maps/{id}/versions/vector` · 닫기 확인 · 상세 「파일로 새 버전」(임포트 전용). 계약 요청 2 = 둘 다 이미 있음(design-context §🎨 3차 B 📥) |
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
| S0 | 서버 계약 — `CrsParams.rotation_deg` + 변환식 · ~~`map_versions.description`(발행 필수, ⑥)~~ **#191 폐지(0052 · ADR-064 Amendment 1 · 발행 본문에 설명 없음 · `restored_from`)** · `source_format='probe-vec'` · `GET /maps/{id}/versions/{v}/source` · 발행 본문 변형(벡터 세트 + CRS + 설명) · 래스터 회전 리샘플(bilinear) · **되돌리기 = 복원 발행**(`POST /maps/{id}/versions/{v}/restore` → v{n+1} · ADR-065 결정 5) · **저장 폴더 = 콘텐츠 해시 기준 공유**(`storage_path` 를 해시로 · 같은 해시 버전은 폴더 공유 · 참조 0 일 때 삭제) + `idx_map_versions_map_content` 유일 인덱스 제거(Master #188 확인) · 테스트 | **Done (#188)** |
| S1 | 화면 골격 — `MapMasterDetail` 「편집」 진입 · `BackgroundEditorView`(캔버스 + 도구 열 + 속성 패널) · 벡터 미리보기(OL) · 「새 버전 발행」 다이얼로그(~~설명 필수~~ **#190 ADR-064 Amendment 1: 설명 없음** — 변경 목록 + 타일 안내 + 확인) — **보정 도구부터**(원점 집기 · 두 점 스케일 · 두 점 회전) | Planned |
| S2 | 벡터 편집 — 선분 추가/삭제/끝점 이동 · 레이어 이동/추가/삭제 · 스냅(격자·끝점) · 되돌리기 | Planned |
| S3 | e2e — DXF 임포트 v1 → 편집기에서 회전 보정 + 벽 추가 → 발행 v2(설명) → 솔루션 재핀 → 편집기 타일이 v2 | Planned |

## 경계

- 오버레이(존·노드·포트·설비)는 보지 않는다 — 레이아웃 편집기의 것.
- 래스터(PNG) 원본은 벡터 편집 대상이 아니다(보정 + 타일 재생성만).
- 임포트 위저드는 그대로 첫 버전을 만든다.

## S0 실물 (#188)

- **0046** `map_versions.description` + `(map_id, content_hash)` 유일 인덱스 → 일반 인덱스(복원 발행이 같은 내용의 둘째 행을 만든다).
- **CRS 회전** `CrsParams.rotation_deg`(serde default 0 · 옛 행은 0 으로 읽힘) — 순서 = 단위 → y축 → 회전 → 원점. 래스터 extent = 네 모서리 외접 상자 ·
  래스터 타일 = 이미지→타일 아핀 하나(회전 포함)로 bilinear 패턴 채움(회전 사각형만 채워 Pad 번짐 방지) · 위저드 미리보기는 픽셀 항등 CRS.
- **발행 변형** `POST /maps/{id}/versions/vector`(`VectorSource{layers[{name, semantic}], segments[{layer, x1,y1,x2,y2}]}` + CRS + 설명 필수 → `probe-vec` ·
  정규화 JSON 이 원본 파일 `source.json` = 해시 입력) · `POST /maps/{id}/versions/blank`(W×H m → `frame` 레이어 4선분 · 설명 필수) · 둘 다 위저드와 같은 202 + 잡.
- **`GET /maps/{id}/versions/{v}/source`** → `MapVersionSource{source_format, source, crs, extent}` — DXF 는 저장본 파싱 + `layer_mapping` 시맨틱 재부착 · probe-vec 는 저장본 · PNG 는 422.
- **`POST /maps/{id}/versions/{v}/restore {description}`** → 201 새 행(version_no+1 · 같은 해시/폴더/CRS/타일) · 렌더 없음 · 최신 버전은 409 · 폴더 없으면 409.
- **삭제** = 같은 `storage_path` 를 쓰는 다른 버전이 있으면 파일을 남긴다 · 발행 잡은 폴더에 원본이 이미 있으면 다시 쓰지 않는다.
- ~~**위저드 발행의 `description` 은 이번엔 선택**(비면 NULL) — S1 이 위저드 발행 단계에 칸을 넣으면서 필수로 전환한다. 편집기 · 복원 경로는 필수.~~ **#190 폐지**(ADR-064 Amendment 1) — 어느 경로도 설명을 받지 않는다. 컬럼 제거 · `restored_from` · `maps.description` 은 TASK-176 배경 슬라이스가 만든다(0052 — 0050 은 #190 전역 설정).
- 테스트 `tests/map_versions.rs` +4(벡터 발행·소스 왕복·중복 409·설명 필수 / 빈 배경 / 복원 = v3(v1) · 행 3 · 폴더 공유 · v1 삭제 후 폴더 잔존 / DXF 소스 파싱 + 회전 90° extent 6×10) · `cad` 단위 +3.

## 이월 · 후속

- S1 화면(`MapMasterDetail` 「편집」 → `BackgroundEditorView` · 보정 도구 · 발행 다이얼로그)은 디자인 B 회신 뒤. 위저드 `description` 필수 전환도 S1.
- 같은 해시로 두 배경(다른 `map_id`)에 발행하면 폴더는 `maps/{map_id}/{hash}` 라 공유되지 않는다 — 배경 간 공유는 범위 밖.
