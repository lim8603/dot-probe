# 코드 다이어트 감사 — `core/` · `ports/` · `proto/` (Forge · 읽기 전용)

2026-12-12 · 브랜치 `forge/task207-s22` · 범위 = `core/` 크레이트 전부 · `ports/` 전부 · `proto/`(`.proto` 일곱 + `probe-proto`).
범위에서 뺀 것: `core/probe-runtime` · `core/probe-robot`(Pulse 가 따로 감사), proto 의 `Counters*` · `RestoreCounters*`(손보는 중). conduit gRPC 전송(ADR-052 Am.4)은 Pulse L1 몫이라 세지 않았다 — `proto/` 에는 그 서비스 정의가 없다(`conduit.proto` 는 플러그인 안).
사용처는 `servers/` · `plugins/` · `core/` · `ports/` · `client/src`(wasm 호출 포함) 전체에서 찾았다. 감사의 절반(probe-world · math · motion · event · clock, 그리고 handshake · fleet-interface · host-interface · orchestration · recording · event-stream · proto)은 포크 둘에 나눠 맡겼고, 큰 항목은 본선이 다시 grep 으로 확인했다.

## 결론

- **바로 지울 수 있는 것**(이 범위 안에서 고치면 되는 것): 코드 약 **1,900줄**, 시험 약 **1,950줄**. 큰 덩어리는 다섯이다.
  - **`core/probe-filter` 크레이트 전체**(~1,350줄). 의존을 선언한 곳은 `probe-alarm` 하나인데, 그 소스도 한 줄도 쓰지 않는다.
  - **probe-world 의 옛 wasm 뼈대**(`WasmWorldModel` · `WasmWorldPack`과 그것만 쓰는 질의 메서드). 콘솔은 곡선 함수와 `driveLimits` 만 가져다 쓴다.
  - **probe-math 의 쓰이지 않는 유틸리티**: `odometry.rs` 파일 전체와 원 교차 함수 셋.
  - **probe-alarm 의 쓰이지 않는 API**: 만료 · 통계 · 일괄 해제. 통계는 리뷰에서 들어왔다.
  - **probe-event 의 wasm 빌드**(콘솔에 없음, CI 만 빌드). 함께 이벤트 질의 함수와 생산자 없는 이벤트 변형.
- **출시 전 호환 경로(종류 2)**는 코드 ~105줄 · 시험 ~160줄이다. 가장 큰 것은 옛 양방향 링크 읽기(`LegacyDirection`, ADR-072)다.
- **함께 정해야 하는 것(결정 필요)**: 코드 약 **3,000줄**, 시험 약 **1,750줄**. 셋이다. 모두 받아들인 ADR 이나 다른 좌석에 닿으므로 한쪽만 고치라고 권하지 않는다.
  - **운영 소비자가 없는 장치 포트 아홉**(ADR-012 의 Layer 1 행동 계약 포트 · ADR-006 의 어태치먼트 포트). 코드 ~2,750 · 시험 ~1,400.
  - **conduit 계약 판 관문**(옛 계약 판 로봇에 기능별로 일을 막는 것, ADR-088).
  - **시뮬레이션 실행 묶음(RunBundle)** 도메인과 proto RPC 셋(플릿이 `UNIMPLEMENTED` 만 돌려줌).
- **리뷰에서 자란 「드문 순서」 처리(종류 3)는 줄일 것이 하나뿐이다** — probe-alarm 의 전이 통계(436f733f3)인데, 아무도 읽지 않아 종류 1 로 함께 지운다. 나머지는 모두 조용한 오류 · 안전 · 단조 시계에 닿아 남긴다(아래 「남길 것」).

## 항목 (줄 수 큰 순)

「결정 필요」 항목은 맨 아래 따로 모았다.

