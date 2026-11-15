# ADR-075 — 승격 게이트는 검사 목록이다

## ADR ID
`ADR-075`

## 제목
승격 게이트의 기록은 **다섯 칸이 아니라 검사 목록**이고, 항목마다 결과는 **통과 · 실패 · 미실행 · 예외** 넷 중 하나다.
검사 항목은 **현장 규칙**(Master #209 목록)에서 오고, 판정 재료가 없는 항목은 초록불이 아니라 「미실행」으로 선다.

## 상태
**다른 ADR 이 정정한 결정이 있다** — ADR-097 · ADR-105. 정정된 자리에는 그 줄에 표지가 있다 — 첫 판의 문장보다 표지를 따른다.

**Accepted (#209)** — Master 결정. 축 1(무엇을 막는가)은 Master 가 현장 경험으로 목록을 주었고, 축 2(못 검사하는 칸의
표시)는 「미실행」 상태로 승인했다. **기록을 목록 모양으로 바꾸는 것**은 AI 제안이다 — 항목이 열여덟이라 다섯 칸에 담기지
않는다(§대안 참조). ADR-020 §4 의 「5개 축」은 이 ADR 로 **다섯 그룹**이 된다(ADR-020 Amendment 2026-09-21).

## 날짜
2026-09-21

## 맥락

`promotion_gates` 는 bool 다섯(`replay` · `benchmark` · `contract_test` · `compatibility` · `layout_integrity`) + 실패
사유 문자열 하나다. `promote` 가 앞 셋을 **무조건 `true`** 로 쓴다(`solutions.rs` — *"vacuously true — their engines are
MS-006 scope"*). 화면에는 다섯 초록불이 뜨는데 셋은 아무것도 보지 않는다. Master 가 #141 에 *"게이트 체크 내용을 심도있게
논의한 적이 없으니 논의 후 결정"* 으로 남겼고, #209 에 그 논의를 했다.

논의에서 드러난 것 둘 —

1. **실검사는 두 칸 안에서 계속 자라 왔다.** Layout Integrity 한 칸이 오버레이 구조 검증 · 라우트 그래프 강연결 · 배경 핀
   발행 여부 · 월드 IR 조립 · 접점 없는 포트 · 통신 ID 없는 RF 포트를 다 든다. Compatibility 한 칸이 SW 패키지 · 규약 ·
   작업지시서 · 작업양식 · SW 릴리즈 핀 해석을 다 든다. 실패 사유는 문자열 한 칸으로 눌린다.
2. **현장이 막고 싶은 것은 열여덟 가지다**(§검사 카탈로그). 다섯 칸에 넣으면 한 칸에 예닐곱이 들어가고, 어느 것이
   떨어졌는지는 또 문자열 한 줄이 말해야 한다.

그리고 실사(#209)가 확인한 사실 — **로봇 치수(`width_mm` · `depth_mm` · `height_mm`)는 저장만 되고 읽는 코드가 없다.**
회전 반경 · 적재 시 풋프린트 · 배터리 용량/소비 · 교체장치 종류는 칸 자체가 없다. 즉 Master 가 물은 *"이런 설정들은
제대로 체크된 적이 있는지"* 의 답은 **없다** 이다.

## 결정

1. **게이트 기록 = 검사 목록.** `promotion_gates.checks` JSONB — `[{ key, group, severity, status, detail }]`. bool 다섯 칸과
   `layout_integrity_detail` 은 은퇴하고, 마이그레이션 0075 가 옛 행을 목록으로 옮긴다(값을 버리지 않는다).
2. **상태 넷.** `passed` · `failed` · `skipped`(미실행 — 엔진이나 재료가 없다 · `detail` 에 왜 못 봤는지 적는다) ·
   `waived`(예외 — 이 솔루션에서 이 항목만 · 사유 필수). **통과 규칙 = `force_approved` 이거나, 차단 항목 중 `failed` 가
   없다.** `skipped` 는 통과를 막지 않되 초록으로 그리지 않는다.
3. **심각도 둘.** `blocking`(차단) · `advisory`(경고 — 표시만, 통과를 막지 않는다). 항목마다 카탈로그가 고정한다.
4. **예외는 항목 단위.** `solutions.gate_waivers` JSONB — `[{ key, reason, waived_by, waived_at }]`. Master 의 *"옵션으로 예외
   허용"* 이 이것이다(좁은 링크 하나 때문에 게이트 전체를 강제 승인하지 않는다). `force_approved` 는 전체 예외로 남는다
   (BR-SOL-03 그대로).
5. **그룹 다섯** = `composition`(구성) · `route_graph`(경로 그래프) · `geometry`(기하) · `ports_instructions`(포트 · 지시서) ·
   `simulation`(시뮬레이션). J6 체크리스트의 다섯 칸이 이 다섯 그룹이 된다 — 칸 하나가 그룹 하나를 펼친다.
6. **검사는 보강본 위에서 한다.** 오버레이 저장본은 포트 파생 키를 벗기므로(`DERIVED_PORT_KEYS`) 포트를 보는 검사는
   `enriched_overlay` 를 읽는다(안 그러면 조용히 전부 통과한다 — 기존 RF 게이트가 같은 이유로 그렇게 한다).
7. **재료가 없는 항목은 재료부터.** 회전 반경 · 적재 풋프린트 · 링크 폭 · 배터리 수치 · 솔루션의 운반물 선언은 각각
   슬라이스에서 따로 결정한다(칸 신설은 계산으로 구할 수 없을 때만 — 적재 풋프린트는 운반물 치수 + 슬롯에서 먼저 계산해 본다).
   재료가 오기 전까지 그 항목은 `skipped` 이고 사유가 「재료 없음」이다.

## 검사 카탈로그 (Master #209 · 그룹 · 심각도 · 재료)

| key | 무엇을 막는가 | 그룹 | 심각도 | 판정 재료 (#209 실사) |
|---|---|---|---|---|
| `robots_assigned` | 배정 로봇 0대 | 구성 | 차단 | ✓ `robot_assignments` — **S1 ✅ (#209)** |
| `robots_fit_nodes` | 로봇 수 > 켜진 노드 수 | 구성 | 차단 | ✓ 배정 + `nodes[]` `enabled` — **S1 ✅** |
| `chargers_enough` | 충전기가 터무니없이 부족 | 구성 | 경고 | ✓ `Charger` 배치 수 · 로봇 수 · 비율 = 설정 `gate.charger_ratio`(기본 0.3 · Master #209) — **S1 ✅** |
| `payload_handling_covered` | 선언한 운반물을 나를 로봇이 배정에 없다 — 팔레트(`fork_stacked`) 는 `forklift` 종류, 그 밖은 적재 자리(`payload_slots`) 있는 모델 | 구성 | 차단 | ✓ **S3 ✅ (#210)** — 선언 = `solutions.payload_ids`(0078) · 운반물 `handling` · 모델 `robot_kind` · `payload_slots` 셀 수. 선언 없음 · 적재 방식 없음 = `skipped`. 슬롯 종류 어휘는 세우지 않았다 — 종류(`forklift`)와 슬롯 유무가 이미 재료다 |
| `payload_weight_set` | 선언한 운반물에 무게가 없다 — 로봇은 총중량으로 가감속을 정하고 정격 초과도 무게로 판정한다(ADR-099 D3 · ADR-086 D4) | 구성 | 차단 | ✓ #336 TASK-230 S1c — 선언 = `solutions.payload_ids` · 운반물 `weight_kg`. 선언 없음 = `skipped`. 메시지 코드(ADR-076) `gate.payload_weight_missing` · `gate.payloads_not_declared`. 로봇의 「무게 모름 = 정격」은 2차 방어로만 남는다 |
| `payload_tipping_computable` | 선언한 운반물에 넘어짐 한계를 계산할 길이 · 폭 · 높이(또는 무게 중심 높이)가 없다 — 없으면 로봇은 그 짐의 넘어짐 없이 다른 한계로만 달리고, 차체 옆 넘어짐에서도 그 짐이 빠진다(ADR-099 D3 「계산할 수 없음」) | 구성 | 경고 | ✓ #340 TASK-230 S1d 둘째 조각 — 입력 = 커널 `probe_motion` 의 짐 넘어짐 · 차체 넘어짐이 읽는 칸과 같다. 넘어지지 않는 짐(고정 지그)은 일부러 비울 수 있어 경고. 선언 없음 = `skipped`. 메시지 코드 `gate.payload_size_missing` · `gate.payloads_not_declared` |
| `model_tipping_computable` | 짐을 싣는 배정 모델(켜진 슬롯 · 포크)에 지지 폭 · 적재면 높이 · 차체 무게 중심 높이 중 하나가 없다 — 없으면 로봇은 짐을 싣고 옆으로 넘어지는 한계를 계산하지 않는다(ADR-099 D3) | 구성 | 경고 | ✓ #340 — 배정 대수 0 · 싣지 않는 모델은 묻지 않음. 선언 없음 = `skipped`(`gate.payloads_not_declared`) · 싣는 모델 없음 = `skipped`(`gate.no_carrying_model`). 실패 코드 `gate.model_stance_missing` |
| `deviation_limits_set` | 배정된 로봇 모델에 주행 이탈 감시 문턱(선까지 거리 · 헤딩 오차)이 비어 있다 — 비면 로봇이 이탈을 감시할 기준이 없다 | 구성 | 차단 | ✓ #315 `7abbb5c5`(로봇 모델 `path_deviation_mm` · `heading_deviation_deg` · 마이그레이션 0105 · 배정된 주행 모델만 · 팔 종류는 묻지 않음 · TASK-222 S8 · #314 Master 「권고대로」 — 문턱의 정본은 Solution 로봇 모델이고 로봇은 InitRobot · SyncRobot 으로 받는다 · ADR-085 §#310 T7 · ADR-088 D1) |
| `battery_swap_enough` | 배터리 교체장치의 예비 배터리 수량 | 구성 | 경고 | ✓ **S4 ✅ (#211)** — Master 공식 = 정상 상태 순환 모델: 로봇 모델 `runtime_min` · `charge_time_min`(0079) · `SwapStation` 타입 스펙 `spare_batteries`(개체 `properties` 가 덮어쓴다) · 필요 예비 = ⌈Σ 배정 수 × 충전 시간 ÷ 가동 시간⌉. 교체장치 없음 = `skipped`(충전 방식 — `chargers_enough` 가 대신) · 시간값 · 예비 수 없음 = `skipped`(무엇을 입력할지 이름으로) |
| `route_connected` | 막다른 길 · 들어가면 못 나오는 길 | 경로 그래프 | 차단 | ✓ `route_graph_defect` — **S1 ✅** SCC · 고립/출구 없음/진입 없음/오가지 못함 |
| `links_unique` | 같은 노드쌍에 링크 둘(겹쳐서 눈에 안 보인다) | 경로 그래프 | 차단 | ✓ `links[].from/to` — **S1 ✅** |
| `link_speed_positive` | 링크 속도 0 | 경로 그래프 | 차단 | ✓ `speed_limit`(`None` = 미지정 = 통과) — **S1 ✅** |
| `links_not_crossing` | 링크가 기하적으로 겹침 | 경로 그래프 | 경고 | ✓ 노드 좌표 — **S1 ✅** 교차 · T 접합 · 공선 겹침(노드 공유 시 겹침만) |
| `port_reachable` | 포트별 명령이 가능한데 (단방향이라) 길이 없다 | 경로 그래프 | 차단 | ✓ 접점 노드 꺼짐 · 들어오는 링크 0 을 포트 이름으로 — **S1 ✅** |
| `wait_nodes_enough` | 대기 가능 노드 < 배정 로봇 수 | 경로 그래프 | 경고 | ✓ **S3 ✅ (#210)** — 켜진 `service_point` 노드 ∪ 켜진 `wait` 존 안의 켜진 노드. 편집기 왕복 손실은 노드 카드 「정비 · 대기 지점」 스위치로 수리 |
| `evasion_space` | 회피 링크인데 회피 공간이 없다 | 경로 그래프 | 차단 | ✗ 회피 링크 개념 없음(ADR-072 는 일반 링크 둘로) — MS-006 / TASK-134 |
| `push_chain_finite` | 진행 중 밀기가 꼬리물기 → 무한 이동 | 경로 그래프 | 차단 | ✗ ~~밀기 개념 없음(`TrafficDecision` = Grant · Deny · Wait)~~ **밀기는 ADR-097(#328)이 구역 점유 막힘에만 세웠다 — 이 검사는 ADR-097 D5 대로 보류**(#350 정정) — TASK-134 |
| ~~`link_fits_two_robots`~~ | ~~링크 길이 < 가장 넓은 로봇 둘이 양 끝에 선 폭~~ | 기하 | — | **은퇴(#390 · ADR-105 D4)** — 아래 `node_pairs_settled` 가 대신한다(링크로 이어진 쌍은 간섭 쌍의 한 경우). 옛 키 예외는 옮기지 않는다 · 옛 판정 기록은 키 그대로 남는다 |
| `node_pairs_settled` | 서거나 도는 로봇끼리 필드가 몸에 닿는 노드 쌍 중 관제가 함께 잡아도 풀리지 않는 것 — ① 같은 설비의 두 포트 노드(접점 · 막다른 접점의 진입 노드) ② 한쪽에 선 로봇이 짝을 막으면 끊기는 길 | 기하 | 차단(예외) | ✓ **#390 ✅** `gate_node_pairs` — 간섭 쌍 = `probe_world::interfering_pairs`(관제와 같은 계산) · 모든 배정 모델이 모든 링크 · 적재 봉투 · 옆 여유 = `robot_models.field_side_margin_mm` · ② = 짝의 앞 노드마다 짝의 뒤 노드에 닿는지(서 있는 노드 자체가 막는 길은 제외) |
| `node_pairs_held_together` | 관제가 하나로 잡는 간섭 노드 쌍(두 노드를 동시에 못 씀 = 용량) | 기하 | 경고 | ✓ **#390 ✅** 같은 모듈 · 쌍마다 간격 · 모델 |
| `parallel_links_spaced` | 병렬 링크 간격 < 로봇 폭(교행 위험) | 기하 | 차단(예외) | ✓ 좌표 · 로봇 폭 — **S2 ✅** · **S3 ✅** 적재 봉투 |
| `two_way_link_wide` | 교행(역링크 쌍)인데 폭이 좁다 | 기하 | 차단(예외) | ✓ 링크 카드 `width` → 배경 벽 자동 → 미상은 `skipped` — **S2 ✅** |
| `turning_radius_fits` | 회전 반경이 링크 꺾임을 못 돈다 | 기하 | 차단(예외) | ✓ `turning_radius_mm`(0077 · 조향식) × 꺾임 `R·tan(θ/2)` — **S2 ✅** |
| `curves_above_radius_floor` | 곡선 링크가 배정 모델이 따라가지 못할 만큼 급하게 굽는다(거의 멈추며 도는 머리핀) | 기하 | 차단 | ✓ #327(로봇 모델 `curve_radius_floor_mm` · 마이그레이션 0106 · 기본 50 mm · 배정 모델 하한 중 최대 · 반경 = 커널 참 최소 반경 · 도크 링크 제외 · Master 결정 · ADR-096 D7 개정) |
| `loaded_width` | 적재 시 폭이 로봇 폭을 넘는다 — 위 셋의 입력 | 기하 | (입력) | ✓ **S3 ✅ (#210)** `gate_geometry::loaded` — 선언 운반물 × 슬롯: 적재 자리 모델은 `cols × 폭` · `rows × 길이`(폭은 몸 가로, 길이는 몸 세로 — 배치가 아니라 상한), `forklift` 는 팔레트가 앞에 실려 깊이 + 길이. 치수 없는 운반물은 봉투를 못 넓힌다(로봇 단독 봉투 유지) |
| `links_avoid_walls` | 벽을 가로지르는 링크(B9 · ADR-020 §6) | 기하 | 차단(예외 — 문) | ✓ **S3 ✅ (#210)** `structure_segments` × 링크 선분 엄밀 교차. 배경을 못 읽으면 `skipped`, 구조 층이 없으면 통과 |
| `rf_port_has_protocol` | 규약 없는 RF 포트 | 포트 · 지시서 | 차단 | ✓ 통신 ID 가 있는데 규약이 없는 켜진 포트 — **S1 ✅** |
| `signal_less_port_evidence` | 신호 없는 이재의 근거 | 포트 · 지시서 | 차단 | ✓ 규약 매체가 `NONE` 인 켜진 포트마다 포트의 재하 감지 또는 배정된 로봇의 `payload_presence_detection` — 둘 다 없으면 면제로만(ADR-085 N3 · #308) |
| `rf_port_has_comm_id` | ID 없는 RF 포트 | 포트 · 지시서 | 차단 | ✓ 있음(`world_ir::ports_of` · TASK-182) |
| `instruction_targets_resolve` | 작업양식 `target` 리터럴이 오버레이 노드/포트에 없다 | 포트 · 지시서 | 차단 | ✓ 선언 양식 `mission_skeleton` × 노드 id · 포트 id · 별칭 — **S1 ✅** |
| `pins_resolve` | SW · 규약 · 지시서 · 양식 · 릴리즈 핀 해석 | 포트 · 지시서 | 차단 | ✓ 있음(Compatibility) |
| `background_assembles` | 배경 핀 발행본 + 월드 IR 조립 | 포트 · 지시서 | 차단 | ✓ 있음(Layout Integrity) |
| `replay` · `benchmark` · `contract` | 재현 · KPI 임계 · 계약 테스트 | 시뮬레이션 | 차단 | ✗ MS-006 — 그때까지 `skipped` |

## 결과

- **초록불이 거짓말을 멈춘다.** 시뮬 셋은 회색 「미실행 — MS-006」 이고, 재료 없는 항목도 같은 모양이다.
- **e2e 시드가 그대로 산다** — 시드 레이아웃은 로봇 · 충전기 · 강연결 그래프를 갖추므로 차단 항목이 실패하지 않는다(**#209 S1 실측**:
  라이브 시드를 강제 삭제하고 재시드 → 15 항목 중 12 `passed` · 시뮬 셋 `skipped` · 실패 0).
- **검사가 늘어도 스키마가 안 바뀐다** — 항목은 카탈로그(서버 상수)와 목록 원소로 는다. MS-006 엔진은 `skipped` 를
  `passed/failed` 로 바꿀 뿐 API 이름을 바꾸지 않는다.
- **J6 시안 · 클라 `GATE_CHECKS` 고정 다섯 · `PromotionGatePanel` · openapi · 통합 테스트(lifecycle · e2e · gate)** 가 목록
  모양으로 바뀐다 — TASK-165 S0.
- ADR-020 §4 「5개 축」 → 「다섯 그룹」 개정 · `data_model.md` §2.13 갱신.

## 대안 (기각)

- **bool 세 칸만 tri-state 로(다섯 칸 유지)** — Master 승인 범위의 최소 해석. 열여덟 항목을 다섯 칸에 담으면 어느 항목이
  떨어졌는지를 다시 문자열 한 줄이 말해야 하고, 항목마다 예외를 둘 자리가 없다. 기각.
- **시뮬 세 칸을 걷는다** — J6 시안과 ADR-020 다섯 축을 깨고, 엔진이 오면 다시 세워야 한다. 기각.
- **항목 단위 예외 없이 `force_approved` 만** — 좁은 링크 하나 때문에 전체를 강제 승인하면 나머지 열일곱 판정이 기록에서
  사라진다. 기각.

## 관련

| 항목 | 참조 |
|---|---|
| 관련 Intent | `INT-001` (Solution Management) · `INT-002` (Simulation/Replay) |
| 관련 Milestone | `MS-007` (Solution Client) · `MS-006` (Simulation & Replay — 시뮬 그룹 결선) |
| 관련 ADR | `ADR-020`(§4 다섯 축 → 다섯 그룹 개정 · Layout Integrity Amendment D3) · `ADR-072`(링크 한 방향) · `ADR-074`(운반물 `handling`) · `ADR-063`/`ADR-066`(포트 · 규약) |
| 관련 Task | `TASK-165`(이행 — S0 기록 재편 · S1 있는 재료 · S2 기하 · S3 선언 · S4 배터리 · S5 시뮬) · `TASK-134`(head-on yield — 회피 · 밀기 선행) · `TASK-182`(RF 게이트 선례) |
| 출처 | 세션 로그 #209 — Master 현장 목록(2026-09-21) · 실사 표(탐색 에이전트) |
