# 코드 다이어트 감사 — `servers/fleet/` (Forge · 읽기 전용)

2026-12-12 · 브랜치 `forge/task207-s22` · 범위 = `servers/fleet/` 의 src · tests · bin · examples · Cargo.toml.
범위에서 뺀 것: 로봇 카운터 중계(`robot_counters.rs` · `tests/conduit_counters.rs` · `ledger.rs` 의 카운터 행 · `serve.rs` 의 `counters` · `RestoreCounters` · `CountersCommand` 관련 부분). 지금 다른 작업이 손보는 중이다. `migrations/` 도 범위 밖이다(아래 「미확인 · 한계」에 한 줄만 적음).

## 결론

- **관제 안에서만 고쳐 지울 수 있는 것**: 코드 약 **860줄**, 시험 약 **1,200줄**(그중 약 300줄은 미확인 추정). 가장 큰 덩어리는 넷이다.
  - **운영에서 쓰지 않는 동기 구동기 `FleetServer`**(+ `RobotSupervisor`): 운영 바이너리는 `FleetRuntime` 만 쓴다. 결정성 시험 하나만 이것을 쓰는데, 10월 이후 35번 같이 고쳐 왔다. 결정성 시험을 `FleetCore` 를 직접 돌리게 옮긴 뒤 지운다.
  - **시험 준비 코드 사본**: `tests/` 에 공용 모듈이 없다. 그래서 DB 환경 검사 `database_url` 이 글자까지 같은 사본 8개로 있고, 토큰 · 원장 프록시 · 브로커 · 작은 지도 만들기도 파일마다 다시 쓴다.
  - **데모 예제 `examples/serve.rs`**: 239줄이고 아무 도구도 부르지 않는다.
  - **출시 전 호환 경로 셋**: 원장에 `ttl_ms` 열이 없는 경우의 임대 SQL, 은퇴한 환경 변수를 거절하는 처리, 옛 행 · 옛 파일 이름 읽기.