| # | 위치 | 무엇 · 왜 있나 | 종류 | 권고 | 절약(코드 / 시험) | 공유 계약 |
|---|---|---|---|---|---|---|
| 1 | `core/probe-filter/`(전체) · `core/probe-alarm/Cargo.toml:12` | `Debounce` · `Ewma` · `Lwma` · `PoseFilter`. TASK-037(75fdd82b6) 때 경보 떨림 막기로 만들었다. `probe_filter` 를 쓰는 소스는 워크스페이스에 **0곳**이다(의존 선언만 `probe-alarm` 에 남음). 로봇은 자기 `AlarmFilter`(`probe-robot/src/alarm.rs:1071`)로 같은 일을 한다. `lwma.rs:383` 의 「합계 없는 옛 JSON 읽기」 호환 시험도 함께 사라진다 | 1 · 4 | 크레이트째 지우기. 워크스페이스 `members` 한 줄과 `probe-alarm` 의존 한 줄도 | 684 / 665 | 없음. 문서 목록만 손질(ADR-016 R2 · `domain_model.md:38` · MS-012 의 「필요하면 probe-filter 에 추가」) — 결정을 뒤집지 않는다 |
| 2 | `core/probe-world/src/wasm.rs:20-112`(`WasmWorldModel`) · `:300-337`(`WasmWorldPack`) · `world_model.rs:82-215` 질의 메서드 | MS-001 WASM 파이프라인 시절 뼈대(a0222694f). 콘솔의 wasm import 는 `linkCurves.ts:18` · `driveLimits.ts:2` 두 곳뿐이고 두 클래스는 쓰지 않는다. `zone_by_id` · `zones_by_taxonomy` · `zones_at_point` · `equipment_by_id` · `equipments_by_type` · `port_by_id` · `port_node` · `ports_on_node` · `shortest_path` · `is_walkable` · `is_obstacle` 를 운영에서 부르는 곳은 이 클래스뿐이다 | 1 | 지우기. `from_json` · `validate` · `route_graph` · `build_route_graph` 는 남긴다 | ~240 / ~160 (`world_model.rs` 질의 시험 ~100 + `probe-tests/src/world_pipeline.rs:67-152` ~60) | 콘솔 wasm 산출물(`client/src/wasm/probe-world/*` · `SOURCE_HASH`)을 `gen:wasm` 으로 다시 만든다(메인이 만들 수 있는 생성물 예외). `servers/fleet/tests/demo_world.rs` 가 `ports_on_node` · `protocol` 을 쓴다 — 시험만 고친다 |
| 3 | `core/probe-math/src/odometry.rs`(전체) · `lib.rs:23-25` | `inverse_odometry_exact` · `find_optimal_icc` 와 deprecated 별칭 `differentiate_exact`(TASK-024, 0943b0eed). 워크스페이스 어디에서도 부르지 않는다(probe-robot 포함, re-export 줄만 있음) | 1 · 2 | 파일째 지우기 | 178 / 188 | 없음 |
| 4 | `core/probe-alarm/src/alarm.rs:35-47`(상수 일곱) · `:127` `timeout_ms` · `:189` `with_timeout` · `:216` `is_expired` · `manager.rs:58` `current_grade` · `:74` `AlarmStats` 와 `raise` · `clear` 안의 통계 갱신 · `:216` `expire` · `:232` `highest_grade` · `:238` `active_count` · `:244` `has_grade_or_higher` · `:266-281` `stats_for` · `stats` · `reset_stats` · `:284` `clear_all` | 관제(`servers/fleet`)는 `raise` · `clear` · `get` · `active_alarms` · `reconcile_source` · `highest_grade_for_source` 만 부른다. 만료 · 일괄 해제는 TASK-037 초판, 전이 통계는 리뷰 「5-crate code review 33 fixes」(436f733f3)에서 들어왔다. 통계를 읽는 곳은 없다 | 1 · 3 | 지우기. 시험의 `active_count()` 단언은 `active_alarms().count()` 로 | ~110 / ~150 (관리자 시험 26개 중 17개가 죽은 API 를 부르나, 대부분 단언만 바꾸면 된다) | 없음. `Alarm` 의 `timeout_ms` 는 관제 wire 에 실리지 않는다(`wire.rs:1092` 확인) |
| 5 | `core/probe-math/src/geometry.rs:5-127` · `lib.rs:21` | `circle_line_intersections` · `circle_circle_intersections` · `circumscribed_circle`(TASK-024 유틸리티). 사용처 0(`OrientedRect` 는 쓰임) | 1 | 지우기 | ~120 / ~60 | 없음 |
| 6 | `core/probe-event/src/wasm.rs`(전체) · `Cargo.toml` 의 `crate-type cdylib` · `wasm` 기능(선택 의존 넷) · `.github/workflows/ci.yml:330-331` | 이벤트 로그 wasm. 콘솔에 이 wasm 이 없고(`client/src/wasm/` 에는 probe-world 만) `gen-wasm.ts:18` 도 probe-world 만 만든다. CI 만 빌드한다. `core/probe-event/pkg/` 는 git 이 추적하지 않는 로컬 잔재다 | 1 | 지우기 | ~110 / 0 | `ci.yml` 이 바뀐다 → CI 정책상 「`.github/` 변경」이라 정기를 기다리지 않는 조건에 든다. 다른 CI 변경과 묶는다 |
| 7 | `core/probe-world/src/entity.rs:410-500`(`REVERSE_LINK_SUFFIX` · `LegacyDirection` · `WireRouteLink` · `unfold_route_links`) · 시험 `layer.rs:236-270` · `entity.rs:754-790, 774, 815` | 옛 양방향 링크(`direction: Bidirectional/Backward`)를 한 방향 링크 둘로 펼쳐 읽는다(ADR-072, b410798f6). 「동결된 world pack · 옛 IR 파일」 때문이라 적혀 있으나, 저장소 안의 데이터 파일에는 옛 모양이 없다(`.local-backups/` 의 개발 DB 덤프만). 짝을 이루던 Solution 마이그레이션 `0066` 은 baseline 으로 합쳐져 없다 | 2 | 지우기. 링크는 `RouteLink` 를 그대로 deserialize. 픽스처의 `"direction":"Bidirectional"` 은 링크 둘로 고친다 | ~75 / ~70 | 픽스처 손질: `probe-tests` `determinism.rs:29-30` · `simulation_lifecycle.rs:35` · `world_pipeline.rs:57-60` · `world_model.rs:397-398` · `servers/solution/tests/overlays.rs:382`. 콘솔 `overlayTypes.test.ts:204` 도 옛 모양을 쓴다(Lux 몫 · 알림만) |
| 8 | `core/probe-tests/src/robot_fleet_axes.rs`(전체) | 로봇 축 → 관제 축 번역 함수 셋과 그 전수 시험. 머리 주석이 스스로 「운영 코드는 이 번역을 부르지 않는다 — 첫 실어댑터가 부를 것」이라 한다. 지금 로봇은 conduit 으로 보고하고 그 변환은 플러그인 `handover.rs:270` 근처에 따로 있다 | 1 · 4 | 지우기. 로봇 쪽 번역의 표류를 막을 시험이 필요하면 운영 번역 자리(conduit)에 둔다 | 0 / 175 | Pulse 에 알림(로봇 축 어휘) |
| 9 | `core/probe-event/src/event_log.rs:75-127` `last_sim_time` · `events_in_range` · `events_by_type` | 6번 wasm 과 시험만 쓴다 | 1 | 6번과 함께 지우기 | ~35 / ~120 | `probe-tests` `clock_event` · `determinism` 이 쓰는지 **미확인** |
| 10 | `ports/probe-device/src/indicator/stub.rs:79-117` `StubIndicatorNone` · `joystick/stub.rs:148-` `StubJoystickNone` · `protective_stop/stub.rs:194-233` `StubProtectiveStopNone` · `protective_stop/stub.rs:81-107` 세터 넷(`set_speed_monitor_tripped` · `set_self_test` · `set_confirms_sets` · `selected_field_set`) | 「능력 없는」 대역 셋은 자기 시험 말고는 쓰는 곳이 없다(`StubBrakeNone` 은 probe-runtime 이 쓰므로 남김). 세터 넷은 시험에서도 부르지 않는다 | 1 | 지우기 | ~135 / ~60 | 없음 |
| 11 | `core/probe-event/src/event.rs` 의 `ProbeEvent::InstructionDownloaded` · `InstructionStepReported` · `EmergencyTriggered` · `servers/fleet/src/wire.rs:813-856` match 팔 | 어디에서도 만들지 않는다. 관제 wire 와 시험에만 나온다 | 1 | 지우기. 단 `EmergencyTriggered` 는 비상정지 기록이 `AlarmRaised` 로 가는지 확인한 뒤에(**미확인**) | ~40 / ~30 | 콘솔 `fleetSlice.test.ts` 한 곳(Lux 알림) |
| 12 | `core/probe-tests/src/determinism.rs:10` · `simulation_lifecycle.rs:9` · `world_pipeline.rs:5` | 같은 꼴의 시험용 world pack 사본 셋(각 ~30줄) | 4 | 하나로 합치기(7번 픽스처 손질과 같이) | 0 / ~50 | 없음 |
| 13 | `core/probe-handshake/src/tests.rs` 장비 대역 · `tests/charge.rs` `Bench` · `tests/door.rs` `Bench` · `tests/signal_less.rs` `Run` | `cycle` · `apply` · `run_until` · `finished` 꼴의 시험 대역 넷. 상대(장비 · 충전기 · 문)가 달라 일부만 겹친다 | 4 | 부분 합치기 | 0 / ~40 **(미확인: 본문 대조 안 함)** | 없음 |
| 14 | `ports/probe-fleet-interface/src/types.rs:311, 327-350` `Capabilities.parameters` · `add_with_param` · `param` | 운영 코드가 넣지도 읽지도 않는다(시험 `:767-805` 만). 비어 있으면 직렬화에서 빠져 전송에도 실리지 않는다 | 1 | 지우기(지우면 `Eq` derive 가능) | ~15 / ~30 | 없음 |
| 15 | `core/probe-math/src/angle.rs:19, 36` `normalize_angle_positive` · `bearing_angle` · `distance.rs:16` `point_to_line` | 사용처 0 | 1 | 지우기 | ~20 / ~30 | 없음 |
| 16 | `core/probe-world/src/layer.rs:55-59` `#[serde(alias = "anchors")]` · 시험 `world_model.rs:592-612` | 「포트가 노드를 가리키기 전」의 `anchors` 로 쓴 world 를 읽어 크게 실패시키려는 별칭 | 2 | 지우기 | ~5 / ~22 | 콘솔 `overlayTypes.test.ts:169, 262` 가 `anchors` 를 봉투에 보존하는 처리를 시험한다(Lux 몫 · 알림만) |
| 17 | `proto/agent.proto:380-384` `StageCommand.download_url` · `servers/agent/src/stage.rs:247-256` 거절 분기 | 「외부 미러 자리」로 둔 필드. 비어 있지 않으면 거절만 한다 | 1 | `reserved 3` 과 이름 reserved, 분기 지우기 | ~15 / ~6 | proto · 에이전트 · Solution(에이전트 감사와 겹침 — 한 곳에서만 처리) |
| 18 | `ports/probe-device/src/types.rs:190-231` `MountingPosition::to_matrix` · `inverse_transform_point` | 시험만 쓴다(`transform_point` 는 남김) | 1 | 지우기 | ~25 / ~15 | 없음 |
| 19 | `proto/common.proto:19-55` `Uuid` · `Pose` · `Timestamp` · `ErrorDetail` | 어느 proto 도, 어느 Rust 코드도 참조하지 않는다 | 1 | 지우기 | proto ~25 / 0 | proto |
| 20 | `ports/probe-host-interface/src/lib.rs:579-584` · 시험 `:871-889` | 「종료 필드 둘 이전에 저장된 보고」 읽기 시험. `Option` 필드라 `#[serde(default)]` 는 원래 중복 | 2 | 시험과 속성 지우기 | ~2 / ~18 | 관제 원장 JSON(출시 전이라 없음) |
| 21 | `ports/probe-fleet-interface/src/state.rs:437-445` `localized_default` · 시험 `:725-733` | 「필드 이전 페이로드」 기본값. `RobotStateUpdated` 를 JSON 으로 읽는 운영 코드가 없다 | 2 | 지우기(기본값 → 필수) | ~8 / ~9 | 없음. `Deserialize` derive 자체가 필요한지는 **미확인** |
| 22 | `core/probe-clock/src/clock.rs:169` `set_tick_interval` · `rng.rs:37` `next_f64` | 시험만 쓰거나 아무도 안 쓴다 | 1 | 지우기(`with_defaults` 는 시험 11곳이 쓰는 생성자라 남김) | ~12 / ~15 | 없음 |
| 23 | `proto/order.proto:62-65` `REJECTION_DUPLICATE_ORDER = 2` · `servers/order-sim/src/bin/serve.rs:697-699` · `servers/fleet/src/order.rs:118` alias · `ports/probe-host-interface/src/lib.rs:361-362` alias · 시험 `:788-793` | 옛 이름 `DuplicateOrder` 로 저장된 보고와 옛 플릿의 거절을 읽는 사슬 | 2 | 지우기. proto 는 `reserved 2; reserved "REJECTION_DUPLICATE_ORDER";` | ~8 / ~6 | proto(관제 · order-sim 모두 Forge) |
| 24 | `proto/order.proto:268-271` `SubmitOrderRequest.release_id = 12` · `robots = 13` | 「wire 호환으로 둔다」, 관제 처리기는 읽지 않는다 | 2 | `reserved 12, 13` 과 이름 reserved | proto ~4 / ~8 | proto. `ORDER_KIND_SOFTWARE_UPDATE = 3` 은 남김(아래) |
| 25 | `ports/probe-fleet-interface/src/state.rs:586-589` `progress_clamped` | 시험만 쓴다 | 1 | 지우기 | ~6 / ~12 | 없음 |
| 26 | `ports/probe-fleet-interface/src/equipment.rs:262-` 시험 `the_equipment_fields_are_optional_on_the_wire` 의 옛 모양 부분 | 「이 필드 이전 보고 · 디스패치」 읽기 | 2 | 옛 모양 부분만 지우고 왕복 부분은 남김 | 0 / ~12 | 없음 |
| 27 | `servers/fleet/src/serve.rs:4103` `.filter(\|_\| req.snapshot_order > 0)` · `proto/fleet.proto:676` 「0 = 이 필드 이전 송신자」 | 순번 없는 스냅샷을 받아 주는 처리 | 2 | 0 이면 `invalid_argument` | ~2 / ~10 | proto · Solution. 관제 감사와 겹친다. Solution 이 언제나 1 이상을 보내는지 **미확인** |
| 28 | `ports/probe-fleet-interface/src/types.rs:55-63, 239-242` 능력 어휘 다섯(`BIPEDAL_LOCOMOTION` · `QUADRUPEDAL_LOCOMOTION` · `TERRAIN_ADAPTATION` · `PERCEPTION` · `IO_CONTROL`) | 카탈로그 말고는 쓰는 곳이 없다 | 1 | 지우기 | ~10 / 0 | 카탈로그 → Solution · 콘솔 표시. 콘솔이 보여 주는지 **미확인** |
| 29 | 작은 것 묶음: `probe-handshake/src/sim.rs:509-514` `with_timing`(0곳) · `probe-host-interface/src/lib.rs:650-653` `with_detail`(운영은 필드에 직접 넣음) · `probe-world/src/entity.rs:309, 316, 320` 와 `cell_array.rs:100, 105` 의 `is_false` · `enabled_by_default` 두 벌 · `entity.rs:528-529` `ELEVATOR` · `WORKSTATION`(0곳) · `brake/types.rs:419` `COIL_OVER_CURRENT`(0곳) · `probe-tests/Cargo.toml` 의 `probe-attachment` 의존(소스가 안 씀) | 1 · 4 | 지우기 · 합치기 | ~22 / ~1 | `ELEVATOR` · `WORKSTATION` 문자열을 콘솔이 쓰는지 **미확인** |

