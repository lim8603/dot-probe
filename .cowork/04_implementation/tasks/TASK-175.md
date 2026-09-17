# TASK-175 — 배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#205)** — S0 서버 계약(#188) · S1 화면 골격 + 보정 · S2 벡터 편집 · S3 끝에서 끝 e2e(#205). 남긴 것 = B68(래스터 보정 발행 경로) · 위저드 회전 칸. 〔#195〕 3차 B 회신 수신. 시안 = 페이지 교체형 · 「편집기 닫기」 · 「저장」 하나 = `POST /maps/{id}/versions/vector` · 닫기 확인 · 상세 「파일로 새 버전」(임포트 전용). 계약 요청 2 = 둘 다 이미 있음(design-context §🎨 3차 B 📥) |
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
| S1 | 화면 골격 — `MapMasterDetail` 「편집」 진입 · `BackgroundEditorView`(캔버스 + 도구 열 + 속성 패널) · 벡터 미리보기(OL) · 「새 버전 발행」 다이얼로그(~~설명 필수~~ **#190 ADR-064 Amendment 1: 설명 없음** — 변경 목록 + 타일 안내 + 확인) — **보정 도구부터**(원점 집기 · 두 점 스케일 · 두 점 회전) | **Done (#205)** — 벡터 원본(DXF · probe-vec) · PNG 는 잠김(B68) |
| S2 | 벡터 편집 — 선분 추가/삭제/끝점 이동 · 레이어 이동/추가/삭제 · 스냅(격자·끝점) · 되돌리기 | **Done (#205)** + 버전 행 「편집」(6차 g) |
| S3 | e2e — DXF 임포트 v1 → 편집기에서 회전 보정 + 벽 추가 → 발행 v2(설명) → 솔루션 재핀 → 편집기 타일이 v2 | **Done (#205)** — `background-editor.spec` 셋: 보정 / 벡터 편집 + 버전 행 「편집」 / **끝점 끌기 → 저장 v2 → 솔루션 핀은 v1 그대로 → 「배경 업데이트」 재핀 → 레이아웃 편집기 타일이 v2 에서만 온다** |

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

## S1 실물 (#205)

```mermaid
flowchart LR
  subgraph 배경상세["BackgroundsView (기준정보 「배경」)"]
    OPEN["「편집기 열기」<br/>최신 버전 · PNG 면 잠김 + 사유"]
    FILE["「파일로 새 버전」<br/>임포트 위저드 전용 (D-B3)"]
  end
  subgraph 편집기["features/background (라우트 master/backgrounds/:id/editor · lazy)"]
    SRC["useMapVersionSource<br/>GET …/versions/{v}/source"]
    HIST["useBackgroundHistory<br/>스냅샷 {source, crs} · dirty = 출발 버전과 다름"]
    CRS["crs.ts<br/>applyCrs = 서버 apply 와 같은 식<br/>moveOrigin · rescale · rotateTo"]
    CAN["BackgroundCanvas (OL 벡터)<br/>선분 · 점선 겹쳐 보기 · 원점 표식 · 끝점 스냅"]
    SAVE["「저장」 확인 → POST …/versions/vector<br/>→ awaitMapVersionJob"]
  end
  OPEN --> SRC --> HIST --> CAN
  CRS --> HIST
  CAN -->|집은 점| CRS
  HIST --> SAVE -->|state: selectId · name · tab| 배경상세
```

- **보정 셋은 한 패널**(디자인 A 답). 원점 = 「맵에서 집기」 또는 X · Y 직접 입력(오프셋 그대로) · 스케일 = 두 점 집고 「실측」 · 회전 = θ 직접 입력 또는
  두 점 집고 「맞출 각도」(자리표시 = 가장 가까운 90° 배수). **두 점 보정은 첫 점을 제자리에 남긴다** — 배율 · 각도만 바꾸면 도면 원점 기준으로 움직여
  방금 맞춘 원점이 달아난다. θ 직접 입력은 그 값 하나만 바꾼다(칸 = 파라미터).
- **집은 점은 도면 좌표로 든다**(`invertCrs`) — 보정이 바뀌어도(되돌리기 포함) 같은 자리를 가리키고, 배율을 고친 뒤 「실측」 칸이 곧 검산이다.
- **끝점 스냅 10 px** — 픽셀만큼 빗나간 점으로 배율을 재면 그 오차가 현장 전체에 곱해진다(e2e 를 쓰다 드러남).
- **이력 = 스냅샷**(명령 아님) — 보정은 값 다섯 · 선분 배열은 불변 참조 공유라 싸다. S2 의 선분 편집도 같은 틀에 선다(`BackgroundDoc.source` 를 새 배열로).
- **겹쳐 보기 = 출발 버전의 CRS 로 같은 선분을 점선으로** — 타일을 쓰지 않는다(ADR-064 결정 5 · 발행 전에는 타일이 없다). 보정이 출발과 같으면 그릴 것이 없어 숨는다.
- **저장 다이얼로그** = 한 줄(「저장하면 v{n+1} …」) + 변경 목록(성분마다 「보정」 칩 한 줄) + 「타일은 저장 뒤 다시 생성됩니다」. 시안의 `z0 – z9 (10단계)` 줄은 뺐다 —
  새 extent 의 단계 수를 클라가 모른다(원천값 아님). 409(같은 내용의 버전이 이미 있다)는 경고 토스트로 가른다.
- **닫기** = 미저장이면 확인(「n건이 사라집니다」 · 위험색 「저장하지 않고 닫기」) + `beforeunload`. 저장소에 선례가 없던 물건이다.
- **복귀** = 같은 행을 다시 고르고 저장했으면 「버전」 탭. 선택이 URL 에 없어 `location.state` 로 넘기고, **목록이 페이지로 오므로 이름 필터를 함께 세운다**
  (e2e 가 잡음 — 필터가 풀리면 그 행이 첫 페이지에 없어 고를 것이 없었다).
- 공용 승격: `components/master/NumberField`(레이아웃 편집기 카드에서 옮김). `useMasterDetailSelection(items, initialId)`.
- 게이트: tsc/eslint 0 · vitest 322(+12 `crs.test.ts` — 서버 `apply` 와 같은 값 · 첫 점 고정 · 되돌려 같아지면 같은 보정) · e2e 18(backgrounds · background-editor(신설) · layout-editor) · 스크린샷 6.

## S2 실물 (#205)

- **편집기 문서 = id 를 가진 레이어 · 선분**(`backgroundDoc.ts`). 서버 문서는 선분이 레이어를 **배열 자리**로 가리키고 선분에 이름이 없다 — 편집 중에는 레이어가 지워지고
  선분이 드나들므로 둘 다 id 를 준다(출발 버전 = `L{i}` · `S{i}` · 새것 = `layer-n` · `segment-n`). 저장할 때만 자리 번호로 되돌린다(`toVectorSource` · 레이어 이름 다듬기 포함).
  **변경 세기는 id 맞대기**(`docChanges`) — 종류마다 한 줄(선분 추가 · 삭제 · 이동 · 레이어 옮김 / 레이어 추가 · 삭제 · 이름 · 분류 / 보정 셋). 고쳤다 되돌려 같아지면 미저장이 아니다 ·
  지운 레이어로 옮겨 둔 선분은 「삭제」로만 센다.
- **도구 넷 + 스냅 토글**(icon-map §4-b · `segment` = `Timeline` · `snap` = `GridOn` 을 배럴에 올림). 열면 「선택」이고, **겹쳐 보기는 도구에 물린다**(보정을 고르면 켜지고 다른 도구로 가면 꺼진다 ·
  머리 토글로 언제든 뒤집는다 — 디자인 B 답). 겹쳐 보기는 이제 **출발 문서 전체**(선분 + 보정)를 점선으로 그린다.
- **선택** = 선분 클릭(허용 6 px) → 굵은 선 + 끝점 손잡이 · 끝점 끌기(OL `Modify` · 가운데를 끌어 꺾는 것은 막음) · 패널에서 레이어 · 시작점 · 끝점(현장 m 로 읽고 쓰며 문서에는 도면 좌표로) · 길이 · 「선분 삭제」 · Delete 키.
- **선분** = 두 점(OL `Draw` `maxPoints: 2`) · 「그릴 레이어」 · Esc 취소. **스냅 = 끝점 · 변(OL `Snap`) 다음에 격자 0.1 m** — OL 의 `snap` / `unsnap` 사건으로 「붙었는가」를 알고,
  **붙지 않은 점만** 격자에 맞춘다(붙은 점을 격자로 밀면 도로 떨어진다). 찍은 점은 찍힌 순간의 맞춤으로 굳힌다.
- **레이어** = 실제 레이어를 그대로 늘어놓는다: 이름(서버 규칙 = 비어 있지 않음 · 다듬은 뒤 중복 없음 — 어긋나면 반영하지 않고 사유) · 개수 · **선 패턴 이름** · 분류(벽·구조물 / 도면 / 제외) ·
  숨김(화면 상태 — 문서가 아니다) · 추가 · 삭제(그 위의 선분이 함께 간다 · 마지막 레이어는 잠김 + 사유).
- **버전 행 「편집」**(디자인 6차 g) = `VersionTab.rowEdit` 자리(배경만 준다) → `…/editor?from=<version_id>` · PNG 행은 꺼진 아이콘 + 사유. 옛 버전에서 출발해도 저장은 **최신 다음 번호**다.
- 화면은 **보정이 바뀔 때만** 도면에 다시 맞춘다 — 선분을 고칠 때마다 화면이 움직이면 다음 점을 놓을 자리를 잃는다.
- 스크린샷이 잡은 결함 둘: ① 맞춤 기억(ref)이 **개발 모드의 재마운트**를 넘어 살아남아 새 지도가 맞춤을 건너뛰었다(도면이 화면 밖으로 잘림 → 지도 생성 때 기억을 지운다 · e2e 에 「열자마자 도면 전체가 캔버스 안」 단언)
  ② 첫 점을 찍은 직후의 미리보기 선이 (0, 0) 에서 출발했다(OL 은 첫 클릭에 같은 점 둘로 스케치를 연다 — 굳힐 값이 아직 없을 때의 초기값이 새어 나왔다 · 최종 선분은 맞았다).
- 게이트: tsc/eslint 0 · vitest **330**(+8 `backgroundDoc.test.ts`) · e2e **27**(backgrounds · background-editor 2 · layout-editor · protocols · work-instructions · job-templates) · 스크린샷 4(선택 · 그리는 중 · 레이어 · 다크).

### S2 가 남긴 것

- 여러 선분 고르기 · 상자 선택 · 선분 복제 · 직교 고정(Shift) — 요청에 없던 것이라 두지 않았다.
- 격자 간격은 0.1 m 고정이다(배경의 모눈 무늬는 장식이고 스냅 격자가 아니다) — 현장에서 간격을 바꿔야 하면 그때 설정으로.
- 큰 도면(수만 선분)에서는 문서가 바뀔 때마다 피처를 전부 다시 만든다 — 지금 픽스처로는 문제가 없고, 느려지면 바뀐 선분만 고치는 길로.

### S1 이 남긴 것

- **래스터(PNG) 보정 발행 경로가 서버에 없다(B68)** — 서버 문구는 「CRS 만 고칠 수 있다」인데 `…/versions/vector` 는 선분 문서를 요구하고 `…/source` 는 PNG 에 422 다.
  그래서 S1 은 PNG 에서 「편집기 열기」를 잠그고 사유를 단다(시안의 「보정만」 모드는 계약이 선 뒤).
- ~~버전 행의 「편집」(6차 g)~~ → S2 에 섰다.
- 임포트 위저드 CRS 단계의 회전 칸(위저드는 아직 `rotation_deg` 를 보내지 않는다 — 편집기가 그 일을 한다).
- ~~도구 열은 「보정」 하나~~ → S2 에 넷 + 스냅 토글.

## 이월 · 후속

- ~~S1 화면은 디자인 B 회신 뒤 · 위저드 `description` 필수 전환~~ → S1 Done(#205) · 설명 칸은 #190 에 폐지.
- 같은 해시로 두 배경(다른 `map_id`)에 발행하면 폴더는 `maps/{map_id}/{hash}` 라 공유되지 않는다 — 배경 간 공유는 범위 밖.