- **다른 좌석 · proto 와 함께 정해야 하는 것**: 코드 약 **240줄** + α.
  - 적재물 기한 스냅샷 이중 전송(Solution 감사 #10 의 관제 쪽).
  - 티켓 없는 업데이트 결과 · 세션 없는 요청(Solution #2 · #5 의 관제 쪽).
  - 정책으로 옮긴 배포 환경 변수 두 개(콘솔 표시값 `deployment`).
  - **로봇 계약 판 사다리(2 – 7)**. 이것은 ADR 다섯 개와 로봇 좌석이 걸린다.
- **리뷰에서 자란 「드문 순서」 처리(종류 3)는 확신을 갖고 지울 것이 없다.** 살펴본 것은 대부분 다음 넷 중 하나였다(아래 「남길 것」).
  - 충돌 · 비상정지에 닿는다.
  - 오더 · 상위 시스템이 보는 상태를 잃는다.
  - 이중화에서 둘 다 주 서버가 될 수 있다.
  - 이미 「알람 + 사람 조치」 꼴이다.
  - 다만 후보가 하나 있다: 「로봇이 받았다가 버린 관제 자체 이동을 새 id 로 다시 보내기」(7620d9736). 이것을 정지 알람 + 사람 취소로 줄일 수 있는지는 **미확인**이다.
- 이미 결정된 것: **gRPC 전송 은퇴(ADR-052 Am.4 · 오늘)**. 관제 시험 둘(`conduit_alarms.rs` · `conduit_recovery.rs`, 463줄)은 허브 경로로 옮겨야 한다. 줄 수가 크게 줄지는 않지만, conduit 플러그인 쪽 삭제와 순서를 맞춰야 한다.

## 항목 (줄 수 큰 순)

| # | 위치 | 무엇 · 왜 있나 | 종류 | 권고 | 절약(코드 / 시험) | 공유 계약 |
|---|---|---|---|---|---|---|
| 1 | `src/server.rs:1-333`(코드) · `:334-660`(시험 6) · `src/supervisor.rs`(87) · `src/session.rs:408-415` `dispatch_answer` · `src/lib.rs:129` 재수출 · 쓰는 곳 `tests/determinism.rs`(452) | **동기 구동기 `FleetServer`**(TASK-049 · d73d547be). 운영 바이너리(`bin/serve.rs`)는 `FleetRuntime` 만 쓴다. 저장소 전체에서 `FleetServer` 를 부르는 곳은 결정성 시험(b4e042f1c · TASK-139) 하나다. `RobotSupervisor` 는 `FleetServer` 만 쓴다. 그런데도 `server.rs` 는 55번 고쳐졌다(10월 이후 35번). 결정성 시험은 운영이 돌리지 않는 구동기를 검사하는 셈이다 | 1 | 결정성 시험이 `FleetCore` 의 `begin_tick` · `finish_tick` 을 직접 돌리게 옮긴다(`fleet_core/tests.rs` 가 이미 이 방식이다). 그 뒤 `server.rs` · `supervisor.rs` 를 지운다 | ~430 / ~330 (+ `determinism.rs` 다시 쓰기, 순 절약은 **미확인**) | 없음(ADR-015 본문에 `FleetServer` 이름 없음 · `lib.rs` 문서만) |
| 2 | `tests/estop_latch.rs:27` · `fleet_settings.rs:38` · `lease.rs:20` · `ledger_endings.rs:19` · `ledger_intake.rs:53` · `ledger_restart.rs:46` · `ledger_retention.rs:39` · `ledger_stream.rs:37`(`database_url`, 22줄, 본문 해시가 모두 같음) · `witness.rs:32`(변형) · `clean_ledger` 셋(`lease.rs:45` · `ledger_restart.rs:71` · `ledger_unreadable.rs:69`, 그중 하나는 환경 검사 사본을 품음) · `ledger_versions.rs:24` `Scratch` · `token` 다섯(`estop_latch.rs:59` · `fleet_settings.rs:70` · `held_missions.rs:33` · `ledger_intake.rs:1470` · `ledger_unreadable.rs:47`, 서명만 셋으로 다름) | **DB · 인증 시험 준비 코드 사본**. `servers/fleet/tests/` 에는 공용 모듈(`common/`)이 없다 | 4 | `tests/common/mod.rs` 를 새로 만든다: `database_url()` · `clean_ledger()` · `token(sub, role)` | 0 / ~250 | 없음 |
| 3 | `examples/serve.rs`(239) | **데모 예제**(TASK-049 · 373b9cad8). 스텁 로봇 둘로 주행과 충전을 보여 준다. 저장소의 도구 · 스크립트 · CI 어디에서도 부르지 않는다(문서 `MS-005` · `state_archive.md` 에 기록으로만 나옴). 같은 데모는 `FLEET_STUB_ROBOTS`(ADR-070)로 `fleet-serve` 에서 볼 수 있다. `line_world` · `link` · `nav_mission` 을 시험과 또 한 벌 복사해 두었다 | 1 | 지우기 | ~239 / 0 | 없음 |
| 4 | `src/runtime.rs` 시험 모듈의 가짜 포트 아홉(`WedgedPort:5510` · `SlowPort:5611` · `HeldAnswerPort:5783` · `PanickingPort:6813` · `DeafPort:7073` · `AnnouncingPort:7374` · `CountingPort:7479` · `ChainPort:7573` · `SettingsPort:7991`) | `FleetInterfacePort` 구현마다 `adapter_id` · `robot_id` · `capabilities` · `subscribe_state` · `subscribe_events` 를 다시 쓴다. 해시로 보면 `robot_id` 는 10개, `capabilities` 는 10개가 같다 | 4 | 공통 뼈대 하나(기본 구현에 위임하는 포장 또는 매크로)에 다른 부분만 덮어쓰기 | 0 / ~150 **(미확인: 아홉 개 본문을 다 대조하지 않음)** | 없음 |
| 5 | `tests/ledger_intake.rs` · `ledger_restart.rs` · `ledger_stream.rs`: `start`(TCP 프록시, `restart:549` · `stream:144` 는 24줄이 같고 `intake:1131` 은 88줄짜리 확장본) · `cut` · `restore` · `wait_until` · `transport` · `external_id` · `node` · `zone` · `link` | 원장 재시작 · 연결 끊김 시험의 준비 코드 사본 | 4 | `common` 으로 옮기기(`start` 는 확장본 하나로) | 0 / ~150 (`intake` 의 확장본을 합치는 몫은 **미확인**) | 없음 |
| 6 | `tests/conduit_comms_lost.rs` · `conduit_handover.rs` · `conduit_interrupts.rs`(+ `e2e.rs:178`): `start_broker` · `node` · `zone` · `link` · `snapshot` · `drive_until` · `runtime` · `to_b` · `attach` | MQTT 허브 시험의 준비 코드 사본. 대부분 해시가 같다 | 4 | `common` 으로. 항목 #9(gRPC 시험 이주)도 이 공용 코드를 쓰게 한다 | 0 / ~120 | 없음 |
| 7 | `src/payload_deadlines.rs`(99) · `serve.rs:166-168, 1483-1484, 2755-2757, 3070-3080, 3426-3446, 3965-3966, 4007` · `runtime.rs:1963-1969` · `fleet_core/setup.rs:291-294` · `fleet_core/intake.rs:82` · 시험 `serve.rs:8876` 근처 `payload_deadlines_sync_while_running` | **적재물 기한을 스냅샷 둘로 받는다**(`PayloadDeadlineSet` 과 `PayloadCatalog`). 카탈로그 `max_exposure_secs`(`proto/fleet.proto:448`)가 같은 값을 싣는다. `serve.rs:3967` 은 「카탈로그 이전 Solution 은 보내지 않는다」를 가정한다 | 2 · 4 | **결정 필요**(Solution · proto). Solution 감사 #10 과 한 묶음이다. 관제가 기한을 카탈로그에서 읽게 바꾸고, `PayloadDeadlineSet` · `payloads` 칸을 은퇴시킨다 | ~110 / ~50 | proto `InitFleet.payloads` · `SyncFleet` 의 스냅샷 종류 · Solution |
| 8 | `src/bin/serve.rs:352-382` `wire_stop_policy` · `runtime.rs:1024, 1501, 2065-2078, 2221-2225` `deployed_unstarted` · `site_policy.rs:88-90, 109` `sets_unstarted` · `ledger.rs:1744-1784`(환경 변수 갈래) · `wire.rs:1788-1789` `QuarantineFrom::Deployment` | **정책으로 옮긴 배포 환경 변수**(`FLEET_STOP_UNSTARTED` · `FLEET_RESTART_QUARANTINE`)를 「아직 읽는 동안」 대신 쓰는 처리(4504828f4 · c647eee46 · TASK-252). 기존 배포가 쓰던 값을 위한 것인데, 배포된 곳이 없다 | 2 | 지우기. 정책이 말하지 않으면 기본값(`cancel` · 격리 켬)을 쓴다 | ~65 / ~15 | **Lux**: `generatedFleet.ts` 의 `QuarantineFrom` 에서 `"deployment"` 값과 로케일 세 줄(`solution.json:1710`). `deploy/README.md` · `.env.example` 문구 |
| 9 | `tests/conduit_alarms.rs`(255) · `tests/conduit_recovery.rs`(208) · `Cargo.toml` dev-dep 주석(「real gRPC loopback robot」) | gRPC 전송(`ConduitAdapter` · `ConduitRobotServer`)으로 증명하는 관제 시험. **ADR-052 Am.4(오늘 · Master)가 은퇴를 정했다**. 그 결정문에 「관제 시험은 허브 경로로 옮긴다」고 적혀 있다 | 1(결정됨) | 옮기기. 항목 #6 의 공용 허브 준비 코드를 쓴다. conduit 플러그인 삭제(범위 밖, 약 740줄)보다 먼저 해야 한다 | 0 / 0 ~ -? (옮기기라 크게 줄지 않음) | conduit 플러그인 · Pulse 의 다이어트 L1 과 순서 |
| 10 | `src/ledger.rs:134-136, 539, 544-564` `lease_records_ttl` · `lease.rs:268-312, 322-335, 366-390` 두 벌 SQL · 시험 `tests/ledger_versions.rs:206-262` | **`ttl_ms` 열이 없는 원장에서 임대 SQL 을 돌리는 처리**(10e68db7f · 리뷰 005). 0012 이전 스키마는 출시 전 개발 DB 에만 있다. 첫 출시 판에는 0012 가 들어 있다 | 2 | 지우기. SQL 은 `ttl_ms` 를 쓰는 한 벌만 남긴다. 「한 판 앞의 원장에서 돈다」는 일반 장치(`min_reader` · 모르는 마이그레이션 무시)는 남긴다(「남길 것」) | ~55 / ~57 | 없음 |
| 11 | `src/serve.rs:203-204, 215-216`(`ticket: Option`) · `:3451-3466` `update_ticket` 의 빈 값 갈래 · `fleet_core/sw_update.rs:219-246`(`is_none_or`) · `:248` 근처 결과 처리 · `runtime.rs:1977-2000` 근처 | **티켓 없는 업데이트 결과**(「티켓 이전 Solution」, 9bb1c71c5). 로봇 · 릴리즈 쌍으로만 찾는다 | 2 | 지우기. 빈 `correlation_id` 는 `invalid_argument`, `Option<Uuid>` 는 `Uuid` 로. **Solution 감사 #2 와 같이 한다** | ~25 / ~30 (`serve.rs:7812-7830` 의 단언 두 줄 · `sw_update/tests.rs:317-` 의 마지막 갈래 · `None` 을 넘기는 시험들 `:138, 166, 180` 에 티켓 넣기) | proto `correlation_id` 를 필수로 읽음. Solution |
| 12 | `src/ledger_stream.rs:40-90`(`StreamLag`) · `:187-213` 의 반환 · 쓰는 곳 `bin/serve.rs:2367`(`.is_some()` 만 보고 버림) | **아무도 읽지 않는 원장 → 스트림 지연 값**(ADR-077 ⑤ 의 「건강 신호」). 저장소 전체에서 `unsent()` · `oldest_unsent_age()` 를 부르는 곳이 시험뿐이다. 측정 결과는 경고 로그에만 쓰인다 | 1 | 둘 중 하나. 지우기(측정과 로그는 남김), 또는 `/status` 에 연결하기. 연결이 빠진 것일 수 있다 | ~35 / ~10 | 없음(연결하면 openapi) |
| 13 | 쓰는 곳 없는 pub: `runtime.rs:1875` `with_world_and_ports` · `:1889` `with_world_ports_and_equipment` · `:4281` `run_for_ticks` · `wire.rs:1966` `BootPhase::takes_orders` · `snapshot.rs:430` `returned_to_automatic`(「아직 연결하지 않음 · IEC 60204-1 결정 대기」). 시험만 쓰는 포장: `runtime.rs:1935` `with_templates` · `:3602` `interrupt_robot` · `:3592` `safety_events` · `ledger.rs:78` `connect_in_background` · `:869` `record_act` · `:1438` `quarantines_at_boot` · `:1750` `restart_quarantine_on` · `timeline_index.rs:191` `insert_batch` | 저장소 전체(`client/` · 다른 서버 · proto 포함)에서 운영 출현이 0이다(주석 제외) | 1 | 앞의 다섯은 지우기(`returned_to_automatic` 은 그 결정을 할 때 다시 만든다). 시험만 쓰는 포장은 시험이 본체(`set_*` · `connect_in_background_retaining` · `restart_quarantine(..).on` · `insert_act`)를 부르게 바꾼다. `safety_events` · `insert_batch` 처럼 시험이 관찰에 쓰는 것은 남겨도 된다 | ~70 / ~10 | 없음 |
| 14 | 계약 판: `ports/probe-fleet-interface/src/handover.rs:14-53`(범위 밖) · 관제 쪽 `readiness.rs:213-216` · `fleet_core/traffic.rs:1420-1429` `drives_by_release` · `speed_cap.rs:83-93` · `world.rs:1593-1606` · `rejoin.rs:280` · `alarms.rs:588`. 시험 `tick/tests.rs:37` · `speed_cap/tests.rs:473` · `doors/tests.rs:7-9` · `readiness.rs:370-385` 등. 같은 성격: 레이아웃 칸 없는 로봇 `robot_handover.rs:331-346` · `progress.rs:601-606` · `runtime.rs:2480-2495`(ADR-087 D7), 「알리지 않는 옛 로봇은 명단대로」 `readiness.rs:168` | **로봇 계약 판 사다리**. 관제는 계약 2 – 7 을 받고, 판마다 기능을 가른다(문 3 · 경로 창 4 · 재합류 5 · 링크 6 · 속도 상한 7 · ADR-088 · 102 · 103 · 107 · 110). 실제 로봇(`servers/robot`)은 7을 알린다. 2를 알리는 것은 은퇴하는 gRPC 대역 로봇(`conduit-stand-in`)뿐이다. 판 3 – 6 을 말하는 로봇은 배포된 적이 없다 | 2 | **결정 필요**(로봇 좌석 · ADR 다섯). 받는 판을 최신 하나로 하고, 중간 판 갈래와 그 시험을 지운다. **「알리지 않은 로봇」 갈래는 남는다**: 스텁 로봇(`FLEET_STUB_ROBOTS` · 시험)이 알리지 않는다. 스텁이 최신 판을 알리게 하면, 경로 창 이전의 「멈춤 · 재개」 교통 갈래 전체가 운영에서 죽은 코드가 되는지도 볼 수 있다(그 경우 큰 절약 · **미확인**) | ~20 / ~80 **(미확인)** | 로봇 계약 · `probe-fleet-interface` · 로봇 좌석 · ADR 다섯 |
| 15 | `src/bin/serve.rs:154-180`(`reject_retired_rewind_window` · `reject_retired_persist_path`) · 호출 `:2483, :2528` · 시험 `:2775-2790` · `openapi.rs:917-920`(「/rewind is retired」 단언) · `tests/rewind.rs:193-205` `the_legacy_whole_history_read_is_gone` | **은퇴한 환경 변수와 은퇴한 경로를 붙잡는 처리**(ADR-042 · ADR-077). 「그 변수를 아직 쓰는 배포」를 위한 것인데 배포가 없다 | 2 | 지우기. `deploy/README.md:307, 670` · `.env.example:67` 문구도 같이 지운다 | ~28 / ~31 | 배포 문서 |
| 16 | `src/serve.rs:3109-3130` `session_scope` 의 빈 세션 갈래 · `serve.rs` 의 `scope: Option<&SessionScope>` 아홉 곳(`:2700, 2787, 2824, 2842, 2981, 2998, 3016, 3056, 3072`) | **세션 없는 요청**(「세션 이전 Solution」, eea2c4aae · ADR-084). 저장소에서 `FleetServiceClient` 를 쓰는 곳은 `servers/solution/src/fleet_client.rs` 하나이고, 늘 세션을 연다 | 2 | 지우기. 빈 `session_id` 는 `failed_precondition`, `Option` 은 걷기. **Solution 감사 #5 와 같이 한다** | ~20 / ? (세션 없이 부르는 관제 시험 수는 **미확인**) | proto `MessageEnvelope.session_id` 를 필수로 읽음. Solution |
| 17 | 옛 행 · 옛 파일: `recorder.rs:136-151`(`rewind-<opened>.mcap` 를 0번으로 읽기) · 시험 `:724-731` · `fleet_core/charging.rs:1115`(「옮김 원인 이전의 로봇」이 보내는 `PoseTolerance` + `During` 을 옮김으로 읽기) · 시험 `charging/tests.rs:2926-2933` · `ledger.rs:512-513`(`compat` 표 이전의 원장 = 읽을 수 있음) · 옛 행 시험 `task.rs:568, 628` · `fleet_settings.rs:365-377` | 출시 전 개발 데이터와 옛 로봇의 원인 코드를 위한 갈래 | 2 | 갈래와 그 시험은 지우기. 원장 행의 `#[serde(default)]`(`order_manager.rs:213-` · `task.rs` · `restart_state.rs` 등)는 **그대로 둔다**: 한 줄씩이고, 다음 판에서 칸을 더할 때 그대로 필요하다(Solution #17 과 같은 판단) | ~8 / ~45 | `charging.rs:1115` 는 로봇이 `MovedOff` 를 늘 보내는지 **미확인**(로봇 좌석) |
| 18 | `tests/determinism.rs:51-231` · `e2e.rs:53-489`(`line_world` · `link` · `node_at` · `square_zone` · `nav_caps` · `scripted_port` · 가짜 포트 메서드) | 두 시험이 같은 작은 세계와 각본 포트를 따로 가진다 | 4 | `common` 으로. #1 로 `determinism.rs` 를 다시 쓰면 그때 같이 한다 | 0 / ~90 | 없음 |

## 종류별 합계 (관제 혼자 지울 수 있는 것 / 함께 정할 것)

- **종류 1 · 죽은 코드**: 코드 ~775 · 시험 ~350.
  - #1 · #3 · #12 · #13 을 합친 값이다.
  - #1 은 결정성 시험을 먼저 옮겨야 한다.
  - #9 는 이미 결정된 이주라 절약에 넣지 않았다.
- **종류 2 · 호환 경로**:
  - 혼자 지울 수 있는 것(#10 · #15 · #17): 코드 ~90 · 시험 ~130.
  - Solution 과 같이 할 것(#11 · #16): 코드 ~45 · 시험 ~30+.
  - Lux 몫이 작은 것(#8): 코드 ~65 · 시험 ~15.
  - **결정 필요**: #7 적재물 이중 스냅샷(코드 ~110 · 시험 ~50), #14 계약 판 사다리(코드 ~20 · 시험 ~80, 스텁까지 정리하면 더 큼 · 미확인).
- **종류 3 · 드문 순서 처리**: 확신을 갖고 지울 것 0. 후보 하나는 아래 「남길 것」의 마지막 줄에 적었다.
- **종류 4 · 중복**: 시험 ~760(#2 · #4 · #5 · #6 · #18). 그중 ~150(#4)과 #5 의 일부는 미확인.

## 남길 것 (살펴보고 남겨야 한다고 본 것)

- 임대 · 증인 · 쌍 · 재합류(`lease.rs` · `witness.rs` · `pair.rs` · `rejoin.rs` · e7aaa26a2 · 80b58046f · 64dbc0519): 이중화 쌍에서 둘 다 주 서버가 되는 일(split-brain)을 막는다. 벽시계 대신 갱신 횟수로 판정한다. 안전과 라인 정지에 닿는다.
- 원장의 판 차이 처리 일반(`ledger.compat.min_reader` · 모르는 마이그레이션 무시 · 대기 서버는 임대를 잡기 전에 원장을 옮기지 않음 · d071256c3 · `tests/ledger_versions.rs` 의 #10 이외 시험): 옛 판 호환이 아니다. **출시 뒤 첫 업그레이드**(쌍을 한 대씩 올리기)에 바로 필요한 앞쪽 설계다. 지우는 것은 출시 전 스키마에만 걸린 갈래(#10 · #17 의 `compat` 표 이전)뿐이다.
- 읽지 못하는 오더를 사람이 정리하기(`GET /orders/unreadable` · `settle-unreadable` · 3e9474ea5): 이미 「감지 · 표시 + 사람 조치」 꼴이다. 오더 유실을 막는다.
- 사람의 조치를 원장에 쓴 뒤에 답하기(f7b8d2701) · 끊긴 호출 뒤 다시 온 오더 · 취소(0466d1ac9) · 끊긴 상태 스트림 커서(c94538849): 오더나 상위 시스템이 보는 상태를 잃는다.
- 비상정지 래치를 행마다 기록하고, 못 읽거나 못 쓰면 알람(ff2b30254 · f24c4e85a): 안전.
- 속도 상한 다시 보내기 · 「더 옛 상한을 쥐었다」 판정 · 재합류는 한 번에 한 대 · 노드 주변이 비었을 때만(ee654691c) · 그림자 주행(drive shadow) · 길 비켜 주기: 충돌 방지다. 최종 방어선은 로봇이지만, 정지를 줄이는 겹이다.
- 라이브 레이어 세대 순서(`set_overrides_in_order` · 10e68db7f): 늦게 도착한 옛 레이어가 꺼 둔 링크를 다시 연다. 안전.
- MQTT 「적어도 한 번」 중복 처리 · 앞선 시도의 늦은 실패 무시(`progress.rs:18, 924` · `session.rs` 의 `is_earlier_attempt`): 조용히 틀린 상태가 남는다.
- 원장 행의 `#[serde(default)]`: 한 줄씩이다(#17 참고).
- `FLEET_STUB_ROBOTS`(ADR-070 개발 손잡이) · `test-support` 기능(TASK-193 드릴 훅) · `insecure-plaintext`: 쓰는 곳이 있고 결정으로 남긴 것이다.
- dev-dependencies 가 선택 의존성과 겹치는 것(`rumqttd` · `futures-util` · 전략 플러그인 등): `serve` 기능 없이 시험을 돌리려면 필요하다.
- **검토 후보(미확인)**: 「로봇이 받았다가 버린 관제 자체 이동을 클레임 창이 지나거나 재부팅 뒤 새 id 로 다시 보내기」(7620d9736 · `fleet_core.rs` 약 170줄 · 리뷰 2026-11-03 003). 드물다(받은 뒤 끊김 · 재부팅). 사람이 바로잡을 수 있다(취소). 정지 감시(`stalls.rs`)가 이 상태를 알람으로 드러내는지 확인하지 못했다. 드러낸다면 「감지 · 표시」로 줄일 후보가 된다. 다만 「무언정지 금지」와 「비켜 주는 로봇의 일까지 묶임」 때문에 줄이는 쪽의 비용도 크다. 결론을 내지 않는다.

## 미확인 · 한계

- 죽은 코드 탐지는 **이름 기준**이다. `servers/fleet/src` 의 pub 항목마다 저장소 전체 추적 파일(.rs · .ts · .tsx · .proto · .py)에서 운영 출현 횟수를 셌다(주석 줄 제외 · `#[cfg(test)] mod tests` 이후와 `tests/` · `*/tests.rs` · 벤치는 시험으로 셈). 그래서 흔한 이름과 겹치는 죽은 pub 은 놓쳤을 수 있다. 비공개 항목은 clippy `-D warnings` 가 잡는다고 보고 보지 않았다.
- 같은 방식으로 모듈 단위도 셌다. 운영에서 끊긴 모듈은 `server.rs` · `supervisor.rs` 외에 찾지 못했다.
- `runtime.rs`(8,619) · `serve.rs`(10,240) · `fleet_core/*` 의 본문은 끝까지 읽지 않았다. 호환 낱말 검색(older · predates · legacy · retired · still read · sends none 등), 커밋 기록(리뷰 커밋 상위 40개의 제목 · 일부 본문), 이름 집계로만 훑었다.
- 종류 3 은 리뷰 커밋 제목으로 분류했다. 각 처리의 코드를 하나하나 읽어 「드러나는가」를 확인한 것은 7620d9736 하나뿐이고, 그것도 결론을 내지 못했다.
- #4 의 가짜 포트 아홉은 메서드 이름별 해시만 비교했다. #5 의 `start` 확장본(88줄)을 합치는 몫도 대조하지 않았다.
- #14 는 판 3 – 6 을 말하는 로봇이 정말 없는지를 이 저장소 안에서만 확인했다. 또 VDA5050 어댑터(`probe-fleet-interface-vda5050`, 지금 `fleet-serve` 에 연결 안 됨)가 앞으로 「알리지 않은 로봇」 갈래를 쓸지는 정하지 않았다.
- #16 은 세션 없이 RPC 를 부르는 관제 시험이 몇 개인지 세지 않았다.
- `migrations/` 는 범위 밖이라 보지 않았다. 다만 `0009_drop_db_rejoin_tables.sql` 과 `0010_restore_db_rejoin_tables.sql` 처럼 출시 전 왕복 마이그레이션이 보인다. 출시 전에 합칠지는 따로 정할 일이다(원장의 판 차이 규칙과 함께).
- 빌드 · 시험은 돌리지 않았다(감사 지시). 줄 수는 모두 추정치다.