### 결정 필요 (받아들인 ADR · 다른 좌석)

| # | 위치 | 무엇 · 왜 있나 | 종류 | 권고 | 절약(코드 / 시험) | 공유 계약 |
|---|---|---|---|---|---|---|
| D1 | `ports/probe-device/src/vision/` · `iomap/` · `identification/` · `position_feedback/` · `power_state/` · `ports/probe-attachment/src/gripper.rs` · `manipulator.rs` · `valve.rs` · `ports/probe-charger/src/lib.rs:189-206` `WirelessChargerPort` | **운영 소비자가 없는 장치 포트 아홉.** 2026-04 ~ 06 에 실드라이버 없이 계약부터 만든 포트들이다(TASK-081 · 084 · 104 · 107 · 108 · 109). 트레이트 메서드를 운영 코드에서 부르는 곳이 0이고, 구현은 각 모듈의 `Stub*` 뿐이다. 예외: `PowerStatePort` 는 `VirtualBattery`(`probe-device-bms-virtual/src/lib.rs:395`)가 구현하지만 부르는 곳은 시험뿐이다 — 로봇은 SoC 를 Layer 2 `BmsPort` 로 직접 읽는다. 「Layer 1」 = ADR-012 의 행동 계약 포트(시스템이 의존할 최소 계약), 「Layer 2」 = 하드웨어 상세 포트 | 1 | **결정 필요(Master · ADR-012 · ADR-006).** 권고는 지우고 실드라이버가 올 때 다시 만들기. 함께 알릴 것: ADR-012 의 「시스템은 Layer 1 에 의존한다」와 코드가 이미 어긋나 있다(전원은 Layer 2 직결) | vision 538 / 453 · iomap 551 / 282 · identification 329 / 159 · position_feedback 309 / 145 · power_state 391 / 227(+ 플러그인 ~20) · gripper 200 / 31 · manipulator 171 / 33 · valve 210 / 71 · 무선 충전 ~25 / ~10 → **~2,750 / ~1,410** | ADR-012 · ADR-006 · MS-010 문서. `probe-device-bms-virtual`(Pulse) |
| D2 | `ports/probe-fleet-interface/src/handover.rs:20-55` `DOORS_CONTRACT = 3` · `ROUTE_WINDOW_CONTRACT = 4` · `REJOIN_CONTRACT = 5` · `LINK_CONTRACT = 6` · `SPEED_CAP_CONTRACT = 7` · `ACCEPTED_CONTRACTS = 2..=7` | **옛 conduit 계약 판 로봇에게 기능별로 일을 막는 관문.** 관제가 `rejoin.rs` · `speed_cap.rs` · `traffic.rs` · `world.rs` · `fleet_core.rs` · `readiness.rs` 에서 판을 갈라 읽고, 로봇은 `fleet_link.rs` 에서 판을 알린다. 관제 시험 여럿이 옛 판을 흉내 낸다. 출시 전이라 옛 판 로봇은 없다 | 2 | **결정 필요(Pulse · ADR-088 · 102 · 103 · 107 · 110).** 권고는 계약 판을 하나로 접기. 단 `announce` 가 없는 로봇(VDA5050) 갈래는 능력 협상이라 남긴다 | port ~30 / 관제 시험 100 이상 **(미확인: 관제 시험 몫을 세지 않음)** | conduit 계약 · 로봇 좌석 · 관제 |
| D3 | `core/probe-event/src/run_bundle.rs` · `RunBundle` · `DeterminismInputSet` · `KpiReport` · `ExternalInput` · `core/probe-clock/src/types.rs:28` `SimulationFidelity` · `ProbeEvent::SimulationStarted` · `SimulationStopped` · `WorldStateChanged` · `proto/fleet.proto:36-41, 703-748`(`GetRunBundle` · `ListRunBundles` · `FetchWorkInstructionPack`) · `proto/common.proto:23-33` `Pagination` · `PaginatedResponse` · `servers/fleet/src/serve.rs:4174-4199` | **시뮬레이션 실행 묶음(재현용) 도메인의 뼈대와 그 RPC.** 운영 생산자가 없고, 플릿은 RPC 셋에 `UNIMPLEMENTED` 만 돌려준다(`serve.rs:20` 주석). 쓰는 곳은 `probe-tests` `simulation_lifecycle.rs` · `determinism.rs` 뿐. TASK-002(3283edc81)부터 있었다 | 1 | **결정 필요(Master).** ADR-003 · ADR-037 · ADR-043(MS-006 / MS-008 시뮬레이션 계획)의 「예정된 구현」인지부터 정한다. 권고는 지우고 착수할 때 다시 만들기(되감기는 이미 MCAP 경로, ADR-042) | event · clock ~150 + proto ~55 + 관제 ~30 + 대역 플릿 ~21 = **~255** / ~230(probe-tests ~100 포함) | proto · `interface_contract.md` · `data_model.md` · 대역 플릿(`stand_in_fleet.rs`, 카운터 작업 중이라 순서를 맞춘다) |

