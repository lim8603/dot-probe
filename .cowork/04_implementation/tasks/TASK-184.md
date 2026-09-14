# TASK-184 — 링크는 방향 하나다 (ADR-072)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#200)** — S1~S4 |
| 담당 | Forge + Lux |
| Milestone | MS-005 · MS-007 |
| Intent | INT-005 |
| ADR | [ADR-072](../../03_design_artifacts/adrs/ADR-072_A_Link_Has_One_Direction.md) · ADR-067(동결 월드팩) · ADR-068(운영 오버라이드) |
| 후행 | 디자인 4차 M16(링크 카드 · 반대 방향 링크 쌍의 맵 표현 = 질문 B) |

## 구조

```mermaid
flowchart LR
  ED["편집기<br/>링크 그리기 = 한 방향"] -->|PUT overlay| OV[("overlays.data.links<br/>id · from · to · speed_limit · cost · enabled")]
  MIG["0066 이행"] -->|옛 링크 펼침 · 오버라이드 행 복제| OV
  OV -->|승격 · IR 조립 pass-through| WP[("world_packs.world_ir<br/>동결 — 고치지 않는다")]
  WP -->|InitFleet| FJ
  EX["예제 · 외부 IR"] --> FJ
  subgraph PW["probe-world"]
    FJ["WorldModel::from_json"] --> LG{"옛 direction?"}
    LG -->|Bidirectional| SP["둘로 펼침<br/>id · id~r"]
    LG -->|Backward| SW["from · to 뒤집음"]
    LG -->|없음 · Forward| KP["그대로"]
    SP --> RG["RouteGraph<br/>from → to 간선 하나"]
    SW --> RG
    KP --> RG
  end
```

## 구현 결정

| # | 결정 | 왜 |
|---|---|---|
| D1 | `RouteLink` 에서 `direction` 을 걷고 `Direction` enum 을 은퇴시킨다 | ADR-072 결정 1 |
| D2 | **옛 입력은 한 자리에서 읽는다** — `NavigationLayer.route_links` 역직렬화가 옛 `direction` 을 받아 펼친다. 쓰기는 늘 새 모양 | 동결 월드팩(ADR-067) · 예제 · 외부 IR 이 모두 `from_json` 을 지난다. 동결 팩은 고쳐 쓰지 않으므로 읽는 쪽이 옛 모양을 알아야 한다 |
| D3 | 역방향 id = **`{id}~r`**(결정적) | 동결 팩을 읽을 때와 0066 이행이 **같은 id** 를 만들어야 라이브 운영 오버라이드가 양쪽 방향에 맞는다 |
| D4 | 오버레이 저장에 링크 `direction` 이 오면 **422** | 조용히 버리면 양방향 링크가 한 방향으로 줄어든다 |
| D5 | **0066** — `overlays.data.links` 펼침 · 뒤집음 · 키 제거 + `version + 1` · `solution_overrides`(kind = `link`)가 옛 양방향 링크를 가리키면 `~r` 행 복제 | ADR-072 결정 3 · 「구현 때 확인」 둘 |
| D6 | 화면 — 링크 방향 칸 제거 · 화살표는 늘 from → to · 반대 링크 쌍의 맵 표현은 디자인 회신(질문 B)까지 같은 선에 화살표 둘 | 디자인 4차 M16 |

범위 밖 — 노드 제약 `bidirectional`(다른 칸 · 뜻 확인은 따로) · 컨베이어 `transfer_direction`(설비 종류 속성 · 무관).

〔Master #200 교정〕 처음에는 `RouteLink` 를 링크 하나 단위로 읽을 때 옛 `Bidirectional` 을 **오류로 거절**하는 장치(`try_from`)도 두었다. Master 물음 「애초에 없는 건데 무슨 오류야?」 → 링크를 데이터에서 읽는 자리는 `route_links` 목록 하나뿐이고 단독으로 읽는 코드는 테스트에만 있었다 → 장치를 걷고 **목록 한 자리의 변환만** 남겼다.

## 실측

- 개발 DB(이행 전) — 옛 양방향 링크 **32개**(오버레이 2개) · 링크 오버라이드 1개(라이브 · 가리키는 링크가 그 오버레이에 없는 **고아 행** → 이행 뒤에도 1개가 맞다).
- 편집기가 링크를 뒤집는 대신 `Backward` 로 방향을 바꿔 왔다(결함 검사 주석) — 이행이 `Backward` 를 뒤집어 저장한다.

## 슬라이스

| # | 범위 | 상태 |
|---|---|---|
| S1 | core — probe-world 계약 · 옛 입력 펼침 · `RouteGraph` 한 방향 · A* 플러그인 · Fleet · probe-tests · `deploy/examples/demo-world.ir.json` 새 모양 | **Done** — probe-world 207 · astar · probe-tests · fleet 전부 통과 |
| S2 | solution — 링크 검증(D4) · 그래프 결함 검사 · IR 키 · 0066(D5) · openapi · 테스트(이행 SQL 재실행으로 옛 모양 → 새 모양 · 오버라이드 복제) | **Done** — default **300** · test-support **309**(각 +1 = 이행 테스트) |
| S3 | client — `OverlayLink` · 편집기 기본값 · 방향 콤보 제거 · 캔버스 화살표 · 관제 팝업 · 로케일 3벌 · vitest · e2e | **Done** — tsc · eslint 0 · vitest 293 |
| S4 | 게이트 — fmt · clippy · 워크스페이스 · tsc · eslint · vitest · e2e(layout-editor · fleet-monitor) | **Done** — fmt 0 · clippy 0(워크스페이스 + `serve` 셋) · e2e 전체 = 98 통과 · 1 skip · 실패 3 → `layout-editor` 1건은 **옛 계약 단언**(방향 콤보가 보여야 한다)이라 테스트를 고쳐 재실행 37/37 · 남은 2 = `sw-packages`(로컬 전제 미충족 · #199 와 같음) |

## 개발 DB 이행 실측 (0066)

| | 이행 전 | 이행 후 |
|---|---|---|
| 마이그레이션 | 65 | 66 |
| `direction` 을 든 링크 | 32(양방향) | 0 |
| 역방향 반쪽 `~r` | 0 | 32 |
| 링크 오버라이드 | 1(고아) | 1 |
