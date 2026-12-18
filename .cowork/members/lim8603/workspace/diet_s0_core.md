> TASK-262 S0 재집계(Forge #565 · develop `ef88bc37` · 분석 = 서브에이전트 Sonnet 읽기 전용 · Forge 검수 = TASK-262 §2A). 감사 원본 = `diet_audit_*.md`.

# TASK-262 S0 — core · ports · proto 다이어트 재집계 (develop 머리 ef88bc370, 2026-12-18)

읽기 전용(grep · git log · 파일 읽기). 빌드 · 시험은 돌리지 않았다. 줄 수는 12-12 감사의 추정치를 현재 파일로 대조한 값이다(항목별로 아래 「줄 수」는 감사 값을 따르되 파일이 그대로인 것을 확인한 것만 적었다).

## 0. 바뀐 것

`git log de5bd7fc..HEAD`(53 커밋) 중 이 범위를 건드린 것은 이미 끝난 C1 · C3 · C4 · C5 · C15 의 커밋(`203fa579` `c84e7c01` `33ee738a` `a4a959a8`)뿐이다. `core/probe-world` · `probe-event` · `probe-clock` · `probe-tests` · `probe-handshake` · `ports/*` · `proto/` · `servers/fleet/src/{wire,serve,order}.rs` · `.github/workflows/ci.yml` 는 12-12 뒤 변경 0. 그래서 감사의 파일:줄이 거의 그대로 맞는다(줄 번호가 어긋난 것은 표에 현재 값을 적었다).

## 1. 항목 표

권고 = 지움 / 남김 / 결정. 「Pulse」 = 장치 계약 · 로봇 쪽이라 Pulse 확인 표시.

| 번호 | 상태 | 파일:줄 (현재) | 소비처 | 줄 수 (코드 / 시험) | 권고 | 근거 |
|---|---|---|---|---|---|---|
| C2 | 있음 | `core/probe-world/src/wasm.rs:20-112` `WasmWorldModel` · `:300-337` `WasmWorldPack` · `world_model.rs` 질의 메서드 | 콘솔 wasm import 는 `features/layout/linkCurves.ts:18` · `features/master/driveLimits.ts:2` 둘뿐(곡선 함수와 `driveLimits`). `client/src/wasm/probe-world/probe_world.d.ts:7,55` 에 두 클래스 선언이 있으나 부르는 곳 없음. Rust 소비처 = `probe-tests/src/world_pipeline.rs`(`zone_by_id` · `port_node`) · `servers/fleet/tests/demo_world.rs:87`(`ports_on_node`) 시험뿐 | ~240 / ~160 | 지움 | 죽은 코드. `gen:wasm` 같은 커밋 필수(훅). `from_json` · `validate` · `route_graph` 는 남긴다. `demo_world.rs` 한 줄은 질의 메서드를 직접 쓰므로 그 메서드는 시험 고친 뒤 지움 |
| C6 | 있음 | `core/probe-event/src/wasm.rs`(101줄) · `Cargo.toml:10-17,25-27` · `.github/workflows/ci.yml:330-331` | 콘솔에 probe-event wasm 없음(`client/src/wasm/` 은 probe-world 만 · `gen-wasm.ts` 도 probe-world 만). CI 만 빌드 | ~110 / 0 | 지움 | 죽은 코드. `ci.yml` 변경이라 CI 정책의 「`.github/` 변경」에 든다 — S1 의 다른 CI 변경과 묶는다. `parse_run_bundle`(wasm.rs:98)이 RunBundle 의 소비처 하나라 C-D3 와 얽힘 |
| C7 | 있음 | `core/probe-world/src/entity.rs:415` `REVERSE_LINK_SUFFIX` · `:425-499` `LegacyDirection` · `WireRouteLink` · `unfold_route_links` · `layer.rs:107` | 운영 데이터 0 — Solution 저장 경로가 옛 `direction` 을 이미 거절한다(`servers/solution/src/entities/overlays.rs:673-675` 「direction is retired」). 남은 `"direction":"Bidirectional"` 은 시험 픽스처(`probe-tests` determinism · simulation_lifecycle · world_pipeline · `world_model.rs:397` · `layer.rs:243-244` · `entity.rs:774`). `lib.rs:28` 가 상수를 re-export. 상수는 `route_graph.rs`/`servers/fleet/examples/serve.rs` 가 문자열 `~r` 을 각자 따로 쓴다(상수를 안 부름) | ~75 / ~70 | 지움 | 출시 전 호환 경로(ADR-091 D1″). 콘솔 `overlayTypes.test.ts:204` 가 옛 모양을 쓴다 → Lux 알림. 상수 `REVERSE_LINK_SUFFIX` 는 re-export 된 pub 이라 같이 지울지 확인 필요(소비처는 위 시험들뿐) |
| C8 | 있음 | `core/probe-tests/src/robot_fleet_axes.rs`(175줄) · `lib.rs:29` | 운영 호출 0. `core/probe-robot/src/state.rs:15` 주석이 이 파일을 가리킴 | 0 / 175 | 지움 (Pulse 확인) | 머리 주석이 스스로 「운영 코드는 부르지 않는다」. 지우면 `probe-robot/src/state.rs:15` 주석도 고쳐야 하는데 그 파일은 Pulse 몫. 번역 표류 방지 시험이 필요하면 conduit 쪽 번역 자리에 둘지 Pulse 가 판단 |
| C9 | 있음 | `core/probe-event/src/event_log.rs:75-127` `last_sim_time()` · `events_in_range` · `events_by_type` · `event.rs:290` 주석 | 운영 0. `probe-event/src/wasm.rs`(C6) · `probe-tests/src/clock_event.rs:31,82,97,116` · `simulation_lifecycle.rs`(시험) | ~35 / ~120 | 지움 | 감사가 미확인으로 남긴 「probe-tests 사용 범위」를 확인했다 — `clock_event.rs` · `simulation_lifecycle.rs` 두 시험이 쓴다(시험만). C6 과 함께. 단 `last_sim_time` 필드는 `append` 의 단조 시계 검사(`NonMonotonicTime`)가 쓰므로 필드는 남기고 getter 와 두 질의만 지운다 |
| C10 | 있음 | `ports/probe-device/src/indicator/stub.rs:79-117` `StubIndicatorNone` · `joystick/stub.rs`(`StubJoystickNone`) · `protective_stop/stub.rs:194-233` `StubProtectiveStopNone` · 세터 넷 `protective_stop/stub.rs:81,86,98,104` | 대역 셋은 `ports/probe-device` 밖에서 부르는 곳 0. 세터 넷은 정의 줄 말고 어디에서도 호출 0(시험 포함) | ~135 / ~60 | 지움 (Pulse 확인) | 죽은 코드. 장치 계약 크레이트라 Pulse 몫 |
| C11 | 있음 | `core/probe-event/src/event.rs:82,87,109`(변형) · `:226-230,272-276,311-315,403-425,552-574,732` · `servers/fleet/src/wire.rs:813-856`(match 팔 셋) | 만드는 곳 0 — `ProbeEvent::*` 생성 위치 전수에서 이 셋은 없다(`event.rs` 시험과 `wire.rs` match 만). 콘솔은 `client/src/locales/{en,ko,zh}/fleet.json:849,850,853` 에 표시 문자열 키만 있고 `.ts/.tsx` 가 이름을 직접 참조하지 않는다 | ~40 / ~30 | 지움 | **`EmergencyTriggered` 근거**: 비상정지 · 비상 등급 기록은 `servers/fleet/src/fleet_core/alarms.rs:152-165` `emit_alarm_transition` 이 `AlarmRaised`(grade 문자열에 `Emergency`)로 낸다 — 로봇이 보고한 알람을 `reconcile_source` 로 받아 변환하는 한 길이고(`alarms.rs:140-146`), `EmergencyTriggered` 를 만드는 곳은 없다. 따라서 지워도 비상정지 기록은 `AlarmRaised` 로 남는다. 콘솔 번역 키 셋 × 3 언어는 Lux 가 정리(고아 키는 무해). `servers/fleet/src/estop_latch.rs` 는 래치 상태이고 이 이벤트와 무관 |
| C12 | 있음 | `core/probe-tests/src/determinism.rs:10` `test_world_pack` · `simulation_lifecycle.rs:9` · `world_pipeline.rs:5` `sample_world_pack` | 시험 안 사본 셋 | 0 / ~50 | 지움(합치기) | 중복. C7 픽스처 손질과 같이 한다 |
| C14 | 있음 | `ports/probe-fleet-interface/src/types.rs:311` `parameters` · `:327-331` `add_with_param` · `:341-350` `param` · 시험 `:767-805` | `add_with_param` · `.param(` 호출은 이 파일 시험 안뿐. `Capabilities` 는 `#[non_exhaustive]` 라 크레이트 밖에서 `parameters` 를 채울 수 없다. 관제는 `capability_params`(`proto/fleet.proto:548`)를 받지만 `servers/fleet/src` 어디에서도 읽지 않는다(`serve.rs` 의 시험 생성식 4곳만 빈 맵) | ~15 / ~30 | 지움 | 죽은 코드(이 크레이트에서는). 곁가지 발견: Solution `robot_instances.rs:48,86,919-927` 의 `capability_params_override` → 관제 `capability_params` 사슬 전체가 읽는 곳 0 — 이 항목의 상위 한 겹이다(Solution 몫 · 따로 센다) |
| C16 | 있음 | `core/probe-world/src/layer.rs:55-59` `alias = "anchors"` · 시험 `world_model.rs:592-612` | 콘솔 `overlayTypes.test.ts:169,172,262` 가 `anchors` 를 봉투에 보존하는 처리를 시험 | ~5 / ~22 | 남김 | **조용한 오류가 된다**: `SemanticLayer` 에 `deny_unknown_fields` 가 없다(`layer.rs:48`, 코어에 0건). 별칭을 빼면 `anchors` 로 쓴 world 는 거부가 아니라 「포트 없음」으로 조용히 읽힌다 — 현재 별칭이 `node_id` 누락으로 크게 실패시키는 유일한 방어다. 이득 5줄. 지우려면 대신 `anchors` 명시 거절을 둬야 해서 줄지 않는다 |
| C17 | 있음 | `proto/agent.proto:384` `download_url = 3` · `servers/agent/src/stage.rs:247-256` 거절 분기 | 값을 넣는 곳 0(전부 `String::new()`): `servers/agent/examples/stage_once.rs:31` · `stage.rs:629` · `tests/delivery_resume.rs:187` · `tests/delivery_tls.rs:63` · `servers/solution/src/entities/sw_operations.rs:318` · `servers/solution/tests/release_delivery.rs:127`. 콘솔 TS 참조 0 | ~15 / ~6 | 지움 | 예약만 한 필드. `reserved 3; reserved "download_url";` 로 바꾸고 생성 구조체 사용처 여섯을 고친다. 에이전트 감사와 겹쳐 한 곳에서만 |
| C18 | 있음 | `ports/probe-device/src/types.rs:190` `to_matrix` · `:221` `inverse_transform_point` | `scanner/mod.rs` 시험(386-397 근처 `mounting_to_matrix_*`)과 이 파일 시험뿐. `transform_point`(:206)는 남김 | ~25 / ~15 | 지움 (Pulse 확인) | 죽은 코드. 장치 계약 크레이트 |
| C19 | 있음(일부) | `proto/common.proto:19-21` `Uuid` · `:34-40` `Pose` · `:42-44` `Timestamp` · `:51-55` `ErrorDetail` | 이 넷은 어느 `.proto` · `.rs` · `.ts` 도 참조 0. `Pagination` · `PaginatedResponse`(:23-32)는 `fleet.proto:718,723`(RunBundle 목록)만 참조 → C-D3 에 딸림 | proto ~25 / 0 | 지움(넷) | 죽은 메시지. `Pagination` 둘은 C-D3 결정에 따른다. `MessageEnvelope` 는 남김 |
| C20 | 있음 | `ports/probe-host-interface/src/lib.rs:579-584`(`end_reason` · `payload_location` 의 `#[serde(default)]`) · 시험 `:871-889` | `Option` 필드라 `serde(default)` 가 없어도 derive 가 누락 필드를 `None` 으로 읽는다(동작 불변). 시험은 「옛 보고」 읽기 | ~2 / ~18 | 지움 | 출시 전 호환 시험 + 중복 속성. 동작이 바뀌지 않는 것을 시험 지우기 전에 한 번 확인(컴파일) |
| C21 | 있음 | `ports/probe-fleet-interface/src/state.rs:280` `#[serde(default = "localized_default")]` · `:437-445` · 시험 `:722-733` | `RobotStateUpdated` 를 JSON 으로 읽는 운영 코드는 grep 으로 못 찾음(`servers` · `plugins` 에서 `serde_json` 과 같은 줄에 나오는 곳 0 · 읽는 곳은 `ports/.../state.rs` · `equipment.rs:331` 시험) | ~8 / ~9 | 지움(기본값만) | 필드를 필수로 하면 `localized` 가 빠진 페이로드가 「위치가 의미 있다」로 조용히 읽히는 대신 크게 실패한다 — 조용한 오류가 줄어드는 방향. `Deserialize` derive 자체를 뺄 수 있는지는 미확인(여러 줄에 걸친 읽기를 못 봤을 수 있음) |
| C22 | 있음 | `core/probe-clock/src/clock.rs:169` `set_tick_interval` · `rng.rs:37` `next_f64` | `set_tick_interval` = 자기 시험(`:315-325`) 뿐. `next_f64` = `rng.rs` 시험과 `probe-tests/src/determinism.rs:83` 시험 | ~12 / ~15 | 지움 | 시험만 쓰는 pub. `determinism.rs:83` 의 `rng.next_f64()` 는 다른 난수 호출로 바꿔야 한다 |
| C24 | 있음 | `proto/order.proto:270-271` `release_id = 12` · `robots = 13` | 「SOFTWARE_UPDATE 는 여기서 거절 · 읽는 곳 없음」(주석 :267-269). 생성 구조체 사용처는 `servers/fleet/src/serve.rs:7397-7567` 시험 생성식과 `servers/fleet/tests/ledger_intake.rs:211,1611`(`..Default` 인지 필드 명시인지는 미확인) | proto ~4 / ~8 | 지움 | 읽는 곳 없는 호환 필드. `reserved 12, 13; reserved "release_id", "robots";` `ORDER_KIND_SOFTWARE_UPDATE` 는 남김(지우면 그 값이 운송으로 읽힐 수 있음 — 감사 「남길 것」) |
| C25 | 있음 | `ports/probe-fleet-interface/src/state.rs:586` `progress_clamped` · 시험 `:834-859` | 시험뿐 | ~6 / ~12 | 지움 | 죽은 pub |
| C26 | 있음 | `ports/probe-fleet-interface/src/equipment.rs:265-277` 「옛 모양」 부분 | `the_equipment_fields_are_optional_on_the_wire` 시험 | 0 / ~12 | 지움(옛 모양 부분만) | 호환 시험. 왕복 부분은 남긴다 |
| C27 | 있음 | `servers/fleet/src/serve.rs:4103` `.filter(\|_\| req.snapshot_order > 0)` · `proto/fleet.proto:676-677` 「0 = 이 필드 이전 송신자」 | 감사의 미확인 확인: Solution 은 항상 시퀀스 `nextval` 을 보낸다(`servers/solution/src/fleet_client.rs:1441-1452` `next_sync_order`; 실패 시 `unwrap_or(0)` 로 0 이 나올 수 있음 — 사실상 오버플로뿐). 0 을 보내는 곳 = `serve.rs` 안 시험 3곳(`:8148` 등) | ~2 / ~10 | 지움(0 이면 `invalid_argument`) | 호환 경로. 오더 유실 방어가 아니라 오래된 스냅샷 거부의 예외 하나를 없애는 것이라 안전에 영향 없음. 단 `fleet_client.rs` 의 `unwrap_or(0)` 도 같이 오류로 바꿔야 한다(안 바꾸면 0 이 실패로 굳음) |
| C29 | 있음(일부) | `core/probe-handshake/src/sim.rs:511` `with_timing` · `ports/probe-host-interface/src/lib.rs:650` `with_detail` · `core/probe-world/src/entity.rs:309,320` ↔ `cell_array.rs:100,105` `is_false` · `enabled_by_default` 두 벌 · `entity.rs:528-529` `ELEVATOR` · `WORKSTATION` · `ports/probe-device/src/brake/types.rs:419` `COIL_OVER_CURRENT` · `core/probe-tests/Cargo.toml:17` `probe-attachment` | `with_timing` 호출 0 · `with_detail` 은 `lib.rs:837` 시험뿐 · `ELEVATOR` · `WORKSTATION` 은 Rust 0, 콘솔은 소문자 문자열 `'elevator'` · `'workstation'` 사용 0(`client/src`) · `COIL_OVER_CURRENT` 0 · `probe-tests` 소스는 `probe_attachment::` 를 직접 쓰지 않음(`probe_attachment_lift_virtual` 만) | ~22 / ~1 | 갈라서: `with_timing` · `with_detail` · `is_false`/`enabled_by_default` 중복 = 지움(합치기) · `ELEVATOR` · `WORKSTATION` · `COIL_OVER_CURRENT` = 남김 | 앞 셋은 죽은 코드 · 중복. 뒤 셋은 이웃 상수(`CHARGER` · `DOOR` / 같은 비트 집합)와 짝인 어휘라 줄 이득이 1줄씩이고 어휘 결을 깨므로 남긴다(콘솔이 쓰지 않음은 확인함). `probe-attachment` 의존 제거는 빌드로 확인해야 함(미확인 · 가상 리프트 트레이트 사용으로 필요할 수 있음) |

## 2. 결정 대상 항목 (권고는 아래 3절의 사실을 보고 Master 가)

| 번호 | 상태 | 권고 | 비고 |
|---|---|---|---|
| C-D1 | 있음 | 결정 | 3.1 |
| C-D2 | 있음 | 결정 (Pulse) | 3.4 — 계약 판 관문. 처리 목록은 Pulse 몫으로 둠 |
| C-D3 | 있음 | 결정 | 3.2 |
| C23 | 있음 | 결정(권고 = 지움) | 3.3 |

## 3. 결정 대상의 사실 정리

### 3.1 C-D1 운영 소비자 없는 장치 포트 아홉 (ADR-012 · ADR-006)

- 현재 파일 줄 수(코드+시험 합, 현재 `wc -l`): vision 987 · iomap 829 · identification 484 · position_feedback 450 · power_state 614 (`ports/probe-device/src/…`) · attachment `gripper.rs` 230 · `manipulator.rs` 203 · `valve.rs` 280(`ports/probe-attachment/src`) · `WirelessChargerPort` `ports/probe-charger/src/lib.rs:189-206` 약 18줄. 합계 약 4,100줄(감사의 코드 ~2,750 + 시험 ~1,400 과 같은 크기).
- 소비처(파일 목록 전수 grep): 다섯 장치 트레이트는 정의 모듈과 `ports/probe-device/src/lib.rs` re-export · `error.rs` · `device_info.rs` 밖에서 부르는 곳 0. `ValvePort` · `ManipulatorPort` 는 정의 · re-export 만. `GripperPort` 는 `core/probe-runtime/src/teleop_interlock.rs:5` 주석에 이름만 있다.
- 예외 하나: `PowerStatePort` 를 `VirtualBattery` 가 구현한다(`plugins/devices/bms/probe-device-bms-virtual/src/lib.rs:26,395,553`). 부르는 곳은 시험 — `servers/robot/src/sim_equipment.rs:410` 은 `#[cfg(test)]`(405) 블록 안의 import 다. 로봇은 SoC 를 Layer 2 `BmsPort` 로 직접 읽는다.
- 지우면 바뀌는 것: ADR-012 의 「시스템은 Layer 1 에 의존한다」 문장이 코드와 이미 어긋난 채로 남던 것이 정리되나 ADR 본문 개정이 같이 필요하다. ADR-006(어태치먼트 포트) · MS-010 문서 · `probe-device-bms-virtual`(Pulse)이 닿는다. 실드라이버가 올 때 포트를 다시 만들어야 한다. 시험 대역(`Stub*`)이 같이 사라진다.
- 같은 크레이트의 `ScannerPort` 는 `probe-runtime/src/control_thread.rs` 에 배선 TODO 가 있는 예정된 구현이라 이 아홉에 넣지 않았다(감사와 같음 — 이번 재확인에서 TODO 위치는 다시 열어 보지 않음).

### 3.2 C-D3 RunBundle (시뮬레이션 실행 묶음)

- 코어: `core/probe-event/src/run_bundle.rs` 208줄(`RunBundle` · `DeterminismInputSet` · `KpiReport` · `ExternalInput`) · `core/probe-clock/src/types.rs` `SimulationFidelity`(`lib.rs` 에서 re-export) · `ProbeEvent::SimulationStarted` · `SimulationStopped` · `WorldStateChanged`.
- proto: `proto/fleet.proto:37-38,41` RPC 셋(`GetRunBundle` · `ListRunBundles` · `FetchWorkInstructionPack`) · 메시지 `:703-748` · `common.proto:23-32` `Pagination` · `PaginatedResponse`.
- 관제: `servers/fleet/src/serve.rs:20` 주석 · `:1772-1792` import · `:4174-4199` 세 핸들러가 `UNIMPLEMENTED` 만 돌려준다(「run bundles are not stored yet」). 대역 플릿 `servers/solution/src/test_support/stand_in_fleet.rs:733-741` 도 같은 모양.
- 소비처: Solution · 콘솔에서 이 RPC 를 부르는 곳 0. 코어 쪽 소비는 `probe-tests` `simulation_lifecycle.rs` · `determinism.rs` · `probe-event/src/wasm.rs`(`parse_run_bundle` · C6 로 지워질 것)뿐. `ProbeEvent::SimulationStarted` 등은 `servers/fleet/src/wire.rs:765,771` match 팔에 나오고 생산자는 시험 위주(비시험 생산자는 grep 으로 못 찾음).
- 지우면 바뀌는 것: ADR-003 · ADR-037 · ADR-043(MS-006 · MS-008 시뮬레이션 계획)의 「예정된 구현」을 접는다. `interface_contract.md` · `data_model.md` 문서 줄이 같이 바뀐다. 되감기는 이미 MCAP 경로(ADR-042)라 기능 손실은 없다. proto 를 지우면 대역 플릿 · 관제 · `client` 생성물(`gen:api:fleet` 이 있다면)이 닿는다. 규모: 코어+proto+관제+대역 ~255줄 / 시험 ~230줄.
- 열려 있는 질문 하나: 이 도메인이 MS-006 / MS-008 의 일정에 들어 있는지는 이번에 읽지 않았다(Master 판단).

### 3.3 C23 `REJECTION_DUPLICATE_ORDER` (ADR-034)

- 위치: `proto/order.proto:62-65`(값 2 · 주석 「No longer sent … Kept so a refusal from an older fleet still decodes」) · `servers/order-sim/src/bin/serve.rs:697-699`(옛 이름을 `ExternalIdConflict` 로 읽는 팔) · `servers/fleet/src/order.rs:118` `#[serde(alias = "DuplicateOrder")]` · `ports/probe-host-interface/src/lib.rs:362` alias · 시험 `:790-793`.
- 상태: ADR-034 #225 개정(Master 승인 · 2026-09-27)이 「`DuplicateOrder` 는 더 보내지 않는다 · proto 값 2 는 옛 관제의 거절을 읽도록 번호만 남고, 원장에 저장된 옛 이름은 별칭으로 읽힌다」고 적어 두었다. 즉 개정이 이미 「남기는 이유」를 호환으로 명시했다 — 지우는 것은 그 문장을 뒤집는다.
- 현재 소비처: 옛 이름을 만드는 코드 0. 읽는 쪽 = 위 별칭 둘 · order-sim 팔 하나 · 시험 하나. 콘솔 `.ts` · 다른 Rust 에 나오는 곳 0.
- 지우면 바뀌는 것: 옛 관제(없음 — 출시 전, 배포된 곳 없음)와 이미 저장된 원장 JSON 의 옛 이름(`DuplicateOrder`)이 읽히지 않게 된다. 개발 DB 에 옛 행이 남아 있는지는 확인하지 않았다. 지울 때 `reserved 2; reserved "REJECTION_DUPLICATE_ORDER";` 로 번호 재사용을 막는다(ADR-034 주석에 한 줄 정정 필요). 크기 ~8 / ~6.

### 3.4 C-D2 계약 판 관문 (참고 — Pulse 몫)

- `ports/probe-fleet-interface/src/handover.rs:14,20-53`: `CONTRACT_VERSION = 2` · `DOORS_CONTRACT = 3` · `ROUTE_WINDOW_CONTRACT = 4` · `REJOIN_CONTRACT = 5` · `LINK_CONTRACT = 6` · `SPEED_CAP_CONTRACT = 7` · `ACCEPTED_CONTRACTS = 2..=7`.
- 소비: 상수 이름이 나오는 줄 160곳(전부 `.rs`). 참조 파일: 관제 `fleet_core/{world,traffic,rejoin,speed_cap}.rs` · `fleet_core.rs` · `readiness.rs` + 시험(doors · tick · traffic · world · charging · holds · lifecycle · node_holds · dispatch · progress · rejoin · speed_cap · traffic_bench · wait_bench)과 로봇 `servers/robot/src/fleet_link.rs` · `fleet_link/tests.rs` · `tests/fleet_link.rs`(`SPEED_CAP_CONTRACT`).
- 12-12 이후 변경 0. 12-12 감사가 「관제 시험 몫을 세지 않음」으로 남긴 부분은 이번에도 줄로 세지 않았다(참조 줄 수만 위 160). ADR-088 · 102 · 103 · 107 · 110 에 닿는다. 이 항목은 Pulse 가 로봇 쪽 `fleet_link.rs` 를 같이 보아야 하므로 S0 의 Master 질문 목록에서는 Pulse 의견을 받은 뒤 올리는 편이 맞다.

## 4. C28 능력 어휘 — 답

**감사가 미확인으로 남긴 것**: 「콘솔이 보여 주는지 미확인」 — 다섯 능력 어휘(`BIPEDAL_LOCOMOTION` · `QUADRUPEDAL_LOCOMOTION` · `TERRAIN_ADAPTATION` · `PERCEPTION` · `IO_CONTROL`, `ports/probe-fleet-interface/src/types.rs:55-63`)가 카탈로그 말고 어디에 쓰이는지.

**코드로 낸 답**:
1. Rust 에서 이 다섯 상수를 직접 쓰는 곳은 정의(`types.rs:55-63`)와 `CATALOGUE` 배열(`types.rs:239-243`)뿐이다. 문자열 `"perception"` · `"io_control"` · `"bipedal_locomotion"` 등은 코드 · SQL · JSON · TS 어디에도 없다(`fleet.json` 의 `PERCEPTION_*` 는 로봇 알람 코드이고 능력 어휘와 무관). Solution 마이그레이션의 시드 `robot_models` 에도 없다.
2. 그러나 `CATALOGUE` 는 살아 있는 두 일을 한다. (가) `servers/solution/src/entities/capabilities.rs:41-50` `GET /capabilities` 가 카탈로그를 서빙하고, 콘솔이 `client/src/features/master/capabilityList.ts:17-28` 에서 그것을 가져와 `RobotsView.tsx` · `EquipmentUnitCard.tsx` 의 능력 칩 제안에 쓴다(콘솔은 어휘를 복사해 두지 않는다 — 한 곳에서만). (나) `capabilities.rs:62-80` `validate` 가 로봇 모델 · 인스턴스 · 설비의 `capabilities` 저장 때 허용 목록으로 쓴다(`robot_models.rs:586,649` · `robot_instances.rs:916,944` · `equipments.rs:588,634,708`) — 카탈로그에 없고 `x-` 접두도 아닌 문자열은 `Validation` 오류.
3. 그러므로 다섯을 지우면 콘솔 능력 칩 제안에서 사라지고, 이 다섯으로 저장하려는 폼은 「unknown capability」 검증 오류가 된다. 저장된 데이터(시드)는 이 다섯을 쓰지 않으므로 기존 행이 깨지지는 않는다.
4. 이 어휘는 받아들인 문서에 이름이 박혀 있다: ADR-002(`BIPEDAL_LOCOMOTION` 등 다섯 상수 정의) · `INT-003.md:83-87` · `requirement_spec.md:314-324`(ROB-LOC-004 · 005, 「Should」 — `terrain_adaptation` · `bipedal`/`quadrupedal_locomotion` 보유 로봇에 필수) · `functional_spec.md:490` · `docs/research/legged_robot_simulation_survey.md:71`.

**권고: 남김**(감사의 「지움」을 뒤집는다). 이득 ~10줄 대비, 어휘가 ADR-002 와 요구사항(Should)에 이름이 있는 예정 어휘이고 지우면 Solution 검증이 그 이름을 거절한다 — 「죽은 코드」가 아니라 「예정된 어휘」다. 굳이 지우려면 ADR-002 · 요구사항 개정이 따르므로 「결정」으로 올린다.

## 5. 분포

대상 서른 항목(C2 · C6 · C7 · C8 · C9 · C10 · C11 · C12 · C14 · C16 · C17 · C18 · C19 · C20 · C21 · C22 · C24 · C25 · C26 · C27 · C29, 그리고 결정 C-D1 · C-D2 · C-D3 · C23, C28 확인 하나 — 이 중 처리 목록의 나머지 C-D2 = Pulse 몫은 결정으로 센다).

- 지움: C2 · C6 · C7 · C8(Pulse 확인) · C9 · C10(Pulse 확인) · C11 · C12 · C14 · C17 · C18(Pulse 확인) · C19(넷) · C20 · C21(기본값만) · C22 · C24 · C25 · C26 · C27 · C29(일부: `with_timing` · `with_detail` · 중복 두 벌) = 21 (이 중 Pulse 확인 셋 · 일부 지움 둘)
- 남김: C16 · C28 · C29 의 어휘 상수 셋 = 항목으로 2(+C29 일부)
- 결정: C-D1 · C-D2(Pulse) · C-D3 · C23 = 4
- 12-12 이후 코드가 바뀐 항목: 0 (바뀐 것은 이미 끝난 C1 · C3 · C4 · C5 · C15 뿐)
- 줄 수(감사 값 기준, 위 「지움」 21항목 합): 코드 약 640 / 시험 약 640. 결정 4 + 지움 중 큰 것(C2 · C6)이 전체의 대부분.

## 6. 확인하지 못한 것 (미확인)

- 빌드 · 시험을 돌리지 않았다. 「소비처 0」은 grep 이고, 매크로 · 멀티라인 사용을 놓쳤을 수 있다(특히 C21 `RobotStateUpdated` 의 JSON 읽기 · C29 `probe-attachment` 의존의 필요 여부).
- C7: `REVERSE_LINK_SUFFIX` 가 pub re-export 라 외부 크레이트(플러그인 · 서버)가 쓰는지는 시험 위주로만 봤다(이번 grep 에서는 Rust 소비처가 `layer.rs` 시험뿐으로 나옴).
- C24: `ledger_intake.rs` · `serve.rs` 시험 생성식이 `..Default::default()` 인지 필드 나열인지 열어 보지 않았다(필드 나열이면 시험 고침이 늘어남).
- C16 의 「조용한 무시」는 `SemanticLayer` 에 `deny_unknown_fields` 가 없다는 것(코어 전체 grep 0건)과 Solution `overlays.rs` 에 `anchors` 거절이 없다는 것(grep 0건)으로 추론했고, 별칭을 빼고 실제로 읽혀 보지는 않았다.
- C-D1 의 `ScannerPort` 배선 TODO 위치(`control_thread.rs:1349,1475`)는 이번에 다시 열어 보지 않았다(감사 값).
- 줄 수의 시험 몫은 감사의 추정이며 이번에 재측정하지 않았다(파일 전체 `wc -l` 은 3.1 에서만).
- ADR-043 · MS-006 / MS-008 일정이 RunBundle 을 「예정된 구현」으로 두는지는 읽지 않았다.