## 종류별 합계 (이 범위 혼자 지울 수 있는 것 / 함께 정할 것)

- **종류 1 · 죽은 코드**: 코드 ~1,790 · 시험 ~1,700.
  - 큰 것 = #1 probe-filter · #2 world wasm 뼈대 · #3 odometry · #4 alarm · #5 geometry · #6 event wasm.
  - 함께 정할 것 = D1 장치 포트 아홉(~2,750 / ~1,410) · D3 실행 묶음(~255 / ~230).
- **종류 2 · 호환 경로**: 코드 ~105 · 시험 ~160.
  - #7 · #16 · #20 · #21 · #23 · #24 · #26 · #27 의 합이다(#3 의 deprecated 별칭은 종류 1 에 셌다).
  - 함께 정할 것 = D2 계약 판 관문(~30 / 100 이상).
- **종류 3 · 드문 순서 처리**: 줄일 것은 #4 안의 전이 통계(~45줄, 종류 1 로 셈) 하나. 나머지는 남긴다.
- **종류 4 · 중복**: 시험 ~90(#12 · #13, #13 은 미확인) · 코드 ~6(#29 의 `is_false` 두 벌). #1 의 `Debounce` 는 종류 1 로 셌다.
  - 범위 밖이라 세지 않은 사본: `probe-navigation-hierarchical-mppi/src/mppi.rs:990` `normalize_angle` 이 `probe_math::normalize_angle` 사본이다(~11줄 · 플러그인 감사 몫).
  - 함께 볼 것(미확인): `servers/fleet/src/order.rs` `RejectionReason`(13개) ↔ `probe-host-interface` `HostRejectionReason`(12개) — 같은 어휘의 사본 둘과 `From`. 포트 경계(ADR-016)를 일부러 둔 것일 수 있어 합칠지 판정하지 않았다(~40?).

## 남길 것 (살펴보고 남겨야 한다고 본 것)

- **probe-handshake 의 리뷰 반영 여섯**(79b86df69 · 9255d28b2 · 27f543aa9 · 4478a3b8a · 35d778bf5 · 32619a9d3): 문 일시정지 한계, 충전기 출력이 꺼진 것을 읽기 전에는 접촉기를 열지 않음, 왕복 뒤 표본 읽기, 접점이 닿은 충전의 해제, 공유 동작 거절. 모두 안전이나 조용한 오류에 닿는다. 충전 끝 대기(ADR-090 · C3-8 은퇴)로 바뀌는 부분은 Pulse diet 몫이라 판정하지 않았다.
- **probe-world 의 리뷰 반영 다섯**: A* 가 링크 비용이 길이보다 작을 때도 가장 싼 경로를 찾게 함(abf039e2b), 링크 곡선 검증(721763222 · 2657401fb), 노드 사이를 지나가는 구역도 들어가기 전에 요청하는 `Polygon::entry_along`(ff475eb36), 받은 경로를 실제로 달리는 대로 시간을 재는 `time_along`(c3d36ea68), 링크 중간에서 출발할 때의 판정(8edcac9a7). 틀리면 조용히 틀린 경로 · 시간이 남거나 안전에 닿는다.
- **probe-system 의 부팅 판정**(191598920, 리뷰 R3 · R6): 읽을 수 없는 부팅 기록은 `Unknown`, Windows 휘발 키는 두 하이브 어디에 있든 같은 부팅. 틀리면 에이전트가 자기 재시작을 호스트 부팅으로 읽어 자동 시작(`servers/agent/src/autostart.rs:71`)을 조용히 다시 돌린다.
- **probe-tls 의 역할 검사**(4a56b51c9 · 4c81c63ed): gRPC 면마다 인증서 역할로 호출자를 가른다. 보안이다.
- **probe-net 의 `PROBE_DIAL_OS_DEFAULT` 진단 갈래**: ADR-092 D5 가 정한 현장 진단 장치다.
- **`EventLog::append` 의 `NonMonotonicTime` 검사**: 단조 시계 원칙이다.
- **`ScannerPort`**: 운영 소비자가 아직 없지만 `probe-runtime/src/control_thread.rs:1349, 1475` 에 「TODO: wire ScannerPort data」로 배선이 예정되어 있다 — 예정된 구현이라 D1 에 넣지 않았다.
- **`BrakePort` · `ContactorPort` 의 `reset_bank`**: 운영에서 부르지 않지만 원격 고장 해제라는 안전 계약이고 기본 구현은 「능력 없음」 오류다. 지워도 아낄 것이 적다.
- **`ContactorState::allows_transition_to`**: 시험 21곳과 가상 접촉기 시험이 쓰는 상태 기계의 기준(oracle)이다.
- **`probe-fleet-interface-vda5050` 플러그인**: 운영 소비자가 `probe-tests` 하나뿐이지만, VDA5050 3.0 지원은 도메인 원칙이다(플러그인 감사 몫 · 여기서는 알림만).
- **능력 협상 자리**: `RobotAnnounce.software_features`(ADR-091), `DriveReportSource::Unknown` 같은 「새 로봇이 보낸 모르는 값」 변형들, `types.rs:140` 의 VDA5050 하한.
- **지금도 필요한 proto 처리**: `ObjectOverride.kind` 의 모르는 행만 버리기, `END_REASON_UNREADABLE_RECORD`(오더 유실 방지), `ORDER_KIND_SOFTWARE_UPDATE`(지우면 그 값이 운송으로 읽힐 수 있다), `reserved` 목록(`agent.proto:560-561` · `fleet.proto:246-247`).
- **serde 기본값 한 줄짜리**(`cell_array.rs` · `entity.rs` 의 `skip_serializing_if` · `ProbeEvent` 의 `origin` · `standing` 기본값, `world_model.rs:25` `protocols`): 한 줄씩이고 입력 기본값 · pack 해시 안정 구실도 한다. Solution 감사 #17 과 같은 처리다.
- **`transform.rs` 의 `from_euler` · `to_euler` · `from_2d` · `to_2d`** · **`RouteGraph::shortest_path` · `times_to`**: 운영은 안 쓰지만 probe-robot 시험과 proptest 의 기준으로 쓰는 몇 줄짜리 도구다.
- **두 `Pose`**(world 의 것은 `z` · `map_id` 가 있고 Copy 가 아님, robot 의 것은 Copy): 모양과 쓰임이 다르다. 합치면 Pulse 크레이트 전반이 바뀐다.
- **probe-motion**: 죽은 pub 항목 · 호환 경로 · 사본이 없다. `drive_limits` 는 콘솔 wasm 과 서버가 함께 쓴다.
- **포트 트레이트 메서드**(host · fleet-interface · event-stream · recording · orchestration): 모두 운영 코드가 부른다.
- **Solution 감사와 같은 건이라 다시 세지 않은 것**: `fleet.proto:429` `payloads = 9` 기한 이중 전송(Solution #10), `agent.proto:325` autostart 「모름」(Solution #15).

## 미확인 · 한계

- 죽은 코드 탐지는 **이름 기준 1차 집계 → 후보마다 직접 grep** 순서다. 1차 집계 스크립트는 처음에 파일의 첫 `#[cfg(test)]` 뒤를 모두 시험으로 세는 결함이 있어(`servers/fleet/src/serve.rs:522` · `order_end.rs:4` 처럼 앞쪽에 `#[cfg(test)] mod tests;` 가 있는 파일) 「시험만」 오판을 냈다. 고친 뒤 다시 셌고, 표의 항목은 모두 직접 grep 으로 다시 확인했다(오판으로 빠진 예: `is_order` · `with_equipment_failure` · `transport_parts` 는 운영 코드가 쓴다). 흔한 이름과 겹치는 죽은 pub 항목은 놓쳤을 수 있다. 비공개 항목은 clippy 가 잡는다고 보고 따로 보지 않았다.
- 각 크레이트 안의 `Stub*` 세터 중 시험만 쓰는 것(예: `StubImu::new_9dof` · `StubIoMap` 세터)은 시험 대역이라 의도된 것으로 보고 세지 않았다. 시험에서도 안 쓰는 것만 #10 에 넣었다.
- #11 `EmergencyTriggered` 를 지워도 비상정지 기록이 `AlarmRaised` 쪽에 남는지 보지 않았다.
- #9 의 `probe-tests` 사용 범위, #13 본문 대조, #21 `Deserialize` 필요 여부, #27 Solution 이 보내는 `snapshot_order` 값, #28 · #29 콘솔의 문자열 사용은 확인하지 않았다.
- D2 의 관제 시험 절약량은 세지 않았다. D3 가 ADR-043 · MS-006 의 예정된 구현인지는 Master 판단이다.
- `MessageEnvelope` 의 `world_pack_hash` · `producer` · `timestamp` · `sim_time_ms` 는 쓰는 곳은 있고 읽는 곳을 찾지 못했다(로그 · 추적 용도일 수 있어 표에 넣지 않음).
- `managed_sw.proto:111` 주석은 「에이전트가 아직 안 읽는다」고 하지만 `servers/agent/src/peers/client.rs:123` 이 읽는다. 주석이 낡았다(죽은 코드 아님).
- 빌드 · 시험 · `cargo` 는 돌리지 않았다(감사 지시). 줄 수는 모두 `#[cfg(test)]` 위치로 가른 추정치다.
